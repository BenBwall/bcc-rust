//! Closing the `is_constant` queries: GCC's `__builtin_constant_p` answered
//! late, after inlining and constant propagation, as GCC answers it when
//! optimizing and as LLVM's `llvm.is.constant` does for Clang.
//!
//! A query is open while the pipeline runs. `fold` answers it `true` as
//! soon as its operand is a constant, in whatever function the query has
//! been inlined into; an open query is copied open, so a callee that could
//! not tell is asked again in each caller that passes it a constant.
//! [`resolve_constant_queries`] then closes what is left: it folds once
//! more, for the constants the always-inline expansion brought, answers
//! every remaining query `false`, and removes the code that decides
//! against, with the operand's computation.
//!
//! `false` is always a correct answer (GCC manual: "a return of 0 does not
//! indicate that the expression is not a constant, but merely that GCC
//! cannot prove it is a constant"), so a pipeline that stops early, an
//! explicit `--passes` list or `--opt-bisect-limit` only makes fewer
//! queries true. A callee that the inliner refuses, for its size with both
//! arms of the query still in it, keeps `false`.
//!
//! GNU extension: GCC manual, "Other Built-in Functions Provided by GCC",
//! `__builtin_constant_p`.

use super::{
    MAX_ROUNDS,
    dce,
    draft::{
        Constant,
        Draft,
    },
    fold,
    report::OptimizationReport,
    simplify_cfg,
};
use crate::{
    ir::{
        Body,
        FuncId,
        InstData,
        Module,
        Opcode,
        Type,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Answers every `is_constant` left in `module`: `true` where folding makes
/// the operand a constant, else `false`. Afterwards no function has one, so
/// the back ends agree. These rewrites are not counted against
/// `--opt-bisect-limit`, as the answers are part of the program's meaning.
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
    let mut report = OptimizationReport::new(None);
    for _ in 0..MAX_ROUNDS {
        if !fold::run(&mut draft, signature, &mut report) {
            break;
        }
    }
    let mut open = ArenaVec::new_in(scratch);
    for block in draft.alive_blocks() {
        open.extend(draft.block(block).insts.iter().copied().filter(|&inst| {
            !draft.is_removed(inst)
                && draft.inst_constant(inst).is_none()
                && matches!(*draft.inst(inst), InstData::IsConstant { .. })
        }));
    }
    for inst in open {
        draft.set_constant(inst, Constant::Int(Type::I1, 0));
    }
    for _ in 0..MAX_ROUNDS {
        let round = fold::run(&mut draft, signature, &mut report)
            | simplify_cfg::run(&mut draft, &mut report)
            | dce::run(&mut draft, &mut report);
        if !round {
            break;
        }
    }
    draft.sweep();
    draft.lower(module, func);
}
