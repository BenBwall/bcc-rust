//! Addition, subtraction, multiplication, division and comparison.
//!
//! Each operation computes the exact result as an integer coefficient with
//! the operation's preferred exponent and rounds once ([`Decimal::round`]).
//! The preferred exponent is the lesser operand exponent for a sum or
//! difference, the sum of the exponents for a product, and their difference
//! for a quotient, so `1.0 + 2.00` is `3.00` and `1.0 × 2.00` is `2.000`.
//!
//! A NaN operand gives that NaN quieted, the first operand's when both are
//! NaNs; an invalid operation (`∞ - ∞`, `0 × ∞`, `0 / 0`, `∞ / ∞`) gives the
//! positive default NaN, as libgcc's BID routines do. Each `_in` form
//! rounds in its [`Environment`]'s direction and raises the flags there:
//! invalid for a signaling NaN operand or an invalid operation, division
//! by zero for a finite nonzero dividend over zero, and what rounding
//! raises.
//!
//! IEEE 754-2008: §5.4.1 (arithmetic operations), §5.11 (comparisons),
//! §6.2 (NaN propagation), §6.3 (the sign bit), §7.2-§7.3 (invalid
//! operation, division by zero).

use std::cmp::Ordering;

use super::{
    Class,
    Decimal,
    DecimalFormat,
    Environment,
    Flags,
    Rounding,
    natural::Short,
};

/// One of the four arithmetic operations, in an environment.
type Operation = fn(Decimal, Decimal, &mut Environment) -> Decimal;

impl Decimal {
    pub(crate) fn add(self, other: Self) -> Self {
        self.add_in(other, &mut Environment::default())
    }

    pub(crate) fn sub(self, other: Self) -> Self {
        self.sub_in(other, &mut Environment::default())
    }

    pub(crate) fn mul(self, other: Self) -> Self {
        self.mul_in(other, &mut Environment::default())
    }

    pub(crate) fn div(self, other: Self) -> Self {
        self.div_in(other, &mut Environment::default())
    }

    pub(crate) fn add_in(self, other: Self, environment: &mut Environment) -> Self {
        self.through_64(other, add, environment)
    }

    /// `self - other` is `self + (-other)`, a NaN `other` keeping its sign.
    pub(crate) fn sub_in(self, other: Self, environment: &mut Environment) -> Self {
        self.through_64(
            other,
            |a, b, environment| {
                if b.is_nan() {
                    add(a, b, environment)
                } else {
                    add(a, b.negate(), environment)
                }
            },
            environment,
        )
    }

    pub(crate) fn mul_in(self, other: Self, environment: &mut Environment) -> Self {
        self.through_64(other, Self::mul_exact, environment)
    }

    pub(crate) fn div_in(self, other: Self, environment: &mut Environment) -> Self {
        self.through_64(other, Self::div_exact, environment)
    }

    /// `operation` of two values, computed for decimal32 as libgcc computes
    /// it: in decimal64, whose result then converts back (`_addsub_sd.c`
    /// and its kin), so a decimal32 result is rounded twice and a NaN's
    /// payload takes [`Decimal::convert`]'s path back. Each step raises
    /// its own flags.
    fn through_64(self, other: Self, operation: Operation, environment: &mut Environment) -> Self {
        if self.format != DecimalFormat::Decimal32 {
            return operation(self, other, environment);
        }
        let wide = DecimalFormat::Decimal64;
        let (a, b) = (
            self.convert_in(wide, environment),
            other.convert_in(wide, environment),
        );
        operation(a, b, environment).convert_in(DecimalFormat::Decimal32, environment)
    }

    fn mul_exact(self, other: Self, environment: &mut Environment) -> Self {
        let format = self.format;
        if let Some(nan) = nan_operand(self, other, environment) {
            return nan;
        }
        let negative = self.is_negative() != other.is_negative();
        match (self.class(), other.class()) {
            | (
                Class::Finite {
                    coefficient: a,
                    exponent: p,
                },
                Class::Finite {
                    coefficient: b,
                    exponent: q,
                },
            ) => {
                let mut product = Short::new(a);
                product.mul(b);
                Self::round(
                    format,
                    negative,
                    product,
                    i64::from(p) + i64::from(q),
                    false,
                    environment,
                )
            },
            | (Class::Finite { coefficient: 0, .. }, _)
            | (_, Class::Finite { coefficient: 0, .. }) => Self::invalid(format, environment),
            | _ => Self::infinity(format, negative),
        }
    }

