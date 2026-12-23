//! Instruction selection: one post-ABI IR function to machine IR over
//! virtual registers.
//!
//! The selector is a macro expander: it walks the reachable blocks in
//! layout order and expands each IR instruction into a fixed x86-64
//! sequence. Three peepholes stand in for pattern matching:
//!
//! - *Leaves* (`iconst`, `null`, `poison`, `stack_addr`, `global_addr`,
//!   `func_addr`, constant `ptr_add`s of addresses, and conversions of
//!   constants) get no register. Each use materializes them on the spot: an
//!   immediate, a memory operand's base, or a fresh register defined right
//!   before the use. *Aliases* (`freeze` and the conversions that change no
//!   bit, such as `trunc`) share their operand's register. The address of a
//!   thread-local global is no leaf: it is computed where it is taken.
//! - *Address folding*: a load or store through a leaf address or a `ptr_add`
//!   of a register and a small constant uses one memory operand.
//! - *Compare fusion*: an `icmp` whose every use is the condition of a `brif`
//!   or `select`, in any block, is emitted again right before each user's `jcc`
//!   or `cmov`; its operands dominate every user, so they are available there.
//!
//! [`select`] classifies every value first, in reverse post-order so that
//! operands are classified before their users, then selects the blocks.
//! Calls, function entry and returns are in `isel/calls.rs`; branches,
//! block labels and the parallel copies that replace block parameters in
//! `isel/edges.rs`; loads, stores, `copy`, `fill` and thread-local
//! addresses in `isel/memory.rs`; `f32` and `f64` operations in
//! `isel/float.rs`; `f16` moves and conversions in `isel/half.rs`; `i128`
//! register pairs in `isel/wide.rs`; `f80` through
//! the x87 unit in `isel/x87.rs`; `f128` through runtime routines in
//! `isel/quad.rs`; dynamic stack allocation in `isel/stack.rs`; GCC's
//! untyped calls in `isel/apply.rs`; landing pads and `resume` in
//! `isel/unwind.rs`; inline
//! assembly in `isel/asm.rs`; atomic operations in `isel/atomic.rs`; the
//! named x86 instructions in `isel/vector.rs`.
//!
//! `i128`, `f80` and `f128` values all live in pairs of general registers,
//! the low eight bytes first: block parameters, spills and copies treat them
//! alike, and only the operations on them differ.
//!
//! Integer values narrower than 64 bits live in registers whose upper bits
//! are unspecified, except `i1`, which is always 0 or 1 in the whole
//! register (comparisons produce it that way). Operations that read upper
//! bits extend first.

// Selection by family
mod apply;
mod asm;
mod atomic;
mod calls;
mod edges;
mod float;
mod half;
mod memory;
mod quad;
mod sibling;
pub(crate) use sibling::SiblingRefusal;
mod stack;
pub(in crate::backend::native) mod switch;
mod unwind;
mod vector;
mod wide;
mod x87;

use super::{
    conv::{
        CallConv,
        ConvKind,
    },
    frame,
    mir::{
        AluOp,
        Base,
        Cond,
        FrameObject,
        FrameSlotData,
        Index,
        InstSource,
        MBlock,
        MFunction,
        MInst,
        Mem,
        Operand,
        PReg,
        Reg,
        RegClass,
        ShiftAmount,
        ShiftOp,
        SplitStack,
        UnaryOp,
        VReg,
        Width,
    },
    support::Construct,
};
use crate::{
    ir::{
        Block,
        Body,
        ControlFlowGraph,
        DominatorTree,
        Entity,
        EntryConvention,
        Function,
        Inst,
        InstData,
        InstFlags,
        IntCC,
        Module,
        Opcode,
        ParamAbi,
        Signature,
        Symbol,
        Type,
        Value,
        ValueDef,
    },
    target::{
        Target,
        TlsModel,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Selects `function`'s body into machine IR in `arena`.
/// `indirect_returns_twice` is the module's
/// [`Module::returns_twice_escapes`], computed once for all its functions.
pub(crate) fn select<'a>(
    module: &Module<'_>,
    function: &Function<'_>,
    body: &Body<'_>,
    target: Target,
    options: SelectOptions,
    arena: &'a Bump,
) -> Result<MFunction<'a>, Construct> {
    let cfg = ControlFlowGraph::compute(body, arena);
    let tree = DominatorTree::compute(body, &cfg, arena);
    let mut selector = Selector::new(module, function, body, target, options.tls_model, arena);
    selector.pic = options.pic;
    selector.indirect_returns_twice = options.indirect_returns_twice;
    selector.avx = options.avx;
    selector.avx512 = options.avx512;
    selector.fma = options.fma;
    selector.jump_tables = options.jump_tables;
    selector.func.tracks_sources = options.track_sources;
    for (_, slot) in body.stack_slots() {
        // An object aligned above the stack's 16 bytes gets room to round
        // its address up at run time (see `over_aligned_address`).
        let align = slot.align.bytes();
        selector.func.slot_align = selector.func.slot_align.max(align);
        let (size, align) = if align > 16 {
            (u64::from(slot.size) + align - 16, 16)
        } else {
            (u64::from(slot.size), align)
        };
        selector.func.slots.push(FrameSlotData {
            size:  u32::try_from(size).expect("the support check bounds frames"),
            align: u32::try_from(align).expect("alignments are at most 16 here"),
        });
    }
    if let Some(every_array) = crate::ir::stack_protection(options.stack_protector, function, body)
    {
        selector.func.stack_protector = true;
        selector.func.slot_ranks.extend(
            body.stack_slots()
                .map(|(_, slot)| slot.guard.rank(every_array)),
        );
    }
    let homes = frame::share_stack_slots(
        module,
        body,
        &cfg,
        tree.reverse_post_order(),
        options.indirect_returns_twice,
        &selector.func.slot_ranks,
        arena,
    );
    // A group's offset holds its largest member at the strictest alignment.
    for (slot, &home) in homes.iter().enumerate() {
        if home as usize != slot {
            let member = selector.func.slots[slot];
            let group = &mut selector.func.slots[home as usize];
            group.size = group.size.max(member.size);
            group.align = group.align.max(member.align);
        }
    }
    if homes
        .iter()
        .enumerate()
        .any(|(slot, &home)| home as usize != slot)
    {
        selector.func.slot_homes = homes;
    }
    for &block in tree.reverse_post_order() {
        selector.classify_block(block);
    }
    for block in body.blocks() {
        if tree.is_reachable(block) {
            selector.count_uses(block);
        }
    }
    for block in body.blocks() {
        if tree.is_reachable(block) {
            selector.drop_assumptions(block);
        }
    }
    for block in body.blocks() {
        if tree.is_reachable(block) {
            selector.find_fusions(block);
        }
    }
    for block in body.blocks() {
        if tree.is_reachable(block) {
            selector.block_map[block.index()] = Some(selector.func.block(arena));
        }
    }
    selector.labels();
    let uses = |opcodes: &[Opcode]| {
        body.blocks().any(|block| {
            body.block_insts(block)
                .iter()
                .any(|&inst| opcodes.contains(&body.inst(inst).opcode()))
        })
    };
    let uses_va_start = uses(&[Opcode::VaStart]);
    let chain = module.signature(function.signature).chain;
    if target == Target::WindowsMsvc && chain {
        return Err(Construct::StaticChain);
    }
    let split_stack = if options.split_stack {
        crate::ir::split_stack(function, body).map_err(Construct::SplitStack)?
    } else {
        false
    };
    if split_stack && chain && uses_va_start {
        return Err(Construct::SplitStack(
            crate::ir::SplitStackRefusal::NestedVariadic,
        ));
    }
    selector.split_stack = split_stack;
    // A call that copies an argument aligned above 16 bytes to the stack
    // realigns `%rsp` in the prologue, which then addresses the frame
    // from `%rbp` as a moving stack does.
    let over_aligned_byval = body.blocks().any(|block| {
        body.block_insts(block).iter().any(|&inst| {
            let sig = match *body.inst(inst) {
                | InstData::Call { func, .. } => module.function(func).signature,
                | InstData::CallIndirect { sig, .. } => sig,
                | _ => return false,
            };
            module.signature(sig).aggregates.iter().any(
                |param| matches!(param.abi, ParamAbi::ByVal(layout) if layout.align.bytes() > 16),
            )
        })
    });
    // An `apply` lowers `%rsp` by a run-time byte count for its call.
    selector.func.dynamic =
        uses(&[Opcode::DynAlloca, Opcode::StackRestore, Opcode::Apply]) || over_aligned_byval;
    let uses_apply = uses(&[Opcode::ApplyArgs, Opcode::Apply, Opcode::ApplyReturn]);
    // The blocks hold System V's registers, which a handler or a naked
    // function is not entered with.
    if uses_apply
        && (CallConv::of(target).kind != ConvKind::SystemV || function.entry != EntryConvention::C)
    {
        return Err(Construct::Opcode(Opcode::ApplyArgs));
    }
    let saves_arguments = uses(&[Opcode::ApplyArgs]);
    selector.func.entry = function.entry;
    // A System V function that takes its frame address keeps a frame pointer
    // linked to its caller's at every optimization level, as GCC's and
    // Clang's do: the address is where it saved the caller's `%rbp`, and the
    // outer levels walk the chain from there. Its callers keep theirs only
    // under `-fno-omit-frame-pointer`, so a level past a caller without one
    // is unpredictable, as GCC's manual says. GNU extension: GCC manual,
    // "Getting the Return or Frame Address of a Function".
    let links_frame =
        CallConv::of(target).kind == ConvKind::SystemV && uses(&[Opcode::FrameAddress]);
    selector.func.keep_frame_ptr =
        (options.keep_frame_pointer || links_frame) && function.entry != EntryConvention::Naked;
    selector.func.general_regs = module.general_regs_only();
    selector.func.fixed = super::support::fixed_registers(module);
    selector.func.scratch = asm::spill_scratch(module, body, selector.func.fixed)?;
    // A handler aligns its own stack, which leaves `%rsp` no fixed distance
    // from the processor's frame, and addresses its frame from `%rbp`. Neither
    // it nor a naked function names a return address or a caller's frame.
    if matches!(
        function.entry,
        EntryConvention::Interrupt | EntryConvention::Naked
    ) && uses(&[Opcode::ReturnAddress, Opcode::FrameAddress])
    {
        return Err(Construct::MachineEntryFrameQuery);
    }
    if function.entry == EntryConvention::Interrupt {
        selector.func.dynamic = true;
        selector.func.first_push = Some(PReg::Rbp);
    }
    // The blocks selecting each IR block adds (its edges' copies, a
    // switch's compares, an atomic retry loop), which follow it in the
    // layout.
    let mut spans = ArenaVec::with_capacity_in(body.block_count(), arena);
    for block in body.blocks() {
        if let Some(mblock) = selector.block_map[block.index()] {
            selector.current = mblock;
            selector.ir_block = block;
            let first = selector.func.blocks.len();
            if block.index() == 0 {
                if saves_arguments {
                    selector.save_apply_arguments();
                }
                selector.entry(uses_va_start)?;
            }
            for &inst in body.block_insts(block) {
                selector.source = InstSource::Ir(inst);
                selector.instruction(inst)?;
            }
            selector.source = InstSource::Entry;
            spans.push((mblock.index(), first..selector.func.blocks.len()));
        }
    }
    selector.load_bases();
    lay_out_added_blocks(&mut selector.func, &spans, arena);
    if split_stack {
        // `__morestack` copies whole words.
        let arguments = selector
            .incoming_bytes
            .max(selector.func.incoming)
            .next_multiple_of(8);
        selector.func.split_stack = Some(SplitStack {
            arguments,
            chain,
            variadic_base: uses_va_start,
        });
    }
    Ok(selector.func)
}

