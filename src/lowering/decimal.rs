//! Decimal floating values: `_Decimal32`, `_Decimal64` and `_Decimal128`.
//!
//! A decimal value is its BID encoding carried in the binary floating IR
//! type of its width ([`Repr::Decimal`]): `f32`, `f64` or `f128`. No IR
//! floating operation applies to one. Arithmetic, comparisons and every
//! conversion call libgcc's `__bid_*` routines, as GCC's code does on
//! x86-64, and the carrier types cross those calls, and any call, in the
//! registers the x86-64 psABI gives the decimal types (§3.2.3: SSE, and SSE
//! with SSEUP for `_Decimal128`). The interpreter runs the routines through
//! [`crate::decimal_float`], which semantic analysis folds constants with.
//!
//! For `a + b` of `_Decimal64`, lowering calls `__bid_adddd3(a, b)`; for
//! `a < b` it calls `__bid_ltdd2(a, b)` and tests the `long` result below
//! zero; `-a` flips the sign bit (`fneg`), as GCC does.
//!
//! C23: §6.2.5 paragraphs 13-14, pp. 39-40; PDF pp. 52-53; §6.3.1.4-§6.3.1.5,
//! pp. 47-48; PDF pp. 60-61; §6.3.1.8, p. 49; PDF p. 62.

