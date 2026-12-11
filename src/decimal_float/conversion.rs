//! Conversions: integers, the other decimal formats, and the binary
//! formats.
//!
//! A conversion to a decimal format builds the source's exact value as an
//! integer coefficient with a decimal exponent and rounds once
//! ([`Decimal::round`]); a binary value `m × 2^-k` is the integer `m × 5^k`
//! with exponent `-k`. A conversion to a binary format divides the exact
//! coefficient by a power of five into a quotient a few bits longer than
//! the format's precision, with the remainder as a sticky bit, and rounds
//! once to nearest even at the format's precision, or at a subnormal's.
//! Both directions are correctly rounded, as libgcc's BID routines are.
//!
//! C23: §6.3.1.4 (real floating and integer), §6.3.1.5 (real floating
//! types). IEEE 754-2008: §5.4.1 (convertFromInt), §5.4.2
//! (formatOf-convertFormat), §5.8 (conversions to integer).

use super::{
    Class,
    Decimal,
    DecimalFormat,
    natural::{
        Long,
        Short,
    },
};

/// A binary floating format a decimal value converts to or from, as its
/// encoding in the low bits of a `u128`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BinaryFormat {
    Binary16,
    /// bfloat16, the top half of a binary32 encoding, which only GCC's
    /// folding converts to (libgcc 13 has no `__bid_truncddbf`).
    BFloat16,
    Binary32,
    Binary64,
    /// The x87 80-bit extended format, whose integer bit is explicit.
    X87,
    Binary128,
}

/// Which representation of an exactly converted binary value is chosen.
/// Both hold the same number; they differ in the exponent, which later
/// operations carry on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cohort {
    /// libgcc's choice at run time (`__bid_extenddfdd` and its kin): an
    /// integer keeps exponent 0 and a fraction its shortest coefficient, so
    /// `1.0` is `1E0` and `0.5` is `5E-1`.
    Library,
    /// GCC's choice when it folds a conversion: its `decimal_from_binary`
    /// prints the binary value in scientific notation, with at least one
    /// digit after the point and at most 48 significant digits, and reads
    /// that spelling, so `1.0` is `10E-1` and `1e22` is `10E21`.
    Compiler,
}

/// A binary encoding taken apart.
enum Binary {
    /// `significand × 2^exponent`, zero included.
    Finite {
        significand: u128,
        exponent:    i32,
    },
    Infinite,
    /// A NaN, with the payload below its quiet bit.
    Nan(u128),
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "An exponent field is at most 15 bits, and a shift is below the width of the exact \
              intermediate."
)]
impl BinaryFormat {
    /// The significand's width in bits.
    const fn precision(self) -> u32 {
        match self {
            | Self::Binary16 => 11,
            | Self::BFloat16 => 8,
            | Self::Binary32 => 24,
            | Self::Binary64 => 53,
            | Self::X87 => 64,
            | Self::Binary128 => 113,
        }
    }

    const fn exponent_bits(self) -> u32 {
        match self {
            | Self::Binary16 => 5,
            | Self::BFloat16 | Self::Binary32 => 8,
            | Self::Binary64 => 11,
            | Self::X87 | Self::Binary128 => 15,
        }
    }

    /// The bits of the significand the encoding stores.
    const fn stored_bits(self) -> u32 {
        match self {
            | Self::X87 => 64,
            | _ => self.precision() - 1,
        }
    }

    const fn bias(self) -> i32 {
        (1 << (self.exponent_bits() - 1)) - 1
    }

    /// The exponent of a subnormal's least significant bit.
    const fn least_exponent(self) -> i32 {
        2 - self.bias() - self.precision() as i32
    }

    fn unpack(self, bits: u128) -> (bool, Binary) {
        let stored = self.stored_bits();
        let negative = bits >> (stored + self.exponent_bits()) & 1 == 1;
        let biased = (bits >> stored) as u32 & ((1 << self.exponent_bits()) - 1);
        let field = bits & ((1 << stored) - 1);
        // The x87 format's integer bit is not part of a NaN's or an
        // infinity's fraction.
        let fraction = field & ((1 << (self.precision() - 1)) - 1);
        let class = if biased == (1 << self.exponent_bits()) - 1 {
            if fraction == 0 {
                Binary::Infinite
            } else {
                Binary::Nan(fraction & ((1 << (self.precision() - 2)) - 1))
            }
        } else {
            Binary::Finite {
                significand: if self == Self::X87 || biased == 0 {
                    field
                } else {
                    field | 1 << stored
                },
                exponent:    biased.max(1) as i32 - self.bias() - (self.precision() as i32 - 1),
            }
        };
        (negative, class)
    }

    fn pack(self, negative: bool, biased: u32, field: u128) -> u128 {
        let stored = self.stored_bits();
        u128::from(negative) << (stored + self.exponent_bits())
            | u128::from(biased) << stored
            | field
    }