/// Lays out the blocks selection added after the IR block they serve,
/// rather than at the end of the function: a value live across one of them
/// (an edge out of a branch that passes arguments, say) would otherwise be
/// live from its block to the function's end, and the allocator would
/// carry it past every interval in between, which made a long function
/// with many such edges (the overflow checks of `-ftrapv`) take quadratic
/// time. Blocks made before selection (label landing blocks) stay last.
fn lay_out_added_blocks<'a>(
    func: &mut MFunction<'a>,
    spans: &[(usize, core::ops::Range<usize>)],
    arena: &'a Bump,
) {
    if spans.iter().all(|(_, added)| added.is_empty()) {
        return;
    }
    let mut placed = ArenaVec::with_capacity_in(func.blocks.len(), arena);
    placed.resize(func.blocks.len(), false);
    let mut order = ArenaVec::with_capacity_in(func.blocks.len(), arena);
    for (block, added) in spans {
        for index in core::iter::once(*block).chain(added.clone()) {
            order.push(index);
            placed[index] = true;
        }
    }
    order.extend((0..func.blocks.len()).filter(|&index| !placed[index]));
    func.relayout(&order, arena);
}

/// What selection needs to know beyond the function and the target.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Shared-library code, returns-twice calls, source notes, frame pointers, jump tables \
              and slot sharing are independent options."
)]
pub(crate) struct SelectOptions {
    /// Whether the code is for a shared library (ELF `-fpic` or `-fPIC`),
    /// which reaches preemptible symbols through the GOT and PLT.
    pub(crate) pic:                    bool,
    /// The `-ftls-model`.
    pub(crate) tls_model:              TlsModel,
    /// Whether an indirect call may reach a function that returns twice.
    pub(crate) indirect_returns_twice: bool,
    /// Whether to note what each instruction is for ([`InstSource`]).
    pub(crate) track_sources:          bool,
    /// `-fno-omit-frame-pointer`: every function but a naked one keeps a
    /// frame pointer. GCC manual, "Optimize Options", `-fomit-frame-pointer`.
    pub(crate) keep_frame_pointer:     bool,
    /// `-fstack-protector` and its relatives, which guard the frames
    /// [`crate::ir::stack_protection`] picks.
    pub(crate) stack_protector:        crate::target::StackProtector,
    /// Whether the function's features include AVX, so that its 16-byte
    /// vector instructions take their VEX forms (`isel/vector.rs`).
    pub(crate) avx:                    bool,
    /// Whether they include AVX512F, so that a 64-byte vector result comes
    /// back whole in `%zmm0` (`isel/calls.rs`).
    pub(crate) avx512:                 bool,
    /// Whether they include FMA, so that a fused multiply-add is one
    /// instruction rather than a call of `fmaf` or `fma`.
    pub(crate) fma:                    bool,
    /// Whether a dense `switch` may jump through a table
    /// (`isel/switch.rs`); `-fno-jump-tables` clears it. GCC manual, "Code
    /// Gen Options".
    pub(crate) jump_tables:            bool,
    /// `-fsplit-stack`: the prologue checks the stack limit
    /// ([`crate::ir::split_stack`]).
    pub(crate) split_stack:            bool,
}

/// How the selector represents an IR value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ValueKind {
    /// Not classified: defined in an unreachable block.
    Unknown,
    /// Held in a virtual register.
    Reg(VReg),
    /// A constant, masked to its type's width.
    Const(u64),
    /// An `i128`, `f80` or `f128` in two virtual registers, low half
    /// first; an `f80`'s high register holds its sign and exponent in the
    /// low 16 bits.
    Pair(VReg, VReg),
    /// An `i128`, `f80` or `f128` constant.
    Wide(u128),
    /// An address: a frame slot or symbol plus a byte offset.
    Addr(AddrBase, i64),
}

/// What a constant address is relative to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AddrBase {
    Slot(u32),
    Symbol(Symbol),
}

/// The selection state of one function.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each mirrors an independent option of `SelectOptions`."
)]
pub(super) struct Selector<'a, 'm, 'ir> {
    pub(super) module:                 &'m Module<'ir>,
    pub(super) function:               &'m Function<'ir>,
    pub(super) body:                   &'m Body<'ir>,
    pub(super) signature:              Signature<'ir>,
    pub(super) conv:                   CallConv,
    pub(super) target:                 Target,
    /// The `-ftls-model`: local-exec also reaches declared thread-locals
    /// at a link-time offset.
    pub(super) tls_model:              TlsModel,
    /// Whether the code is for a shared library ([`SelectOptions::pic`]).
    pub(super) pic:                    bool,
    /// Whether an indirect call may reach a function that returns twice.
    pub(super) indirect_returns_twice: bool,
    pub(super) arena:                  &'a Bump,
    pub(super) func:                   MFunction<'a>,
    /// What the instructions being selected are for, if the function tracks
    /// that.
    pub(super) source:                 InstSource,
    /// Each value's representation.
    pub(super) values:                 ArenaVec<'a, ValueKind>,
    /// Each value's number of uses in reachable code.
    pub(super) uses:                   ArenaVec<'a, u32>,
    /// How many of those are the condition of a `brif` or `select`.
    pub(super) conditions:             ArenaVec<'a, u32>,
    /// Instructions with nothing to emit at their position: leaves,
    /// aliases, and compares fused into their user.
    pub(super) skipped:                ArenaVec<'a, bool>,
    /// Compares fused into their user.
    pub(super) fused:                  ArenaVec<'a, bool>,
    /// Each reachable IR block's machine block.
    pub(super) block_map:              ArenaVec<'a, Option<MBlock>>,
    /// The block instructions are appended to.
    pub(super) current:                MBlock,
    /// How `return` hands back a structure result.
    pub(super) result:                 calls::ResultArea,
    /// What `va_start` stores, prepared by the entry sequence.
    pub(super) va_start:               calls::VaStart,
    /// For each labeled IR block, the block its address names and where
    /// its incoming registers start in [`Self::incoming`].
    pub(super) labeled:                ArenaVec<'a, Option<edges::LabelTarget>>,
    /// The registers an `indirect_br` assigns a labeled block's parameters
    /// through, one per parameter, in block order.
    pub(super) incoming:               ArenaVec<'a, ValueKind>,
    /// The frame slot of [`Self::scratch`], once a sequence needs it.
    pub(super) scratch:                Option<u32>,
    /// The frame slot of the function's `apply_args` block, which the
    /// entry sequence fills.
    pub(super) apply_args:             Option<u32>,
    /// The symbols indexed operands use as a base, with the register the
    /// entry block loads each address into.
    pub(super) bases:                  ArenaVec<'a, (Symbol, Reg)>,
    /// [`SelectOptions::avx`].
    pub(super) avx:                    bool,
    /// [`SelectOptions::avx512`].
    pub(super) avx512:                 bool,
    /// [`SelectOptions::fma`].
    pub(super) fma:                    bool,
    /// [`SelectOptions::jump_tables`].
    pub(super) jump_tables:            bool,
    /// While a `switch` is selected, for each IR block the number of the
    /// latest edge block made for an edge to it, plus one, or zero
    /// (`switch.rs`). Empty until a switch passes arguments.
    pub(super) switch_edges:           ArenaVec<'a, u32>,
    /// While a jump table is made, for each machine block its index among
    /// the table's targets, plus one, or zero (`switch.rs`).
    pub(super) table_targets:          ArenaVec<'a, u32>,
    /// The IR block being selected.
    pub(super) ir_block:               Block,
    /// The bytes of stack arguments the function receives, which a sibling
    /// call's own may not exceed (`sibling.rs`).
    pub(super) incoming_bytes:         u32,
    /// The call just selected was a sibling call, which the `return` after
    /// it ends the block with already.
    pub(super) sibling:                bool,
    /// The function checks the stack limit under `-fsplit-stack`, so its
    /// dynamic allocations and variable arguments may be on another stack
    /// segment ([`MFunction::split_stack`]).
    pub(super) split_stack:            bool,
}

