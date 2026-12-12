//! Dominating conditions, sign propagation and division/remainder rewrites.
use super::*;
use crate::ir::Type;

const EVEN: &str = "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iconst.i32 0
    v3 = iconst.i32 2
    v4 = and.i32 v0, v1
    v5 = icmp.i32 eq v4, v2
    brif v5, block1, block2
block1:
    v6 = sdiv.i32 v0, v3
    return v6
block2:
    return v0
}
";

#[test]
fn even_condition_gives_exact_signed_shift_with_unknown_sign() {
    assert_pass(
        Pass::KnownBits,
        EVEN,
        "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iconst.i32 1
    v3 = iconst.i32 0
    v4 = iconst.i32 2
    v5 = and.i32 v0, v2
    v6 = icmp.i32 eq v5, v3
    brif v6, block1, block2
block1:
    v7 = ashr.i32 exact v0, v1
    return v7
block2:
    return v0
}
",
    );
    equivalent(EVEN, &[&[-2_147_483_648], &[-18], &[-3], &[0], &[7], &[8]]);
}

#[test]
fn nonnegative_condition_rewrites_division_and_remainder() {
    for (op, result) in [
        ("sdiv", "lshr"),
        ("udiv", "lshr"),
        ("srem", "and"),
        ("urem", "and"),
    ] {
        let text = EVEN
            .replace("icmp.i32 eq v4, v2", "icmp.i32 sge v0, v2")
            .replace("sdiv.i32", &format!("{op}.i32"));
        let (out, report) = optimize_text(&text, &only(&[Pass::KnownBits]));
        assert!(out.contains(&format!("{result}.i32 v0, v1")), "{out}");
        assert_eq!(report.transformations(), 1);
        equivalent(&text, &[&[-19], &[0], &[1], &[19], &[2_147_483_647]]);
    }
}

#[test]
fn facts_do_not_leak_to_siblings_joins_or_loop_headers() {
    assert_pass_leaves(Pass::KnownBits, &EVEN.replace("icmp.i32 eq", "icmp.i32 ne"));
    assert_pass_leaves(
        Pass::KnownBits,
        &EVEN.replace("iconst.i32 2", "iconst.i32 4"),
    );
    assert_pass_leaves(
        Pass::KnownBits,
        &EVEN.replace("iconst.i32 2", "iconst.i32 -2"),
    );
    let text = EVEN.replace("return v6", "jump block3").replace(
        "return v0
}",
        "jump block3
block3:
    v7 = sdiv.i32 v0, v3
    return v7
}",
    );
    let (out, _) = optimize_text(&text, &only(&[Pass::KnownBits]));
    assert_eq!(out.matches("ashr.i32 exact").count(), 1);
    assert_eq!(out.matches("sdiv.i32").count(), 1);
    let loop_text = "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 2
    jump block1(v0)
block1(v3: i32):
    v4 = sdiv.i32 v3, v2
    v5 = icmp.i32 sge v3, v1
    brif v5, block1(v4), block2
block2:
    return v4
}
";
    assert_pass_leaves(Pass::KnownBits, loop_text);
}

#[test]
fn false_swapped_and_combined_conditions() {
    let text = EVEN
        .replace("icmp.i32 eq v4, v2", "icmp.i32 sgt v2, v0")
        .replace("brif v5, block1, block2", "brif v5, block2, block1");
    let (out, _) = optimize_text(&text, &only(&[Pass::KnownBits]));
    assert!(out.contains("lshr.i32"));
    equivalent(&text, &[&[-9], &[0], &[11]]);
    // Two nested equality guards contribute disjoint bits of the same value.
    let text = "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iconst.i32 2
    v3 = iconst.i32 0
    v4 = iconst.i32 4
    v5 = and.i32 v0, v1
    v6 = icmp.i32 eq v5, v3
    brif v6, block1, block3
block1:
    v7 = and.i32 v0, v2
    v8 = icmp.i32 eq v3, v7
    brif v8, block2, block3
block2:
    v9 = sdiv.i32 v0, v4
    return v9
block3:
    return v0
}
";
    let (out, _) = optimize_text(text, &only(&[Pass::KnownBits]));
    assert!(out.contains("ashr.i32 exact"));
    equivalent(text, &[&[-16], &[-6], &[8], &[11], &[14]]);
}

