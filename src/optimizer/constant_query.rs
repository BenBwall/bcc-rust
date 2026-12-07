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
//!    use what that folded, and no others;
//! 3. removes the blocks this made unreachable; and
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
    simplify_cfg,
};
use crate::{
    ir::{
        Body,
        Entity,
        FuncId,
        Inst,
        InstData,
        Module,
        Opcode,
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
    // The values an answer changed: each query, and each instruction that
    // folded because an operand of it is one of these.
    let mut decided = ArenaVec::new_in(scratch);
    decided.resize(draft.value_count(), false);
    // What the folded and removed code used, which may now be unused.
    let mut released = ArenaVec::new_in(scratch);
    // A definition precedes its uses in this order, except through block
    // parameters, which carry no answer: one pass reaches every user.
    for block in draft.reverse_post_order() {
        for index in 0..draft.block(block).insts.len() {
            let inst = draft.block(block).insts[index];
            if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
                continue;
            }
            let Some(result) = draft.inst_result(inst) else {
                continue;
            };
            let mark = released.len();
            draft.for_each_operand(inst, |value| released.push(value));
            let folded = if let InstData::IsConstant { arg } = *draft.inst(inst) {
                let answer = fold::is_number(&draft, arg);
                draft.set_constant(inst, Constant::Int(Type::I1, u128::from(answer)));
                true
            } else {
                uses_decided(&draft, inst, &decided) && fold::fold_one(&mut draft, inst, signature)
            };
            if folded {
                decided[result.index()] = true;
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
            && decided[value.index()]
        {
            // The branch gives up its condition and the arguments of the
            // edges it drops.
            released.push(draft.resolve(value));
            for edge in draft.block(block).term.edges() {
                released.extend(edge.args.iter().map(|&arg| draft.resolve(arg)));
            }
            _ = fold::fold_terminator(&mut draft, block, &mut OptimizationReport::new(None));
        }
    }
    release_unreachable(&draft, &mut released);
    _ = simplify_cfg::remove_unreachable_blocks(&mut draft, &mut OptimizationReport::new(None));
    remove_unused(&mut draft, released);
    draft.sweep();
    draft.lower(module, func);
}

/// Whether an operand of `inst`, as the instruction was before any answer,
/// is a value an answer changed. Only the instructions `fold` rewrites are
/// asked.
fn uses_decided(draft: &Draft<'_, '_>, inst: Inst, decided: &[bool]) -> bool {
    let decided = |value: Value| decided[value.index()];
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
fn release_unreachable<'s>(draft: &Draft<'_, 's>, released: &mut ArenaVec<'s, Value>) {
    let reachable = draft.reachable();
    for block in draft.alive_blocks() {
        if reachable[block.index()] {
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
