//! `combine`'s comparison rules: the relation algebra checked against
//! every operand pair, then each rule on textual IR, then programs run in
//! the interpreter before and after.

use super::*;
use crate::{
    ir::{
        FloatCC,
        IntCC,
        Type,
    },
    optimizer::{
        combine::compare::{
            Decided,
            Narrowed,
            Relations,
            inverse_float,
            limit,
            narrow_extended,
        },
        fold::eval,
    },
};

/// What a floating condition yields for two values, from its definition:
/// an ordered condition is false for a NaN operand and an unordered one
/// true.
#[expect(
    clippy::float_cmp,
    clippy::double_comparisons,
    reason = "The reference spells each IEC 60559 condition out with exact comparisons."
)]
fn float_holds(cond: FloatCC, x: f64, y: f64) -> bool {
    let unordered = x.is_nan() || y.is_nan();
    match cond {
        | FloatCC::Oeq => x == y,
        | FloatCC::One => x < y || x > y,
        | FloatCC::Olt => x < y,
        | FloatCC::Ole => x <= y,
        | FloatCC::Ogt => x > y,
        | FloatCC::Oge => x >= y,
        | FloatCC::Ord => !unordered,
        | FloatCC::Ueq => unordered || x == y,
        | FloatCC::Une => unordered || x != y,
        | FloatCC::Ult => unordered || x < y,
        | FloatCC::Ule => unordered || x <= y,
        | FloatCC::Ugt => unordered || x > y,
        | FloatCC::Uge => unordered || x >= y,
        | FloatCC::Uno => unordered,
    }
}

