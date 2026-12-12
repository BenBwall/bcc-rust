//! GCC's folding of a math library builtin whose arguments are constants,
//! limited to the calls whose result bcc can give exactly. GCC folds such a
//! call with MPFR (`fold_const_call` in `fold-const-call.cc`): when every
//! argument is finite and the correctly rounded result is finite, it is the
//! call's value, so `static double d = __builtin_cbrt(27.0);` initializes
//! `d` with 3. bcc folds only where the mathematical result is exact and
//! representable in the result's format: `cbrt` of a perfect cube, `exp` of
//! zero, `log2` of a power of two, `fmod`, `ldexp`, `hypot(3, 4)` and the
//! like ([`fold`]). There the correctly rounded result is that value in
//! every rounding mode, as GCC's (`-frounding-math` folds only exact
//! results too). Any other call stays a call, which a static initializer
//! then refuses by name, rather than risk a value one unit in the last
//! place from GCC's.
//!
//! Only the `__builtin_` spellings fold, under GCC's rules: Clang folds
//! none of these, and GCC folds the plain library names only with a
//! `-Wpedantic` warning bcc does not model. `-fno-builtin` and
//! `-ffreestanding` leave the `__builtin_` forms builtins, as in GCC.
//! GNU extension: GCC manual, "Other Builtins" (the math builtins are
//! folded "if the arguments are constants").
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
//! C99: §6.6 paragraph 10, p. 96; PDF p. 108 (other forms of constant
//! expressions); §7.12, pp. 211-239; PDF pp. 223-251 (the functions);
//! C23: Annex H, §H.11, pp. 577-582; PDF pp. 590-595 (`_FloatN` variants).

