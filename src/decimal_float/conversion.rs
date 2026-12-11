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
//! Both directions are correctly rounded, as libgcc's BID routines are, in
//! the rounding direction of the `_in` forms' [`Environment`], where they
//! also raise the exception flags.
//!
//! C23: §6.3.1.4 (real floating and integer), §6.3.1.5 (real floating
//! types). IEEE 754-2008: §5.4.1 (convertFromInt), §5.4.2
//! (formatOf-convertFormat), §5.8 (conversions to integer).

use super::{
    Class,
    Decimal,
    DecimalFormat,
    Environment,
    Flags,
    Rounding,
    environment::Discarded,
    natural::{
        Long,
        Short,
    },
};
use crate::half_precision::HalfFormat;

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
    Nan {
        payload:   u128,
        signaling: bool,
    },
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
                Binary::Nan {
                    payload:   fraction & ((1 << (self.precision() - 2)) - 1),
                    signaling: fraction >> (self.precision() - 2) == 0,
                }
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

    /// The greatest finite magnitude, with sign `negative`.
    fn greatest(self, negative: bool) -> u128 {
        let all = (1 << self.stored_bits()) - 1;
        self.pack(negative, (1 << self.exponent_bits()) - 2, all)
    }

    /// `magnitude × 2^exponent`, greater by less than one unit of
    /// `magnitude` when `inexact`, rounded once in `environment`'s
    /// direction, raising the flags rounding raises: inexact, overflow,
    /// and underflow for an inexact result that is tiny after rounding, as
    /// libgcc's `__bid64_to_binary32` and its kin decide it
    /// (`bid_binarydecimal.c`): a subnormal result, or one rounded up to
    /// the least normal magnitude that a bit more precision would have
    /// left below it, which libgcc judges from the discarded bits alone (in
    /// the nearest modes, below three quarters of a subnormal unit; rounding
    /// away from zero, below half of one).
    /// IEEE 754-2008: §4.3, §7.4-§7.6.
    fn round(
        self,
        negative: bool,
        mut magnitude: Long,
        exponent: i64,
        inexact: bool,
        environment: &mut Environment,
    ) -> u128 {
        if magnitude.is_zero() {
            return self.pack(negative, 0, 0);
        }
        let precision = self.precision();
        let mut discarded = Discarded::Zero;
        // Whether the discarded part is at least three quarters of a unit.
        let mut three_quarters = false;
        let mut incremented = false;
        // The exponent of the result's least significant bit.
        let mut unit = (i64::from(magnitude.bits()) - i64::from(precision) + exponent)
            .max(i64::from(self.least_exponent()));
        let shift = unit - exponent;
        if shift > 0 {
            let (half, rest) = match u32::try_from(shift) {
                | Ok(shift) => {
                    let half = magnitude.bit(shift - 1);
                    three_quarters = half && shift >= 2 && magnitude.bit(shift - 2);
                    let rest = inexact || magnitude.any_below(shift - 1);
                    _ = magnitude.shr(shift);
                    (half, rest)
                },
                | Err(_) => {
                    magnitude = Long::new(0);
                    (false, true)
                },
            };
            discarded = Discarded::from_bit(half, rest);
            if environment
                .rounding
                .increments(negative, discarded, magnitude.is_odd())
            {
                magnitude.add_small(1);
                incremented = true;
            }
        } else {
            debug_assert!(!inexact, "an inexact magnitude is longer than the format");
            magnitude.shl((-shift) as u32);
        }
        let mut significand = magnitude.low();
        let tiny = if significand >> (precision - 1) == 0 {
            true
        } else if incremented
            && significand == 1 << (precision - 1)
            && unit == i64::from(self.least_exponent())
        {
            // Rounded up from below the least normal magnitude.
            match environment.rounding {
                | Rounding::NearestEven | Rounding::NearestAway => !three_quarters,
                | _ => discarded == Discarded::BelowHalf,
            }
        } else {
            false
        };
        if significand >> precision != 0 {
            significand >>= 1;
            unit += 1;
        }
        let biased = unit + i64::from(precision) - 1 + i64::from(self.bias());
        if significand >> (precision - 1) != 0 && biased >= (1 << self.exponent_bits()) - 1 {
            environment.raise(Flags::OVERFLOW | Flags::INEXACT);
            return if environment.rounding.overflows_to_infinity(negative) {
                self.infinity(negative)
            } else {
                self.greatest(negative)
            };
        }
        if discarded != Discarded::Zero {
            environment.raise(if tiny {
                Flags::UNDERFLOW | Flags::INEXACT
            } else {
                Flags::INEXACT
            });
        }
        if significand >> (precision - 1) == 0 {
            // Subnormal, or zero after rounding.
            return self.pack(negative, 0, significand);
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
        Self::from_integer_in(format, negative, magnitude, &mut Environment::default())
    }

    pub(crate) fn from_integer_in(
        format: DecimalFormat,
        negative: bool,
        magnitude: u128,
        environment: &mut Environment,
    ) -> Self {
        Self::round(
            format,
            negative,
            Short::new(magnitude),
            0,
            false,
            environment,
        )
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
    /// It raises the flags libgcc's routines raise (they call
    /// `__bid64_to_int32_xint` and its kin): invalid when there is no such
    /// integer, and inexact when the value has a nonzero fraction that
    /// truncation drops.
    pub(crate) fn libgcc_fix_in(
        self,
        signed: bool,
        bits: u32,
        environment: &mut Environment,
    ) -> u128 {
        let Some(value) = self.to_integer(signed, bits) else {
            environment.raise(Flags::INVALID);
            return if signed { 1 << (bits - 1) } else { 0 };
        };
        if !self.is_integer() {
            environment.raise(Flags::INEXACT);
        }
        value
    }

    /// Whether a finite value has no fraction.
    fn is_integer(self) -> bool {
        match self.class() {
            | Class::Finite {
                coefficient,
                exponent,
            } =>
                exponent >= 0
                    || coefficient == 0
                    || 10u128
                        .checked_pow(exponent.unsigned_abs())
                        .is_some_and(|scale| coefficient % scale == 0),
            | _ => false,
        }
    }

    /// What libgcc's `__bid_float*` routines give for a `bits`-bit integer
    /// `value`: its value rounded once in `environment`'s direction, but
    /// for the most negative `int`, which `__bid_floatsidd` gives as the
    /// encoding `0xffffffff80000000`, from negating it in `int`, a
    /// signaling NaN, and `__bid_floatsisd` as `-NaN`, narrowing that NaN
    /// with the invalid flag.
    pub(crate) fn libgcc_float_in(
        format: DecimalFormat,
        signed: bool,
        bits: u32,
        value: u128,
        environment: &mut Environment,
    ) -> Self {
        let negative = signed && value >> (bits - 1) & 1 == 1;
        if negative && bits == 32 && value == 1 << 31 {
            match format {
                | DecimalFormat::Decimal32 => {
                    environment.raise(Flags::INVALID);
                    return Self::from_bits(0xFC00_0000, format);
                },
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
        Self::from_integer_in(format, negative, magnitude, environment)
    }

    /// The value in another decimal format: exactly, with its exponent,
    /// when that format holds it, else rounded. A NaN keeps its sign and
    /// the leading digits of its payload and is quieted.
    /// C23: §6.3.1.5 paragraphs 1-2, p. 48; PDF p. 61.
    pub(crate) fn convert(self, format: DecimalFormat) -> Self {
        self.convert_in(format, &mut Environment::default())
    }

    /// [`Self::convert`], rounding in `environment`'s direction; a
    /// signaling NaN raises the invalid flag.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "libgcc keeps only the low 32 bits of a decimal64 payload for decimal32."
    )]
    pub(crate) fn convert_in(self, format: DecimalFormat, environment: &mut Environment) -> Self {
        if self.is_signaling() {
            environment.raise(Flags::INVALID);
        }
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
                environment,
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
        Self::from_binary_in(format, binary, bits, cohort, &mut Environment::default())
    }

    /// [`Self::from_binary`], rounding in `environment`'s direction; a
    /// signaling NaN raises the invalid flag.
    pub(crate) fn from_binary_in(
        format: DecimalFormat,
        binary: BinaryFormat,
        bits: u128,
        cohort: Cohort,
        environment: &mut Environment,
    ) -> Self {
        let (negative, class) = binary.unpack(bits);
        let (significand, exponent) = match class {
            | Binary::Finite {
                significand,
                exponent,
            } => (significand, exponent),
            | Binary::Infinite => return Self::infinity(format, negative),
            | Binary::Nan { payload, signaling } => {
                if signaling {
                    environment.raise(Flags::INVALID);
                }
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
            | Cohort::Library =>
                Self::round(format, negative, coefficient, exponent, false, environment),
            | Cohort::Compiler =>
                Self::from_spelling(format, negative, coefficient, exponent, environment),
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
        environment: &mut Environment,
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
        Self::round(format, negative, coefficient, exponent, false, environment)
    }

    /// The nearest value of a binary format, as its encoding. An infinity
    /// converts to an infinity and a NaN to the format's quiet NaN with the
    /// same sign and the payload's bits ([`align_payload`]).
    pub(crate) fn to_binary(self, binary: BinaryFormat) -> u128 {
        self.to_binary_in(binary, &mut Environment::default())
    }

    /// [`Self::to_binary`], rounding in `environment`'s direction; a
    /// signaling NaN raises the invalid flag.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The divisor's width estimate is below 2^16 for every decimal exponent."
    )]
    pub(crate) fn to_binary_in(self, binary: BinaryFormat, environment: &mut Environment) -> u128 {
        if self.is_signaling() {
            environment.raise(Flags::INVALID);
        }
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
                if !overflow {
                    return binary.pack(negative, 0, 0);
                }
                environment.raise(Flags::OVERFLOW | Flags::INEXACT);
                return if environment.rounding.overflows_to_infinity(negative) {
                    binary.infinity(negative)
                } else {
                    binary.greatest(negative)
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
            return binary.round(negative, magnitude, 0, false, environment);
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
            environment,
        )
    }
}

impl Decimal {
    /// What libgcc's routine converting to `binary` gives
    /// (`__bid_truncddsf` and its kin): [`Self::to_binary_in`], but
    /// `_Float16` through binary32, since `__bid_truncsdhf` calls
    /// `__bid32_to_binary32` and narrows its result as C converts `float`
    /// to `_Float16` (`__truncsfhf2`), outside the decimal environment.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "A binary32 encoding is in the low bits."
    )]
    pub(crate) fn libgcc_to_binary_in(
        self,
        binary: BinaryFormat,
        environment: &mut Environment,
    ) -> u128 {
        if binary != BinaryFormat::Binary16 {
            return self.to_binary_in(binary, environment);
        }
        let single = self.to_binary_in(BinaryFormat::Binary32, environment) as u32;
        u128::from(HalfFormat::Binary16.round_f32(f32::from_bits(single)))
    }

    /// What libgcc's routine converting from `binary` gives
    /// (`__bid_extendsfdd` and its kin): [`Self::from_binary_in`] with
    /// libgcc's cohort, but `_Float16` widened to binary32 first, as
    /// `__bid_extendhfsd` widens it (`__extendhfsf2`, which quiets a
    /// signaling NaN outside the decimal environment).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "A binary16 encoding is in the low bits."
    )]
    pub(crate) fn libgcc_from_binary_in(
        format: DecimalFormat,
        binary: BinaryFormat,
        bits: u128,
        environment: &mut Environment,
    ) -> Self {
        let (binary, bits) = if binary == BinaryFormat::Binary16 {
            let single = HalfFormat::Binary16.widen(bits as u16);
            (BinaryFormat::Binary32, u128::from(single.to_bits()))
        } else {
            (binary, bits)
        };
        Self::from_binary_in(format, binary, bits, Cohort::Library, environment)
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
