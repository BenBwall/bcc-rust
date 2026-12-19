//! Bottom-up direct-call expansion. Read `run`, then `expand`, then the
//! explicit-stack Tarjan walk in `CallGraph::compute`. Each call site owns
//! fresh slots, blocks, parameters, instructions and constant bits; only
//! module-level symbol and signature ids are shared.

use super::{
    OptimizationReport,
    draft::{
        Draft,
        Edge,
        Term,
    },
};
use crate::{
    ir::{
        Block,
        Body,
        DeclaredVariable,
        Entity,
        FuncId,
        InlineControl,
        Inst,
        InstData,
        Module,
        Opcode,
        StackSlot,
        TailCall,
        Type,
        Value,
        VariablePlace,
    },
    util::bump::{
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

/// Expands the calls present at the start of this pass. Copied calls wait
/// for a subsequent explicitly requested pass: the default pipeline visits
/// each callee first and runs this pass only once per function.
pub(super) fn run(
    draft: &mut Draft<'_, '_>,
    module: &Module<'_>,
    caller: FuncId,
    graph: &CallGraph<'_>,
    report: &mut OptimizationReport,
) -> bool {
    let caller_target = module.function(caller).target;
    let original_size = live_size(draft);
    let cap = original_size
        .saturating_add(original_size.max(256))
        .min(MAX_CALLER_SIZE);
    let mut size = original_size;
    let mut sites = ArenaVec::new_in(draft.scratch);
    for block in draft.alive_blocks() {
        for (position, &inst) in draft.block(block).insts.iter().enumerate() {
            if !draft.is_removed(inst)
                && let InstData::Call { func, tail, .. } = *draft.inst(inst)
            {
                sites.push((block, position, inst, func, tail));
            }
        }
    }
    // The choices read only the sizes, so they are all made before the
    // first expansion, which lets each block be split in one pass.
    let mut chosen = ArenaVec::new_in(draft.scratch);
    for (block, position, call, func, tail) in sites {
        let func = graph.bodies[func.index()];
        if graph.recursive[func.index()] || graph.unsafe_frame[func.index()] {
            continue;
        }
        // Under `-fnon-call-exceptions` a trapping instruction of the callee
        // unwinds through the callee's frame into the guarded call's
        // landing block; copied into the caller, where no landing pad
        // covers it, it would skip the cleanups
        // (`Module::non_call_exceptions`).
        if module.non_call_exceptions() && guarded(draft, block, position) {
            continue;
        }
        let function = module.function(func);
        // A weak definition can be replaced at link time, so its body is not
        // necessarily the one a call reaches; GNU `noinline` and `noipa`
        // forbid expansion. GNU extension: GCC manual, "Common Function
        // Attributes", weak, noinline, noipa.
        if function.linkage == crate::ir::Linkage::Weak || function.inlining == InlineControl::Never
        {
            continue;
        }
        // A callee may use instructions its x86 `target` allows the caller's
        // code not to; LLVM's inliner keeps such a call too
        // (`areInlineCompatible`), except for `always_inline`, whose calls
        // lowering has checked, giving each caller the features the callee
        // borrowed (`lowering/target_features.rs`). Without a `target`, each
        // has the command line's features. GNU extension: GCC manual, "x86
        // Function Attributes", `target`.
        if function.inlining != InlineControl::Always
            && function.target != caller_target
            && !caller_target
                .zip(function.target)
                .is_some_and(|(caller, callee)| caller.includes(&callee))
        {
            continue;
        }
        let Some(body) = &function.body else { continue };
        // A copied call is an ordinary one (`remap_inst`), so a copy of a
        // callee that makes `musttail` calls into a `musttail` call site
        // would turn a chain of calls that runs in bounded stack into one
        // that grows by a frame a step: the call stays (Clang Attributes
        // Reference, `musttail`: "the callee ... reuse[s] the caller's stack
        // frame").
        if tail == TailCall::MustTail && makes_musttail_calls(body) {
            continue;
        }
        // A copy of a body whose block addresses are taken would need its
        // own labels, and its indirect branches the copies' addresses; LLVM
        // refuses to inline such functions too.
        if module.function_signature(func).variadic || body.has_indirect_control() {
            continue;
        }
        let leaf = body.blocks().all(|block| {
            body.block_insts(block).iter().all(|&inst| {
                !matches!(
                    body.inst(inst),
                    InstData::Call { .. } | InstData::CallIndirect { .. }
                )
            })
        });
        let small_leaf = leaf && body.inst_count() <= SMALL_LEAF_SIZE;
        // Splitting adds a jump, and each callee return becomes a jump.
        // GNU `always_inline` bypasses the size budget, as it does in GCC
        // and Clang.
        let grown = size.saturating_add(body.inst_count());
        if function.inlining != InlineControl::Always
            && ((!small_leaf && body.inst_count() > CALLEE_SIZE) || grown > cap)
        {
            continue;
        }
        if !report.allow() {
            break;
        }
        chosen.push(Site {
            block,
            position,
            call,
            body,
            own_stack: false,
            nothrow: &graph.nothrow,
        });
        size = grown;
    }
    expand_sites(draft, &chosen);
    !chosen.is_empty()
}

// Small leaves are always worthwhile within the caller budget. Larger
// leaves and non-leaves use the same bounded instruction threshold; these
// counts include terminators, not estimated machine-code cost units.
const SMALL_LEAF_SIZE: usize = 30;
const CALLEE_SIZE: usize = 100;
// At most double the caller (or add 256 instructions for a small caller),
// never exceeding 2,000 instructions. This bounds repeated call-site growth.
const MAX_CALLER_SIZE: usize = 2_000;

/// Whether `body` makes a `musttail` call, direct or indirect.
fn makes_musttail_calls(body: &Body<'_>) -> bool {
    body.blocks().any(|block| {
        body.block_insts(block).iter().any(|&inst| {
            matches!(
                body.inst(inst),
                InstData::Call {
                    tail: TailCall::MustTail,
                    ..
                } | InstData::CallIndirect {
                    tail: TailCall::MustTail,
                    ..
                }
            )
        })
    })
}

/// Whether the call at `position` of `block` is the one a `try` guards.
pub(super) fn guarded(draft: &Draft<'_, '_>, block: Block, position: usize) -> bool {
    let data = draft.block(block);
    matches!(data.term, Term::Try { .. }) && position + 1 == data.insts.len()
}

fn live_size(draft: &Draft<'_, '_>) -> usize {
    draft
        .alive_blocks()
        .map(|block| {
            1 + draft
                .block(block)
                .insts
                .iter()
                .filter(|&&inst| !draft.is_removed(inst))
                .count()
        })
        .sum()
}

/// A call to expand: `call` is instruction `position` of `block`, counted
/// before any expansion, and `body` is its callee's.
pub(super) struct Site<'b> {
    pub(super) block:     Block,
    pub(super) position:  usize,
    pub(super) call:      Inst,
    pub(super) body:      &'b Body<'b>,
    /// Whether the copy releases the stack it allocates where the call
    /// would have returned: a stack save before it and a restore after.
    pub(super) own_stack: bool,
    /// Each function's [`crate::ir::Function::nothrow`], whose copied calls
    /// get no unwind edge.
    pub(super) nothrow:   &'b [bool],
}

/// Each function's [`crate::ir::Function::nothrow`], by its index.
pub(super) fn nothrow_functions<'s>(module: &Module<'_>, scratch: &'s Bump) -> ArenaVec<'s, bool> {
    let mut nothrow = ArenaVec::with_capacity_in(module.functions().count(), scratch);
    nothrow.extend(module.functions().map(|(_, function)| function.nothrow));
    nothrow
}

/// Expands `sites`, which hold each block's calls together and in program
/// order. A block with several is split in one pass over its instructions
/// ([`Splitting`]), so the cost is linear in the block and the copies.
pub(super) fn expand_sites(draft: &mut Draft<'_, '_>, sites: &[Site<'_>]) {
    let mut open: Option<(Block, Splitting<'_>)> = None;
    // The landing blocks split for copies so far (`Landing::of`).
    let mut split = ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, draft.scratch);
    for site in sites {
        if open.as_ref().is_none_or(|&(block, _)| block != site.block) {
            if let Some((_, splitting)) = open.take() {
                splitting.finish(draft);
            }
            open = Some((site.block, Splitting::begin(draft, site.block)));
        }
        if let Some((_, splitting)) = &mut open {
            splitting.expand(draft, site, &mut split);
        }
    }
    if let Some((_, splitting)) = open {
        splitting.finish(draft);
    }
}

/// A block being split at its calls, first to last. Its instructions are
/// taken out once; each expansion gives the block that ends at the call the
/// instructions since the call before, and the rest wait here for the next
/// call or [`Self::finish`], so none is copied more than once. Copying the
/// whole remainder into each continuation made a block of `n` calls cost
/// `n` squared in time and scratch memory.
struct Splitting<'s> {
    /// The block that takes the instructions up to the next call: the
    /// original block, then the continuation of the last expansion.
    current: Block,
    /// The original block's instructions.
    insts:   ArenaVec<'s, Inst>,
    /// How many of them have been placed or expanded.
    placed:  usize,
}

impl<'s> Splitting<'s> {
    fn begin(draft: &mut Draft<'_, 's>, block: Block) -> Self {
        let scratch = draft.scratch;
        let insts = std::mem::replace(&mut draft.block_mut(block).insts, ArenaVec::new_in(scratch));
        Self {
            current: block,
            insts,
            placed: 0,
        }
    }

    /// Gives the last continuation the instructions after the last call.
    fn finish(self, draft: &mut Draft<'_, 's>) {
        draft
            .block_mut(self.current)
            .insts
            .extend_from_slice(&self.insts[self.placed..]);
    }

    /// Ends the current block at the site's call, reserves all copied
    /// definitions before remapping operands (layout need not be dominance
    /// order), and joins every return in a continuation, which takes the
    /// block's terminator and becomes the current block.
    fn expand(
        &mut self,
        draft: &mut Draft<'_, 's>,
        site: &Site<'_>,
        split: &mut ArenaSet<'s, Block>,
    ) {
        let scratch = draft.scratch;
        let (block, body, call) = (self.current, site.body, site.call);
        draft
            .block_mut(block)
            .insts
            .extend_from_slice(&self.insts[self.placed..site.position]);
        self.placed = site.position + 1;
        let call_location = draft.location(call);
        let InstData::Call { args, .. } = *draft.inst(call) else {
            unreachable!()
        };
        let arguments = scratch.alloc_slice_fill_iter(
            draft
                .call_operands(call, args)
                .iter()
                .map(|&arg| draft.resolve(arg)),
        );
        // The callee's dynamic allocations are released where the call
        // would have returned, so a call in a loop does not grow the stack
        // (LLVM's `InlineFunction` inserts `stacksave`/`stackrestore`).
        // C99: §6.2.4p6, p. 32; PDF p. 44.
        let save = site.own_stack.then(|| {
            let position = draft.block(block).insts.len();
            let save = draft.add_inst(
                block,
                position,
                InstData::Nullary {
                    opcode: Opcode::StackSave,
                    ty:     Type::Ptr,
                },
                Some(Type::Ptr),
            );
            let inst = draft.block(block).insts[position];
            draft.set_location(inst, call_location);
            save.expect("a stack save has a result")
        });
        // A call a `try` guards unwinds into its landing block: so does
        // every call of the copy, and the copy's `resume`s continue there.
        let landing = (site.position + 1 == self.insts.len())
            .then(|| match &draft.block(block).term {
                | Term::Try { unwind, .. } => Some(unwind.clone()),
                | _ => None,
            })
            .flatten()
            .map(|unwind| Landing::of(draft, unwind, split));
        let continuation = draft.add_block();
        if let Some(result) = draft.inst_result(call) {
            let param = draft.add_block_param(continuation, draft.value_type(result));
            draft.replace(result, param);
        }
        let term = match std::mem::replace(&mut draft.block_mut(block).term, Term::Unreachable) {
            // The copy of the guarded call returns where the call would
            // have; a `try` after an earlier call guards a later one.
            | Term::Try { normal, .. } if landing.is_some() => Term::Jump(normal),
            | term => term,
        };
        draft.block_mut(continuation).term = term;
        draft.block_mut(continuation).term_location = draft.block(block).term_location;
        draft.remove_inst(call);
        if let Some(save) = save {
            // Before the code that follows the call, at its location.
            let location = self
                .insts
                .get(self.placed)
                .map_or(draft.block(continuation).term_location, |&next| {
                    draft.location(next)
                });
            _ = draft.add_inst(
                continuation,
                0,
                InstData::Unary {
                    opcode: Opcode::StackRestore,
                    ty:     Type::Ptr,
                    arg:    save,
                },
                None,
            );
            let inst = draft.block(continuation).insts[0];
            draft.set_location(inst, location);
        }
        self.current = continuation;

        let slots = draft.add_inlined_slots(body);
        let mut blocks = ArenaVec::new_in(scratch);
        for _ in body.blocks() {
            blocks.push(draft.add_block());
        }
        let mut values = ArenaVec::new_in(scratch);
        values.resize(body.value_count(), None);
        let entry = body.entry_block().expect("verified callee has an entry");
        for (&param, &arg) in body.block_params(entry).iter().zip(arguments.iter()) {
            values[param.index()] = Some(arg);
        }
        let mut instructions = ArenaVec::new_in(scratch);
        instructions.resize(body.inst_count(), None);
        // The block of the copy that ends as each callee block does: its
        // copy, or the last piece of it when calls split it.
        let mut ends = ArenaVec::with_capacity_in(body.block_count(), scratch);
        for old_block in body.blocks() {
            let mut new_block = blocks[old_block.index()];
            if old_block != entry {
                for &param in body.block_params(old_block) {
                    values[param.index()] =
                        Some(draft.add_block_param(new_block, body.value_type(param)));
                }
            }
            let guarded = body.guarded_call(old_block);
            for &old in body.block_insts(old_block) {
                if body.inst(old).is_terminator() {
                    continue;
                }
                let result_type = body.inst_result(old).map(|value| body.value_type(value));
                let index = draft.block(new_block).insts.len();
                let result = draft.add_inst(new_block, index, *body.inst(old), result_type);
                let new_inst = draft.block(new_block).insts[index];
                let location = draft.inlined_location(body.inst_location(old), call_location);
                draft.set_location(new_inst, location);
                instructions[old.index()] = Some(new_inst);
                if let Some(value) = body.inst_result(old) {
                    values[value.index()] = result;
                }
                if let Some(landing) = &landing
                    && Some(old) != guarded
                    && match *body.inst(old) {
                        | InstData::Call { func, .. } => !site.nothrow[func.index()],
                        | InstData::CallIndirect { .. } => true,
                        | _ => false,
                    }
                {
                    // The copied call may unwind: it ends its block with a
                    // `try` into the call site's landing block, unless its
                    // callee is `nothrow`, which lowering gives no edge
                    // either.
                    let next = draft.add_block();
                    draft.block_mut(new_block).term = Term::Try {
                        normal: Edge {
                            target: next,
                            args:   ArenaVec::new_in(scratch),
                        },
                        unwind: landing.unwind.clone(),
                    };
                    draft.block_mut(new_block).term_location = location;
                    new_block = next;
                }
            }
            ends.push(new_block);
        }
        for declared in body.declared_variables() {
            let place = match declared.place {
                | VariablePlace::Slot(slot) => Some(VariablePlace::Slot(slots[slot.index()])),
                | VariablePlace::Address(value) =>
                    values[value.index()].map(VariablePlace::Address),
            };
            if let Some(place) = place
                && let Some(location) =
                    draft.inlined_location(Some(declared.location), call_location)
            {
                draft.add_variable(DeclaredVariable {
                    variable: declared.variable,
                    place,
                    location,
                });
            }
        }
        let map =
            |value: Value| values[value.index()].expect("every callee definition was reserved");
        for old_block in body.blocks() {
            for &old in body.block_insts(old_block) {
                if let Some(new_inst) = instructions[old.index()] {
                    let data = remap_inst(*body.inst(old), &map, &slots);
                    draft.replace_inst(new_inst, data);
                    if let Some(id) = body.call_diagnostic(old) {
                        draft.set_call_diagnostic(new_inst, id);
                    }
                    if let Some(bits) = body.const_bits(body.inst(old)) {
                        draft.set_const_bits(new_inst, bits);
                    }
                    if let InstData::Atomic { args, .. }
                    | InstData::Call { args, .. }
                    | InstData::CallIndirect { args, .. }
                    | InstData::InlineAsm { args, .. }
                    | InstData::Intrinsic { args, .. } = data
                    {
                        let mapped = scratch
                            .alloc_slice_fill_iter(body.value_list(args).iter().map(|&v| map(v)));
                        draft.set_call_args(new_inst, mapped);
                    }
                }
            }
            let old_term = body
                .terminator(old_block)
                .expect("verified callee has terminators");
            let end = ends[old_block.index()];
            let term = remap_term(body, old_term, &blocks, &map, continuation, scratch);
            draft.block_mut(end).term = match (term, &landing) {
                | (Term::Resume(exception), Some(landing)) => landing.resume(draft, exception),
                | (term, _) => term,
            };
            draft.block_mut(end).term_location =
                draft.inlined_location(body.inst_location(old_term), call_location);
        }
        draft.block_mut(block).term = Term::Jump(Edge {
            target: blocks[entry.index()],
            args:   ArenaVec::new_in(scratch),
        });
        draft.block_mut(block).term_location = call_location;
    }
}

fn remap_inst(mut data: InstData, map: &impl Fn(Value) -> Value, slots: &[StackSlot]) -> InstData {
    match &mut data {
        | InstData::Binary { args, .. }
        | InstData::IntCompare { args, .. }
        | InstData::FloatCompare { args, .. }
        | InstData::Store { args, .. } => *args = args.map(map),
        | InstData::Select { args, .. }
        | InstData::MemoryRange { args, .. }
        | InstData::Apply { args } => *args = args.map(map),
        | InstData::Unary { arg, .. }
        | InstData::VaArgAggregate { list: arg, .. }
        | InstData::DynAlloca { size: arg, .. }
        | InstData::ObjectSize { ptr: arg, .. }
        | InstData::IsConstant { arg } => *arg = map(*arg),
        | InstData::Load { addr, .. } => *addr = map(*addr),
        | InstData::StackAddr { slot } => *slot = slots[slot.index()],
        // A copied call no longer ends the function its `return` ends, which
        // becomes a jump to the call site's continuation: it is an ordinary
        // call, as LLVM's inliner makes the `musttail` calls it copies
        // into a call site that is not one. `run` copies no `musttail` call
        // into a `musttail` call site.
        | InstData::Call { tail, .. } | InstData::CallIndirect { tail, .. } =>
            *tail = TailCall::None,
        // Constants and calls get owned pool data in expand; symbol ids are
        // module-wide.
        | _ => {},
    }
    data
}

fn remap_term<'s>(
    body: &Body<'_>,
    inst: Inst,
    blocks: &[Block],
    map: &impl Fn(Value) -> Value,
    continuation: Block,
    scratch: &'s Bump,
) -> Term<'s> {
    let edge = |call| {
        let (target, args) = body.block_call(call);
        let mut mapped = ArenaVec::new_in(scratch);
        mapped.extend(args.iter().map(|&v| map(v)));
        Edge {
            target: blocks[target.index()],
            args:   mapped,
        }
    };
    match *body.inst(inst) {
        | InstData::Jump { dest } => Term::Jump(edge(dest)),
        | InstData::Brif { cond, dests } => Term::Brif {
            cond:      map(cond),
            then:      edge(dests[0]),
            otherwise: edge(dests[1]),
        },
        | InstData::Switch {
            value,
            default,
            cases,
        } => {
            let mut mapped = ArenaVec::new_in(scratch);
            mapped.extend(
                body.switch_cases(cases)
                    .map(|(bits, call)| (bits, edge(call))),
            );
            Term::Switch {
                value:   map(value),
                default: edge(default),
                cases:   mapped,
            }
        },
        | InstData::Return { value } => {
            let mut args = ArenaVec::new_in(scratch);
            args.extend(value.map(map));
            Term::Jump(Edge {
                target: continuation,
                args,
            })
        },
        | InstData::Unreachable => Term::Unreachable,
        | InstData::Try { dests } => Term::Try {
            normal: edge(dests[0]),
            unwind: edge(dests[1]),
        },
        | InstData::Resume { exception } => Term::Resume(map(exception)),
        | _ => unreachable!("verified block ends in a terminator"),
    }
}

