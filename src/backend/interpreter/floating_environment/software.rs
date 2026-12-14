//! The conversions the kept environment computes in software: an integer
//! to `float`, `double` or x87 `long double`, rounded once in the program's
//! mode, with the flags IEC 60559 gives it, as the processor's `cvtsi2sd`
//! and libgcc's soft-float `__floattidf` and its relatives compute it on
//! x86-64; and the flags of a conversion to an integer, whose value
//! truncates in every mode.
//! C99: §6.3.1.4, pp. 43-44; PDF pp. 55-56; §F.4 paragraph 1, p. 447; PDF
//! p. 459; IEEE 754-2008 §4.3, §7.

use super::super::value::RuntimeValue;
use crate::{
    ir::Type,
    x87::X87,
};

/// The integer `magnitude`, negated for `negative`, rounded once to `to`
/// in the x86 rounding `mode`, with the flags raised: inexact when it
/// rounds, and overflow with it when it passes the format's largest value,
/// which gives an infinity or the largest finite value as the mode says.
/// `None` for a type other than `f32`, `f64` and `f80`.
pub(super) fn from_integer(
    mode: u8,
    negative: bool,
    magnitude: u128,
    to: Type,
) -> Option<(RuntimeValue, u8)> {
    let (precision, max_exponent) = match to {
        | Type::F32 => (24, 127),
        | Type::F64 => (53, 1023),
        | Type::F80 => (64, 16383),
        | _ => return None,
    };
    if magnitude == 0 {
        return Some((encode(to, false, None), 0));
    }
    let mut exponent = magnitude.ilog2();
    let (mut kept, inexact) = if exponent < precision {
        (magnitude, false)
    } else {
        let shift = exponent + 1 - precision;
        let kept = magnitude >> shift;
        let rest = magnitude & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        let up = match mode {
            | 0 => rest > half || (rest == half && kept & 1 != 0),
            | 1 => negative && rest != 0,
            | 2 => !negative && rest != 0,
            | _ => false,
        };
        (kept + u128::from(up), rest != 0)
    };
    if kept >> precision != 0 {
        kept >>= 1;
        exponent += 1;
    }
    let mut flags = if inexact { 32 } else { 0 };
    let value = if i32::try_from(exponent).is_ok_and(|exponent| exponent > max_exponent) {
        flags |= 8 | 32;
        // To nearest and away from the value's sign give an infinity;
        // toward zero and toward the sign give the largest finite value.
        let infinite = match mode {
            | 0 => true,
            | 1 => negative,
            | 2 => !negative,
            | _ => false,
        };
        if infinite {
            encode(to, negative, Some((u32::MAX, 0)))
        } else {
            encode(
                to,
                negative,
                Some((max_exponent.cast_unsigned(), (1 << precision) - 1)),
            )
        }
    } else {
        // `kept` is aligned so that its top bit is bit `precision - 1`
        // when the value had at least `precision` bits; shift a shorter
        // one up to the same alignment.
        let width = 128 - kept.leading_zeros();
        encode(to, negative, Some((exponent, kept << (precision - width))))
    };
    Some((value, flags))
}

/// The encoding of `±2^exponent × significand / 2^(precision - 1)` in
/// `to`, or of zero (`None`), or of an infinity (`exponent` `u32::MAX`).
fn encode(to: Type, negative: bool, value: Option<(u32, u128)>) -> RuntimeValue {
    let (precision, bias, exponent_bits) = match to {
        | Type::F32 => (24, 127, 8),
        | Type::F64 => (53, 1023, 11),
        | _ => (64, 16383, 15),
    };
    let (biased, fraction) = match value {
        | None => (0, 0),
        | Some((u32::MAX, _)) => ((1_u128 << exponent_bits) - 1, 0),
        | Some((exponent, significand)) => (u128::from(exponent) + bias, significand),
    };
    let sign = u128::from(negative);
    match to {
        | Type::F32 => {
            let encoded = sign << 31 | biased << 23 | (fraction & ((1 << (precision - 1)) - 1));
            RuntimeValue::F32(f32::from_bits(u32::try_from(encoded).unwrap_or(0)))
        },
        | Type::F64 => {
            let encoded = sign << 63 | biased << 52 | (fraction & ((1 << (precision - 1)) - 1));
            RuntimeValue::F64(f64::from_bits(u64::try_from(encoded).unwrap_or(0)))
        },
        | _ => {
            // The x87 format keeps its integer bit; an infinity's is set.
            let significand = if biased == (1 << exponent_bits) - 1 {
                1 << 63
            } else {
                fraction
            };
            RuntimeValue::F80(X87::from_bits((sign << 15 | biased) << 64 | significand))
        },
    }
}

/// The flags of converting `value` to an integer, which truncates toward
/// zero: "inexact" when it has a fraction, as `cvttsd2si` and `fisttp`
/// raise it, and "invalid" for a NaN or an infinity, whose conversion is
/// undefined (and poison in the IR).
pub(super) fn truncation_flags(value: RuntimeValue) -> u8 {
    match value {
        | RuntimeValue::F32(value) => float_flags(f64::from(value)),
        | RuntimeValue::F64(value) => float_flags(value),
        | RuntimeValue::F80(value) => {
            use crate::x87::{
                Class,
                Integral,
            };
            match value.class() {
                | Class::Zero => 0,
                | Class::Finite { .. } =>
                    if value.round_integral(Integral::Truncate) == value {
                        0
                    } else {
                        32
                    },
                | _ => 1,
            }
        },
        | _ => 0,
    }
}

/// [`truncation_flags`] of a `float` or `double` value.
fn float_flags(value: f64) -> u8 {
    if !value.is_finite() {
        1
    } else if value.trunc().to_bits() == value.to_bits() {
        0
    } else {
        32
    }
}