#[test]
fn every_pair_of_integer_conditions_combines_as_its_operands_compare() {
    let values = [0_u128, 1, 2, 126, 127, 128, 129, 254, 255];
    for &first in IntCC::ALL {
        for &second in IntCC::ALL {
            let (first_set, first_order) = Relations::of_int(first);
            let (second_set, second_order) = Relations::of_int(second);
            let order = match (first_order, second_order) {
                | (None, order) | (order, None) => order,
                | (Some(a), Some(b)) if a == b => Some(a),
                // A signed and an unsigned ordering do not combine.
                | _ => continue,
            };
            for swap in [false, true] {
                let second_set = if swap {
                    second_set.swapped()
                } else {
                    second_set
                };
                for both in [false, true] {
                    let bits = if both {
                        first_set.0 & second_set.0
                    } else {
                        first_set.0 | second_set.0
                    };
                    let decided = Relations(bits).int_condition(order);
                    for x in values {
                        for y in values {
                            let a = eval::compare(first, Type::I8, x, y);
                            let b = if swap {
                                eval::compare(second, Type::I8, y, x)
                            } else {
                                eval::compare(second, Type::I8, x, y)
                            };
                            let expected = if both { a && b } else { a || b };
                            let actual = match decided {
                                | Decided::Constant(value) => value,
                                | Decided::Condition(cond) => eval::compare(cond, Type::I8, x, y),
                            };
                            assert_eq!(
                                actual, expected,
                                "{first} {second} swap={swap} both={both} x={x} y={y}: {decided:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn every_pair_of_floating_conditions_combines_as_its_operands_compare() {
    let values = [
        f64::NAN,
        f64::NEG_INFINITY,
        -1.0,
        -0.0,
        0.0,
        f64::MIN_POSITIVE,
        1.0,
        f64::INFINITY,
    ];
    for &first in FloatCC::ALL {
        // Each condition is the set it is read as, and its inverse holds
        // exactly where it does not, NaN operands included.
        assert_eq!(
            Relations::of_float(first).float_condition(),
            Decided::Condition(first)
        );
        for x in values {
            for y in values {
                assert_eq!(
                    float_holds(inverse_float(first), x, y),
                    !float_holds(first, x, y),
                    "{first} x={x} y={y}"
                );
            }
        }
        for &second in FloatCC::ALL {
            for swap in [false, true] {
                let second_set = if swap {
                    Relations::of_float(second).swapped()
                } else {
                    Relations::of_float(second)
                };
                for both in [false, true] {
                    let first_set = Relations::of_float(first);
                    let bits = if both {
                        first_set.0 & second_set.0
                    } else {
                        first_set.0 | second_set.0
                    };
                    let decided = Relations(bits).float_condition();
                    for x in values {
                        for y in values {
                            let a = float_holds(first, x, y);
                            let b = if swap {
                                float_holds(second, y, x)
                            } else {
                                float_holds(second, x, y)
                            };
                            let expected = if both { a && b } else { a || b };
                            let actual = match decided {
                                | Decided::Constant(value) => value,
                                | Decided::Condition(cond) => float_holds(cond, x, y),
                            };
                            assert_eq!(
                                actual, expected,
                                "{first} {second} swap={swap} both={both} x={x} y={y}: {decided:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_zero_extension_compares_as_its_operand_for_every_value() {
    let constants = (0..=0x1FF_u128)
        .chain(0x7F00..=0x80FF)
        .chain(0xFE00..=0xFFFF);
    for constant in constants {
        for &cond in IntCC::ALL {
            let narrowed = narrow_extended(cond, Type::I8, Type::I16, constant);
            for x in 0..=0xFF_u128 {
                let expected = eval::compare(cond, Type::I16, x, constant);
                let actual = match narrowed {
                    | Narrowed::Constant(value) => value,
                    | Narrowed::Compare(cond, bits) => {
                        assert!(bits <= 0xFF, "{cond} {constant}: {narrowed:?}");
                        eval::compare(cond, Type::I8, x, bits)
                    },
                };
                assert_eq!(actual, expected, "{cond} x={x} c={constant}: {narrowed:?}");
            }
        }
    }
}

#[test]
fn a_bound_at_the_end_of_the_range_decides_as_the_comparison_for_every_value() {
    let mut rewritten = 0;
    for constant in 0..=0xFF_u128 {
        for &cond in IntCC::ALL {
            let Some(narrowed) = limit(cond, Type::I8, constant) else {
                continue;
            };
            rewritten += 1;
            for x in 0..=0xFF_u128 {
                let expected = eval::compare(cond, Type::I8, x, constant);
                let actual = match narrowed {
                    | Narrowed::Constant(value) => value,
                    | Narrowed::Compare(cond, bits) => {
                        assert!(matches!(cond, IntCC::Eq | IntCC::Ne));
                        eval::compare(cond, Type::I8, x, bits)
                    },
                };
                assert_eq!(actual, expected, "{cond} x={x} c={constant}: {narrowed:?}");
            }
        }
    }
    // Each of the eight ordering conditions has three constants it decides
    // at: none or all of the range, one value, and all but one.
    assert_eq!(rewritten, 8 * 3);
}

/// `x < y && y < x` after select formation: no relation is in both sets.
#[test]
fn a_lowered_and_of_opposite_orderings_is_false() {
    let input = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i1 0
    v3 = icmp.i32 slt v0, v1
    v4 = icmp.i32 slt v1, v0
    v5 = select.i1 v3, v4, v2
    return v5
}
";
    let expected = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i1 0
    return v2
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `x <= y || y < x`: every relation is in one of the sets.
#[test]
fn a_lowered_or_of_complementary_orderings_is_true() {
    let input = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i1 1
    v3 = icmp.i32 sle v0, v1
    v4 = icmp.i32 slt v1, v0
    v5 = select.i1 v3, v2, v4
    return v5
}
";
    let expected = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = iconst.i1 1
    return v2
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `x <=u y && y != x` is `x <u y` (`ne` takes the other's order), and `x < y
/// || x == y` is `x <= y`.
#[test]
fn two_comparisons_of_one_pair_are_one_comparison() {
    let input = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = icmp.i32 ule v0, v1
    v3 = icmp.i32 ne v1, v0
    v4 = and.i1 v2, v3
    v5 = icmp.i32 slt v0, v1
    v6 = icmp.i32 eq v0, v1
    v7 = or.i1 v5, v6
    v8 = xor.i1 v4, v7
    return v8
}
";
    let expected = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = icmp.i32 ult v0, v1
    v3 = icmp.i32 sle v0, v1
    v4 = xor.i1 v2, v3
    return v4
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// Less in the signed order is not less in the unsigned one.
#[test]
fn a_signed_and_an_unsigned_ordering_do_not_combine() {
    let input = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = icmp.i32 slt v0, v1
    v3 = icmp.i32 ugt v0, v1
    v4 = and.i1 v2, v3
    return v4
}
";
    let expected = "\
function @f(i32, i32) -> i1 external {
block0(v0: i32, v1: i32):
    v2 = icmp.i32 slt v0, v1
    v3 = icmp.i32 ugt v0, v1
    v4 = and.i1 v2, v3
    return v4
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `v <= 0 || v != 0`, with the zeros in two instructions.
#[test]
fn comparisons_with_equal_constants_are_one_pair() {
    let input = "\
function @f(i32) -> i1 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 0
    v3 = iconst.i1 1
    v4 = icmp.i32 sle v0, v1
    v5 = icmp.i32 ne v0, v2
    v6 = select.i1 v4, v3, v5
    return v6
}
";
    let expected = "\
function @f(i32) -> i1 external {
block0(v0: i32):
    v1 = iconst.i1 1
    return v1
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `oeq && une` is false; `olt || oge` leaves out a NaN, so it is `ord`;
/// adding `uno` makes it true; `x < y && y > x` is `x < y`.
#[test]
fn floating_pairs_follow_the_unordered_relation() {
    let input = "\
function @f(f32, f32) -> i32 external {
block0(v0: f32, v1: f32):
    v2 = iconst.i1 0
    v3 = iconst.i1 1
    v4 = fcmp.f32 oeq v0, v1
    v5 = fcmp.f32 une v0, v1
    v6 = select.i1 v4, v5, v2
    v7 = fcmp.f32 olt v0, v1
    v8 = fcmp.f32 oge v0, v1
    v9 = select.i1 v7, v3, v8
    v10 = fcmp.f32 uno v1, v0
    v11 = select.i1 v10, v3, v9
    v12 = fcmp.f32 olt v0, v1
    v13 = fcmp.f32 ogt v1, v0
    v14 = and.i1 v12, v13
    v15 = zext.i32 v6
    v16 = zext.i32 v9
    v17 = zext.i32 v11
    v18 = zext.i32 v14
    v19 = iadd.i32 v15, v16
    v20 = iadd.i32 v17, v18
    v21 = iadd.i32 v19, v20
    return v21
}
";
    let expected = "\
function @f(f32, f32) -> i32 external {
block0(v0: f32, v1: f32):
    v2 = iconst.i1 0
    v3 = fcmp.f32 ord v0, v1
    v4 = iconst.i1 1
    v5 = fcmp.f32 olt v0, v1
    v6 = zext.i32 v2
    v7 = zext.i32 v3
    v8 = zext.i32 v4
    v9 = zext.i32 v5
    v10 = iadd.i32 v6, v7
    v11 = iadd.i32 v8, v9
    v12 = iadd.i32 v10, v11
    return v12
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `!(x < y)` is true for a NaN: `uge`, not `oge`.
#[test]
fn a_negated_floating_comparison_accepts_nan() {
    let input = "\
function @f(f64, f64) -> i1 external {
block0(v0: f64, v1: f64):
    v2 = iconst.i1 1
    v3 = fcmp.f64 olt v0, v1
    v4 = xor.i1 v3, v2
    return v4
}
";
    let expected = "\
function @f(f64, f64) -> i1 external {
block0(v0: f64, v1: f64):
    v2 = fcmp.f64 uge v0, v1
    return v2
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// A 32-bit value extended to 64 bits and compared with `UINT_MAX` (then `x !=
/// -1` by the bound rule), with a constant above its range, with a negative
/// one, and with one inside.
#[test]
fn a_zero_extension_compares_in_its_operand_type() {
    let input = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = zext.i64 v0
    v2 = iconst.i64 4294967295
    v3 = icmp.i64 ult v1, v2
    v4 = iconst.i64 4294967296
    v5 = icmp.i64 ult v1, v4
    v6 = iconst.i64 -1
    v7 = icmp.i64 sgt v1, v6
    v8 = iconst.i64 7
    v9 = icmp.i64 sle v1, v8
    v10 = zext.i32 v3
    v11 = zext.i32 v5
    v12 = zext.i32 v7
    v13 = zext.i32 v9
    v14 = iadd.i32 v10, v11
    v15 = iadd.i32 v12, v13
    v16 = iadd.i32 v14, v15
    return v16
}
";
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 -1
    v2 = iconst.i32 7
    v3 = icmp.i32 ne v0, v1
    v4 = iconst.i1 1
    v5 = iconst.i1 1
    v6 = icmp.i32 ule v0, v2
    v7 = zext.i32 v3
    v8 = zext.i32 v4
    v9 = zext.i32 v5
    v10 = zext.i32 v6
    v11 = iadd.i32 v7, v8
    v12 = iadd.i32 v9, v10
    v13 = iadd.i32 v11, v12
    return v13
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `x - 1 != -1` is `x != 0` (with `nsw`: poison where it wraps, which the
/// result refines) and `3 == 5 + x` is `x == -2`; an ordering comparison
/// stays, since it does not survive wrapping, and so does `x + 1 == 3`
/// where the program uses the sum again: the rewrite would keep both `x`
/// and the sum live.
#[test]
fn equality_moves_a_constant_across_an_addition() {
    let input = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = isub.i32 nsw v0, v1
    v3 = iconst.i32 -1
    v4 = icmp.i32 ne v2, v3
    v5 = iconst.i32 5
    v6 = iadd.i32 v5, v0
    v7 = iconst.i32 3
    v8 = icmp.i32 eq v7, v6
    v9 = isub.i32 nsw v0, v1
    v10 = icmp.i32 slt v9, v3
    v11 = iadd.i32 nsw v0, v1
    v12 = icmp.i32 eq v11, v7
    v13 = zext.i32 v4
    v14 = zext.i32 v8
    v15 = zext.i32 v10
    v16 = zext.i32 v12
    v17 = iadd.i32 v13, v14
    v18 = iadd.i32 v15, v16
    v19 = iadd.i32 v17, v18
    v20 = iadd.i32 v19, v11
    return v20
}
";
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 -2
    v3 = iconst.i32 1
    v4 = iconst.i32 -1
    v5 = icmp.i32 ne v0, v1
    v6 = iconst.i32 3
    v7 = icmp.i32 eq v0, v2
    v8 = isub.i32 nsw v0, v3
    v9 = icmp.i32 slt v8, v4
    v10 = iadd.i32 nsw v0, v3
    v11 = icmp.i32 eq v10, v6
    v12 = zext.i32 v5
    v13 = zext.i32 v7
    v14 = zext.i32 v9
    v15 = zext.i32 v11
    v16 = iadd.i32 v12, v13
    v17 = iadd.i32 v14, v15
    v18 = iadd.i32 v16, v17
    v19 = iadd.i32 v18, v10
    return v19
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `x >u 0`, `x <u 0`, `x <= INT_MAX`, `x >= INT_MAX`, and `x >u 1`, which is
/// no end of the range.
#[test]
fn a_bound_at_the_end_of_the_range_is_decided_or_an_equality() {
    let input = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = icmp.i32 ugt v0, v1
    v3 = icmp.i32 ult v0, v1
    v4 = iconst.i32 2147483647
    v5 = icmp.i32 sle v0, v4
    v6 = icmp.i32 sge v0, v4
    v7 = iconst.i32 1
    v8 = icmp.i32 ugt v0, v7
    v9 = zext.i32 v2
    v10 = zext.i32 v3
    v11 = zext.i32 v5
    v12 = zext.i32 v6
    v13 = zext.i32 v8
    v14 = iadd.i32 v9, v10
    v15 = iadd.i32 v11, v12
    v16 = iadd.i32 v14, v15
    v17 = iadd.i32 v16, v13
    return v17
}
";
    let expected = "\
function @f(i32) -> i32 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 2147483647
    v3 = icmp.i32 ne v0, v1
    v4 = iconst.i1 0
    v5 = iconst.i1 1
    v6 = icmp.i32 eq v0, v2
    v7 = iconst.i32 1
    v8 = icmp.i32 ugt v0, v7
    v9 = zext.i32 v3
    v10 = zext.i32 v4
    v11 = zext.i32 v5
    v12 = zext.i32 v6
    v13 = zext.i32 v8
    v14 = iadd.i32 v9, v10
    v15 = iadd.i32 v11, v12
    v16 = iadd.i32 v14, v15
    v17 = iadd.i32 v16, v13
    return v17
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// `x != 0 && x <=u 9` still bounds one interval, 1 to 9.
#[test]
fn a_range_check_forms_from_an_inequality_at_the_end() {
    let input = "\
function @f(i32) -> i1 external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = iconst.i32 9
    v3 = iconst.i1 0
    v4 = icmp.i32 ne v0, v1
    v5 = icmp.i32 ule v0, v2
    v6 = select.i1 v4, v5, v3
    return v6
}
";
    let expected = "\
function @f(i32) -> i1 external {
block0(v0: i32):
    v1 = iconst.i32 1
    v2 = iconst.i32 8
    v3 = isub.i32 v0, v1
    v4 = icmp.i32 ule v3, v2
    return v4
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// Against +0 and -0, with `fabs` on either side: `olt` is false and `uge`
/// true; `ole` and `oge` depend on the operand (zero, a NaN).
#[test]
fn the_absolute_value_is_never_less_than_zero() {
    let input = "\
function @f(f64) -> i32 external {
block0(v0: f64):
    v1 = call @fabs(v0)
    v2 = fconst.f64 0x0000000000000000
    v3 = fcmp.f64 olt v1, v2
    v4 = fconst.f64 0x8000000000000000
    v5 = fcmp.f64 uge v1, v4
    v6 = fcmp.f64 ogt v2, v1
    v7 = fcmp.f64 ole v1, v2
    v8 = fcmp.f64 oge v1, v2
    v9 = zext.i32 v3
    v10 = zext.i32 v5
    v11 = zext.i32 v6
    v12 = zext.i32 v7
    v13 = zext.i32 v8
    v14 = iadd.i32 v9, v10
    v15 = iadd.i32 v11, v12
    v16 = iadd.i32 v14, v15
    v17 = iadd.i32 v16, v13
    return v17
}

function @fabs(f64) -> f64 external
";
    let expected = "\
function @f(f64) -> i32 external {
block0(v0: f64):
    v1 = call @fabs(v0)
    v2 = fconst.f64 0x0000000000000000
    v3 = iconst.i1 0
    v4 = iconst.i1 1
    v5 = iconst.i1 0
    v6 = fcmp.f64 ole v1, v2
    v7 = fcmp.f64 oge v1, v2
    v8 = zext.i32 v3
    v9 = zext.i32 v4
    v10 = zext.i32 v5
    v11 = zext.i32 v6
    v12 = zext.i32 v7
    v13 = iadd.i32 v8, v9
    v14 = iadd.i32 v10, v11
    v15 = iadd.i32 v13, v14
    v16 = iadd.i32 v15, v12
    return v16
}

function @fabs(f64) -> f64 external
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// A `fabs` the module defines computes whatever its body says.
#[test]
fn a_program_defined_fabs_is_an_ordinary_function() {
    let input = "\
function @f(f64) -> i1 external {
block0(v0: f64):
    v1 = call @fabs(v0)
    v2 = fconst.f64 0x0000000000000000
    v3 = fcmp.f64 olt v1, v2
    return v3
}

function @fabs(f64) -> f64 external {
block0(v0: f64):
    v1 = fneg.f64 v0
    return v1
}
";
    let expected = "\
function @f(f64) -> i1 external {
block0(v0: f64):
    v1 = call @fabs(v0)
    v2 = fconst.f64 0x0000000000000000
    v3 = fcmp.f64 olt v1, v2
    return v3
}

function @fabs(f64) -> f64 external {
block0(v0: f64):
    v1 = fneg.f64 v0
    return v1
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// Ordered conditions are false and unordered ones true for a NaN constant,
/// whatever the other operand; two ordinary constants compare exactly, -0
/// equal to +0.
#[test]
fn a_comparison_with_a_nan_constant_is_decided() {
    let input = "\
function @f(f64) -> i32 external {
block0(v0: f64):
    v1 = fconst.f64 0x7FF8000000000000
    v2 = fcmp.f64 oeq v1, v0
    v3 = fcmp.f64 une v0, v1
    v4 = fcmp.f64 oge v0, v1
    v5 = fcmp.f64 uno v1, v1
    v6 = fconst.f64 0x3FF0000000000000
    v7 = fconst.f64 0x8000000000000000
    v8 = fconst.f64 0x0000000000000000
    v9 = fcmp.f64 olt v7, v6
    v10 = fcmp.f64 oeq v7, v8
    v11 = zext.i32 v2
    v12 = zext.i32 v3
    v13 = zext.i32 v4
    v14 = zext.i32 v5
    v15 = zext.i32 v9
    v16 = zext.i32 v10
    v17 = iadd.i32 v11, v12
    v18 = iadd.i32 v13, v14
    v19 = iadd.i32 v15, v16
    v20 = iadd.i32 v17, v18
    v21 = iadd.i32 v20, v19
    return v21
}
";
    let expected = "\
function @f(f64) -> i32 external {
block0(v0: f64):
    v1 = iconst.i1 0
    v2 = iconst.i1 1
    v3 = iconst.i1 0
    v4 = iconst.i1 1
    v5 = iconst.i1 1
    v6 = iconst.i1 1
    v7 = zext.i32 v1
    v8 = zext.i32 v2
    v9 = zext.i32 v3
    v10 = zext.i32 v4
    v11 = zext.i32 v5
    v12 = zext.i32 v6
    v13 = iadd.i32 v7, v8
    v14 = iadd.i32 v9, v10
    v15 = iadd.i32 v11, v12
    v16 = iadd.i32 v13, v14
    v17 = iadd.i32 v16, v15
    return v17
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// GCC's `20041114-1.c`: `v <= 0 || (unsigned long) (unsigned) (v - 1) <
/// UINT_MAX` is true.
#[test]
fn a_guarded_decrement_below_the_unsigned_maximum_folds_away() {
    let input = "\
function @foo(i32 noundef) external {
block0(v0: i32):
    v1 = iconst.i32 0
    v2 = icmp.i32 sle v0, v1
    brif v2, block3, block1
block1:
    v3 = iconst.i32 1
    v4 = isub.i32 nsw v0, v3
    v5 = zext.i64 v4
    v6 = iconst.i64 4294967295
    v7 = icmp.i64 ult v5, v6
    brif v7, block3, block2
block2:
    call @link_failure()
    jump block3
block3:
    return
}

function @link_failure() external
";
    let expected = "\
function @foo(i32 noundef) external {
block0(v0: i32):
    return
}

function @link_failure() external
";
    assert_pipeline(input, expected);
}

/// GCC's `ieee/compare-fp-3.c`: `isunordered (x, y) || x >= y || x < y` is
/// true.
#[test]
fn three_way_floating_disjunction_is_true() {
    let input = "\
function @test5(f32 noundef, f32 noundef) external {
block0(v0: f32, v1: f32):
    v2 = fcmp.f32 uno v0, v1
    brif v2, block4, block1
block1:
    v3 = fcmp.f32 oge v0, v1
    brif v3, block4, block2
block2:
    v4 = fcmp.f32 olt v0, v1
    brif v4, block4, block3
block3:
    call @link_error1()
    jump block4
block4:
    return
}

function @link_error1() external
";
    let expected = "\
function @test5(f32 noundef, f32 noundef) external {
block0(v0: f32, v1: f32):
    return
}

function @link_error1() external
";
    assert_pipeline(input, expected);
}

/// A module that keeps the floating exceptions keeps every floating
/// comparison where the program evaluates it: no pair combines, none is
/// decided, and none is speculated. The integer rules still apply.
#[test]
fn floating_rules_do_not_apply_where_the_exceptions_are_kept() {
    let input = "\
function @f(f64, f64, i32, i32) -> i32 external {
block0(v0: f64, v1: f64, v2: i32, v3: i32):
    v4 = iconst.i1 0
    v5 = fconst.f64 0x7FF8000000000000
    v6 = fcmp.f64 olt v0, v1
    v7 = fcmp.f64 ogt v0, v1
    v8 = and.i1 v6, v7
    v9 = fcmp.f64 oeq v0, v5
    v10 = or.i1 v8, v9
    v11 = icmp.i32 slt v2, v3
    v12 = icmp.i32 sgt v2, v3
    v13 = and.i1 v11, v12
    v14 = or.i1 v10, v13
    brif v14, block1, block2(v4)
block1:
    v15 = fcmp.f64 une v0, v1
    jump block2(v15)
block2(v16: i1):
    v17 = zext.i32 v16
    return v17
}
";
    let expected = "\
function @f(f64, f64, i32, i32) -> i32 external {
block0(v0: f64, v1: f64, v2: i32, v3: i32):
    v4 = iconst.i1 0
    v5 = fconst.f64 0x7FF8000000000000
    v6 = fcmp.f64 olt v0, v1
    v7 = fcmp.f64 ogt v0, v1
    v8 = and.i1 v6, v7
    v9 = fcmp.f64 oeq v0, v5
    v10 = or.i1 v8, v9
    brif v10, block1, block2(v4)
block1:
    v11 = fcmp.f64 une v0, v1
    jump block2(v11)
block2(v12: i1):
    v13 = zext.i32 v12
    return v13
}
";
    // `-fsignaling-nans`, and `#pragma STDC FENV_ACCESS ON` or
    // `-ftrapping-math`.
    for signaling in [true, false] {
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse(&arena, input);
        module.set_signaling_nans(signaling);
        module.set_floating_environment_access(!signaling);
        assert!(module.floating_environment_access());
        let options = only(&[Pass::Combine, Pass::Fold, Pass::SimplifyCfg, Pass::Dce]);
        _ = optimize(&mut module, &options, &scratch);
        assert_verifies(&module, "the output");
        pretty_assertions::assert_eq!(module.to_string(), expected);
    }
}

/// Where the floating environment is observable, the whole pipeline leaves
/// each floating operation where and as often as the program runs it: an
/// unused division still raises its flags (`dce`), two equal sums may round
/// differently around a change of rounding mode (`gvn`), an operation in a
/// loop that may not run is not hoisted (`licm`), and a skipped comparison
/// is not evaluated (`simplify-cfg`). The same module without the
/// environment loses all four.
#[test]
fn an_observable_floating_environment_pins_floating_operations() {
    let input = "function @fesetround(i32) -> i32 external

function @f(f64, f64, i32) -> f64 external {
block0(v0: f64, v1: f64, v2: i32):
    v3 = fdiv.f64 v0, v1
    v4 = fadd.f64 v0, v1
    v5 = call @fesetround(v2)
    v6 = fadd.f64 v0, v1
    v7 = fsub.f64 v4, v6
    v8 = iconst.i32 0
    jump block1(v8, v7)
block1(v9: i32, v10: f64):
    v11 = icmp.i32 slt v9, v2
    brif v11, block2, block3
block2:
    v12 = fmul.f64 v0, v1
    v13 = fadd.f64 v10, v12
    v14 = iconst.i32 1
    v15 = iadd.i32 v9, v14
    jump block1(v15, v13)
block3:
    v16 = iconst.i1 0
    v17 = icmp.i32 ne v2, v8
    brif v17, block4, block5(v16)
block4:
    v18 = fcmp.f64 olt v0, v1
    jump block5(v18)
block5(v19: i1):
    v20 = uitofp.f64 v19
    v21 = fadd.f64 v10, v20
    return v21
}
";
    let run = |access: bool| {
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse(&arena, input);
        module.set_floating_environment_access(access);
        let options = OptimizerOptions {
            verify_each: true,
            ..OptimizerOptions::default()
        };
        _ = optimize(&mut module, &options, &scratch);
        assert_verifies(&module, "the output");
        module.to_string()
    };
    let count = |text: &str, opcode: &str| text.matches(opcode).count();
    let kept = run(true);
    assert_eq!(count(&kept, "fdiv.f64"), 1, "{kept}");
    assert_eq!(count(&kept, "fadd.f64 v0, v1"), 2, "{kept}");
    assert_eq!(count(&kept, "select"), 0, "{kept}");
    let (header, rest) = kept.split_once("block1(").expect("the loop is kept");
    assert_eq!(count(header, "fmul.f64"), 0, "{kept}");
    assert_eq!(count(rest, "fmul.f64"), 1, "{kept}");
    let free = run(false);
    assert_eq!(count(&free, "fdiv.f64"), 0, "{free}");
    assert_eq!(count(&free, "fadd.f64 v0, v1"), 1, "{free}");
    let (header, _) = free.split_once("block1(").expect("the loop is kept");
    assert_eq!(count(header, "fmul.f64"), 1, "{free}");
    assert_eq!(count(&free, "select"), 1, "{free}");
}

/// `x < y || x == y` is one signaling `ole`, since both comparisons ran and
/// one signaled; `!(x < y)` is a signaling `uge`, the same comparison.
#[test]
fn merged_and_inverted_comparisons_keep_the_signaling_flag() {
    let input = "\
function @f(f64, f64) -> i1 external {
block0(v0: f64, v1: f64):
    v2 = fcmp.f64 signaling olt v0, v1
    v3 = fcmp.f64 oeq v0, v1
    v4 = or.i1 v2, v3
    return v4
}
";
    let expected = "\
function @f(f64, f64) -> i1 external {
block0(v0: f64, v1: f64):
    v2 = fcmp.f64 signaling ole v0, v1
    return v2
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
    let quiet = input.replace("signaling ", "");
    assert_passes(
        &[Pass::Combine, Pass::Dce],
        &quiet,
        &expected.replace("signaling ", ""),
    );
    let input = "\
function @f(f64, f64) -> i1 external {
block0(v0: f64, v1: f64):
    v2 = fcmp.f64 signaling olt v0, v1
    v3 = iconst.i1 1
    v4 = xor.i1 v2, v3
    return v4
}
";
    let expected = "\
function @f(f64, f64) -> i1 external {
block0(v0: f64, v1: f64):
    v2 = fcmp.f64 signaling uge v0, v1
    return v2
}
";
    assert_passes(&[Pass::Combine, Pass::Dce], input, expected);
}

/// Nothing lies beyond an infinity: `x > +Inf` and `-Inf > x` are false and
/// `!(x > +Inf)` true for every `x`, a NaN included, and `x <= +Inf` is
/// `ord x, x`, `!(x <= +Inf)` `uno x, x`. A quiet comparison folds to its
/// constant; a signaling one keeps running, and raising "invalid" for a
/// NaN, unless `-fno-trapping-math` gives up traps, as GCC's
/// `ieee/fp-cmp-7` asks. The rewrites to a comparison of `x` with itself
/// keep the flag, since they raise for the same operands.
#[test]
fn nothing_lies_beyond_an_infinity() {
    let input = "\
function @f(f64, f32) -> i32 external {
block0(v0: f64, v1: f32):
    v2 = fconst.f64 0x7FF0000000000000
    v3 = fconst.f32 0xFF800000
    v4 = fcmp.f64 FLAG ogt v0, v2
    v5 = fcmp.f32 FLAG ogt v3, v1
    v6 = fcmp.f64 FLAG ule v0, v2
    v7 = fcmp.f64 FLAG ole v0, v2
    v8 = fcmp.f32 FLAG ult v1, v3
    v9 = fcmp.f64 FLAG oeq v0, v2
    v10 = zext.i32 v4
    v11 = zext.i32 v5
    v12 = zext.i32 v6
    v13 = zext.i32 v7
    v14 = zext.i32 v8
    v15 = zext.i32 v9
    v16 = iadd.i32 v10, v11
    v17 = iadd.i32 v12, v13
    v18 = iadd.i32 v14, v15
    v19 = iadd.i32 v16, v17
    v20 = iadd.i32 v19, v18
    return v20
}
";
    let folded = "\
function @f(f64, f32) -> i32 external {
block0(v0: f64, v1: f32):
    v2 = fconst.f64 0x7FF0000000000000
    v3 = fconst.f32 0xFF800000
    v4 = iconst.i1 0
    v5 = iconst.i1 0
    v6 = iconst.i1 1
    v7 = fcmp.f64 FLAG ord v0, v0
    v8 = fcmp.f32 FLAG uno v1, v1
    v9 = fcmp.f64 FLAG oeq v0, v2
    v10 = zext.i32 v4
    v11 = zext.i32 v5
    v12 = zext.i32 v6
    v13 = zext.i32 v7
    v14 = zext.i32 v8
    v15 = zext.i32 v9
    v16 = iadd.i32 v10, v11
    v17 = iadd.i32 v12, v13
    v18 = iadd.i32 v14, v15
    v19 = iadd.i32 v16, v17
    v20 = iadd.i32 v19, v18
    return v20
}
";
    let run = |flag: &str, no_trapping: bool| {
        let arena = Bump::new();
        let scratch = Bump::new();
        let mut module = parse(&arena, &input.replace("FLAG ", flag));
        module.set_fast_math(crate::configuration::FastMathFlags {
            no_trapping,
            ..crate::configuration::FastMathFlags::NONE
        });
        _ = optimize(&mut module, &only(&[Pass::Combine]), &scratch);
        assert_verifies(&module, "the output");
        module.to_string()
    };
    for no_trapping in [false, true] {
        pretty_assertions::assert_eq!(run("", no_trapping), folded.replace("FLAG ", ""));
    }
    pretty_assertions::assert_eq!(
        run("signaling ", true),
        folded.replace("FLAG ", "signaling ")
    );
    // With traps kept, the signaling comparisons that a constant would
    // replace stay; the rewrites to `ord` and `uno` still apply.
    let kept = run("signaling ", false);
    for line in [
        "v4 = fcmp.f64 signaling ogt v0, v2",
        "v5 = fcmp.f32 signaling ogt v3, v1",
        "v6 = fcmp.f64 signaling ule v0, v2",
        "v7 = fcmp.f64 signaling ord v0, v0",
        "v8 = fcmp.f32 signaling uno v1, v1",
    ] {
        assert!(kept.contains(line), "{line}\n{kept}");
    }
}
