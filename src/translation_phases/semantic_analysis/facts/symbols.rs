//! Entity and symbol facts from validated GNU attributes: weak linkage,
//! aliases, sections, retention, function code alignment, constructors and
//! destructors, and the attributes whose meaning code generation cannot
//! honor. Semantic analysis validates each attribute once; lowering reads
//! these records and never parses attribute tokens.
//! GNU extension: GCC manual, "Common Function Attributes" and "Common
//! Variable Attributes".
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Variable-Attributes.html>
//! C99: §6.2.2p2, p. 30; PDF p. 42 (every declaration of a linked
//! identifier denotes one entity, so their attributes merge).

use super::correspondence::EntityId;
use crate::{
    translation_phases::SourceVectors,
    util::{
        bump::ArenaMap,
        string_cache::StringCacheId,
    },
};

/// Retained entity attributes, constructor/destructor registrations and
/// capability refusals.
#[derive(Debug)]
pub(crate) struct SymbolFacts<'tu> {
    pub(in crate::translation_phases::semantic_analysis) entities:
        ArenaMap<'tu, EntityId, EntityAttributes<'tu>>,
    /// Resolved convention requests on declarations and callable type sites.
    /// All supported requests currently resolve to the target C convention;
    /// other requests retain their existing downstream capability refusal.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Retained convention sites are inspectable; unsupported requests use \
                      refusals."
        )
    )]
    pub(crate) conventions: &'tu [ConventionFacts],
    /// Constructor and destructor definitions in definition order.
    pub(crate) init_functions: &'tu [InitFunctionFacts],
    /// Every alias declaration, resolved to the definition it names.
    pub(crate) aliases: &'tu [AliasFacts],
    /// Every `weakref`, with the binding of its target if this unit has one.
    pub(crate) weakrefs: &'tu [WeakrefFacts],
    /// Accepted attributes and conventions whose meaning code generation
    /// does not implement; lowering refuses each one at its provenance.
    pub(crate) refusals: &'tu [AttributeRefusal],
}

impl<'tu> SymbolFacts<'tu> {
    /// The merged attributes of an entity, if any declaration had one.
    pub(crate) fn entity(&self, entity: EntityId) -> Option<&EntityAttributes<'tu>> {
        self.entities.get(&entity)
    }
}

/// What a GNU `format` attribute's archetype says the format string
/// directs. GNU extension: GCC manual, "Common Function Attributes",
/// `format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatKind {
    /// `printf`, `gnu_printf`: output conversions (C99 §7.19.6.1).
    Printf,
    /// `scanf`, `gnu_scanf`: input conversions (C99 §7.19.6.2).
    Scanf,
    /// An archetype bcc recognizes and does not check, such as `strftime`.
    Unchecked,
}

/// A GNU `format` attribute's operands, as written: the archetype, the
/// format parameter and the first data parameter, each from 1, the last 0
/// for a function that takes its data as a `va_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FormatAttribute {
    pub(crate) kind:   FormatKind,
    pub(crate) format: u32,
    pub(crate) first:  u32,
    /// Whether GCC reads the format by the Microsoft C runtime's rules
    /// (`ms_printf`, `ms_scanf`), as MinGW does `format(printf)`.
    pub(crate) ms:     bool,
}

/// One version GNU `target_clones` makes of a function, which its
/// resolver chooses when the processor has the version's feature.
/// GNU extension: GCC manual, "Common Function Attributes", `target_clones`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CloneVersion<'tu> {
    /// The version as written: a feature, or `default`.
    pub(crate) name:   &'tu str,
    /// Its number in Clang's symbol: its position in the attribute's list
    /// leaving `default` out, and for `default` the number after the last.
    pub(crate) index:  u32,
    /// The features its code may use; none for the default version, which
    /// has the command line's.
    pub(crate) target: Option<&'tu crate::target::FunctionTarget>,
    /// The `__builtin_cpu_supports` bit its resolver tests and where the
    /// compiler tests it (`target::clone_priority`); none for the default,
    /// which the resolver chooses last.
    pub(crate) test:   Option<(u8, usize)>,
}

/// The versions of a function Clang's `target` attribute multiversions, in
/// the order of their first declarations, and the version each declaration
/// of the function declares.
/// Clang extension: Clang Attributes Reference, "target".
#[derive(Debug, Clone, Copy)]
pub(crate) struct TargetVersions<'tu> {
    pub(crate) versions:       &'tu [TargetVersion<'tu>],
    /// Each declaration's binding and the index of its version, in binding
    /// order.
    pub(crate) bindings:       &'tu [(usize, u32)],
    /// Whether bcc makes the versions; otherwise the default version is the
    /// function, and no other version is emitted.
    pub(crate) dispatch:       bool,
    /// The size of a vector an external function's versions return in
    /// other registers than the unit reads: Clang's versions, which another
    /// unit may define, return it where a call here does not read it, so
    /// lowering refuses each call or address it emits, unless the unit's own
    /// definitions of every version answer it.
    pub(crate) returned_apart: Option<u64>,
}

