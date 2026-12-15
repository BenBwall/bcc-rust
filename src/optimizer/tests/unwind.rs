//! Unwind edges through every pass: each keeps a program that runs its
//! landing blocks under forced unwinding doing what it did, and the
//! passes that move, merge or copy code keep the edge's rules (a call ends
//! each block with `try`, only unwind edges enter a landing block, and
//! `landing_pad` stays first in it).

use super::*;
use crate::backend::interpreter::{
    Limits,
    Termination,
    run_text_with,
};

/// `@main` calls `@middle` and `@middle` calls `@thrower` in the scope of a
/// cleanup each, and `@thrower` unwinds by force: `@middle`'s cleanup adds
/// 10 to `@log` and resumes, and `@main`'s adds 1, then exits with the
/// log and a value it kept in a slot before the call.
const FORCED: &str = "\
global @log internal size 4, align 4 = zero

function @malloc(i64) -> ptr external
function @exit(i32) external
function @_Unwind_ForcedUnwind(ptr, ptr, ptr) -> i32 external

function @stop(i32, i32, i64, ptr, ptr, ptr) -> i32 internal {
block0(v0: i32, v1: i32, v2: i64, v3: ptr, v4: ptr, v5: ptr):
    v6 = iconst.i32 0
    return v6
}

function @thrower(i32) -> i32 internal {
block0(v0: i32):
    v1 = iconst.i64 32
    v2 = call @malloc(v1)
    v3 = iconst.i64 0
    store.i64 v3, v2, align 8
    v4 = func_addr @stop
    v5 = null
    v6 = call @_Unwind_ForcedUnwind(v2, v4, v5)
    return v0
}

function @middle(i32) -> i32 internal {
block0(v0: i32):
    v1 = call @thrower(v0)
    try block1(v1), unwind block2
block1(v2: i32):
    v3 = iadd.i32 v2, v0
    return v3
block2:
    v4 = landing_pad
    v5 = global_addr @log
    v6 = load.i32 v5, align 4
    v7 = iconst.i32 10
    v8 = iadd.i32 v6, v7
    store.i32 v8, v5, align 4
    resume v4
}

function @main() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = iconst.i32 5
    v1 = stack_addr slot0
    v2 = iconst.i32 100
    store.i32 v2, v1, align 4
    v3 = call @middle(v0)
    try block1(v3), unwind block2
block1(v4: i32):
    v5 = iconst.i32 7
    store.i32 v5, v1, align 4
    return v4
block2:
    v6 = landing_pad
    v7 = global_addr @log
    v8 = load.i32 v7, align 4
    v9 = iconst.i32 1
    v10 = iadd.i32 v8, v9
    v11 = load.i32 v1, align 4
    v12 = iadd.i32 v10, v11
    call @exit(v12)
    unreachable
}
";

/// How `text`'s `@main` ends.
fn termination(text: &str) -> Termination {
    let run = run_text_with(text, "main", &[], Limits::default());
    match run.result {
        | Ok(outcome) => outcome.termination,
        | Err(_) => panic!("{:?}\n{text}", run.message),
    }
}

/// Every pass alone, then the default pipeline: the program exits with the
/// log both cleanups wrote and the slot's value before the call.
#[test]
fn every_pass_keeps_forced_unwinding() {
    assert_eq!(termination(FORCED), Termination::Exited(111));
    for pass in Pass::ALL {
        let (optimized, _) = optimize_text(FORCED, &only(&[pass]));
        assert_eq!(
            termination(&optimized),
            Termination::Exited(111),
            "{pass}:\n{optimized}"
        );
    }
    let options = OptimizerOptions {
        verify_each: true,
        ..OptimizerOptions::default()
    };
    let (optimized, _) = optimize_text(FORCED, &options);
    assert_eq!(
        termination(&optimized),
        Termination::Exited(111),
        "{optimized}"
    );
}

/// Expanding `@middle` at `@main`'s guarded call makes its copy's call a
/// guarded one too, and its `resume` a jump to where `@main`'s landing
/// block goes, which it is split for.
#[test]
fn inlining_into_a_guarded_call_guards_the_copy() {
    let (optimized, _) = optimize_text(FORCED, &only(&[Pass::Inline]));
    let main = &optimized[optimized.find("function @main").unwrap()..];
    assert!(!main.contains("call @middle"), "{main}");
    assert!(!main.contains("call @thrower"), "{main}");
    // The copy of `@thrower`'s call of the unwinder is guarded, `@middle`'s
    // landing block resumes into `@main`'s cleanup, and only that one
    // `resume`-free landing path exits.
    assert!(main.contains("call @_Unwind_ForcedUnwind"), "{main}");
    assert!(main.matches("landing_pad").count() >= 2, "{main}");
    assert!(!main.contains("resume"), "{main}");
}

/// A landing block in a loop keeps its `landing_pad` first: `licm` and
/// `gvn` move and merge no `landing_pad`, and `dce` removes none.
#[test]
fn landing_pads_stay_put() {
    let text = "\
function @may_unwind(i32) external
function @cleanup() external

function @user(i32) external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1)
block1(v2: i32):
    call @may_unwind(v2)
    try block2, unwind block4
block2:
    v3 = iconst.i32 1
    v4 = iadd.i32 v2, v3
    v5 = icmp.i32 slt v4, v0
    brif v5, block1(v4), block3
