//! The fields of a binary integer decimal (BID) encoding, and the one
//! rounding every operation ends with.
//!
//! An encoding is a sign bit, a combination field and a coefficient
//! continuation. When the two bits below the sign are not both set, the
//! biased exponent follows the sign and the coefficient is the remaining
//! bits. When they are both set, the exponent starts two bits lower and the
//! coefficient's top bits are an implied `100`; `11110` below the sign is an
//! infinity and `11111` a NaN, signaling when the next bit is set, whose
//! payload is the coefficient continuation. A coefficient of `10^p` or
//! more, or a payload of `10^(p-1)` or more, is not canonical and reads as
//! zero.
//!
//! IEEE 754-2008: §3.5.2 (decimal interchange format encodings).

use super::{
    Decimal,
    DecimalFormat,
    environment::{
        Discarded,
        Environment,
        Flags,
        Rounding,
    },
    natural::Natural,
};

/// What an encoding means to an operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Class {
    /// `coefficient × 10^exponent`; a zero keeps its exponent too.
    Finite {
        coefficient: u128,
        exponent:    i32,
    },
    Infinite,
    Nan {
        signaling: bool,
        payload:   u128,
    },
}

impl DecimalFormat {
    /// The encoding's width in bits.
    pub(crate) const fn bits(self) -> u32 {
        match self {
            | Self::Decimal32 => 32,
            | Self::Decimal64 => 64,
            | Self::Decimal128 => 128,
        }
    }

    /// The precision `p` in decimal digits.
    /// C23: §5.2.5.3.4 paragraph 4, p. 31; PDF p. 44.
    pub(crate) const fn precision(self) -> u32 {
        match self {
            | Self::Decimal32 => 7,
            | Self::Decimal64 => 16,
            | Self::Decimal128 => 34,
        }
    }

    /// The bias of the exponent field: the least exponent of a coefficient
    /// read as an integer is its negation.
    pub(crate) const fn bias(self) -> i32 {
        match self {
            | Self::Decimal32 => 101,
            | Self::Decimal64 => 398,
            | Self::Decimal128 => 6176,
        }
    }

    /// The exponent field's width in bits.
    const fn exponent_bits(self) -> u32 {
        match self {
            | Self::Decimal32 => 8,
            | Self::Decimal64 => 10,
            | Self::Decimal128 => 14,
        }
    }

    /// The least exponent of an integer coefficient.
    pub(crate) const fn min_exponent(self) -> i32 {
        -self.bias()
    }

    /// The greatest exponent of an integer coefficient: the exponent field
    /// counts to `3 × 2^(bits - 2) - 1`.
    pub(crate) const fn max_exponent(self) -> i32 {
        (3 << (self.exponent_bits() - 2)) - 1 - self.bias()
    }

    /// `10^p`, one more than the greatest coefficient.
    pub(crate) const fn coefficient_limit(self) -> u128 {
        10u128.pow(self.precision())
    }

    /// The coefficient's width in the encoding without the implied bits.
    const fn coefficient_bits(self) -> u32 {
        self.bits() - 1 - self.exponent_bits()
    }

    const fn sign_bit(self) -> u128 {
        1 << (self.bits() - 1)
    }

    /// The five bits below the sign, set in a NaN; the top four make an
    /// infinity.
    const fn special(self, pattern: u128) -> u128 {
        pattern << (self.bits() - 6)
    }

    const fn signaling_bit(self) -> u128 {
        1 << (self.bits() - 7)
    }

    /// The NaN payload's width: the coefficient continuation.
    pub(super) const fn payload_bits(self) -> u32 {
        self.bits() - self.exponent_bits() - 4
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "An exponent field is at most 14 bits, and a rounded exponent is within the format's \
              range."
)]
impl Decimal {
    /// The canonical quiet NaN an invalid operation gives: positive, with a
    /// zero payload.
    pub(crate) const fn default_nan(format: DecimalFormat) -> Self {
        Self {
            bits: format.special(0b11111),
            format,
        }
    }

    pub(crate) const fn infinity(format: DecimalFormat, negative: bool) -> Self {
        Self {
            bits: format.special(0b11110) | if negative { format.sign_bit() } else { 0 },
            format,
        }
    }

    /// A NaN with `payload` in its payload field; a canonical payload is
    /// below `10^(p-1)`.
    pub(crate) const fn nan(
        format: DecimalFormat,
        negative: bool,
        signaling: bool,
        payload: u128,
    ) -> Self {
        Self {
            bits: format.special(0b11111)
                | if negative { format.sign_bit() } else { 0 }
                | if signaling { format.signaling_bit() } else { 0 }
                | payload,
            format,
        }
    }

