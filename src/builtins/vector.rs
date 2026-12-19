//! Clang vector builtins: the lane shuffle, the lane conversion and bit-cast
//! special forms, and the operand-overloaded elementwise and non-temporal
//! calls; and GCC's run-time shuffle `__builtin_shuffle`. None has a single C
//! prototype, so each names a family [`TypeRule`] that
//! `semantic_analysis/vectors.rs` and `semantic_analysis/builtins/x86_builtins.
//! rs` check. Lowering expands them all inline ([`BuiltinFamily::Vector`]):
//! the shuffles, the lane conversion and the bit cast in
//! `lowering/vectors.rs`, the others in `lowering/elementwise.rs`.
//!
//! Clang extension: Clang Language Extensions, "Vectors and Extended
//! Vectors" and "Builtin Functions".
//! <https://clang.llvm.org/docs/LanguageExtensions.html#vectors-and-extended-vectors>
//! <https://clang.llvm.org/docs/LanguageExtensions.html#builtin-functions>
//! C99: §6.5.2.2, pp. 71-72; PDF pp. 83-84 (extended function calls).
use super::{
    Availability,
    BuiltinDescriptor,
    BuiltinEffectClass,
    BuiltinFamily,
    BuiltinId as Id,
    BuiltinOperation,
    DesignatorPolicy,
    NamingPolicy,
    OPAQUE_SIGNATURE,
    SyntaxForm,
    TypeRule,
    VectorOverload as O,
};
use crate::configuration::Feature;

pub(super) const BUILTINS: &[BuiltinDescriptor] = &[
    descriptor(
        Id::Shufflevector,
        "__builtin_shufflevector",
        SyntaxForm::OrdinaryCall,
        TypeRule::VectorShuffle,
        (2, usize::MAX),
    ),
    descriptor(
        Id::Convertvector,
        "__builtin_convertvector",
        SyntaxForm::ConvertVector,
        TypeRule::ConvertVector,
        (2, 2),
    ),
    descriptor(
        Id::BitCast,
        "__builtin_bit_cast",
        SyntaxForm::BitCast,
        TypeRule::BitCast,
        (2, 2),
    ),
    BuiltinDescriptor {
        availability: Availability {
            feature:    Some(Feature::GccOnlyBuiltins),
            naming:     NamingPolicy::Reserved,
            clang_only: false,
        },
        ..descriptor(
            Id::Shuffle,
            "__builtin_shuffle",
            SyntaxForm::OrdinaryCall,
            TypeRule::GnuShuffle,
            (2, 3),
        )
    },
    overload(Id::ElementwiseAbs, "__builtin_elementwise_abs", O::Abs),
    overload(Id::ElementwiseSqrt, "__builtin_elementwise_sqrt", O::Sqrt),
    // Clang's `__builtin_elementwise_fma` under a spelling of bcc's own,
    // which `<fmaintrin.h>` calls and `__has_builtin` never advertises:
    // bcc computes `float` and `double` lanes alone, where Clang takes
    // every floating type.
    BuiltinDescriptor {
        availability: Availability {
            feature:    Some(Feature::VectorBuiltins),
            naming:     NamingPolicy::Internal,
            clang_only: false,
        },
        ..overload(Id::ElementwiseFma, "__bcc_builtin_elementwise_fma", O::Fma)
    },
    // The check of an AVX-512 intrinsic's immediate that bcc's headers make
    // in an unevaluated `sizeof`, by the rules Clang's and GCC's builtins
    // apply to it (`semantic_analysis/builtins/x86_builtins.rs`).
    BuiltinDescriptor {
        availability: Availability {
            feature:    None,
            naming:     NamingPolicy::Internal,
            clang_only: false,
        },
        ..descriptor(
            Id::X86Immediate,
            "__bcc_builtin_ia32_immediate",
            SyntaxForm::OrdinaryCall,
            TypeRule::X86ImmediateRules,
            (3, 3),
        )
    },
    overload(
        Id::ElementwiseAddSat,
        "__builtin_elementwise_add_sat",
        O::AddSat,
    ),
    overload(
        Id::ElementwiseSubSat,
        "__builtin_elementwise_sub_sat",
        O::SubSat,
    ),
    overload(Id::ElementwiseMin, "__builtin_elementwise_min", O::Min),
    overload(Id::ElementwiseMax, "__builtin_elementwise_max", O::Max),
    overload(
        Id::NondeterministicValue,
        "__builtin_nondeterministic_value",
        O::NondeterministicValue,
    ),
    overload(
        Id::NontemporalLoad,
        "__builtin_nontemporal_load",
        O::NontemporalLoad,
    ),
    overload(
        Id::NontemporalStore,
        "__builtin_nontemporal_store",
        O::NontemporalStore,
    ),
];

const fn overload(id: Id, spelling: &'static str, operation: O) -> BuiltinDescriptor {
    let arity = operation.arity();
    descriptor(
        id,
        spelling,
        SyntaxForm::OrdinaryCall,
        TypeRule::VectorOverload(operation),
        (arity, arity),
    )
}

/// The checker reports [`Feature::VectorBuiltins`] itself, with the same
/// diagnostic text as before the registry owned these spellings.
const fn descriptor(
    id: Id,
    spelling: &'static str,
    syntax: SyntaxForm,
    type_rule: TypeRule,
    arity: (usize, usize),
) -> BuiltinDescriptor {
    BuiltinDescriptor {
        id,
        spelling,
        availability: Availability {
            feature:    Some(Feature::VectorBuiltins),
            naming:     NamingPolicy::Reserved,
            clang_only: false,
        },
        syntax,
        designator: DesignatorPolicy::DirectCallOnly,
        signature: OPAQUE_SIGNATURE,
        type_rule,
        arguments: &[],
        arity,
        effects: BuiltinEffectClass::Unknown,
        operation: BuiltinOperation::Family(BuiltinFamily::Vector),
        library: None,
    }
}
