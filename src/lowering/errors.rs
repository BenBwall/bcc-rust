//! What lowering reports instead of IR: a translation unit it refuses, and
//! valid C it does not lower yet. Each error carries the syntax node's
//! provenance and renders through the shared diagnostic interface.

use std::fmt;

use crate::{
    configuration::CompilerIdentity,
    diagnostics::{
        Diagnostic,
        Explanation,
        ToDiagnostic,
        format_in,
    },
    translation_phases::{
        Context,
        ErrorSeverity,
        SourceVectors,
        semantic_analysis::{
            TypeId,
            Types,
            UnmodeledType,
            UnsupportedAttribute,
        },
    },
    util::{
        bump::Bump,
        string_cache::StringCacheId,
    },
};

/// One reason lowering produced no IR for a function, an object or the
/// whole unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LoweringError {
    pub(crate) kind:   LoweringErrorKind,
    /// The syntax the error is about; `None` when it concerns the whole
    /// unit.
    pub(crate) source: Option<SourceVectors>,
}

/// The registers GCC's refusals under `-mgeneral-regs-only` name.
/// GNU extension: GCC manual, "x86 Options".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DisabledRegister {
    SseReturn,
    X87Return,
    SseArgument,
}

/// What went wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LoweringErrorKind {
    /// An earlier phase reported an error, so no code is generated.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    UnitHasErrors,
    /// Valid C that this stage of lowering does not handle yet.
    Unsupported(Construct),
    /// Semantic analysis gave up on a type without a diagnostic, as it does
    /// for unmodeled extensions.
    UnanalyzedType,
    #[cfg(test)]
    CallDiagnostic(StringCacheId),
    UnmodeledType(UnmodeledType),
    /// A call of a builtin semantic analysis has no contract for: GCC's
    /// spelling where [`crate::builtins::unimplemented`] names it, else
    /// `None` for one this compiler does not know.
    UnsupportedBuiltin(Option<&'static str>),
    /// File-scope assembly in a form GCC's grammar and Clang reject.
    InvalidFileScopeAsm(FileScopeAsmFault),
    /// GCC's refusal of a floating value in a register that
    /// `-mgeneral-regs-only` takes away.
    /// GNU extension: GCC manual, "x86 Options".
    DisabledRegister(DisabledRegister),
    /// A fact lowering relies on is missing from the semantic results: a
    /// compiler bug, reported rather than turned into wrong code.
    MissingFact(&'static str),
    /// `__builtin_va_arg_pack ()` (`false`) or `__builtin_va_arg_pack_len ()`
    /// (`true`) where no call supplies the arguments: outside a copy of its
    /// function expanded for a call, or the pack not as the last argument
    /// after a callee's named parameters. GCC reports the same error.
    /// GNU extension: GCC manual, "Constructing Calls".
    InvalidArgumentPack(bool),
    /// An emitted `always_inline` function (this is its name) calls
    /// `__builtin_apply_args` or `__builtin_return`, which read and reload
    /// the registers of its own activation, so no call of it can be
    /// expanded. GCC reports the same error at the function's name
    /// (`inline_forbidden_p_stmt` in `tree-inline.cc`).
    /// GNU extension: GCC manual, "Constructing Calls" and "Common Function
    /// Attributes", `always_inline`.
    NeverInlined(StringCacheId),
    /// A direct call of `always_inline` function `inlined` from function
    /// `calling`, which lacks its feature `feature`, as both compilers refuse
    /// it. GNU extension: GCC manual, "x86 Function Attributes", `target`.
    TargetFeature {
        inlined: StringCacheId,
        calling: StringCacheId,
        feature: &'static str,
    },
    /// A call of x86 builtin `builtin` from a function that lacks its
    /// feature `feature`, as Clang refuses it.
    /// Clang extension: Clang Language Extensions, "Builtin Functions".
    BuiltinFeature {
        builtin: &'static str,
        feature: &'static str,
    },
    /// An `asm` operand of 32 (64) bytes in an `x` or `v` register, in a
    /// function without AVX (AVX-512F), whose registers hold at most 16
    /// (32) bytes: GCC's "impossible constraint", Clang's "invalid input
    /// size" or "invalid output size" for the constraint as written.
    /// GNU extension: GCC manual, "Machine Constraints", x86 family.
    AsmVectorSize {
        output:     bool,
        constraint: StringCacheId,
    },
    /// Clang's identity: a local register variable whose register name is of
    /// another width than its value's (`%xmm3` for a 32-byte vector, `%ymm3`
    /// for a `double`), which Clang passes to LLVM as written and LLVM
    /// refuses; GCC takes the name as the whole register. `register` is its
    /// number and `bytes` the width its name spells (16 for `xmm`).
    /// GNU extension: GCC manual, "Local Register Variables".
    AsmRegisterVariableSize {
        register: u8,
        bytes:    u8,
    },
    /// GCC's identity: an output and the input that matches it are local
    /// register variables of two registers, which GCC rejects as "invalid
    /// hard register usage between output operand and matching constraint
    /// operand". GNU extension: GCC manual, "Local Register Variables".
    AsmTiedRegisterVariables,
    /// GCC's identity: two outputs are local register variables of one
    /// register, "invalid hard register usage between output operands".
    /// GNU extension: GCC manual, "Local Register Variables".
    AsmRegisterVariableOutputs,
    /// GCC's identity: an early-clobber output and an input are local
    /// register variables of one register, "invalid hard register usage
    /// between earlyclobber operand and input operand".
    /// GNU extension: GCC manual, "Local Register Variables".
    AsmRegisterVariableEarlyClobber,
    /// `caller` calls the external function `routine` by name, or reads the
    /// external object, which the unit gives to something else
    /// (`runtime_calls.rs`).
    /// C99: §7.1.3 paragraphs 1-2, p. 166; PDF p. 178.
    RuntimeName {
        routine: &'static str,
        caller:  RuntimeCaller,
        taken:   TakenName,
    },
    /// A `return` that a `musttail` attribute marks leaves the scope of an
    /// object with a `cleanup` attribute, whose function would run after
    /// the call: Clang's `err_musttail_scope`.
    /// Clang extension: Clang Attributes Reference, `musttail`.
    MustTailCleanup,
}

/// What calls a runtime function: a builtin, by its spelling, or an
/// operation lowering carries out with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RuntimeCaller {
    Builtin(&'static str),
    Operation(&'static str),
}

/// What a unit gives a runtime function's or object's name to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TakenName {
    /// A function with internal linkage, which is not the runtime's.
    InternalFunction,
    /// An object, where the runtime's is a function.
    Object,
    /// A function of another type, where the call needs the function itself.
    OtherType,
    /// A function, where the runtime's is an object.
    Function,
}

/// A construct outside the prototype subset of `middle-end.md`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Construct {
    ComplexAtomic,
    Atomic,
    VariableLengthArray,
    /// A use of GNU's structure or union with a member of variable size
    /// that lowering does not implement. GNU extension: GCC manual,
    /// "Variable Length".
    VariableSizeRecord,
    /// A structure or union of atomic type passed or returned by value,
    /// whose calling convention (an atomic type may be larger than its
    /// non-atomic one, C11 §6.2.5p27) lowering does not model.
    AtomicAggregateValue,
    /// A GNU record with a member of variable size that no evaluation
    /// reaches, which GCC lays out before its statement where bcc cannot
    /// lay it out when and as often as GCC does.
    RecordLayout(crate::translation_phases::semantic_analysis::LayoutRefusal),
    /// A size read where nothing evaluated its bounds: a GNU record with a
    /// member of variable size used after the code that lays it out, such
    /// as a tagged record defined in `if (0)` or after a `return` that a
    /// label then reaches. GCC reads an indeterminate size there.
    UnevaluatedVariableSize,
    /// A vector of 32 bytes or more by value in a function other objects can
    /// reach, where an option or attribute bcc ignores changes its convention.
    ForeignVectorAbi,
    /// A named vector in YMM of a variadic function, as GCC passes it.
    VariadicNamedVector,
    /// A vector of 32 bytes or more by value in a function whose `target`
    /// attribute gives such vectors other registers than bcc's calls use.
    TargetVectorRegisters,
    /// A call or address of an external multiversioned function whose
    /// versions return a vector in other registers than the calling unit
    /// reads (`target_versions.rs`).
    VersionsReturnApart,
    /// A vector of 32 bytes or more by value from a function without AVX to
    /// one whose `target` attribute turns AVX on, which takes it in a YMM
    /// register (GCC's "AVX vector argument without AVX enabled changes the
    /// ABI").
    AvxCallee,
    /// A vector of 32 or 64 bytes among the `...` of a Win64 call whose
    /// caller's features split it over more than one XMM or YMM register:
    /// LLVM then passes a reference to each piece, where `va_arg` reads one.
    Win64VariadicVector,
    /// MSVC `__asm` blocks.
    InlineAssembly,
    /// A GNU `asm` operand in a register class or of a type lowering does
    /// not implement: x87, MMX and register pairs, `__int128`, aggregates in
    /// registers, or an immediate address with an offset.
    InlineAssemblyOperand,
    /// An object aligned to more than 2^31 bytes, as a GNU vector of 8 GiB
    /// or more is, which the IR's alignment cannot hold.
    ExcessiveAlignment,
    /// A conversion between a `_BitInt` wider than 128 bits and a decimal
    /// floating type, which GCC computes with libgcc's `__bid_*bitint*`
    /// routines and bcc has no lowering for.
    WideBitIntDecimal,
    /// Floating code under `-mgeneral-regs-only` that GCC would compile but
    /// bcc has no general-register code for.
    FloatingWithoutSse,
    /// An assignment to a local register variable in the stack pointer.
    StackPointerVariableWrite,
    /// A GNU global register variable in a register a call may change, in
    /// the frame pointer or outside the general registers, of a type that
    /// is no integer or pointer of at most 64 bits, or on a target without
    /// the x86-64 registers.
    GlobalRegisterVariable,
    /// An interrupt handler with variable arguments.
    VariadicHandler,
    /// The address of a GNU global register variable, taken before the
    /// declaration that gives the variable its register.
    RegisterVariableAddress,
    /// A GNU local register variable in a register a global register
    /// variable of the unit has.
    SharedRegisterVariable,
    /// An `asm` operand that is a GNU local register variable whose
    /// register its constraint cannot take or lowering cannot place it in.
    RegisterVariableOperand,
    /// A file-scope assembly template with NUL or bytes that are not
    /// UTF-8, which Clang accepts.
    FileScopeAssembly,
    AssemblerLabel,
    /// An attribute semantic analysis accepted whose meaning code generation
    /// lacks.
    Attribute(UnsupportedAttribute),
    StructuredExceptionHandling,
    /// Under `-fnon-call-exceptions`, an operation that may trap (an access
    /// through a pointer, an integer division, floating arithmetic) in the
    /// scope of a cleanup, which would need a landing pad for the trap.
    TrappingInCleanupScope,
    /// A `goto` from a nested function to a label of a function around
    /// it on a Windows target, whose `longjmp` unwinds through structured
    /// exception handling, or on WebAssembly, whose code cannot restore
    /// another function's frame. GNU extension: GCC manual, "Nested
    /// Functions".
    NonLocalGotoTarget,
    /// A nested function on `x86_64-pc-windows-msvc`, whose stack probe
    /// `__chkstk` clobbers the `%r10` its static chain arrives in.
    NestedChainTarget,
    /// The address of a nested function on `x86_64-w64-windows-gnu`, where
    /// Windows enforces DEP: its trampoline would run from a stack that is
    /// not executable, which GCC's MinGW port makes so through
    /// `__enable_execute_stack` at each trampoline.
    NestedTrampolineTarget,
    /// `__builtin_frame_address` or `__builtin_return_address` above level
    /// 0 where no frame-pointer chain links the callers' frames: on Windows,
    /// whose unwind tables describe the frames instead, and
    /// `__builtin_return_address` on WebAssembly, whose return addresses are
    /// not in memory (an outer frame address there is null, as in Clang).
    /// GNU extension: GCC manual, "Return Address".
    OuterFrameTarget,
    /// `__builtin_apply_args`, `__builtin_apply` or `__builtin_return` where
    /// the blocks' register layout is not implemented: anything but System
    /// V x86-64. GNU extension: GCC manual, "Constructing Calls".
    ApplyTarget,
    /// `__builtin_frame_address` or `__builtin_return_address` above level
    /// 65535, which Clang refuses; GCC takes the level and unrolls the walk.
    OuterFrameLevel,
    Builtin,
    StaticInitializer,
    Initializer,
    SelectionDeclaration,
    Extension,
    /// An automatic object or compound literal of 4 GiB or more, beyond the
    /// IR's 32-bit stack slot sizes.
    LargeAutomaticObject,
    /// A conversion between a `_BitInt` of more than 128 bits and a
    /// complex type.
    WideBitIntConversion,
    /// A function whose `_BitInt` results of more than 128 bits would need
    /// more stack than a default thread has.
    WideBitIntTemporaries,
    /// An access to a `volatile` bit-field under
    /// `-fstrict-volatile-bitfields` whose loads and stores would not be
    /// GCC's. GNU extension: GCC Code Gen Options.
    StrictVolatileBitField,
    /// A scalar in GCC's reverse storage order with no reverse access: a
    /// `_BitInt` of more than 128 bits, a bit-field under
    /// `-fstrict-volatile-bitfields`, or an x87 `long double` or address
    /// that an initializer stores. GNU extension: GCC manual, "Common Type
    /// Attributes", `scalar_storage_order`.
    ReverseStorageOrder,
    /// `__builtin_call_with_static_chain` of a call lowering makes another
    /// way: one to a function using `__builtin_va_arg_pack`, or `musttail`.
    StaticChainCall,
    /// A `musttail` call of a library function a constant rounding mode
    /// brackets (`static_rounding.rs`): the dynamic mode must come back
    /// after the call, so the call cannot end the function.
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
    RoundedTailCall,
    /// `__builtin_apply` in the scope of a cleanup under `-fexceptions`,
    /// which no unwind edge would cover.
    UnwindingApply,
    /// An interrupt handler under `-finstrument-functions`, which the
    /// processor enters without a return address to report
    /// (`instrumentation.rs`).
    InstrumentedHandler,
    /// A function under `-finstrument-functions` on WebAssembly, whose code
    /// has no return addresses to report, as Clang's WebAssembly back end
    /// has none.
    InstrumentationTarget,
}

