//! Programs run in the interpreter before and after `gvn` and `licm`: the
//! optimized program must return what the original returned, or, where the
//! original returned poison, anything at all.

use super::*;
use crate::{
    backend::interpreter::{
        Limits,
        Outcome,
        RuntimeValue,
        Termination,
        run_text_with,
    },
    ir::Type,
};

/// The pass lists each program is checked under; `None` is the default
/// pipeline.
const PIPELINES: [Option<&[Pass]>; 6] = [
    Some(&[Pass::Inline]),
    Some(&[Pass::Gvn]),
    Some(&[Pass::Licm]),
    Some(&[Pass::Gvn, Pass::Licm, Pass::Dce]),
    Some(&[Pass::Licm, Pass::Gvn, Pass::Licm]),
    None,
];

/// Optimizes `text` under every pipeline and checks that `entry` returns
/// the same value for each argument list.
pub(super) fn assert_equivalent(text: &str, entry: &str, inputs: &[&[i64]]) {
    for passes in PIPELINES {
        let options = match passes {
            | Some(passes) => only(passes),
            | None => OptimizerOptions {
                verify_each: true,
                ..OptimizerOptions::default()
            },
        };
        let (optimized, _) = optimize_text(text, &options);
        for &input in inputs {
            let args: Vec<RuntimeValue> = input
                .iter()
                .map(|&arg| RuntimeValue::int(Type::I32, arg as u128))
                .collect();
            let before = returned(text, entry, &args);
            let after = returned(&optimized, entry, &args);
            if before != RuntimeValue::Poison {
                assert_eq!(
                    before, after,
                    "{entry}{input:?} after {passes:?}:\n{optimized}"
                );
            }
        }
    }
}

/// What `entry` returned, panicking if it trapped or returned nothing.
pub(super) fn returned(text: &str, entry: &str, args: &[RuntimeValue]) -> RuntimeValue {
    let run = run_text_with(text, entry, args, Limits::default());
    match run.result {
        | Ok(Outcome {
            termination: Termination::Returned(Some(value)),
            ..
        }) => value,
        | other => panic!("{other:?} {:?}\n{text}", run.message),
    }
}

#[test]
fn nested_loops_with_invariants_and_redundancy() {
    // sum over i < n, j < m of (i + a * b) + (b * a), with `a * b` computed
    // twice per iteration.
    let text = "\
function @f(i32, i32, i32, i32) -> i32 external {
block0(v0: i32, v1: i32, v2: i32, v3: i32):
    v4 = iconst.i32 0
    jump block1(v4, v4)
block1(v5: i32, v6: i32):
    v7 = icmp.i32 slt v5, v0
    brif v7, block2(v4, v6), block4
block2(v8: i32, v9: i32):
    v10 = imul.i32 nsw v2, v3
    v11 = iadd.i32 nsw v5, v10
    v12 = imul.i32 v3, v2
    v13 = iadd.i32 v11, v12
    v14 = iadd.i32 v9, v13
    v15 = iconst.i32 1
    v16 = iadd.i32 nsw v8, v15
    v17 = icmp.i32 slt v16, v1
    brif v17, block2(v16, v14), block3
block3:
    v18 = iconst.i32 1
    v19 = iadd.i32 nsw v5, v18
    jump block1(v19, v14)
block4:
    return v6
}
";
    assert_equivalent(
        text,
        "f",
        &[&[0, 0, 1, 2], &[3, 4, 5, 6], &[7, 1, -3, 9], &[2, 5, 0, 0]],
    );
}

#[test]
fn diamonds_with_flags_and_swapped_operands() {
    let text = "\
function @f(i32, i32, i32, i32) -> i32 external {
block0(v0: i32, v1: i32, v2: i32, v3: i32):
    v4 = iadd.i32 nsw v0, v1
    v5 = icmp.i32 slt v2, v3
    brif v5, block1, block2
block1:
    v6 = iadd.i32 v1, v0
    v7 = icmp.i32 sgt v3, v2
    v8 = zext.i32 v7
    v9 = iadd.i32 v6, v8
    jump block3(v9)
block2:
    v10 = shl.i32 nuw v0, v2
    v11 = shl.i32 v0, v2
    v12 = isub.i32 v10, v11
    jump block3(v12)
block3(v13: i32):
    v14 = iadd.i32 v0, v1
    v15 = imul.i32 v14, v13
    v16 = iadd.i32 v15, v4
    return v16
}
";
    assert_equivalent(
        text,
        "f",
        &[
            &[1, 2, 3, 4],
            &[2_147_483_647, 1, 0, 1],
            &[5, -7, 9, 2],
            &[-1, 3, 31, 0],
        ],
    );
}

