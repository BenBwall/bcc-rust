//! How Clang reads a floating constant it reports a conversion of: the
//! integer its conversion toward zero gives, with LLVM's status
//! (`APFloat::convertToInteger`), and the decimal text it prints
//! (`IEEEFloat::toString` with a precision and a padding of 3). Both work
//! on the constant's exact value, held as bcc's `long double`.
//! C99: §6.3.1.4p1, p. 43; PDF p. 55.

use crate::{
    float_parsing::LongDouble,
    util::bump::{
        ArenaString,
        ArenaVec,
        Bump,
    },
};

/// The outcome of converting a floating value to an integer type toward
/// zero (`APFloat::opStatus`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Converted {
    /// The value is an integer that fits.
    Exact,
    /// The value's integer part fits; its fraction is dropped.
    Inexact,
    /// The value is out of the type's range, or not a number.
    Invalid,
}

/// A floating constant: bcc's `long double` value, or a binary128 one
/// (`__float128`, and `long double` where it is binary128) by its bits.
#[derive(Clone, Copy, Debug)]
pub(super) enum FloatConstant {
    Standard(LongDouble),
    Binary128(u128),
}

impl FloatConstant {
    fn is_nan(self) -> bool {
        match self {
            | Self::Standard(value) => value.is_nan(),
            | Self::Binary128(bits) =>
                (bits >> 112) & 0x7FFF == 0x7FFF && bits & ((1 << 112) - 1) != 0,
        }
    }

    fn is_negative(self) -> bool {
        match self {
            | Self::Standard(value) => value.x87_parts().is_some_and(|(sign, ..)| sign),
            | Self::Binary128(bits) => bits >> 127 != 0,
        }
    }

    /// Whether the value is a zero of either sign.
    pub(super) fn is_zero(self) -> bool {
        finite(self).is_some_and(|value| value.significand == 0)
    }
}

/// A finite value as `significand × 2^exponent`, or zero.
#[derive(Clone, Copy)]
struct Finite {
    negative:    bool,
    significand: u128,
    exponent:    i32,
}

/// The value of `value`, or `None` for an infinity or a NaN.
fn finite(value: FloatConstant) -> Option<Finite> {
    match value {
        | FloatConstant::Standard(value) => {
            let (negative, biased, significand) = value.x87_parts()?;
            if biased == 0x7FFF {
                return None;
            }
            // A denormal has the exponent of the smallest normal one.
            let exponent = i32::from(biased.max(1)) - 16383 - 63;
            Some(Finite {
                negative,
                significand: u128::from(significand),
                exponent,
            })
        },
        | FloatConstant::Binary128(bits) => {
            let biased = ((bits >> 112) & 0x7FFF) as i32;
            if biased == 0x7FFF {
                return None;
            }
            let fraction = bits & ((1 << 112) - 1);
            let significand = if biased == 0 {
                fraction
            } else {
                fraction | (1 << 112)
            };
            Some(Finite {
                negative: bits >> 127 != 0,
                significand,
                exponent: biased.max(1) - 16383 - 112,
            })
        },
    }
}

