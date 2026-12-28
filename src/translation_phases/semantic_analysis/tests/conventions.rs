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

/// Whether `source` has an error under `identity` on x86-64 Linux.
fn rejects(source: &str, identity: CompilerIdentity) -> bool {
    use crate::translation_phases::{
        ErrorSeverity,
        GetSeverity,
    };
    let mut rejected = false;
    with_configuration(
        source,
        CompilerConfiguration::default()
            .with_gnu_extensions(true)
            .with_compiler_identity(identity)
            .with_target(Target::LinuxGnu),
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
fn regparm_counts_zero_to_six_are_distinct_and_others_refused() {
    let clang = |source: &str| rejects(source, CompilerIdentity::Clang);
    // Each count is its own type.
    assert!(clang(
        "int __attribute__((regparm(4))) f(int);\nint (__attribute__((regparm(3))) *p)(int) = f;\n"
    ));
    assert!(!clang(
        "int __attribute__((regparm(6))) f(int);\nint (__attribute__((regparm(6))) *p)(int) = f;\n"
    ));
    // Outside 0 to 6, or without a count, Clang refuses it.
    assert!(clang("int __attribute__((regparm(7))) f(int);\n"));
    assert!(clang("int __attribute__((regparm)) f(int);\n"));
}

#[test]
fn no_caller_saved_registers_is_part_of_clangs_function_types() {
    let source = "int __attribute__((no_caller_saved_registers)) f(int);\nint (*p)(int) = f;\n";
    assert!(rejects(source, CompilerIdentity::Clang));
    assert!(!rejects(source, CompilerIdentity::Gcc));
    // A redeclaration may leave it out, but not add it.
    assert!(!rejects(
        "int __attribute__((no_caller_saved_registers)) g(int);\nint g(int);\n",
        CompilerIdentity::Clang
    ));
    assert!(rejects(
        "int g(int);\nint __attribute__((no_caller_saved_registers)) g(int);\n",
        CompilerIdentity::Clang
    ));
}

#[test]
fn a_convention_lands_where_each_compiler_puts_it() {
    let both = |source: &str, expected: bool| {
        for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
            assert_eq!(
                rejects(source, identity),
                expected,
                "{identity:?}: {source}"
            );
        }
    };
    // After the `*`: the function the pointer points to.
    both(
        "int plain(int);\nint (* __attribute__((ms_abi)) p)(int) = plain;\n",
        true,
    );
    // Among the specifiers of a pointer to a pointer: Clang's reaches the
    // function, GCC ignores it.
    let deep =
        "int __attribute__((ms_abi)) (**pp)(int);\nint (**q)(int);\nvoid u(void) { q = pp; }\n";
    assert!(rejects(deep, CompilerIdentity::Clang));
    assert!(!rejects(deep, CompilerIdentity::Gcc));
    // Clang's `device_kernel` reaches a returned function the declarator
    // writes, never one behind a typedef name.
    let clang = |source: &str| rejects(source, CompilerIdentity::Clang);
    assert!(!clang(
        "typedef void (*handler)(int);\nhandler __attribute__((device_kernel)) sig(int);\nvoid \
         h(int);\nvoid u(void) { handler o = sig(1); (void)o; }\n"
    ));
    assert!(clang(
        "void __attribute__((device_kernel)) (*c(int))(int);\nvoid (*x)(int);\nvoid u(void) { x = \
         c(1); }\n"
    ));
}

#[test]
fn clang_keeps_the_first_convention_written() {
    let clang = |source: &str| rejects(source, CompilerIdentity::Clang);
    // The ignored `pcs` means `cdecl` and stands; `vectorcall` after it is
    // refused, and the type stays plain.
    assert!(clang(
        "typedef int __attribute__((pcs(\"aapcs\"))) __attribute__((vectorcall)) cfn(int);\n"
    ));
    // `device_kernel` yields to any other convention.
    assert!(!clang(
        "int __attribute__((device_kernel)) __attribute__((pcs(\"aapcs\"))) f(int);\nint \
         (*p)(int) = f;\n"
    ));
}

#[test]
fn a_convention_after_an_objects_name_only_applies_to_function_types() {
    // After the name (in either spelling) or an array suffix of a
    // declarator with no function type, each compiler says only that the
    // convention applies to function types; on a function, or one pointer
    // to it, nothing.
    for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
        for source in [
            "int v [[gnu::stdcall]];\n",
            "int v __attribute__((stdcall));\n",
            "int v [[gnu::no_caller_saved_registers]];\n",
            "int v __attribute__((regparm(2))), w;\n",
            "int a[2] [[gnu::ms_abi]];\n",
            "struct s { int m __attribute__((ms_abi)); };\n",
        ] {
            assert_eq!(
                kinds(source, identity, Target::LinuxGnu),
                [SemanticErrorKind::ConventionOnObject],
                "{identity:?}: {source}"
            );
        }
        for source in [
            "int f [[gnu::ms_abi]] (void);\n",
            "int (*v)(void) __attribute__((ms_abi));\n",
        ] {
            assert_eq!(
                kinds(source, identity, Target::LinuxGnu),
                [],
                "{identity:?}: {source}"
            );
        }
    }
}