block3:
    return
block4:
    v6 = landing_pad
    call @cleanup()
    resume v6
}
";
    for passes in [
        &[Pass::Licm][..],
        &[Pass::Gvn],
        &[Pass::Dce],
        &[Pass::SimplifyCfg],
        &[Pass::Sccp, Pass::Dce, Pass::SimplifyCfg],
    ] {
        let (optimized, _) = optimize_text(text, &only(passes));
        assert!(
            optimized.contains("block4:\n    v6 = landing_pad\n")
                || optimized.contains("= landing_pad\n    call @cleanup()"),
            "{passes:?}:\n{optimized}"
        );
    }
}

/// A store before the guarded call does not reach a load after it: the
/// callee may have written the escaped slot, on either edge.
#[test]
fn memory_facts_stop_at_the_guarded_call() {
    let text = "\
function @may_unwind(ptr) external

function @user() -> i32 external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = iconst.i32 1
    store.i32 v1, v0, align 4
    call @may_unwind(v0)
    try block1, unwind block2
block1:
    v2 = load.i32 v0, align 4
    return v2
block2:
    v3 = landing_pad
    v4 = load.i32 v0, align 4
    resume v3
}
";
    let (optimized, _) = optimize_text(text, &only(&[Pass::Gvn]));
    assert_eq!(optimized.matches("load.i32").count(), 2, "{optimized}");
}

/// A promoted slot's value reaches the landing block as an argument of the
/// unwind edge, the value it had before the call.
#[test]
fn promotion_passes_values_on_unwind_edges() {
    let text = "\
function @may_unwind() external
function @use(i32) external

function @user() external {
    slot0 = stack_slot 4, align 4
block0:
    v0 = stack_addr slot0
    v1 = iconst.i32 3
    store.i32 v1, v0, align 4
    call @may_unwind()
    try block1, unwind block2
block1:
    v2 = iconst.i32 4
    store.i32 v2, v0, align 4
    return
block2:
    v3 = landing_pad
    v4 = load.i32 v0, align 4
    call @use(v4)
    resume v3
}
";
    let (optimized, _) = optimize_text(text, &only(&[Pass::Promote]));
    assert!(!optimized.contains("load.i32"), "{optimized}");
    assert!(optimized.contains("call @use(v"), "{optimized}");
}

/// A guarded call is never a sibling call: a `try` follows it, not a
/// `return`.
#[test]
fn guarded_calls_get_no_tail_marker() {
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(
        &arena,
        "\
function @f() -> i32 external

function @user() -> i32 external {
block0:
    v0 = call @f()
    try block1(v0), unwind block2
block1(v1: i32):
    return v1
block2:
    v2 = landing_pad
    resume v2
}
",
    );
    let marked = mark_tail_calls(&mut module, &scratch);
    assert_eq!(marked, 0, "{module}");
}

/// Expanding an unguarded call before the guarded one in the same block
/// leaves the guarded call's `try` in place.
#[test]
fn an_earlier_call_in_the_block_keeps_the_try() {
    let text = "\
function @leaf(i32) -> i32 internal {
block0(v0: i32):
    v1 = iadd.i32 v0, v0
    return v1
}

function @may_unwind(i32) external
function @cleanup() external

function @user(i32) external {
block0(v0: i32):
    v1 = call @leaf(v0)
    call @may_unwind(v1)
    try block1, unwind block2
block1:
    return
block2:
    v2 = landing_pad
    call @cleanup()
    resume v2
}
";
    let (optimized, _) = optimize_text(text, &only(&[Pass::Inline]));
    let user = &optimized[optimized.find("function @user").unwrap()..];
    assert!(!user.contains("call @leaf"), "{user}");
    assert!(user.contains("call @may_unwind(v"), "{user}");
    assert!(user.contains("try block"), "{user}");
}

/// The default pipeline over `n` guarded calls, each with a landing block
/// of its own: every pass costs the size of the function.
#[test]
fn many_landing_blocks_optimize_in_linear_time() {
    use std::fmt::Write as _;

    use crate::test_support::processor_time::{
        assert_linear_cost,
        cost,
    };
    let shape = |n: usize| {
        let mut text = String::from(
            "function @may_unwind(i32) external\nfunction @cleanup(i32) external\n\nfunction \
             @user(i32) external {\nblock0(v0: i32):\n    jump block1\n",
        );
        for index in 0..n {
            let block = 1 + 2 * index;
            writeln!(
                text,
                "block{block}:\n    call @may_unwind(v0)\n    try block{}, unwind \
                 block{}\nblock{}:\n    v{} = landing_pad\n    call @cleanup(v0)\n    resume v{}",
                block + 2,
                block + 1,
                block + 1,
                index + 1,
                index + 1,
            )
            .unwrap();
        }
        writeln!(text, "block{}:\n    return\n}}", 1 + 2 * n).unwrap();
        text
    };
    assert_linear_cost("the default pipeline", 4_000, |n| {
        let text = shape(n);
        cost("the default pipeline", || {
            let arena = Bump::new();
            let scratch = Bump::new();
            let mut module = parse(&arena, &text);
            _ = optimize(&mut module, &OptimizerOptions::default(), &scratch);
        })
    });
}