    fn div_exact(self, other: Self, environment: &mut Environment) -> Self {
        let format = self.format;
        if let Some(nan) = nan_operand(self, other, environment) {
            return nan;
        }
        let negative = self.is_negative() != other.is_negative();
        let (a, p, b, q) = match (self.class(), other.class()) {
            | (
                Class::Finite {
                    coefficient: a,
                    exponent: p,
                },
                Class::Finite {
                    coefficient: b,
                    exponent: q,
                },
            ) => (a, i64::from(p), b, i64::from(q)),
            | (Class::Infinite, Class::Infinite) => return Self::invalid(format, environment),
            | (Class::Infinite, _) => return Self::infinity(format, negative),
            | _ =>
                return Self::zero_at(
                    format,
                    negative,
                    i64::from(format.min_exponent()),
                    environment,
                ),
        };
        if b == 0 {
            return if a == 0 {
                Self::invalid(format, environment)
            } else {
                environment.raise(Flags::DIVIDE_BY_ZERO);
                Self::infinity(format, negative)
            };
        }
        if a == 0 {
            return Self::zero_at(format, negative, p - q, environment);
        }
        // Scale the dividend so the quotient has `p + 1` or `p + 2` digits.
        let scale = format.precision() + 1 + digits(b) - digits(a);
        let mut quotient = Short::new(a);
        quotient.mul_pow10(scale);
        let remainder = quotient.div(&Short::new(b));
        let mut exponent = p - q - i64::from(scale);
        let inexact = !remainder.is_zero();
        // An exact quotient takes the exponent nearest the preferred one.
        while !inexact && exponent < p - q {
            let mut shorter = quotient;
            if shorter.div_small(10) != 0 {
                break;
            }
            quotient = shorter;
            exponent += 1;
        }
        Self::round(format, negative, quotient, exponent, inexact, environment)
    }

    /// Orders two values; `None` when either is a NaN. Zeros of either sign
    /// and every exponent are equal, as are the members of a cohort.
    pub(crate) fn compare(self, other: Self) -> Option<Ordering> {
        let (a, b) = (self.class(), other.class());
        if matches!(a, Class::Nan { .. }) || matches!(b, Class::Nan { .. }) {
            return None;
        }
        let sign = |value: Self, class| match class {
            | Class::Finite { coefficient: 0, .. } => 0,
            | _ if value.is_negative() => -1,
            | _ => 1,
        };
        let (left, right) = (sign(self, a), sign(other, b));
        if left != right || left == 0 {
            return Some(left.cmp(&right));
        }
        let magnitude = match (a, b) {
            | (Class::Infinite, Class::Infinite) => Ordering::Equal,
            | (Class::Infinite, _) => Ordering::Greater,
            | (_, Class::Infinite) => Ordering::Less,
            | (
                Class::Finite {
                    coefficient: a,
                    exponent: p,
                },
                Class::Finite {
                    coefficient: b,
                    exponent: q,
                },
            ) => {
                // The position of each leading digit decides, then the
                // digits at a common exponent.
                let (high, low) = (
                    i64::from(digits(a)) + i64::from(p),
                    i64::from(digits(b)) + i64::from(q),
                );
                high.cmp(&low).then_with(|| {
                    if p >= q {
                        (a * 10u128.pow((p - q) as u32)).cmp(&b)
                    } else {
                        a.cmp(&(b * 10u128.pow((q - p) as u32)))
                    }
                })
            },
            | _ => Ordering::Equal,
        };
        Some(if left < 0 {
            magnitude.reverse()
        } else {
            magnitude
        })
    }

    /// A zero whose exponent is the one in range nearest `exponent`.
    fn zero_at(
        format: DecimalFormat,
        negative: bool,
        exponent: i64,
        environment: &mut Environment,
    ) -> Self {
        Self::round(format, negative, Short::new(0), exponent, false, environment)
    }

    /// The default NaN of an invalid operation, which raises the invalid
    /// flag.
    pub(super) fn invalid(format: DecimalFormat, environment: &mut Environment) -> Self {
        environment.raise(Flags::INVALID);
        Self::default_nan(format)
    }

    /// Whether the value is a signaling NaN.
    pub(crate) fn is_signaling(self) -> bool {
        matches!(
            self.raw_class(),
            Class::Nan {
                signaling: true,
                ..
            }
        )
    }
}

/// The number of decimal digits of a coefficient; 0 for zero.
fn digits(coefficient: u128) -> u32 {
    coefficient.checked_ilog10().map_or(0, |log| log + 1)
}

/// The result when an operand is a NaN: the first such operand, quieted,
/// with its sign and its canonical payload. A signaling one raises the
/// invalid flag.
pub(super) fn nan_operand(a: Decimal, b: Decimal, environment: &mut Environment) -> Option<Decimal> {
    if a.is_signaling() || b.is_signaling() {
        environment.raise(Flags::INVALID);
    }
    [a, b]
        .into_iter()
        .find_map(|operand| match operand.class() {
            | Class::Nan { payload, .. } => Some(Decimal::nan(
                operand.format,
                operand.is_negative(),
                false,
                payload,
            )),
            | _ => None,
        })
}

