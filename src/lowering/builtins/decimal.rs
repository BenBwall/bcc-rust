//! Classification and magnitude of a decimal floating value, read from its
//! BID encoding as GCC reads it: the sign is the top bit, and the six bits
//! below it say whether the value is an infinity (`11110x`), a quiet NaN
//! (`111110`) or a signaling one (`111111`). GCC 13 tests the sign and the
//! signaling bit so and calls libgcc for the rest (`__bid_unordsd2` for
//! `isnan`, the `isinfd32` routine); the bit tests give the same answers
//! without a call. Whether a finite value is zero or below the least normal
//! value is read from its coefficient and exponent fields too, where
//! libgcc's comparisons would raise the invalid exception for a signaling
//! NaN, which a classification must not raise (C23 §F.3 paragraph 6,
//! p. 515; PDF p. 528).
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
    builtins::FloatOperation,
    decimal_float::DecimalFormat,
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
                let (nonzero, tiny) = self.decimal_magnitude(address, format);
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
                let (nonzero, tiny) = self.decimal_magnitude(address, format);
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

    /// Whether the finite decimal value stored at `address` is nonzero,
    /// and whether its magnitude is below `format`'s least normal value
    /// (`DEC32_MIN`, `1E-95`), read from its fields with integer operations
    /// as libgcc's comparisons read them, without their exceptions. Below
    /// the two bits after the sign, `11` among finite values, the biased
    /// exponent `E` and the coefficient `c` follow; after `11`, `E` and the
    /// coefficient's low bits below an implied `100`. A coefficient of
    /// `10^p` or more is non-canonical and reads as zero. `c × 10^(E -
    /// bias)` is below `10^emin`, where `emin = p - 1 - bias`, when `c <
    /// 10^(p - 1 - E)`. An infinity's or NaN's answers are not read.
    /// IEEE 754-2008: §3.5.2 (BID); C23: §5.2.5.3.4 paragraph 5, p. 31;
    /// PDF p. 44.
    fn decimal_magnitude(&mut self, address: Value, format: DecimalFormat) -> (Value, Value) {
        let (ty, exponent_bits) = match format {
            | DecimalFormat::Decimal32 => (Type::I32, 8),
            | DecimalFormat::Decimal64 => (Type::I64, 10),
            | DecimalFormat::Decimal128 => (Type::I128, 14),
        };
        let bits = self.inst(
            InstData::Load {
                ty,
                flags: InstFlags::default(),
                align: Align::BYTE,
                tag: None,
                addr: address,
            },
            ty,
        );
        let width = ty.bits();
        let coefficient_bits = width - 1 - exponent_bits;
        let field = |this: &mut Self, shift: u32, field_bits: u32| {
            let shift = this.iconst(ty, i128::from(shift));
            let shifted = this.plain(Opcode::Lshr, bits, shift);
            let mask = this.iconst(ty, (1_i128 << field_bits) - 1);
            this.plain(Opcode::And, shifted, mask)
        };
        let top = field(self, width - 3, 2);
        let both = self.iconst(ty, 0b11);
        let large = self.icmp(IntCC::Eq, top, both);
        let small_exponent = field(self, coefficient_bits, exponent_bits);
        let small_coefficient = field(self, 0, coefficient_bits);
        let large_exponent = field(self, coefficient_bits - 2, exponent_bits);
        let low = field(self, 0, coefficient_bits - 2);
        let implied = self.iconst(ty, 1_i128 << coefficient_bits);
        let large_coefficient = self.plain(Opcode::Or, low, implied);
        let exponent = self.choose(large, large_exponent, small_exponent);
        let coefficient = self.choose(large, large_coefficient, small_coefficient);
        let precision = format.precision();
        let zero = self.iconst(ty, 0);
        let greatest = self.iconst(ty, 10_i128.pow(precision) - 1);
        let some = self.icmp(IntCC::Ne, coefficient, zero);
        let canonical = self.icmp(IntCC::Ule, coefficient, greatest);
        let nonzero = self.plain(Opcode::And, some, canonical);
        // `10^(p - 1 - E)` for each exponent below `p - 1`, else 0.
        let mut bound = zero;
        for biased in 0..precision - 1 {
            let at = self.iconst(ty, i128::from(biased));
            let here = self.icmp(IntCC::Eq, exponent, at);
            let power = self.iconst(ty, 10_i128.pow(precision - 1 - biased));
            bound = self.choose(here, power, bound);
        }
        let tiny = self.icmp(IntCC::Ult, coefficient, bound);
        (nonzero, tiny)
    }
}