/// `value` converted toward zero to an integer type of `bits` bits (any
/// width) and `signed`: the outcome, and the value `APFloat` leaves when it
/// fits an `i128` (an invalid conversion saturates: 0 for a NaN, else the
/// bound toward the value's sign). No step overflows at any width.
pub(super) fn to_integer(
    value: FloatConstant,
    bits: u32,
    signed: bool,
) -> (Converted, Option<i128>) {
    // The type's bounds as magnitudes, where they fit a `u128`.
    let positive_limit: Option<u128> = match (signed, bits) {
        | (_, 0) => Some(0),
        | (true, _) => 1_u128.checked_shl(bits - 1).map(|bound| bound - 1),
        | (false, 128) => Some(u128::MAX),
        | (false, _) => 1_u128.checked_shl(bits).map(|bound| bound - 1),
    };
    let negative_limit: Option<u128> = if signed {
        1_u128.checked_shl(bits.saturating_sub(1))
    } else {
        Some(0)
    };
    let as_value = |magnitude: u128, negative: bool| -> Option<i128> {
        let value = i128::try_from(magnitude).ok()?;
        Some(if negative { -value } else { value })
    };
    let saturated = |negative: bool| -> Option<i128> {
        if negative {
            negative_limit.and_then(|limit| {
                if limit == 1_u128 << 127 {
                    Some(i128::MIN)
                } else {
                    as_value(limit, true)
                }
            })
        } else {
            positive_limit.and_then(|limit| as_value(limit, false))
        }
    };
    let Some(Finite {
        negative,
        significand,
        exponent,
    }) = finite(value)
    else {
        let negative = value.is_negative();
        let left = if value.is_nan() {
            Some(0)
        } else {
            saturated(negative)
        };
        return (Converted::Invalid, left);
    };
    if significand == 0 {
        return (Converted::Exact, Some(0));
    }
    // The integer part's magnitude (`None` beyond a `u128`), its width in
    // bits, and whether a fraction is dropped.
    let width = 128 - significand.leading_zeros();
    let (magnitude, length, fraction): (Option<u128>, i64, bool) = if exponent >= 0 {
        let length = i64::from(width) + i64::from(exponent);
        let magnitude = (length <= 128).then(|| significand << exponent);
        (magnitude, length, false)
    } else if exponent <= -128 {
        (Some(0), 0, true)
    } else {
        let shift = exponent.unsigned_abs();
        let whole = significand >> shift;
        (
            Some(whole),
            i64::from(128 - whole.leading_zeros()),
            significand & ((1_u128 << shift) - 1) != 0,
        )
    };
    let fits = match magnitude {
        | Some(magnitude) if negative => match negative_limit {
            | Some(limit) => magnitude <= limit,
            // A bound beyond a `u128` holds every `u128` magnitude.
            | None => true,
        },
        | Some(magnitude) => positive_limit.is_none_or(|limit| magnitude <= limit),
        // Beyond a `u128`: compare widths; a negative power of two fills a
        // signed type exactly.
        | None => {
            let bits = i64::from(bits);
            if negative {
                signed && (length < bits || length == bits && significand.is_power_of_two())
            } else {
                length <= bits - i64::from(signed)
            }
        },
    };
    if !fits {
        return (Converted::Invalid, saturated(negative));
    }
    let left = magnitude.and_then(|magnitude| {
        if negative && magnitude == 1_u128 << 127 {
            Some(i128::MIN)
        } else {
            as_value(magnitude, negative)
        }
    });
    // A negative value whose integer part is zero converts to zero.
    let outcome = if fraction {
        Converted::Inexact
    } else {
        Converted::Exact
    };
    (outcome, left)
}

/// Appends `value` as `APFloat::toString` writes it with `precision`
/// significant digits, a padding of 3 and trailing zeros dropped: `-0`,
/// `1.5`, `1.0E+10`, `+Inf`, `NaN`.
pub(super) fn append_text(
    out: &mut ArenaString<'_>,
    value: FloatConstant,
    precision: u32,
    scratch: &Bump,
) {
    if value.is_nan() {
        out.push_str("NaN");
        return;
    }
    let Some(Finite {
        negative,
        significand,
        mut exponent,
    }) = finite(value)
    else {
        out.push_str(if value.is_negative() { "-Inf" } else { "+Inf" });
        return;
    };
    if negative {
        out.push('-');
    }
    if significand == 0 {
        out.push('0');
        return;
    }
    // Drop trailing binary zeros, then make the exponent decimal:
    // N × 2^-e = N × 5^e × 10^-e.
    let zeros = significand.trailing_zeros();
    exponent += zeros.cast_signed();
    let mut number = Big::new(scratch, significand >> zeros);
    let mut decimal = 0_i32;
    if exponent > 0 {
        number.shift_left(exponent.cast_unsigned());
    } else if exponent < 0 {
        let mut fives = exponent.unsigned_abs();
        decimal = exponent;
        while fives >= 13 {
            number.multiply(1_220_703_125);
            fives -= 13;
        }
        number.multiply(5_u32.pow(fives));
    }
    // `AdjustToPrecision` of the integer: drop whole decimal digits beyond
    // about what the precision needs, without rounding.
    let bits = number.active_bits();
    let required = (precision * 196).div_ceil(59);
    if bits > required {
        let tens = (bits - required) * 59 / 196;
        decimal += tens.cast_signed();
        let mut left = tens;
        while left >= 9 {
            _ = number.divide(1_000_000_000);
            left -= 9;
        }
        _ = number.divide(10_u32.pow(left));
    }
    // The digits, least significant first, trailing zeros dropped into
    // the exponent.
    let mut digits: ArenaVec<'_, u8> = ArenaVec::new_in(scratch);
    let mut trailing = true;
    while !number.is_zero() {
        let digit = number.divide(10);
        if trailing && digit == 0 {
            decimal += 1;
        } else {
            digits.push(u8::try_from(digit).unwrap_or(0));
            trailing = false;
        }
    }
    // `AdjustToPrecision` of the digits: round half up to `precision`.
    let precision = precision as usize;
    if digits.len() > precision {
        let count = digits.len();
        let mut first = count - precision;
        if digits[first - 1] < 5 {
            while first < count && digits[first] == 0 {
                first += 1;
            }
            decimal += small(first);
            digits.copy_within(first.., 0);
            digits.truncate(count - first);
        } else {
            let mut carried = true;
            while first < count {
                if digits[first] == 9 {
                    first += 1;
                } else {
                    digits[first] += 1;
                    carried = false;
                    break;
                }
            }
            decimal += small(first);
            if carried {
                digits.clear();
                digits.push(1);
            } else {
                digits.copy_within(first.., 0);
                digits.truncate(count - first);
            }
        }
    }
    let count = digits.len();
    let scientific = if decimal >= 0 {
        decimal.cast_unsigned() > 3 || count + decimal.cast_unsigned() as usize > precision
    } else {
        let most = decimal + small(count) - 1;
        most < 0 && most.unsigned_abs() > 3
    };
    let digit = |d: u8| char::from(b'0' + d);
    if scientific {
        let power = decimal + small(count) - 1;
        out.push(digit(digits[count - 1]));
        out.push('.');
        if count == 1 {
            out.push('0');
        } else {
            for index in (0..count - 1).rev() {
                out.push(digit(digits[index]));
            }
        }
        out.push('E');
        out.push(if power >= 0 { '+' } else { '-' });
        let mut text = [0_u8; 12];
        let mut length = 0;
        let mut rest = power.unsigned_abs();
        loop {
            text[length] = u8::try_from(rest % 10).unwrap_or(0);
            rest /= 10;
            length += 1;
            if rest == 0 {
                break;
            }
        }
        for index in (0..length).rev() {
            out.push(digit(text[index]));
        }
        return;
    }
    if decimal >= 0 {
        for index in (0..count).rev() {
            out.push(digit(digits[index]));
        }
        for _ in 0..decimal {
            out.push('0');
        }
        return;
    }
    let whole = decimal + small(count);
    let mut index = count;
    if whole > 0 {
        for _ in 0..whole {
            index -= 1;
            out.push(digit(digits[index]));
        }
        out.push('.');
    } else {
        out.push_str("0.");
        for _ in 0..whole.unsigned_abs() {
            out.push('0');
        }
    }
    while index > 0 {
        index -= 1;
        out.push(digit(digits[index]));
    }
}