#[expect(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    reason = "The operands read as the coefficients and exponents of `a × 10^p + b × 10^q`; the \
              exponent gap is below the precision."
)]
fn add(x: Decimal, y: Decimal, environment: &mut Environment) -> Decimal {
    let format = x.format;
    if let Some(nan) = nan_operand(x, y, environment) {
        return nan;
    }
    // An exact zero sum of operands of opposite signs is negative only when
    // rounding downward (§6.3).
    let cancelled = environment.rounding == Rounding::Downward;
    let (mut a, mut p, mut negative, mut b, mut q, mut other_negative) =
        match (x.class(), y.class()) {
            | (
                Class::Finite {
                    coefficient: a,
                    exponent: p,
                },
                Class::Finite {
                    coefficient: b,
                    exponent: q,
                },
            ) => (
                a,
                i64::from(p),
                x.is_negative(),
                b,
                i64::from(q),
                y.is_negative(),
            ),
            | (Class::Infinite, Class::Infinite) if x.is_negative() != y.is_negative() =>
                return Decimal::invalid(format, environment),
            | (Class::Infinite, _) => return Decimal::infinity(format, x.is_negative()),
            | _ => return Decimal::infinity(format, y.is_negative()),
        };
    // `a × 10^p` is the operand with the greater exponent.
    if p < q {
        (a, p, negative, b, q, other_negative) = (b, q, other_negative, a, p, negative);
    }
    if a == 0 {
        // The other operand alone, at the lesser exponent; a zero sum is
        // negative when both operands are, or under `cancelled` (§6.3).
        return Decimal::round(
            format,
            if b == 0 {
                if negative == other_negative {
                    negative
                } else {
                    cancelled
                }
            } else {
                other_negative
            },
            Short::new(b),
            q,
            false,
            environment,
        );
    }
    // Bring `a` to the lesser exponent when the sum then has at most
    // `p + 4` digits. Otherwise give it `p + 3` digits: the other operand
    // is then below `a`'s hundredth digit past the precision, and what it
    // loses to the common exponent only breaks a tie.
    let room = format.precision() + 3 - digits(a);
    let shift = u32::try_from(p - q).map_or(room, |gap| gap.min(room));
    let (a, exponent) = (a * 10u128.pow(shift), p - i64::from(shift));
    let gap = exponent - q;
    let (b, lost) = if gap == 0 {
        (b, false)
    } else if gap > i64::from(format.precision()) {
        (0, b != 0)
    } else {
        let unit = 10u128.pow(gap as u32);
        (b / unit, b % unit != 0)
    };
    if negative == other_negative {
        return Decimal::round(
            format,
            negative,
            Short::new(a + b),
            exponent,
            lost,
            environment,
        );
    }
    // A difference: a lost fraction of `b` borrows one unit and leaves a
    // positive fraction behind.
    let (difference, negative) = match a.cmp(&b) {
        | Ordering::Greater => (a - b - u128::from(lost), negative),
        | Ordering::Less => (b - a, other_negative),
        // Equal magnitudes: `lost` is false, since `b` was not shortened
        // when the operands are this close.
        | Ordering::Equal => (0, cancelled),
    };
    Decimal::round(
        format,
        negative,
        Short::new(difference),
        exponent,
        lost,
        environment,
    )
}

impl Decimal {
    /// The result of libgcc's comparison routine `name` (`eq`, `ne`, `lt`,
    /// `le`, `gt`, `ge` or `unord`), whose callers compare it with zero:
    /// `eq` and `ne` give 0 for equal operands and 1 otherwise, `lt` -1 or 0,
    /// `le` -1 or 1, `gt` 1 or 0, `ge` 1 or -1, and `unord` 1 for a NaN
    /// operand (`dfp-bit.c`).
    pub(crate) fn libgcc_compare(self, name: &str, other: Self) -> i32 {
        self.libgcc_compare_in(name, other, &mut Environment::default())
    }

    /// [`Self::libgcc_compare`], raising the invalid flag for a signaling
    /// NaN operand: libgcc's comparison routines all call the quiet
    /// predicates (`__bid64_quiet_less` and its kin), so a quiet NaN raises
    /// nothing, even for `<`.
    pub(crate) fn libgcc_compare_in(
        self,
        name: &str,
        other: Self,
        environment: &mut Environment,
    ) -> i32 {
        if self.is_signaling() || other.is_signaling() {
            environment.raise(Flags::INVALID);
        }
        let order = self.compare(other);
        let less_or_equal = matches!(order, Some(Ordering::Less | Ordering::Equal));
        let greater_or_equal = matches!(order, Some(Ordering::Greater | Ordering::Equal));
        match name {
            | "eq" | "ne" => i32::from(order != Some(Ordering::Equal)),
            | "lt" => -i32::from(order == Some(Ordering::Less)),
            | "le" if less_or_equal => -1,
            | "le" => 1,
            | "gt" => i32::from(order == Some(Ordering::Greater)),
            | "ge" if greater_or_equal => 1,
            | "ge" => -1,
            | _ => i32::from(order.is_none()),
        }
    }
}