/// The errors of one translation unit, in the `'ir` arena.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LoweringErrors<'ir> {
    pub(crate) errors: &'ir [LoweringError],
}

impl LoweringError {
    pub(super) fn unanalyzed_kind(types: &Types<'_>, ty: TypeId) -> LoweringErrorKind {
        types.unmodeled_type(ty).map_or(
            LoweringErrorKind::UnanalyzedType,
            LoweringErrorKind::UnmodeledType,
        )
    }

    pub(super) const fn unsupported(construct: Construct, source: SourceVectors) -> Self {
        Self {
            kind:   LoweringErrorKind::Unsupported(construct),
            source: Some(source),
        }
    }

    pub(super) const fn missing(fact: &'static str, source: SourceVectors) -> Self {
        Self {
            kind:   LoweringErrorKind::MissingFact(fact),
            source: Some(source),
        }
    }

    pub(super) fn unanalyzed(types: &Types<'_>, ty: TypeId, source: SourceVectors) -> Self {
        Self {
            kind:   Self::unanalyzed_kind(types, ty),
            source: Some(source),
        }
    }
}

impl Construct {
    /// The construct as the diagnostic names it.
    pub(crate) const fn description(self) -> &'static str {
        match self {
            | Self::ComplexAtomic => "atomic complex objects",
            | Self::Atomic => "atomic types",
            | Self::VariableLengthArray => "variable length arrays",
            | Self::VariableSizeRecord =>
                "this use of a structure or union with a member of variable size",
            | Self::AtomicAggregateValue =>
                "passing or returning an atomic structure or union by value",
            | Self::RecordLayout(reason) => {
                use crate::translation_phases::semantic_analysis::LayoutRefusal as R;
                match reason {
                    | R::PrototypeParameter =>
                        "a structure or union with a member of variable size in a prototype's \
                         parameter whose size reads a parameter of that prototype",
                    | R::StatementExpression =>
                        "a structure or union with a member of variable size, defined where no \
                         evaluation reaches it, whose size runs a statement expression",
                    | R::ForStatement =>
                        "a structure or union with a member of variable size defined where no \
                         evaluation reaches it in a `for` statement's clauses",
                    | R::CaseLabel =>
                        "a structure or union with a member of variable size defined in a `case` \
                         label",
                    | R::SeveralDeclarators =>
                        "a structure or union with a member of variable size defined where no \
                         evaluation reaches it in a declaration of several declarators",
                    | R::SameStatementObject =>
                        "a structure or union with a member of variable size defined where no \
                         evaluation reaches it whose size reads an object declared in the same \
                         statement",
                    | R::OmittedVariableType =>
                        "a structure or union with a member of variable size defined in an operand \
                         that is not evaluated whose size evaluates a type of variable size",
                }
            },
            | Self::UnevaluatedVariableSize =>
                "a variable size read where no evaluation of its bounds reaches, as of a structure \
                 or union with a member of variable size laid out only in code that never runs",
            | Self::ForeignVectorAbi =>
                "passing a vector of 32 bytes or more by value to or from another object when a \
                 target attribute, or a -march= or -m option that bcc ignores, changes how it \
                 travels",
            | Self::VersionsReturnApart =>
                "a call or address of a multiversioned function whose versions return a vector in \
                 other registers than this unit reads (compile the unit with the versions' vector \
                 features, such as -mavx or -mavx512f, or return the vector through a pointer)",
            | Self::TargetVectorRegisters =>
                "passing a vector by value to or from a function whose target attribute turns AVX \
                 off (of 32 bytes or more), or AVX-512 off (of 64 bytes), under the command line's \
                 AVX",
            | Self::AvxCallee =>
                "passing or returning a vector of 32 bytes (64 bytes) by value between functions \
                 of which only one has AVX (AVX512F), which give it different registers",
            | Self::VariadicNamedVector =>
                "a named vector parameter of 32 or 64 bytes of a variadic function other objects \
                 can call, which GCC passes in a YMM or ZMM register and LLVM can only pass on the \
                 stack",
            | Self::Win64VariadicVector =>
                "a vector of 32 or 64 bytes as a variadic argument on Windows x64 where the caller \
                 lacks AVX (AVX512F): Clang passes a reference to each 16-byte (32-byte) piece, \
                 but va_arg reads one",
            | Self::InlineAssembly => "MSVC inline assembly",
            | Self::InlineAssemblyOperand =>
                "inline assembly operands of this register class or type",
            | Self::ExcessiveAlignment => "an object aligned to more than 2^31 bytes",
            | Self::WideBitIntDecimal =>
                "a conversion between a _BitInt wider than 128 bits and a decimal floating type",
            | Self::FloatingWithoutSse => "floating-point values under -mgeneral-regs-only",
            | Self::StackPointerVariableWrite =>
                "an assignment to a register variable in the stack pointer",
            | Self::GlobalRegisterVariable =>
                "a global register variable other than an integer or a pointer in %rbx or %r12 to \
                 %r15 on x86-64, or one read from %rsp",
            | Self::VariadicHandler => "an interrupt service routine with variable arguments",
            | Self::RegisterVariableAddress =>
                "the address of a global register variable, taken before the declaration that \
                 names its register",
            | Self::SharedRegisterVariable =>
                "a local register variable in the register of a global register variable",
            | Self::RegisterVariableOperand =>
                "an asm operand in this local register variable's register",
            | Self::FileScopeAssembly =>
                "file-scope assembly templates containing NUL or bytes that are not UTF-8",
            | Self::AssemblerLabel => "assembler labels",
            | Self::Attribute(attribute) => attribute.description(),
            | Self::StructuredExceptionHandling => "structured exception handling",
            | Self::TrappingInCleanupScope =>
                "under -fnon-call-exceptions, an operation that may trap (an access through a \
                 pointer, an integer division or floating arithmetic) in the scope of a cleanup",
            | Self::NonLocalGotoTarget =>
                "a jump out of a nested function on Windows and WebAssembly targets",
            | Self::NestedChainTarget => "nested functions on x86_64-pc-windows-msvc",
            | Self::NestedTrampolineTarget =>
                "the address of a nested function on x86_64-w64-windows-gnu",
            | Self::OuterFrameTarget =>
                "__builtin_frame_address and __builtin_return_address above level 0 on this \
                 target, whose frames no frame-pointer chain links",
            | Self::ApplyTarget =>
                "__builtin_apply_args, __builtin_apply and __builtin_return on this target: only \
                 the System V x86-64 argument and result registers are implemented",
            | Self::OuterFrameLevel =>
                "__builtin_frame_address and __builtin_return_address above level 65535",
            | Self::Builtin => "this builtin",
            | Self::StaticChainCall => "`__builtin_call_with_static_chain` of this call",
            | Self::RoundedTailCall =>
                "a `musttail` call of a function computed in the constant rounding mode `#pragma \
                 STDC FENV_ROUND` names, whose dynamic mode must be restored after the call",
            | Self::UnwindingApply =>
                "`__builtin_apply` in the scope of a cleanup under -fexceptions",
            | Self::InstrumentedHandler => "an interrupt handler under -finstrument-functions",
            | Self::InstrumentationTarget =>
                "-finstrument-functions on this target, whose code has no return addresses",
            | Self::StaticInitializer => "this static initializer",
            | Self::Initializer => "this initializer",
            | Self::SelectionDeclaration => "declarations in selection statements",
            | Self::Extension => "this extension",
            | Self::LargeAutomaticObject => "automatic objects of 4 GiB or more",
            | Self::WideBitIntConversion =>
                "conversions between complex types and _BitInt types of more than 128 bits",
            | Self::WideBitIntTemporaries =>
                "functions whose wide _BitInt results need more than 6 MiB of stack",
            | Self::StrictVolatileBitField =>
                "this access to a volatile bit-field under -fstrict-volatile-bitfields, whose \
                 loads and stores would not match GCC's",
            | Self::ReverseStorageOrder =>
                "this scalar in reverse storage order (scalar_storage_order): a wide _BitInt, an \
                 x87 long double, an address, or a bit-field under -fstrict-volatile-bitfields",
        }
    }
}

