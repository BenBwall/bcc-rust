//! What bcc does with each attribute name. Every name bundled Clang knows
//! for C on the selected x86-64 target has a rule, under exactly the
//! spellings Clang accepts (`spellings.rs`): `[[gnu::weak]]` is `weak`, but
//! `[[clang::weak]]` is unknown, as GNU `dllimport` is outside Windows.
//! Non-Windows `__declspec(dllimport)` and `__declspec(dllexport)` are
//! recognized but ignored with a warning, as Clang does. Other
//! names are unknown and warned about, as Clang's `-Wunknown-attributes`
//! does. GCC's own attributes, which Clang knows for no target (`noipa`,
//! `access`, `optimize`, ...), keep their GNU and `gnu::` spellings under
//! GCC's identity only; under Clang's they are unknown and mean nothing, as
//! in Clang, but `no_callee_saved_registers`, which a correct call needs,
//! is still refused by name when code is generated
//! (`Analyzer::unknown_to_clang`). A rule says whether the attribute's meaning
//! is implemented, has no code-generation meaning to honor, is dropped with a
//! warning because dropping it cannot change a program's behavior, or is
//! refused because dropping it would. `__has_attribute` answers from the
//! same table, so it matches Clang even for attributes bcc refuses. Under
//! GCC's identity it answers as GCC 14.2 does (`gcc.rs`), but only for the
//! attributes whose meaning bcc implements or has nothing to honor: a
//! program that tests for an attribute bcc refuses or drops is told it is
//! missing.
//! `language-standards.md` ("Attribute status") documents the same table.
//! GNU extension: GCC manual, "Attribute Syntax" and the attribute pages.
//! <https://gcc.gnu.org/onlinedocs/gcc/Attribute-Syntax.html>
//! Clang extension: Clang Attributes Reference.
//! <https://clang.llvm.org/docs/AttributeReference.html>
//! C23: §6.7.13.2p1-3, pp. 142-143; PDF pp. 155-156 (standard attributes
//! and implementation-defined vendor prefixes).

mod conventions;
mod copy;
mod copy_types;
mod gcc;
mod spellings;
mod type_attributes;

use conventions::Spelling;
use spellings::Spellings;

use super::super::UnsupportedAttribute;
use crate::{
    configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    },
    target::Target,
    translation_phases::parsing::AttributeSyntax,
};

/// The treatment of one attribute name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum Rule {
    /// Layout and type attributes: semantic type construction owns them.
    Representation,
    /// GNU `aligned`: a representation attribute, and the code alignment of
    /// a function.
    Aligned,
    /// GNU `transparent_union`: type construction makes a qualifying union
    /// transparent (`transparent.rs`), or warns that it ignores the
    /// attribute.
    TransparentUnion,
    Cleanup,
    Constructor,
    Destructor,
    Alias,
    Weak,
    Section,
    Used,
    Visibility,
    /// Microsoft `selectany`: a data definition that may be repeated in
    /// several translation units, of which the linker keeps one.
    SelectAny,
    /// GNU `common` (true) and `nocommon` (false): whether an object's
    /// tentative definition is a common symbol.
    Common(bool),
    /// Windows `dllimport`: the entity is defined in another image and
    /// reached through its import address table entry.
    DllImport,
    /// Windows `dllexport`: the image's export table lists the definition.
    DllExport,
    /// GNU `noinline` and `noipa`: the inliner never expands the function.
    NoInline,
    /// GNU `weakref`: another name, weak unless this unit declares the target.
    Weakref,
    /// GNU `ifunc`: the function a resolver chooses when the program loads.
    Ifunc,
    /// GNU `no_stack_protector`: no stack protector, whatever the options ask.
    NoStackProtector,
    /// GNU `no_split_stack`: no stack-limit check under `-fsplit-stack`.
    NoSplitStack,
    /// GCC `stack_protect`: a guard under `-fstack-protector` and its
    /// relatives whatever the function's objects. Clang does not know it.
    StackProtect,
    /// GNU `no_instrument_function`: `-pg` and `-finstrument-functions`
    /// leave the function alone.
    NoInstrument,
    /// GNU `no_sanitize` and its `_address`, `_thread` and `_undefined`
    /// spellings: a function a sanitizer leaves alone.
    NoSanitize,
    /// GNU `returns_nonnull`: the function never returns a null pointer.
    ReturnsNonnull,
    /// GNU `always_inline`: the inliner expands every direct call it can,
    /// and a GNU inline body is kept as a private definition.
    AlwaysInline,
    /// x86 `interrupt`, on the targets whose entry bcc models: an interrupt
    /// or exception handler (`machine_entry.rs`).
    Interrupt,
    /// x86 `no_caller_saved_registers`, on the same targets.
    NoCallerSaved,
    /// GNU `naked`, on the same targets and under GCC's identity; Clang's
    /// stays refused.
    Naked,
    /// GNU `returns_twice`: an entity fact that lowering projects onto the
    /// IR function, as the external-symbol contract does for `setjmp`.
    ReturnsTwice,
    /// GNU `nothrow`: an entity fact that gives the function's calls no
    /// unwind edge under `-fexceptions`.
    Nothrow,
    Nonnull,
    /// GNU `format`: the format a call's arguments follow, which
    /// `format.rs` checks.
    Format,
    /// GNU `format_arg`: the result is the format string an argument is.
    FormatArg,
    /// GNU `alloc_size`: the size of the object a call returns, from its
    /// arguments, which the object-size queries read (`alloc_size.rs`).
    AllocSize,
    /// GNU error/warning: diagnose emitted direct calls.
    CallDiagnostic,
    /// A calling convention, checked against the target's default.
    Convention(Convention),
    /// Implemented elsewhere or without a code-generation meaning that bcc
    /// must honor: hints, diagnostics and optimization promises.
    Accepted,
    /// Bcc drops its code-generation effect; dropping it cannot change the
    /// behavior of a program linked into one executable, so this is a
    /// warning, as Clang's `-Wignored-attributes`.
    Ignored,
    /// Dropping its meaning could change behavior: lowering refuses it.
    Unsupported(UnsupportedAttribute),
    /// x86 `target`: the features a function's code may use
    /// (`function_target.rs`).
    Target,
    /// GNU `target_clones`: versions of a function for several sets of
    /// features, chosen when the program loads (`target_clones.rs`).
    TargetClones,
    /// GCC `optimize`: the options its function is compiled with, of which
    /// bcc honors those that only change how fast or small code is by
    /// leaving them alone and refuses the rest (`configuration::optimize`).
    Optimize,
    /// GCC's `copy`: the named declaration's attributes, those GCC copies
    /// (`attributes/copy.rs`).
    Copy,
    /// `ms_struct` or `gcc_struct`: the record's own bit-field layout,
    /// which record completion takes over the target's.
    RecordLayout,
}