#[test]
fn ordered_nsw_difference_is_nonnegative() {
    let text = "function @f(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i32 2
    v3 = icmp.i32 slt v0, v1
    brif v3, block1, block2
block1:
    v4 = isub.i32 nsw v1, v0
    v5 = sdiv.i32 v4, v2
    return v5
block2:
    return v0
}
";
    let (out, _) = optimize_text(text, &only(&[Pass::KnownBits]));
    assert!(out.contains("lshr.i32"));
    assert_pass_leaves(Pass::KnownBits, &text.replace("isub.i32 nsw", "isub.i32"));
    select::compare(
        text,
        &out,
        "f",
        &[Type::I32; 2],
        &[&[2, 9], &[-9, -2], &[9, 2]],
    );
}

#[test]
fn collatz_loop_rewrites_even_arm_then_forms_select() {
    let text = "function @f(i64) -> i64 external {
block0(v0: i64):
    v1 = iconst.i64 1
    v2 = iconst.i64 0
    v3 = iconst.i64 2
    v4 = iconst.i64 3
    jump block1(v0, v2)
block1(v5: i64, v6: i64):
    v7 = icmp.i64 sgt v5, v1
    brif v7, block2, block6
block2:
    v8 = and.i64 v5, v1
    v9 = icmp.i64 ne v8, v2
    brif v9, block3, block4
block3:
    v10 = imul.i64 nsw v5, v4
    v11 = iadd.i64 nsw v10, v1
    jump block5(v11)
block4:
    v12 = sdiv.i64 v5, v3
    jump block5(v12)
block5(v13: i64):
    v14 = iadd.i64 v6, v1
    jump block1(v13, v14)
block6:
    return v6
}
";
    let (out, _) = optimize_text(text, &only(&[Pass::KnownBits, Pass::SimplifyCfg]));
    assert!(out.contains("ashr.i64"));
    assert!(!out.contains("exact")); // speculating removes the path's proof.
    assert!(out.contains("select.i64"));
    assert!(!out.contains("sdiv"));
    let inputs = [
        &[1][..],
        &[2][..],
        &[7][..],
        &[27][..],
        &[97][..],
        &[0][..],
        &[-2][..],
    ];
    select::compare(text, &out, "f", &[Type::I64], &inputs);
    let (out, _) = optimize_text(text, &OptimizerOptions::default());
    select::compare(text, &out, "f", &[Type::I64], &inputs);
}

#[test]
fn rewrite_bisect_limit_and_local_masks() {
    let text = "function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 15
    v2 = iconst.i32 4
    v3 = and.i32 v0, v1
    v4 = sdiv.i32 v3, v2
    v5 = srem.i32 v3, v2
    v6 = iadd.i32 v4, v5
    return v6
}
";
    for limit in 0..=2 {
        let (out, report) = optimize_text(
            text,
            &OptimizerOptions {
                bisect_limit: Some(limit),
                ..only(&[Pass::KnownBits])
            },
        );
        assert_eq!(report.transformations(), limit);
        select::compare(text, &out, "f", &[Type::I32], &[&[-99], &[0], &[19]]);
    }
}

fn equivalent(text: &str, inputs: &[&[i64]]) {
    for options in [only(&[Pass::KnownBits]), OptimizerOptions::default()] {
        let (out, _) = optimize_text(text, &options);
        select::compare(text, &out, "f", &[Type::I32], inputs);
    }
}

#[test]
fn single_predecessor_parameters_inherit_guard_facts() {
    let text = EVEN
        .replace("brif v5, block1, block2", "brif v5, block1(v0), block2")
        .replace(
            "block1:
    v6 = sdiv.i32 v0, v3",
            "block1(v7: i32):
    v6 = sdiv.i32 v7, v3",
        );
    let (out, _) = optimize_text(&text, &only(&[Pass::KnownBits]));
    assert!(out.contains("ashr.i32 exact"));
    equivalent(&text, &[&[-16], &[-3], &[8]]);
}

#[test]
fn unsigned_high_bit_divisor_and_exact_flags() {
    let text = "function @f(i8) -> i8 external {
block0(v0: i8):
    v1 = iconst.i8 -128
    v2 = udiv.i8 exact v0, v1
    v3 = urem.i8 v0, v1
    v4 = iadd.i8 v2, v3
    return v4
}
";
    let (out, _) = optimize_text(text, &only(&[Pass::KnownBits]));
    assert!(out.contains("lshr.i8 exact"));
    assert!(out.contains("and.i8"));
    select::compare(text, &out, "f", &[Type::I8], &[&[0], &[128]]);
    assert_pass_leaves(
        Pass::KnownBits,
        &text.replace("udiv", "sdiv").replace("urem", "srem"),
    );
}