#[test]
fn a_loop_that_never_runs_keeps_its_traps_and_poison() {
    // The header tests first, so with `n = 0` the body never runs: the
    // division by `d` (0 in the first two inputs) must not move out, and the
    // overflowing `nsw` sum that does move is poison nobody uses.
    let text = "\
function @f(i32, i32, i32) -> i32 external {
block0(v0: i32, v1: i32, v2: i32):
    v3 = iconst.i32 0
    jump block1(v3, v3)
block1(v4: i32, v5: i32):
    v6 = icmp.i32 slt v4, v0
    brif v6, block2, block3(v5)
block2:
    v7 = iconst.i32 2147483647
    v8 = iadd.i32 nsw v7, v2
    v9 = sdiv.i32 v8, v1
    v10 = iadd.i32 v5, v9
    v11 = iconst.i32 1
    v12 = iadd.i32 v4, v11
    jump block1(v12, v10)
block3(v13: i32):
    return v13
}
";
    assert_equivalent(
        text,
        "f",
        &[&[0, 0, 5], &[-3, 0, 1], &[4, 3, -10], &[1, -1, -1]],
    );
}

#[test]
fn loads_after_stores_in_a_loop_are_not_moved() {
    // Each iteration doubles the slot through memory; the load must stay in
    // the loop even though its address is invariant.
    let text = "\
function @f(i32, i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32, v1: i32):
    v2 = stack_addr slot0
    store.i32 v1, v2, align 4
    v3 = iconst.i32 0
    jump block1(v3)
block1(v4: i32):
    v5 = stack_addr slot0
    v6 = load.i32 v5, align 4
    v7 = iadd.i32 v6, v6
    store.i32 v7, v5, align 4
    v8 = iconst.i32 1
    v9 = iadd.i32 v4, v8
    v10 = icmp.i32 slt v9, v0
    brif v10, block1(v9), block2
block2:
    v11 = load.i32 v2, align 4
    return v11
}
";
    assert_equivalent(text, "f", &[&[1, 3], &[5, 1], &[10, -2]]);
}

#[test]
fn a_loop_entered_twice_with_two_back_edges() {
    let text = "\
function @f(i32, i32, i32) -> i32 external {
block0(v0: i32, v1: i32, v2: i32):
    v3 = iconst.i32 0
    v4 = icmp.i32 slt v2, v3
    brif v4, block1, block2
block1:
    v5 = iconst.i32 100
    jump block3(v5, v3)
block2:
    jump block3(v3, v3)
block3(v6: i32, v7: i32):
    v8 = imul.i32 v1, v1
    v9 = iadd.i32 v6, v8
    v10 = iconst.i32 1
    v11 = iadd.i32 v7, v10
    v12 = and.i32 v11, v10
    v13 = icmp.i32 eq v12, v3
    brif v13, block4, block5
block4:
    v14 = imul.i32 v1, v1
    v15 = isub.i32 v9, v14
    jump block3(v15, v11)
block5:
    v16 = icmp.i32 slt v11, v0
    brif v16, block3(v9, v11), block6
block6:
    return v9
}
";
    assert_equivalent(
        text,
        "f",
        &[&[0, 2, 1], &[5, 3, -1], &[8, -4, 0], &[3, 0, 7]],
    );
}

#[test]
fn a_wrapping_sum_survives_its_flagged_twin() {
    // `v2` overflows to poison but is never used; `v4` must still wrap after
    // it is merged into `v2`.
    let text = "\
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iadd.i32 nsw v0, v1
    v3 = shl.i32 nuw v0, v1
    v4 = iadd.i32 v1, v0
    v5 = shl.i32 v0, v1
    v6 = xor.i32 v4, v5
    return v6
}
";
    assert_equivalent(text, "f", &[&[2_147_483_647, 1], &[-1, 4], &[3, 4]]);
}