/// Calling-convention attributes. `Default` names the C convention x86-64
/// already uses (bundled Clang ignores `cdecl` and `regparm` there);
/// `X86` names a 32-bit convention that Clang ignores on x86-64 with a
/// warning outside Windows; `Microsoft` and `SystemV` select an x86-64
/// convention explicitly; `Other` is never the C default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum Convention {
    Default,
    X86,
    /// `pascal`, which Clang ignores with a warning on every x86-64 target.
    Pascal,
    Microsoft,
    SystemV,
    Other,
}

/// Whether Clang 23 itself parses the standard-syntax attribute
/// `namespace::name` as one it knows: a C23 standard attribute Clang
/// implements (not `unsequenced` or `reproducible`), or a `gnu::` or
/// `clang::` spelling Clang lists for some target, since Clang reports a
/// target's attribute out of place on any target. Under GCC's identity
/// bcc's catalog also knows GCC's own attributes (`rule`), which Clang,
/// and so Clang's identity, ignores as unknown ([`clang_knows`] asks about
/// a name in any spelling).
pub(in crate::translation_phases::semantic_analysis) fn clang_knows_spelling(
    namespace: Option<&str>,
    name: &str,
) -> bool {
    let spelled = |spelling| spellings::clang_anywhere(name).is_some_and(|s| s.contains(spelling));
    match namespace {
        | None => standard(name).is_some() && !matches!(name, "unsequenced" | "reproducible"),
        | Some("gnu") => spelled(Spellings::GNU_SCOPE),
        | Some("clang") => spelled(Spellings::CLANG_SCOPE),
        | Some(_) => false,
    }
}

/// Whether Clang takes the attribute `name` for a type where a standard
/// list appertains to one (`after_specifier` after a declaration specifier,
/// else after a `*`, an array or a function declarator), from the list
/// generated from the pinned Clang (`type_attributes.rs`). Clang rejects or
/// ignores any other there (`type_position_verdict`).
pub(in crate::translation_phases::semantic_analysis) fn clang_type_attribute(
    name: &str,
    after_specifier: bool,
) -> bool {
    type_attributes::clang_type_attribute(name, after_specifier)
}

/// What Clang 23 does with a calling convention it knows but the target
/// does not support (`unsupported_convention`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum UnsupportedConvention {
    /// "'name' calling convention is not supported for this target", a
    /// `-Wignored-attributes` warning. Whether Clang then applies the
    /// convention anyway is the measured table's to say
    /// (`applied_convention`): it does `device_kernel` on x86-64.
    Warning,
    /// The same words as an error (`swiftasynccall` on WebAssembly).
    Error,
    /// "'regparm' is not valid on this platform", an error.
    InvalidPlatform,
}