#[test]
fn a_standard_list_after_a_type_specifier_is_that_types() {
    // C23 §6.7.1 paragraph 9: the list appertains to `int`, so the function
    // stays plain, with each compiler's one warning for the list.
    for (identity, list) in [
        (CompilerIdentity::Clang, "[[clang::preserve_all]]"),
        (CompilerIdentity::Gcc, "[[gnu::ms_abi]]"),
    ] {
        for source in [
            format!("int {list} f(int);\nint (*p)(int) = f;\n"),
            format!("typedef int {list} fn(int);\nint plain(int);\nfn *q = plain;\n"),
            format!("struct s {{ int a; }};\nstruct s {list} *f(int);\nstruct s *(*p)(int) = f;\n"),
        ] {
            assert_eq!(
                kinds(&source, identity, Target::LinuxGnu),
                [SemanticErrorKind::ConventionOnObject],
                "{identity:?}: {source}"
            );
        }
        // After a typedef name of a function, or of a pointer to one, it is
        // that function's.
        assert!(rejects(
            &format!("typedef int F(int);\nF {list} g;\nint (*p)(int) = g;\n"),
            identity
        ));
        assert!(rejects(
            &format!(
                "typedef int (*FP)(int);\nFP {list} x;\nint plain(int);\nvoid u(void) {{ x = \
                 plain; }}\n"
            ),
            identity
        ));
    }
}

#[test]
fn gcc_gives_an_old_style_definition_the_earlier_convention() {
    let gcc = |source: &str| rejects(source, CompilerIdentity::Gcc);
    for written in ["ms_abi", "no_callee_saved_registers"] {
        // A definition with an identifier list that writes none takes it.
        assert!(!gcc(&format!(
            "__attribute__(({written})) int f();\nint f(a) int a; {{ return a; }}\n"
        )));
        assert!(!gcc(&format!(
            "__attribute__(({written})) int f(int);\nint f(a) int a; {{ return a; }}\n"
        )));
        // One that writes it after a declaration without it conflicts, and
        // a prototyped definition takes nothing.
        assert!(gcc(&format!(
            "int f(int);\n__attribute__(({written})) int f(a) int a; {{ return a; }}\n"
        )));
        assert!(gcc(&format!(
            "__attribute__(({written})) int f();\nint f(int a) {{ return a; }}\n"
        )));
    }
    // `sysv_abi`, the target's own, writes nothing GCC keeps.
    assert!(!gcc("__attribute__((ms_abi)) int \
                  f();\n__attribute__((sysv_abi)) int f(a) int a; { \
                  return a; }\n"));
}

#[test]
fn a_convention_keyword_after_the_declarator_is_a_syntax_error() {
    for source in [
        "int f __regcall (int);\n",
        "int g __cdecl (int);\n",
        "int arr[2] __pascal;\n",
        "int (*p) __stdcall (int);\n",
        "int h(int) __fastcall;\n",
    ] {
        assert!(clang_rejects(source), "{source}");
    }
    assert!(!clang_rejects(
        "int (__stdcall q)(int);\nint __regcall r(int);\n"
    ));
}