use super::super::{
    Analyzer,
    ConstantClass,
    ExpressionInfo,
    Integer,
    TypeId,
    TypeKind,
    constants::{
        Binary128Value,
        Floating,
    },
};
use crate::{
    binary128::Binary128,
    builtins::{
        BuiltinId,
        BuiltinOperation,
    },
    configuration::RuleSet,
    float_parsing::LongDouble,
    translation_phases::parsing::syntax::Expression,
    x87::X87,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Folds the call of the library builtin `id`, through `callee`, with
    /// `arguments`, into `info` when GCC folds it and its result is exact.
    pub(super) fn fold_math_library(
        &self,
        info: &mut ExpressionInfo<'tu>,
        id: BuiltinId,
        callee: &'tu Expression<'tu>,
        arguments: &[&'tu Expression<'tu>],
    ) {
        let descriptor = id.descriptor();
        if self.context.configuration.compiler_identity().rules() != RuleSet::Gcc
            || !matches!(descriptor.operation, BuiltinOperation::Library)
        {
            return;
        }
        let Some(function) = descriptor
            .spelling
            .strip_prefix("__builtin_")
            .and_then(function_name)
        else {
            return;
        };
        let Some(parameters) = self.prototype_parameters(callee) else {
            return;
        };
        if parameters.len() != arguments.len() || arguments.len() > 3 {
            return;
        }
        let mut operands = [Operand::Integer(0); 3];
        for (slot, (&argument, &parameter)) in
            operands.iter_mut().zip(arguments.iter().zip(parameters))
        {
            let Some(operand) = self.math_operand(argument, parameter) else {
                return;
            };
            *slot = operand;
        }
        // GCC bounds the exponent adjustment to twice the format's exponent
        // range before it folds, zero operands included
        // (`fold_const_builtin_load_exponent`).
        if matches!(function, "ldexp" | "scalbn" | "scalbln")
            && let (Some(format), Operand::Integer(power)) =
                (self.math_format(info.ty), operands[1])
        {
            let bound = 2 * i128::from(format.maximum - format.minimum);
            if power <= -bound || power >= bound {
                return;
            }
        }
        let Some(result) = fold(function, &operands[..arguments.len()]) else {
            return;
        };
        match result {
            | Folded::Real(exact) => {
                let Some(format) = self.math_format(info.ty) else {
                    return;
                };
                if !exact.fits(format) {
                    return;
                }
                if format == Format::BINARY128 {
                    let Some(value) = exact.to_binary128() else {
                        return;
                    };
                    info.set_binary128(Some(Binary128Value::real(value)));
                } else {
                    let Some(value) = exact.to_long_double() else {
                        return;
                    };
                    info.set_floating(Some(Floating::real(value)));
                }
            },
            | Folded::Integer(value) => {
                let Some((bits, signed)) = self.integer_type(info.ty) else {
                    return;
                };
                let fits = if signed {
                    let limit = 1_i128 << (bits - 1);
                    (-limit..limit).contains(&value)
                } else {
                    (0..1_i128 << bits).contains(&value)
                };
                if !fits {
                    return;
                }
                info.integer = Some(Integer::int(value).cast(bits, signed));
            },
        }
        // As for `__builtin_fabs`, the folded call is an arithmetic
        // constant, not an integer constant expression.
        info.ice = false;
        info.constant = ConstantClass::Arithmetic;
    }

    /// An argument's constant value converted to the parameter type: an
    /// integer, or a finite real value exactly; `None` for anything else.
    fn math_operand(&self, argument: &'tu Expression<'tu>, parameter: TypeId) -> Option<Operand> {
        let operand = self.expression_info(argument);
        if operand.constant != ConstantClass::Arithmetic {
            return None;
        }
        if let Some((bits, signed)) = self.integer_type(parameter) {
            // The argument converts to the parameter type as by assignment
            // (C99 §6.5.2.2p7): an integer wraps to its width, and a
            // floating value truncates; one out of the type's range is
            // undefined, and GCC leaves such a call unfolded.
            if let Some(integer) = operand.integer {
                return Some(Operand::Integer(
                    self.wide.convert(integer, bits, signed).value,
                ));
            }
            let exact = match operand.binary128() {
                | Some(value) => Exact::from_binary128(value.real),
                | None => Exact::from_long_double(operand.floating()?.real),
            }?;
            let value = exact.round(Rounding::Zero)?.to_integer()?;
            let (low, high) = if signed {
                let limit = 1_i128.checked_shl(bits - 1)?;
                (-limit, limit - 1)
            } else {
                (0, 1_i128.checked_shl(bits).filter(|limit| *limit > 0)? - 1)
            };
            return (low..=high)
                .contains(&value)
                .then_some(Operand::Integer(value));
        }
        let exact = if self.math_format(parameter)? == Format::BINARY128 {
            Exact::from_binary128(self.binary128_value(operand)?.real)
        } else {
            Exact::from_long_double(self.converted_floating(operand, parameter)?.real)
        }?;
        Some(Operand::Real(exact))
    }

    /// The format of the real floating type `ty`, if it is one the folding
    /// knows.
    fn math_format(&self, ty: TypeId) -> Option<Format> {
        use crate::ir::Type;
        let ty = self.types.non_atomic(ty);
        if !matches!(self.types.nodes[ty.index], TypeKind::Scalar(_)) {
            return None;
        }
        if self.binary128_type(ty) {
            return Some(Format::BINARY128);
        }
        Some(match self.carrier_format(ty)? {
            | Type::F16 => Format {
                precision: 11,
                minimum:   -14,
                maximum:   15,
            },
            | Type::F32 => Format {
                precision: 24,
                minimum:   -126,
                maximum:   127,
            },
            | Type::F64 => Format {
                precision: 53,
                minimum:   -1022,
                maximum:   1023,
            },
            | Type::F80 => Format {
                precision: 64,
                minimum:   -16382,
                maximum:   16383,
            },
            | _ => return None,
        })
    }

    /// The parameter types of the prototype `callee` designates.
    fn prototype_parameters(&self, callee: &'tu Expression<'tu>) -> Option<&'tu [TypeId]> {
        let mut ty = self.types.non_atomic(self.expression_info(callee).ty);
        if let TypeKind::Pointer(target) = self.types.nodes[ty.index] {
            ty = target;
        }
        match self.types.nodes[ty.index] {
            | TypeKind::Function {
                parameters,
                prototype: true,
                ..
            } => Some(parameters),
            | _ => None,
        }
    }
}