/// Whether Clang 23 warns that it does not support the calling convention
/// `name` on `target` (which says nothing of whether it applies it:
/// `applied_convention` does),
/// measured with the pinned Clang on every bcc target: x86-64 supports
/// neither another architecture's conventions (`aarch64_*`, `pcs`,
/// `riscv_*`, `m68k_rtd`) nor `pascal`, and outside Windows not the 32-bit
/// ones (`stdcall`, `fastcall`, `thiscall`); WebAssembly supports only the
/// C convention, `cdecl` and `swiftcall`. `None` when Clang supports it, or
/// `name` is no calling convention.
/// Clang: `Sema::CheckCallingConvAttr` in `clang/lib/Sema/SemaDeclAttr.cpp`
/// and `TargetInfo::checkCallingConvention`.
pub(in crate::translation_phases::semantic_analysis) fn unsupported_convention(
    name: &str,
    target: Target,
) -> Option<UnsupportedConvention> {
    let elsewhere = matches!(
        name,
        "pascal"
            | "device_kernel"
            | "pcs"
            | "m68k_rtd"
            | "aarch64_vector_pcs"
            | "aarch64_sve_pcs"
            | "riscv_vector_cc"
            | "riscv_vls_cc"
    );
    let x86_32 = matches!(name, "stdcall" | "fastcall" | "thiscall");
    if target.is_wasm() {
        return match name {
            | "regparm" => Some(UnsupportedConvention::InvalidPlatform),
            | "swiftasynccall" => Some(UnsupportedConvention::Error),
            | "vectorcall" | "ms_abi" | "preserve_most" | "preserve_all" | "preserve_none"
            | "regcall" | "intel_ocl_bicc" => Some(UnsupportedConvention::Warning),
            | _ => (elsewhere || x86_32).then_some(UnsupportedConvention::Warning),
        };
    }
    let windows = matches!(target, Target::WindowsGnu | Target::WindowsMsvc);
    (elsewhere || x86_32 && !windows).then_some(UnsupportedConvention::Warning)
}

/// Whether the compiler bcc's identity follows (`gcc` for GCC 14, else
/// Clang 23) applies the calling convention `name`, written in `syntax`
/// and `namespace`, on `target`, from the code each emits
/// (`conventions.rs`); `None` when unmeasured.
pub(in crate::translation_phases::semantic_analysis) fn applied_convention(
    syntax: AttributeSyntax,
    namespace: Option<&str>,
    name: &str,
    target: Target,
    gcc: bool,
) -> Option<bool> {
    conventions::applied(name, convention_spelling(syntax, namespace)?, target, gcc)
}

/// The kinds of declaration GCC's `copy` is measured on (`copy.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum CopyKind {
    Function,
    Variable,
    /// A structure or union member naming a variable.
    Member,
}

/// Whether GCC 14's `copy` on a declaration of `kind` carries the attribute
/// `name` from the declaration it names (`copy.rs`).
pub(in crate::translation_phases::semantic_analysis) fn gcc_copies(
    kind: CopyKind,
    name: &str,
) -> bool {
    let names = match kind {
        | CopyKind::Function => copy::FUNCTION,
        | CopyKind::Variable => copy::VARIABLE,
        | CopyKind::Member => copy::MEMBER,
    };
    names.contains(&name)
}

/// What an attribute in the type of what `copy` names is written on: a
/// structure, union or enumeration, a typedef, or anything else (a pointer,
/// an array or a function type, a type position).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum MarkCarrier {
    Tag(MarkTag),
    Typedef,
    Other,
}

/// The kind of tag a [`MarkCarrier::Tag`] is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum MarkTag {
    Struct,
    Union,
    Enum,
}

/// Where in the type of what `copy` names a type is: the type itself (a
/// pointer variable's own pointer type is `PointerSelf`), the type it
/// points to, an array's element (and deeper), what a pointer to a pointer,
/// an array or a function reaches, a function's result or a parameter's
/// type (and deeper). Every type in a type has one. `Specifier` is the
/// typedef the declaration's specifiers name, whose own attributes GCC
/// gives a function it declares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum TypeLevel {
    Direct,
    PointerSelf,
    Specifier,
    Pointee,
    Element,
    Pointee2,
    PointeeElement,
    PointeeResult,
    PointeeParameter,
    Result,
    Parameter,
}

/// What a `copy` names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum CopySource {
    Object,
    Function,
}

/// Whether GCC 14's `copy` naming a `source` reads the attributes of the
/// types at `level` of its type, as the effect list measured it
/// (`copy_types.rs`); `None` where it was not measured.
pub(in crate::translation_phases::semantic_analysis) fn gcc_copy_reads(
    source: CopySource,
    level: TypeLevel,
) -> Option<bool> {
    copy_types::LEVELS
        .iter()
        .find(|&&(kind, at, _)| kind == source && at == level)
        .map(|&(_, _, reads)| reads)
}

/// What a `copy` is written on, for the attributes of its source's type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum CopyDestination {
    Function,
    Variable,
    Member,
    BitField,
    Typedef,
    /// A type position: after a `*`, a specifier or a declarator, a type
    /// name, a structure, union or enumeration specifier, an anonymous
    /// member.
    Type,
}

/// Whether an attribute `name` in a GNU list after the `*` of a function's
/// result reaches the function, as it does written leading its declaration
/// (`copy_types.rs`, measured by the `pointer.` cases); false where it
/// stays on the pointer type or was not measured.
pub(in crate::translation_phases::semantic_analysis) fn gcc_result_pointer_reaches(
    name: &str,
) -> bool {
    copy_types::RESULT_POINTER
        .iter()
        .any(|&(measured, reaches)| measured == name && reaches)
}

