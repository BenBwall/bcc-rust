//! GNU type-generic forms and binary128 math primitives. Type
//! classification, type compatibility and constant selection are checked
//! and folded, or selected, by `semantic_analysis/type_generic.rs`;
//! lowering reads the retained constant or selected operand. The binary128
//! spellings are the Clang primitives behind glibc's older-compiler
//! `_Float128` aliases; their constants fold to binary128 values.
//! `__builtin_tgmath` selects a function as `<tgmath.h>` would
//! (`semantic_analysis/builtins/tgmath.rs`), and lowering calls it.
//!
//! GNU extension: GCC manual, "Other Builtins" and "Floating Types".
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Floating-Types.html>
//! C99: §6.5.2.2, pp. 71-72; PDF pp. 83-84 (extended function calls).
use super::{
    Availability,
    BuiltinDescriptor,
    BuiltinEffectClass,
    BuiltinId as Id,
    BuiltinOperation,
    DesignatorPolicy,
    Math128,
    NamingPolicy,
    OPAQUE_SIGNATURE,
    SemanticOperation as O,
    SyntaxForm,
    TypeRule,
};
use crate::{
    configuration::Feature,
    target::Scalar as S,
};

pub(super) const BUILTINS: &[BuiltinDescriptor] = &[
    descriptor(
        Id::ClassifyType,
        "__builtin_classify_type",
        None,
        SyntaxForm::OrdinaryCall,
        TypeRule::TypeClassify,
        O::ClassifyType,
        1,
    ),
    descriptor(
        Id::TypesCompatible,
        "__builtin_types_compatible_p",
        Some(Feature::BuiltinTypesCompatible),
        SyntaxForm::TypesCompatible,
        TypeRule::TypesCompatible,
        O::TypesCompatible,
        2,
    ),
    // GCC's `__builtin_tgmath (functions..., arguments...)`: at least two
    // functions and one argument. GNU extension: GCC manual, "Other
    // Builtins". Clang has none.
    BuiltinDescriptor {
        arity: (3, usize::MAX),
        ..descriptor(
            Id::Tgmath,
            "__builtin_tgmath",
            Some(Feature::GccOnlyBuiltins),
            SyntaxForm::OrdinaryCall,
            TypeRule::Tgmath,
            O::Tgmath,
            3,
        )
    },
    descriptor(
        Id::ChooseExpr,
        "__builtin_choose_expr",
        Some(Feature::BuiltinChooseExpr),
        SyntaxForm::ChooseExpr,
        TypeRule::ChooseExpr,
        O::ChooseExpr,
        3,
    ),
    // GCC's and Clang's signaling NaNs of type double, float and long
    // double, folded like `__builtin_nan`; C23's `<float.h>` spells
    // `DBL_SNAN`, `FLT_SNAN` and `LDBL_SNAN` with them.
    math128(Id::Nans, "__builtin_nans", S::Double, 1, true, false),
    math128(Id::Nansf, "__builtin_nansf", S::Float, 1, true, false),
    math128(Id::Nansl, "__builtin_nansl", S::LongDouble, 1, true, false),
    // GCC's signaling NaNs of the interchange and extended types.
    interchange_math128(Id::Nansf32, "__builtin_nansf32", S::Float32),
    interchange_math128(Id::Nansf32x, "__builtin_nansf32x", S::Float32x),
    interchange_math128(Id::Nansf64, "__builtin_nansf64", S::Float64),
    interchange_math128(Id::Nansf64x, "__builtin_nansf64x", S::Float64x),
    math128(
        Id::HugeValf128,
        "__builtin_huge_valf128",
        S::Float128,
        0,
        false,
        false,
    ),
    math128(
        Id::Inff128,
        "__builtin_inff128",
        S::Float128,
        0,
        false,
        false,
    ),
    math128(
        Id::Nanf128,
        "__builtin_nanf128",
        S::Float128,
        1,
        true,
        false,
    ),
    math128(
        Id::Nansf128,
        "__builtin_nansf128",
        S::Float128,
        1,
        true,
        false,
    ),
    // GCC's `q` spellings of the `__float128` constructors, which Clang
    // lacks, and the signaling NaNs of `_Float16`, which both have, and of
    // `__bf16`, which only GCC has.
    gcc_math128(Id::HugeValq, "__builtin_huge_valq", S::Float128, 0, false),
    gcc_math128(Id::Infq, "__builtin_infq", S::Float128, 0, false),
    gcc_math128(Id::Nanq, "__builtin_nanq", S::Float128, 1, true),
    gcc_math128(Id::Nansq, "__builtin_nansq", S::Float128, 1, true),
    half_math128(
        Id::Nansf16,
        "__builtin_nansf16",
        S::Float16,
        Feature::Float16,
    ),
    half_math128(
        Id::Nansf16b,
        "__builtin_nansf16b",
        S::BFloat16,
        Feature::GccOnlyBuiltins,
    ),
];

