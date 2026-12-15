//! A function body: its blocks, instructions, values, stack slots and pools,
//! and the queries passes make over them.
//!
//! The pools hold what does not fit in a 16-byte instruction record. The
//! value pool stores each list with its length first: a [`ValueList`] is
//! `[len, values...]`, a [`BlockCall`] is `[len, block, args...]`, and a
//! [`CaseList`] is `[len, (constant, block call)...]` and a [`BlockList`] is
//! `[len, block call...]`. Lengths, blocks and constants are stored as raw
//! indices in the pool's `Value` slots.

use super::{
    debug_info::DeclaredVariable,
    entities::{
        Block,
        BlockLabel,
        ConstId,
        DebugLoc,
        Entity,
        FuncId,
        Inst,
        StackSlot,
        Table,
        Value,
    },
    instructions::{
        Align,
        BlockCall,
        BlockList,
        CaseList,
        InstData,
        MemFlags,
        ValueList,
    },
    types::Type,
};
use crate::util::bump::{
    ArenaMap,
    ArenaVec,
    Bump,
};

/// The definition of a function: blocks in layout order, each holding its
/// parameters and its instructions in program order.
#[derive(Debug)]
pub(crate) struct Body<'ir> {
    pub(super) blocks:           Table<'ir, Block, BlockData<'ir>>,
    pub(super) insts:            Table<'ir, Inst, InstData>,
    /// The result of each instruction, beside its record.
    pub(super) results:          Table<'ir, Inst, Option<Value>>,
    pub(super) values:           Table<'ir, Value, ValueData>,
    pub(super) stack_slots:      Table<'ir, StackSlot, StackSlotData>,
    /// The block each label names: the blocks whose address `block_addr`
    /// and global relocations may take.
    pub(super) labels:           Table<'ir, BlockLabel, Block>,
    pub(super) pool:             ArenaVec<'ir, Value>,
    pub(super) constants:        Table<'ir, ConstId, u128>,
    /// Frontend diagnostic IDs for calls. Messages and source provenance live
    /// outside the IR; these opaque IDs follow surviving calls through passes.
    pub(super) call_diagnostics: ArenaMap<'ir, Inst, u32>,
    /// The source line each instruction came from, or 0. Lowering records
    /// lines only where something reports them (the WebAssembly back end's
    /// source map, the site's IR views); passes that rebuild a body do not
    /// keep them.
    pub(super) lines:            Table<'ir, Inst, u32>,
    /// The debug location of each instruction, up to the last that has one.
    /// Empty unless the module records them (`debug_info.rs`), and kept by
    /// the passes that rebuild a body.
    pub(super) locations:        ArenaVec<'ir, Option<DebugLoc>>,
    /// Where the function keeps its described variables. Empty unless the
    /// module describes them.
    pub(super) variables:        ArenaVec<'ir, DeclaredVariable>,
    /// Where each stack slot's object is in scope, for the slots that have
    /// been given one; see [`SlotScope`].
    pub(super) slot_scopes:      ArenaVec<'ir, SlotScope>,
    /// How many scopes [`Self::slot_scopes`] number, or 0 for a body whose
    /// slots carry none.
    pub(super) scope_extent:     u32,
}

impl<'ir> Body<'ir> {
    /// The entry block, block 0, if the body has any block.
    pub(crate) fn entry_block(&self) -> Option<Block> {
        (!self.blocks.is_empty()).then(|| Block::new(0))
    }