/// Where a copy expanded at a call that a `try` guards unwinds to: the
/// call site's unwind edge, for the copied calls, and the block its landing
/// block jumps to, for the copied `resume`s, as LLVM's inliner sends an
/// inlined `resume` to the caller's landing pad. The landing block of the
/// site is split first into a new landing block that holds only its
/// `landing_pad` and a `jump` to the old one, which takes the exception
/// object as a parameter.
struct Landing<'s> {
    /// The call site's unwind edge.
    unwind:    Edge<'s>,
    /// What the landing block's `jump` names: its target and arguments, in
    /// terms of the landing block's parameters and its exception.
    next:      Edge<'s>,
    /// The landing block's parameters, which the site's unwind edge fills.
    params:    ArenaVec<'s, Value>,
    /// The landing block's exception object.
    exception: Value,
}

impl<'s> Landing<'s> {
    /// The landing of the site whose unwind edge is `unwind`, after
    /// splitting its landing block, unless an earlier copy did (`split`
    /// holds those): code after the landing block, even the block it jumps
    /// to, may read its `landing_pad` directly, which a copied `resume`
    /// would not define.
    fn of(
        draft: &mut Draft<'_, 's>,
        mut unwind: Edge<'s>,
        split: &mut ArenaSet<'s, Block>,
    ) -> Self {
        let block = unwind.target;
        if !split.contains(&block) {
            let pad = draft
                .block(block)
                .insts
                .iter()
                .copied()
                .find(|&inst| !draft.is_removed(inst))
                .expect("a landing block starts with `landing_pad`");
            unwind.target = split_landing_block(draft, block, pad);
            _ = split.insert(unwind.target);
        }
        let scratch = draft.scratch;
        let landing = unwind.target;
        let Term::Jump(next) = &draft.block(landing).term else {
            unreachable!("the landing block jumps on")
        };
        let mut args = ArenaVec::with_capacity_in(next.args.len(), scratch);
        args.extend(next.args.iter().map(|&arg| draft.resolve(arg)));
        let next = Edge {
            target: next.target,
            args,
        };
        let mut params = ArenaVec::new_in(scratch);
        params.extend_from_slice(&draft.block(landing).params);
        let exception = draft
            .block(landing)
            .insts
            .iter()
            .copied()
            .find(|&inst| !draft.is_removed(inst))
            .and_then(|inst| draft.inst_result(inst))
            .expect("`landing_pad` has a result");
        Self {
            unwind,
            next,
            params,
            exception,
        }
    }