impl<'a, 'm, 'ir> Selector<'a, 'm, 'ir> {
    fn new(
        module: &'m Module<'ir>,
        function: &'m Function<'ir>,
        body: &'m Body<'ir>,
        target: Target,
        tls_model: TlsModel,
        arena: &'a Bump,
    ) -> Self {
        Self {
            module,
            function,
            body,
            signature: module.signature(function.signature),
            conv: CallConv::of(target),
            target,
            tls_model,
            pic: false,
            indirect_returns_twice: false,
            arena,
            func: MFunction::new_in(arena),
            source: InstSource::Entry,
            values: filled(arena, body.value_count(), ValueKind::Unknown),
            uses: filled(arena, body.value_count(), 0),
            conditions: filled(arena, body.value_count(), 0),
            skipped: filled(arena, body.inst_count(), false),
            fused: filled(arena, body.inst_count(), false),
            block_map: filled(arena, body.block_count(), None),
            current: MBlock::new(0),
            result: calls::ResultArea::None,
            va_start: calls::VaStart::None,
            labeled: filled(arena, body.block_count(), None),
            incoming: ArenaVec::new_in(arena),
            scratch: None,
            apply_args: None,
            bases: ArenaVec::new_in(arena),
            avx: false,
            avx512: false,
            fma: false,
            jump_tables: true,
            switch_edges: ArenaVec::new_in(arena),
            table_targets: ArenaVec::new_in(arena),
            ir_block: Block::new(0),
            incoming_bytes: 0,
            sibling: false,
            split_stack: false,
        }
    }

    /// Appends an instruction to the current block.
    pub(super) fn emit(&mut self, inst: MInst) {
        let block = &mut self.func.blocks[self.current.index()];
        block.insts.push(inst);
        if self.func.tracks_sources {
            block.sources.push(self.source);
        }
    }

    pub(super) fn ty(&self, value: Value) -> Type {
        self.body.value_type(value)
    }

    pub(super) fn kind(&self, value: Value) -> ValueKind {
        self.values[value.index()]
    }

    /// Classifies the parameters and results of one block whose operands'
    /// definitions are already classified.
    fn classify_block(&mut self, block: Block) {
        for &param in self.body.block_params(block) {
            let kind = self.fresh(self.ty(param));
            self.values[param.index()] = kind;
        }
        for &inst in self.body.block_insts(block) {
            let Some(result) = self.body.inst_result(inst) else {
                continue;
            };
            let kind = self.classify(inst);
            self.skipped[inst.index()] = kind.is_some();
            let kind = match kind {
                | Some(kind) => kind,
                | None => self.fresh(self.ty(result)),
            };
            self.values[result.index()] = kind;
        }
    }

    /// Fresh registers for a value of `ty`: a pair for `i128`, `f80` and
    /// `f128`.
    fn fresh(&mut self, ty: Type) -> ValueKind {
        if is_pair(ty) {
            ValueKind::Pair(self.func.vreg(), self.func.vreg())
        } else {
            ValueKind::Reg(self.func.vreg_of(class_of(ty)))
        }
    }

    /// Whether [`Self::classify_wide`] classifies an instruction: one with
    /// a pair result, or a conversion from a pair.
    fn is_wide(&self, ty: Type, data: InstData) -> bool {
        is_pair(ty) || matches!(data, InstData::Unary { arg, .. } if is_pair(self.ty(arg)))
    }