    /// Every block, in layout order.
    pub(crate) fn blocks(&self) -> impl DoubleEndedIterator<Item = Block> + use<'ir> {
        self.blocks.keys()
    }

    pub(crate) fn block_count(&self) -> usize {
        self.blocks.len()
    }

    pub(crate) fn block_params(&self, block: Block) -> &[Value] {
        &self.blocks[block].params
    }

    /// The block's instructions in program order.
    pub(crate) fn block_insts(&self, block: Block) -> &[Inst] {
        &self.blocks[block].insts
    }

    /// The block's last instruction, if it is a terminator.
    pub(crate) fn terminator(&self, block: Block) -> Option<Inst> {
        let last = *self.blocks[block].insts.last()?;
        self.insts[last].is_terminator().then_some(last)
    }

    pub(crate) fn inst(&self, inst: Inst) -> &InstData {
        &self.insts[inst]
    }

    /// Sets the tail-call marker of the call `inst`.
    pub(crate) fn set_tail_call(&mut self, inst: Inst, marker: super::TailCall) {
        match &mut self.insts[inst] {
            | InstData::Call { tail, .. } | InstData::CallIndirect { tail, .. } => *tail = marker,
            | _ => debug_assert!(false, "only calls carry a tail-call marker"),
        }
    }

    /// Makes every direct call to a function `retarget` maps call the
    /// function it returns instead, which has the same signature.
    pub(crate) fn retarget_calls(&mut self, retarget: impl Fn(FuncId) -> Option<FuncId>) {
        for inst in self.insts.keys() {
            if let InstData::Call { func, .. } = &mut self.insts[inst]
                && let Some(target) = retarget(*func)
            {
                *func = target;
            }
        }
    }

    /// Frontend diagnostic associated with this call, if any.
    pub(crate) fn call_diagnostic(&self, inst: Inst) -> Option<u32> {
        self.call_diagnostics.get(&inst).copied()
    }

    /// The source line `inst` came from, or 0 when it is unknown.
    pub(crate) fn inst_line(&self, inst: Inst) -> u32 {
        self.lines.get(inst).copied().unwrap_or(0)
    }

    /// The debug location of `inst`, if it has one.
    pub(crate) fn inst_location(&self, inst: Inst) -> Option<DebugLoc> {
        self.locations.get(inst.index()).copied().flatten()
    }

    /// Where the function keeps its described variables.
    pub(crate) fn declared_variables(&self) -> &[DeclaredVariable] {
        &self.variables
    }

    /// Where the object in `slot` is in scope: [`SlotScope::TEMPORARY`] unless
    /// the body records otherwise.
    pub(crate) fn slot_scope(&self, slot: StackSlot) -> SlotScope {
        self.slot_scopes
            .get(slot.index())
            .copied()
            .unwrap_or(SlotScope::TEMPORARY)
    }

    /// How many scopes the slots' [`SlotScope`]s number; 0 for a body that
    /// records none, whose slots are all free to share.
    pub(crate) const fn scope_extent(&self) -> u32 {
        self.scope_extent
    }

    /// Whether any instruction has a debug location.
    pub(crate) fn has_locations(&self) -> bool {
        !self.locations.is_empty()
    }

    pub(crate) fn inst_result(&self, inst: Inst) -> Option<Value> {
        self.results[inst]
    }

    pub(crate) fn inst_count(&self) -> usize {
        self.insts.len()
    }

    pub(crate) fn value_type(&self, value: Value) -> Type {
        self.values[value].ty
    }

    pub(crate) fn value_def(&self, value: Value) -> ValueDef {
        self.values[value].def
    }

    pub(crate) fn value_count(&self) -> usize {
        self.values.len()
    }

    pub(crate) fn stack_slot(&self, slot: StackSlot) -> StackSlotData {
        self.stack_slots[slot]
    }

    pub(crate) fn stack_slot_count(&self) -> usize {
        self.stack_slots.len()
    }

    pub(crate) fn stack_slots(
        &self,
    ) -> impl DoubleEndedIterator<Item = (StackSlot, StackSlotData)> {
        self.stack_slots.iter().map(|(slot, &data)| (slot, data))
    }

    /// Every label with the block it names, in label order.
    pub(crate) fn labels(&self) -> impl DoubleEndedIterator<Item = (BlockLabel, Block)> {
        self.labels.iter().map(|(label, &block)| (label, block))
    }

    pub(crate) fn label_count(&self) -> usize {
        self.labels.len()
    }

    /// The block `label` names, if the label exists.
    pub(crate) fn label_block(&self, label: BlockLabel) -> Option<Block> {
        self.labels.get(label).copied()
    }

    /// Whether the body takes the address of a block or branches
    /// indirectly: the optimizer's inliner refuses such callees, as LLVM
    /// does, because each copy would need its own labels.
    pub(crate) fn has_indirect_control(&self) -> bool {
        !self.labels.is_empty()
            || self.blocks().any(|block| {
                self.terminator(block)
                    .is_some_and(|inst| matches!(self.insts[inst], InstData::IndirectBr { .. }))
            })
    }

    /// The call a block's `try` guards: its last `call` or
    /// `call_indirect`, if the block ends in `try` ([`InstData::Try`]).
    pub(crate) fn guarded_call(&self, block: Block) -> Option<Inst> {
        let terminator = self.terminator(block)?;
        if !matches!(self.insts[terminator], InstData::Try { .. }) {
            return None;
        }
        self.blocks[block]
            .insts
            .iter()
            .rev()
            .copied()
            .find(|&inst| {
                matches!(
                    self.insts[inst],
                    InstData::Call { .. } | InstData::CallIndirect { .. }
                )
            })
    }

    /// Whether some block ends in `try`: whether a call of the body may
    /// unwind into one of its landing blocks.
    pub(crate) fn has_landing_pads(&self) -> bool {
        self.blocks().any(|block| {
            self.terminator(block)
                .is_some_and(|inst| matches!(self.insts[inst], InstData::Try { .. }))
        })
    }

    /// Whether any instruction of the body has one of `opcodes`: a back
    /// end asks before it lays out a frame for `apply_args`, say.
    pub(crate) fn uses_opcode(&self, opcodes: &[super::Opcode]) -> bool {
        self.blocks().any(|block| {
            self.block_insts(block)
                .iter()
                .any(|&inst| opcodes.contains(&self.insts[inst].opcode()))
        })
    }

    pub(crate) fn value_list(&self, list: ValueList) -> &[Value] {
        let start = list.0 as usize;
        let len = self.pool[start].index();
        &self.pool[start + 1..start + 1 + len]
    }

    /// The target block of an edge and the arguments it passes.
    pub(crate) fn block_call(&self, call: BlockCall) -> (Block, &[Value]) {
        let start = call.0 as usize;
        let len = self.pool[start].index();
        let block = Block::new(self.pool[start + 1].index());
        (block, &self.pool[start + 2..start + 2 + len])
    }

    /// Each case's constant bits and edge, in order.
    pub(crate) fn switch_cases(
        &self,
        cases: CaseList,
    ) -> impl ExactSizeIterator<Item = (u128, BlockCall)> {
        let start = cases.0 as usize;
        let len = self.pool[start].index();
        self.pool[start + 1..start + 1 + 2 * len]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                (
                    self.constants[ConstId::new(pair[0].index())],
                    BlockCall(pair[1].as_u32()),
                )
            })
    }

    /// Each edge of an `indirect_br`, in order.
    pub(crate) fn block_list(&self, list: BlockList) -> impl ExactSizeIterator<Item = BlockCall> {
        let start = list.0 as usize;
        let len = self.pool[start].index();
        self.pool[start + 1..start + 1 + len]
            .iter()
            .map(|call| BlockCall(call.as_u32()))
    }

    pub(crate) fn constant(&self, constant: ConstId) -> u128 {
        self.constants[constant]
    }

    pub(crate) fn constant_count(&self) -> usize {
        self.constants.len()
    }

    /// The bits of an `iconst` or `fconst`.
    pub(crate) fn const_bits(&self, data: &InstData) -> Option<u128> {
        match *data {
            | InstData::Const { bits, .. } => Some(u128::from(bits.get())),
            | InstData::WideConst { constant, .. } => self.constants.get(constant).copied(),
            | _ => None,
        }
    }

    /// The access facts of a `load` or `store`.
    pub(crate) fn mem_flags(&self, inst: Inst) -> Option<MemFlags> {
        match self.insts[inst] {
            | InstData::Load {
                flags, align, tag, ..
            }
            | InstData::Store {
                flags, align, tag, ..
            } => Some(MemFlags {
                volatile: flags.contains(super::InstFlags::VOLATILE),
                align,
                tag,
            }),
            | _ => None,
        }
    }

    /// Calls `visit` with each value the instruction uses, including the
    /// arguments it passes on its edges, in textual order.
    pub(crate) fn visit_operands(&self, inst: Inst, mut visit: impl FnMut(Value)) {
        let edge = |call: BlockCall, visit: &mut dyn FnMut(Value)| {
            for &value in self.block_call(call).1 {
                visit(value);
            }
        };
        match self.insts[inst] {
            | InstData::Binary { args, .. }
            | InstData::IntCompare { args, .. }
            | InstData::FloatCompare { args, .. }
            | InstData::Store { args, .. } => args.into_iter().for_each(visit),
            | InstData::Select { args, .. }
            | InstData::MemoryRange { args, .. }
            | InstData::Apply { args } => args.into_iter().for_each(visit),
            | InstData::Unary { arg: value, .. }
            | InstData::Load { addr: value, .. }
            | InstData::ObjectSize { ptr: value, .. }
            | InstData::IsConstant { arg: value }
            | InstData::VaArgAggregate { list: value, .. }
            | InstData::DynAlloca { size: value, .. } => visit(value),
            | InstData::Atomic { args, .. }
            | InstData::Call { args, .. }
            | InstData::CallIndirect { args, .. }
            | InstData::InlineAsm { args, .. }
            | InstData::Intrinsic { args, .. } =>
                self.value_list(args).iter().for_each(|&value| visit(value)),
            | InstData::Jump { dest } => edge(dest, &mut visit),
            | InstData::Brif { cond, dests } => {
                visit(cond);
                for dest in dests {
                    edge(dest, &mut visit);
                }
            },
            | InstData::Switch {
                value,
                default,
                cases,
            } => {
                visit(value);
                edge(default, &mut visit);
                for (_, dest) in self.switch_cases(cases) {
                    edge(dest, &mut visit);
                }
            },
            | InstData::Return { value } => value.into_iter().for_each(visit),
            | InstData::Resume { exception } => visit(exception),
            | InstData::Try { dests } =>
                for dest in dests {
                    edge(dest, &mut visit);
                },
            | InstData::IndirectBr { addr, dests } => {
                visit(addr);
                for dest in self.block_list(dests) {
                    edge(dest, &mut visit);
                }
            },
            | InstData::Const { .. }
            | InstData::WideConst { .. }
            | InstData::Nullary { .. }
            | InstData::StackAddr { .. }
            | InstData::GlobalAddr { .. }
            | InstData::FuncAddr { .. }
            | InstData::BlockAddr { .. }
            | InstData::LandingPad
            | InstData::Unreachable => {},
        }
    }

    /// Calls `visit` with each edge of a terminator: the `brif` targets in
    /// order, a `switch`'s default and then its cases, an `indirect_br`'s
    /// listed targets, or a `try`'s normal edge and then its unwind edge.
    pub(crate) fn visit_destinations(&self, inst: Inst, mut visit: impl FnMut(BlockCall)) {
        match self.insts[inst] {
            | InstData::Jump { dest } => visit(dest),
            | InstData::Brif { dests, .. } | InstData::Try { dests } =>
                dests.into_iter().for_each(visit),
            | InstData::Switch { default, cases, .. } => {
                visit(default);
                self.switch_cases(cases).for_each(|(_, dest)| visit(dest));
            },
            | InstData::IndirectBr { dests, .. } => self.block_list(dests).for_each(visit),
            | _ => {},
        }
    }
}