use super::{
    FunctionLowerer,
    LoweringError,
    errors::RuntimeCaller,
    types::Repr,
    work::{
        Item,
        Operand,
    },
};
use crate::{
    decimal_float::{
        BinaryFormat,
        Cohort,
        Decimal,
        DecimalFormat,
    },
    ir::{
        IntCC,
        Opcode,
        Signature,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            BinaryOperator,
            Expression,
            ExpressionType,
        },
        semantic_analysis::{
            ConstantClass,
            TypeId,
        },
    },
};

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// The decimal format of a value of type `ty`, atomic or not.
    pub(super) fn decimal(&self, ty: TypeId) -> Option<DecimalFormat> {
        match super::types::repr(&self.unit.sema.types, ty) {
            | Ok(Repr::Decimal { ty }) => Some(format_of(ty)),
            | _ => None,
        }
    }

    /// `left op right` for two values of the decimal type `ty`: libgcc's
    /// `__bid_{add,sub,mul,div}{sd,dd,td}3`.
    /// C23: §6.5.6 and §6.5.7, p. 84; PDF p. 97.
    pub(super) fn decimal_binary(
        &mut self,
        operator: BinaryOperator,
        [a, b]: [Value; 2],
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        use BinaryOperator as B;
        let format = self
            .decimal(ty)
            .ok_or_else(|| LoweringError::missing("a decimal operation has no format", source))?;
        let operation = match operator {
            | B::Addition => 0,
            | B::Subtraction => 1,
            | B::Multiplication => 2,
            | B::Division => 3,
            | _ =>
                return Err(LoweringError::missing(
                    "a decimal operator has no lowering",
                    source,
                )),
        };
        let carrier = carrier(format);
        let value = self.bid_call(
            ARITHMETIC[operation][index(format)],
            &[carrier, carrier],
            carrier,
            &[a, b],
            source,
        )?;
        Ok(Item {
            operand: Operand::Value(value),
            ty,
        })
    }

    /// The comparison `cc` of two decimal values of `format`: libgcc's
    /// routine, whose `long` result the condition tests against zero as
    /// GCC's code does (`__bid_ltdd2` is negative when `a < b`). A NaN
    /// makes every comparison false but `!=`.
    /// C23: §6.5.9 and §6.5.10, pp. 86-87; PDF pp. 99-100.
    pub(super) fn decimal_compare(
        &mut self,
        cc: IntCC,
        [a, b]: [Value; 2],
        format: DecimalFormat,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let (routine, test) = match cc {
            | IntCC::Eq => (0, IntCC::Eq),
            | IntCC::Ne => (1, IntCC::Ne),
            | IntCC::Slt | IntCC::Ult => (2, IntCC::Slt),
            | IntCC::Sle | IntCC::Ule => (3, IntCC::Sle),
            | IntCC::Sgt | IntCC::Ugt => (4, IntCC::Sgt),
            | IntCC::Sge | IntCC::Uge => (5, IntCC::Sge),
        };
        let carrier = carrier(format);
        let result = self.bid_call(
            COMPARISON[routine][index(format)],
            &[carrier, carrier],
            Type::I64,
            &[a, b],
            source,
        )?;
        let zero = self.iconst(Type::I64, 0);
        Ok(self.icmp(test, result, zero))
    }

    /// `__builtin_isless` and its siblings on decimal operands: libgcc's
    /// comparisons, which are false for an unordered pair, and its `unord`
    /// routine.
    /// C23: §7.12.17, pp. 280-282; PDF pp. 293-295.
    pub(super) fn decimal_builtin_compare(
        &mut self,
        compare: crate::builtins::FloatCompare,
        operands: [Value; 2],
        format: DecimalFormat,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        use crate::builtins::FloatCompare as F;
        Ok(match compare {
            | F::Less => self.decimal_compare(IntCC::Slt, operands, format, source)?,
            | F::LessEqual => self.decimal_compare(IntCC::Sle, operands, format, source)?,
            | F::Greater => self.decimal_compare(IntCC::Sgt, operands, format, source)?,
            | F::GreaterEqual => self.decimal_compare(IntCC::Sge, operands, format, source)?,
            | F::EqualSignaling => self.decimal_compare(IntCC::Eq, operands, format, source)?,
            | F::LessGreater => {
                let less = self.decimal_compare(IntCC::Slt, operands, format, source)?;
                let greater = self.decimal_compare(IntCC::Sgt, operands, format, source)?;
                self.binary_inst(Opcode::Or, crate::ir::InstFlags::empty(), less, greater)
            },
            | F::Unordered => {
                let carrier = carrier(format);
                let result = self.bid_call(
                    UNORDERED[index(format)],
                    &[carrier, carrier],
                    Type::I64,
                    &operands,
                    source,
                )?;
                let zero = self.iconst(Type::I64, 0);
                self.icmp(IntCC::Ne, result, zero)
            },
        })
    }

    /// Whether the decimal `value` is nonzero, a NaN included: GCC tests
    /// `value != 0` with `__bid_ne{sd,dd,td}2`.
    /// C23: §6.3.1.2 paragraph 1, p. 47; PDF p. 60.
    pub(super) fn decimal_truth(
        &mut self,
        value: Value,
        format: DecimalFormat,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let zero = self.decimal_zero(format);
        self.decimal_compare(IntCC::Ne, [value, zero], format, source)
    }

    /// The decimal zero 0E0 of `format`, GCC's `__imag__` of a real decimal
    /// value.
    pub(super) fn decimal_zero(&mut self, format: DecimalFormat) -> Value {
        self.fconst(carrier(format), Decimal::zero(format, false).bits)
    }

    /// The positive infinity of `format`, `__builtin_infd32 ()` and its kin.
    pub(super) fn decimal_infinity(&mut self, format: DecimalFormat) -> Value {
        self.decimal_value(Decimal::infinity(format, false))
    }

    /// The constant `value` in its format's carrier.
    pub(super) fn decimal_value(&mut self, value: Decimal) -> Value {
        self.fconst(carrier(value.format), value.bits)
    }

    /// `value` plus or minus one, for `++` and `--`.
    /// C23: §6.5.3.5 and §6.5.4.1, pp. 78 and 81; PDF pp. 91 and 94.
    pub(super) fn decimal_step(
        &mut self,
        value: Value,
        ty: TypeId,
        increment: bool,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let format = self
            .decimal(ty)
            .ok_or_else(|| LoweringError::missing("a decimal step has no format", source))?;
        let one = self.fconst(carrier(format), Decimal::finite(format, false, 1, 0).bits);
        let operator = if increment {
            BinaryOperator::Addition
        } else {
            BinaryOperator::Subtraction
        };
        let item = self.decimal_binary(operator, [value, one], ty, source)?;
        self.value(item, source)
    }

    /// `item` converted to `to` when either type is decimal: through
    /// libgcc's conversion routines between the decimal formats, with every
    /// integer width and with the binary floating formats; a conversion to
    /// `_Bool` compares with zero.
    /// C23: §6.3.1.2, §6.3.1.4 and §6.3.1.5, pp. 47-48; PDF pp. 60-61.
    pub(super) fn convert_decimal(
        &mut self,
        item: Item,
        to: TypeId,
        target: Repr,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let from = self.repr(item.ty, source)?;
        self.convert_decimal_from(item, from, to, target, source)
    }

    /// [`Self::convert_decimal`] of `item` represented as `from`, which
    /// for a `_Float16` excess is its `float` carrier.
    pub(super) fn convert_decimal_from(
        &mut self,
        item: Item,
        from: Repr,
        to: TypeId,
        target: Repr,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let unsupported = || LoweringError::missing("a decimal conversion has no lowering", source);
        // A `_BitInt` wider than 128 bits is held in memory; GCC converts
        // it with libgcc's `__bid_floatbitint*` and `__bid_fix*bitint`
        // routines, which bcc does not call.
        if matches!(
            (from, target),
            (Repr::Aggregate, Repr::Decimal { .. }) | (Repr::Decimal { .. }, Repr::Aggregate)
        ) {
            return Err(LoweringError::unsupported(
                super::errors::Construct::WideBitIntDecimal,
                source,
            ));
        }
        // A complex value converts through its real part, and a decimal
        // value to a complex type gives its real part, the imaginary part
        // zero (C23 §6.3.1.7, p. 48; PDF p. 61), for GNU complex integer
        // types as for the floating ones.
        if let Repr::Complex { .. } = from {
            return self.convert_complex(item, to, source);
        }
        if let Repr::Complex { .. } = target
            && let Operand::Value(_) = item.operand
        {
            let part = self.part_repr(to, source)?;
            let real = self.convert_decimal_from(item, from, to, part, source)?;
            let real = self.value(real, source)?;
            let zero = self.part_zero(part);
            let operand = self.complex_pair([real, zero]);
            return Ok(Item { operand, ty: to });
        }
        // GCC widens a `__bf16` exactly to `float` first (`__extendbfsf2`).
        if let (Repr::Float { ty: Type::BF16 }, Repr::Decimal { .. }) = (from, target)
            && let Operand::Value(value) = item.operand
        {
            let wide = Item {
                operand: Operand::Value(self.widen_half(value)),
                ty:      item.ty,
            };
            let float = Repr::Float { ty: Type::F32 };
            return self.convert_decimal_from(wide, float, to, target, source);
        }
        let value = match item.operand {
            | Operand::Truth(truth) => self.extend(truth, false, Type::I32),
            | Operand::Value(value) => value,
            | Operand::Void => {
                return Ok(Item {
                    operand: Operand::Void,
                    ty:      to,
                });
            },
            | _ => return Err(unsupported()),
        };
        let from = match item.operand {
            | Operand::Truth(_) => Repr::Bool,
            | _ => from,
        };
        let converted = match (from, target) {
            | (_, Repr::Void) =>
                return Ok(Item {
                    operand: Operand::Void,
                    ty:      to,
                }),
            | (Repr::Decimal { ty: a }, Repr::Decimal { ty: b }) if a == b => value,
            | (Repr::Decimal { ty: a }, Repr::Decimal { ty: b }) => self.bid_call(
                DECIMAL[index(format_of(a))][index(format_of(b))],
                &[a],
                b,
                &[value],
                source,
            )?,
            | (Repr::Decimal { ty }, Repr::Bool) => {
                let truth = self.decimal_truth(value, format_of(ty), source)?;
                self.extend(truth, false, Type::I8)
            },
            // GCC folds a constant's conversion, saturated to the integer's
            // range, where libgcc's routine gives the integer indefinite.
            | (
                Repr::Decimal { ty },
                Repr::Int {
                    ty: int,
                    signed,
                    width,
                },
            ) if let Some(bits) = self.draft.float_constant(value) => {
                let (bits, _) = Decimal::from_bits(bits, format_of(ty))
                    .saturated_integer(signed, u32::from(width));
                let converted = self.iconst(int, bits.cast_signed());
                self.normalize(converted, target)
            },
            | (
                Repr::Decimal { ty },
                Repr::Int {
                    ty: int, signed, ..
                },
            ) => {
                let (routine, result) = integer_routine(int, signed);
                let converted = self.bid_call(
                    TO_INTEGER[routine][index(format_of(ty))],
                    &[ty],
                    result,
                    &[value],
                    source,
                )?;
                let converted = self.extend(converted, signed, int);
                self.normalize(converted, target)
            },
            // GCC folds a constant's conversion to `__bf16`, which has no
            // routine to call.
            | (Repr::Decimal { ty }, Repr::Float { ty: Type::BF16 })
                if let Some(bits) = self.draft.float_constant(value) =>
                self.fconst(
                    Type::BF16,
                    Decimal::from_bits(bits, format_of(ty)).to_binary(BinaryFormat::BFloat16),
                ),
            | (Repr::Decimal { ty }, Repr::Float { ty: float }) => {
                let binary = binary_index(float).ok_or_else(unsupported)?;
                self.bid_call(
                    TO_BINARY[index(format_of(ty))][binary],
                    &[ty],
                    float,
                    &[value],
                    source,
                )?
            },
            // GCC folds an integer constant's conversion exactly, where
            // libgcc's `__bid_floatsisd` mistakes the most negative `int`.
            | (
                Repr::Int {
                    ty: int, signed, ..
                },
                Repr::Decimal { ty },
            ) if let Some(constant) = self.draft.constant(value) => {
                let exact = self.cast_constant(constant, int, signed, Type::I128);
                let (negative, magnitude) = if signed {
                    (exact < 0, exact.unsigned_abs())
                } else {
                    (false, exact.cast_unsigned())
                };
                self.fconst(
                    ty,
                    Decimal::from_integer(format_of(ty), negative, magnitude).bits,
                )
            },
            | (
                Repr::Int {
                    ty: int, signed, ..
                },
                Repr::Decimal { ty },
            ) => {
                let (routine, wide) = integer_routine(int, signed);
                let value = self.extend(value, signed, wide);
                self.bid_call(
                    FROM_INTEGER[routine][index(format_of(ty))],
                    &[wide],
                    ty,
                    &[value],
                    source,
                )?
            },
            | (Repr::Bool, Repr::Decimal { ty }) => {
                let value = self.extend(value, false, Type::I32);
                self.bid_call(
                    FROM_INTEGER[1][index(format_of(ty))],
                    &[Type::I32],
                    ty,
                    &[value],
                    source,
                )?
            },
            // GCC folds the conversion of a constant, to the cohort member
            // its scientific spelling names, where libgcc's routine keeps an
            // integer's exponent 0: `(_Decimal64)1.0` is 10E-1, not 1E0.
            | (Repr::Float { ty: float }, Repr::Decimal { ty })
                if let Some(bits) = self.draft.float_constant(value)
                    && let Some(binary) = binary_format(float) =>
                self.fconst(
                    ty,
                    Decimal::from_binary(format_of(ty), binary, bits, Cohort::Compiler).bits,
                ),
            | (Repr::Float { ty: float }, Repr::Decimal { ty }) => {
                let routines = binary_index(float)
                    .and_then(|binary| FROM_BINARY.get(binary))
                    .ok_or_else(unsupported)?;
                self.bid_call(
                    routines[index(format_of(ty))],
                    &[float],
                    ty,
                    &[value],
                    source,
                )?
            },
            | _ => return Err(unsupported()),
        };
        Ok(Item {
            operand: Operand::Value(converted),
            ty:      to,
        })
    }

    /// Notes the casts around `cast` whose conversion GCC's folder drops:
    /// `(T)(M)x`, where one of `x`'s type and `M` is a binary and the other
    /// a decimal floating type and `M` has at least the precision of `x`'s,
    /// is `(T)x` for an arithmetic `T` (GCC's `fold_unary`, through
    /// `match.pd`: "the intermediate and initial types are either both
    /// float [...] we don't need the middle conversion if the former is
    /// wider than the latter"). The conversion to `T` may be another cast
    /// or the one recorded on `cast`: `double r = (_Decimal32)f;` stores
    /// `f`, where C23 §6.3.1.5 rounds it to `_Decimal32` first. A constant
    /// operand's conversion folds before the outer one, and stays.
    pub(super) fn note_dropped_casts(
        &mut self,
        cast: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let ExpressionType::Cast {
            operand_expression, ..
        } = cast.kind
        else {
            return Ok(());
        };
        let mut inner = operand_expression;
        while let ExpressionType::Parenthesized { expression } = inner.kind {
            inner = expression;
        }
        let outer = self.info(cast)?.ty;
        if self.drops_middle_conversion(inner, outer)? {
            self.drop_cast(inner)?;
        }
        if let Some(conversion) = self.conversions(cast).first()
            && self.drops_middle_conversion(cast, conversion.ty)?
        {
            self.drop_cast(cast)?;
        }
        Ok(())
    }

    /// Drops the conversion of the cast `cast`, which semantic analysis
    /// records on its operand: the cast then yields its operand's value.
    fn drop_cast(&mut self, cast: &'tu Expression<'tu>) -> Result<(), LoweringError> {
        let ExpressionType::Cast {
            operand_expression, ..
        } = cast.kind
        else {
            return Ok(());
        };
        let ty = self.info(cast)?.ty;
        _ = self.dropped_casts.insert(std::ptr::from_ref(cast).addr());
        _ = self
            .dropped_conversions
            .insert(std::ptr::from_ref(operand_expression).addr(), ty);
        Ok(())
    }

    /// Whether the conversion of `operand` to `ty` belongs to a cast whose
    /// conversion GCC's folder drops ([`Self::note_dropped_casts`]).
    pub(super) fn dropped_conversion(&self, operand: &'tu Expression<'tu>, ty: TypeId) -> bool {
        self.dropped_conversions
            .get(&std::ptr::from_ref(operand).addr())
            .is_some_and(|cast| cast.index == ty.index)
    }

    /// Whether GCC's folder dropped the conversion of the cast
    /// `expression` ([`Self::note_dropped_casts`]).
    pub(super) fn dropped_cast(&self, expression: &'tu Expression<'tu>) -> bool {
        let mut expression = expression;
        while let ExpressionType::Parenthesized { expression: inner } = expression.kind {
            expression = inner;
        }
        self.dropped_casts
            .contains(&std::ptr::from_ref(expression).addr())
    }

    /// Whether GCC drops the cast `middle` when its value converts on to
    /// `to` ([`Self::note_dropped_casts`]).
    fn drops_middle_conversion(
        &self,
        middle: &'tu Expression<'tu>,
        to: TypeId,
    ) -> Result<bool, LoweringError> {
        let ExpressionType::Cast {
            operand_expression, ..
        } = middle.kind
        else {
            return Ok(false);
        };
        let info = self.info(middle)?;
        if info.constant == ConstantClass::Arithmetic {
            return Ok(false);
        }
        let types = &self.unit.sema.types;
        // A real floating type's precision, and whether it is decimal.
        let real = |ty| match super::types::repr(types, ty) {
            | Ok(Repr::Float { ty }) => Some((ty.bits(), false)),
            | Ok(Repr::Decimal { ty }) => Some((ty.bits(), true)),
            | _ => None,
        };
        let (Some((precision, decimal)), Some((inside, inside_decimal))) =
            (real(info.ty), real(self.info(operand_expression)?.ty))
        else {
            return Ok(false);
        };
        let arithmetic = match super::types::repr(types, to) {
            | Ok(Repr::Int { .. } | Repr::Bool | Repr::Float { .. } | Repr::Decimal { .. }) => true,
            | Ok(Repr::Complex { component }) => component.is_float(),
            | _ => false,
        };
        Ok(decimal != inside_decimal && precision >= inside && arithmetic)
    }

    /// Calls libgcc's routine `name`, whose parameters are `params` and
    /// whose result is `result`.
    fn bid_call(
        &mut self,
        name: &'static str,
        params: &[Type],
        result: Type,
        args: &[Value],
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let signature = Signature {
            params,
            aggregates: &[],
            noundef: &[],
            result: Some(result),
            variadic: false,
            variadic_fixed: None,
            extensions: &[],
            result_extension: None,
            result_noundef: false,
            variadic_noundef: false,
            chain: false,
        };
        let function = self.unit.runtime_function(
            name,
            signature,
            RuntimeCaller::Operation("decimal floating arithmetic"),
            source,
        )?;
        Ok(self
            .call_runtime(function, args, Some(result))
            .expect("a decimal routine has a result"))
    }

    /// Records, in debug builds, that `operand` carries a value of the
    /// decimal type `ty`, for [`Self::assert_binary_floating`].
    pub(super) fn note_decimal_carrier(&mut self, operand: Operand, ty: TypeId) {
        if cfg!(debug_assertions)
            && let Operand::Value(value) = operand
            && self.decimal(ty).is_some()
        {
            _ = self.decimal_carriers.insert(value);
        }
    }

    /// Panics, in debug builds, when the binary floating instruction
    /// `opcode` would read a decimal carrier: the carrier holds a BID
    /// encoding, which only libgcc's routines and `fneg` interpret, so the
    /// instruction would compute a wrong value rather than fail. A lowering
    /// path that forgets to ask [`Self::decimal`] fails here in tests.
    pub(super) fn assert_binary_floating(&self, opcode: Opcode, operands: &[Value]) {
        if cfg!(debug_assertions) {
            for operand in operands {
                assert!(
                    !self.decimal_carriers.contains(operand),
                    "lowering built a binary floating `{opcode}` on the decimal value {operand}"
                );
            }
        }
    }

    /// `-value` of a decimal: its sign bit flipped, a NaN's too, as GCC
    /// flips it (IEEE 754-2008 §5.5.1). The carrier's `fneg` is that flip.
    pub(super) fn decimal_negate(&mut self, value: Value) -> Value {
        let ty = self.draft.value_type(value);
        self.convert(Opcode::Fneg, ty, value)
    }
}