impl TargetVersions<'_> {
    /// The index of the version `binding` declares.
    pub(crate) fn version_of(&self, binding: usize) -> Option<u32> {
        self.bindings
            .binary_search_by_key(&binding, |&(binding, _)| binding)
            .ok()
            .map(|index| self.bindings[index].1)
    }

    /// The index of the default version, if the unit declares it.
    pub(crate) fn default_version(&self) -> Option<usize> {
        self.versions
            .iter()
            .position(|version| version.suffix.is_none())
    }
}

/// One version of a multiversioned function.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TargetVersion<'tu> {
    /// What Clang appends to the function's symbol after a dot: the
    /// processor as `arch_name`, then the features by priority, joined by
    /// `_`. `None` for the default version, whose symbol is the function's.
    pub(crate) suffix:        Option<&'tu str>,
    /// The features its body may use; none for the default version, which
    /// has the command line's.
    pub(crate) target:        Option<&'tu crate::target::FunctionTarget>,
    /// The processor the resolver compares `__cpu_model` with, if any.
    pub(crate) processor:     Option<(crate::target::CpuField, u8)>,
    /// The `__cpu_model`/`__cpu_features2` bits of its features.
    pub(crate) features:      &'tu [u8],
    /// Clang's priority: the resolver tests higher priorities first, and
    /// versions of equal priority in the order of their first declarations.
    pub(crate) priority:      u32,
    /// Its definition was read before the function was multiversioned:
    /// Clang emitted its body as the plain function's, so its static
    /// objects are named after the function's own symbol.
    pub(crate) plain_statics: bool,
    /// The unit defines it.
    pub(crate) defined:       bool,
}

