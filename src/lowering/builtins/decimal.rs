//! Classification and magnitude of a decimal floating value, read from its
//! BID encoding as GCC reads it: the sign is the top bit, and the six bits
//! below it say whether the value is an infinity (`11110x`), a quiet NaN
//! (`111110`) or a signaling one (`111111`). GCC 13 tests the sign and the
//! signaling bit so and calls libgcc for the rest (`__bid_unordsd2` for
//! `isnan`, the `isinfd32` routine); the bit tests give the same answers
//! without a call. Whether a finite value is zero or below the least normal
//! value takes libgcc's comparisons, as GCC's own expansion of
//! `__builtin_isnormal` would (it fails with an internal error in GCC 13).
//!
//! C23: §7.12.3, pp. 238-241; PDF pp. 251-254; §7.12.7.3, p. 255;
//! PDF p. 268 (`fabsd32`); §5.2.5.3.4 paragraph 5, p. 31; PDF p. 44
//! (`DEC32_MIN`). IEEE 754-2008: §3.5.2 (the BID encoding).

use super::{
    FunctionLowerer,
    Item,
    LoweringError,
};
use crate::{
    builtins::{
        FloatCompare,
        FloatOperation,
    },
    decimal_float::{
        Decimal,
        DecimalFormat,
    },
    ir::{
        Align,
        InstData,
        InstFlags,
        IntCC,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        semantic_analysis::TypeId,
    },
};

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// `operation` of the decimal `value` of type `operand` in `format`,
    /// after the `int` class arguments of `__builtin_fpclassify`. A
    /// signbit is what GCC's code gives: the sign bit itself in a
    /// `_Decimal32`'s word (`INT_MIN`), and 1 for the wider formats; an
    /// infinity's `isinf` is 1 whatever its sign, as libgcc's `isinfd32`
    /// gives it.
    pub(in crate::lowering) fn decimal_floating_builtin(
        &mut self,
        operation: FloatOperation,
        classes: &[Item],
        value: Value,
        operand: TypeId,
        format: DecimalFormat,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let (address, _) = self.floating_sign_byte(value, operand, source)?;
        // The word that holds the sign and the combination field.
        let (word_type, offset) = match format {
            | DecimalFormat::Decimal32 => (Type::I32, 0),
            | DecimalFormat::Decimal64 => (Type::I64, 0),
            | DecimalFormat::Decimal128 => (Type::I64, 8),
        };
        let word_address = self.offset_address(address, offset);
        let word = self.inst(
            InstData::Load {
                ty:    word_type,
                flags: InstFlags::default(),
                align: Align::BYTE,
                tag:   None,
                addr:  word_address,
            },
            word_type,
        );
        let width = word_type.bits();
        if operation == FloatOperation::Fabs {
            let magnitude_mask = self.iconst(word_type, i128::from(u64::MAX >> (65 - width)));
            let magnitude = self.plain(Opcode::And, word, magnitude_mask);
            _ = self.draft.push(
                self.memory_op(InstData::Store {
                    ty:    word_type,
                    flags: InstFlags::default(),
                    align: Align::BYTE,
                    tag:   None,
                    args:  [magnitude, word_address],
                }),
                None,
            );
            let ty = self.draft.value_type(value);
            return Ok(self.inst(
                InstData::Load {
                    ty,
                    flags: InstFlags::default(),
                    align: Align::BYTE,
                    tag: None,
                    addr: address,
                },
                ty,
            ));
        }
        let zero_word = self.iconst(word_type, 0);
        let negative = self.icmp(IntCC::Slt, word, zero_word);
        if operation == FloatOperation::Signbit {
            return Ok(if format == DecimalFormat::Decimal32 {
                let sign = self.iconst(Type::I32, i128::from(i32::MIN));
                self.plain(Opcode::And, word, sign)
            } else {
                self.extend(negative, false, Type::I32)
            });
        }
        let shift = self.iconst(word_type, i128::from(width - 7));
        let shifted = self.plain(Opcode::Lshr, word, shift);
        let field_mask = self.iconst(word_type, 0x3F);
        let field = self.plain(Opcode::And, shifted, field_mask);
        let nan_field = self.iconst(word_type, 0x3E);
        let nan = self.icmp(IntCC::Uge, field, nan_field);
        let special_field = self.iconst(word_type, 0x3C);
        let special = self.icmp(IntCC::Uge, field, special_field);
        let true_value = self.iconst(Type::I1, 1);
        let finite = self.plain(Opcode::Xor, special, true_value);
        let not_nan = self.plain(Opcode::Xor, nan, true_value);
        let infinite = self.plain(Opcode::And, special, not_nan);
        let truth = match operation {
            | FloatOperation::Isnan => nan,
            | FloatOperation::Isinf => infinite,
            | FloatOperation::Isfinite => finite,
            | FloatOperation::Issignaling => {
                let signaling_field = self.iconst(word_type, 0x3F);
                self.icmp(IntCC::Eq, field, signaling_field)
            },
            | FloatOperation::IsinfSign => {
                let one = self.iconst(Type::I32, 1);
                let minus_one = self.iconst(Type::I32, -1);
                let zero = self.iconst(Type::I32, 0);
                let signed = self.choose(negative, minus_one, one);
                return Ok(self.choose(infinite, signed, zero));
            },
            | FloatOperation::Isnormal => {
                let (nonzero, tiny) = self.decimal_magnitude(value, address, format, source)?;
                let normal = self.plain(Opcode::And, finite, nonzero);
                let not_tiny = self.plain(Opcode::Xor, tiny, true_value);
                self.plain(Opcode::And, normal, not_tiny)
            },
            | FloatOperation::Fpclassify => {
                let &[
                    nan_class,
                    infinite_class,
                    normal_class,
                    subnormal_class,
                    zero_class,
                ] = classes
                else {
                    return Err(LoweringError::missing(
                        "fpclassify has no class arguments",
                        source,
                    ));
                };
                let nan_class = self.value(nan_class, source)?;
                let infinite_class = self.value(infinite_class, source)?;
                let normal_class = self.value(normal_class, source)?;
                let subnormal_class = self.value(subnormal_class, source)?;
                let zero_class = self.value(zero_class, source)?;
                let (nonzero, tiny) = self.decimal_magnitude(value, address, format, source)?;
                let finite_class = self.choose(tiny, subnormal_class, normal_class);
                let finite_class = self.choose(nonzero, finite_class, zero_class);
                let special_class = self.choose(nan, nan_class, infinite_class);
                return Ok(self.choose(special, special_class, finite_class));
            },
            | FloatOperation::Isfpclass
            | FloatOperation::Issubnormal
            | FloatOperation::Iszero
            | FloatOperation::Copysign
            | FloatOperation::Fabs
            | FloatOperation::Signbit
            | FloatOperation::Compare(_) =>
                return Err(LoweringError::unsupported(
                    super::super::Construct::Builtin,
                    source,
                )),
        };
        Ok(self.extend(truth, false, Type::I32))
    }

    /// Whether the decimal `value`, stored at `address`, is nonzero, and
    /// whether its magnitude is below `format`'s least normal value
    /// (`DEC32_MIN`, `1E-95`): libgcc's `__bid_nesd2` against zero and
    /// `__bid_ltsd2` of the magnitude, which are true and false for a NaN.
    fn decimal_magnitude(
        &mut self,
        value: Value,
        address: Value,
        format: DecimalFormat,
        source: SourceVectors,
    ) -> Result<(Value, Value), LoweringError> {
        let nonzero = self.decimal_truth(value, format, source)?;
        let ty = self.draft.value_type(value);
        // The sign bit is the top bit of the value's last byte.
        let sign_byte = self.offset_address(address, u64::from(ty.bits() / 8 - 1));
        let byte = self.inst(
            InstData::Load {
                ty:    Type::I8,
                flags: InstFlags::default(),
                align: Align::BYTE,
                tag:   None,
                addr:  sign_byte,
            },
            Type::I8,
        );
        let magnitude_mask = self.iconst(Type::I8, 0x7F);
        let magnitude_byte = self.plain(Opcode::And, byte, magnitude_mask);
        _ = self.draft.push(
            self.memory_op(InstData::Store {
                ty:    Type::I8,
                flags: InstFlags::default(),
                align: Align::BYTE,
                tag:   None,
                args:  [magnitude_byte, sign_byte],
            }),
            None,
        );
        let magnitude = self.inst(
            InstData::Load {
                ty,
                flags: InstFlags::default(),
                align: Align::BYTE,
                tag: None,
                addr: address,
            },
            ty,
        );
        let least_normal = self.decimal_value(least_normal(format));
        let tiny = self.decimal_builtin_compare(
            FloatCompare::Less,
            [magnitude, least_normal],
            format,
            source,
        )?;
        Ok((nonzero, tiny))
    }
}

/// `1E-95`, `1E-383` or `1E-6143`: `10^emin`, the least normal value.
/// C23: §5.2.5.3.4 paragraph 5, p. 31; PDF p. 44.
#[expect(
    clippy::cast_possible_wrap,
    reason = "A decimal precision is at most 34."
)]
const fn least_normal(format: DecimalFormat) -> Decimal {
    Decimal::finite(
        format,
        false,
        1,
        format.precision() as i32 - 1 - format.bias(),
    )
}