/// The IR type that carries a value of `format`.
const fn carrier(format: DecimalFormat) -> Type {
    super::types::decimal_carrier(format)
}

/// The decimal format a carrier type holds.
const fn format_of(carrier: Type) -> DecimalFormat {
    match carrier {
        | Type::F32 => DecimalFormat::Decimal32,
        | Type::F64 => DecimalFormat::Decimal64,
        | _ => DecimalFormat::Decimal128,
    }
}

/// The column of `format` in the routine tables: libgcc's mode names `sd`,
/// `dd` and `td`.
const fn index(format: DecimalFormat) -> usize {
    match format {
        | DecimalFormat::Decimal32 => 0,
        | DecimalFormat::Decimal64 => 1,
        | DecimalFormat::Decimal128 => 2,
    }
}

/// The column of a binary floating type in the conversion tables: `hf`,
/// `sf`, `df`, `xf` and `tf`. bfloat16 has no routine.
const fn binary_index(ty: Type) -> Option<usize> {
    Some(match ty {
        | Type::F16 => 0,
        | Type::F32 => 1,
        | Type::F64 => 2,
        | Type::F80 => 3,
        | Type::F128 => 4,
        | Type::BF16 => 5,
        | _ => return None,
    })
}

/// The binary format of a binary floating IR type.
const fn binary_format(ty: Type) -> Option<BinaryFormat> {
    Some(match ty {
        | Type::F16 => BinaryFormat::Binary16,
        | Type::F32 => BinaryFormat::Binary32,
        | Type::F64 => BinaryFormat::Binary64,
        | Type::F80 => BinaryFormat::X87,
        | Type::F128 => BinaryFormat::Binary128,
        | _ => return None,
    })
}

