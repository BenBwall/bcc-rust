//! Closing the `is_constant` queries: GCC's `__builtin_constant_p` answered
//! late, after inlining and constant propagation, as GCC answers it when
//! optimizing and as LLVM's `llvm.is.constant` does for Clang.
//!
//! A query is open while the pipeline runs. `fold` answers it `true` as
//! soon as its operand is a constant, in whatever function the query has
//! been inlined into; an open query is copied open, so a callee that could
//! not tell is asked again in each caller that passes it a constant.
//! [`resolve_constant_queries`] then closes what is left, so that no back
//! end sees one.
//!
//! Closing is lowering, not optimization: it runs whatever `--passes` and
//! `--opt-bisect-limit` say, is not counted as a rewrite, and so does
//! nothing a pass could be asked not to do. Like LLVM's
//! `LowerConstantIntrinsics`, it
//!
//! 1. answers each query: `true` if its operand is a constant as the IR stands
//!    (the always-inline expansion substitutes arguments after the pipeline),
//!    else `false`;
//! 2. folds the instructions and branches that use an answer, and those that
//!    use what that folded, and no others; a block parameter that receives one
//!    constant on every edge left into it, where an answer removed one of its
//!    edges or passes it a value, is that constant, so its uses fold too:
//!    `__builtin_constant_p (x) ? f () : 0` is 0 below the join, and a join
//!    below that which receives that 0 is 0 in turn;
//! 3. removes the blocks this made unreachable, and only those: a block that
//!    nothing reached before stays, for `simplify-cfg`, and so does one that
//!    such a block still branches to; a value that a removed block defined and
//!    a staying one uses becomes poison there, since no use of it runs; and
//! 4. removes the instructions this left without a use, starting from the
//!    operands of what it folded or removed: the query's operand, which
//!    lowering computed only for the query.
//!
//! ```text
//! v1 = is_constant v0        v1 = false, so v2 = 0
//! v2 = zext.i32 v1           v4 = v3: the sum of zero and v3
//! v3 = imul.i32 v0, 0        v3 stays: no answer reaches it, and
//! v4 = iadd.i32 v2, v3         folding it is `fold`'s rewrite
//! ```
//!
//! `false` is always a correct answer (GCC manual: "a return of 0 does not
//! indicate that the expression is not a constant, but merely that GCC
//! cannot prove it is a constant"), so a pipeline that stops early, an
//! explicit `--passes` list or `--opt-bisect-limit` only makes fewer
//! queries true. A callee that the inliner refuses, for its size with both
//! arms of the query still in it, keeps `false`.
//!
//! The operand of a query is code the source never evaluates. Lowering
//! emits a query only for an operand whose instructions may run
//! speculatively (`Analyzer::speculatable_query_operand`), so nothing
//! depends on step 4 for its meaning.
//!
//! GNU extension: GCC manual, "Other Built-in Functions Provided by GCC",
//! `__builtin_constant_p`.