/// Why a file-scope `asm` is invalid: basic assembly outside a function
/// takes one narrow string literal and nothing else.
/// GNU extension: GCC manual, "Basic Asm".
/// <https://gcc.gnu.org/onlinedocs/gcc/Basic-Asm.html>
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FileScopeAsmFault {
    Volatile,
    Inline,
    Goto,
    /// Output or input operands, clobbers, goto labels or their colons.
    Operands,
    /// An `L`, `u` or `U` template.
    WideTemplate,
    /// A `u8` template.
    UnicodeTemplate,
}

impl FileScopeAsmFault {
    /// The diagnostic message, in Clang's wording where Clang has one.
    pub(crate) const fn message(self) -> &'static str {
        match self {
            | Self::Volatile => "meaningless 'volatile' on asm outside function",
            | Self::Inline => "meaningless 'inline' on asm outside function",
            | Self::Goto => "meaningless 'goto' on asm outside function",
            | Self::Operands => "file-scope asm cannot have operands, clobbers or labels",
            | Self::WideTemplate => "cannot use wide string literal in 'asm'",
            | Self::UnicodeTemplate => "cannot use unicode string literal in 'asm'",
        }
    }
}

impl LoweringErrorKind {
    fn message(self) -> &'static str {
        match self {
            | Self::DisabledRegister(DisabledRegister::SseReturn) =>
                "SSE register return with SSE disabled",
            | Self::DisabledRegister(DisabledRegister::X87Return) =>
                "x87 register return with x87 disabled",
            | Self::DisabledRegister(DisabledRegister::SseArgument) =>
                "SSE register argument with SSE disabled",
            #[cfg(test)]
            | Self::CallDiagnostic(_) => "function attribute diagnostic",
            | Self::UnitHasErrors => "code is not generated for a translation unit with errors",
            | Self::Unsupported(_) | Self::UnmodeledType(_) | Self::UnsupportedBuiltin(_) =>
                "not yet supported by lowering",
            | Self::UnanalyzedType =>
                "not yet supported by lowering: a type built from an extension semantic analysis \
                 does not model",
            | Self::MissingFact(_) => "internal error: lowering is missing a semantic fact",
            | Self::InvalidFileScopeAsm(fault) => fault.message(),
            | Self::InvalidArgumentPack(false) => "invalid use of '__builtin_va_arg_pack ()'",
            | Self::InvalidArgumentPack(true) => "invalid use of '__builtin_va_arg_pack_len ()'",
            | Self::NeverInlined(_) =>
                "an always_inline function uses '__builtin_return' or '__builtin_apply_args'",
            | Self::TargetFeature { .. } =>
                "an always_inline function needs a target feature the calling function lacks",
            | Self::BuiltinFeature { .. } =>
                "a builtin needs a target feature the calling function lacks",
            | Self::AsmVectorSize { .. } => "impossible constraint in 'asm'",
            | Self::AsmRegisterVariableSize { .. } =>
                "a register variable's register does not match its type",
            | Self::AsmTiedRegisterVariables =>
                "invalid hard register usage between output operand and matching constraint operand",
            | Self::AsmRegisterVariableOutputs =>
                "invalid hard register usage between output operands",
            | Self::AsmRegisterVariableEarlyClobber =>
                "invalid hard register usage between earlyclobber operand and input operand",
            | Self::RuntimeName { .. } => "a runtime symbol's name is taken",
            | Self::MustTailCleanup => "cannot perform a tail call from this return statement",
        }
    }
}