/// The row of an integer conversion routine for an integer of IR type `ty`
/// and its signedness, and the integer type the routine takes or gives: a
/// type narrower than `int` converts as `int` or `unsigned int` by its own
/// signedness, as GCC's code does (`(unsigned char)x` calls
/// `__bid_fixunsddsi`, whose flags for a negative value differ from
/// `__bid_fixddsi`'s).
const fn integer_routine(ty: Type, signed: bool) -> (usize, Type) {
    let unsigned = if signed { 0 } else { 1 };
    match ty {
        | Type::I1 | Type::I8 | Type::I16 | Type::I32 => (unsigned, Type::I32),
        | Type::I64 => (2 + unsigned, Type::I64),
        | _ => (4 + unsigned, Type::I128),
    }
}

/// `__bid_{add,sub,mul,div}` by format.
const ARITHMETIC: [[&str; 3]; 4] = [
    ["__bid_addsd3", "__bid_adddd3", "__bid_addtd3"],
    ["__bid_subsd3", "__bid_subdd3", "__bid_subtd3"],
    ["__bid_mulsd3", "__bid_muldd3", "__bid_multd3"],
    ["__bid_divsd3", "__bid_divdd3", "__bid_divtd3"],
];

/// `__bid_{eq,ne,lt,le,gt,ge}` by format.
const COMPARISON: [[&str; 3]; 6] = [
    ["__bid_eqsd2", "__bid_eqdd2", "__bid_eqtd2"],
    ["__bid_nesd2", "__bid_nedd2", "__bid_netd2"],
    ["__bid_ltsd2", "__bid_ltdd2", "__bid_lttd2"],
    ["__bid_lesd2", "__bid_ledd2", "__bid_letd2"],
    ["__bid_gtsd2", "__bid_gtdd2", "__bid_gttd2"],
    ["__bid_gesd2", "__bid_gedd2", "__bid_getd2"],
];