/// Attributes merged over every declaration of one entity.
#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent attribute fact that lowering reads on its own."
)]
pub(crate) struct EntityAttributes<'tu> {
    /// GNU `weak`: a definition yields to a strong one at link time; an
    /// undefined declaration may stay undefined, with a null address.
    pub(crate) weak:                  bool,
    /// GCC's `weakref`, whose target may be missing at run time.
    pub(crate) weak_reference:        bool,
    /// GNU `section("name")`, from the declaration that wrote it.
    pub(crate) section:               Option<&'tu str>,
    /// GNU `used`: emit the definition even if nothing references it.
    pub(crate) used:                  bool,
    /// GNU `const` or `pure` on a function: GCC gives its calls no side
    /// effect of their own, which its fallthrough check reads.
    pub(crate) pure:                  bool,
    /// GNU `aligned` on a function: the alignment of its code, in bytes.
    pub(crate) code_alignment:        u32,
    /// GNU `visibility`, from the declaration that wrote it.
    pub(crate) visibility:            Option<Visibility>,
    /// Calls may return a second time, after a `longjmp`: GNU
    /// `returns_twice`, or a linked function that the external-symbol
    /// contract (`builtins::external_contract`) lists, as `_setjmp` is.
    /// Lowering marks the IR function, which the optimizer and back ends
    /// read. C99: §7.13.2.1 paragraph 4, p. 244; PDF p. 256.
    pub(crate) returns_twice:         bool,
    /// GNU `nothrow`: the function's calls never unwind, so they get no
    /// unwind edge under `-fexceptions`.
    pub(crate) nothrow:               bool,
    /// GNU `nonnull`: zero-based parameter positions, or None when absent.
    /// An empty slice applies to every pointer parameter. These facts are
    /// diagnostic only.
    pub(crate) nonnull:               Option<&'tu [usize]>,
    /// Where the first `nonnull` was written, which Clang's
    /// `UndefinedBehaviorSanitizer` report points to.
    pub(crate) nonnull_site:          Option<SourceVectors>,
    /// GNU `returns_nonnull` on a function returning a pointer, and where it
    /// was written: the result is never null, which
    /// `-fsanitize=returns-nonnull-attribute` checks.
    pub(crate) returns_nonnull:       Option<SourceVectors>,
    /// GNU `format(archetype, string-index, first-to-check)`, from the
    /// last declaration that gave one. Diagnostic only.
    pub(crate) format:                Option<FormatAttribute>,
    /// GNU `format_arg(string-index)`: one bit for each parameter, from 0,
    /// whose format string the result is. Diagnostic only.
    pub(crate) format_arg:            u32,
    /// GNU error/warning contract, retained from the first declaration.
    pub(crate) call_diagnostic:       Option<FunctionCallDiagnostic>,
    /// A declaration of the object specifies its alignment, by GNU
    /// `aligned` or `_Alignas`, rather than a typedef: that alignment is the
    /// object's own, which the System V rule for large arrays does not raise
    /// (as in Clang, `ASTContext::getDeclAlign`).
    /// C11: §6.7.5p6, p. 127; PDF p. 145.
    pub(crate) declared_alignment:    bool,
    /// GNU `noinline`/`noipa` or `always_inline` on a function.
    pub(crate) inlining:              Inlining,
    /// GNU `no_instrument_function` on a function.
    pub(crate) no_instrument:         bool,
    /// GNU `no_stack_protector` on a function.
    pub(crate) no_stack_protector:    bool,
    /// GCC `stack_protect` on a function.
    pub(crate) stack_protect:         bool,
    /// GNU `no_split_stack` on a function.
    pub(crate) no_split_stack:        bool,
    /// GNU `no_sanitize` naming `AddressSanitizer` on a function.
    pub(crate) no_sanitize_address:   bool,
    /// GNU `no_sanitize` naming `ThreadSanitizer` on a function.
    pub(crate) no_sanitize_thread:    bool,
    /// GNU `no_sanitize` naming `UndefinedBehaviorSanitizer`'s checks, or
    /// `no_sanitize_undefined`, on a function: the checks it leaves out.
    pub(crate) no_sanitize_undefined: crate::target::sanitizers::UbChecks,
    /// x86 `target` on a function: the features its code may use, read over
    /// the command line's, after every declaration as its compiler merges
    /// them.
    /// GNU extension: GCC manual, "x86 Function Attributes", `target`.
    pub(crate) target:                Option<&'tu crate::target::FunctionTarget>,
    /// GNU `target_clones` on a function: the versions to make of its
    /// definition, in the attribute's order, one of them the default.
    /// GNU extension: GCC manual, "Common Function Attributes",
    /// `target_clones`.
    pub(crate) clones:                Option<&'tu [CloneVersion<'tu>]>,
    /// Clang's `target` multiversioning: the versions of a function its
    /// declarations' `target` texts make, each with a body of its own.
    /// Clang extension: Clang Attributes Reference, "target".
    pub(crate) versions:              Option<&'tu TargetVersions<'tu>>,
    /// x86 `interrupt`: an interrupt or exception handler.
    /// GNU extension: GCC manual, "x86 Function Attributes".
    pub(crate) interrupt:             bool,
    /// x86 `no_caller_saved_registers`: the function preserves every
    /// register it returns no value in.
    /// GNU extension: GCC manual, "x86 Function Attributes".
    pub(crate) no_caller_saved:       bool,
    /// GNU `naked`: the function has no prologue or epilogue.
    /// GNU extension: GCC manual, "x86 Function Attributes".
    pub(crate) naked:                 bool,
    /// Microsoft `selectany` on an external object: its definitions in
    /// different translation units are one, and the linker keeps any.
    pub(crate) select_any:            bool,
    /// GNU `common` (true) or `nocommon` (false) on an object: whether a
    /// tentative definition is a common symbol whatever `-f[no-]common`
    /// says. `common` on any declaration wins over `nocommon`, as in Clang.
    /// GNU extension: GCC manual, "Common Variable Attributes".
    pub(crate) common:                Option<bool>,
    /// Windows DLL storage after every declaration: `Export` when the
    /// entity's declarations export it, which applies to a definition this
    /// unit emits; `Import` when this unit's last reference named an
    /// imported declaration, which applies to an undefined symbol, as
    /// Clang's code generation fixes it.
    /// MSVC extension: Microsoft Learn, "dllexport, dllimport".
    pub(crate) dll:                   Option<DllStorage>,
    /// The COMDAT linkage of an external inline definition that the
    /// Microsoft ABI, or a MinGW `dllexport`, lets every unit repeat, as
    /// Clang's `basicGVALinkageForFunction` assigns it.
    /// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19.
    pub(crate) inline_odr:            Option<InlineOdr>,
}

impl EntityAttributes<'_> {
    /// How the machine enters and leaves the function. `naked` prevails over
    /// `no_caller_saved_registers`, and `interrupt` over that; GCC refuses
    /// `interrupt` with `naked`.
    pub(crate) const fn machine_entry(&self) -> MachineEntry {
        if self.naked {
            MachineEntry::Naked
        } else if self.interrupt {
            MachineEntry::Interrupt
        } else if self.no_caller_saved {
            MachineEntry::NoCallerSaved
        } else {
            MachineEntry::C
        }
    }
}

