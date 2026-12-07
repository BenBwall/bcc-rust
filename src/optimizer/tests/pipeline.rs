//! The pipeline: several passes together, bisecting, verification, printing
//! and reports.

use std::{
    cell::RefCell,
    fmt::Write as _,
};

use super::*;
use crate::ir::{
    Entity,
    Value,
};

/// A loop whose exit test is constant false: the body never runs.
const DEAD_LOOP: &str = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1)
block1(v2: i32):
    v3 = iconst.i1 0
    brif v3, block2, block3
block2:
    v4 = iadd.i32 nsw v2, v0
    jump block1(v4)
block3:
    return v2
}
";

/// Nested diamonds whose outer condition is a constant comparison.
const NESTED_DIAMONDS: &str = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = icmp.i32 eq v1, v1
    brif v2, block1, block4
block1:
    v3 = icmp.i32 sgt v0, v1
    brif v3, block2, block3
block2:
    v4 = iadd.i32 v0, v1
    jump block5(v4)
block3:
    v5 = isub.i32 v0, v1
    jump block5(v5)
block4:
    v6 = imul.i32 v0, v0
    jump block6(v6)
block5(v7: i32):
    jump block6(v7)
block6(v8: i32):
    return v8
}
";

#[test]
fn a_loop_with_a_constant_false_branch_disappears() {
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    return v1
}
";
    assert_pipeline(DEAD_LOOP, expected);
}

#[test]
fn nested_diamonds_lose_the_dead_arm_and_the_forwarding_block() {
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = icmp.i32 sgt v0, v1
    v3 = iadd.i32 v0, v1
    v4 = isub.i32 v0, v1
    v5 = select.i32 v2, v3, v4
    return v5
}
";
    assert_pipeline(NESTED_DIAMONDS, expected);
}

#[test]
fn dead_code_chains_vanish() {
    let input = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iadd.i32 v0, v0
    v2 = iadd.i32 v1, v1
    v3 = imul.i32 v2, v1
    v4 = isub.i32 v3, v2
    v5 = iconst.i32 0
    v6 = iadd.i32 v4, v5
    jump block1(v6)
block1(v7: i32):
    return v0
}
";
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    return v0
}
";
    assert_pipeline(input, expected);
}

#[test]
fn a_straight_line_of_constants_becomes_one_return() {
    let input = "\
function @f() -> i32 external {
block0:
    v0 = iconst.i32 2
    v1 = iconst.i32 3
    v2 = iadd.i32 nsw v0, v1
    v3 = iconst.i32 4
    v4 = imul.i32 nsw v2, v3
    v5 = iconst.i32 20
    v6 = isub.i32 v4, v5
    jump block1
block1:
    return v6
}
";
    let expected = "\
function @f() -> i32 external {
block0:
    v0 = iconst.i32 0
    return v0
}
";
    assert_pipeline(input, expected);
}

#[test]
fn code_that_is_already_minimal_is_returned_unchanged() {
    assert_pipeline(tests_loop::COUNT_LOOP, tests_loop::COUNT_LOOP);
}

#[test]
fn a_constant_in_a_loop_moves_to_its_preheader() {
    let input = "\
function @count(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1, v1)
block1(v2: i32, v3: i32):
    v4 = icmp.i32 slt v2, v0
    brif v4, block2, block3
block2:
    v5 = iadd.i32 nsw v3, v2
    v6 = iconst.i32 1
    v7 = iadd.i32 nsw v2, v6
    jump block1(v7, v5)
block3:
    return v3
}
";
    assert_pipeline(input, tests_loop::COUNT_LOOP);
}

mod tests_loop {
    /// The loop of the middle-end plan, with its constant already hoisted.
    pub(super) const COUNT_LOOP: &str = "\
function @count(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 1
    jump block1(v1, v1)
block1(v3: i32, v4: i32):
    v5 = icmp.i32 slt v3, v0
    brif v5, block2, block3
block2:
    v6 = iadd.i32 nsw v4, v3
    v7 = iadd.i32 nsw v3, v2
    jump block1(v7, v6)
block3:
    return v4
}
";
}

#[test]
fn optimizing_twice_changes_nothing_more() {
    for input in [DEAD_LOOP, NESTED_DIAMONDS] {
        let options = OptimizerOptions {
            verify_each: true,
            ..OptimizerOptions::default()
        };
        let (once, _) = optimize_text(input, &options);
        let (twice, report) = optimize_text(&once, &options);
        assert_eq!(once, twice);
        assert_eq!(report.transformations(), 0);
    }
}