    /// [`Self::classify`] for the instructions [`Self::is_wide`] accepts.
    fn classify_wide(&self, ty: Type, data: InstData) -> Option<ValueKind> {
        match data {
            | InstData::Const { bits, .. } if is_pair(ty) =>
                Some(ValueKind::Wide(u128::from(bits.get()))),
            | InstData::WideConst { constant, .. } if is_pair(ty) =>
                Some(ValueKind::Wide(self.body.constant(constant))),
            | InstData::Nullary {
                opcode: Opcode::Poison,
                ..
            } if is_pair(ty) => Some(ValueKind::Wide(0)),
            | InstData::Unary { opcode, arg, .. } if is_pair(ty) || is_pair(self.ty(arg)) => {
                let from = self.ty(arg);
                match (opcode, self.kind(arg)) {
                    | (_, ValueKind::Unknown) => None,
                    | (Opcode::Freeze, kind) => Some(kind),
                    // `i128` and `f128` bits in the same pair.
                    | (Opcode::Bitcast, kind) if is_pair(ty) && is_pair(from) => Some(kind),
                    | (Opcode::Zext | Opcode::Ptrtoint, ValueKind::Const(bits)) =>
                        Some(ValueKind::Wide(wide::widen(bits, from, false))),
                    | (Opcode::Sext, ValueKind::Const(bits)) =>
                        Some(ValueKind::Wide(wide::widen(bits, from, true))),
                    | (Opcode::Trunc | Opcode::Inttoptr, ValueKind::Wide(bits)) => {
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "Truncation keeps the low bits."
                        )]
                        let low = bits as u64;
                        Some(ValueKind::Const(low & mask(ty)))
                    },
                    | (Opcode::Trunc | Opcode::Inttoptr, ValueKind::Pair(low, _))
                        if ty != Type::I1 =>
                        Some(ValueKind::Reg(low)),
                    | _ => None,
                }
            },
            | _ => None,
        }
    }

    /// The representation of an instruction's result when it needs no code
    /// of its own: a leaf or an alias. `None` means it gets a register.
    fn classify(&self, inst: Inst) -> Option<ValueKind> {
        let ty = self.ty(self.body.inst_result(inst)?);
        let data = *self.body.inst(inst);
        if self.is_wide(ty, data) {
            return self.classify_wide(ty, data);
        }
        Some(match data {
            | InstData::Const { bits, .. } => ValueKind::Const(bits.get() & mask(ty)),
            // An unanswered constant query is false, as in the other back
            // ends (`optimizer::resolve_constant_queries`).
            | InstData::Nullary {
                opcode: Opcode::Null | Opcode::Poison,
                ..
            }
            | InstData::IsConstant { .. } => ValueKind::Const(0),
            // An over-aligned object's address is computed.
            | InstData::StackAddr { slot } if self.body.stack_slot(slot).align.bytes() > 16 =>
                return None,
            | InstData::StackAddr { slot } => ValueKind::Addr(AddrBase::Slot(slot.as_u32()), 0),
            // A thread-local address differs per thread: it is computed.
            | InstData::GlobalAddr { global } if self.module.global(global).thread_local =>
                return None,
            | InstData::GlobalAddr { global } =>
                ValueKind::Addr(AddrBase::Symbol(Symbol::Global(global)), 0),
            | InstData::FuncAddr { func } =>
                ValueKind::Addr(AddrBase::Symbol(Symbol::Function(func)), 0),
            | InstData::Binary {
                opcode: Opcode::PtrAdd,
                args: [base, offset],
                ..
            } => match (self.kind(base), self.kind(offset)) {
                | (ValueKind::Addr(base, disp), ValueKind::Const(offset)) =>
                    ValueKind::Addr(base, disp.wrapping_add(offset.cast_signed())),
                | (ValueKind::Const(base), ValueKind::Const(offset)) =>
                    ValueKind::Const(base.wrapping_add(offset)),
                | _ => return None,
            },
            | InstData::IntCompare {
                cond,
                ty: operand,
                args: [lhs, rhs],
            } => match (self.kind(lhs), self.kind(rhs)) {
                | (ValueKind::Const(lhs), ValueKind::Const(rhs)) =>
                    ValueKind::Const(u64::from(compare(cond, operand, lhs, rhs))),
                | _ => return None,
            },
            // A size hint for `object_size` is its pointer.
            | InstData::Binary {
                opcode: Opcode::Subobject | Opcode::Allocated,
                args: [base, _],
                ..
            } => match self.kind(base) {
                | ValueKind::Unknown => return None,
                | kind => kind,
            },
            // The middle end answers every query before a back end runs
            // (`optimizer::resolve_object_sizes`); one left in text gets the
            // answer for an unknown object, as the other back ends give it.
            | InstData::ObjectSize { query, .. } => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The answer is a mask of at most 64 bits."
                )]
                let bits = query.unknown(ty) as u64;
                ValueKind::Const(bits)
            },
            | InstData::Unary { opcode, arg, .. } => {
                let from = self.ty(arg);
                match (opcode, self.kind(arg)) {
                    | (_, ValueKind::Unknown) => return None,
                    | (Opcode::Freeze, kind) => kind,
                    | (Opcode::Zext | Opcode::Inttoptr, ValueKind::Const(bits)) =>
                        ValueKind::Const(bits & mask(from) & mask(ty)),
                    | (Opcode::Sext, ValueKind::Const(bits)) =>
                        ValueKind::Const(sign_extend(bits, from) & mask(ty)),
                    | (
                        Opcode::Trunc | Opcode::Ptrtoint | Opcode::Bitcast,
                        ValueKind::Const(bits),
                    ) => ValueKind::Const(bits & mask(ty)),
                    // Conversions that keep every bit the result has, in
                    // the same register class. An `i1` result must be
                    // canonical, which a wider value's register is not.
                    | (Opcode::Trunc | Opcode::Ptrtoint | Opcode::Bitcast, kind)
                        if ty != Type::I1 && class_of(ty) == class_of(from) =>
                        kind,
                    | (Opcode::Inttoptr, kind) if from.bits() == 64 => kind,
                    | (Opcode::Zext, kind @ ValueKind::Reg(_)) if from == Type::I1 => kind,
                    // A narrow load already zero-extends its register.
                    | (Opcode::Zext, kind @ ValueKind::Reg(_)) if self.loaded(arg) => kind,
                    | _ => return None,
                }
            },
            | _ => return None,
        })
    }

    /// Whether `value` is the result of a non-float load of 32 bits or
    /// fewer, whose register the selector zero-extends to 64 bits.
    fn loaded(&self, value: Value) -> bool {
        let ValueDef::Result(inst) = self.body.value_def(value) else {
            return false;
        };
        matches!(
            *self.body.inst(inst),
            InstData::Load {
                ty: Type::I8 | Type::I16 | Type::I32,
                ..
            }
        )
    }

    /// Counts the uses of every value in one reachable block.
    fn count_uses(&mut self, block: Block) {
        for &inst in self.body.block_insts(block) {
            let uses = &mut self.uses;
            self.body
                .visit_operands(inst, |value| uses[value.index()] += 1);
            if let InstData::Brif { cond, .. }
            | InstData::Select {
                args: [cond, ..], ..
            } = *self.body.inst(inst)
            {
                self.conditions[cond.index()] += 1;
            }
        }
    }

    /// Skips the assumptions of `block`, which are the optimizer's alone,
    /// and the instructions without effects that only compute their
    /// conditions, so that code is the same as without them.
    /// MSVC extension: Microsoft Learn, "__assume".
    fn drop_assumptions(&mut self, block: Block) {
        for &inst in self.body.block_insts(block) {
            let InstData::Unary {
                opcode: Opcode::Assume,
                arg,
                ..
            } = *self.body.inst(inst)
            else {
                continue;
            };
            self.skipped[inst.index()] = true;
            let mut released = ArenaVec::new_in(self.arena);
            released.push(arg);
            while let Some(value) = released.pop() {
                self.uses[value.index()] -= 1;
                let ValueDef::Result(definition) = self.body.value_def(value) else {
                    continue;
                };
                // An instruction its users fold in is skipped already, and
                // its operands are theirs to release.
                if self.uses[value.index()] == 0
                    && Self::without_effects(self.body.inst(definition))
                {
                    self.skipped[definition.index()] = true;
                    self.body
                        .visit_operands(definition, |operand| released.push(operand));
                }
            }
        }
    }

    /// Whether skipping `data` changes nothing but the value it defines.
    fn without_effects(data: &InstData) -> bool {
        match *data {
            | InstData::Binary { opcode, .. } => opcode != Opcode::VaCopy,
            | InstData::Unary { opcode, .. } =>
                opcode == Opcode::Fneg
                    || opcode == Opcode::Freeze
                    || opcode.is_conversion()
                    || opcode.is_bit_unary(),
            | InstData::Load { flags, .. } => !flags.contains(InstFlags::VOLATILE),
            | InstData::IntCompare { .. }
            | InstData::FloatCompare { .. }
            | InstData::Select { .. }
            | InstData::Const { .. }
            | InstData::WideConst { .. }
            | InstData::StackAddr { .. }
            | InstData::GlobalAddr { .. }
            | InstData::FuncAddr { .. } => true,
            | _ => false,
        }
    }

    /// Marks the compares of `block` whose every use is the condition of
    /// a `brif` or `select`; each user emits the comparison itself.
    fn find_fusions(&mut self, block: Block) {
        for &compare in self.body.block_insts(block) {
            if !matches!(self.body.inst(compare), InstData::IntCompare { .. })
                || self.skipped[compare.index()]
            {
                continue;
            }
            let Some(result) = self.body.inst_result(compare) else {
                continue;
            };
            let uses = self.uses[result.index()];
            if uses > 0 && self.conditions[result.index()] == uses {
                self.fused[compare.index()] = true;
                self.skipped[compare.index()] = true;
            }
        }
    }

    /// Selects one instruction at the end of the current block.
    fn instruction(&mut self, inst: Inst) -> Result<(), Construct> {
        if self.skipped[inst.index()] {
            return Ok(());
        }
        let data = *self.body.inst(inst);
        let result = self.body.inst_result(inst);
        let opcode = data.opcode();
        match data {
            | InstData::Binary {
                ty: Type::F80,
                args,
                ..
            } => {
                let dst = self.result_pair(inst);
                self.x87_binary(opcode, dst, args)?;
            },
            | InstData::Binary {
                ty: Type::F128,
                args,
                ..
            } => {
                let dst = self.result_pair(inst);
                self.quad_binary(opcode, dst, args)?;
            },
            | InstData::FloatCompare {
                cond,
                flags,
                ty: Type::F80,
                args,
            } => {
                let dst = self.result_reg(result);
                self.x87_compare(cond, flags.contains(InstFlags::SIGNALING), dst, args);
            },
            | InstData::FloatCompare {
                cond,
                flags,
                ty: Type::F128,
                args,
            } => {
                let dst = self.result_reg(result);
                self.quad_compare(cond, flags.contains(InstFlags::SIGNALING), dst, args);
            },
            | InstData::Binary {
                ty: Type::I128,
                args,
                ..
            } => self.wide_binary(inst, opcode, args)?,
            | InstData::Select { ty, args } if is_pair(ty) => {
                let dst = self.result_pair(inst);
                self.wide_select(dst, args);
            },
            | InstData::Unary { opcode, ty, arg }
                if ty.half_format().is_some() || self.ty(arg).half_format().is_some() =>
                self.half_conversion(inst, opcode, ty, arg)?,
            | InstData::Unary { opcode, ty, arg } if wide_float(ty, self.ty(arg)) =>
                self.wide_float_unary(inst, opcode, ty, arg)?,
            | InstData::Unary {
                opcode:
                    opcode @ (Opcode::Popcount
                    | Opcode::Clz
                    | Opcode::ClzDefined
                    | Opcode::Ctz
                    | Opcode::CtzDefined),
                ty: Type::I128,
                arg,
            } => self.wide_bit_count(inst, opcode, arg),
            | InstData::Unary { opcode, ty, arg }
                if ty == Type::I128 || self.ty(arg) == Type::I128 =>
                self.wide_conversion(inst, opcode, ty, arg)?,
            | InstData::DynAlloca { size, align, .. } => {
                let dst = self.result_reg(result);
                self.dyn_alloca(dst, size, align);
            },
            | InstData::Nullary {
                opcode: Opcode::StackSave,
                ..
            } => {
                let dst = self.result_reg(result);
                self.stack_save(dst);
            },
            | InstData::Unary {
                opcode: Opcode::StackRestore,
                arg,
                ..
            } => self.stack_restore(arg),
            | InstData::Unary {
                opcode: Opcode::SetRounding,
                arg,
                ..
            } => self.set_rounding(arg),
            | InstData::Unary {
                opcode: Opcode::RestoreRounding,
                arg,
                ..
            } => self.restore_rounding(arg),
            | InstData::Unary {
                opcode: Opcode::SjljSetjmp,
                arg,
                ..
            } => {
                let dst = self.result_reg(result);
                self.builtin_setjmp(dst, arg);
            },
            | InstData::Unary {
                opcode: Opcode::SjljLongjmp,
                arg,
                ..
            } => self.builtin_longjmp(arg),
            | InstData::Nullary {
                opcode: Opcode::ApplyArgs,
                ..
            } => {
                let dst = self.result_reg(result);
                self.apply_args(dst);
            },
            | InstData::Apply {
                args: [callee, block, size],
            } => {
                let dst = self.result_reg(result);
                self.apply(dst, callee, block, size);
            },
            | InstData::Unary {
                opcode: Opcode::ApplyReturn,
                arg,
                ..
            } => self.apply_return(arg),
            // An x86-64 trampoline is called through its storage.
            | InstData::Unary {
                opcode: Opcode::AdjustTrampoline,
                arg,
                ..
            } => {
                let dst = self.result_reg(result);
                let src = self.reg(arg);
                self.copy(dst, src);
            },
            | InstData::Binary { ty, args, .. } if opcode.is_float_binary() => {
                let dst = self.result_reg(result);
                self.float_binary(opcode, ty, dst, args)?;
            },
            | InstData::Binary {
                opcode: Opcode::VaCopy,
                args: [dst, src],
                ..
            } => self.va_copy(dst, src),
            | InstData::Unary {
                opcode: Opcode::VaStart,
                arg,
                ..
            } => self.va_start(arg),
            // `va_end` has nothing to release, and an assumption is the
            // optimizer's alone.
            | InstData::Unary {
                opcode: Opcode::VaEnd | Opcode::Assume,
                ..
            } => {},
            | InstData::FloatCompare {
                cond,
                flags,
                ty,
                args,
            } => {
                let dst = self.result_reg(result);
                self.float_compare(cond, flags.contains(InstFlags::SIGNALING), ty, dst, args);
            },
            | InstData::Binary { ty, args, .. } => {
                let dst = self.result_reg(result);
                match opcode {
                    | Opcode::Iadd => self.alu(AluOp::Add, ty, dst, args, true),
                    | Opcode::Isub => self.alu(AluOp::Sub, ty, dst, args, false),
                    | Opcode::And => self.alu(AluOp::And, ty, dst, args, true),
                    | Opcode::Or => self.alu(AluOp::Or, ty, dst, args, true),
                    | Opcode::Xor => self.alu(AluOp::Xor, ty, dst, args, true),
                    | Opcode::Imul => self.multiply(ty, dst, args),
                    | Opcode::Sdiv => self.divide(true, false, ty, dst, args),
                    | Opcode::Udiv => self.divide(false, false, ty, dst, args),
                    | Opcode::Srem => self.divide(true, true, ty, dst, args),
                    | Opcode::Urem => self.divide(false, true, ty, dst, args),
                    | Opcode::Shl => self.shift(ShiftOp::Shl, ty, dst, args),
                    | Opcode::Lshr => self.shift(ShiftOp::Shr, ty, dst, args),
                    | Opcode::Ashr => self.shift(ShiftOp::Sar, ty, dst, args),
                    | Opcode::PtrAdd => self.pointer_add(inst, dst, args),
                    | Opcode::Subobject | Opcode::Allocated => {
                        let src = self.reg(args[0]);
                        self.copy(dst, src);
                    },
                    | Opcode::UaddOverflow => self.add_overflow(ty, dst, args),
                    | Opcode::UmulOverflow => self.mul_overflow(ty, dst, args),
                    | _ => return Err(Construct::Opcode(opcode)),
                }
            },
            | InstData::IntCompare { cond, ty, args } => {
                let dst = self.result_reg(result);
                let cond = self.compare(cond, ty, args);
                self.set_condition(cond, dst);
            },
            | InstData::Select { ty, args } if ty.is_float() => {
                let dst = self.result_reg(result);
                self.float_select(ty, dst, args);
            },
            | InstData::Select { ty, args } => {
                let dst = self.result_reg(result);
                self.select(ty, dst, args);
            },
            | InstData::Unary {
                opcode: Opcode::Fneg,
                ty,
                arg,
            } => {
                let dst = self.result_reg(result);
                self.float_negate(ty, dst, arg);
            },
            | InstData::Unary { opcode, ty, arg } if ty.is_float() || self.ty(arg).is_float() => {
                let dst = self.result_reg(result);
                if opcode == Opcode::Freeze {
                    let src = self.reg(arg);
                    self.copy(dst, src);
                } else {
                    self.float_conversion(opcode, ty, dst, arg)?;
                }
            },
            | InstData::Unary { opcode, ty, arg } => {
                let dst = self.result_reg(result);
                self.unary(opcode, ty, dst, arg)?;
            },
            | InstData::Load { .. } | InstData::Store { .. } | InstData::MemoryRange { .. } =>
                self.memory(inst, data)?,
            | InstData::Atomic { .. } => self.atomic(inst, data),
            | InstData::Call { .. } | InstData::CallIndirect { .. } => self.call(inst, data)?,
            | InstData::InlineAsm { .. } => self.inline_asm(data)?,
            | InstData::Intrinsic {
                intrinsic,
                immediate,
                args,
            } => self.intrinsic(intrinsic, immediate, self.body.value_list(args), result),
            | InstData::Nullary {
                opcode: Opcode::Trap,
                ..
            } => self.emit(MInst::Ud2),
            | InstData::Nullary {
                opcode: Opcode::DebugTrap,
                ..
            } => self.emit(MInst::Int3),
            | InstData::Nullary {
                opcode: Opcode::GetRounding,
                ..
            } => {
                let dst = self.result_reg(result);
                self.flt_rounds(dst);
            },
            | InstData::Nullary {
                opcode: Opcode::SaveRounding,
                ..
            } => {
                let dst = self.result_reg(result);
                self.save_rounding(dst);
            },
            | InstData::Nullary {
                opcode: Opcode::DenormalsAreZero,
                ..
            } => {
                let dst = self.result_reg(result);
                self.denormals_are_zero(dst);
            },
            // `rdtsc` writes the counter's halves to `%edx:%eax`, whose
            // 32-bit writes clear the upper halves. Intel SDM Vol. 2B,
            // "RDTSC".
            | InstData::Nullary {
                opcode: Opcode::ReadTimestamp,
                ..
            } => {
                self.emit(MInst::Rdtsc);
                let high = self.vreg();
                self.copy(high, Reg::Phys(PReg::Rdx));
                let dst = self.result_reg(result);
                self.copy(dst, Reg::Phys(PReg::Rax));
                self.shift_imm(ShiftOp::Shl, Width::B64, high, 32);
                self.emit(MInst::Alu {
                    op: AluOp::Or,
                    width: Width::B64,
                    dst,
                    src: Operand::Reg(high),
                });
            },
            // GNU extension: GCC manual, "Getting the Return or Frame
            // Address of a Function", level 0.
            | InstData::Nullary {
                opcode: Opcode::ReturnAddress,
                ..
            } => {
                let dst = self.result_reg(result);
                self.emit(MInst::Mov {
                    width: Width::B64,
                    dst,
                    src: Operand::Mem(Mem::new(Base::Frame(FrameObject::ReturnAddress), 0)),
                });
            },
            | InstData::Nullary {
                opcode: Opcode::FrameAddress,
                ..
            } => {
                let dst = self.result_reg(result);
                self.func.first_push = Some(PReg::Rbp);
                self.emit(MInst::Lea {
                    dst,
                    addr: Mem::new(Base::Frame(FrameObject::FrameAddress), 0),
                });
            },
            | InstData::GlobalAddr { global } => {
                let dst = self.result_reg(result);
                self.thread_local_address(dst, global);
            },
            | InstData::StackAddr { slot } => {
                let dst = self.result_reg(result);
                let align = self.body.stack_slot(slot).align.bytes();
                self.over_aligned_address(dst, slot.as_u32(), align);
            },
            | InstData::BlockAddr { label } => {
                let dst = self.result_reg(result);
                self.emit(MInst::Lea {
                    dst,
                    addr: Mem::new(Base::Label(label.as_u32()), 0),
                });
            },
            | InstData::LandingPad => self.landing_pad(),
            | InstData::Jump { .. }
            | InstData::Brif { .. }
            | InstData::Switch { .. }
            | InstData::Return { .. }
            | InstData::IndirectBr { .. }
            | InstData::Try { .. }
            | InstData::Resume { .. }
            | InstData::Unreachable => self.terminator(data)?,
            | _ => return Err(Construct::Opcode(opcode)),
        }
        Ok(())
    }

    /// The register an instruction's result was classified into.
    pub(super) fn result_reg(&self, result: Option<Value>) -> Reg {
        match result.map(|value| self.kind(value)) {
            | Some(ValueKind::Reg(vreg)) => Reg::Virt(vreg),
            | _ => unreachable!("an instruction with code has a register result"),
        }
    }

    /// A fresh virtual register.
    pub(super) fn vreg(&mut self) -> Reg {
        Reg::Virt(self.func.vreg())
    }

    /// A fresh virtual register for a value of `ty`.
    pub(super) fn vreg_for(&mut self, ty: Type) -> Reg {
        Reg::Virt(self.func.vreg_of(class_of(ty)))
    }

    /// `dst ← src` as a whole-register copy of their class, hinting both
    /// sides together.
    pub(super) fn copy(&mut self, dst: Reg, src: Reg) {
        if let Reg::Virt(vreg) = dst {
            self.func.hint(vreg, src);
        }
        if let Reg::Virt(vreg) = src {
            self.func.hint(vreg, dst);
        }
        let inst = match self.func.class(dst) {
            | RegClass::Gpr => MInst::Mov {
                width: Width::B64,
                dst,
                src: Operand::Reg(src),
            },
            | RegClass::Xmm => MInst::XMov {
                width: Width::B64,
                dst,
                src: Operand::Reg(src),
            },
        };
        self.emit(inst);
    }

    /// The value in a register, materializing a leaf into a fresh one.
    pub(super) fn reg(&mut self, value: Value) -> Reg {
        match self.kind(value) {
            | ValueKind::Reg(vreg) => Reg::Virt(vreg),
            | ValueKind::Const(bits) => {
                let ty = self.ty(value);
                let dst = self.vreg_for(ty);
                self.constant(dst, bits, ty);
                dst
            },
            | ValueKind::Addr(base, disp) => {
                let dst = self.vreg();
                self.address_into(dst, base, disp);
                dst
            },
            // Only reachable code is selected, and it uses only reachable
            // definitions; any register will do for the rest. `i128` values
            // are read as pairs, never through here.
            | ValueKind::Unknown | ValueKind::Pair(..) | ValueKind::Wide(_) =>
                self.vreg_for(self.ty(value)),
        }
    }

    /// `dst ← bits` for a constant of type `ty`.
    pub(super) fn constant(&mut self, dst: Reg, bits: u64, ty: Type) {
        if ty.is_float() {
            self.float_constant(dst, bits, ty);
            return;
        }
        let signed = bits.cast_signed();
        if ty.bits() <= 32 || u32::try_from(bits).is_ok() {
            // A 32-bit move clears the upper half.
            self.emit(MInst::Mov {
                width: Width::B32,
                dst,
                src: Operand::Imm(low32(bits)),
            });
        } else if let Ok(imm) = i32::try_from(signed) {
            self.emit(MInst::Mov {
                width: Width::B64,
                dst,
                src: Operand::Imm(imm),
            });
        } else {
            self.emit(MInst::MovImm64 { dst, imm: signed });
        }
    }

    /// A source operand of an operation at `width`: an immediate when the
    /// value is a constant the instruction can encode.
    pub(super) fn operand(&mut self, value: Value, width: Width) -> Operand {
        match self.kind(value) {
            | ValueKind::Const(bits) => match immediate(bits, width) {
                | Some(imm) => Operand::Imm(imm),
                | None => Operand::Reg(self.reg(value)),
            },
            | _ => Operand::Reg(self.reg(value)),
        }
    }

    /// `dst = lhs op rhs` in two-address form, at least 32 bits wide.
    fn alu(&mut self, op: AluOp, ty: Type, dst: Reg, [lhs, rhs]: [Value; 2], commutes: bool) {
        let width = op_width(ty);
        let (lhs, rhs) = if commutes
            && matches!(self.kind(lhs), ValueKind::Const(_))
            && !matches!(self.kind(rhs), ValueKind::Const(_))
        {
            (rhs, lhs)
        } else {
            (lhs, rhs)
        };
        let lhs = self.reg(lhs);
        let rhs = self.operand(rhs, width);
        self.copy(dst, lhs);
        self.emit(MInst::Alu {
            op,
            width,
            dst,
            src: rhs,
        });
        if ty == Type::I1 && matches!(op, AluOp::Add | AluOp::Sub) {
            self.canonical_bool(dst);
        }
    }

    /// `dst = base + offset` for a `ptr_add`: one `lea` of the address its
    /// chain folds into, else an addition.
    fn pointer_add(&mut self, inst: Inst, dst: Reg, args: [Value; 2]) {
        let value = self.body.inst_result(inst).expect("a ptr_add has a result");
        if let Some(addr) = self.folded_address(value) {
            self.emit(MInst::Lea { dst, addr });
            return;
        }
        self.alu(AluOp::Add, Type::I64, dst, args, true);
    }

    /// `dst = lhs * rhs`, with the three-operand form for a constant.
    fn multiply(&mut self, ty: Type, dst: Reg, [lhs, rhs]: [Value; 2]) {
        let width = op_width(ty);
        let (lhs, rhs) = if matches!(self.kind(lhs), ValueKind::Const(_)) {
            (rhs, lhs)
        } else {
            (lhs, rhs)
        };
        if let Operand::Imm(imm) = self.operand(rhs, width) {
            let src = self.reg(lhs);
            // A power of two is a shift; the low bits are the same.
            if imm > 1 && imm.count_ones() == 1 {
                self.copy(dst, src);
                #[expect(clippy::cast_possible_truncation, reason = "The exponent is below 32.")]
                let count = imm.trailing_zeros() as u8;
                self.shift_imm(ShiftOp::Shl, width, dst, count);
                if ty == Type::I1 {
                    self.canonical_bool(dst);
                }
                return;
            }
            // A 64-bit product by 3, 5 or 9 is one `lea` of the value and
            // its scaled self.
            if width == Width::B64 && matches!(imm, 3 | 5 | 9) {
                self.emit(MInst::Lea {
                    dst,
                    addr: Mem {
                        base:  Base::Reg(src),
                        index: Some(Index {
                            reg:   src,
                            #[expect(clippy::cast_possible_truncation, reason = "At most 8.")]
                            #[expect(clippy::cast_sign_loss, reason = "The factor is positive.")]
                            scale: (imm - 1) as u8,
                        }),
                        disp:  0,
                    },
                });
                return;
            }
            self.emit(MInst::Imul3 {
                width,
                dst,
                src,
                imm,
            });
            return;
        }
        self.alu(AluOp::Imul, ty, dst, [lhs, rhs], true);
    }

    /// Division and remainder through `%rdx:%rax`; narrow operands are
    /// extended to 32 bits first, by their signedness.
    fn divide(
        &mut self,
        signed: bool,
        remainder: bool,
        ty: Type,
        dst: Reg,
        [lhs, rhs]: [Value; 2],
    ) {
        if let ValueKind::Const(bits) = self.kind(rhs)
            && self.divide_by_power_of_two(signed, remainder, ty, dst, lhs, bits)
        {
            return;
        }
        let width = op_width(ty);
        let lhs = self.extended(lhs, signed);
        let divisor = self.extended(rhs, signed);
        self.emit(MInst::Mov {
            width: Width::B64,
            dst:   Reg::Phys(PReg::Rax),
            src:   Operand::Reg(lhs),
        });
        if signed {
            self.emit(MInst::SignExtendAx { width });
        } else {
            self.emit(MInst::Mov {
                width: Width::B32,
                dst:   Reg::Phys(PReg::Rdx),
                src:   Operand::Imm(0),
            });
        }
        self.emit(MInst::Div {
            signed,
            width,
            divisor,
        });
        let result = if remainder { PReg::Rdx } else { PReg::Rax };
        self.copy(dst, Reg::Phys(result));
    }

    /// Division and remainder by a positive power of two `2^k`, which need
    /// no `div`: unsigned ones shift or mask; a signed one first adds `2^k -
    /// 1` to a negative dividend (the sign shifted down), so the quotient
    /// rounds toward zero as `sdiv` does, and its remainder subtracts the
    /// rounded-down multiple. Whether it applied: an immediate that does
    /// not fit falls back to `div`.
    fn divide_by_power_of_two(
        &mut self,
        signed: bool,
        remainder: bool,
        ty: Type,
        dst: Reg,
        lhs: Value,
        bits: u64,
    ) -> bool {
        let divisor = if signed {
            sign_extend(bits, ty)
        } else {
            bits & mask(ty)
        };
        if ty == Type::I1 || divisor == 0 || !divisor.is_power_of_two() || divisor.cast_signed() < 0
        {
            return false;
        }
        let width = op_width(ty);
        #[expect(clippy::cast_possible_truncation, reason = "The exponent is below 64.")]
        let k = divisor.trailing_zeros() as u8;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Widths are at most 64 bits."
        )]
        let bits_of_width = width.bits() as u8;
        let low_mask = i32::try_from(divisor - 1).ok();
        let multiple_mask = i32::try_from(-divisor.cast_signed()).ok();
        match (signed, remainder) {
            | (false, false) => {
                let x = self.extended(lhs, false);
                self.copy(dst, x);
                if k > 0 {
                    self.shift_imm(ShiftOp::Shr, width, dst, k);
                }
            },
            | (false, true) => {
                let Some(low_mask) = low_mask else {
                    return false;
                };
                let x = self.extended(lhs, false);
                self.copy(dst, x);
                self.emit(MInst::Alu {
                    op: AluOp::And,
                    width,
                    dst,
                    src: Operand::Imm(low_mask),
                });
            },
            | (true, _) if k == 0 =>
                if remainder {
                    self.emit(MInst::Mov {
                        width: Width::B32,
                        dst,
                        src: Operand::Imm(0),
                    });
                } else {
                    let x = self.extended(lhs, true);
                    self.copy(dst, x);
                },
            | (true, _) => {
                if remainder && multiple_mask.is_none() {
                    return false;
                }
                let x = self.extended(lhs, true);
                // bias = 2^k - 1 for a negative dividend, else 0.
                let biased = self.vreg();
                self.copy(biased, x);
                self.shift_imm(ShiftOp::Sar, width, biased, bits_of_width - 1);
                self.shift_imm(ShiftOp::Shr, width, biased, bits_of_width - k);
                self.alu_reg(AluOp::Add, width, biased, x);
                if remainder {
                    self.emit(MInst::Alu {
                        op: AluOp::And,
                        width,
                        dst: biased,
                        src: Operand::Imm(multiple_mask.expect("checked above")),
                    });
                    self.copy(dst, x);
                    self.alu_reg(AluOp::Sub, width, dst, biased);
                } else {
                    self.shift_imm(ShiftOp::Sar, width, biased, k);
                    self.copy(dst, biased);
                }
            },
        }
        true
    }

    /// The value in a register whose bits above its type are its sign
    /// (`signed`) or zero, up to 32 bits; wider values as they are.
    pub(super) fn extended(&mut self, value: Value, signed: bool) -> Reg {
        let ty = self.ty(value);
        if let ValueKind::Const(bits) = self.kind(value) {
            let bits = if signed { sign_extend(bits, ty) } else { bits };
            let dst = self.vreg();
            let wide = if ty.bits() < 32 { Type::I32 } else { ty };
            self.constant(dst, bits & mask(wide), wide);
            return dst;
        }
        let src = self.reg(value);
        match ty {
            | Type::I8 | Type::I16 => {
                let dst = self.vreg();
                self.emit(MInst::Extend {
                    signed,
                    from: width(ty),
                    to: Width::B32,
                    dst,
                    src: Operand::Reg(src),
                });
                dst
            },
            | _ => src,
        }
    }

    /// Shifts, with the count in `%cl` unless it is a constant. Right
    /// shifts of narrow values extend them first; a count at or above the
    /// width is poison, which the hardware's masked count refines.
    fn shift(&mut self, op: ShiftOp, ty: Type, dst: Reg, [value, amount]: [Value; 2]) {
        let width = op_width(ty);
        let src = match op {
            | ShiftOp::Shr if ty != Type::I1 => self.extended(value, false),
            | ShiftOp::Sar if ty != Type::I1 => self.extended(value, true),
            | _ => self.reg(value),
        };
        let amount = match self.kind(amount) {
            | ValueKind::Const(bits) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The count is masked to six bits."
                )]
                let count = (bits & u64::from(width.bits() - 1)) as u8;
                ShiftAmount::Imm(count)
            },
            | _ => {
                let count = self.reg(amount);
                self.emit(MInst::Mov {
                    width: Width::B64,
                    dst:   Reg::Phys(PReg::Rcx),
                    src:   Operand::Reg(count),
                });
                ShiftAmount::Cl
            },
        };
        self.copy(dst, src);
        self.emit(MInst::Shift {
            op,
            width,
            dst,
            amount,
        });
        if ty == Type::I1 {
            self.canonical_bool(dst);
        }
    }

    /// `uadd_overflow`: the carry of an addition at the operands' width.
    fn add_overflow(&mut self, ty: Type, dst: Reg, [lhs, rhs]: [Value; 2]) {
        let width = width(ty);
        let lhs = self.reg(lhs);
        let rhs = self.reg(rhs);
        let sum = self.vreg();
        self.copy(sum, lhs);
        self.emit(MInst::Alu {
            op: AluOp::Add,
            width,
            dst: sum,
            src: Operand::Reg(rhs),
        });
        self.set_condition(Cond::B, dst);
    }

    /// `umul_overflow`: whether the unsigned product's high half is
    /// nonzero.
    fn mul_overflow(&mut self, ty: Type, dst: Reg, [lhs, rhs]: [Value; 2]) {
        let width = width(ty);
        let lhs = self.reg(lhs);
        let rhs = self.reg(rhs);
        self.emit(MInst::Mov {
            width: Width::B64,
            dst:   Reg::Phys(PReg::Rax),
            src:   Operand::Reg(lhs),
        });
        self.emit(MInst::MulWide { width, src: rhs });
        self.set_condition(Cond::O, dst);
    }

    /// Emits the comparison of an `icmp` and returns the condition that
    /// holds when the `icmp` is true. Operands are materialized before the
    /// `cmp`, so nothing separates it from the flags' consumer.
    pub(super) fn compare(&mut self, cond: IntCC, ty: Type, [lhs, rhs]: [Value; 2]) -> Cond {
        if ty == Type::I128 {
            return self.wide_compare(cond, [lhs, rhs]);
        }
        let width = width(ty);
        let cond = int_cond(cond, ty);
        let (lhs, rhs, cond) = if matches!(self.kind(lhs), ValueKind::Const(_)) {
            (rhs, lhs, cond.swapped())
        } else {
            (lhs, rhs, cond)
        };
        let lhs = self.reg(lhs);
        match self.operand(rhs, width) {
            | Operand::Imm(0) => self.emit(MInst::Test {
                width,
                lhs,
                rhs: lhs,
            }),
            | rhs => self.emit(MInst::Cmp { width, lhs, rhs }),
        }
        cond
    }

    /// The condition under which a selected `i1` value is true, emitting a
    /// fused compare or a test of the register.
    pub(super) fn condition(&mut self, value: Value) -> Cond {
        if let ValueDef::Result(inst) = self.body.value_def(value)
            && self.fused[inst.index()]
            && let InstData::IntCompare { cond, ty, args } = *self.body.inst(inst)
        {
            return self.compare(cond, ty, args);
        }
        let reg = self.reg(value);
        self.emit(MInst::Test {
            width: Width::B32,
            lhs:   reg,
            rhs:   reg,
        });
        Cond::Ne
    }

    /// `dst ← cond ? 1 : 0` as a canonical `i1`.
    pub(super) fn set_condition(&mut self, cond: Cond, dst: Reg) {
        let byte = self.vreg();
        self.emit(MInst::Setcc { cond, dst: byte });
        self.emit(MInst::Extend {
            signed: false,
            from: Width::B8,
            to: Width::B32,
            dst,
            src: Operand::Reg(byte),
        });
    }

    /// `select` through `cmov`: both arms are in registers before the
    /// condition sets the flags.
    fn select(&mut self, ty: Type, dst: Reg, [cond, then, otherwise]: [Value; 3]) {
        let then = self.reg(then);
        let otherwise = self.reg(otherwise);
        let cond = self.condition(cond);
        self.copy(dst, otherwise);
        self.emit(MInst::Cmov {
            cond,
            width: op_width(ty),
            dst,
            src: then,
        });
    }

    /// Conversions and bit operations.
    fn unary(&mut self, opcode: Opcode, ty: Type, dst: Reg, arg: Value) -> Result<(), Construct> {
        let from = self.ty(arg);
        match opcode {
            | Opcode::Zext | Opcode::Inttoptr => {
                let src = self.reg(arg);
                let (from, to) = match from {
                    | Type::I1 | Type::I32 => (Width::B32, Width::B64),
                    | Type::I8 => (Width::B8, Width::B32),
                    | Type::I16 => (Width::B16, Width::B32),
                    | _ => (Width::B64, Width::B64),
                };
                if from == Width::B64 {
                    self.copy(dst, src);
                } else {
                    self.emit(MInst::Extend {
                        signed: false,
                        from,
                        to,
                        dst,
                        src: Operand::Reg(src),
                    });
                }
            },
            | Opcode::Sext => {
                let src = self.reg(arg);
                if from == Type::I1 {
                    self.copy(dst, src);
                    self.emit(MInst::Unary {
                        op: UnaryOp::Neg,
                        width: Width::B64,
                        dst,
                    });
                } else {
                    self.emit(MInst::Extend {
                        signed: true,
                        from: width(from),
                        to: if ty.bits() > 32 {
                            Width::B64
                        } else {
                            Width::B32
                        },
                        dst,
                        src: Operand::Reg(src),
                    });
                }
            },
            // Every other conversion to `i1`, and `freeze` of an operand in
            // unreachable code, keeps the low bit.
            | Opcode::Trunc | Opcode::Ptrtoint | Opcode::Bitcast | Opcode::Freeze => {
                let src = self.reg(arg);
                self.copy(dst, src);
                if ty == Type::I1 {
                    self.canonical_bool(dst);
                }
            },
            | Opcode::Ctz | Opcode::CtzDefined | Opcode::Clz | Opcode::ClzDefined =>
                self.bit_scan(opcode, ty, dst, arg),
            | Opcode::Popcount => self.popcount(ty, dst, arg),
            | Opcode::Bswap => {
                let src = self.reg(arg);
                self.copy(dst, src);
                if ty == Type::I16 {
                    self.emit(MInst::Shift {
                        op: ShiftOp::Rol,
                        width: Width::B16,
                        dst,
                        amount: ShiftAmount::Imm(8),
                    });
                } else {
                    self.emit(MInst::Unary {
                        op: UnaryOp::Bswap,
                        width: width(ty),
                        dst,
                    });
                }
            },
            | _ => return Err(Construct::Opcode(opcode)),
        }
        Ok(())
    }

    /// Bit counts through `bsf`/`bsr`, which leave their destination
    /// undefined and set ZF for a zero source. A leading-zero count is
    /// `(width - 1) ^ index` of the highest set bit; the defined forms
    /// replace a zero source's index with one that yields the width.
    fn bit_scan(&mut self, opcode: Opcode, ty: Type, dst: Reg, arg: Value) {
        let src = self.extended(arg, false);
        self.bit_scan_reg(opcode, ty, dst, src);
    }

    /// [`Self::bit_scan`] of the register `src`, which holds a value of
    /// `ty` zero-extended to at least 32 bits.
    pub(super) fn bit_scan_reg(&mut self, opcode: Opcode, ty: Type, dst: Reg, src: Reg) {
        let bits = ty.bits();
        let width = op_width(ty);
        let reverse = matches!(opcode, Opcode::Clz | Opcode::ClzDefined);
        let defined = matches!(opcode, Opcode::CtzDefined | Opcode::ClzDefined);
        let zero_index = if reverse { 2 * bits - 1 } else { bits };
        let fallback = defined.then(|| {
            let fallback = self.vreg();
            self.constant(fallback, u64::from(zero_index), Type::I32);
            fallback
        });
        let index = if reverse { self.vreg() } else { dst };
        self.emit(MInst::BitScan {
            reverse,
            width,
            dst: index,
            src,
        });
        if let Some(fallback) = fallback {
            self.emit(MInst::Cmov {
                cond: Cond::E,
                width,
                dst: index,
                src: fallback,
            });
        }
        if reverse {
            self.copy(dst, index);
            self.emit(MInst::Alu {
                op: AluOp::Xor,
                width,
                dst,
                src: Operand::Imm(i32::try_from(bits - 1).expect("a width fits")),
            });
        }
    }

    /// Population count by the SWAR sequence, since x86-64's baseline has
    /// no `popcnt`: pairs, nibbles and bytes are summed in place, and a
    /// multiplication gathers the bytes into the top one.
    fn popcount(&mut self, ty: Type, dst: Reg, arg: Value) {
        let x = self.extended(arg, false);
        self.popcount_reg(ty, dst, x);
    }

    /// [`Self::popcount`] of the register `x`, which holds a value of `ty`
    /// zero-extended to at least 32 bits.
    pub(super) fn popcount_reg(&mut self, ty: Type, dst: Reg, x: Reg) {
        let width = op_width(ty);
        let wide = width == Width::B64;
        let constant_ty = if wide { Type::I64 } else { Type::I32 };
        let pattern = |byte: u64| (byte * 0x0101_0101_0101_0101) & mask(constant_ty);
        // x - ((x >> 1) & 0x55..)
        let half = self.vreg();
        self.copy(half, x);
        self.shift_imm(ShiftOp::Shr, width, half, 1);
        let fives = self.vreg();
        self.constant(fives, pattern(0x55), constant_ty);
        self.alu_reg(AluOp::And, width, half, fives);
        let pairs = self.vreg();
        self.copy(pairs, x);
        self.alu_reg(AluOp::Sub, width, pairs, half);
        // (x & 0x33..) + ((x >> 2) & 0x33..)
        let threes = self.vreg();
        self.constant(threes, pattern(0x33), constant_ty);
        let high = self.vreg();
        self.copy(high, pairs);
        self.shift_imm(ShiftOp::Shr, width, high, 2);
        self.alu_reg(AluOp::And, width, high, threes);
        let nibbles = self.vreg();
        self.copy(nibbles, pairs);
        self.alu_reg(AluOp::And, width, nibbles, threes);
        self.alu_reg(AluOp::Add, width, nibbles, high);
        // (x + (x >> 4)) & 0x0f..
        let upper = self.vreg();
        self.copy(upper, nibbles);
        self.shift_imm(ShiftOp::Shr, width, upper, 4);
        let bytes = self.vreg();
        self.copy(bytes, nibbles);
        self.alu_reg(AluOp::Add, width, bytes, upper);
        let fifteens = self.vreg();
        self.constant(fifteens, pattern(0x0F), constant_ty);
        self.alu_reg(AluOp::And, width, bytes, fifteens);
        // (x * 0x01..) >> (width - 8)
        let ones = self.vreg();
        self.constant(ones, pattern(0x01), constant_ty);
        self.copy(dst, bytes);
        self.alu_reg(AluOp::Imul, width, dst, ones);
        #[expect(clippy::cast_possible_truncation, reason = "The count is 24 or 56.")]
        let top = (width.bits() - 8) as u8;
        self.shift_imm(ShiftOp::Shr, width, dst, top);
    }

    pub(super) fn shift_imm(&mut self, op: ShiftOp, width: Width, dst: Reg, count: u8) {
        self.emit(MInst::Shift {
            op,
            width,
            dst,
            amount: ShiftAmount::Imm(count),
        });
    }

    fn alu_reg(&mut self, op: AluOp, width: Width, dst: Reg, src: Reg) {
        self.emit(MInst::Alu {
            op,
            width,
            dst,
            src: Operand::Reg(src),
        });
    }

    /// The address of a stack object aligned to `align` bytes, more than
    /// the stack's 16: its slot's address rounded up, which the slot has
    /// `align - 16` spare bytes for. Frame layout puts a slot aligned to 16
    /// at a 16-byte boundary, so rounding moves it at most that far.
    fn over_aligned_address(&mut self, dst: Reg, slot: u32, align: u64) {
        let mask = i32::try_from(align - 1).expect("the support check bounds alignments");
        self.emit(MInst::Lea {
            dst,
            addr: Mem::new(Base::Frame(FrameObject::Slot(slot)), 0),
        });
        self.emit(MInst::Alu {
            op: AluOp::Add,
            width: Width::B64,
            dst,
            src: Operand::Imm(mask),
        });
        self.emit(MInst::Alu {
            op: AluOp::And,
            width: Width::B64,
            dst,
            src: Operand::Imm(!mask),
        });
    }

    /// Keeps only the low bit of an `i1` result.
    pub(super) fn canonical_bool(&mut self, dst: Reg) {
        self.emit(MInst::Alu {
            op: AluOp::And,
            width: Width::B32,
            dst,
            src: Operand::Imm(1),
        });
    }
}