/// A block's parameters and its instructions in program order.
#[derive(Debug)]
pub(crate) struct BlockData<'ir> {
    pub(super) params: ArenaVec<'ir, Value>,
    pub(super) insts:  ArenaVec<'ir, Inst>,
}

impl<'ir> BlockData<'ir> {
    pub(super) fn new_in(arena: &'ir Bump) -> Self {
        Self {
            params: ArenaVec::new_in(arena),
            insts:  ArenaVec::new_in(arena),
        }
    }
}

/// A value's type and where it is defined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ValueData {
    pub(crate) ty:  Type,
    pub(crate) def: ValueDef,
}

/// Where a value is defined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ValueDef {
    /// The result of an instruction.
    Result(Inst),
    /// The parameter of a block at an index.
    Param(Block, u32),
}

/// A stack slot's size in bytes, its alignment, and what the stack
/// protector reads of the C object it holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StackSlotData {
    pub(crate) size:  u32,
    pub(crate) align: Align,
    pub(crate) guard: SlotGuard,
}

/// What GCC's stack protector reads of the C object a stack slot holds
/// (`stack_protect_classify_type` and `stack_protect_decl_phase` in GCC's
/// `cfgexpand.cc`): whether its type holds a character array of at least
/// `--param ssp-buffer-size` (8) bytes, a shorter one, any array or a
/// structure or union, each through the members of a structure or union
/// but not through an array's elements, and whether the program takes its
/// address. A slot lowering made for its own temporaries is address-taken
/// alone; one optimization created has nothing.
/// GNU extension: GCC manual, "Instrumentation Options",
/// `-fstack-protector`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct SlotGuard(u8);

