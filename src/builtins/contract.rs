//! Closed, phase-neutral signature, operand and executable-operation
//! vocabulary. C99: §6.5.2.2p2,p7, pp. 71-72; PDF pp. 83-84.

use crate::{
    configuration::Feature,
    decimal_float::DecimalFormat,
    target::Scalar,
};

/// One declarative language contract; diagnostics are catalog identities,
/// adapted to `SemanticErrorKind` by the semantic checker, never message
/// strings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BuiltinDescriptor {
    pub(crate) id:           super::BuiltinId,
    pub(crate) spelling:     &'static str,
    pub(crate) availability: Availability,
    pub(crate) syntax:       SyntaxForm,
    pub(crate) designator:   DesignatorPolicy,
    pub(crate) signature:    Signature,
    pub(crate) type_rule:    TypeRule,
    pub(crate) arguments:    &'static [ArgumentRule],
    pub(crate) arity:        (usize, usize),
    pub(crate) effects:      BuiltinEffectClass,
    pub(crate) operation:    BuiltinOperation,
    pub(crate) library:      Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Availability {
    pub(crate) feature:    Option<Feature>,
    pub(crate) naming:     NamingPolicy,
    /// Only the Clang identities, Clang and clang-cl, have the builtin: one
    /// of Clang's own that GCC 14 lacks, whose `__has_builtin` is 0 there
    /// (`__builtin_assume`).
    pub(crate) clang_only: bool,
}

impl Availability {
    /// Whether the configuration accepts the builtin's feature, so that it
    /// exists at all: `__builtin_inff32` only where `_Float32` is a type,
    /// and a Clang builtin only for the Clang identities.
    pub(crate) const fn accepted(
        self,
        configuration: crate::configuration::CompilerConfiguration,
    ) -> bool {
        let feature = match self.feature {
            | Some(feature) => configuration.accepts(feature),
            | None => true,
        };
        feature
            && (!self.clang_only
                || matches!(
                    configuration.compiler_identity().rules(),
                    crate::configuration::RuleSet::Clang
                ))
    }
}

impl BuiltinDescriptor {
    /// Whether the builtin exists under the configuration: its feature is
    /// accepted, an x86 instruction's target is x86, so that
    /// `__has_builtin` sends a WebAssembly build to its fallback, as Clang's
    /// does, TCC has `__builtin_frob_return_addr` not at all, and a builtin
    /// whose signature names a decimal floating type exists only where the
    /// type does, as GCC defines no builtin whose type the target lacks.
    pub(crate) fn accepted(
        &self,
        configuration: crate::configuration::CompilerConfiguration,
    ) -> bool {
        self.availability.accepted(configuration)
            && (!self.signature.names_decimal() || configuration.target().decimal_types())
            && !(self.x86_only()
                && matches!(
                    configuration.target(),
                    crate::target::Target::Wasm32Unknown | crate::target::Target::Wasm32Wasi
                ))
            && !(self.id == super::BuiltinId::FrobReturnAddr
                && configuration.compiler_identity() == crate::configuration::CompilerIdentity::Tcc)
    }

    /// Whether only an x86 target has the builtin: an x86 instruction, and
    /// GCC's own x86 builtins, such as `__builtin_ia32_sqrtps`, which GCC has
    /// for x86 alone. The x86 builtins Clang's headers call keep their
    /// registry entries on WebAssembly, where the back end refuses a call.
    fn x86_only(&self) -> bool {
        matches!(
            self.operation,
            BuiltinOperation::ReadTimestamp
                | BuiltinOperation::DenormalsAreZero
                | BuiltinOperation::X86Instruction(_)
        ) || (matches!(self.operation, BuiltinOperation::Family(BuiltinFamily::X86))
            && self.availability.feature == Some(Feature::GccOnlyBuiltins))
    }
}