/// A vector of `len` copies of `value` in `arena`.
fn filled<T: Clone>(arena: &Bump, len: usize, value: T) -> ArenaVec<'_, T> {
    let mut vec = ArenaVec::with_capacity_in(len, arena);
    vec.resize(len, value);
    vec
}

/// The width a value of `ty` occupies: `i1` as a canonical 32-bit value.
pub(super) const fn width(ty: Type) -> Width {
    match ty {
        | Type::I8 => Width::B8,
        | Type::I16 => Width::B16,
        | Type::I64 | Type::Ptr | Type::F64 => Width::B64,
        | _ => Width::B32,
    }
}

/// Whether values of `ty` live in a pair of general registers.
pub(super) const fn is_pair(ty: Type) -> bool {
    matches!(ty, Type::I128 | Type::F80 | Type::F128)
}

/// Whether a unary operation from `from` to `ty` involves an `f80` or
/// `f128`, or converts between an `i128` and a float.
const fn wide_float(ty: Type, from: Type) -> bool {
    matches!(ty, Type::F80 | Type::F128)
        || matches!(from, Type::F80 | Type::F128)
        || (matches!(ty, Type::I128) && from.is_float())
        || (matches!(from, Type::I128) && ty.is_float())
}

/// The register class that holds a value of `ty`; a pair's halves are
/// general registers.
pub(super) const fn class_of(ty: Type) -> RegClass {
    if matches!(ty, Type::F16 | Type::BF16 | Type::F32 | Type::F64) {
        RegClass::Xmm
    } else {
        RegClass::Gpr
    }
}