/// A `__float128` constructor only GCC spells: Clang 23 rejects the `q`
/// forms as unknown builtins.
/// GNU extension: GCC manual, "Additional Floating Types".
/// <https://gcc.gnu.org/onlinedocs/gcc/Floating-Types.html>
const fn gcc_math128(
    id: Id,
    spelling: &'static str,
    result: S,
    arguments: usize,
    tag: bool,
) -> BuiltinDescriptor {
    let mut descriptor = math128(id, spelling, result, arguments, tag, false);
    descriptor.availability.feature = Some(Feature::GccOnlyBuiltins);
    descriptor
}

/// A signaling NaN of a 16-bit type, which exists where `feature` is
/// accepted. GNU extension: GCC manual, "Other Builtins".
/// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
const fn half_math128(
    id: Id,
    spelling: &'static str,
    result: S,
    feature: Feature,
) -> BuiltinDescriptor {
    let mut descriptor = math128(id, spelling, result, 1, true, false);
    descriptor.availability.feature = Some(feature);
    descriptor
}

/// GCC's `__builtin_nansfN`: a signaling NaN of an interchange or extended
/// type, which exists where the type's keyword does.
/// GNU extension: GCC manual, "Other Builtins".
/// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
const fn interchange_math128(id: Id, spelling: &'static str, result: S) -> BuiltinDescriptor {
    let mut descriptor = math128(id, spelling, result, 1, true, false);
    descriptor.availability.feature = Some(Feature::InterchangeFloatTypes);
    descriptor
}

const fn math128(
    id: Id,
    spelling: &'static str,
    result: S,
    arguments: usize,
    tag: bool,
    arithmetic: bool,
) -> BuiltinDescriptor {
    descriptor(
        id,
        spelling,
        None,
        SyntaxForm::OrdinaryCall,
        TypeRule::Math128(Math128 {
            result,
            arguments,
            tag,
            arithmetic,
            quiet: matches!(id, Id::Nanf128 | Id::Nanq),
        }),
        O::Math128,
        arguments,
    )
}

/// The family checker owns arity diagnostics; a binding keeps the opaque
/// signature these spellings had before the registry owned them.
const fn descriptor(
    id: Id,
    spelling: &'static str,
    feature: Option<Feature>,
    syntax: SyntaxForm,
    type_rule: TypeRule,
    operation: O,
    arity: usize,
) -> BuiltinDescriptor {
    BuiltinDescriptor {
        id,
        spelling,
        availability: Availability {
            feature,
            naming: NamingPolicy::Reserved,
            clang_only: false,
        },
        syntax,
        designator: DesignatorPolicy::DirectCallOnly,
        signature: OPAQUE_SIGNATURE,
        type_rule,
        arguments: &[],
        arity: (arity, arity),
        effects: BuiltinEffectClass::Unknown,
        operation: BuiltinOperation::Semantic(operation),
        library: None,
    }
}