/// Each arm of `brif v0` branches on `v0` again and knows the answer.
#[test]
fn a_branch_below_an_edge_of_its_condition_is_decided() {
    let input = "\
function @f(i1, i32) -> i32 external {
block0(v0: i1, v1: i32):
    brif v0, block1, block2
block1:
    brif v0, block3, block4
block2:
    brif v0, block3, block4
block3:
    return v1
block4:
    v2 = iconst.i32 0
    return v2
}
";
    let expected = "\
function @f(i1, i32) -> i32 external {
block0(v0: i1, v1: i32):
    brif v0, block1, block2
block1:
    jump block3
block2:
    jump block4
block3:
    return v1
block4:
    v2 = iconst.i32 0
    return v2
}
";
    assert_passes(&[Pass::KnownBits], input, expected);
}

/// `block2` is reached with `v0` false and with `v0` true.
#[test]
fn a_branch_at_a_join_is_not_decided() {
    let input = "\
function @f(i1, i1, i32) -> i32 external {
block0(v0: i1, v1: i1, v2: i32):
    brif v0, block1, block2
block1:
    brif v1, block2, block3
block2:
    brif v0, block3, block4
block3:
    return v2
block4:
    v3 = iconst.i32 0
    return v3
}
";
    let expected = "\
function @f(i1, i1, i32) -> i32 external {
block0(v0: i1, v1: i1, v2: i32):
    brif v0, block1, block2
block1:
    brif v1, block2, block3
block2:
    brif v0, block3, block4
block3:
    return v2
block4:
    v3 = iconst.i32 0
    return v3
}
";
    assert_passes(&[Pass::KnownBits], input, expected);
}

/// `isunordered (x, y) || x < y`: below the false edge of `fcmp uno`
/// neither operand is a NaN, so the signaling comparison there cannot
/// raise and becomes quiet.
const UNORDERED_GUARD: &str = "function @f(f32, f32) -> i1 external {
block0(v0: f32, v1: f32):
    v2 = fcmp.f32 uno v0, v1
    brif v2, block1, block2
block1:
    v3 = iconst.i1 1
    return v3
block2:
    v4 = fcmp.f32 signaling olt v0, v1
    return v4
}
";

#[test]
fn an_unordered_guard_makes_signaling_comparisons_quiet() {
    assert_pass(
        Pass::KnownBits,
        UNORDERED_GUARD,
        &UNORDERED_GUARD.replace("signaling olt", "olt"),
    );
    // Either operand order, and another comparison of either operand with
    // a number.
    for compare in [
        "fcmp.f32 signaling oge v1, v0",
        "fcmp.f32 signaling olt v0, v5",
    ] {
        let text = UNORDERED_GUARD
            .replace(
                "v4 = fcmp.f32 signaling olt v0, v1",
                &format!("v4 = {compare}"),
            )
            .replace("block2:\n", "block2:\n    v5 = fconst.f32 0x3F800000\n");
        let (out, report) = optimize_text(&text, &only(&[Pass::KnownBits]));
        assert!(!out.contains("signaling"), "{out}");
        assert_eq!(report.transformations(), 1, "{out}");
    }
}

/// The edge an ordered result takes: the true edge of an ordered condition,
/// quiet (`ord`, `oeq`) or signaling (`x < y` that ran), and the false edge
/// of an unordered one (`ult`).
#[test]
fn every_edge_taken_only_for_ordered_operands_gives_the_fact() {
    let ordered = UNORDERED_GUARD.replace("brif v2, block1, block2", "brif v2, block2, block1");
    for guard in [
        "fcmp.f32 ord v0, v1",
        "fcmp.f32 oeq v1, v0",
        "fcmp.f32 signaling olt v0, v1",
        "fcmp.f32 signaling one v0, v1",
    ] {
        let text = ordered.replace("fcmp.f32 uno v0, v1", guard).replace(
            "signaling olt v0, v1\n    return v4",
            "signaling ogt v0, v1\n    return v4",
        );
        let (out, _) = optimize_text(&text, &only(&[Pass::KnownBits]));
        assert!(out.contains("v4 = fcmp.f32 ogt v0, v1"), "{guard}: {out}");
    }
    let text = UNORDERED_GUARD.replace("fcmp.f32 uno v0, v1", "fcmp.f32 signaling ult v0, v1");
    let (out, _) = optimize_text(&text, &only(&[Pass::KnownBits]));
    assert!(out.contains("v4 = fcmp.f32 olt v0, v1"), "{out}");
}

/// Numeric constants and integers converted to floating are never NaNs.
#[test]
fn numbers_and_converted_integers_make_comparisons_quiet() {
    let text = "function @f(i32, i64) -> i1 external {
block0(v0: i32, v1: i64):
    v2 = sitofp.f64 v0
    v3 = uitofp.f64 v1
    v4 = fconst.f64 0x3FF0000000000000
    v5 = fcmp.f64 signaling olt v2, v3
    v6 = fcmp.f64 signaling ole v2, v4
    v7 = and.i1 v5, v6
    return v7
}
";
    let (out, report) = optimize_text(text, &only(&[Pass::KnownBits]));
    assert!(!out.contains("signaling"), "{out}");
    assert_eq!(report.transformations(), 2, "{out}");
}