#[test]
fn declarations_globals_and_every_function_are_handled() {
    let input = "\
target triple = \"x86_64-unknown-linux-gnu\"
target datalayout = \"e-m:e-i64:64-n8:16:32:64-S128\"

global @counter internal size 4, align 4 = zero

function @puts(ptr) -> i32 external

function @one() -> i32 internal {
block0:
    v0 = iconst.i32 1
    v1 = iconst.i32 1
    v2 = iadd.i32 v0, v1
    return v2
}

function @two(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iadd.i32 v0, v1
    return v2
}
";
    let expected = "\
target triple = \"x86_64-unknown-linux-gnu\"
target datalayout = \"e-m:e-i64:64-n8:16:32:64-S128\"

global @counter internal size 4, align 4 = zero

function @puts(ptr) -> i32 external

function @one() -> i32 internal {
block0:
    v0 = iconst.i32 2
    return v0
}

function @two(i32) -> i32 external {
block0(v0: i32):
    return v0
}
";
    let options = OptimizerOptions {
        verify_each: true,
        ..OptimizerOptions::default()
    };
    let (text, report) = optimize_text(input, &options);
    assert_eq!(text, expected);
    assert_eq!(report.functions, 2);
}

#[test]
fn an_explicit_pass_list_runs_once_in_the_order_given() {
    // `dce` before `fold` cannot remove what `fold` has not yet made dead.
    let input = "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iadd.i32 v0, v1
    return v2
}
";
    let fold_then_dce = "function @f(i32) -> i32 external {
block0(v0: i32):
    return v0
}
";
    let dce_then_fold = "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    return v0
}
";
    let (text, report) = optimize_text(input, &only(&[Pass::Fold, Pass::Dce]));
    assert_eq!(text, fold_then_dce);
    assert_eq!(report.rounds, 1);
    let (text, _) = optimize_text(input, &only(&[Pass::Dce, Pass::Fold]));
    assert_eq!(text, dce_then_fold);
    let (text, _) = optimize_text(input, &only(&[]));
    assert_eq!(text, input);
}

#[test]
fn bisecting_applies_exactly_the_first_n_rewrites() {
    let options = OptimizerOptions {
        verify_each: true,
        ..OptimizerOptions::default()
    };
    for input in [DEAD_LOOP, NESTED_DIAMONDS] {
        let (full_text, full) = optimize_text(input, &options);
        let total = full.transformations();
        assert!(total > 3, "the test input needs several rewrites");
        assert!(!full.limit_reached());
        for limit in 0..=total + 2 {
            let limited = OptimizerOptions {
                bisect_limit: Some(limit),
                verify_each: true,
                ..OptimizerOptions::default()
            };
            let (text, report) = optimize_text(input, &limited);
            assert_eq!(report.transformations(), limit.min(total), "limit {limit}");
            assert_eq!(report.limit_reached(), limit < total, "limit {limit}");
            if limit >= total {
                assert_eq!(text, full_text, "limit {limit}");
            } else if limit == 0 {
                assert_eq!(text, input);
            } else {
                assert_ne!(text, full_text, "limit {limit}");
            }
        }
    }
}

#[test]
fn bisecting_pins_the_rewrite_that_changes_the_output() {
    // Walking the limit up changes the printed function at every step, so the
    // rewrite a limit adds is the one to blame in a miscompile.
    let mut previous = String::new();
    let (_, full) = optimize_text(
        DEAD_LOOP,
        &OptimizerOptions {
            verify_each: true,
            ..OptimizerOptions::default()
        },
    );
    for limit in 0..=full.transformations() {
        let limited = OptimizerOptions {
            bisect_limit: Some(limit),
            verify_each: true,
            ..OptimizerOptions::default()
        };
        let (text, _) = optimize_text(DEAD_LOOP, &limited);
        assert_ne!(
            text, previous,
            "rewrite {limit} left the function as it was"
        );
        previous = text;
    }
}

/// Appends an argument to the first edge, which breaks the function.
fn break_an_edge(draft: &mut Draft<'_, '_>) -> bool {
    for block in &mut draft.blocks {
        if let Some(edge) = block.term.edges_mut().next() {
            edge.args.push(Value::new(0));
            return true;
        }
    }
    false
}

const TWO_BLOCKS: &str = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iadd.i32 v0, v0
    jump block1(v1)
block1(v2: i32):
    v3 = icmp.i32 eq v2, v0
    brif v3, block1(v2), block2