    /// A copied `resume` of `exception`: a jump where the landing block
    /// goes, with the site's unwind arguments for its parameters.
    fn resume(&self, draft: &Draft<'_, 's>, exception: Value) -> Term<'s> {
        let mut args = ArenaVec::with_capacity_in(self.next.args.len(), draft.scratch);
        args.extend(self.next.args.iter().map(|&arg| {
            if arg == self.exception {
                exception
            } else if let Some(position) = self.params.iter().position(|&param| param == arg) {
                draft.resolve(self.unwind.args[position])
            } else {
                arg
            }
        }));
        Term::Jump(Edge {
            target: self.next.target,
            args,
        })
    }
}

/// Makes the landing block `block`, whose `landing_pad` is `pad`, an
/// ordinary block that takes the exception object as a new last
/// parameter, and sends every unwind edge into it to a new landing block
/// that only passes its parameters and exception object on.
fn split_landing_block(draft: &mut Draft<'_, '_>, block: Block, pad: Inst) -> Block {
    let scratch = draft.scratch;
    let landing = draft.add_block();
    let mut args = ArenaVec::new_in(scratch);
    for index in 0..draft.block(block).params.len() {
        let ty = draft.value_type(draft.block(block).params[index]);
        args.push(draft.add_block_param(landing, ty));
    }
    let exception = draft
        .add_inst(landing, 0, InstData::LandingPad, Some(Type::Ptr))
        .expect("`landing_pad` has a result");
    args.push(exception);
    let old = draft.inst_result(pad).expect("`landing_pad` has a result");
    let param = draft.add_block_param(block, Type::Ptr);
    draft.replace(old, param);
    draft.remove_inst(pad);
    draft.block_mut(block).insts.retain(|&inst| inst != pad);
    draft.block_mut(landing).term = Term::Jump(Edge {
        target: block,
        args,
    });
    for source in 0..draft.block_count() {
        let source = Block::new(source);
        if !draft.block(source).alive {
            continue;
        }
        if let Term::Try { unwind, .. } = &mut draft.block_mut(source).term
            && unwind.target == block
        {
            unwind.target = landing;
        }
    }
    landing
}