impl SlotGuard {
    pub(crate) const ADDRESS_TAKEN: Self = Self(16);
    pub(crate) const AGGREGATE: Self = Self(8);
    pub(crate) const ARRAY: Self = Self(4);
    pub(crate) const LARGE_CHAR_ARRAY: Self = Self(1);
    pub(crate) const NONE: Self = Self(0);
    pub(crate) const SMALL_CHAR_ARRAY: Self = Self(2);

    /// Where the object goes in a guarded frame, the highest phase right
    /// below the guard: 2 for a character array (any under `-strong`,
    /// `-all` and a function with `stack_protect`, one of 8 bytes or more,
    /// also inside a structure, under `-fstack-protector`), 1 under the
    /// former for any other object holding an array, 0 for the rest. A
    /// write past an array then reaches the guard before any scalar.
    pub(crate) const fn phase(self, every_array: bool) -> u8 {
        let char_array = Self::LARGE_CHAR_ARRAY.0 | Self::SMALL_CHAR_ARRAY.0;
        if every_array {
            if self.0 & char_array != 0 && self.0 & Self::AGGREGATE.0 == 0 {
                2
            } else if self.0 & Self::ARRAY.0 != 0 {
                1
            } else {
                0
            }
        } else if self.0 & Self::LARGE_CHAR_ARRAY.0 != 0 {
            2
        } else {
            0
        }
    }

