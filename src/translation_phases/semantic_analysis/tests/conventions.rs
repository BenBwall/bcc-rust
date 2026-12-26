//! Calling conventions in function types: what a type keeps of a written
//! convention, and what compatibility makes of it. The whole measured
//! matrix is `tests/integration/convention_types.rs`; these pin the pieces.
//! C99: §6.2.7 paragraph 1, p. 46; PDF p. 58, and §6.7.5.3 paragraph 15,
//! p. 118; PDF p. 130 (compatible function types).

use super::*;
use crate::{
    configuration::{
        CompilerConfiguration,
        CompilerIdentity,
    },
    target::Target,
    translation_phases::semantic_analysis::types::{
        Convention,
        FunctionAbi,
    },
};

/// The semantic diagnostics of `source` under `identity` on `target`.
fn kinds(source: &str, identity: CompilerIdentity, target: Target) -> Vec<SemanticErrorKind> {
    let mut result = Vec::new();
    with_configuration(
        source,
        CompilerConfiguration::default()
            .with_gnu_extensions(true)
            .with_compiler_identity(identity)
            .with_target(target),
        |context, _| {
            for error in context.take_pending_errors() {
                if let TranslationError::Semantic(error) = error {
                    result.push(error.kind);
                }
            }
        },
    );
    result
}

#[test]
fn the_abi_byte_keeps_convention_regparm_and_spelling_apart() {
    let abi = FunctionAbi::DEFAULT.with_convention(Convention::Vectorcall, false);
    assert_eq!(abi.convention(), Convention::Vectorcall);
    assert_eq!(abi.regparm(), None);
    let regparm = abi.with_regparm(3);
    assert_eq!(regparm.convention(), Convention::Vectorcall);
    assert_eq!(regparm.regparm(), Some(3));
    // GCC's `[[gnu::]]` spelling prints differently but is the same type.
    let standard = FunctionAbi::DEFAULT.with_convention(Convention::MsAbi, true);
    let gnu = FunctionAbi::DEFAULT.with_convention(Convention::MsAbi, false);
    assert!(standard.standard_spelling() && !gnu.standard_spelling());
    assert_eq!(standard.identity(), gnu.identity());
    assert!(FunctionAbi::DEFAULT.is_default());
    assert!(!gnu.is_default());
}

#[test]
fn the_convention_costs_the_type_node_no_bytes() {
    // The function variant with its discriminant, without and with the
    // convention: the byte fits the padding after the two flags, and the
    // node stays the size the vector variant gives it (40 bytes, as before).
    #[expect(dead_code, reason = "Only the layout is measured.")]
    struct Without<'a> {
        tag:        u8,
        result:     TypeId,
        parameters: &'a [TypeId],
        prototype:  bool,
        variadic:   bool,
    }
    #[expect(dead_code, reason = "Only the layout is measured.")]
    struct With<'a> {
        tag:        u8,
        result:     TypeId,
        parameters: &'a [TypeId],
        prototype:  bool,
        variadic:   bool,
        abi:        FunctionAbi,
    }
    assert_eq!(size_of::<With<'_>>(), size_of::<Without<'_>>());
    assert_eq!(size_of::<TypeKind<'_>>(), 40);
}

#[test]
fn a_kept_convention_makes_a_distinct_type_and_an_ignored_one_does_not() {
    let assigned = "int __attribute__((CONV)) conv(int);\nint (*p)(int) = conv;\n";
    let generic = "int __attribute__((CONV)) conv(int);\n_Static_assert(_Generic(conv, int \
                   (*)(int): 1, default: 2) == EXPECTED, \"\");\n";
    for (identity, target, convention, distinct) in [
        (
            CompilerIdentity::Clang,
            Target::LinuxGnu,
            "vectorcall",
            true,
        ),
        (CompilerIdentity::Clang, Target::LinuxGnu, "ms_abi", true),
        (CompilerIdentity::Clang, Target::LinuxGnu, "sysv_abi", false),
        (CompilerIdentity::Clang, Target::LinuxGnu, "cdecl", false),
        (
            CompilerIdentity::Clang,
            Target::WindowsMsvc,
            "ms_abi",
            false,
        ),
        (
            CompilerIdentity::Clang,
            Target::WindowsMsvc,
            "sysv_abi",
            true,
        ),
        (CompilerIdentity::Gcc, Target::LinuxGnu, "ms_abi", true),
        (CompilerIdentity::Gcc, Target::LinuxGnu, "sysv_abi", false),
    ] {
        let label = format!("{identity:?} {target:?} {convention}");
        let source = assigned.replace("CONV", convention);
        let errors = kinds(&source, identity, target);
        assert_eq!(
            errors
                .iter()
                .any(|kind| matches!(kind, SemanticErrorKind::PointerConstraint(_))),
            distinct,
            "{label}: {errors:?}"
        );
        let source = generic
            .replace("CONV", convention)
            .replace("EXPECTED", if distinct { "2" } else { "1" });
        let errors: Vec<_> = kinds(&source, identity, target)
            .into_iter()
            .filter(|kind| !matches!(kind, SemanticErrorKind::IgnoredConvention))
            .collect();
        assert!(
            errors
                .iter()
                .all(|kind| !matches!(kind, SemanticErrorKind::FailedAssertion)),
            "{label}: {errors:?}"
        );
    }
}