block2:
    return v2
}
";

#[test]
#[should_panic(expected = "does not pass the verifier after fold")]
fn verification_after_each_pass_catches_a_broken_pass() {
    let options = OptimizerOptions {
        verify_each: true,
        injected: Some(break_an_edge),
        ..only(&[Pass::Fold])
    };
    drop(optimize_text(TWO_BLOCKS, &options));
}

#[test]
fn without_verification_a_broken_pass_goes_unnoticed() {
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, TWO_BLOCKS);
    let options = OptimizerOptions {
        verify_each: false,
        injected: Some(break_an_edge),
        ..only(&[Pass::Fold])
    };
    _ = optimize(&mut module, &options, &scratch);
    let errors = verify_module(&module, Profile::PreAbi, &scratch);
    assert!(!errors.is_empty());
}

#[test]
#[should_panic(expected = "before optimization")]
fn the_input_is_verified_first() {
    // `v1` is used before its definition in a block that does not dominate.
    let input = "\
function @f(i1) -> i32 external {
block0(v0: i1):
    brif v0, block1, block2
block1:
    v1 = iconst.i32 1
    jump block2
block2:
    return v1
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    let options = OptimizerOptions {
        verify_each: true,
        ..only(&[Pass::Fold])
    };
    _ = optimize(&mut module, &options, &scratch);
}

#[test]
fn print_after_all_shows_the_function_after_each_pass() {
    let sink = RefCell::new(String::new());
    let options = OptimizerOptions {
        print_after_all: Some(&sink),
        ..only(&[Pass::Fold, Pass::SimplifyCfg, Pass::Dce])
    };
    let (final_text, _) = optimize_text(DEAD_LOOP, &options);
    let printed = sink.into_inner();
    let headers: Vec<&str> = printed
        .lines()
        .filter(|line| line.starts_with("***"))
        .collect();
    assert_eq!(
        headers,
        [
            "*** IR after fold of @f ***",
            "*** IR after simplify-cfg of @f ***",
            "*** IR after dce of @f ***"
        ]
    );
    assert!(printed.ends_with(&final_text), "{printed}");
    let after_fold = printed.split("*** IR after simplify-cfg").next().unwrap();
    assert!(after_fold.contains("    jump block3\n"), "{after_fold}");
}

#[test]
fn print_after_all_prints_even_when_a_pass_changes_nothing() {
    let sink = RefCell::new(String::new());
    let options = OptimizerOptions {
        print_after_all: Some(&sink),
        ..only(&[Pass::Dce])
    };
    let (text, _) = optimize_text(tests_loop::COUNT_LOOP, &options);
    assert_eq!(text, tests_loop::COUNT_LOOP);
    let printed = sink.into_inner();
    assert!(
        printed.starts_with("*** IR after dce of @count ***\n"),
        "{printed}"
    );
    assert!(printed.ends_with(tests_loop::COUNT_LOOP), "{printed}");
}

/// Two loops and a masked division that give every pass work. The first keeps a
/// flag in a slot: `promote` turns the slot into a parameter, `fold` drops the
/// `+ 0`, `sccp` finds the flag constant and `dce` drops the unused product.
/// The second computes an invariant product twice, for `gvn` and then `licm`,
/// and its exit chain is for `simplify-cfg`.
const EVERY_PASS: &str = "\
function @f(i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32):
    v1 = stack_addr slot0
    v2 = iconst.i32 1
    store.i32 v2, v1, align 4
    v3 = iconst.i32 0
    jump block1(v3)
block1(v4: i32):
    v5 = load.i32 v1, align 4
    v6 = icmp.i32 slt v4, v0
    brif v6, block2, block3
block2:
    v7 = iadd.i32 v5, v3
    store.i32 v7, v1, align 4
    v8 = iadd.i32 nsw v4, v5
    jump block1(v8)
block3:
    v9 = imul.i32 v4, v4
    jump block4(v4)
block4(v10: i32):
    v11 = imul.i32 v0, v0
    v12 = imul.i32 v0, v0
    v13 = iadd.i32 v11, v12
    v14 = iadd.i32 v10, v13
    v15 = icmp.i32 slt v14, v0
    brif v15, block4(v14), block5
block5:
    jump block6
block6:
    v16 = iadd.i32 v14, v5
    return v16
}

function @half(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 15
    v2 = iconst.i32 4
    v3 = and.i32 v0, v1
    v4 = sdiv.i32 v3, v2
    v5 = call @identity(v4)
    return v5
}