/// How the machine enters and leaves a function.
/// GNU extension: GCC manual, "x86 Function Attributes".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MachineEntry {
    C,
    Interrupt,
    NoCallerSaved,
    Naked,
}

/// How an entity crosses a Windows DLL boundary.
/// MSVC extension: Microsoft Learn, "dllexport, dllimport".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DllStorage {
    Import,
    Export,
}

/// The linkage of a repeatable inline definition: a `Discardable` one is
/// emitted only by units that reach it (LLVM `linkonce_odr`); a `Strong`
/// one, which an explicit Microsoft `extern` or `dllexport` requests, by
/// every unit that defines it (LLVM `weak_odr`).
/// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InlineOdr {
    Discardable,
    Strong,
}

/// Diagnostic attached to an emitted direct call of a function.
/// GNU extension: GCC Common Function Attributes, error and warning.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FunctionCallDiagnostic {
    pub(crate) message: StringCacheId,
    pub(crate) text:    StringCacheId,
    pub(crate) source:  SourceVectors,
    pub(crate) warning: bool,
}

/// A function's inline-control request. `Never` wins over `Always` when
/// declarations write both.
/// GNU extension: GCC manual, "Common Function Attributes", noinline,
/// noipa, `always_inline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Inlining {
    #[default]
    Default,
    Never,
    Always,
}

/// ELF symbol visibility; COFF targets ignore it as Clang does.
/// GNU extension: GCC manual, "Common Function Attributes", visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Visibility {
    Default,
    Hidden,
    Protected,
}

/// A declaration that GNU `alias("target")` makes another name for the
/// definition `target`. Chains of aliases are resolved to the final
/// definition.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AliasFacts {
    pub(crate) binding: usize,
    pub(crate) target:  usize,
    pub(crate) source:  SourceVectors,
    /// The target is a resolver that chooses the definition at load time.
    pub(crate) ifunc:   bool,
}

/// A `weakref` declaration on `binding`, naming the symbol `name`, and the
/// binding of that symbol when this unit declares it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WeakrefFacts {
    pub(crate) binding: usize,
    pub(crate) name:    StringCacheId,
    pub(crate) target:  Option<usize>,
}

/// A function to run before (`Constructor`) or after (`Destructor`) the
/// program's entry, with GCC's default priority 65535 when none is written.
#[derive(Debug, Clone, Copy)]
pub(crate) struct InitFunctionFacts {
    pub(crate) kind:     InitFunctionKind,
    pub(crate) priority: u16,
    /// The function definition's binding.
    pub(crate) binding:  usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InitFunctionKind {
    Constructor,
    Destructor,
}

/// An attribute that semantic analysis accepted but whose meaning bcc's
/// code generation does not implement. Dropping it would change behavior,
/// so lowering refuses the translation unit at `source`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AttributeRefusal {
    pub(crate) capability: UnsupportedAttribute,
    pub(crate) source:     SourceVectors,
    /// The function definition whose body wrote it, or None outside any
    /// body. Lowering reports a refusal only when the module emits its
    /// owner, so an unreachable body refuses nothing.
    pub(crate) owner:      Option<usize>,
}