#[test]
fn clang_redeclarations_inherit_a_convention_and_refuse_another() {
    let clang = |source: &str| kinds(source, CompilerIdentity::Clang, Target::LinuxGnu);
    // A redeclaration that writes none takes the first's.
    assert_eq!(
        clang("int __attribute__((vectorcall)) g(int);\nint g(int);\nint g(int a) { return a; }\n"),
        []
    );
    // One that writes another, or one where the first wrote none, is an
    // error; a written default convention counts as written.
    for source in [
        "int f(int);\nint __attribute__((vectorcall)) f(int);\n",
        "int __attribute__((vectorcall)) h(int);\nint __attribute__((regcall)) h(int);\n",
        "int __attribute__((ms_abi)) w(int);\nint __attribute__((stdcall)) w(int);\n",
    ] {
        assert!(
            clang(source).contains(&SemanticErrorKind::ConventionMismatch),
            "{source}"
        );
    }
    // GCC inherits nothing: the types conflict.
    let gcc = kinds(
        "int __attribute__((ms_abi)) g(int);\nint g(int);\n",
        CompilerIdentity::Gcc,
        Target::LinuxGnu,
    );
    assert!(
        gcc.contains(&SemanticErrorKind::ConventionMismatch)
            || gcc.contains(&SemanticErrorKind::IncompatibleDeclaration),
        "{gcc:?}"
    );
}

#[test]
fn clang_warns_of_a_plain_function_cast_to_another_convention() {
    let warned = |source: &str| {
        kinds(source, CompilerIdentity::Clang, Target::LinuxGnu)
            .contains(&SemanticErrorKind::CastCallingConvention)
    };
    let head = "int plain(int);\nint (*pp)(int);\nint __attribute__((regcall)) rc(int);\ntypedef \
                int __attribute__((vectorcall)) cfn(int);\n";
    assert!(warned(&format!("{head}cfn *d = (cfn *)plain;\n")));
    assert!(warned(&format!("{head}cfn *d = (cfn *)&plain;\n")));
    // Not through a pointer variable, from another convention, or to the
    // default one.
    assert!(!warned(&format!(
        "{head}void u(void) {{ cfn *d = (cfn *)pp; (void)d; }}\n"
    )));
    assert!(!warned(&format!("{head}cfn *d = (cfn *)rc;\n")));
    assert!(!warned(&format!(
        "{head}int (*e)(int) = (int (*)(int))rc;\n"
    )));
    assert!(
        !kinds(
            &format!("{head}cfn *d = (cfn *)plain;\n"),
            CompilerIdentity::Gcc,
            Target::LinuxGnu
        )
        .contains(&SemanticErrorKind::CastCallingConvention)
    );
}

/// Whether `source` has an error under Clang's identity on x86-64 Linux,
/// with Microsoft's extensions, which give bcc the convention keywords.
fn clang_rejects(source: &str) -> bool {
    use crate::translation_phases::{
        ErrorSeverity,
        GetSeverity,
    };
    let mut rejected = false;
    with_configuration(
        source,
        CompilerConfiguration::default()
            .with_gnu_extensions(true)
            .with_compiler_identity(CompilerIdentity::Clang)
            .with_target(Target::LinuxGnu)
            .with_msvc_extensions(true),
        |context, _| {
            rejected = context
                .take_pending_errors()
                .iter()
                .any(|error| error.severity() == ErrorSeverity::Error);
        },
    );
    rejected
}

#[test]
fn a_convention_keyword_conflicts_with_an_attribute_as_another_attribute_does() {
    // On x86-64 Linux `__cdecl` and the ignored `__stdcall` both mean the
    // target's own convention, which `ms_abi` is not.
    for source in [
        "int __attribute__((ms_abi)) __cdecl f(void);\n",
        "int __attribute__((ms_abi)) __stdcall f(void);\n",
        "__cdecl int __attribute__((ms_abi)) f(void);\n",
    ] {
        assert!(clang_rejects(source), "{source}");
    }
    assert!(!clang_rejects(
        "int __attribute__((sysv_abi)) __cdecl f(void);\n"
    ));
}
