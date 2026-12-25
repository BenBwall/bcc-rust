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

/// A finite value as `significand × 2^exponent`, or zero.
#[derive(Clone, Copy)]
struct Finite {
    negative:    bool,
    significand: u64,
    exponent:    i32,
}

/// The value of `value`, or `None` for an infinity or a NaN.
fn finite(value: LongDouble) -> Option<Finite> {
    let (negative, biased, significand) = value.x87_parts()?;
    if biased == 0x7FFF {
        return None;
    }
    // A denormal has the exponent of the smallest normal one.
    let exponent = i32::from(biased.max(1)) - 16383 - 63;
    Some(Finite {
        negative,
        significand,
        exponent,
    })
}

/// `value` converted toward zero to an integer type of `bits` bits, at most
/// 128, and `signed`: the outcome, and the value `APFloat` leaves, which an
/// invalid conversion saturates (0 for a NaN, else the bound toward the
/// value's sign).
pub(super) fn to_integer(value: LongDouble, bits: u32, signed: bool) -> (Converted, i128) {
    let saturated = |negative: bool| -> i128 {
        if negative {
            if signed {
                -(1_i128 << (bits - 1).min(127))
            } else {
                0
            }
        } else if signed {
            (1_i128 << (bits - 1).min(127)) - 1
        } else if bits >= 128 {
            -1
        } else {
            (1_i128 << bits) - 1
        }
    };
    let Some(Finite {
        negative,
        significand,
        exponent,
    }) = finite(value)
    else {
        let nan = value.is_nan();
        let negative = value.x87_parts().is_some_and(|(sign, ..)| sign);
        return (
            Converted::Invalid,
            if nan { 0 } else { saturated(negative) },
        );
    };
    if significand == 0 {
        return (Converted::Exact, 0);
    }
    // The integer part's magnitude, and whether a fraction is dropped.
    let (magnitude, fraction): (Option<u128>, bool) = if exponent >= 0 {
        let width = 64 - significand.leading_zeros();
        if width + exponent.cast_unsigned() > 128 {
            (None, false)
        } else {
            (Some(u128::from(significand) << exponent), false)
        }
    } else if exponent <= -64 {
        (Some(0), true)
    } else {
        let shift = exponent.unsigned_abs();
        (
            Some(u128::from(significand >> shift)),
            significand & ((1_u64 << shift) - 1) != 0,
        )
    };
    let fits = magnitude.and_then(|magnitude| {
        if negative {
            let limit = if signed { 1_u128 << (bits - 1) } else { 0 };
            (magnitude <= limit).then(|| magnitude.cast_signed().wrapping_neg())
        } else {
            let limit = if signed {
                (1_u128 << (bits - 1)) - 1
            } else if bits >= 128 {
                u128::MAX
            } else {
                (1_u128 << bits) - 1
            };
            (magnitude <= limit).then(|| magnitude.cast_signed())
        }
    });
    match fits {
        // A negative value whose integer part is zero converts to zero.
        | Some(value) if fraction => (Converted::Inexact, value),
        | Some(value) => (Converted::Exact, value),
        | None => (Converted::Invalid, saturated(negative)),
    }
}

/// Appends `value` as `APFloat::toString` writes it with `precision`
/// significant digits, a padding of 3 and trailing zeros dropped: `-0`,
/// `1.5`, `1.0E+10`, `+Inf`, `NaN`.
pub(super) fn append_text(
    out: &mut ArenaString<'_>,
    value: LongDouble,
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
        out.push_str(if value.x87_parts().is_some_and(|(sign, ..)| sign) {
            "-Inf"
        } else {
            "+Inf"
        });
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
    fn new(scratch: &'s Bump, value: u64) -> Self {
        let mut limbs = ArenaVec::new_in(scratch);
        limbs.push(value as u32);
        limbs.push((value >> 32) as u32);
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