    /// `coefficient × 10^exponent` exactly: the coefficient is below `10^p`
    /// and the exponent within the format's range.
    pub(crate) const fn finite(
        format: DecimalFormat,
        negative: bool,
        coefficient: u128,
        exponent: i32,
    ) -> Self {
        let sign = if negative { format.sign_bit() } else { 0 };
        let biased = (exponent + format.bias()) as u128;
        let width = format.coefficient_bits();
        let bits = if coefficient >> width == 0 {
            sign | biased << width | coefficient
        } else {
            sign | 0b11 << (format.bits() - 3)
                | biased << (width - 2)
                | coefficient & ((1 << (width - 2)) - 1)
        };
        Self { bits, format }
    }

    pub(crate) const fn zero(format: DecimalFormat, negative: bool) -> Self {
        Self::finite(format, negative, 0, 0)
    }

    pub(crate) const fn is_negative(self) -> bool {
        self.bits & self.format.sign_bit() != 0
    }

    pub(crate) const fn is_nan(self) -> bool {
        self.bits & self.format.special(0b11111) == self.format.special(0b11111)
    }

    pub(crate) fn is_zero(self) -> bool {
        matches!(self.class(), Class::Finite { coefficient: 0, .. })
    }

    /// The value with its sign flipped, a NaN's included: negation and
    /// `fabs` are sign-bit operations (IEEE 754-2008 §5.5.1).
    pub(crate) const fn negate(self) -> Self {
        Self {
            bits:   self.bits ^ self.format.sign_bit(),
            format: self.format,
        }
    }

    /// The value with its sign bit clear, a NaN's included, as GCC's
    /// `__builtin_fabsd64` clears it.
    /// IEEE 754-2008: §5.5.1 (`abs`).
    pub(crate) const fn abs(self) -> Self {
        Self {
            bits:   self.bits & !self.format.sign_bit(),
            format: self.format,
        }
    }

