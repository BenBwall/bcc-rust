//! Decimal floating values (`_Decimal32`, `_Decimal64`, `_Decimal128`)
//! computed in software, bit for bit as libgcc's BID routines (`__bid_adddd3`
//! and its kin) compute them on x86-64 in the default rounding mode.
//!
//! A value is a sign, an integer coefficient of at most `p` decimal digits
//! (7, 16 or 34) and a power of ten, in the binary integer decimal (BID)
//! encoding GCC uses on x86-64. One number has several representations, its
//! cohort: `1.0` is `10 × 10^-1` and `1.00` is `100 × 10^-2`, and each
//! operation defines which one its result takes, so the exponent is part of
//! the value here.
//!
//! Every operation takes its operands apart ([`Class`]), computes the exact
//! result as an integer coefficient with the operation's preferred exponent
//! and rounds once, by default to nearest with ties to even
//! ([`Decimal::round`]). For
//! `1.0 / 3`, division scales the dividend to `10 × 10^17`, the quotient
//! `333333333333333333` has 18 digits and a remainder, and rounding keeps
//! 16: `3333333333333333 × 10^-16`. Semantic analysis folds constants with
//! these operations, and the interpreter runs libgcc's routines through
//! them, so both agree with programs that call libgcc. Each operation also
//! has an `_in` form that rounds in an [`Environment`]'s direction and
//! raises its exception flags there, as libgcc's routines do under
//! `__dfp_set_round` (`environment.rs`).
//!
//! Read [`DecimalFormat`] and [`Decimal`], then [`Class`] and
//! [`Decimal::round`] in `encoding.rs`.
//!
//! Files by role:
//! - Rounding directions and exception flags: `environment.rs`.
//! - Encoding fields, classes and rounding: `encoding.rs`.
//! - Exact integers of a fixed capacity: `natural.rs`.
//! - Arithmetic and comparison: `operations.rs`.
//! - Conversions to and from integers, the other decimal formats and the binary
//!   formats: `conversion.rs`.
//! - Fixtures pinned from libgcc, and the comparison with the host's libgcc
//!   through `libgcc_harness.c`: `tests.rs`.
//!
//! Where libgcc departs from IEEE 754 or leaves a choice open, these
//! routines follow libgcc: `_Decimal32` arithmetic is computed in
//! `_Decimal64`, NaN payloads move between formats by their bits, and the
//! `libgcc_*` methods give what its comparison and integer routines return.
//!
//! C23: decimal floating types, §6.2.5 paragraphs 13-14; their constants,
//! §6.4.4.3; their characteristics, §5.2.5.3.4; conversions, §6.3.1.4,
//! §6.3.1.5 and §6.3.1.8. They extend C99 §6.2.5 paragraph 10, p. 34;
//! PDF p. 46. IEEE 754-2008: §3.5 (decimal interchange formats).

// Exact arithmetic
mod natural;

// Encoding and operations
mod encoding;
mod environment;
mod operations;

// Conversion between formats
mod conversion;

#[cfg(test)]
mod tests;

pub(crate) use conversion::{
    BinaryFormat,
    Cohort,
};
pub(crate) use encoding::Class;
pub(crate) use environment::{
    Environment,
    Flags,
    Rounding,
};
use natural::Short;

/// A decimal floating format.
/// C23: §6.2.5 paragraph 13, p. 39; PDF p. 52.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum DecimalFormat {
    /// `_Decimal32`: 7 digits, exponents -101 to 90 of an integer
    /// coefficient.
    Decimal32,
    /// `_Decimal64`: 16 digits, exponents -398 to 369.
    Decimal64,
    /// `_Decimal128`: 34 digits, exponents -6176 to 6111.
    Decimal128,
}

impl DecimalFormat {
    /// The type's keyword.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Decimal32 => "_Decimal32",
            | Self::Decimal64 => "_Decimal64",
            | Self::Decimal128 => "_Decimal128",
        }
    }
}

/// A decimal floating value: its BID encoding in the low bits of `bits`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Decimal {
    pub(crate) bits:   u128,
    pub(crate) format: DecimalFormat,
}

/// A decimal floating constant's value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Parsed {
    pub(crate) value:   Decimal,
    /// Whether the spelling has a nonzero digit: a zero `value` has then
    /// underflowed.
    pub(crate) nonzero: bool,
}

/// Reads a decimal floating constant without its suffix: digits with an
/// optional point and an optional `e` or `E` exponent. The coefficient is
/// the digits as written, so `1.50` is `150 × 10^-2`, rounded to nearest
/// even when there are more than the format holds. `None` when the text is
/// not such a constant (a hexadecimal one has no decimal suffix).
///
/// C23: §6.4.4.3 paragraphs 1 and 5-7, pp. 60-62; PDF pp. 73-75.
pub(crate) fn parse(text: &str, format: DecimalFormat) -> Option<Parsed> {
    let (digits, power) = match text.find(['e', 'E']) {
        | Some(index) => (&text[..index], exponent(&text[index + 1..])?),
        | None => (text, 0),
    };
    // Digits past `p + 3` only say whether the value lies above the kept
    // ones, which is all rounding to `p` digits reads.
    let kept = format.precision() + 3;
    let (mut coefficient, mut significant, mut scale) = (0u128, 0u32, 0i64);
    let (mut inexact, mut fraction, mut any) = (false, false, false);
    for byte in digits.bytes() {
        match byte {
            | b'.' if !fraction => fraction = true,
            | b'0'..=b'9' => {
                any = true;
                let digit = u128::from(byte - b'0');
                if significant < kept {
                    coefficient = coefficient * 10 + digit;
                    significant += u32::from(coefficient != 0);
                    scale -= i64::from(fraction);
                } else {
                    inexact |= digit != 0;
                    scale += i64::from(!fraction);
                }
            },
            | _ => return None,
        }
    }
    any.then(|| Parsed {
        value:   Decimal::round(
            format,
            false,
            Short::new(coefficient),
            scale.saturating_add(power),
            inexact,
            &mut Environment::default(),
        ),
        nonzero: coefficient != 0,
    })
}

/// A signed decimal exponent, saturated far outside every format's range.
fn exponent(text: &str) -> Option<i64> {
    const LIMIT: i64 = 1 << 40;
    let (negative, digits) = match text.as_bytes().first()? {
        | b'-' => (true, &text[1..]),
        | b'+' => (false, &text[1..]),
        | _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let magnitude = digits.bytes().fold(0i64, |value, byte| {
        (value * 10 + i64::from(byte - b'0')).min(LIMIT)
    });
    Some(if negative { -magnitude } else { magnitude })
}

impl Decimal {
    /// The value with encoding `bits`, whose bits above the format's width
    /// are clear.
    pub(crate) const fn from_bits(bits: u128, format: DecimalFormat) -> Self {
        Self { bits, format }
    }

    pub(crate) fn is_infinite(self) -> bool {
        self.class() == Class::Infinite
    }
}

/// The value as its coefficient and exponent, `-150E-2`: one spelling per
/// representation, so the members of a cohort differ.
impl std::fmt::Display for Decimal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_negative() {
            f.write_str("-")?;
        }
        match self.class() {
            | Class::Finite {
                coefficient,
                exponent,
            } => write!(f, "{coefficient}E{exponent}"),
            | Class::Infinite => f.write_str("inf"),
            | Class::Nan {
                signaling: true, ..
            } => f.write_str("snan"),
            | Class::Nan { .. } => f.write_str("nan"),
        }
    }
}