#[test]
fn bytecode_style_dispatch_reuses_loads_without_crossing_the_back_edge() {
    // Dispatch repeatedly reads the opcode, then writes the next opcode.
    // The header must reload on each iteration, while the if-chain can reuse
    // that iteration's first load.
    let text = "\
function @f(i32, i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32, v1: i32):
    v2 = stack_addr slot0
    v3 = iconst.i32 0
    v4 = iconst.i32 1
    v5 = iconst.i32 2
    v6 = iconst.i32 3
    v7 = and.i32 v1, v6
    store.i32 v7, v2, align 4
    jump block1(v3, v3)
block1(v8: i32, v9: i32):
    v10 = icmp.i32 slt v8, v0
    brif v10, block2, block7
block2:
    v11 = load.i32 v2, align 4
    v12 = icmp.i32 eq v11, v3
    brif v12, block6(v4), block3
block3:
    v13 = load.i32 v2, align 4
    v14 = icmp.i32 eq v13, v4
    brif v14, block6(v5), block4
block4:
    v15 = load.i32 v2, align 4
    v16 = icmp.i32 eq v15, v5
    brif v16, block6(v6), block5
block5:
    v17 = load.i32 v2, align 4
    v18 = iadd.i32 v17, v4
    jump block6(v18)
block6(v19: i32):
    v20 = iadd.i32 v9, v19
    v21 = iadd.i32 v11, v4
    v22 = and.i32 v21, v6
    store.i32 v22, v2, align 4
    v23 = iadd.i32 v8, v4
    jump block1(v23, v20)
block7:
    return v9
}
";
    let (optimized, _) = optimize_text(text, &only(&[Pass::Gvn]));
    assert_eq!(optimized.matches("load.i32").count(), 1);
    assert_equivalent(
        text,
        "f",
        &[&[0, 0], &[1, 3], &[20, 0], &[31, 2], &[100, -1]],
    );
}

#[test]
fn sorts_style_merge_diamond_reuses_comparison_loads() {
    // Each iteration selects the smaller of two runs' heads into a temporary
    // slot and increments that head. Arm loads are redundant with the
    // comparison; stores in the join must prevent reuse on the next trip.
    let text = "\
function @f(i32, i32, i32) -> i32 external {
    slot0 = stack_slot 4, align 4
    slot1 = stack_slot 4, align 4
    slot2 = stack_slot 4, align 4
block0(v0: i32, v1: i32, v2: i32):
    v3 = stack_addr slot0
    v4 = stack_addr slot1
    v5 = stack_addr slot2
    store.i32 v1, v3, align 4
    store.i32 v2, v4, align 4
    v6 = iconst.i32 0
    v7 = iconst.i32 1
    jump block1(v6, v6)
block1(v8: i32, v9: i32):
    v10 = icmp.i32 slt v8, v0
    brif v10, block2, block6
block2:
    v11 = load.i32 v3, align 4
    v12 = load.i32 v4, align 4
    v13 = icmp.i32 slt v12, v11
    brif v13, block3, block4
block3:
    v14 = load.i32 v4, align 4
    v15 = iadd.i32 v14, v7
    jump block5(v14, v11, v15)
block4:
    v16 = load.i32 v3, align 4
    v17 = iadd.i32 v16, v7
    jump block5(v16, v17, v12)
block5(v18: i32, v19: i32, v20: i32):
    store.i32 v18, v5, align 4
    v21 = load.i32 v5, align 4
    store.i32 v19, v3, align 4
    store.i32 v20, v4, align 4
    v22 = iadd.i32 v9, v21
    v23 = iadd.i32 v8, v7
    jump block1(v23, v22)
block6:
    return v9
}
";
    let (optimized, _) = optimize_text(text, &only(&[Pass::Gvn]));
    assert_eq!(optimized.matches("load.i32").count(), 2);
    assert_equivalent(
        text,
        "f",
        &[&[0, 1, 2], &[1, 5, -2], &[20, 1, 7], &[31, 2, 2]],
    );
}

#[test]
fn a_store_through_an_escaped_slot_alias_changes_the_following_load() {
    let text = "\
function @f(i32, i32) -> i32 external {
    slot0 = stack_slot 4, align 4
    slot1 = stack_slot 4, align 4
block0(v0: i32, v1: i32):
    v2 = stack_addr slot0
    v3 = stack_addr slot1
    store.i32 v1, v2, align 4
    store.i32 v0, v3, align 4
    v4 = iconst.i32 0
    v5 = icmp.i32 eq v0, v4
    v6 = select.ptr v5, v2, v3
    v7 = load.i32 v2, align 4
    v8 = iadd.i32 v7, v1
    store.i32 v8, v6, align 4
    v9 = load.i32 v2, align 4
    return v9
}
";
    let (optimized, _) = optimize_text(text, &only(&[Pass::Gvn]));
    assert_eq!(optimized.matches("load.i32").count(), 1);
    assert_equivalent(text, "f", &[&[0, 5], &[1, 5], &[0, -7], &[-1, 99]]);
}