function @identity(i32) -> i32 internal {
block0(v0: i32):
    return v0
}

function @pair(i32) -> i32 external {
    slot0 = stack_slot 8, align 4
block0(v0: i32):
    v1 = stack_addr slot0
    store.i32 v0, v1, align 4
    v2 = iconst.i64 4
    v3 = ptr_add inbounds v1, v2
    store.i32 v0, v3, align 4
    v4 = load.i32 v3, align 4
    v5 = iconst.i32 1
    v6 = iadd.i32 v4, v5
    v7 = iadd.i32 v6, v5
    return v7
}

";

#[test]
fn the_report_counts_rewrites_and_times_passes() {
    let (_, report) = optimize_text(
        EVERY_PASS,
        &OptimizerOptions {
            verify_each: true,
            ..OptimizerOptions::default()
        },
    );
    let by_pass: u64 = Pass::ALL
        .iter()
        .map(|&pass| report.stats(pass).changes)
        .sum();
    assert_eq!(by_pass, report.transformations());
    for pass in Pass::ALL {
        assert!(report.stats(pass).runs >= 1, "{pass} ran");
        assert!(report.stats(pass).changes >= 1, "{pass} rewrote something");
    }
    assert!(report.rounds >= 2, "a final round confirms nothing changes");
    assert!(report.total_time() >= report.stats(Pass::Fold).time);
    let table = report.to_string();
    for pass in Pass::ALL {
        assert!(table.contains(pass.name()), "{table}");
    }
}

#[test]
fn verification_defaults_on_in_debug_builds() {
    assert_eq!(
        OptimizerOptions::default().verify_each,
        cfg!(debug_assertions)
    );
    assert!(OptimizerOptions::default().passes.is_none());
    assert!(OptimizerOptions::default().bisect_limit.is_none());
}

#[test]
fn review_optimizer_scratch_does_not_accumulate_function_work() {
    let usage = |count: usize| {
        let arena = Bump::new();
        let scratch = Bump::new();
        let text = independent_functions(count);
        let mut module = parse(&arena, &text);
        let report = optimize(&mut module, &OptimizerOptions::default(), &scratch);
        assert_eq!(report.functions as usize, count);
        (scratch.used(), scratch.high_water())
    };
    let one = usage(1);
    let many = usage(1000);
    eprintln!("optimizer scratch: one={one:?}, 1000={many:?}");
    // Module-wide function ids and the call graph can grow linearly;
    // per-function drafts and analyses must be reclaimed.
    assert!(many.0 < one.0 + 256 * 1000, "{one:?} -> {many:?}");
    assert!(many.1 < one.1 + 256 * 1000, "{one:?} -> {many:?}");
}

#[test]
fn review_function_scratch_high_water_is_bounded() {
    let usage = |count: usize| {
        let arena = Bump::new();
        let module_scratch = Bump::new();
        let mut function_scratch = Bump::new();
        let text = independent_functions(count);
        let mut module = parse(&arena, &text);
        _ = optimize_with_function_scratch(
            &mut module,
            &OptimizerOptions::default(),
            &module_scratch,
            &mut function_scratch,
        );
        assert_eq!(function_scratch.used(), 0);
        function_scratch.high_water()
    };
    assert_eq!(usage(1), usage(1000));
}

/// Identical independent functions keep the per-function workload fixed.
fn independent_functions(count: usize) -> String {
    let mut text = String::new();
    for i in 0..count {
        writeln!(
            text,
            "function @f{i}(i32) -> i32 external {{\nblock0(v0: i32):\n v1 = iconst.i32 1\n v2 = \
             iadd.i32 v0, v1\n return v2\n}}"
        )
        .unwrap();
    }
    text
}

/// The callee cannot tell on its own; the caller that passes a constant can.
#[test]
fn a_query_is_answered_after_inlining() {
    let input = "\
function @is_constant(i32 noundef) -> i32 internal {
block0(v0: i32):
    v1 = is_constant v0
    v2 = zext.i32 v1
    return v2
}

function @constant() -> i32 external {
block0:
    v0 = iconst.i32 1
    v1 = call @is_constant(v0)
    return v1
}

function @variable(i32 noundef) -> i32 external {
block0(v0: i32):
    v1 = call @is_constant(v0)
    return v1
}
";
    let expected = "\
function @is_constant(i32 noundef) -> i32 internal {
block0(v0: i32):
    v1 = iconst.i32 0
    return v1
}