/// Whether GCC 14's `copy` from a variable whose type carries the attribute
/// `name` on `carrier` at `level`, onto `destination`, is a class the effect
/// list measured (`copy_types.rs`, generated by
/// `scripts/gcc_copy_effects.py`): bcc refuses every other it reads.
pub(in crate::translation_phases::semantic_analysis) fn gcc_copy_type_measured(
    name: &str,
    carrier: MarkCarrier,
    level: TypeLevel,
    destination: CopyDestination,
) -> bool {
    copy_types::MEASURED
        .iter()
        .any(|&(measured, on, at, onto)| {
            measured == name && on == carrier && at == level && onto == destination
        })
}

/// Whether GCC 14's `copy` on a declaration of `kind` ignores the attribute
/// `name` of the declaration it names with a warning or an error, or GCC
/// could not be asked about it (`copy.rs`): bcc refuses such a copy.
pub(in crate::translation_phases::semantic_analysis) fn gcc_copy_unmatched(
    kind: CopyKind,
    name: &str,
) -> bool {
    let ignored = match kind {
        | CopyKind::Function => copy::FUNCTION_IGNORED,
        | CopyKind::Variable => copy::VARIABLE_IGNORED,
        | CopyKind::Member => copy::MEMBER_IGNORED,
    };
    ignored.contains(&name) || copy::UNMEASURED.contains(&name)
}

/// Whether Clang 23 applies the convention `name` written as a Microsoft
/// keyword (`__regcall`) on `target`, from its code (`conventions.rs`).
pub(in crate::translation_phases::semantic_analysis) fn keyword_applied(
    name: &str,
    target: Target,
) -> bool {
    conventions::applied(name, Spelling::Keyword, target, false) == Some(true)
}

/// Whether the convention `name`, written in `syntax` and `namespace` (a
/// Microsoft keyword for `None`), makes a function type distinct from the
/// plain one for the compiler of bcc's identity (`gcc` for GCC 14) on
/// `target` (`conventions::distinct`).
pub(in crate::translation_phases::semantic_analysis) fn convention_in_type(
    syntax: Option<AttributeSyntax>,
    namespace: Option<&str>,
    name: &str,
    target: Target,
    gcc: bool,
) -> bool {
    let spelling = match syntax {
        | None => Some(Spelling::Keyword),
        | Some(syntax) => convention_spelling(syntax, namespace),
    };
    spelling.is_some_and(|spelling| conventions::distinct(name, spelling, target, gcc))
}

/// Whether GCC 14 applies the convention `name` written in `syntax` and
/// `namespace` on a target it was measured on (`conventions::gcc_applies`).
pub(in crate::translation_phases::semantic_analysis) fn gcc_applies_convention(
    syntax: AttributeSyntax,
    namespace: Option<&str>,
    name: &str,
) -> bool {
    convention_spelling(syntax, namespace)
        .is_some_and(|spelling| conventions::gcc_applies(name, spelling))
}

/// The measured table's spelling of a convention written in `syntax` and
/// `namespace`; `None` for a namespace neither compiler gives one.
fn convention_spelling(syntax: AttributeSyntax, namespace: Option<&str>) -> Option<Spelling> {
    match (syntax, namespace) {
        | (AttributeSyntax::Standard, Some("gnu")) => Some(Spelling::GnuScope),
        | (AttributeSyntax::Standard, Some("clang")) => Some(Spelling::ClangScope),
        | (AttributeSyntax::Standard, _) => None,
        | _ => Some(Spelling::Gnu),
    }
}

/// Whether Clang knows `name` in `syntax` and `namespace` for some target.
pub(in crate::translation_phases::semantic_analysis) fn clang_knows_written(
    syntax: AttributeSyntax,
    namespace: Option<&str>,
    name: &str,
) -> bool {
    match syntax {
        | AttributeSyntax::Gnu => spellings::clang_anywhere(name)
            .is_some_and(|spellings| spellings.contains(Spellings::GNU)),
        | AttributeSyntax::Standard => clang_knows_spelling(namespace, name),
        | AttributeSyntax::Msvc => false,
    }
}

/// What Clang makes of an attribute of a standard list in a type position
/// that it takes for no type (`type_position_verdict`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum TypePositionVerdict {
    /// An attribute bcc knows and Clang does not: Clang's unknown-attribute
    /// warning.
    Unknown,
    /// A `gnu::` attribute after a declarator: ignored with
    /// `-Wignored-attributes`, as GCC takes it there.
    Ignored,
    /// Any other attribute Clang knows: "cannot be applied to types".
    Misplaced,
}

/// Clang's verdict on `namespace::name` in a standard list in a type
/// position (`after_specifier` after a declaration specifier, else after a
/// `*`, an array or a function declarator), or `None` when the attribute
/// means something there: a type attribute Clang takes, or a name bcc does
/// not know, which the name pass reports as unknown. Clang reports an
/// attribute it knows for any target out of place on every target.
/// Clang: `processTypeAttrs` in `clang/lib/Sema/SemaType.cpp`.
pub(in crate::translation_phases::semantic_analysis) fn type_position_verdict(
    namespace: Option<&str>,
    name: &str,
    after_specifier: bool,
    configuration: CompilerConfiguration,
) -> Option<TypePositionVerdict> {
    let known = rule(AttributeSyntax::Standard, namespace, name, configuration).is_some();
    let clang_knows = clang_knows_spelling(namespace, name);
    if clang_type_attribute(name, after_specifier) && (known || clang_knows) {
        return None;
    }
    if !after_specifier && namespace == Some("gnu") {
        Some(TypePositionVerdict::Ignored)
    } else if clang_knows {
        Some(TypePositionVerdict::Misplaced)
    } else if known {
        Some(TypePositionVerdict::Unknown)
    } else {
        None
    }
}