/// The comparison rules of `combine` on operands the pipeline cannot know:
/// pairs of one operand pair, zero extensions, constants moved across an
/// addition and bounds at the ends of the range.
#[test]
fn combined_integer_comparisons_keep_their_values() {
    let text = "\
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i1 0
    v3 = iconst.i1 1
    v4 = icmp.i32 slt v0, v1
    v5 = icmp.i32 slt v1, v0
    v6 = select.i1 v4, v5, v2
    v7 = icmp.i32 sle v0, v1
    v8 = select.i1 v7, v3, v5
    v9 = icmp.i32 ule v0, v1
    v10 = icmp.i32 ne v1, v0
    v11 = and.i1 v9, v10
    v12 = icmp.i32 eq v0, v1
    v13 = or.i1 v4, v12
    v14 = icmp.i32 uge v1, v0
    v15 = select.i1 v9, v14, v2
    v16 = icmp.i32 ugt v0, v1
    v17 = or.i1 v16, v10
    v18 = zext.i32 v6
    v19 = zext.i32 v8
    v20 = zext.i32 v11
    v21 = zext.i32 v13
    v22 = zext.i32 v15
    v23 = zext.i32 v17
    v24 = iconst.i32 1
    v25 = shl.i32 v19, v24
    v26 = iconst.i32 2
    v27 = shl.i32 v20, v26
    v28 = iconst.i32 3
    v29 = shl.i32 v21, v28
    v30 = iconst.i32 4
    v31 = shl.i32 v22, v30
    v32 = iconst.i32 5
    v33 = shl.i32 v23, v32
    v34 = or.i32 v18, v25
    v35 = or.i32 v27, v29
    v36 = or.i32 v31, v33
    v37 = or.i32 v34, v35
    v38 = or.i32 v37, v36
    return v38
}

function @g(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = zext.i64 v0
    v3 = iconst.i64 4294967295
    v4 = icmp.i64 ult v2, v3
    v5 = iconst.i64 -1
    v6 = icmp.i64 sgt v2, v5
    v7 = iconst.i64 2147483648
    v8 = icmp.i64 sge v2, v7
    v9 = iconst.i64 4294967296
    v10 = icmp.i64 eq v2, v9
    v11 = iconst.i32 1
    v12 = isub.i32 v0, v11
    v13 = iconst.i32 -1
    v14 = icmp.i32 ne v12, v13
    v15 = iadd.i32 v0, v1
    v16 = iconst.i32 7
    v17 = iadd.i32 v15, v16
    v18 = icmp.i32 eq v17, v16
    v19 = iconst.i32 0
    v20 = icmp.i32 ugt v1, v19
    v21 = iconst.i32 2147483647
    v22 = icmp.i32 slt v1, v21
    v23 = iconst.i32 -2147483648
    v24 = icmp.i32 sle v1, v23
    v25 = icmp.i32 uge v0, v13
    v26 = zext.i32 v4
    v27 = zext.i32 v6
    v28 = zext.i32 v8
    v29 = zext.i32 v10
    v30 = zext.i32 v14
    v31 = zext.i32 v18
    v32 = zext.i32 v20
    v33 = zext.i32 v22
    v34 = zext.i32 v24
    v35 = zext.i32 v25
    v36 = shl.i32 v27, v11
    v37 = iconst.i32 2
    v38 = shl.i32 v28, v37
    v39 = iconst.i32 3
    v40 = shl.i32 v29, v39
    v41 = iconst.i32 4
    v42 = shl.i32 v30, v41
    v43 = iconst.i32 5
    v44 = shl.i32 v31, v43
    v45 = iconst.i32 6
    v46 = shl.i32 v32, v45
    v47 = shl.i32 v33, v16
    v48 = iconst.i32 8
    v49 = shl.i32 v34, v48
    v50 = iconst.i32 9
    v51 = shl.i32 v35, v50
    v52 = or.i32 v26, v36
    v53 = or.i32 v38, v40
    v54 = or.i32 v42, v44
    v55 = or.i32 v46, v47
    v56 = or.i32 v49, v51
    v57 = or.i32 v52, v53
    v58 = or.i32 v54, v55
    v59 = or.i32 v57, v58
    v60 = or.i32 v59, v56
    return v60
}
";
    let ends = [0, 1, -1, 2, -2, 7, -7, 2_147_483_647, -2_147_483_648];
    let mut inputs = Vec::new();
    for x in ends {
        for y in ends {
            inputs.push([x, y]);
        }
    }
    let inputs: Vec<&[i64]> = inputs.iter().map(|pair| &pair[..]).collect();
    assert_equivalent(text, "f", &inputs);
    assert_equivalent(text, "g", &inputs);
}

