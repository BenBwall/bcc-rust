//! GCC's decimal floating builtins: the infinity and NaN constructors of
//! `_Decimal32`, `_Decimal64` and `_Decimal128`, their magnitude, and their
//! classification at one fixed type. GCC 14's `builtins.def` defines the
//! 24 (`BUILT_IN_FABSD32` through `BUILT_IN_SIGNBITD128`) with the decimal
//! types in their signatures, so they exist only where the target has the
//! types ([`super::Signature::names_decimal`]); Clang has none of them.
//! `<float.h>` spells C23's `DEC_INFINITY`, `DEC_NAN` and `DECN_SNAN` with
//! the constructors.
//!
//! GNU extension: GCC manual, "Other Builtins" (`__builtin_infd32`,
//! `__builtin_nand32`).
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
//! C23: §5.2.5.3.4, pp. 31-33; PDF pp. 44-46 (`DEC_INFINITY`, `DEC_NAN`,
//! `DEC32_SNAN`); §7.12.3, pp. 238-241; PDF pp. 251-254 (classification of
//! a decimal operand); §7.12.7.3, p. 255; PDF p. 268 (`fabsd32`).
use super::{
    ArgumentRule as A,
    Availability,
    BuiltinDescriptor,
    BuiltinEffectClass,
    BuiltinId as Id,
    BuiltinOperation as B,
    ConversionRule as C,
    DesignatorPolicy,
    FloatOperation as F,
    NamingPolicy,
    Signature,
    SignatureType as T,
    SpecialValue as V,
    SyntaxForm,
    TypeRule,
};
use crate::{
    configuration::Feature,
    decimal_float::DecimalFormat::{
        self,
        Decimal32 as D32,
        Decimal64 as D64,
        Decimal128 as D128,
    },
    target::Scalar as S,
};

pub(super) const BUILTINS: &[BuiltinDescriptor] = &[
    operation_descriptor(Id::Fabsd32, "__builtin_fabsd32", F::Fabs, D32),
    operation_descriptor(Id::Fabsd64, "__builtin_fabsd64", F::Fabs, D64),
    operation_descriptor(Id::Fabsd128, "__builtin_fabsd128", F::Fabs, D128),
    operation_descriptor(Id::Finited32, "__builtin_finited32", F::Isfinite, D32),
    operation_descriptor(Id::Finited64, "__builtin_finited64", F::Isfinite, D64),
    operation_descriptor(Id::Finited128, "__builtin_finited128", F::Isfinite, D128),
    constant_descriptor(Id::Infd32, "__builtin_infd32", V::Infinity, D32),
    constant_descriptor(Id::Infd64, "__builtin_infd64", V::Infinity, D64),
    constant_descriptor(Id::Infd128, "__builtin_infd128", V::Infinity, D128),
    operation_descriptor(Id::Isinfd32, "__builtin_isinfd32", F::Isinf, D32),
    operation_descriptor(Id::Isinfd64, "__builtin_isinfd64", F::Isinf, D64),
    operation_descriptor(Id::Isinfd128, "__builtin_isinfd128", F::Isinf, D128),
    operation_descriptor(Id::Isnand32, "__builtin_isnand32", F::Isnan, D32),
    operation_descriptor(Id::Isnand64, "__builtin_isnand64", F::Isnan, D64),
    operation_descriptor(Id::Isnand128, "__builtin_isnand128", F::Isnan, D128),
    constant_descriptor(Id::Nand32, "__builtin_nand32", V::QuietNan, D32),
    constant_descriptor(Id::Nand64, "__builtin_nand64", V::QuietNan, D64),
    constant_descriptor(Id::Nand128, "__builtin_nand128", V::QuietNan, D128),
    constant_descriptor(Id::Nansd32, "__builtin_nansd32", V::SignalingNan, D32),
    constant_descriptor(Id::Nansd64, "__builtin_nansd64", V::SignalingNan, D64),
    constant_descriptor(Id::Nansd128, "__builtin_nansd128", V::SignalingNan, D128),
    operation_descriptor(Id::Signbitd32, "__builtin_signbitd32", F::Signbit, D32),
    operation_descriptor(Id::Signbitd64, "__builtin_signbitd64", F::Signbit, D64),
    operation_descriptor(Id::Signbitd128, "__builtin_signbitd128", F::Signbit, D128),
];

/// `_Decimal32 __builtin_infd32 (void)`, or `_Decimal32 __builtin_nand32
/// (const char *)` for a NaN, whose payload GCC 14 leaves zero whatever the
/// tag (`real.cc` encodes a decimal NaN without one).
const fn constant_descriptor(
    id: Id,
    spelling: &'static str,
    value: V,
    format: DecimalFormat,
) -> BuiltinDescriptor {
    const TAG: &[A] = &[A::value(C::Parameter(T::Pointer(S::Char, true)))];
    let result = decimal(format);
    let (parameters, arguments): (&'static [T], &'static [A]) = if value.nan() {
        (&[T::Pointer(S::Char, true)], TAG)
    } else {
        (&[], &[])
    };
    gcc_descriptor(
        id,
        spelling,
        B::FloatConstant(result, value),
        TypeRule::Fixed,
        Signature {
            result,
            parameters,
            prototype: true,
            variadic: false,
        },
        arguments,
    )
}

/// `_Decimal32 __builtin_fabsd32 (_Decimal32)` and the classification
/// `int __builtin_isnand32 (_Decimal32)` of one decimal operand.
const fn operation_descriptor(
    id: Id,
    spelling: &'static str,
    operation: F,
    format: DecimalFormat,
) -> BuiltinDescriptor {
    const D32_OPERAND: &[A] = &[A::value(C::Parameter(T::Decimal(D32)))];
    const D64_OPERAND: &[A] = &[A::value(C::Parameter(T::Decimal(D64)))];
    const D128_OPERAND: &[A] = &[A::value(C::Parameter(T::Decimal(D128)))];
    let (parameters, arguments): (&'static [T], &'static [A]) = match format {
        | D32 => (&[T::Decimal(D32)], D32_OPERAND),
        | D64 => (&[T::Decimal(D64)], D64_OPERAND),
        | D128 => (&[T::Decimal(D128)], D128_OPERAND),
    };
    gcc_descriptor(
        id,
        spelling,
        B::Float(operation, Some(decimal(format))),
        TypeRule::Floating,
        Signature {
            result: if matches!(operation, F::Fabs) {
                decimal(format)
            } else {
                T::Scalar(S::Int)
            },
            parameters,
            prototype: true,
            variadic: false,
        },
        arguments,
    )
}

const fn decimal(format: DecimalFormat) -> T {
    T::Decimal(format)
}

/// A builtin of GCC alone, called directly, without side effects.
const fn gcc_descriptor(
    id: Id,
    spelling: &'static str,
    operation: B,
    type_rule: TypeRule,
    signature: Signature,
    arguments: &'static [A],
) -> BuiltinDescriptor {
    BuiltinDescriptor {
        id,
        spelling,
        availability: Availability {
            feature:    Some(Feature::GccOnlyBuiltins),
            naming:     NamingPolicy::Reserved,
            clang_only: false,
        },
        syntax: SyntaxForm::OrdinaryCall,
        designator: DesignatorPolicy::DirectCallOnly,
        signature,
        type_rule,
        arguments,
        arity: (arguments.len(), arguments.len()),
        effects: BuiltinEffectClass::Pure,
        operation,
        library: None,
    }
}