/// `__bid_unord` by format: nonzero when an operand is a NaN.
const UNORDERED: [&str; 3] = ["__bid_unordsd2", "__bid_unorddd2", "__bid_unordtd2"];

/// Between the decimal formats, by source and then destination format.
const DECIMAL: [[&str; 3]; 3] = [
    ["", "__bid_extendsddd2", "__bid_extendsdtd2"],
    ["__bid_truncddsd2", "", "__bid_extendddtd2"],
    ["__bid_trunctdsd2", "__bid_trunctddd2", ""],
];

/// To an integer: `fix` for `int`, `fixuns` for `unsigned int`, then
/// `long` and `__int128`, by format.
const TO_INTEGER: [[&str; 3]; 6] = [
    ["__bid_fixsdsi", "__bid_fixddsi", "__bid_fixtdsi"],
    ["__bid_fixunssdsi", "__bid_fixunsddsi", "__bid_fixunstdsi"],
    ["__bid_fixsddi", "__bid_fixdddi", "__bid_fixtddi"],
    ["__bid_fixunssddi", "__bid_fixunsdddi", "__bid_fixunstddi"],
    ["__bid_fixsdti", "__bid_fixddti", "__bid_fixtdti"],
    ["__bid_fixunssdti", "__bid_fixunsddti", "__bid_fixunstdti"],
];