    fn infinity(self, negative: bool) -> u128 {
        let integer = if self == Self::X87 { 1 << 63 } else { 0 };
        self.pack(negative, (1 << self.exponent_bits()) - 1, integer)
    }

    /// The quiet NaN with `payload` below its quiet bit.
    fn quiet_nan(self, negative: bool, payload: u128) -> u128 {
        self.infinity(negative) | 1 << (self.precision() - 2) | payload
    }

    /// The width of a NaN's payload below its quiet bit.
    const fn payload_bits(self) -> u32 {
        self.precision() - 2
    }

    /// `magnitude × 2^exponent`, greater by less than one unit of
    /// `magnitude` when `inexact`, rounded once to nearest even.
    /// IEEE 754-2008: §4.3.1, §7.4-§7.5.
    fn round(self, negative: bool, mut magnitude: Long, exponent: i64, inexact: bool) -> u128 {
        if magnitude.is_zero() {
            return self.pack(negative, 0, 0);
        }
        let precision = self.precision();
        // The exponent of the result's least significant bit.
        let mut unit = (i64::from(magnitude.bits()) - i64::from(precision) + exponent)
            .max(i64::from(self.least_exponent()));
        let shift = unit - exponent;
        if shift > 0 {
            let Ok(shift) = u32::try_from(shift) else {
                return self.pack(negative, 0, 0);
            };
            let half = magnitude.bit(shift - 1);
            let rest = inexact || magnitude.any_below(shift - 1);
            _ = magnitude.shr(shift);
            if half && (rest || magnitude.is_odd()) {
                magnitude.add_small(1);
            }
        } else {
            debug_assert!(!inexact, "an inexact magnitude is longer than the format");
            magnitude.shl((-shift) as u32);
        }
        let mut significand = magnitude.low();
        if significand >> precision != 0 {
            significand >>= 1;
            unit += 1;
        }
        if significand >> (precision - 1) == 0 {
            // Subnormal, or zero after rounding.
            return self.pack(negative, 0, significand);
        }
        let biased = unit + i64::from(precision) - 1 + i64::from(self.bias());
        if biased >= (1 << self.exponent_bits()) - 1 {
            return self.infinity(negative);
        }
        let field = if self == Self::X87 {
            significand
        } else {
            significand & !(1 << (precision - 1))
        };
        self.pack(negative, biased as u32, field)
    }
}

impl Decimal {
    /// An integer's value, rounded when it has more than `p` digits.
    /// C23: §6.3.1.4 paragraph 3, p. 47; PDF p. 60.
    pub(crate) fn from_integer(format: DecimalFormat, negative: bool, magnitude: u128) -> Self {
        Self::round(format, negative, Short::new(magnitude), 0, false)
    }

    /// The value truncated toward zero as an integer of `bits` bits, in
    /// two's complement; `None` when it is a NaN, an infinity, or out of
    /// the type's range after truncation.
    /// C23: §6.3.1.4 paragraph 2, p. 47; PDF p. 60.
    pub(crate) fn to_integer(self, signed: bool, bits: u32) -> Option<u128> {
        let Class::Finite {
            coefficient,
            exponent,
        } = self.class()
        else {
            return None;
        };
        let magnitude = if coefficient == 0 {
            0
        } else if exponent >= 0 {
            10u128
                .checked_pow(exponent as u32)
                .and_then(|scale| coefficient.checked_mul(scale))?
        } else {
            10u128
                .checked_pow(exponent.unsigned_abs())
                .map_or(0, |scale| coefficient / scale)
        };
        let mask = u128::MAX >> (128 - bits);
        let limit = if signed { 1 << (bits - 1) } else { mask };
        if self.is_negative() {
            (magnitude == 0 || (signed && magnitude <= limit))
                .then(|| magnitude.wrapping_neg() & mask)
        } else {
            let fits = if signed {
                magnitude < limit
            } else {
                magnitude <= limit
            };
            fits.then_some(magnitude)
        }
    }

    /// What GCC folds a constant's conversion to a `bits`-bit integer to:
    /// the value truncated toward zero, saturated to the integer's range,
    /// and 0 for a NaN (`fold_convert_const_int_from_real`), where the
    /// behavior is undefined (C23 §6.3.1.4 paragraph 2, p. 47; PDF p. 60).
    /// Also whether the value was out of range.
    pub(crate) fn saturated_integer(self, signed: bool, bits: u32) -> (u128, bool) {
        if let Some(value) = self.to_integer(signed, bits) {
            return (value, false);
        }
        let mask = u128::MAX >> (128 - bits);
        let value = match self.class() {
            | Class::Nan { .. } => 0,
            | _ if self.is_negative() && signed => 1 << (bits - 1),
            | _ if self.is_negative() => 0,
            | _ if signed => mask >> 1,
            | _ => mask,
        };
        (value, true)
    }