/// The width an arithmetic operation on `ty` runs at: at least 32 bits,
/// whose low bits are the narrow result.
pub(super) const fn op_width(ty: Type) -> Width {
    match ty {
        | Type::I64 | Type::Ptr => Width::B64,
        | _ => Width::B32,
    }
}

/// The mask of a type's bits, as 64 bits.
pub(super) const fn mask(ty: Type) -> u64 {
    if ty.bits() >= 64 {
        u64::MAX
    } else {
        (1 << ty.bits()) - 1
    }
}

/// `bits` of type `ty` sign-extended to 64 bits.
pub(super) const fn sign_extend(bits: u64, ty: Type) -> u64 {
    let shift = 64 - ty.bits();
    if shift == 0 || shift >= 64 {
        bits
    } else {
        ((bits << shift).cast_signed() >> shift).cast_unsigned()
    }
}

/// The low 32 bits of `bits` as an immediate.
#[expect(
    clippy::cast_possible_truncation,
    reason = "A 32-bit instruction reads only the low 32 bits."
)]
pub(super) const fn low32(bits: u64) -> i32 {
    bits as u32 as i32
}

/// The immediate encoding a constant at `width`: any value at 32 bits or
/// less (the instruction reads the low bits), and a sign-extended 32-bit
/// value at 64 bits.
#[expect(
    clippy::cast_possible_truncation,
    reason = "An 8- or 16-bit instruction reads only the low bits."
)]
pub(super) fn immediate(bits: u64, width: Width) -> Option<i32> {
    match width {
        | Width::B8 => Some(i32::from(bits as u8 as i8)),
        | Width::B16 => Some(i32::from(bits as u16 as i16)),
        | Width::B32 => Some(low32(bits)),
        | Width::B64 => i32::try_from(bits.cast_signed()).ok(),
    }
}