/// From an integer, in the rows of [`TO_INTEGER`].
const FROM_INTEGER: [[&str; 3]; 6] = [
    ["__bid_floatsisd", "__bid_floatsidd", "__bid_floatsitd"],
    [
        "__bid_floatunssisd",
        "__bid_floatunssidd",
        "__bid_floatunssitd",
    ],
    ["__bid_floatdisd", "__bid_floatdidd", "__bid_floatditd"],
    [
        "__bid_floatunsdisd",
        "__bid_floatunsdidd",
        "__bid_floatunsditd",
    ],
    ["__bid_floattisd", "__bid_floattidd", "__bid_floattitd"],
    [
        "__bid_floatunstisd",
        "__bid_floatunstidd",
        "__bid_floatunstitd",
    ],
];

/// To a binary format, by decimal format and then `hf`, `sf`, `df`, `xf`,
/// `tf`. libgcc names a conversion to a wider format `extend`.
/// To `_Float16`, `float`, `double`, `long double`, `__float128` and
/// `__bf16`; libgcc 13 defines no `__bid_trunc*bf`, so a program that
/// converts a run-time decimal value to `__bf16` links with neither GCC nor
/// bcc.
const TO_BINARY: [[&str; 6]; 3] = [
    [
        "__bid_truncsdhf",
        "__bid_truncsdsf",
        "__bid_extendsddf",
        "__bid_extendsdxf",
        "__bid_extendsdtf",
        "__bid_truncsdbf",
    ],
    [
        "__bid_truncddhf",
        "__bid_truncddsf",
        "__bid_truncdddf",
        "__bid_extendddxf",
        "__bid_extendddtf",
        "__bid_truncddbf",
    ],
    [
        "__bid_trunctdhf",
        "__bid_trunctdsf",
        "__bid_trunctddf",
        "__bid_trunctdxf",
        "__bid_trunctdtf",
        "__bid_trunctdbf",
    ],
];

/// From a binary format, by `hf`, `sf`, `df`, `xf`, `tf` and then decimal
/// format.
const FROM_BINARY: [[&str; 3]; 5] = [
    ["__bid_extendhfsd", "__bid_extendhfdd", "__bid_extendhftd"],
    ["__bid_extendsfsd", "__bid_extendsfdd", "__bid_extendsftd"],
    ["__bid_truncdfsd", "__bid_extenddfdd", "__bid_extenddftd"],
    ["__bid_truncxfsd", "__bid_truncxfdd", "__bid_extendxftd"],
    ["__bid_trunctfsd", "__bid_trunctfdd", "__bid_extendtftd"],
];

/// Every libgcc routine lowering calls.
#[cfg(test)]
pub(crate) fn routines() -> impl Iterator<Item = &'static str> {
    ARITHMETIC
        .iter()
        .chain(&COMPARISON)
        .chain([&UNORDERED])
        .chain(&DECIMAL)
        .chain(&TO_INTEGER)
        .chain(&FROM_INTEGER)
        .chain(&FROM_BINARY)
        .flatten()
        .chain(TO_BINARY.iter().flatten())
        .copied()
        .filter(|name| !name.is_empty())
}
