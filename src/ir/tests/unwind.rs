//! `try`, `landing_pad` and `resume`: the textual form round-trips, and the
//! verifier keeps the unwind edge's rules: a guarded call, a landing block
//! entered only by unwind edges and starting with `landing_pad`, and no
//! value the call or a later instruction defines along the unwind edge.

use super::*;

/// A call whose unwind edge runs a cleanup and resumes, the shape lowering
/// gives a call in the scope of a `cleanup` variable.
pub(crate) const CLEANUP: &str = "\
function @may_unwind(i32) -> i32 external

function @cleanup(ptr) external

function @user(i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32):
    v1 = stack_addr slot0
    v2 = call @may_unwind(v0)
    try block1(v2), unwind block2(v1)
block1(v3: i32):
    call @cleanup(v1)
    return v3
block2(v4: ptr):
    v5 = landing_pad
    call @cleanup(v4)
    resume v5
}
";

#[test]
fn unwind_edges_round_trip_and_verify() {
    assert_round_trip(CLEANUP);
    assert!(
        verify_text(CLEANUP).is_empty(),
        "{:?}",
        verify_text(CLEANUP)
    );
}

/// A function no call of which unwinds carries `nothrow` after its other
/// keywords, which the text keeps.
#[test]
fn nothrow_functions_round_trip() {
    let text = CLEANUP.replace(
        "function @cleanup(ptr) external",
        "function @cleanup(ptr) external returns_twice nothrow hidden",
    );
    assert_round_trip(&text);
    let arena = Bump::new();
    let module = parse_module(&arena, &text).unwrap();
    let Some(Symbol::Function(cleanup)) = module.symbol("cleanup") else {
        panic!("no @cleanup");
    };
    assert!(module.function(cleanup).nothrow);
    let Some(Symbol::Function(may_unwind)) = module.symbol("may_unwind") else {
        panic!("no @may_unwind");
    };
    assert!(!module.function(may_unwind).nothrow);
}

#[test]
fn try_without_a_call_is_refused() {
    let text = CLEANUP.replace("    v2 = call @may_unwind(v0)\n", "    v2 = iconst.i32 1\n");
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("`try` ends a block without a call")),
        "{errors:?}"
    );
}

#[test]
fn an_instruction_after_the_guarded_call_is_refused_before_abi_lowering() {
    let text = CLEANUP.replace(
        "    try block1(v2)",
        "    store.i32 v0, v1, align 4\n    try block1(v2)",
    );
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("between the guarded call and `try`")),
        "{errors:?}"
    );
}

#[test]
fn the_unwind_edge_needs_a_landing_block() {
    let text = CLEANUP.replace("    v5 = landing_pad\n", "    v5 = null\n");
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("does not start with `landing_pad`")),
        "{errors:?}"
    );
}

#[test]
fn only_unwind_edges_enter_a_landing_block() {
    let text = CLEANUP.replace(
        "try block1(v2), unwind block2(v1)",
        "try block2(v1), unwind block2(v1)",
    );
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("the normal edge of `try` goes to a landing block")),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|error| error.contains("an edge other than an unwind edge enters a landing block")),
        "{errors:?}"
    );
}

#[test]
fn landing_pad_starts_its_block() {
    let text = CLEANUP.replace(
        "    v5 = landing_pad\n    call @cleanup(v4)\n",
        "    call @cleanup(v4)\n    v5 = landing_pad\n",
    );
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("not the first instruction of its block")),
        "{errors:?}"
    );
}

#[test]
fn the_call_result_is_not_available_along_the_unwind_edge() {
    // As an unwind argument, used where the call has not returned.
    let text = CLEANUP
        .replace("unwind block2(v1)", "unwind block2(v1, v2)")
        .replace("block2(v4: ptr):", "block2(v4: ptr, v6: i32):");
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("the use of v2 is not dominated")),
        "{errors:?}"
    );
    // In the landing block, which the call's block dominates.
    let text = CLEANUP.replace(
        "    resume v5\n",
        "    v6 = iadd.i32 v2, v2\n    resume v5\n",
    );
    let errors = verify_text(&text);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("the use of v2 is not dominated")),
        "{errors:?}"
    );
    // Below the normal edge, the only way into its block, it is defined.
    let text = CLEANUP.replace(
        "    return v3\n",
        "    v6 = iadd.i32 v2, v3\n    return v6\n",
    );
    assert!(verify_text(&text).is_empty(), "{:?}", verify_text(&text));
}

#[test]
fn the_landing_pad_is_a_pointer_and_resume_takes_one() {
    let text = CLEANUP.replace("    resume v5\n", "    resume v4\n");
    assert!(verify_text(&text).is_empty(), "{:?}", verify_text(&text));
    let text = CLEANUP.replace("    resume v5\n", "    v6 = iconst.i32 0\n    resume v6\n");
    assert_ne!(verify_text(&text), Vec::<String>::new());
}

/// `n` guarded calls, each in a landing block's scope of its own, all
/// unwinding through one chain of cleanups: the verifier's split graph and
/// its landing-block checks cost the size of the function.
fn guarded_calls(n: usize) -> String {
    use std::fmt::Write as _;
    let mut text = String::from(
        "function @may_unwind(i32) external\n\nfunction @cleanup() external\n\nfunction \
         @user(i32) external {\nblock0(v0: i32):\n    jump block1\n",
    );
    for index in 0..n {
        let block = 1 + 3 * index;
        writeln!(
            text,
            "block{block}:\n    call @may_unwind(v0)\n    try block{}, unwind block{}\n\
             block{}:\n    v{} = landing_pad\n    call @cleanup()\n    jump block{}(v{})",
            block + 3,
            block + 1,
            block + 1,
            2 * index + 1,
            block + 2,
            2 * index + 1,
        )
        .unwrap();
        writeln!(
            text,
            "block{}(v{}: ptr):\n    resume v{}",
            block + 2,
            2 * index + 2,
            2 * index + 2
        )
        .unwrap();
    }
    writeln!(text, "block{}:\n    return\n}}", 1 + 3 * n).unwrap();
    text
}

#[test]
fn verifying_many_landing_blocks_is_linear() {
    use crate::test_support::processor_time::{
        assert_linear_cost,
        cost,
    };
    assert!(
        verify_text(&guarded_calls(3)).is_empty(),
        "{:?}",
        verify_text(&guarded_calls(3))
    );
    assert_linear_cost("verifying guarded calls", 8_000, |n| {
        let text = guarded_calls(n);
        let arena = Bump::new();
        let module = parse(&arena, &text);
        cost("verifying guarded calls", || {
            assert_eq!(verify(&module, Profile::PreAbi), Vec::<String>::new());
        })
    });
}