/// The function a builtin's name without `__builtin_` calls, without its
/// type suffix (`f`, `l`, `f32`, `f64x`, ...), if it is one [`fold`] knows.
fn function_name(name: &str) -> Option<&'static str> {
    const FUNCTIONS: &[&str] = &[
        "acos",
        "acosh",
        "asin",
        "asinh",
        "atan",
        "atan2",
        "atanh",
        "cbrt",
        "ceil",
        "cos",
        "cosh",
        "erf",
        "erfc",
        "exp",
        "exp2",
        "expm1",
        "fdim",
        "floor",
        "fma",
        "fmax",
        "fmin",
        "fmod",
        "hypot",
        "ilogb",
        "ldexp",
        "llround",
        "log",
        "log10",
        "log1p",
        "log2",
        "logb",
        "lround",
        "nextafter",
        "pow",
        "remainder",
        "round",
        "roundeven",
        "scalbln",
        "scalbn",
        "sin",
        "sinh",
        "sqrt",
        "tan",
        "tanh",
        "tgamma",
        "trunc",
    ];
    const SUFFIXES: &[&str] = &["", "f", "l", "f16", "f32", "f64", "f128", "f32x", "f64x"];
    FUNCTIONS.iter().copied().find(|function| {
        name.strip_prefix(function)
            .is_some_and(|suffix| SUFFIXES.contains(&suffix))
    })
}

/// A real floating format: its precision in bits, and the exponents of the
/// least and greatest normal values' leading bits.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Format {
    precision: u32,
    minimum:   i32,
    maximum:   i32,
}

impl Format {
    const BINARY128: Self = Self {
        precision: 113,
        minimum:   -16382,
        maximum:   16383,
    };
}

/// A constant argument.
#[derive(Clone, Copy)]
enum Operand {
    Real(Exact),
    Integer(i128),
}

/// A folded result.
enum Folded {
    Real(Exact),
    Integer(i128),
}

/// An exact finite value, `(-1)^negative · significand · 2^exponent`, with
/// an odd significand, or zero with exponent 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Exact {
    negative:    bool,
    significand: u128,
    exponent:    i32,
}

impl Exact {
    /// `significand · 2^exponent` with `negative`'s sign, normalized; `None`
    /// when it does not fit.
    fn new(negative: bool, significand: u128, exponent: i64) -> Option<Self> {
        if significand == 0 {
            return Some(Self::zero(negative));
        }
        let shift = significand.trailing_zeros();
        Some(Self {
            negative,
            significand: significand >> shift,
            exponent: i32::try_from(exponent + i64::from(shift)).ok()?,
        })
    }

    const fn zero(negative: bool) -> Self {
        Self {
            negative,
            significand: 0,
            exponent: 0,
        }
    }

    fn integer(value: i128) -> Self {
        Self::new(value < 0, value.unsigned_abs(), 0).expect("an integer fits")
    }

    const fn is_zero(self) -> bool {
        self.significand == 0
    }

    const fn magnitude(self) -> Self {
        Self {
            negative: false,
            ..self
        }
    }

    const fn negate(self) -> Self {
        Self {
            negative: !self.negative,
            ..self
        }
    }

    /// The number of significant bits.
    const fn bits(self) -> u32 {
        128 - self.significand.leading_zeros()
    }

    /// The exponent of the leading bit, for a nonzero value.
    fn lead(self) -> i64 {
        i64::from(self.exponent) + i64::from(self.bits()) - 1
    }

    /// The value as an integer, if it is one that fits.
    fn to_integer(self) -> Option<i128> {
        if self.is_zero() {
            return Some(0);
        }
        let exponent = u32::try_from(self.exponent).ok()?;
        let magnitude = self
            .significand
            .checked_shl(exponent)
            .filter(|value| value >> exponent == self.significand)?;
        let magnitude = i128::try_from(magnitude).ok()?;
        Some(if self.negative { -magnitude } else { magnitude })
    }

    /// Whether `format` holds the value exactly, normal or subnormal.
    fn fits(self, format: Format) -> bool {
        self.is_zero()
            || (self.bits() <= format.precision
                && self.lead() <= i64::from(format.maximum)
                && i64::from(self.exponent)
                    > i64::from(format.minimum) - i64::from(format.precision))
    }