    /// Whether the value is normal: finite and nonzero, with a magnitude of
    /// at least `10^emin`, the format's least normal value (`DEC32_MIN` is
    /// `1E-95`). A coefficient of `d` digits with exponent `q` is
    /// `10^(d - 1 + q)` or more, so it is normal when `d + q > emin`, where
    /// `emin = p - 1 - bias`.
    /// C23: §5.2.5.3.4 paragraph 5, p. 31; PDF p. 44.
    #[expect(
        clippy::cast_possible_wrap,
        reason = "A coefficient has at most 34 digits and a precision 34."
    )]
    pub(crate) fn is_normal(self) -> bool {
        match self.class() {
            | Class::Finite {
                coefficient,
                exponent,
            } if coefficient != 0 => {
                let digits = coefficient.ilog10() as i32 + 1;
                digits + exponent > self.format.precision() as i32 - 1 - self.format.bias()
            },
            | _ => false,
        }
    }

    /// Reads the encoding's fields; the sign is [`Self::is_negative`]. A
    /// non-canonical coefficient or payload reads as zero.
    pub(crate) const fn class(self) -> Class {
        let class = self.raw_class();
        let limit = self.format.coefficient_limit();
        match class {
            | Class::Finite {
                coefficient,
                exponent,
            } if coefficient >= limit => Class::Finite {
                coefficient: 0,
                exponent,
            },
            | Class::Nan { signaling, payload } if payload >= limit / 10 => Class::Nan {
                signaling,
                payload: 0,
            },
            | _ => class,
        }
    }

    /// [`Self::class`] with a non-canonical coefficient or payload as its
    /// bits give it.
    pub(super) const fn raw_class(self) -> Class {
        let format = self.format;
        let bits = self.bits;
        if bits & format.special(0b11111) == format.special(0b11111) {
            let payload = bits & ((1 << format.payload_bits()) - 1);
            return Class::Nan {
                signaling: bits & format.signaling_bit() != 0,
                payload,
            };
        }
        if bits & format.special(0b11110) == format.special(0b11110) {
            return Class::Infinite;
        }
        let width = format.coefficient_bits();
        let exponent_mask = (1 << format.exponent_bits()) - 1;
        let (biased, coefficient) = if bits >> (format.bits() - 3) & 0b11 == 0b11 {
            (
                bits >> (width - 2) & exponent_mask,
                1 << width | bits & ((1 << (width - 2)) - 1),
            )
        } else {
            (bits >> width & exponent_mask, bits & ((1 << width) - 1))
        };
        Class::Finite {
            coefficient,
            exponent: biased as i32 - format.bias(),
        }
    }

    /// Rounds `coefficient × 10^exponent` to the format in `environment`'s
    /// direction: the exact value with that exponent when the format holds
    /// it, else the `p`-digit coefficient the direction picks. `inexact`
    /// says the true magnitude is greater by less than one unit of the
    /// coefficient, which then has more than `p` digits. A result beyond
    /// the greatest finite value overflows to an infinity or to that value,
    /// as the direction says; one below the least exponent loses digits to
    /// it (a subnormal, or zero). An inexact result raises the inexact
    /// flag, and the underflow flag too when it is tiny after rounding: the
    /// value rounded to `p` digits with an unbounded exponent is below the
    /// least normal magnitude `10^emin`, as libgcc's `get_BID64` and its kin
    /// decide it; an overflow raises the overflow and inexact flags.
    ///
    /// IEEE 754-2008: §4.3 (rounding-direction attributes), §7.4
    /// (overflow), §7.5 (underflow), §7.6 (inexact), §3.5.1 (cohorts and
    /// the preferred exponent).
    pub(super) fn round<const N: usize>(
        format: DecimalFormat,
        negative: bool,
        mut coefficient: Natural<N>,
        mut exponent: i64,
        mut inexact: bool,
        environment: &mut Environment,
    ) -> Self {
        // Shorten a long coefficient first; what remains has over 38 digits.
        while coefficient.bits() > 192 {
            inexact |= coefficient.div_small(super::natural::TEN_19) != 0;
            exponent += 19;
        }
        let digits = i64::from(coefficient.digits());
        let precision = i64::from(format.precision());
        let (least, greatest) = (
            i64::from(format.min_exponent()),
            i64::from(format.max_exponent()),
        );
        // `coefficient × 10^exponent` with `d` digits lies in
        // `[10^(d - 1 + exponent), 10^(d + exponent))`, and so does the true
        // value with its fraction of a unit.
        let boundary = precision - 1 + least;
        let tiny = !coefficient.is_zero()
            && digits + exponent <= boundary
            && !(digits + exponent == boundary
                && digits > precision
                && Self::carries(
                    coefficient,
                    digits - precision,
                    inexact,
                    negative,
                    environment.rounding,
                ));
        let drop = if coefficient.is_zero() {
            0
        } else {
            (digits - precision).max(least - exponent).max(0)
        };
        let mut discarded = Discarded::Zero;
        if drop > 0 {
            let digit = if drop > digits + 1 {
                inexact = true;
                coefficient = Natural::new(0);
                0
            } else {
                // `drop - 1` is at most 58 here.
                inexact |= coefficient.div_pow10((drop - 1) as u32);
                coefficient.div_small(10)
            };
            exponent += drop;
            discarded = Discarded::from_digit(digit, inexact);
            if environment
                .rounding
                .increments(negative, discarded, coefficient.is_odd())
            {
                coefficient.add_small(1);
            }
        }
        let mut coefficient = coefficient.low();
        if coefficient == format.coefficient_limit() {
            coefficient /= 10;
            exponent += 1;
        }
        if coefficient == 0 {
            exponent = exponent.clamp(least, greatest);
        }
        // A short coefficient reaches a large exponent by trailing zeros.
        while exponent > greatest && coefficient * 10 < format.coefficient_limit() {
            coefficient *= 10;
            exponent -= 1;
        }
        if exponent > greatest {
            environment.raise(Flags::OVERFLOW | Flags::INEXACT);
            return if environment.rounding.overflows_to_infinity(negative) {
                Self::infinity(format, negative)
            } else {
                Self::finite(
                    format,
                    negative,
                    format.coefficient_limit() - 1,
                    greatest as i32,
                )
            };
        }
        if discarded != Discarded::Zero {
            environment.raise(if tiny {
                Flags::UNDERFLOW | Flags::INEXACT
            } else {
                Flags::INEXACT
            });
        }
        Self::finite(format, negative, coefficient, exponent as i32)
    }
}

impl Decimal {
    /// Whether rounding `coefficient` to its leading digits, dropping
    /// `drop` of them (and a nonzero tail when `inexact`), carries into a
    /// new leading digit: the kept digits are all nines and the direction
    /// adds a unit.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`drop` is positive and below the coefficient's digit count."
    )]
    fn carries<const N: usize>(
        mut coefficient: Natural<N>,
        drop: i64,
        inexact: bool,
        negative: bool,
        rounding: Rounding,
    ) -> bool {
        let rest = coefficient.div_pow10((drop - 1) as u32) || inexact;
        let digit = coefficient.div_small(10);
        let kept = coefficient.digits();
        let mut nines = coefficient;
        nines.add_small(1);
        nines.digits() > kept
            && rounding.increments(
                negative,
                Discarded::from_digit(digit, rest),
                coefficient.is_odd(),
            )
    }
}