impl ToDiagnostic for LoweringError {
    fn diagnostic_in<'d>(
        &self,
        context: &Context<'_>,
        source: SourceVectors,
        arena: &'d Bump,
    ) -> Diagnostic<'d> {
        let message = match self.kind {
            #[cfg(test)]
            | LoweringErrorKind::CallDiagnostic(message) =>
                arena.alloc_str(context.string_cache.at(message)),
            | LoweringErrorKind::Unsupported(construct) => format_in!(
                arena,
                "{}: {}",
                self.kind.message(),
                construct.description()
            ),
            | LoweringErrorKind::UnmodeledType(reason) =>
                format_in!(arena, "{}: {}", self.kind.message(), reason.description()),
            | LoweringErrorKind::MissingFact(fact) =>
                format_in!(arena, "{}: {fact}", self.kind.message()),
            | LoweringErrorKind::UnsupportedBuiltin(Some(name)) =>
                format_in!(arena, "{}: `{name}`", self.kind.message()),
            | LoweringErrorKind::UnsupportedBuiltin(None) => format_in!(
                arena,
                "{}: a builtin this compiler does not know",
                self.kind.message()
            ),
            | LoweringErrorKind::NeverInlined(function) => format_in!(
                arena,
                "function '{}' can never be inlined because it uses '__builtin_return' or \
                 '__builtin_apply_args'",
                context.string_cache.at(function)
            ),
            | LoweringErrorKind::TargetFeature {
                inlined,
                calling,
                feature,
            } => {
                let (inlined, calling) = (
                    context.string_cache.at(inlined),
                    context.string_cache.at(calling),
                );
                // A helper of bcc's intrinsic headers is named by the
                // intrinsic whose macro called it, which is what the program
                // wrote.
                let inlined = match context.outermost_macro_name(source) {
                    | Some(intrinsic)
                        if inlined.starts_with("__bcc") && !intrinsic.starts_with("__") =>
                        intrinsic,
                    | _ => inlined,
                };
                if context.configuration.compiler_identity() == CompilerIdentity::Gcc {
                    format_in!(
                        arena,
                        "inlining failed in call to 'always_inline' '{inlined}': target specific \
                         option mismatch"
                    )
                } else {
                    format_in!(
                        arena,
                        "always_inline function '{inlined}' requires target feature '{feature}', \
                         but would be inlined into function '{calling}' that is compiled without \
                         support for '{feature}'"
                    )
                }
            },
            | LoweringErrorKind::AsmVectorSize { output, constraint }
                if context.configuration.compiler_identity() != CompilerIdentity::Gcc =>
            {
                let constraint = context.string_cache.at(constraint).trim_matches('"');
                let role = if output { "output" } else { "input" };
                format_in!(arena, "invalid {role} size for constraint '{constraint}'")
            },
            | LoweringErrorKind::AsmRegisterVariableSize { register, bytes } => {
                let (lower, upper) = match bytes {
                    | 32 => ('y', 'Y'),
                    | 64 => ('z', 'Z'),
                    | _ => ('x', 'X'),
                };
                format_in!(
                    arena,
                    "register '{upper}MM{register}' allocated for constraint \
                     '{{{lower}mm{register}}}' does not match required type"
                )
            },
            | LoweringErrorKind::BuiltinFeature { builtin, feature } =>
                if context.configuration.compiler_identity() == CompilerIdentity::Gcc {
                    format_in!(arena, "'{builtin}' needs isa option -m{feature}")
                } else {
                    format_in!(arena, "'{builtin}' needs target feature {feature}")
                },
            | LoweringErrorKind::RuntimeName {
                routine,
                caller,
                taken,
            } => {
                let (uses, taken) = match taken {
                    | TakenName::InternalFunction => (
                        "calls the external function",
                        "names a function with internal linkage",
                    ),
                    | TakenName::Object => ("calls the external function", "names an object"),
                    | TakenName::OtherType => (
                        "calls the external function",
                        "is declared with another type",
                    ),
                    | TakenName::Function => ("reads the external object", "names a function"),
                };
                match caller {
                    | RuntimeCaller::Builtin(caller) => format_in!(
                        arena,
                        "'{caller}' {uses} '{routine}', but '{routine}' {taken} here"
                    ),
                    | RuntimeCaller::Operation(caller) => format_in!(
                        arena,
                        "{caller} {uses} '{routine}', but '{routine}' {taken} here"
                    ),
                }
            },
            | kind => kind.message(),
        };
        let explanation = Explanation::new(arena, message);
        let explanation = match self.kind {
            | LoweringErrorKind::Unsupported(_) => explanation
                .label("lowering stops here")
                .note("the program is valid C; this compiler cannot translate it yet"),
            | LoweringErrorKind::UnanalyzedType =>
                explanation.label("the type could not be analyzed"),
            | LoweringErrorKind::UnsupportedBuiltin(_) =>
                explanation.label("this builtin is called here"),
            | LoweringErrorKind::UnmodeledType(_) => explanation
                .label("this expression or object uses the unsupported construct")
                .note("semantic analysis does not yet model this construct"),
            | LoweringErrorKind::InvalidFileScopeAsm(_) => explanation
                .label("invalid file-scope asm")
                .note("asm outside a function takes exactly one narrow string literal"),
            | LoweringErrorKind::TargetFeature { .. }
            | LoweringErrorKind::BuiltinFeature { .. } => explanation
                .label("called here")
                .note("a function may use only the instructions its target features allow"),
            | LoweringErrorKind::NeverInlined(_) =>
                explanation.label("declared always_inline").note(
                    "the builtins read and reload the registers of the function's own call, which \
                     a copy expanded into a caller does not have",
                ),
            | LoweringErrorKind::MustTailCleanup => explanation
                .label("a 'musttail' return leaves a cleanup's scope")
                .note("the cleanup's function would have to run after the tail call returns"),
            | LoweringErrorKind::InvalidArgumentPack(_) => explanation
                .label("no call supplies the anonymous arguments here")
                .note(
                    "only a direct call of the variadic function using it, which is then always \
                     inlined, can forward its anonymous arguments, as the last argument of a call",
                ),
            | _ => explanation,
        };
        explanation.at(ErrorSeverity::Error, source)
    }
}

impl fmt::Display for LoweringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.message())?;
        match self.kind {
            | LoweringErrorKind::Unsupported(construct) =>
                write!(f, ": {}", construct.description()),
            | LoweringErrorKind::UnmodeledType(reason) => write!(f, ": {}", reason.description()),
            | LoweringErrorKind::MissingFact(fact) => write!(f, ": {fact}"),
            | LoweringErrorKind::UnsupportedBuiltin(Some(name)) => write!(f, ": `{name}`"),
            | LoweringErrorKind::UnsupportedBuiltin(None) =>
                f.write_str(": a builtin this compiler does not know"),
            | _ => Ok(()),
        }
    }
}