    /// Compares magnitudes.
    fn compare_magnitude(self, other: Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self.is_zero(), other.is_zero()) {
            | (true, true) => return Ordering::Equal,
            | (true, false) => return Ordering::Less,
            | (false, true) => return Ordering::Greater,
            | (false, false) => {},
        }
        self.lead().cmp(&other.lead()).then_with(|| {
            // Same leading bit: align the shorter significand.
            let (left, right) = (self.bits(), other.bits());
            let width = left.max(right);
            (self.significand << (width - left)).cmp(&(other.significand << (width - right)))
        })
    }

    /// Compares values; zeros of either sign are equal.
    fn compare(self, other: Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (
            self.is_zero() || !self.negative,
            other.is_zero() || !other.negative,
        ) {
            | (true, false) if !(self.is_zero() && other.is_zero()) => Ordering::Greater,
            | (false, true) => Ordering::Less,
            | (true, _) => self.compare_magnitude(other),
            | (false, false) => other.compare_magnitude(self),
        }
    }

    /// The exact sum, if its significand fits in 128 bits.
    fn add(self, other: Self) -> Option<Self> {
        // IEEE 754 §6.3: the sum of two zeros is -0 only when both are, in
        // the default rounding mode.
        if self.is_zero() && other.is_zero() {
            return Some(Self::zero(self.negative && other.negative));
        }
        if self.is_zero() {
            return Some(other);
        }
        if other.is_zero() {
            return Some(self);
        }
        let base = self.exponent.min(other.exponent);
        let left = self
            .significand
            .checked_shl(u32::try_from(self.exponent - base).ok()?)
            .filter(|value| value >> (self.exponent - base) == self.significand)?;
        let right = other
            .significand
            .checked_shl(u32::try_from(other.exponent - base).ok()?)
            .filter(|value| value >> (other.exponent - base) == other.significand)?;
        if self.negative == other.negative {
            Self::new(self.negative, left.checked_add(right)?, i64::from(base))
        } else if left >= right {
            // An exact zero difference is +0 in the default rounding mode.
            Self::new(
                self.negative && left != right,
                left - right,
                i64::from(base),
            )
        } else {
            Self::new(other.negative, right - left, i64::from(base))
        }
    }

    /// The exact product, if its significand fits in 128 bits.
    fn multiply(self, other: Self) -> Option<Self> {
        Self::new(
            self.negative != other.negative,
            self.significand.checked_mul(other.significand)?,
            i64::from(self.exponent) + i64::from(other.exponent),
        )
    }

    /// The value times `2^power`, exactly.
    fn scale(self, power: i128) -> Option<Self> {
        if self.is_zero() {
            return Some(self);
        }
        let exponent = i64::try_from(i128::from(self.exponent).checked_add(power)?).ok()?;
        Self::new(self.negative, self.significand, exponent)
    }

    /// The `n`th root of the value, if it is exact: the exponent is a
    /// multiple of `n` and the significand an `n`th power.
    fn exact_root(self, n: u32) -> Option<Self> {
        if self.is_zero() {
            return Some(self);
        }
        if self.exponent.rem_euclid(n.cast_signed()) != 0 {
            return None;
        }
        let root = integer_root(self.significand, n)?;
        Self::new(
            self.negative,
            root,
            i64::from(self.exponent / n.cast_signed()),
        )
    }

    /// The value rounded to an integer: toward zero, down, up, half away
    /// from zero, or half to even. A result of zero keeps the value's sign.
    fn round(self, mode: Rounding) -> Option<Self> {
        if self.is_zero() || self.exponent >= 0 {
            return Some(self);
        }
        let shift = self.exponent.unsigned_abs();
        let (whole, fraction_nonzero, half, above_half) = if shift >= 128 {
            (0, true, false, false)
        } else {
            let whole = self.significand >> shift;
            let fraction = self.significand & ((1 << shift) - 1);
            let half = 1_u128 << (shift - 1);
            (whole, fraction != 0, fraction == half, fraction > half)
        };
        let away = match mode {
            | Rounding::Zero => false,
            | Rounding::Down => self.negative && fraction_nonzero,
            | Rounding::Up => !self.negative && fraction_nonzero,
            | Rounding::HalfAway => half || above_half,
            | Rounding::HalfEven => above_half || (half && whole & 1 == 1),
        };
        Self::new(self.negative, whole + u128::from(away), 0)
    }

    /// `fmod` (`nearest` false) or `remainder` of the value by a nonzero
    /// `divisor`, both exact: the remainder of the truncated or the
    /// nearest-even quotient, with the dividend's sign when zero.
    fn remainder(self, divisor: Self, nearest: bool) -> Option<Self> {
        let divisor = divisor.magnitude();
        if divisor.is_zero() {
            return None;
        }
        if self.is_zero() {
            return Some(self);
        }
        // The remainder of |x| by |y| in units of 2^base, and the quotient's
        // parity.
        let (remainder, odd, base) = if self.exponent >= divisor.exponent {
            let mut remainder = self.significand % divisor.significand;
            let mut odd = (self.significand / divisor.significand) & 1 == 1;
            for _ in 0..self.exponent - divisor.exponent {
                remainder <<= 1;
                odd = remainder >= divisor.significand;
                if odd {
                    remainder -= divisor.significand;
                }
            }
            (remainder, odd, divisor.exponent)
        } else {
            if self.compare_magnitude(divisor).is_lt() {
                let result = self;
                return if nearest {
                    result.nearest_adjust(divisor, false)
                } else {
                    Some(result)
                };
            }
            let shift = u32::try_from(divisor.exponent - self.exponent).ok()?;
            let scaled = divisor
                .significand
                .checked_shl(shift)
                .filter(|value| value >> shift == divisor.significand)?;
            (
                self.significand % scaled,
                (self.significand / scaled) & 1 == 1,
                self.exponent,
            )
        };
        let result = Self::new(self.negative, remainder, i64::from(base))?;
        let result = if result.is_zero() {
            Self::zero(self.negative)
        } else {
            result
        };
        if nearest {
            result.nearest_adjust(divisor, odd)
        } else {
            Some(result)
        }
    }

    /// Turns a truncated remainder `self` of a division by `divisor`
    /// (positive) whose quotient was `odd` into the remainder of the
    /// nearest-even quotient.
    fn nearest_adjust(self, divisor: Self, odd: bool) -> Option<Self> {
        let twice = self.magnitude().scale(1)?;
        let adjust = match twice.compare_magnitude(divisor) {
            | std::cmp::Ordering::Greater => true,
            | std::cmp::Ordering::Equal => odd,
            | std::cmp::Ordering::Less => false,
        };
        if !adjust {
            return Some(self);
        }
        // |y| - |r|, with the opposite sign of r.
        let difference = divisor.add(self.magnitude().negate())?;
        Some(if self.negative {
            difference
        } else {
            difference.negate()
        })
    }

    /// The carrier of the value, exact, normal or subnormal in the x87
    /// format (whose subnormals have no integer bit); `None` beyond it.
    fn to_long_double(self) -> Option<LongDouble> {
        if self.is_zero() {
            return Some(LongDouble::ZERO.with_sign(self.negative));
        }
        if self.bits() > 64 {
            return None;
        }
        let (biased, significand) = if self.lead() >= -16382 {
            let biased = u16::try_from(self.lead() + 16383)
                .ok()
                .filter(|&biased| biased < 0x7FFF)?;
            (biased, self.significand << (64 - self.bits()))
        } else {
            // A subnormal is `significand · 2^-16445`.
            let shift = u32::try_from(i64::from(self.exponent) + 16445).ok()?;
            (0, self.significand << shift)
        };
        let significand = u64::try_from(significand).ok()?;
        let bits = u128::from(significand)
            | u128::from(biased | if self.negative { 0x8000 } else { 0 }) << 64;
        Some(LongDouble::from_x87(X87::from_bits(bits)))
    }

    /// The binary128 encoding of a value, normal or subnormal, or zero.
    fn to_binary128(self) -> Option<Binary128> {
        if self.is_zero() {
            return Some(Binary128::zero(self.negative));
        }
        if self.bits() > 113 {
            return None;
        }
        let (biased, fraction) = if self.lead() >= -16382 {
            let biased = u128::try_from(self.lead() + 16383)
                .ok()
                .filter(|&biased| biased < 0x7FFF)?;
            (
                biased,
                (self.significand << (113 - self.bits())) & ((1 << 112) - 1),
            )
        } else {
            // A subnormal is `fraction · 2^-16494`.
            let shift = u32::try_from(i64::from(self.exponent) + 16494).ok()?;
            (0, self.significand << shift)
        };
        Some(Binary128::from_bits(
            fraction | biased << 112 | u128::from(self.negative) << 127,
        ))
    }

    /// A finite carrier's exact value.
    fn from_long_double(value: LongDouble) -> Option<Self> {
        let (negative, biased, significand) = value.x87_parts()?;
        if biased == 0x7FFF {
            return None;
        }
        let exponent = i64::from(biased.max(1)) - 16383 - 63;
        Self::new(negative, u128::from(significand), exponent)
    }

    /// A finite binary128 value's exact value.
    fn from_binary128(value: Binary128) -> Option<Self> {
        let bits = value.to_bits();
        let negative = bits >> 127 == 1;
        let biased = i64::try_from((bits >> 112) & 0x7FFF).ok()?;
        let fraction = bits & ((1 << 112) - 1);
        if biased == 0x7FFF {
            return None;
        }
        let significand = if biased == 0 {
            fraction
        } else {
            fraction | 1 << 112
        };
        Self::new(negative, significand, biased.max(1) - 16383 - 112)
    }
}