/// No fact: another operand, a value computed from the guarded one, the
/// guard's other edge (`uno` true, `olt` false), a NaN constant, and blocks
/// the guarded edge does not dominate.
#[test]
fn signaling_comparisons_stay_without_an_ordered_fact() {
    let other = UNORDERED_GUARD
        .replace("(f32, f32)", "(f32, f32, f32)")
        .replace(
            "block0(v0: f32, v1: f32)",
            "block0(v0: f32, v1: f32, v5: f32)",
        )
        .replace("olt v0, v1\n", "olt v0, v5\n");
    // `x + 1.0` compared: the walk carries no fact through arithmetic.
    let redefined = UNORDERED_GUARD.replace(
        "    v4 = fcmp.f32 signaling olt v0, v1",
        "    v5 = fconst.f32 0x3F800000
    v6 = fadd.f32 v0, v5
    v4 = fcmp.f32 signaling olt v6, v1",
    );
    let wrong_edge = UNORDERED_GUARD.replace("brif v2, block1, block2", "brif v2, block2, block1");
    let false_ordered = UNORDERED_GUARD.replace("fcmp.f32 uno v0, v1", "fcmp.f32 olt v0, v1");
    let nan = UNORDERED_GUARD.replace(
        "    v4 = fcmp.f32 signaling olt v0, v1",
        "    v5 = fconst.f32 0x7FC00000\n    v4 = fcmp.f32 signaling olt v0, v5",
    );
    let join = "function @f(f32, f32) -> i1 external {
block0(v0: f32, v1: f32):
    v2 = fcmp.f32 uno v0, v1
    brif v2, block1, block2
block1:
    jump block3
block2:
    jump block3
block3:
    v3 = fcmp.f32 signaling olt v0, v1
    return v3
}
";
    for text in [&other, &redefined, &wrong_edge, &false_ordered, &nan, join] {
        assert_pass_leaves(Pass::KnownBits, text);
    }
}

/// The whole pipeline, on lowering's IR under the GCC identity: once quiet,
/// the comparisons below the guard merge with it, as GCC's
/// `isunordered (x, y) || x >= y || x < y` folds to true and
/// `isunordered (x, y) || x < y` to one quiet `ult`.
#[test]
fn an_unordered_guard_lets_the_pipeline_fold_signaling_pairs() {
    let either = "function @f(f32, f32) -> i32 external {
block0(v0: f32, v1: f32):
    v2 = fcmp.f32 uno v0, v1
    v3 = zext.i32 v2
    v4 = iconst.i32 0
    v5 = icmp.i32 ne v3, v4
    v6 = iconst.i1 1
    brif v5, block2(v6), block1
block1:
    v7 = fcmp.f32 signaling oge v0, v1
    jump block2(v7)
block2(v8: i1):
    v9 = iconst.i1 1
    brif v8, block4(v9), block3
block3:
    v10 = fcmp.f32 signaling olt v0, v1
    jump block4(v10)
block4(v11: i1):
    v12 = zext.i32 v11
    return v12
}
";
    assert_pipeline(
        either,
        "function @f(f32, f32) -> i32 external {
block0(v0: f32, v1: f32):
    v2 = iconst.i32 1
    return v2
}
",
    );
    let unordered_or_less = "function @f(f32, f32) -> i32 external {
block0(v0: f32, v1: f32):
    v2 = fcmp.f32 uno v0, v1
    v3 = zext.i32 v2
    v4 = iconst.i32 0
    v5 = icmp.i32 ne v3, v4
    v6 = iconst.i1 1
    brif v5, block2(v6), block1
block1:
    v7 = fcmp.f32 signaling olt v0, v1
    jump block2(v7)
block2(v8: i1):
    v9 = zext.i32 v8
    return v9
}
";
    assert_pipeline(
        unordered_or_less,
        "function @f(f32, f32) -> i32 external {
block0(v0: f32, v1: f32):
    v2 = fcmp.f32 ult v0, v1
    v3 = zext.i32 v2
    return v3
}
",
    );
    // Without the fact the two comparisons and the branch stay.
    let (out, _) = optimize_text(
        &unordered_or_less.replace("fcmp.f32 uno v0, v1", "fcmp.f32 ord v0, v1"),
        &OptimizerOptions::default(),
    );
    assert!(out.contains("signaling olt"), "{out}");
}