/// The unsupported attribute meanings, each named in lowering diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnsupportedAttribute {
    /// A calling convention other than the target's default C convention.
    CallingConvention,
    /// GNU/MSVC `naked`: a body without prologue or epilogue.
    Naked,
    /// Clang `cpu_dispatch`/`cpu_specific`/`target_version` multiversioning,
    /// and Clang's versions of a function by its `target` attributes.
    Multiversioning,
    /// A constructor or destructor function that takes parameters.
    InitFunctionParameters,
    /// A section name that cannot be carried to the object file.
    SectionName,
    /// An alias whose thread storage duration differs from its target's.
    AliasThreadLocal,
    /// Clang `address_space`: on x86-64, address spaces 256-258 address
    /// memory through the `gs`, `fs` and `ss` segments.
    AddressSpace,
    /// Clang's Swift parameter attributes, such as `swift_async_context`,
    /// which passes its parameter in `r14` under the ordinary C convention.
    SwiftParameter,
    /// Clang `internal_linkage`: an external declaration given internal
    /// linkage.
    InternalLinkage,
    /// x86 `target` turning off x87, MMX, FXSR, SSE or SSE2, or asking for
    /// general registers only: code bcc writes for every function needs them.
    TargetBaseline,
    /// GCC's x86 `target("fpmath=387")`, `sse+387` or `both`: floating
    /// arithmetic in x87 registers, whose excess precision bcc's SSE code
    /// would not give.
    TargetX87Math,
    /// GCC's x86 `target("no-evex512")`: AVX-512 without its 512-bit
    /// vectors, which bcc does not compile (`docs/design/avx512.md`).
    TargetNoEvex512,
    /// GNU `mode` on an enumeration with a C23 fixed underlying type, which
    /// Clang gives the mode's width and GCC ignores.
    FixedEnumMode,
    /// `#pragma weak NAME = TARGET` where Clang makes a symbol `NAME` beside
    /// another entity of the name: one declared before with another kind,
    /// type or linkage, or with a definition it does not emit (and GCC's
    /// `static` `NAME` declared after the pragma), or GCC's alias of a GNU
    /// `ifunc`, which names the resolver's code as a function.
    WeakPragmaAlias,
    /// `#pragma weak NAME = TARGET` and a declaration of `NAME` with an
    /// assembler label that the alias does not take: Clang's anywhere, GCC's
    /// at block scope or after the pragma. The
    /// compiler names the alias by the pragma and the declaration by its
    /// label.
    WeakPragmaAliasLabel,
    /// GCC's `strub("at-calls")` (and `strub` without an argument) on a
    /// function or a function type: GCC passes such a function a hidden
    /// watermark pointer and brackets its body with `__strub_enter` and
    /// `__strub_leave`, which a call bcc makes would not.
    StrubAtCalls,
    /// GCC's `copy` carrying an attribute whose effect bcc applies only
    /// where it is written (a calling convention, a representation, a
    /// record's layout or byte order), or naming what bcc does not resolve.
    CopiedAttribute,
}

impl UnsupportedAttribute {
    /// The construct as a lowering diagnostic names it.
    pub(crate) const fn description(self) -> &'static str {
        match self {
            | Self::CallingConvention => "calling conventions",
            | Self::Naked => "naked functions",
            | Self::Multiversioning =>
                "function multiversioning bcc does not implement (`target_clones` lists that \
                 differ between declarations, a `#pragma clang attribute` region's `target` on a \
                 redeclaration, an alias of a multiversioned function whose plain symbol the unit \
                 does not define, `cpu_dispatch`, `cpu_specific`, `target_version`)",
            | Self::InitFunctionParameters => "constructors and destructors with parameters",
            | Self::SectionName => "this section name",
            | Self::AliasThreadLocal => "aliases between thread-local and other objects",
            | Self::AddressSpace => "the `address_space` attribute",
            | Self::SwiftParameter => "Swift parameter attributes such as `swift_async_context`",
            | Self::InternalLinkage => "the `internal_linkage` attribute",
            | Self::TargetBaseline =>
                "a `target` attribute that turns off x87, MMX, FXSR, SSE or SSE2, or asks for \
                 general registers only",
            | Self::FixedEnumMode =>
                "the `mode` attribute on an enumeration with a fixed underlying type",
            | Self::WeakPragmaAlias =>
                "`#pragma weak NAME = TARGET` where the compiler makes a second symbol of NAME \
                 (NAME declared with another kind, type or linkage, or with a definition that is \
                 not emitted) or, under GCC, an alias of an indirect function",
            | Self::WeakPragmaAliasLabel =>
                "`#pragma weak NAME = TARGET` with a declaration of NAME whose assembler label the \
                 compiler keeps apart from the alias",
            | Self::TargetX87Math =>
                "a `target` attribute whose `fpmath=` asks for x87 floating-point arithmetic, with \
                 its excess precision",
            | Self::CopiedAttribute =>
                "the `copy` attribute carrying an attribute whose effect bcc applies only where it \
                 is written (a calling convention, a representation, a record's layout or byte \
                 order), or naming what bcc does not resolve",
            | Self::StrubAtCalls =>
                "the `strub` attribute's \"at-calls\" mode, which passes the function a hidden \
                 stack-scrubbing watermark",
            | Self::TargetNoEvex512 =>
                "a `target` attribute that keeps AVX-512 but turns off its 512-bit vectors \
                 (`no-evex512`)",
        }
    }
}

/// Effective convention of a written request, including an ignored x86
/// convention. Canonical C type identity is unchanged by ignored requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallingConvention {
    SystemV,
    Microsoft,
    Unsupported,
}

/// A checked convention occurrence, including abstract callable types.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Convention occurrences remain available for later ABI support."
    )
)]
pub(crate) struct ConventionFacts {
    pub(crate) convention: CallingConvention,
    pub(crate) source:     SourceVectors,
    pub(crate) owner:      Option<usize>,
}