/// A digit count or position as the exponent arithmetic's `i32`.
fn small(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// An unsigned integer of 32-bit limbs, least significant first.
struct Big<'s> {
    limbs: ArenaVec<'s, u32>,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "each limb keeps the low 32 bits of a wide step, and a value has few limbs"
)]
impl<'s> Big<'s> {
    fn new(scratch: &'s Bump, value: u128) -> Self {
        let mut limbs = ArenaVec::new_in(scratch);
        for shift in [0, 32, 64, 96] {
            limbs.push((value >> shift) as u32);
        }
        let mut big = Self { limbs };
        big.trim();
        big
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            _ = self.limbs.pop();
        }
    }

    fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    fn active_bits(&self) -> u32 {
        self.limbs.last().map_or(0, |&top| {
            (self.limbs.len() as u32 - 1) * 32 + (32 - top.leading_zeros())
        })
    }

    fn shift_left(&mut self, bits: u32) {
        let words = (bits / 32) as usize;
        let shift = bits % 32;
        if shift != 0 {
            let mut carry = 0_u32;
            for limb in &mut self.limbs {
                let wide = (u64::from(*limb) << shift) | u64::from(carry);
                *limb = wide as u32;
                carry = (wide >> 32) as u32;
            }
            if carry != 0 {
                self.limbs.push(carry);
            }
        }
        if words != 0 && !self.limbs.is_empty() {
            let old = self.limbs.len();
            self.limbs.resize(old + words, 0);
            self.limbs.copy_within(0..old, words);
            for limb in &mut self.limbs[..words] {
                *limb = 0;
            }
        }
    }

    fn multiply(&mut self, factor: u32) {
        let mut carry = 0_u64;
        for limb in &mut self.limbs {
            let wide = u64::from(*limb) * u64::from(factor) + carry;
            *limb = wide as u32;
            carry = wide >> 32;
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
    }

    /// Divides by `divisor`, returning the remainder.
    fn divide(&mut self, divisor: u32) -> u32 {
        let mut remainder = 0_u64;
        for limb in self.limbs.iter_mut().rev() {
            let wide = (remainder << 32) | u64::from(*limb);
            *limb = (wide / u64::from(divisor)) as u32;
            remainder = wide % u64::from(divisor);
        }
        self.trim();
        remainder as u32
    }
}