    pub(crate) const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The bits, as the IR text writes them.
    pub(crate) const fn bits(self) -> u8 {
        self.0
    }

    /// The classification of `bits`, as the IR text writes it.
    pub(crate) const fn from_bits(bits: u8) -> Self {
        Self(bits & 31)
    }

    /// Where a guarded frame puts the object, higher nearer the guard:
    /// [`Self::phase`] above 0 first, then the other objects whose address
    /// the program takes, then the rest.
    pub(crate) const fn rank(self, every_array: bool) -> u8 {
        match self.phase(every_array) {
            | 0 if self.contains(Self::ADDRESS_TAKEN) => 1,
            | 0 => 0,
            | phase => phase + 1,
        }
    }
}

/// Whether `-fstack-protector` and its relatives (`level`) guard
/// `function`, and if so whether every array goes beside the guard
/// ([`SlotGuard::phase`]), as GCC's `expand_used_vars` decides:
///
/// - `-fstack-protector-all`: every function;
/// - `-fstack-protector-strong`: one with `stack_protect`, a dynamic allocation
///   (`alloca`, a variable length array), or a local holding an array or whose
///   address the program takes;
/// - `-fstack-protector`: one with `stack_protect`, a dynamic allocation or a
///   character array of 8 bytes or more, also inside a structure;
/// - `-fstack-protector-explicit`: one with `stack_protect`.
///
/// Never one with `no_stack_protector`, and, as bcc's own rule, never a
/// handler, a naked function or one that preserves every register, on
/// either back end, since the native back end's check needs a scratch
/// register. Every array goes beside the guard under `-strong`, `-all`,
/// and `-explicit` or `-fstack-protector` with `stack_protect` only under
/// the former two and `-explicit`, as in GCC.
/// GNU extension: GCC manual, "Instrumentation Options", `-fstack-protector`;
/// "Common Function Attributes", `stack_protect`, `no_stack_protector`.
pub(crate) fn stack_protection(
    level: crate::target::StackProtector,
    function: &super::Function<'_>,
    body: &Body<'_>,
) -> Option<bool> {
    use crate::target::StackProtector as P;
    if function.no_stack_protector || function.entry != super::EntryConvention::C {
        return None;
    }
    let dynamic = || {
        body.blocks().any(|block| {
            body.block_insts(block)
                .iter()
                .any(|&inst| matches!(body.inst(inst), InstData::DynAlloca { .. }))
        })
    };
    let any = |class: SlotGuard| {
        body.stack_slots()
            .any(|(_, slot)| slot.guard.0 & class.0 != 0)
    };
    let explicit = function.stack_protect;
    let guarded = match level {
        | P::Off => false,
        | P::All => true,
        | P::Explicit => explicit,
        | P::Strong =>
            explicit || dynamic() || any(SlotGuard::ARRAY.union(SlotGuard::ADDRESS_TAKEN)),
        | P::Basic => explicit || dynamic() || any(SlotGuard::LARGE_CHAR_ARRAY),
    };
    guarded.then_some(matches!(level, P::All | P::Strong | P::Explicit))
}