/// Original module call graph: SCC membership stays valid while calls are
/// expanded. Removing calls cannot introduce a new recursive component.
pub(super) struct CallGraph<'s> {
    pub(super) order: ArenaVec<'s, FuncId>,
    /// The function whose body a direct call of each function runs when it
    /// is expanded: the function itself, or for an external declaration
    /// with an inline copy ([`Module::inline_copy_target`]) the copy, as
    /// LLVM expands a call of a function with an `available_externally`
    /// body. A call of a C99 inline function may use the inline definition
    /// or the external one; the call stays a call of the external one
    /// wherever it is not expanded. C99: §6.7.4p6, pp. 112-113;
    /// PDF pp. 124-125.
    bodies:           ArenaVec<'s, FuncId>,
    /// [`nothrow_functions`].
    nothrow:          ArenaVec<'s, bool>,
    recursive:        ArenaVec<'s, bool>,
    unsafe_frame:     ArenaVec<'s, bool>,
}

impl<'s> CallGraph<'s> {
    /// Iterative Tarjan traversal: a DFS frame records the next outgoing
    /// edge, while a separate component stack holds unresolved SCC members.
    /// SCCs leave the stack in callee-before-caller order, including forward
    /// declarations and disconnected functions. No IR traversal recurses.
    pub(super) fn compute(module: &Module<'_>, scratch: &'s Bump) -> Self {
        let count = module.functions().count();
        let mut edges = ArenaVec::new_in(scratch);
        let mut nodes = ArenaVec::new_in(scratch);
        let mut unsafe_frame = ArenaVec::new_in(scratch);
        // Where a returns-twice address escapes, any indirect call may be
        // one, so its frame is kept like a direct caller's.
        let indirect_returns_twice = module.returns_twice_escapes();
        let mut bodies = ArenaVec::with_capacity_in(count, scratch);
        bodies.extend(module.functions().map(|(func, _)| func));
        for (copy, _) in module.functions() {
            if let Some(external) = module.inline_copy_target(copy) {
                bodies[external.index()] = copy;
            }
        }
        for (id, function) in module.functions() {
            let mut calls = ArenaVec::new_in(scratch);
            let mut unsafe_body = module.returns_twice(id);
            if let Some(body) = &function.body {
                for block in body.blocks() {
                    for &inst in body.block_insts(block) {
                        match *body.inst(inst) {
                            | InstData::Call { func, .. } => calls.push(bodies[func.index()]),
                            | InstData::FuncAddr { func } =>
                                unsafe_body |= module.returns_twice(func),
                            | InstData::CallIndirect { .. } =>
                                unsafe_body |= indirect_returns_twice,
                            | _ => {},
                        }
                        unsafe_body |= matches!(
                            body.inst(inst).opcode(),
                            Opcode::VaStart
                                | Opcode::DynAlloca
                                | Opcode::StackSave
                                | Opcode::StackRestore
                                | Opcode::SjljSetjmp
                                | Opcode::ApplyArgs
                                | Opcode::Apply
                                | Opcode::ApplyReturn
                        );
                    }
                }
            }
            edges.push(calls);
            nodes.push(Node {
                index:    None,
                low:      0,
                on_stack: false,
            });
            unsafe_frame.push(unsafe_body);
        }
        let mut recursive = ArenaVec::new_in(scratch);
        recursive.resize(count, false);
        let mut order = ArenaVec::new_in(scratch);
        let mut dfs: ArenaVec<'s, Frame> = ArenaVec::new_in(scratch);
        let mut component = ArenaVec::new_in(scratch);
        let mut members = ArenaVec::new_in(scratch);
        let mut next_index = 0;
        for (root, _) in module.functions() {
            if nodes[root.index()].index.is_some() {
                continue;
            }
            enter(root, &mut nodes, &mut component, &mut dfs, &mut next_index);
            while let Some(frame) = dfs.last_mut() {
                let func = frame.func;
                if let Some(&callee) = edges[func.index()].get(frame.next_edge) {
                    frame.next_edge += 1;
                    if let Some(index) = nodes[callee.index()].index {
                        if nodes[callee.index()].on_stack {
                            nodes[func.index()].low = nodes[func.index()].low.min(index);
                        }
                    } else {
                        enter(
                            callee,
                            &mut nodes,
                            &mut component,
                            &mut dfs,
                            &mut next_index,
                        );
                    }
                    continue;
                }
                _ = dfs.pop();
                let node = nodes[func.index()];
                if node.index == Some(node.low) {
                    members.clear();
                    loop {
                        let member = component.pop().expect("the SCC root is on the stack");
                        nodes[member.index()].on_stack = false;
                        members.push(member);
                        if member == func {
                            break;
                        }
                    }
                    let cyclic = members.len() > 1 || edges[func.index()].contains(&func);
                    let unsafe_scc = members.iter().any(|f| {
                        unsafe_frame[f.index()]
                            || edges[f.index()]
                                .iter()
                                .any(|callee| unsafe_frame[callee.index()])
                    });
                    for &member in &members {
                        recursive[member.index()] = cyclic;
                        unsafe_frame[member.index()] = unsafe_scc;
                        if module.function(member).body.is_some() {
                            order.push(member);
                        }
                    }
                }
                if let Some(parent) = dfs.last() {
                    nodes[parent.func.index()].low = nodes[parent.func.index()].low.min(node.low);
                }
            }
        }
        Self {
            order,
            bodies,
            nothrow: nothrow_functions(module, scratch),
            recursive,
            unsafe_frame,
        }
    }
}

#[derive(Clone, Copy)]
struct Node {
    index:    Option<usize>,
    low:      usize,
    on_stack: bool,
}
struct Frame {
    func:      FuncId,
    next_edge: usize,
}

fn enter<'s>(
    func: FuncId,
    nodes: &mut [Node],
    component: &mut ArenaVec<'s, FuncId>,
    dfs: &mut ArenaVec<'s, Frame>,
    next_index: &mut usize,
) {
    nodes[func.index()] = Node {
        index:    Some(*next_index),
        low:      *next_index,
        on_stack: true,
    };
    *next_index += 1;
    component.push(func);
    dfs.push(Frame { func, next_edge: 0 });
}