/// The machine condition of an integer comparison of `ty` values. A
/// canonical `i1` register holds 0 or 1, but true is -1 as a signed value,
/// so the signed order of two `i1`s is the reverse of their unsigned order.
const fn int_cond(cond: IntCC, ty: Type) -> Cond {
    let boolean = matches!(ty, Type::I1);
    match cond {
        | IntCC::Eq => Cond::E,
        | IntCC::Ne => Cond::Ne,
        | IntCC::Slt if boolean => Cond::A,
        | IntCC::Sle if boolean => Cond::Ae,
        | IntCC::Sgt if boolean => Cond::B,
        | IntCC::Sge if boolean => Cond::Be,
        | IntCC::Slt => Cond::L,
        | IntCC::Sle => Cond::Le,
        | IntCC::Sgt => Cond::G,
        | IntCC::Sge => Cond::Ge,
        | IntCC::Ult => Cond::B,
        | IntCC::Ule => Cond::Be,
        | IntCC::Ugt => Cond::A,
        | IntCC::Uge => Cond::Ae,
    }
}

/// Evaluates a comparison of two constants of type `ty`.
fn compare(cond: IntCC, ty: Type, lhs: u64, rhs: u64) -> bool {
    let (slhs, srhs) = (
        sign_extend(lhs, ty).cast_signed(),
        sign_extend(rhs, ty).cast_signed(),
    );
    match cond {
        | IntCC::Eq => lhs == rhs,
        | IntCC::Ne => lhs != rhs,
        | IntCC::Slt => slhs < srhs,
        | IntCC::Sle => slhs <= srhs,
        | IntCC::Sgt => slhs > srhs,
        | IntCC::Sge => slhs >= srhs,
        | IntCC::Ult => lhs < rhs,
        | IntCC::Ule => lhs <= rhs,
        | IntCC::Ugt => lhs > rhs,
        | IntCC::Uge => lhs >= rhs,
    }
}