use super::{
    dce,
    draft::{
        Constant,
        Draft,
        Term,
    },
    fold,
    report::OptimizationReport,
};
use crate::{
    ir::{
        Block,
        Body,
        Entity,
        FuncId,
        Inst,
        InstData,
        Module,
        Opcode,
        Signature,
        Type,
        Value,
        ValueDef,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Answers every `is_constant` left in `module`: `true` where the operand
/// is a constant, else `false`. Afterwards no function has one, so the back
/// ends agree. This is mandatory lowering: it is not counted against
/// `--opt-bisect-limit` or in `--time-passes`, and besides the answers it
/// changes only what they decide (the module documentation's steps).
pub(crate) fn resolve_constant_queries(module: &mut Module<'_>, scratch: &Bump) {
    let functions = scratch.alloc_slice_fill_iter(
        module
            .functions()
            .filter(|(_, function)| function.body.as_ref().is_some_and(has_queries))
            .map(|(func, _)| func),
    );
    let mut function_scratch = Bump::new();
    for &func in &*functions {
        resolve_function(module, func, &function_scratch);
        function_scratch.reset();
    }
}

/// Whether `body` has an `is_constant`.
fn has_queries(body: &Body<'_>) -> bool {
    body.blocks().any(|block| {
        body.block_insts(block)
            .iter()
            .any(|&inst| body.inst(inst).opcode() == Opcode::IsConstant)
    })
}

fn resolve_function(module: &mut Module<'_>, func: FuncId, scratch: &Bump) {
    let Some(body) = module.function_mut(func).body.take() else {
        return;
    };
    let signature = module.function_signature(func);
    let mut draft = Draft::lift(&body, scratch);
    draft.keep_floating_environment(module.floating_environment_access());
    // The blocks reachable and the edges into each before any answer, which
    // tell what the answers cut off.
    let before = draft.reachable();
    let edges_before = incoming_edges(&draft, &before);
    // The values an answer changed: each query, each instruction that
    // folded because an operand of it is one of these, and each block
    // parameter they made a constant.
    let mut decided = ArenaVec::new_in(scratch);
    // What the folded and removed code used, which may now be unused.
    let mut released = ArenaVec::new_in(scratch);
    // A definition precedes its uses in this order, except through block
    // parameters, which the rounds after the first take in.
    loop {
        decided.resize(draft.value_count(), false);
        let mut changed = false;
        for block in draft.reverse_post_order() {
            changed |= answer_block(&mut draft, block, signature, &mut decided, &mut released);
        }
        if !decide_parameters(&mut draft, &edges_before, &mut decided) && !changed {
            break;
        }
    }
    answer_unreachable_queries(&mut draft, &mut released);
    let removed = cut_off(&draft, &before);
    release_removed(&draft, &removed, &mut released);
    poison_dangling_uses(&mut draft, &removed);
    for index in 0..removed.len() {
        if removed[index] {
            _ = draft.retire_block(Block::new(index));
        }
    }
    remove_unused(&mut draft, released);
    draft.sweep();
    draft.lower(module, func);
}

/// Answers the queries of `block` and folds what uses an answer there, its
/// terminator included. Returns whether anything changed.
fn answer_block<'s>(
    draft: &mut Draft<'_, 's>,
    block: Block,
    signature: Signature<'_>,
    decided: &mut [bool],
    released: &mut ArenaVec<'s, Value>,
) -> bool {
    let mut changed = false;
    for index in 0..draft.block(block).insts.len() {
        let inst = draft.block(block).insts[index];
        if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
            continue;
        }
        let Some(result) = draft.inst_result(inst) else {
            continue;
        };
        if decided[result.index()] {
            continue;
        }
        let mark = released.len();
        draft.for_each_operand(inst, |value| released.push(value));
        let folded = if let InstData::IsConstant { arg } = *draft.inst(inst) {
            let answer = fold::is_number(draft, arg);
            draft.set_constant(inst, Constant::Int(Type::I1, u128::from(answer)));
            true
        } else {
            uses_decided(draft, inst, decided) && fold::fold_one(draft, inst, signature)
        };
        if folded {
            decided[result.index()] = true;
            changed = true;
        } else {
            released.truncate(mark);
        }
    }
    let condition = match draft.block(block).term {
        | Term::Brif { cond, .. } => Some(cond),
        | Term::Switch { value, .. } => Some(value),
        | _ => None,
    };
    if let Some(value) = condition
        && is_decided(decided, value)
    {
        // The branch gives up its condition and the arguments of the
        // edges it drops.
        let mark = released.len();
        released.push(draft.resolve(value));
        for edge in draft.block(block).term.edges() {
            released.extend(edge.args.iter().map(|&arg| draft.resolve(arg)));
        }
        if fold::fold_terminator(draft, block, &mut OptimizationReport::new(None)) {
            changed = true;
        } else {
            released.truncate(mark);
        }
    }
    changed
}

/// Answers the queries in the blocks the rounds did not visit, which
/// nothing reaches, so that no back end sees one. Nothing there folds.
fn answer_unreachable_queries<'s>(draft: &mut Draft<'_, 's>, released: &mut ArenaVec<'s, Value>) {
    let mut blocks = ArenaVec::new_in(draft.scratch);
    blocks.extend(draft.alive_blocks());
    for block in blocks {
        for index in 0..draft.block(block).insts.len() {
            let inst = draft.block(block).insts[index];
            if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
                continue;
            }
            if let InstData::IsConstant { arg } = *draft.inst(inst) {
                let answer = fold::is_number(draft, arg);
                released.push(draft.resolve(arg));
                draft.set_constant(inst, Constant::Int(Type::I1, u128::from(answer)));
            }
        }
    }
}