/// How [`Exact::round`] rounds.
#[derive(Clone, Copy)]
enum Rounding {
    Zero,
    Down,
    Up,
    HalfAway,
    HalfEven,
}

/// The exact result of `function` of `operands`, or `None` when it is not
/// exact or bcc does not know it so. Each rule is the function's exact
/// value there (C99 §7.12 and Annex F give the zeros and ones; the others
/// are exact arithmetic).
fn fold(function: &str, operands: &[Operand]) -> Option<Folded> {
    let one = Exact::integer(1);
    let real = |index: usize| match operands.get(index) {
        | Some(&Operand::Real(value)) => Some(value),
        | _ => None,
    };
    let integer = |index: usize| match operands.get(index) {
        | Some(&Operand::Integer(value)) => Some(value),
        | _ => None,
    };
    let x = real(0)?;
    let result = match function {
        // f(±0) = ±0 (F.9.1.2-F.9.6.5; erf, expm1, log1p and cbrt alike).
        | "asin" | "asinh" | "atan" | "atanh" | "sin" | "sinh" | "tan" | "tanh" | "erf"
        | "expm1" | "log1p"
            if x.is_zero() =>
            x,
        // f(±0) = 1.
        | "cos" | "cosh" | "exp" | "exp2" | "erfc" if x.is_zero() => one,
        // f(1) = +0. (GCC leaves `lgamma` a call: it sets `signgam`.)
        | "acos" | "acosh" | "log" if x == one => Exact::zero(false),
        | "log2" if !x.negative && x.significand == 1 => Exact::integer(x.exponent.into()),
        | "log10" if !x.negative && !x.is_zero() => Exact::integer(exact_log10(x)?),
        | "exp2" => {
            let power = x.to_integer()?;
            one.scale(power)?
        },
        | "cbrt" => x.exact_root(3)?,
        | "sqrt" if !x.negative || x.is_zero() => x.exact_root(2)?,
        | "logb" if !x.is_zero() => Exact::integer(x.lead().into()),
        | "ilogb" if !x.is_zero() => return Some(Folded::Integer(x.lead().into())),
        | "tgamma" => Exact::integer(factorial(x.to_integer()?.checked_sub(1)?)?),
        | "trunc" => x.round(Rounding::Zero)?,
        | "floor" => x.round(Rounding::Down)?,
        | "ceil" => x.round(Rounding::Up)?,
        | "round" => x.round(Rounding::HalfAway)?,
        | "roundeven" => x.round(Rounding::HalfEven)?,
        // GCC 14 leaves `rint`, `nearbyint`, `lrint` and `llrint`, whose
        // results depend on the rounding mode, calls.
        | "lround" | "llround" =>
            return Some(Folded::Integer(x.round(Rounding::HalfAway)?.to_integer()?)),
        | "ldexp" | "scalbn" | "scalbln" => x.scale(integer(1)?)?,
        | _ => return fold_binary(function, x, real(1)?, operands.get(2)),
    };
    Some(Folded::Real(result))
}