    /// What libgcc's `__bid_fix*` routines give: the value truncated
    /// toward zero, or for a NaN, an infinity or a value out of the
    /// integer's range the integer indefinite, `1 << (bits - 1)`, from the
    /// signed routines and 0 from the unsigned ones.
    pub(crate) fn libgcc_fix(self, signed: bool, bits: u32) -> u128 {
        self.to_integer(signed, bits)
            .unwrap_or(if signed { 1 << (bits - 1) } else { 0 })
    }

    /// What libgcc's `__bid_float*` routines give for a `bits`-bit integer
    /// `value`: its value rounded once, but for the most negative `int`,
    /// which `__bid_floatsisd` gives as `-NaN` and `__bid_floatsidd` as the
    /// encoding `0xffffffff80000000`, from negating it in `int`.
    pub(crate) fn libgcc_float(
        format: DecimalFormat,
        signed: bool,
        bits: u32,
        value: u128,
    ) -> Self {
        let negative = signed && value >> (bits - 1) & 1 == 1;
        if negative && bits == 32 && value == 1 << 31 {
            match format {
                | DecimalFormat::Decimal32 => return Self::from_bits(0xFC00_0000, format),
                | DecimalFormat::Decimal64 =>
                    return Self::from_bits(0xFFFF_FFFF_8000_0000, format),
                | DecimalFormat::Decimal128 => {},
            }
        }
        let magnitude = if negative {
            value.wrapping_neg() & (u128::MAX >> (128 - bits))
        } else {
            value
        };
        Self::from_integer(format, negative, magnitude)
    }