/// The rule for `name` in `namespace` on `target`, or `None` when the
/// name is unknown in that spelling.
pub(in crate::translation_phases::semantic_analysis) fn rule(
    syntax: AttributeSyntax,
    namespace: Option<&str>,
    name: &str,
    configuration: CompilerConfiguration,
) -> Option<Rule> {
    let target = configuration.target();
    if without_tail_calls(name, configuration) {
        return None;
    }
    // GCC 14 knows no attribute in the `clang::` namespace, and no
    // `musttail` (GCC 15 added it): under its identity those standard
    // spellings are unknown, which GCC 14 warns of, and mean nothing (no tail
    // call, no fall-through).
    if configuration.compiler_identity() == CompilerIdentity::Gcc
        && syntax == AttributeSyntax::Standard
        && (namespace == Some("clang") || name.trim_matches('_') == "musttail")
    {
        return None;
    }
    // Clang knows none of GCC's own attributes (`noipa`, `access`,
    // `optimize`, …): under its identity a GNU or `gnu::` name Clang knows
    // for no target bcc supports is unknown, which Clang warns of, and means
    // nothing (`Sema::DiagnoseUnknownAttribute`).
    if configuration.compiler_identity() == CompilerIdentity::Clang
        && matches!(
            (syntax, namespace),
            (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
        )
        && !spellings::listed(name)
    {
        return None;
    }
    // A calling convention GCC 14 does not know on the target (`pcs`,
    // `aarch64_*`, `riscv_*` on x86-64, which no compiler applies there):
    // under GCC's identity it is unknown, as GCC warns of it ("attribute
    // directive ignored"), and the function keeps the target's convention.
    // On x86-64 Linux, where GCC 14 was measured, so are the conventions
    // only Clang knows (`vectorcall`, `preserve_most`, `swiftcall`); on a
    // target GCC was not measured on they stay refused by name where code
    // is generated, as before.
    if configuration.compiler_identity() == CompilerIdentity::Gcc
        && matches!(
            (syntax, namespace),
            (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
        )
        && (unsupported_convention(name, target).is_some()
            || matches!(target, Target::LinuxGnu | Target::LinuxMusl)
                && matches!(
                    clang_rule(AttributeSyntax::Gnu, None, name, target),
                    Some(Rule::Convention(_))
                ))
        && gcc::gcc(
            name,
            matches!(target, Target::WindowsGnu | Target::WindowsMsvc),
        )
        .is_none()
    {
        return None;
    }
    let gnu_rule = clang_rule(syntax, namespace, name, target);
    // GCC gives every attribute of its own both the GNU and the `gnu::`
    // spelling, which Clang does for some names only (`unavailable`): under
    // GCC's identity a `gnu::` name GCC knows takes its GNU spelling's rule.
    if gnu_rule.is_none()
        && configuration.compiler_identity() == CompilerIdentity::Gcc
        && syntax == AttributeSyntax::Standard
        && namespace == Some("gnu")
        && gcc::gcc(
            name,
            matches!(target, Target::WindowsGnu | Target::WindowsMsvc),
        )
        .is_some_and(|(_, scoped, _)| scoped)
    {
        return clang_rule(AttributeSyntax::Gnu, None, name, target);
    }
    gnu_rule
}

/// Whether Clang knows an attribute named `name` for `target`, in any
/// spelling: one it does not, it ignores with its warning.
pub(in crate::translation_phases::semantic_analysis) fn clang_knows(
    name: &str,
    target: Target,
) -> bool {
    spellings::clang(name, target).is_some()
}

/// [`rule`] in the spellings bundled Clang knows for `target`.
fn clang_rule(
    syntax: AttributeSyntax,
    namespace: Option<&str>,
    name: &str,
    target: Target,
) -> Option<Rule> {
    let clang = spellings::clang(name, target);
    // Handlers and naked bodies are modeled on the System V targets alone.
    let linux = matches!(target, Target::LinuxGnu | Target::LinuxMusl);
    let meaning = gnu(name).map(|rule| match rule {
        | Rule::Interrupt | Rule::NoCallerSaved if !linux => Rule::Convention(Convention::Other),
        | Rule::Naked if !linux => Rule::Unsupported(UnsupportedAttribute::Naked),
        // WebAssembly's `target` names its own features, which bcc drops.
        | Rule::Target if target.is_wasm() => Rule::Ignored,
        // Versions are made where both compilers dispatch through a GNU
        // indirect function bcc's back ends carry; elsewhere the default
        // version runs, a correct translation, with the warning.
        | Rule::TargetClones if target != Target::LinuxGnu => Rule::Ignored,
        | rule => rule,
    });
    // A name Clang lists in this spelling takes bcc's rule for it, or has
    // nothing to honor. A GCC attribute Clang lacks keeps GCC's spellings
    // (under GCC's identity only: `rule` leaves it unknown under Clang's),
    // unless Clang knows the name for another target only.
    let known = |spelling: Spellings| match clang {
        | Some(spellings) if spellings.contains(spelling) =>
            Some(meaning.unwrap_or(Rule::Accepted)),
        | None if (spelling == Spellings::GNU || spelling == Spellings::GNU_SCOPE)
            && !spellings::listed(name) =>
            meaning,
        // MinGW-w64's `__declspec` macro writes `thread` in the GNU
        // spelling, which bcc keeps as thread storage duration.
        | Some(_) if spelling == Spellings::GNU && name == "thread" => meaning,
        | _ => None,
    };
    match (syntax, namespace) {
        | (AttributeSyntax::Standard, None) => standard(name),
        | (AttributeSyntax::Msvc, None)
            if matches!(name, "dllimport" | "dllexport")
                && !matches!(target, Target::WindowsGnu | Target::WindowsMsvc) =>
            Some(Rule::Ignored),
        | (AttributeSyntax::Msvc, None) => declspec(name).or_else(|| known(Spellings::DECLSPEC)),
        | (AttributeSyntax::Gnu, None) => known(Spellings::GNU),
        | (AttributeSyntax::Standard, Some("gnu")) => known(Spellings::GNU_SCOPE),
        | (AttributeSyntax::Standard, Some("clang")) => known(Spellings::CLANG_SCOPE),
        | _ => None,
    }
}

/// Clang's `__has_attribute(name)` (no namespace) or
/// `__has_c_attribute(namespace::name)` answer for a vendor attribute on
/// `target`: nonzero exactly when Clang recognizes that spelling, whether
/// or not bcc implements its meaning. Refused and dropped attributes stay
/// diagnosed where they are written.
/// Clang extension: Clang Language Extensions, "`__has_attribute`".
/// <https://clang.llvm.org/docs/LanguageExtensions.html#has-attribute>
pub(crate) fn clang_attribute_version(
    namespace: Option<&str>,
    name: &str,
    configuration: CompilerConfiguration,
) -> u64 {
    if without_tail_calls(name, configuration) {
        return 0;
    }
    let target = configuration.target();
    let spelling = match namespace {
        | None => Spellings::GNU,
        | Some("gnu") => Spellings::GNU_SCOPE,
        | Some("clang") => Spellings::CLANG_SCOPE,
        | Some(_) => return 0,
    };
    match spellings::clang(name, target) {
        | Some(spellings) if spellings.contains(spelling) =>
            if name == "external_source_symbol" {
                20_230_206
            } else {
                1
            },
        | _ => 0,
    }
}

/// Whether `name` is `musttail` on a WebAssembly target without
/// `-mtail-call`, where Clang does not know the attribute: it warns that it
/// ignores it, `__has_attribute` answers 0, and the call is an ordinary
/// one (`TargetMustTailSupported`, which needs the tail-call feature).
fn without_tail_calls(name: &str, configuration: CompilerConfiguration) -> bool {
    configuration.target().is_wasm()
        && !configuration.code_options().wasm_tail_call
        && name.trim_matches('_') == "musttail"
}

/// GCC 14.2's answer to `__has_attribute(name)`, `__has_cpp_attribute`
/// (the same) or, with `c_attribute`, `__has_c_attribute`, each with an
/// optional `namespace`, for an attribute bcc implements on `target`, and 0
/// for one bcc refuses, drops with a warning, or does not know, whatever
/// GCC answers (`language-standards.md`, "Attribute status").
/// GNU extension: GCC preprocessor manual, "`__has_attribute`".
/// <https://gcc.gnu.org/onlinedocs/cpp/_005f_005fhas_005fattribute.html>
/// C23: §6.10.1 paragraph 12, p. 165; PDF p. 178.
pub(crate) fn gcc_attribute_version(
    namespace: Option<&str>,
    name: &str,
    c_attribute: bool,
    configuration: CompilerConfiguration,
) -> u64 {
    let target = configuration.target();
    let windows = matches!(target, Target::WindowsGnu | Target::WindowsMsvc);
    let Some((version, scoped, standard_version)) = gcc::gcc(name, windows) else {
        return 0;
    };
    // The answer and the rule of the spelling the query names.
    let (answer, rule) = match namespace {
        | None if c_attribute => (
            standard_version,
            standard(name.strip_prefix('_').unwrap_or(name)),
        ),
        | None => (
            version,
            rule(AttributeSyntax::Gnu, None, name, configuration)
                .or_else(|| standard(name.strip_prefix('_').unwrap_or(name))),
        ),
        | Some("gnu") if scoped => (
            1,
            rule(AttributeSyntax::Standard, Some("gnu"), name, configuration),
        ),
        | Some(_) => return 0,
    };
    if answer != 0 && gcc_implemented(name, rule, windows) {
        answer
    } else {
        0
    }
}

/// Whether bcc gives the GCC attribute `name`, whose rule in the queried
/// spelling is `rule`, its meaning under GCC's identity, or it has none to
/// honor: not refused, not dropped with a warning, not a calling
/// convention of another target, and not one of [`gcc::UNIMPLEMENTED`],
/// which bcc accepts without the effect GCC gives them. An x86 convention
/// x86-64 ignores, bcc ignores with GCC's warning.
fn gcc_implemented(name: &str, rule: Option<Rule>, windows: bool) -> bool {
    if gcc::UNIMPLEMENTED.iter().any(|(entry, _)| *entry == name) {
        return false;
    }
    match rule {
        // GCC's identity alone knows these (`storage_order.rs`,
        // `hardbool.rs`).
        | None => matches!(name, "scalar_storage_order" | "hardbool"),
        | Some(Rule::Unsupported(_) | Rule::Ignored) => false,
        | Some(Rule::Convention(convention)) => match convention {
            | Convention::Default | Convention::X86 => true,
            | Convention::Microsoft => windows,
            | Convention::SystemV => !windows,
            | Convention::Pascal | Convention::Other => false,
        },
        | Some(_) => true,
    }
}

/// C23 standard attributes have no code-generation meaning to honor.
/// C23: §6.7.13.1-§6.7.13.8, pp. 142-150; PDF pp. 155-163.
fn standard(name: &str) -> Option<Rule> {
    matches!(
        name,
        "deprecated"
            | "fallthrough"
            | "maybe_unused"
            | "nodiscard"
            | "noreturn"
            | "Noreturn"
            | "unsequenced"
            | "reproducible"
    )
    .then_some(Rule::Accepted)
}

/// MSVC `__declspec` modifiers with their own meaning, and the Microsoft
/// modifiers bcc accepts although Clang does not support them. Other
/// `__declspec` names Clang knows take their GNU rule.
/// MSVC extension: Microsoft Learn, "declspec".
/// <https://learn.microsoft.com/en-us/cpp/cpp/declspec>
fn declspec(name: &str) -> Option<Rule> {
    Some(match name {
        // Clang's `AlignedAttr` in its Microsoft spelling: GNU `aligned`.
        | "align" => Rule::Aligned,
        | "allocate" => Rule::Section,
        | "naked" => Rule::Unsupported(UnsupportedAttribute::Naked),
        | "jitintrinsic"
        | "process"
        | "appdomain"
        | "spectre"
        | "intrin_type"
        | "no_sanitize_address" => Rule::Accepted,
        | _ => return None,
    })
}

/// The rules of GNU and Clang names that are not merely accepted, and the
/// GCC attributes Clang lacks that bcc accepts.
fn gnu(name: &str) -> Option<Rule> {
    use UnsupportedAttribute as U;
    Some(match name {
        | "packed" | "mode" | "vector_size" | "ext_vector_type" | "matrix_type" | "align" =>
            Rule::Representation,
        | "aligned" => Rule::Aligned,
        | "error" | "warning" => Rule::CallDiagnostic,
        | "cleanup" => Rule::Cleanup,
        | "constructor" => Rule::Constructor,
        | "destructor" => Rule::Destructor,
        | "alias" => Rule::Alias,
        | "weak" => Rule::Weak,
        | "section" => Rule::Section,
        | "used" => Rule::Used,
        | "visibility" => Rule::Visibility,
        | "cdecl" | "regparm" => Rule::Convention(Convention::Default),
        | "stdcall" | "fastcall" | "thiscall" => Rule::Convention(Convention::X86),
        | "pascal" => Rule::Convention(Convention::Pascal),
        | "ms_abi" => Rule::Convention(Convention::Microsoft),
        | "sysv_abi" => Rule::Convention(Convention::SystemV),
        | "vectorcall"
        | "regcall"
        | "preserve_most"
        | "preserve_all"
        | "preserve_none"
        | "swiftcall"
        | "swiftasynccall"
        | "intel_ocl_bicc"
        | "pcs"
        | "aarch64_vector_pcs"
        | "aarch64_sve_pcs"
        | "riscv_vector_cc"
        | "device_kernel"
        | "no_callee_saved_registers" => Rule::Convention(Convention::Other),
        | "interrupt" => Rule::Interrupt,
        | "no_caller_saved_registers" => Rule::NoCallerSaved,
        | "ms_struct" | "gcc_struct" => Rule::RecordLayout,
        | "ifunc" => Rule::Ifunc,
        | "weakref" => Rule::Weakref,
        | "naked" => Rule::Naked,
        | "returns_twice" => Rule::ReturnsTwice,
        | "nothrow" => Rule::Nothrow,
        | "nonnull" => Rule::Nonnull,
        | "format" => Rule::Format,
        | "format_arg" => Rule::FormatArg,
        | "alloc_size" => Rule::AllocSize,
        | "cpu_dispatch" | "cpu_specific" | "target_version" =>
            Rule::Unsupported(U::Multiversioning),
        | "address_space" => Rule::Unsupported(U::AddressSpace),
        | "noinline" | "noipa" => Rule::NoInline,
        | "no_stack_protector" => Rule::NoStackProtector,
        | "no_split_stack" => Rule::NoSplitStack,
        | "stack_protect" => Rule::StackProtect,
        | "no_instrument_function" => Rule::NoInstrument,
        | "no_sanitize"
        | "no_sanitize_address"
        | "no_sanitize_thread"
        | "no_sanitize_undefined" => Rule::NoSanitize,
        | "returns_nonnull" => Rule::ReturnsNonnull,
        | "selectany" => Rule::SelectAny,
        | "common" => Rule::Common(true),
        | "nocommon" => Rule::Common(false),
        // Known only on the Windows targets; elsewhere the catalog leaves
        // the GNU spellings unknown and ignores the `__declspec` ones.
        | "dllimport" => Rule::DllImport,
        | "dllexport" => Rule::DllExport,
        | "always_inline" => Rule::AlwaysInline,
        // Clang knows these, but they change a parameter's ABI register or
        // a symbol's linkage, which bcc does not model.
        | "swift_async_context" | "swift_context" | "swift_error_result"
        | "swift_indirect_result" => Rule::Unsupported(U::SwiftParameter),
        | "internal_linkage" => Rule::Unsupported(U::InternalLinkage),
        | "transparent_union" => Rule::TransparentUnion,
        | "target" => Rule::Target,
        // Dropped with a warning: link-time or multi-version effects that a
        // single executable's behavior does not depend on.
        | "weak_import" => Rule::Ignored,
        // GCC's identity applies what GCC copies (`attributes/copy.rs`).
        | "copy" => Rule::Copy,
        | "target_clones" => Rule::TargetClones,
        | "optimize" => Rule::Optimize,
        | "overloadable"
        | "pass_object_size"
        | "pass_dynamic_object_size"
        | "access"
        | "alloc_align"
        | "annotate"
        | "annotate_type"
        | "artificial"
        | "assume"
        | "assume_aligned"
        | "availability"
        | "btf_decl_tag"
        | "btf_type_tag"
        | "callback"
        | "capability"
        | "cf_check"
        | "cold"
        | "const"
        | "consumable"
        | "convergent"
        | "counted_by"
        | "counted_by_or_null"
        | "deprecated"
        | "designated_init"
        | "diagnose_if"
        | "disable_tail_calls"
        | "enable_if"
        | "enforce_tcb"
        | "enforce_tcb_leaf"
        | "enum_extensibility"
        | "exclude_from_explicit_instantiation"
        | "externally_visible"
        | "fallthrough"
        | "flag_enum"
        | "flatten"
        | "force_align_arg_pointer"
        | "function_return"
        | "gnu_inline"
        | "guarded_by"
        | "pt_guarded_by"
        | "acquired_after"
        | "acquired_before"
        | "requires_capability"
        | "requires_shared_capability"
        | "acquire_capability"
        | "acquire_shared_capability"
        | "release_capability"
        | "release_shared_capability"
        | "release_generic_capability"
        | "try_acquire_capability"
        | "try_acquire_shared_capability"
        | "exclusive_locks_required"
        | "shared_locks_required"
        | "locks_excluded"
        | "lock_returned"
        | "assert_capability"
        | "assert_shared_capability"
        | "no_thread_safety_analysis"
        | "lockable"
        | "scoped_lockable"
        // MSVC `__declspec(thread)`, also in the GNU spelling MinGW's
        // `__declspec` macro produces: declaration analysis gives the object
        // thread storage duration (`Analyzer::thread_storage`).
        | "thread"
        | "hot"
        | "indirect_branch"
        | "indirect_return"
        | "leaf"
        | "likely"
        | "unlikely"
        | "malloc"
        | "maybe_unused"
        | "may_alias"
        | "min_vector_width"
        | "minsize"
        | "ms_hook_prologue"
        | "musttail"
        | "no_builtin"
        | "no_icf"
        | "no_profile_instrument_function"
        | "no_reorder"
        | "no_address_safety_analysis"
        | "no_sanitize_memory"
        | "no_sanitize_coverage"
        | "no_stack_limit"
        | "no_speculative_load_hardening"
        | "noclone"
        | "nocf_check"
        | "nodebug"
        | "nodiscard"
        | "noduplicate"
        | "noescape"
        | "nomerge"
        | "nonstring"
        | "noplt"
        | "noreturn"
        | "not_tail_called"
        | "nouwtable"
        | "null_terminated_string_arg"
        | "optnone"
        | "patchable_function_entry"
        | "preserve_access_index"
        | "preserve_static_offset"
        | "pure"
        | "randomize_layout"
        | "no_randomize_layout"
        | "reproducible"
        | "unsequenced"
        | "retain"
        | "sentinel"
        | "simd"
        | "sized_by"
        | "sized_by_or_null"
        | "speculative_load_hardening"
        | "standalone_debug"
        | "strict_flex_array"
        | "tls_model"
        | "uninitialized"
        | "unused"
        | "warn_if_not_aligned"
        | "warn_unused"
        | "warn_unused_result"
        | "xray_always_instrument"
        | "xray_never_instrument"
        | "xray_log_args"
        | "zero_call_used_regs"
        | "fentry_name"
        | "nonblocking"
        | "nonallocating"
        | "blocking"
        | "allocating"
        | "noderef"
        | "lifetimebound"
        | "unavailable"
        // GCC's stack scrubbing: an interface its "at-calls" mode changes is
        // refused where the declared entity is known (`strub.rs`); the other
        // modes leave every call as it is.
        | "strub" => Rule::Accepted,
        | _ => return None,
    })
}