/// Shifts of zero and of all ones by any count (a count of 32 or more is
/// poison before, anything after), a branch decided by the edge above it,
/// and a load from a constant global.
#[test]
fn folded_shifts_decided_branches_and_constant_loads_keep_their_values() {
    let text = "\
global @table internal constant size 8, align 4 = bytes \"0500000007000000\"

function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 0
    v3 = iconst.i32 -1
    v4 = shl.i32 v2, v1
    v5 = lshr.i32 v2, v1
    v6 = ashr.i32 v2, v1
    v7 = ashr.i32 v3, v1
    v8 = iadd.i32 v4, v5
    v9 = iadd.i32 v6, v7
    v10 = iadd.i32 v8, v9
    v11 = icmp.i32 slt v0, v1
    brif v11, block1, block2
block1:
    brif v11, block3, block4
block2:
    brif v11, block3, block4
block3:
    v12 = global_addr @table
    v13 = load.i32 v12, align 4
    v14 = iadd.i32 v10, v13
    return v14
block4:
    v15 = global_addr @table
    v16 = iconst.i64 4
    v17 = ptr_add v15, v16
    v18 = load.i32 v17, align 4
    v19 = isub.i32 v10, v18
    return v19
}
";
    assert_equivalent(
        text,
        "f",
        &[
            &[0, 0],
            &[1, 31],
            &[40, 31],
            &[-5, 3],
            &[3, -5],
            &[0, 32],
            &[9, 33],
            &[-1, -1],
        ],
    );
}

/// Floating pairs with every relation between the operands, a NaN among
/// them: argument 0 stands for a NaN, any other for itself.
#[test]
fn combined_floating_comparisons_keep_their_values_for_nan() {
    let text = "\
function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 0
    v3 = fconst.f64 0x7FF8000000000000
    v4 = sitofp.f64 v0
    v5 = sitofp.f64 v1
    v6 = icmp.i32 eq v0, v2
    v7 = icmp.i32 eq v1, v2
    v8 = select.f64 v6, v3, v4
    v9 = select.f64 v7, v3, v5
    v10 = iconst.i1 0
    v11 = iconst.i1 1
    v12 = fcmp.f64 oeq v8, v9
    v13 = fcmp.f64 une v8, v9
    v14 = select.i1 v12, v13, v10
    v15 = fcmp.f64 olt v8, v9
    v16 = fcmp.f64 oge v8, v9
    v17 = select.i1 v15, v11, v16
    v18 = fcmp.f64 uno v9, v8
    v19 = select.i1 v18, v11, v17
    v20 = xor.i1 v15, v11
    v21 = fcmp.f64 ogt v9, v8
    v22 = and.i1 v15, v21
    v23 = fcmp.f64 ule v8, v9
    v24 = fcmp.f64 one v9, v8
    v25 = and.i1 v23, v24
    v26 = fcmp.f64 olt v8, v3
    v27 = fcmp.f64 une v3, v9
    v28 = or.i1 v26, v27
    brif v15, block1, block2
block1:
    v29 = fcmp.f64 uge v8, v9
    jump block3(v29)
block2:
    jump block3(v10)
block3(v30: i1):
    v31 = zext.i32 v14
    v32 = zext.i32 v17
    v33 = zext.i32 v19
    v34 = zext.i32 v20
    v35 = zext.i32 v22
    v36 = zext.i32 v25
    v37 = zext.i32 v28
    v38 = zext.i32 v30
    v39 = iconst.i32 1
    v40 = shl.i32 v32, v39
    v41 = iconst.i32 2
    v42 = shl.i32 v33, v41
    v43 = iconst.i32 3
    v44 = shl.i32 v34, v43
    v45 = iconst.i32 4
    v46 = shl.i32 v35, v45
    v47 = iconst.i32 5
    v48 = shl.i32 v36, v47
    v49 = iconst.i32 6
    v50 = shl.i32 v37, v49
    v51 = iconst.i32 7
    v52 = shl.i32 v38, v51
    v53 = or.i32 v31, v40
    v54 = or.i32 v42, v44
    v55 = or.i32 v46, v48
    v56 = or.i32 v50, v52
    v57 = or.i32 v53, v54
    v58 = or.i32 v55, v56
    v59 = or.i32 v57, v58
    return v59
}
";
    assert_equivalent(
        text,
        "f",
        &[
            &[0, 0],
            &[0, 1],
            &[1, 0],
            &[1, 1],
            &[1, 2],
            &[2, 1],
            &[-3, 4],
            &[4, -3],
        ],
    );
}