/// What a block parameter receives on the edges from reachable blocks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Received {
    Nothing,
    One(Constant),
    Varies,
}

/// Makes each parameter of a reachable block that receives one constant on
/// every edge from a reachable block that constant, where the answers
/// removed an edge into the block (it has fewer than `edges_before`) or an
/// edge passes it a value an answer changed. A parameter a loop passes
/// back to itself receives nothing new on that edge. Returns whether it
/// decided one.
fn decide_parameters(
    draft: &mut Draft<'_, '_>,
    edges_before: &[u32],
    decided: &mut ArenaVec<'_, bool>,
) -> bool {
    let reachable = draft.reachable();
    let edges_now = incoming_edges(draft, &reachable);
    let mut received = ArenaVec::new_in(draft.scratch);
    received.resize(draft.value_count(), Received::Nothing);
    let mut answered = ArenaVec::new_in(draft.scratch);
    answered.resize(reachable.len(), false);
    for block in draft.alive_blocks() {
        if !reachable[block.index()] {
            continue;
        }
        for edge in draft.block(block).term.edges() {
            let params = &draft.block(edge.target).params;
            for (&param, &written) in params.iter().zip(edge.args.iter()) {
                let arg = draft.resolve(written);
                if arg == draft.resolve(param) {
                    continue;
                }
                // The argument as written may be a folded instruction that
                // `fold` replaced by an operand, or a parameter decided in an
                // earlier round, which now resolves to its constant.
                answered[edge.target.index()] |=
                    is_decided(decided, written) || is_decided(decided, arg);
                let slot = &mut received[param.index()];
                *slot = match (*slot, draft.constant(arg)) {
                    | (Received::Nothing, Some(constant)) => Received::One(constant),
                    | (Received::One(first), Some(constant)) if first == constant => *slot,
                    | _ => Received::Varies,
                };
            }
        }
    }
    let mut changed = false;
    for index in 0..reachable.len() {
        if !reachable[index] || !(answered[index] || edges_now[index] < edges_before[index]) {
            continue;
        }
        let block = Block::new(index);
        for position in 0..draft.block(block).params.len() {
            let param = draft.block(block).params[position];
            let Received::One(constant) = received[param.index()] else {
                continue;
            };
            if is_decided(decided, param) {
                continue;
            }
            let value = draft.add_constant(constant);
            draft.replace(param, value);
            // Both are decided: an edge out of the block passes the constant.
            decided.resize(draft.value_count(), false);
            decided[param.index()] = true;
            decided[value.index()] = true;
            changed = true;
        }
    }
    changed
}

/// How many edges lead to each block from the live blocks `reachable`
/// marks.
fn incoming_edges<'s>(draft: &Draft<'_, 's>, reachable: &[bool]) -> ArenaVec<'s, u32> {
    let mut counts = ArenaVec::new_in(draft.scratch);
    counts.resize(reachable.len(), 0_u32);
    for block in draft.alive_blocks() {
        if reachable[block.index()] {
            for edge in draft.block(block).term.edges() {
                counts[edge.target.index()] += 1;
            }
        }
    }
    counts
}

/// The blocks the answers cut off: reachable before them and not now. A
/// block that was unreachable before is no answer's work and stays, and so
/// does every block such a block still branches to, which it needs alive.
fn cut_off<'s>(draft: &Draft<'_, 's>, before: &[bool]) -> ArenaVec<'s, bool> {
    let now = draft.reachable();
    let mut removed = ArenaVec::new_in(draft.scratch);
    removed.resize(now.len(), false);
    let mut kept = ArenaVec::new_in(draft.scratch);
    for block in draft.alive_blocks() {
        let index = block.index();
        if now[index] {
            continue;
        }
        if before[index] {
            removed[index] = true;
        } else {
            kept.push(block);
        }
    }
    while let Some(block) = kept.pop() {
        for edge in draft.block(block).term.edges() {
            if removed[edge.target.index()] {
                removed[edge.target.index()] = false;
                kept.push(edge.target);
            }
        }
    }
    removed
}