/// The two- and three-operand rules of [`fold`].
fn fold_binary(function: &str, x: Exact, y: Exact, third: Option<&Operand>) -> Option<Folded> {
    let one = Exact::integer(1);
    let result = match function {
        // atan2(±0, x) = ±0 for x > 0 or x = +0 (F.9.1.4).
        | "atan2" if x.is_zero() && !y.negative => x,
        | "fdim" if x.compare(y).is_le() => Exact::zero(false),
        | "fdim" => x.add(y.negate())?,
        // Equal zeros of opposite signs are left to the library.
        | "fmax" | "fmin" if x.is_zero() && y.is_zero() && x.negative != y.negative => return None,
        | "fmax" =>
            if x.compare(y).is_ge() {
                x
            } else {
                y
            },
        | "fmin" =>
            if x.compare(y).is_le() {
                x
            } else {
                y
            },
        | "fmod" if !y.is_zero() => x.remainder(y, false)?,
        | "remainder" if !y.is_zero() => x.remainder(y, true)?,
        | "hypot" if y.is_zero() => x.magnitude(),
        | "hypot" if x.is_zero() => y.magnitude(),
        | "hypot" => x
            .magnitude()
            .multiply(x.magnitude())?
            .add(y.magnitude().multiply(y.magnitude())?)?
            .exact_root(2)?,
        | "nextafter" if x.compare(y).is_eq() && x.negative == y.negative => y,
        // pow(1, y) = 1 and pow(x, ±0) = 1 (F.9.4.4); pow(x, 1) = x.
        | "pow" if x == one || y.is_zero() => one,
        | "pow" if y == one => x,
        | "pow" if x.is_zero() => {
            // pow(±0, y) for y > 0: ±0 for an odd integer y, else +0.
            if y.negative {
                return None;
            }
            let odd = y.to_integer().is_some_and(|value| value & 1 == 1);
            Exact::zero(x.negative && odd)
        },
        | "pow" => {
            let power = y.to_integer().filter(|power| (2..=128).contains(power))?;
            let mut result = one;
            for _ in 0..power {
                result = result.multiply(x)?;
            }
            result
        },
        | "fma" => {
            let Some(&Operand::Real(z)) = third else {
                return None;
            };
            x.multiply(y)?.add(z)?
        },
        | _ => return None,
    };
    Some(Folded::Real(result))
}

/// `log10(x)` for a power of ten `x`, if `x` is one.
fn exact_log10(x: Exact) -> Option<i128> {
    let value = x.to_integer()?;
    let mut power = 1_i128;
    for exponent in 0..39 {
        if power == value {
            return Some(exponent);
        }
        power = power.checked_mul(10)?;
    }
    None
}

/// `n!` for `n >= 0`, if it fits.
fn factorial(n: i128) -> Option<i128> {
    if n < 0 {
        return None;
    }
    (1..=n).try_fold(1_i128, i128::checked_mul)
}

/// The integer `n`th root of `value`, if `value` is an `n`th power.
fn integer_root(value: u128, n: u32) -> Option<u128> {
    // Binary search below 2^(128/n + 1).
    let (mut low, mut high) = (0_u128, 1_u128 << (128 / n + 1).min(127));
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        match middle.checked_pow(n) {
            | Some(power) if power <= value => low = middle,
            | _ => high = middle - 1,
        }
    }
    (low.checked_pow(n) == Some(value)).then_some(low)
}

// Tests
#[cfg(test)]
mod tests;
