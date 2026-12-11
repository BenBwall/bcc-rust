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
        parsing::syntax::BinaryOperator,
        semantic_analysis::TypeId,
    },
};

impl FunctionLowerer<'_, '_, '_, '_, '_> {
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
        let zero = self.fconst(carrier(format), Decimal::zero(format, false).bits);
        self.decimal_compare(IntCC::Ne, [value, zero], format, source)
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
        let unsupported = || LoweringError::missing("a decimal conversion has no lowering", source);
        // A complex value converts through its real part, and a decimal
        // value to a complex type gives its real part, the imaginary part
        // zero (C23 §6.3.1.7, p. 48; PDF p. 61).
        if let (Repr::Complex { component }, Repr::Decimal { ty }) = (from, target) {
            let binary = binary_index(component).ok_or_else(unsupported)?;
            let [real, _] = self.complex_parts(item, source)?;
            let value = self.bid_call(
                FROM_BINARY[binary][index(format_of(ty))],
                &[component],
                ty,
                &[real],
                source,
            )?;
            return Ok(Item {
                operand: Operand::Value(value),
                ty:      to,
            });
        }
        if let (Repr::Decimal { ty }, Repr::Complex { component }) = (from, target)
            && let Operand::Value(value) = item.operand
        {
            let binary = binary_index(component).ok_or_else(unsupported)?;
            let real = self.bid_call(
                TO_BINARY[index(format_of(ty))][binary],
                &[ty],
                component,
                &[value],
                source,
            )?;
            let zero = self.fconst(component, 0);
            let operand = self.complex_pair([real, zero]);
            return Ok(Item { operand, ty: to });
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
                let binary = binary_index(float).ok_or_else(unsupported)?;
                self.bid_call(
                    FROM_BINARY[binary][index(format_of(ty))],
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
/// type narrower than `int` converts as `int`, as GCC's code does, and only
/// `unsigned int`, `unsigned long` and `unsigned __int128` use the unsigned
/// routines.
const fn integer_routine(ty: Type, signed: bool) -> (usize, Type) {
    let unsigned = if signed { 0 } else { 1 };
    match ty {
        | Type::I1 | Type::I8 | Type::I16 => (0, Type::I32),
        | Type::I32 => (unsigned, Type::I32),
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
const TO_BINARY: [[&str; 5]; 3] = [
    [
        "__bid_truncsdhf",
        "__bid_truncsdsf",
        "__bid_extendsddf",
        "__bid_extendsdxf",
        "__bid_extendsdtf",
    ],
    [
        "__bid_truncddhf",
        "__bid_truncddsf",
        "__bid_truncdddf",
        "__bid_extendddxf",
        "__bid_extendddtf",
    ],
    [
        "__bid_trunctdhf",
        "__bid_trunctdsf",
        "__bid_trunctddf",
        "__bid_trunctdxf",
        "__bid_trunctdtf",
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
