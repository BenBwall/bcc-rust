//! Decimal floating types in expressions: their place in the usual
//! arithmetic conversions, and the folding of their constants.
//!
//! A decimal operand converts an integer operand to its type and takes the
//! wider of two decimal types; a standard floating, complex or vector
//! operand beside it is a constraint violation. Constants fold with
//! `crate::decimal_float`, which computes what libgcc's BID routines compute
//! at run time, so `1.0dd + 2.00dd` is `3.00dd` in a static initializer and
//! in a function alike. A binary floating constant converts as GCC folds
//! it, to the cohort member its scientific spelling names
//! ([`Cohort::Compiler`]), where a run-time conversion takes libgcc's.
//!
//! C23: §6.2.5 paragraphs 13-14, pp. 39-40; PDF pp. 52-53; §6.3.1.4-§6.3.1.5,
//! pp. 47-48; PDF pp. 60-61; §6.3.1.8 paragraph 1, pp. 48-49; PDF pp. 61-62.
//! The decimal types extend C99 §6.2.5 paragraph 10, p. 34; PDF p. 46.

use std::cmp::Ordering;

use super::{
    Analyzer,
    ConstantClass,
    ExpressionInfo,
    Integer,
    TypeId,
    TypeKind,
    errors::MixedDecimal,
};
use crate::{
    binary128::Binary128,
    decimal_float::{
        BinaryFormat,
        Cohort,
        Decimal,
        DecimalFormat,
    },
    float_parsing::LongDouble,
    half_precision::HalfFormat,
    target::Scalar,
    translation_phases::parsing::syntax::BinaryOperator,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Whether the decimal floating types exist: under GCC's rules, on the
    /// targets that have them ([`crate::target::Target::decimal_types`]).
    /// Clang has none on x86-64.
    /// C23: §6.2.5 paragraph 13, p. 39; PDF p. 52.
    pub(super) fn decimal_types(&self) -> bool {
        self.context.configuration.target().decimal_types()
            && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc
    }

    /// Types a decimal floating constant (C23 §6.4.4.3 paragraph 5, p. 61;
    /// PDF p. 74) with its value, or reports that the types do not exist.
    pub(super) fn type_decimal_constant(&mut self, info: &mut ExpressionInfo<'tu>, value: Decimal) {
        if !self.decimal_types() {
            self.error(
                super::SemanticErrorKind::UnsupportedDecimal,
                info.expression.source_vectors,
                None,
                None,
            );
            info.ty = self.types.unknown();
            return;
        }
        info.ty = self.types.intern(TypeKind::Decimal(value.format));
        info.set_decimal(Some(value));
        info.constant = ConstantClass::Arithmetic;
    }

    /// Folds `left op right` when `operand_type`, the type the operands
    /// were converted to, is decimal and both are arithmetic constants:
    /// `info` takes the decimal result, or the comparison's truth.
    /// C23: §6.5.6-§6.5.10, pp. 84-87; PDF pp. 97-100.
    pub(super) fn fold_decimal_operation(
        &self,
        op: BinaryOperator,
        [left, right]: [ExpressionInfo<'tu>; 2],
        operand_type: TypeId,
        info: &mut ExpressionInfo<'tu>,
    ) {
        if let Some(format) = self.decimal_format(operand_type)
            && left.constant == ConstantClass::Arithmetic
            && right.constant == ConstantClass::Arithmetic
            && let Some((left, right)) = decimal_constant(&left, format, &self.types.nodes)
                .zip(decimal_constant(&right, format, &self.types.nodes))
        {
            if self.decimal_format(info.ty).is_some() {
                info.set_decimal(Self::decimal_binary(op, left, right));
            } else {
                info.integer = Self::decimal_comparison(op, left, right);
            }
        }
    }

    /// The format of a decimal floating type, atomic or not.
    /// C23: §6.2.5 paragraph 13, p. 39; PDF p. 52.
    pub(super) fn decimal_format(&self, ty: TypeId) -> Option<DecimalFormat> {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Decimal(format) => Some(format),
            | _ => None,
        }
    }

    /// The common type of two promoted operands when either is decimal:
    /// the decimal type of the greater precision, which an integer operand
    /// converts to. `None` when neither is decimal; `Some(Err(_))` names
    /// the operand a decimal one may not meet.
    /// C23: §6.3.1.8 paragraph 1, pp. 48-49; PDF pp. 61-62.
    pub(super) fn decimal_common(
        &mut self,
        left: TypeId,
        right: TypeId,
    ) -> Option<Result<TypeId, MixedDecimal>> {
        let (a, b) = (self.decimal_format(left), self.decimal_format(right));
        if a.is_none() && b.is_none() {
            return None;
        }
        for (format, ty) in [(a, left), (b, right)] {
            if format.is_some() {
                continue;
            }
            match self.types.nodes[self.types.non_atomic(ty).index] {
                | TypeKind::Scalar(scalar) if scalar.complex() =>
                    return Some(Err(MixedDecimal::Complex)),
                | TypeKind::Scalar(scalar) if scalar.floating() =>
                    return Some(Err(MixedDecimal::Floating)),
                | TypeKind::Vector { .. } => return Some(Err(MixedDecimal::Vector)),
                | _ => {},
            }
        }
        let format = match (a, b) {
            | (Some(a), Some(b)) =>
                if a.precision() >= b.precision() {
                    a
                } else {
                    b
                },
            | (Some(format), None) | (None, Some(format)) => format,
            | (None, None) => return None,
        };
        Some(Ok(self.types.intern(TypeKind::Decimal(format))))
    }

    /// Records `operand`'s arithmetic constant converted to `ty` in `info`
    /// when either type is decimal: a decimal value for a decimal type, and
    /// from a decimal value an integer (truncated), a `_Bool` or a binary
    /// floating value (rounded once). An integer the value does not fit
    /// takes GCC's saturated fold ([`Decimal::saturated_integer`]). A
    /// conversion to a complex or 16-bit floating type does not fold and
    /// leaves `info` no constant.
    /// C23: §6.3.1.2, §6.3.1.4 and §6.3.1.5, pp. 47-48; PDF pp. 60-61.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "A binary32 or binary64 encoding is the low bits of the conversion's result."
    )]
    pub(super) fn convert_decimal(
        &self,
        operand: ExpressionInfo<'tu>,
        ty: TypeId,
        info: &mut ExpressionInfo<'tu>,
    ) {
        let ty = self.types.non_atomic(ty);
        if let Some(format) = self.decimal_format(ty) {
            info.integer = None;
            info.set_floating(None);
            info.set_binary128(None);
            info.set_decimal(decimal_constant(&operand, format, &self.types.nodes));
            if info.decimal().is_none() {
                info.constant = ConstantClass::None;
                info.ice = false;
            }
            return;
        }
        let Some(value) = operand.decimal() else {
            return;
        };
        info.set_decimal(None);
        if matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Bool)) {
            info.integer = Some(Integer::int(i128::from(!value.is_zero())).cast(1, false));
            return;
        }
        if let Some((bits, signed)) = self.integer_type(ty) {
            // GCC folds a value out of the integer's range saturated, and
            // the result is no integer constant expression.
            let (value, overflow) = value.saturated_integer(signed, bits.min(128));
            info.integer = Some(Integer::int(value.cast_signed()).cast(bits, signed));
            if overflow {
                info.folding = super::ConstantFolding::Overflow;
                info.ice = false;
            }
        } else if self.binary128_type(ty) {
            // A complex type's imaginary part is zero (C23 §6.3.1.7, p. 48;
            // PDF p. 61).
            info.set_binary128(Some(super::constants::Binary128Value::real(
                Binary128::from_bits(value.to_binary(BinaryFormat::Binary128)),
            )));
            return;
        } else if let TypeKind::Scalar(scalar) = self.types.nodes[ty.index] {
            let part = scalar.real_type();
            let carrier = match part.half_format() {
                | Some(HalfFormat::Binary16) => Some(LongDouble::from_x87(
                    HalfFormat::Binary16.to_x87(value.to_binary(BinaryFormat::Binary16) as u16),
                )),
                // GCC folds this conversion, which libgcc 13 has no routine
                // for, rounding once.
                | Some(HalfFormat::BFloat16) => Some(LongDouble::from_x87(
                    HalfFormat::BFloat16.to_x87(value.to_binary(BinaryFormat::BFloat16) as u16),
                )),
                | None => match self.floating_precision(part) {
                    | Some(1) => Some(LongDouble::from_double(f64::from(f32::from_bits(
                        value.to_binary(BinaryFormat::Binary32) as u32,
                    )))),
                    | Some(2) => Some(LongDouble::from_double(f64::from_bits(
                        value.to_binary(BinaryFormat::Binary64) as u64,
                    ))),
                    | Some(_) => Some(LongDouble::from_x87(crate::x87::X87::from_bits(
                        value.to_binary(BinaryFormat::X87),
                    ))),
                    // A GNU complex integer type's real part truncates, as
                    // a conversion to its real type does.
                    | None if scalar.complex_integer() => self
                        .types
                        .target
                        .integer(part)
                        .and_then(|(bits, signed)| {
                            let (value, _) = value.saturated_integer(signed, bits.min(128));
                            let value = Integer::int(value.cast_signed()).cast(bits, signed);
                            crate::float_parsing::bits::from_integer(
                                value.value,
                                crate::ir::Type::F80,
                            )
                        })
                        .map(|bits| LongDouble::from_x87(crate::x87::X87::from_bits(bits))),
                    | None => None,
                },
            };
            if let Some(carrier) = carrier {
                // A complex type's imaginary part is zero.
                info.set_floating(Some(super::Floating::real(carrier)));
                return;
            }
        }
        if info.integer.is_none() {
            info.constant = ConstantClass::None;
            info.ice = false;
        }
    }

    /// `left op right` for two constants of one decimal format.
    /// C23: §6.5.6 and §6.5.7, p. 84; PDF p. 97.
    fn decimal_binary(op: BinaryOperator, left: Decimal, right: Decimal) -> Option<Decimal> {
        use BinaryOperator as B;
        Some(match op {
            | B::Addition => left.add(right),
            | B::Subtraction => left.sub(right),
            | B::Multiplication => left.mul(right),
            | B::Division => left.div(right),
            | _ => return None,
        })
    }

    /// A relational or equality operator on two decimal constants: 0 or 1,
    /// and 0 for an unordered pair unless the operator is `!=`.
    /// C23: §6.5.9 and §6.5.10, pp. 86-87; PDF pp. 99-100.
    fn decimal_comparison(op: BinaryOperator, left: Decimal, right: Decimal) -> Option<Integer> {
        use BinaryOperator as B;
        let order = left.compare(right);
        let truth = match op {
            | B::Equal => order == Some(Ordering::Equal),
            | B::NotEqual => order != Some(Ordering::Equal),
            | B::LessThan => order == Some(Ordering::Less),
            | B::LessThanOrEqual => matches!(order, Some(Ordering::Less | Ordering::Equal)),
            | B::GreaterThan => order == Some(Ordering::Greater),
            | B::GreaterThanOrEqual => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
            | _ => return None,
        };
        Some(Integer::int(i128::from(truth)))
    }
}