    /// The value in another decimal format: exactly, with its exponent,
    /// when that format holds it, else rounded. A NaN keeps its sign and
    /// the leading digits of its payload and is quieted.
    /// C23: §6.3.1.5 paragraphs 1-2, p. 48; PDF p. 61.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "libgcc keeps only the low 32 bits of a decimal64 payload for decimal32."
    )]
    pub(crate) fn convert(self, format: DecimalFormat) -> Self {
        let negative = self.is_negative();
        match self.class() {
            | Class::Finite {
                coefficient,
                exponent,
            } => Self::round(
                format,
                negative,
                Short::new(coefficient),
                i64::from(exponent),
                false,
            ),
            | Class::Infinite => Self::infinity(format, negative),
            // libgcc's decimal64 to decimal32 conversion reads the low 32
            // bits of the canonical payload only (`bid64_to_bid32.c`).
            | Class::Nan { payload, .. }
                if self.format == DecimalFormat::Decimal64
                    && format == DecimalFormat::Decimal32 =>
                Self::nan(
                    format,
                    negative,
                    false,
                    u128::from(payload as u32) / 10u128.pow(9),
                ),
            | Class::Nan { payload, .. } => {
                let (from, to) = (self.format.precision(), format.precision());
                let payload = if to >= from {
                    payload * 10u128.pow(to - from)
                } else {
                    payload / 10u128.pow(from - to)
                };
                Self::nan(format, negative, false, payload)
            },
        }
    }

    /// A binary value's nearest decimal value. `cohort` picks the exponent
    /// of an exact result.
    pub(crate) fn from_binary(
        format: DecimalFormat,
        binary: BinaryFormat,
        bits: u128,
        cohort: Cohort,
    ) -> Self {
        let (negative, class) = binary.unpack(bits);
        let (significand, exponent) = match class {
            | Binary::Finite {
                significand,
                exponent,
            } => (significand, exponent),
            | Binary::Infinite => return Self::infinity(format, negative),
            | Binary::Nan(payload) => {
                let payload = align_payload(payload, binary.payload_bits(), format.payload_bits());
                // A payload past the canonical ones reads as zero.
                let canonical = payload < format.coefficient_limit() / 10;
                return Self::nan(format, negative, false, if canonical { payload } else { 0 });
            },
        };
        if significand == 0 {
            return Self::finite(
                format,
                negative,
                0,
                match cohort {
                    | Cohort::Library => 0,
                    | Cohort::Compiler => -1,
                },
            );
        }
        // An odd significand: `m × 2^e` is the integer `m << e`, or the
        // integer `m × 5^-e` with decimal exponent `e`.
        let zeros = significand.trailing_zeros();
        let (significand, exponent) = (significand >> zeros, exponent + zeros as i32);
        let mut coefficient = Long::new(significand);
        let exponent = if exponent >= 0 {
            coefficient.shl(exponent as u32);
            0
        } else {
            coefficient.mul_pow5(exponent.unsigned_abs());
            i64::from(exponent)
        };
        match cohort {
            | Cohort::Library => Self::round(format, negative, coefficient, exponent, false),
            | Cohort::Compiler => Self::from_spelling(format, negative, coefficient, exponent),
        }
    }

    /// GCC's folded conversion of the exact value `coefficient ×
    /// 10^exponent`: the value at 48 significant digits, without trailing
    /// zeros beyond the second digit, rounded to the format.
    fn from_spelling(
        format: DecimalFormat,
        negative: bool,
        mut coefficient: Long,
        mut exponent: i64,
    ) -> Self {
        const DIGITS: u32 = 48;
        let digits = coefficient.digits();
        if digits > DIGITS {
            let drop = digits - DIGITS;
            let inexact = coefficient.div_pow10(drop - 1);
            let digit = coefficient.div_small(10);
            exponent += i64::from(drop);
            if digit > 5 || (digit == 5 && (inexact || coefficient.is_odd())) {
                coefficient.add_small(1);
            }
        }
        let mut digits = coefficient.digits();
        while digits > 2 {
            let mut shorter = coefficient;
            if shorter.div_small(10) != 0 {
                break;
            }
            coefficient = shorter;
            exponent += 1;
            digits -= 1;
        }
        if digits == 1 {
            coefficient.mul_small(10);
            exponent -= 1;
        }
        Self::round(format, negative, coefficient, exponent, false)
    }

    /// The nearest value of a binary format, as its encoding. An infinity
    /// converts to an infinity and a NaN to the format's quiet NaN with the
    /// same sign and the payload's bits ([`align_payload`]).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The divisor's width estimate is below 2^16 for every decimal exponent."
    )]
    pub(crate) fn to_binary(self, binary: BinaryFormat) -> u128 {
        let negative = self.is_negative();
        let (coefficient, exponent) = match self.raw_class() {
            | Class::Finite {
                coefficient,
                exponent,
            } if coefficient >= self.format.coefficient_limit() => {
                // libgcc's decimal32 and decimal64 conversions read a
                // non-canonical coefficient as zero, but test the exponent
                // for overflow first, as if it had the format's precision:
                // `float` and `_Float16` overflow from 10^(39-p), `double`
                // from 10^(309-p) (`bid32_to_binary32.c` and its kin).
                let threshold = match binary {
                    | BinaryFormat::Binary16 | BinaryFormat::BFloat16 | BinaryFormat::Binary32 =>
                        Some(39),
                    | BinaryFormat::Binary64 => Some(309),
                    | BinaryFormat::X87 | BinaryFormat::Binary128 => None,
                };
                let overflow = self.format != DecimalFormat::Decimal128
                    && threshold.is_some_and(|threshold| {
                        exponent >= threshold - self.format.precision() as i32
                    });
                return if overflow {
                    binary.infinity(negative)
                } else {
                    binary.pack(negative, 0, 0)
                };
            },
            | Class::Finite {
                coefficient,
                exponent,
            } => (coefficient, exponent),
            | Class::Infinite => return binary.infinity(negative),
            // A decimal32 payload converts as its bits give it, a
            // non-canonical one included; a decimal64 or decimal128 one
            // past the canonical payloads is zero.
            | Class::Nan { payload, .. } => {
                let canonical = self.format == DecimalFormat::Decimal32
                    || payload < self.format.coefficient_limit() / 10;
                return binary.quiet_nan(
                    negative,
                    align_payload(
                        if canonical { payload } else { 0 },
                        self.format.payload_bits(),
                        binary.payload_bits(),
                    ),
                );
            },
        };
        let mut magnitude = Long::new(coefficient);
        if exponent >= 0 {
            magnitude.mul_pow10(exponent as u32);
            return binary.round(negative, magnitude, 0, false);
        }
        // `c / 10^k` is `(c << t) / 5^k × 2^(-t - k)`; `t` leaves a quotient
        // of at least three bits more than the precision.
        let power = exponent.unsigned_abs();
        let divisor_bits = (u64::from(power) * 2_321_928_095 / 1_000_000_000) as u32 + 1;
        let shift = (divisor_bits + binary.precision() + 3).saturating_sub(magnitude.bits());
        magnitude.shl(shift);
        let inexact = magnitude.div_pow5(power);
        binary.round(
            negative,
            magnitude,
            -i64::from(shift) - i64::from(power),
            inexact,
        )
    }
}

/// A NaN's payload moved between formats as libgcc's conversions move it:
/// the field of `from` bits aligned to the top of the field of `to` bits,
/// its low bits dropped or zeros appended. A decimal payload converts by
/// its bits, not its value; a non-canonical one is zero.
fn align_payload(payload: u128, from: u32, to: u32) -> u128 {
    if to >= from {
        payload << (to - from)
    } else {
        payload >> (from - to)
    }
}