/// Every entry applies to all four current x86-64 targets. Reserved aliases
/// keep their contracts in freestanding mode; ordinary library lookup is
/// hosted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NamingPolicy {
    Reserved,
    GnuOrdinary,
    /// A Microsoft compiler intrinsic, which Clang provides only with
    /// Microsoft extensions (`__debugbreak`).
    Microsoft,
    /// A spelling of bcc's own that only its headers call, such as
    /// `__bcc_builtin_ia32_sqrtps`: a call takes it as a reserved one, but
    /// `__has_builtin` never advertises it, so that a program's queries
    /// answer as GCC's and Clang's do.
    Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxForm {
    OrdinaryCall,
    VaArg,
    Offsetof,
    /// GNU `__builtin_types_compatible_p(type, type)`.
    TypesCompatible,
    /// GNU `__builtin_choose_expr(constant, expression, expression)`.
    ChooseExpr,
    /// Clang `__builtin_convertvector(expression, type)`.
    ConvertVector,
    /// Clang `__builtin_bit_cast(type, expression)`.
    BitCast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DesignatorPolicy {
    DirectCallOnly,
    AddressableAlias,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Signature {
    pub(crate) result:     SignatureType,
    pub(crate) parameters: &'static [SignatureType],
    pub(crate) prototype:  bool,
    pub(crate) variadic:   bool,
}

impl Signature {
    /// Whether the result or a parameter is a decimal floating type.
    pub(crate) fn names_decimal(&self) -> bool {
        core::iter::once(&self.result)
            .chain(self.parameters)
            .any(|ty| matches!(ty, SignatureType::Decimal(_)))
    }
}

/// Target data-model choices remain symbolic until semantic type projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignatureType {
    Scalar(Scalar),
    /// A decimal floating type, which exists only where the target has the
    /// decimal types ([`BuiltinDescriptor::accepted`]).
    /// C23: §6.2.5 paragraph 13, p. 39; PDF p. 52.
    Decimal(DecimalFormat),
    Size,
    /// The target's `intmax_t`.
    /// C99: §7.18.1.5, p. 257; PDF p. 269.
    IntMax,
    Unsigned(u8),
    Pointer(Scalar, bool),
    /// The target's `__builtin_va_list` as a parameter: adjusted to a
    /// pointer to its element where the list is an array (System V), the
    /// `char *` itself on Windows. C99: §7.15p3, p. 249; PDF p. 261;
    /// §6.7.5.3p7, p. 119; PDF p. 131.
    VaList,
    /// A pointer to the target's `__builtin_va_list` object, `char **` on
    /// Windows (Microsoft `__va_start`).
    VaListPointer,
    /// The buffer of `__builtin_setjmp` and `__builtin_longjmp`: `void *`
    /// under GCC's rules, as GCC 14's `builtins.def` types it, and `void **`
    /// under Clang's, as Clang 23's `Builtins.td` does, so that Clang's
    /// identities refuse a pointer to anything but `void *` as Clang does.
    /// GNU extension: GCC manual, "Nonlocal Gotos";
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html>.
    JumpBuffer,
    /// `void (*) ()`: the function `__builtin_apply` calls, a pointer to a
    /// function of unspecified parameters returning `void`, as GCC 14's
    /// `builtin-types.def` types it (`BT_PTR_FN_VOID_VAR`). A pointer to
    /// any function whose parameters undergo no default promotion is
    /// compatible with it. GNU extension: GCC manual, "Constructing Calls";
    /// <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>.
    /// C99: §6.7.5.3 paragraph 15, p. 120; PDF p. 132.
    UntypedFunction,
    /// `FILE *`, naming the program's own `<stdio.h>` typedef.
    /// C99: §7.19.1p2, p. 262; PDF p. 274.
    File,
    /// A GNU vector of `count` lanes of `Scalar`, aligned to its size.
    /// GNU extension: GCC manual, "Vector Extensions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Vector-Extensions.html>
    Vector(Scalar, u8),
    /// A pointer to such a vector, `true` for a `const` vector.
    VectorPointer(Scalar, u8, bool),
    /// No C type: the family's type rule computes each call's result, and
    /// an undeclared use binds an unprototyped function of unknown result.
    Opaque,
}

/// The signature of a family whose type rule types every call.
pub(crate) const OPAQUE_SIGNATURE: Signature = Signature {
    result:     SignatureType::Opaque,
    parameters: &[],
    prototype:  false,
    variadic:   false,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeRule {
    Fixed,
    Floating,
    Overflow,
    Varargs,
    Offsetof,
    Atomic,
    /// Every argument is a wide string literal (Microsoft `__annotation`).
    WideStrings,
    /// A generated x86 prototype whose immediates carry
    /// [`ConstantConstraint::Immediate`].
    X86Signature,
    /// Two vectors of one type, then constant lane indices.
    VectorShuffle,
    /// GCC's `__builtin_shuffle`: one or two vectors of one type, then an
    /// integer mask vector with as many lanes of the same size.
    GnuShuffle,
    /// One operand-overloaded elementwise or non-temporal operation.
    VectorOverload(VectorOverload),
    ConvertVector,
    BitCast,
    TypesCompatible,
    ChooseExpr,
    /// GNU type classification of an unevaluated operand.
    TypeClassify,
    Math128(Math128),
    /// A type-generic bit operation on one integer operand, whose type
    /// selects the width and, for some, the result type.
    GenericBit,
    /// GCC's `__builtin_clear_padding`: one pointer operand, whose pointee
    /// type selects the bits cleared.
    ClearPadding,
    /// GCC's `__builtin_tgmath`: pointers to functions, then the arguments
    /// of a call to the one `<tgmath.h>`'s rules select.
    Tgmath,
    /// GCC's and Clang's `__builtin_call_with_static_chain`: a call
    /// expression, then a pointer, its static chain; typed as the call.
    StaticChainCall,
    /// bcc's `__bcc_builtin_ia32_immediate(value, clang, gcc)`: the check
    /// its AVX-512 headers make of an intrinsic's immediate, by each
    /// compiler's rule for it, which the two constant codes give.
    X86ImmediateRules,
}

/// Clang's operand-overloaded vector builtins; the operand types select the
/// result. Clang extension: Clang Language Extensions, "Builtin Functions".
/// <https://clang.llvm.org/docs/LanguageExtensions.html#builtin-functions>
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VectorOverload {
    Abs,
    Sqrt,
    /// `x * y + z` rounded once.
    Fma,
    AddSat,
    SubSat,
    Min,
    Max,
    NondeterministicValue,
    NontemporalLoad,
    NontemporalStore,
}

impl VectorOverload {
    pub(crate) const fn arity(self) -> usize {
        match self {
            | Self::Abs | Self::Sqrt | Self::NondeterministicValue | Self::NontemporalLoad => 1,
            | Self::AddSat | Self::SubSat | Self::Min | Self::Max | Self::NontemporalStore => 2,
            | Self::Fma => 3,
        }
    }
}

/// A binary128 math primitive: its result type, argument count, whether
/// each argument is a `const char *` NaN tag, and whether each is an
/// arithmetic operand converted to the result.
/// GNU extension: GCC manual, "Floating Types".
/// <https://gcc.gnu.org/onlinedocs/gcc/Floating-Types.html>
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Math128 {
    pub(crate) result:     Scalar,
    pub(crate) arguments:  usize,
    pub(crate) tag:        bool,
    pub(crate) arithmetic: bool,
    /// The tag names the payload of a quiet NaN (`__builtin_nanf128`)
    /// rather than of a signaling one.
    pub(crate) quiet:      bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArgumentRule {
    pub(crate) conversion: ConversionRule,
    pub(crate) evaluation: ArgumentEvaluation,
    pub(crate) constraint: ConstantConstraint,
    pub(crate) diagnostic: ConstraintDiagnostic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConversionRule {
    Parameter(SignatureType),
    /// The descriptor signature's parameter at the operand's position, as
    /// a prototyped call converts it. C99: §6.5.2.2p7, p. 72; PDF p. 84.
    Prototype,
    Value,
    Unconverted,
    Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArgumentEvaluation {
    Value,
    StorageAddress,
    AdjustedPointer,
    EffectsOnly,
    Unevaluated,
    Type,
}

/// `OriginalIntegerRange` deliberately checks the full ICE before fixed int
/// narrowing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConstantConstraint {
    None,
    ConvertedIntegerRange(u64),
    OriginalIntegerRange(u64),
    ConvertedPowerOfTwo,
    /// `__builtin_alloca_with_align`'s alignment in bits: after conversion,
    /// a constant power of two from 8 to 2^31 (GCC) or 2^30 (Clang, which
    /// takes at most 2147483647).
    AllocaAlignment,
    ConvertedProbability,
    /// An x86 immediate: after prototype conversion, an integer constant in
    /// `[low, high]` that, with a nonzero mask, names a set bit of the mask.
    Immediate(i32, i32, u16),
    /// After conversion, an integer constant equal to the value, as GCC and
    /// Clang check `__builtin_longjmp`'s; a constant the conversion changes
    /// gets `-Wconstant-conversion`.
    ConvertedIntegerValue(u64),
    /// Any arithmetic constant, which GCC folds after the conversion,
    /// floating or not an integer constant expression.
    ArithmeticConstant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConstraintDiagnostic {
    ArgumentType,
    ObjectSizeMode,
    Alignment,
    Probability,
    PrefetchReadWrite,
    PrefetchLocality,
    /// A frame level that is not an integer constant.
    FrameLevel,
    VaList,
    VaArgType,
    /// An x86 immediate operand outside its constraint.
    Immediate,
    /// A `__builtin_longjmp` value that is not the constant 1.
    LongjmpValue,
    /// A `__builtin_alloca_with_align_and_max` bound that is no constant.
    AllocaMaximum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltinEffectClass {
    Pure,
    Query,
    Write,
    Control,
    Allocate,
    Library,
    /// Not modeled: a family whose calls retain no checked instance, so
    /// their effects stay unknown.
    Unknown,
}

/// The checker and lowerer each match this closed vocabulary in their own
/// phase. No callbacks or backend opcodes are stored in descriptors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltinOperation {
    Atomic(AtomicBuiltin),
    Varargs(VaOperation),
    Bit(BitOperation, Scalar),
    /// A type-generic bit operation at its operand's width.
    GenericBit(GenericBit),
    /// A classification or sign operation; a fixed operand type converts
    /// every operand to it, as `__builtin_isinff` and `__builtin_isnand32`
    /// do, and without one the operation is type-generic.
    Float(FloatOperation, Option<SignatureType>),
    Bswap(u32),
    /// GCC and Clang `__builtin_powi`, `__builtin_powif` and
    /// `__builtin_powil`: the base, of this type, raised to the `int`
    /// exponent by repeated squaring, as libgcc's `__powidf2` and LLVM's
    /// `llvm.powi` compute it, a negative exponent giving the reciprocal.
    /// GNU extension: GCC manual, "Other Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    Powi(Scalar),
    /// Clang rotate builtins reduce the count modulo the unsigned operand
    /// width.
    Rotate(u32, bool),
    /// GCC's infinity and NaN constructors of a real floating type.
    FloatConstant(SignatureType, SpecialValue),
    Expect(bool),
    /// Clang's `__builtin_unpredictable`: its operand, which says only that
    /// a branch on it is hard to predict. Clang does not fold it in a
    /// constant expression.
    /// Clang extension: Clang Language Extensions,
    /// "`__builtin_unpredictable`".
    Unpredictable,
    Aligned,
    Unreachable,
    Trap,
    Prefetch,
    Constant,
    ObjectSize(bool),
    Alloca,
    /// GNU frame (`false`) or return (`true`) address of a constant frame
    /// level. <https://gcc.gnu.org/onlinedocs/gcc/Return-Address.html>
    Address(bool),
    /// GNU `__builtin_extract_return_addr` (the return address as an
    /// address) and `__builtin_frob_return_addr` (its inverse); the identity
    /// on x86-64.
    ExtractReturnAddress,
    Overflow(OverflowOperation, Option<Scalar>, bool),
    /// GNU and Clang `__builtin_addc` (`false`) and `__builtin_subc`
    /// (`true`) at the unsigned type: the sum or difference of the first
    /// two operands and the incoming carry, with the outgoing carry stored
    /// through the fourth. GNU extension: GCC manual, "Integer Overflow
    /// Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html>
    Carry(bool, Scalar),
    /// The BSD and GNU memory aliases `__builtin_bcopy`, `__builtin_bzero`
    /// and `__builtin_mempcpy`, which execute as a memory move, fill or
    /// copy, as Clang lowers them on every target, so no library needs the
    /// symbols. GNU extension: GCC manual, "Library Builtins".
    Memory(MemoryBuiltin),
    /// GNU `__builtin_alloca_with_align` and
    /// `__builtin_alloca_with_align_and_max`: `alloca` storage with the
    /// alignment the second operand gives in bits; a maximum size is only
    /// a hint. GNU extension: GCC manual, "Stack Allocation".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Stack-Allocation.html>
    AllocaAligned,
    /// GNU `__builtin___clear_cache`: makes the instruction cache coherent
    /// with written code in a range, which x86 needs nothing for.
    /// GNU extension: GCC manual, "Other Builtins".
    ClearCache,
    /// GCC `__builtin_assoc_barrier`: its operand's value, across which
    /// the optimizer may not reassociate floating arithmetic. GNU
    /// extension: GCC manual, "Other Builtins".
    AssocBarrier,
    /// GNU and Clang `__builtin_creal`, `__builtin_cimag` and
    /// `__builtin_conj` with their `f` and `l` forms: a part of the operand
    /// converted to the complex type, or its conjugate.
    /// C99: §7.3.9.2-§7.3.9.4, pp. 189-190; PDF pp. 201-202.
    ComplexPart(ComplexPart),
    /// GNU: the complex value of a real and an imaginary part of one real
    /// floating type. <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    Complex,
    Library,
    Offsetof,
    /// x86 `__rdtsc`: the processor's time-stamp counter.
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#builtin-readcyclecounter>
    ReadTimestamp,
    /// Clang's `__builtin_flt_rounds`: the current rounding mode as
    /// `FLT_ROUNDS` gives it (0 toward zero, 1 to nearest, 2 upward, 3
    /// downward), which Clang's `<float.h>` defines `FLT_ROUNDS` as.
    /// C99: §5.2.4.2.2 paragraph 7, p. 24; PDF p. 36.
    FltRounds,
    /// bcc's `__bcc_builtin_ia32_denormals_are_zero()`: 1 where MXCSR's
    /// denormals-are-zero bit (6) is set, else 0, for the AVX-512 headers'
    /// lane helpers, which compute on a denormal lane's bits and must take
    /// it for zero where the instruction does. Intel SDM Vol. 1, §10.2.3.4,
    /// "Denormals-Are-Zeros".
    DenormalsAreZero,
    /// An x86 instruction with no operands, ordered against memory accesses
    /// (`__builtin_ia32_pause` and the fences): the instruction's text. GCC
    /// manual, "x86 Built-in Functions".
    X86Instruction(&'static str),
    /// GCC and Clang `__builtin_cpu_init`: runs the constructor that fills
    /// `__cpu_model`, for code that runs before constructors do. It returns
    /// `int` in GCC and nothing in Clang. GCC manual, "x86 Built-in Functions".
    CpuInit,
    /// GCC and Clang `__builtin_cpu_supports`: whether the running processor
    /// has a feature (`false`), and `__builtin_cpu_is`: whether it is a kind of
    /// processor (`true`). GCC manual, "x86 Built-in Functions".
    CpuQuery(bool),
    /// Microsoft `__debugbreak`: a breakpoint trap after which execution
    /// may continue. MSVC extension: Microsoft Learn, "__debugbreak".
    /// <https://learn.microsoft.com/en-us/cpp/intrinsics/debugbreak>
    DebugTrap,
    /// Microsoft `__assume(e)`: a promise that `e` is true where the call
    /// is reached, which the optimizer may use and code never evaluates; an
    /// operand with side effects is ignored, and `__assume(0)` marks the
    /// point unreachable. Clang's `__builtin_assume` is the same.
    /// MSVC extension: Microsoft Learn, "__assume".
    /// <https://learn.microsoft.com/en-us/cpp/intrinsics/assume>
    /// Clang extension: Clang Language Extensions, "`__builtin_assume`".
    Assume,
    /// Microsoft `__annotation`: wide strings for the debug information,
    /// with no effect on execution. MSVC extension: Microsoft Learn,
    /// "__annotation". <https://learn.microsoft.com/en-us/cpp/intrinsics/annotation>
    Annotation,
    /// GNU `__builtin_setjmp`: saves the frame address, a resume address and
    /// the stack pointer in a five-word buffer, then returns 0, or 1 when a
    /// `__builtin_longjmp` resumes it. Unlike `setjmp` it saves no other
    /// register and no signal mask. GNU extension: GCC manual, "Nonlocal
    /// Gotos". <https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html>
    Setjmp,
    /// GNU `__builtin_longjmp`: resumes the `__builtin_setjmp` that filled
    /// the buffer, whose second argument is the constant 1. Does not
    /// return. GNU extension: GCC manual, "Nonlocal Gotos".
    Longjmp,
    /// GNU `__builtin_apply_args`: the address of a block holding the
    /// registers and the stack-argument pointer the current function was
    /// entered with. GNU extension: GCC manual, "Constructing Calls".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>
    ApplyArgs,
    /// GNU `__builtin_apply`: calls a function with the arguments such a
    /// block describes and a number of stack-argument bytes, and gives the
    /// address of a block holding every register a result may come back
    /// in. GNU extension: GCC manual, "Constructing Calls".
    Apply,
    /// GNU `__builtin_return`: returns from the current function with the
    /// result registers such a block holds. Does not return to its caller.
    /// GNU extension: GCC manual, "Constructing Calls".
    ApplyReturn,
    /// GNU `__builtin_clear_padding`: zeroes the bits of the pointed-to object
    /// that hold no part of its value, and leaves the others alone. GNU
    /// extension: GCC manual, "Other Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    ClearPadding,
    /// GNU `__builtin_call_with_static_chain (call, chain)`: makes the call
    /// its first operand writes, passing the pointer `chain` as the static
    /// chain (`%r10` on x86-64), and gives its result. GNU extension: GCC
    /// manual, "Other Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    StaticChainCall,
    /// GNU `__builtin_va_arg_pack` (`false`) and `__builtin_va_arg_pack_len`
    /// (`true`): the anonymous arguments of the enclosing variadic function,
    /// or their number, at a call that inlines it. Lowering substitutes them
    /// in a specialized copy of that function for each call; anywhere else
    /// they are invalid. GNU extension: GCC manual, "Constructing Calls".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>
    ArgumentPack(bool),
    /// Checked and folded or selected by semantic analysis; lowering reads
    /// the retained constant or selected operand and otherwise refuses.
    Semantic(SemanticOperation),
    /// A family of builtins lowering expands from the call's operands by
    /// identity (`lowering/x86.rs`, `lowering/vectors.rs`,
    /// `lowering/elementwise.rs`), never as an external symbol; it refuses a
    /// member it does not expand as an unsupported builtin.
    Family(BuiltinFamily),
}

impl BuiltinOperation {
    /// Whether semantic analysis retains a checked `BuiltinCallFacts`
    /// instance for lowering to execute. Family operations keep their result
    /// in the expression record instead.
    pub(crate) const fn retains_instance(self) -> bool {
        !matches!(self, Self::Semantic(_) | Self::Family(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SemanticOperation {
    ClassifyType,
    TypesCompatible,
    ChooseExpr,
    Math128,
    /// A call of the function `__builtin_tgmath` selects, which semantic
    /// analysis retains as that call's facts.
    Tgmath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuiltinFamily {
    /// x86 SIMD and system intrinsics: lowering expands those bcc's
    /// intrinsic headers call (`lowering::x86::expands`).
    X86,
    /// Vector shuffles, conversions, bit casts and overloads.
    Vector,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VaOperation {
    Start,
    /// Microsoft's `__va_start(&ap, last)`, which `<vadefs.h>` calls for
    /// `va_start` on x64: `va_start` on the list its first operand points
    /// to. MSVC extension: Clang implements it as `va_start` of
    /// `*(&ap)` (its `Builtins.td`, `__va_start`).
    StartAt,
    End,
    Copy,
    Arg,
}

/// The value a [`BuiltinOperation::FloatConstant`] constructor gives.
/// C99: §7.12 paragraphs 4-5, p. 212; PDF p. 224 (`INFINITY` and `NAN`).
/// C23: §5.2.5.3.3 paragraph 9, p. 30; PDF p. 43 (signaling NaNs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpecialValue {
    Infinity,
    /// A quiet NaN, whose string argument names its payload.
    QuietNan,
    /// A signaling NaN, whose string argument names its payload.
    SignalingNan,
}

impl SpecialValue {
    /// Whether the constructor takes a NaN's tag.
    pub(crate) const fn nan(self) -> bool {
        !matches!(self, Self::Infinity)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FloatOperation {
    Signbit,
    Isinf,
    Copysign,
    /// The magnitude: the operand with its sign bit clear, which keeps a
    /// NaN's payload. C99: §7.12.7.2, p. 228; PDF p. 240.
    Fabs,
    /// The type-generic classification macros of C99 §7.12.3, pp. 216-217;
    /// PDF pp. 228-229, as GCC and Clang builtins.
    Isnan,
    Isfinite,
    Isnormal,
    /// GNU: -1, 0 or 1 for negative infinity, non-infinity or infinity.
    IsinfSign,
    /// GNU: five `int` results (NaN, infinite, normal, subnormal, zero),
    /// then the classified operand. C99: §7.12.3.1, p. 216; PDF p. 228.
    Fpclassify,
    /// C23's `issignaling`: a NaN whose quiet bit is clear, as GCC's and
    /// Clang's builtin. C23: §7.12.3.8, pp. 240-241; PDF pp. 253-254 (N3220).
    Issignaling,
    /// Clang's `__builtin_isfpclass(x, mask)`: whether `x` is in any of the
    /// classes the constant `mask` names, the bits of Clang's `__FPCLASS_*`
    /// macros (`llvm.is.fpclass`): signaling and quiet NaN, negative
    /// infinity, normal, subnormal and zero, then positive zero, subnormal,
    /// normal and infinity. The operand comes first.
    /// Clang extension: Clang Language Extensions, "`__builtin_isfpclass`".
    Isfpclass,
    /// Clang's `__builtin_issubnormal` and `__builtin_iszero`: whether the
    /// operand is subnormal or zero, of either sign, which Clang tests as
    /// `__builtin_isfpclass` does with that mask. C23's `issubnormal` and
    /// `iszero`. C23: §7.12.3.9-§7.12.3.10, p. 241; PDF p. 254 (N3220).
    Issubnormal,
    Iszero,
    /// The comparison macros of C99 §7.12.14, pp. 240-242; PDF pp. 252-254:
    /// two real operands, at least one floating, compared in their common
    /// real type without raising "invalid" for quiet NaNs.
    Compare(FloatCompare),
}

/// One comparison of C99 §7.12.14, pp. 240-242; PDF pp. 252-254, or GCC's
/// `__builtin_iseqsig` (C23 §7.12.17.7, pp. 281-282; PDF pp. 294-295
/// (N3220)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FloatCompare {
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    LessGreater,
    Unordered,
    /// Equality; C23 has it raise "invalid" for any NaN operand, which a
    /// signaling comparison does where the unit's relational operators
    /// signal (`InstFlags::SIGNALING`).
    EqualSignaling,
}

impl FloatCompare {
    /// Whether the comparison holds for operands that compare as `ordering`,
    /// or are unordered (`None`, a NaN operand).
    pub(crate) fn holds(self, ordering: Option<core::cmp::Ordering>) -> bool {
        let Some(ordering) = ordering else {
            return self == Self::Unordered;
        };
        match self {
            | Self::Greater => ordering.is_gt(),
            | Self::GreaterEqual => ordering.is_ge(),
            | Self::Less => ordering.is_lt(),
            | Self::LessEqual => ordering.is_le(),
            | Self::LessGreater => ordering.is_ne(),
            | Self::Unordered => false,
            | Self::EqualSignaling => ordering.is_eq(),
        }
    }
}

impl FloatOperation {
    /// The index of the floating operand among the call's arguments.
    /// The `__builtin_isfpclass` mask an operation with a fixed one tests.
    pub(crate) const fn fixed_fpclass(self) -> Option<u16> {
        match self {
            | Self::Issubnormal => Some(0x090),
            | Self::Iszero => Some(0x060),
            | _ => None,
        }
    }

    pub(crate) const fn operand_index(self) -> usize {
        if matches!(self, Self::Fpclassify) {
            5
        } else {
            0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BitOperation {
    Clz,
    Ctz,
    Popcount,
    Parity,
    Ffs,
    Clrsb,
}

/// The type-generic bit operations: Clang 19's and GCC 14's
/// `__builtin_popcountg`, `__builtin_clzg` and `__builtin_ctzg` (the last
/// two with an optional result for zero), GCC 14's `__builtin_parityg`,
/// `__builtin_ffsg` and `__builtin_clrsbg`, and GCC 15's and Clang's
/// `__builtin_stdc_*` forms of C23's `<stdbit.h>` functions, each computed
/// at the width of its operand's type.
/// GNU extension: GCC manual, "Bit Operation Builtins",
/// <https://gcc.gnu.org/onlinedocs/gcc/Bit-Operation-Builtins.html>;
/// Clang Language Extensions, "`__builtin_popcountg`",
/// <https://clang.llvm.org/docs/LanguageExtensions.html#builtin-popcountg>.
/// C23: §7.18.3-§7.18.16, pp. 305-311; PDF pp. 318-324.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GenericBit {
    Popcount,
    Clz,
    Ctz,
    Parity,
    Ffs,
    Clrsb,
    LeadingZeros,
    LeadingOnes,
    TrailingZeros,
    TrailingOnes,
    FirstLeadingZero,
    FirstLeadingOne,
    FirstTrailingZero,
    FirstTrailingOne,
    CountZeros,
    CountOnes,
    HasSingleBit,
    BitWidth,
    BitFloor,
    BitCeil,
    RotateLeft,
    RotateRight,
}

impl GenericBit {
    /// Whether the operand must be signed (`__builtin_ffsg` and
    /// `__builtin_clrsbg`) rather than unsigned.
    pub(crate) const fn signed_operand(self) -> bool {
        matches!(self, Self::Ffs | Self::Clrsb)
    }

    /// Whether a second argument may give the result for a zero operand.
    pub(crate) const fn fallback(self) -> bool {
        matches!(self, Self::Clz | Self::Ctz)
    }

    /// Whether the second argument is a rotation count.
    pub(crate) const fn rotate(self) -> bool {
        matches!(self, Self::RotateLeft | Self::RotateRight)
    }

    /// Whether the operation is one of the `__builtin_stdc_*` forms, which
    /// GCC checks and reports apart from the older type-generic builtins.
    pub(crate) const fn stdc(self) -> bool {
        !matches!(
            self,
            Self::Popcount | Self::Clz | Self::Ctz | Self::Parity | Self::Ffs | Self::Clrsb
        )
    }

    /// The type of the result.
    pub(crate) const fn result(self) -> GenericBitResult {
        match self {
            | Self::Popcount | Self::Clz | Self::Ctz | Self::Parity | Self::Ffs | Self::Clrsb =>
                GenericBitResult::Int,
            | Self::HasSingleBit => GenericBitResult::Bool,
            | Self::BitFloor | Self::BitCeil | Self::RotateLeft | Self::RotateRight =>
                GenericBitResult::Operand,
            | _ => GenericBitResult::UnsignedInt,
        }
    }
}

/// The result type of a [`GenericBit`] operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GenericBitResult {
    Int,
    UnsignedInt,
    Bool,
    /// The operand's own type.
    Operand,
}

/// What a [`BuiltinOperation::Memory`] alias does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemoryBuiltin {
    /// `bcopy (source, destination, n)`: `memmove` with the pointers
    /// swapped.
    Bcopy,
    /// `bzero (destination, n)`: `memset (destination, 0, n)`.
    Bzero,
    /// `mempcpy (destination, source, n)`: `memcpy`, returning the end of
    /// the copy.
    Mempcpy,
}

/// The part of a complex value `__builtin_creal`, `__builtin_cimag` and
/// `__builtin_conj` compute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComplexPart {
    Real,
    Imaginary,
    Conjugate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverflowOperation {
    Add,
    Sub,
    Mul,
}

impl ArgumentRule {
    pub(crate) const fn value(conversion: ConversionRule) -> Self {
        Self {
            conversion,
            evaluation: ArgumentEvaluation::Value,
            constraint: ConstantConstraint::None,
            diagnostic: ConstraintDiagnostic::ArgumentType,
        }
    }

    pub(crate) const fn evaluation(evaluation: ArgumentEvaluation) -> Self {
        Self {
            evaluation,
            ..Self::value(ConversionRule::Unconverted)
        }
    }

    pub(crate) const fn constrained(
        conversion: ConversionRule,
        constraint: ConstantConstraint,
        diagnostic: ConstraintDiagnostic,
    ) -> Self {
        Self {
            constraint,
            diagnostic,
            ..Self::value(conversion)
        }
    }
}

/// Neutral atomic builtin contracts; spelling is resolved once by the registry.
/// GCC atomic/sync builtins and Clang C11 atomic builtins are extensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AtomicBuiltin {
    pub(crate) family:     AtomicFamily,
    pub(crate) operation:  AtomicOperation,
    pub(crate) generic:    bool,
    pub(crate) count:      usize,
    pub(crate) rmw:        AtomicRmw,
    pub(crate) return_new: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomicFamily {
    C11,
    Gnu,
    Sync,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomicOperation {
    Init,
    ThreadFence,
    SignalFence,
    AlwaysLockFree,
    IsLockFree,
    Load,
    Store,
    Exchange,
    Compare,
    TestSet,
    Clear,
    FetchAdd,
    FetchSub,
    FetchBitwise,
    FetchMinMax,
    ValueCompare,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomicRmw {
    Exchange,
    Add,
    Sub,
    And,
    Or,
    Xor,
    Nand,
    Min,
    Max,
}