/// An arithmetic constant converted to the decimal `format`: a decimal
/// value of another format rounded once, an integer rounded once (a GNU
/// complex integer's real part too), and a binary floating value as GCC
/// folds the conversion. Semantic analysis folds with it, and static
/// initializers store what it gives.
/// C23: §6.3.1.4 paragraph 3, §6.3.1.5 and §6.3.1.7, pp. 47-48; PDF
/// pp. 60-61.
pub(crate) fn decimal_constant(
    info: &ExpressionInfo<'_>,
    format: DecimalFormat,
    nodes: &[TypeKind<'_>],
) -> Option<Decimal> {
    if let Some(value) = info.decimal() {
        return Some(if value.format == format {
            value
        } else {
            value.convert(format)
        });
    }
    // The floating carrier holds a GNU complex integer constant's parts
    // exactly; the real part converts as the integer it is, to the cohort
    // member of exponent 0, as GCC folds it.
    let kind = match nodes[info.ty.index] {
        | TypeKind::Atomic(value) => nodes[value.index],
        | kind => kind,
    };
    if let TypeKind::Scalar(scalar) = kind
        && scalar.complex_integer()
    {
        let real = info.floating()?.real;
        let value = crate::float_parsing::bits::to_integer(&real, 128, true)?.cast_signed();
        return Some(Decimal::from_integer(
            format,
            value < 0,
            value.unsigned_abs(),
        ));
    }
    if let Some(value) = info.binary128() {
        return Some(Decimal::from_binary(
            format,
            BinaryFormat::Binary128,
            value.real.to_bits(),
            Cohort::Compiler,
        ));
    }
    if let Some(value) = info.floating() {
        return Some(Decimal::from_binary(
            format,
            BinaryFormat::X87,
            value.real.to_x87().to_bits(),
            Cohort::Compiler,
        ));
    }
    let integer = info.integer.filter(|integer| integer.wide.is_none())?;
    let negative = integer.signed && integer.value < 0;
    let magnitude = if negative {
        integer.value.unsigned_abs()
    } else {
        integer.value.cast_unsigned()
    };
    Some(Decimal::from_integer(format, negative, magnitude))
}

/// The encoding of `value` converted to the binary floating format `float`
/// with one rounding, as libgcc's `__bid_truncddsf` and its kin convert it,
/// and GCC folds the conversion to bfloat16; `None` for another type.
/// C23: §6.3.1.5 paragraph 1, p. 48; PDF p. 61.
pub(crate) fn decimal_float_bits(value: Decimal, float: crate::ir::Type) -> Option<u128> {
    use crate::ir::Type;
    let format = match float {
        | Type::F16 => BinaryFormat::Binary16,
        | Type::BF16 => BinaryFormat::BFloat16,
        | Type::F32 => BinaryFormat::Binary32,
        | Type::F64 => BinaryFormat::Binary64,
        | Type::F80 => BinaryFormat::X87,
        | Type::F128 => BinaryFormat::Binary128,
        | _ => return None,
    };
    Some(value.to_binary(format))
}