/// Where in its function the object of a stack slot is in scope, which
/// decides the slots it may share a frame offset with where the locals live
/// in memory for a debugger (`--stack-locals`): one that shows a variable
/// reads its slot wherever the variable is in scope, after its last use too,
/// so the slot holds nothing else there.
///
/// Lowering numbers a function's blocks in the order they open, so a block's
/// own number and those of the blocks inside it are a range, and a variable
/// is in scope in the range of the block that declares it (C99 §6.2.1p4,
/// pp. 29-30; PDF pp. 41-42). Two ranges nest or are disjoint. A copy of a
/// body inlined into another takes fresh numbers after its caller's and is
/// one level deeper, and nothing here records which of the caller's blocks
/// holds the call.
///
/// A body that records no scopes ([`Body::scope_extent`] of 0) restricts
/// nothing. The record is a side table, as the described variables are, and
/// unlike them does not depend on `-g`, which changes no code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SlotScope {
    /// How many inlined copies the object's function is inside.
    pub(crate) depth: u32,
    /// The first scope the object is in scope in.
    pub(crate) open:  u32,
    /// One past the last.
    pub(crate) close: u32,
}

impl SlotScope {
    /// A compiler temporary, which is no variable and in scope nowhere.
    pub(crate) const TEMPORARY: Self = Self {
        depth: u32::MAX,
        open:  0,
        close: 0,
    };

    /// Whether two slots that are never in use at once may share an offset.
    ///
    /// Two variables of one function may when their scopes are disjoint, as
    /// those of sibling blocks are: GCC shares such slots at `-O0` too. They
    /// may not when the scopes nest or are the same, since both are then
    /// visible at once. Variables of different inlined copies at one depth
    /// may, since at most one of the copies is running. Those at different
    /// depths may not: the deeper copy may run inside the other's scope, where
    /// a debugger shows both frames. A temporary shares only with
    /// temporaries, since it may be in use anywhere a variable is in scope.
    pub(crate) const fn may_share(self, other: Self) -> bool {
        self.depth == other.depth && (self.close <= other.open || other.close <= self.open)
    }

    /// The scope of the same object in a copy of its body inlined into a
    /// body that numbered `extent` scopes before it.
    pub(crate) const fn inlined(self, extent: u32) -> Self {
        if self.depth == u32::MAX {
            return self;
        }
        Self {
            depth: self.depth + 1,
            open:  self.open + extent,
            close: self.close + extent,
        }
    }
}

impl<'ir> Body<'ir> {
    /// An empty body.
    pub(crate) fn new_in(arena: &'ir Bump) -> Self {
        Self {
            blocks:           Table::new_in(arena),
            insts:            Table::new_in(arena),
            results:          Table::new_in(arena),
            values:           Table::new_in(arena),
            stack_slots:      Table::new_in(arena),
            labels:           Table::new_in(arena),
            pool:             ArenaVec::new_in(arena),
            constants:        Table::new_in(arena),
            call_diagnostics: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, arena),
            lines:            Table::new_in(arena),
            locations:        ArenaVec::new_in(arena),
            variables:        ArenaVec::new_in(arena),
            slot_scopes:      ArenaVec::new_in(arena),
            scope_extent:     0,
        }
    }
}