function @constant() -> i32 external {
block0:
    v0 = iconst.i32 1
    return v0
}

function @variable(i32 noundef) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    return v1
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    let options = OptimizerOptions {
        verify_each: true,
        ..OptimizerOptions::default()
    };
    _ = optimize(&mut module, &options, &scratch);
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// A query left in text, which only the optimizer could answer, is false
/// in the interpreter, and closing the queries without any pass still
/// answers a written constant.
#[test]
fn a_query_no_pass_answered_is_false_and_a_written_constant_true() {
    use crate::{
        backend::interpreter::RuntimeValue,
        ir::Type,
    };

    let input = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 5
    v2 = is_constant v0
    v3 = is_constant v1
    v4 = zext.i32 v2
    v5 = zext.i32 v3
    v6 = iadd.i32 v5, v5
    v7 = iadd.i32 v4, v6
    return v7
}
";
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 2
    return v1
}
";
    let argument = [RuntimeValue::int(Type::I32, 7)];
    assert_eq!(
        equivalence::returned(input, "f", &argument),
        RuntimeValue::int(Type::I32, 0)
    );
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// Closing a query changes what its answer decides and nothing else: the
/// query, the conversion and sum that use it, the branch on it, the block
/// that branch no longer reaches, and the operand computed only for the
/// query go. `v0 * 0`, which `fold` would make zero, and the unused
/// `v0 - v0`, which `dce` would remove, were not decided by the answer and
/// stay, as does the jump `simplify-cfg` would merge.
#[test]
fn closing_a_query_changes_only_what_its_answer_decides() {
    let input = "\
function @link_error() external

function @g(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iadd.i32 v0, v0
    v3 = is_constant v2
    v4 = zext.i32 v3
    v5 = imul.i32 v0, v1
    v6 = iadd.i32 v4, v5
    v7 = isub.i32 v0, v0
    brif v3, block1, block2
block1:
    call @link_error()
    jump block2
block2:
    return v6
}
";
    let expected = "\
function @link_error() external

function @g(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = imul.i32 v0, v1
    v3 = isub.i32 v0, v0
    jump block1
block1:
    return v2
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// A query whose answer nothing but a branch reads leaves no constant
/// behind, and one in a loop is closed where it stands.
#[test]
fn a_closed_query_leaves_nothing_of_itself() {
    let input = "\
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    jump block1(v0)
block1(v2: i32):
    v3 = is_constant v2
    brif v3, block3, block2
block2:
    v4 = iadd.i32 v2, v1
    v5 = icmp.i32 slt v4, v1
    brif v5, block1(v4), block3
block3:
    return v2
}
";
    let expected = "\
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    jump block1(v0)
block1(v2: i32):
    jump block2
block2:
    v3 = iadd.i32 v2, v1
    v4 = icmp.i32 slt v3, v1
    brif v4, block1(v3), block3
block3:
    return v2
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// An answer that removes an edge into a join leaves the join's parameter
/// one constant, and closing folds what that decides too: `f` is
/// `__builtin_constant_p (x) ? missing () : 0` and then a call of `missing`
/// where that is nonzero, so neither call is left to link. In `g` a loop
/// passes its parameter a new value on the way round, so the parameter is
/// no constant and its branch stays.
#[test]
fn closing_a_query_folds_the_join_its_answer_decides() {
    let input = "\
function @missing() -> i32 external

function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = is_constant v0
    brif v2, block1, block2
block1:
    v3 = call @missing()
    jump block3(v3)
block2:
    jump block3(v1)
block3(v4: i32):
    v5 = icmp.i32 ne v4, v1
    brif v5, block4, block5
block4:
    v6 = call @missing()
    return v6
block5:
    return v1
}

function @g(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 1
    v3 = is_constant v0
    brif v3, block1, block2(v1)
block1:
    v4 = call @missing()
    jump block2(v4)
block2(v5: i32):
    v6 = icmp.i32 slt v5, v0
    brif v6, block3, block4
block3:
    v7 = iadd.i32 v5, v2
    jump block2(v7)
block4:
    return v5
}
";
    let expected = "\
function @missing() -> i32 external

function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1
block1:
    jump block2(v1)
block2(v2: i32):
    jump block3
block3:
    return v1
}

function @g(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 1
    jump block1(v1)
block1(v3: i32):
    v4 = icmp.i32 slt v3, v0
    brif v4, block2, block3
block2:
    v5 = iadd.i32 v3, v2
    jump block1(v5)
block3:
    return v3
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// Closing removes only the blocks the answers cut off: `block1` and
/// `block4`, which only the query's branch reached. `block2` was unreachable
/// before, which removing is `simplify-cfg`'s rewrite, so it stays, and so
/// does `block3`, which the answer cuts off but `block2` still jumps to.
#[test]
fn closing_a_query_removes_only_the_blocks_its_answer_cut_off() {
    let input = "\
function @dead() external

function @g(i32) -> i32 external {
block0(v0: i32):
    v1 = is_constant v0
    v2 = zext.i32 v1
    brif v1, block1, block5
block1:
    brif v1, block3, block4
block2:
    call @dead()
    jump block3
block3:
    call @dead()
    jump block5
block4:
    call @dead()
    jump block5
block5:
    return v2
}
";
    let expected = "\
function @dead() external

function @g(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    jump block3
block1:
    call @dead()
    jump block2
block2:
    call @dead()
    jump block3
block3:
    return v1
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// A use that stays in a block nothing reached before, of a value defined
/// in a block the answer cuts off, becomes poison. `fold` has already made
/// `block2` (the `bar` arm) unreachable; the answer cuts off `block1`, which
/// defines `v3`, and `block3`, while `block4`, which uses `v3`, stays
/// because `block2` still jumps to it.
#[test]
fn closing_a_query_poisons_what_a_kept_block_uses_from_a_removed_one() {
    let input = "\
function @foo() -> i32 external

function @bar() -> i32 external

function @baz() -> i32 external

function @add(i32, i32) -> i32 external

function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = is_constant v0
    brif v2, block1, block5(v1)
block1:
    v3 = call @foo()
    jump block3
block2:
    v4 = call @bar()
    jump block4(v4)
block3:
    v5 = call @baz()
    jump block4(v5)
block4(v6: i32):
    v7 = call @add(v3, v6)
    jump block5(v7)
block5(v8: i32):
    return v8
}
";
    let expected = "\
function @foo() -> i32 external

function @bar() -> i32 external

function @baz() -> i32 external

function @add(i32, i32) -> i32 external

function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = poison.i32
    v3 = iconst.i32 0
    jump block3(v3)
block1:
    v4 = call @bar()
    jump block2(v4)
block2(v5: i32):
    v6 = call @add(v2, v5)
    jump block3(v6)
block3(v7: i32):
    return v1
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// A join decided by an answer passes its constant on, and a join below
/// it that receives that constant on every edge is the constant too, however
/// many joins the chain has: here `block3`, then `block4`, then `block5`, so
/// the second call of `missing` goes.
#[test]
fn closing_a_query_decides_a_chain_of_joins() {
    let input = "\
function @missing() -> i32 external

function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 0
    v3 = icmp.i32 ne v1, v2
    brif v3, block1, block5(v2)
block1:
    v4 = is_constant v0
    brif v4, block2, block3(v2)
block2:
    v5 = call @missing()
    jump block3(v5)
block3(v6: i32):
    jump block4(v6)
block4(v7: i32):
    jump block5(v7)
block5(v8: i32):
    v9 = icmp.i32 ne v8, v2
    brif v9, block6, block7
block6:
    v10 = call @missing()
    return v10
block7:
    return v2
}
";
    let expected = "\
function @missing() -> i32 external

function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 0
    v3 = iconst.i32 0
    v4 = iconst.i32 0
    v5 = icmp.i32 ne v1, v4
    brif v5, block1, block4(v4)
block1:
    jump block2(v4)
block2(v6: i32):
    jump block3(v2)
block3(v7: i32):
    jump block4(v3)
block4(v8: i32):
    jump block5
block5:
    return v4
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}

/// A query in a block nothing reaches is answered too, so that no back end
/// sees one; nothing there folds, since removing that block is
/// `simplify-cfg`'s rewrite.
#[test]
fn closing_answers_a_query_nothing_reaches() {
    let input = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    return v1
block1:
    v2 = is_constant v0
    v3 = zext.i32 v2
    return v3
}
";
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    return v1
block1:
    v2 = iconst.i1 0
    v3 = zext.i32 v2
    return v3
}
";
    let arena = Bump::new();
    let scratch = Bump::new();
    let mut module = parse(&arena, input);
    assert_verifies(&module, "the input");
    resolve_constant_queries(&mut module, &scratch);
    assert_verifies(&module, "the output");
    pretty_assertions::assert_eq!(module.to_string(), expected);
}