/// Replaces each value that a block about to be removed defines, as a
/// parameter or a result, and that a block staying still uses, with poison.
/// Such a use is in a block nothing reached before the answers, or one only
/// such a block reaches (a definition in a removed block dominated every
/// reachable use before, so it still does, and the block of a reachable use
/// stays reachable), so it never runs.
fn poison_dangling_uses(draft: &mut Draft<'_, '_>, removed: &[bool]) {
    let mut in_removed = ArenaVec::new_in(draft.scratch);
    in_removed.resize(draft.inst_count(), false);
    for block in draft.alive_blocks() {
        if removed[block.index()] {
            for &inst in &draft.block(block).insts {
                in_removed[inst.index()] = true;
            }
        }
    }
    let mut dangling = ArenaVec::new_in(draft.scratch);
    for block in draft.alive_blocks() {
        if removed[block.index()] {
            continue;
        }
        let data = draft.block(block);
        let mut visit = |value: Value| {
            let value = draft.resolve(value);
            let gone = match draft.value_def(value) {
                | ValueDef::Param(def, _) => removed[def.index()],
                | ValueDef::Result(inst) => in_removed.get(inst.index()).copied().unwrap_or(false),
            };
            if gone {
                dangling.push(value);
            }
        };
        for &inst in &data.insts {
            if !draft.is_removed(inst) {
                draft.for_each_operand(inst, &mut visit);
            }
        }
        data.term.for_each_control_operand(&mut visit);
        for edge in data.term.edges() {
            edge.args.iter().for_each(|&value| visit(value));
        }
    }
    for value in dangling {
        // A value listed twice is replaced the first time.
        if draft.resolve(value) == value {
            let poison = draft.add_constant(Constant::Poison(draft.value_type(value)));
            draft.replace(value, poison);
        }
    }
}

/// Whether `value` is one an answer changed. A value added after the
/// answers began is none.
fn is_decided(decided: &[bool], value: Value) -> bool {
    decided.get(value.index()).copied().unwrap_or(false)
}

/// Whether an operand of `inst`, as the instruction was before any answer,
/// is a value an answer changed. Only the instructions `fold` rewrites are
/// asked.
fn uses_decided(draft: &Draft<'_, '_>, inst: Inst, decided: &[bool]) -> bool {
    let decided = |value: Value| is_decided(decided, value);
    match *draft.inst(inst) {
        | InstData::Binary { args, .. } | InstData::IntCompare { args, .. } =>
            args.into_iter().any(decided),
        | InstData::Select { args, .. } => args.into_iter().any(decided),
        | InstData::Unary { arg, .. } => decided(arg),
        | _ => false,
    }
}

/// Adds to `released` every value the blocks about to be removed use: the
/// operands of their instructions and terminators and the arguments of
/// their edges.
fn release_removed<'s>(
    draft: &Draft<'_, 's>,
    removed: &[bool],
    released: &mut ArenaVec<'s, Value>,
) {
    for block in draft.alive_blocks() {
        if !removed[block.index()] {
            continue;
        }
        let data = draft.block(block);
        for &inst in &data.insts {
            if !draft.is_removed(inst) {
                draft.for_each_operand(inst, |value| released.push(value));
            }
        }
        data.term
            .for_each_control_operand(|value| released.push(draft.resolve(value)));
        for edge in data.term.edges() {
            released.extend(edge.args.iter().map(|&value| draft.resolve(value)));
        }
    }
}

/// Removes each instruction among the definitions of `released` whose
/// result has no use left and whose removal changes nothing else, and then
/// those its own operands leave unused. Code that was dead before is not
/// looked at: removing it is `dce`'s rewrite.
fn remove_unused<'s>(draft: &mut Draft<'_, 's>, mut released: ArenaVec<'s, Value>) {
    let mut counts = draft.use_counts();
    // The instructions of the blocks still in the function; the use counts
    // cover only those.
    let mut alive = ArenaVec::new_in(draft.scratch);
    alive.resize(draft.inst_count(), false);
    for block in draft.alive_blocks() {
        for &inst in &draft.block(block).insts {
            alive[inst.index()] = true;
        }
    }
    while let Some(value) = released.pop() {
        let ValueDef::Result(inst) = draft.value_def(value) else {
            continue;
        };
        if counts[value.index()] != 0
            || draft.is_removed(inst)
            || dce::has_side_effects(draft.inst(inst))
            || draft.keeps_floating_environment(draft.inst(inst))
            || !alive[inst.index()]
        {
            continue;
        }
        draft.for_each_operand(inst, |operand| {
            counts[operand.index()] -= 1;
            released.push(operand);
        });
        draft.remove_inst(inst);
    }
}
