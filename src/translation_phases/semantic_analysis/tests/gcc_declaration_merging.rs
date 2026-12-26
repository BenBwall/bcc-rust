//! How declarations of one entity merge their attributes under GCC's
//! identity where `copy` meets them: alignment from a hidden block-scope
//! `extern`, sections, `tls_model` and `common`. Written attributes keep
//! main's behaviour where GCC's would differ only for `copy`'s sake.

use super::*;
use crate::configuration::{
    CompilerIdentity,
    DiagnosticGroup,
};

fn gnu(identity: CompilerIdentity) -> crate::configuration::CompilerConfiguration {
    crate::configuration::CompilerConfiguration::default()
        .with_gnu_extensions(true)
        .with_compiler_identity(identity)
}

/// The kinds of the semantic diagnostics `source` gives under `identity`.
fn kinds(source: &str, identity: CompilerIdentity) -> Vec<SemanticErrorKind> {
    let mut kinds = Vec::new();
    with_configuration(source, gnu(identity), |context, _| {
        kinds = context
            .take_pending_errors()
            .iter()
            .filter_map(|error| match error {
                | TranslationError::Semantic(error) => Some(error.kind),
                | _ => None,
            })
            .collect();
    });
    kinds
}

/// Whether `source` is refused naming `copy` under GCC's identity.
fn refused(source: &str) -> bool {
    kinds(source, CompilerIdentity::Gcc).contains(&SemanticErrorKind::UnsupportedCopy)
}

/// Under GCC's identity a block-scope `extern` declaration's alignment
/// reaches the object's file-scope definition, which it no longer sees, as
/// GCC 14 merges every declaration of an object; Clang's identity keeps
/// main's alignment.
/// C99: §6.2.2 paragraph 4, p. 30; PDF p. 42.
#[test]
fn a_hidden_block_scope_declaration_gives_its_alignment_under_gcc() {
    let source = "void g(void) { extern __attribute__((aligned(32))) int dst; }\nint dst;\nlong A \
                  = __alignof__(dst);\n";
    for (identity, expected) in [(CompilerIdentity::Gcc, 32), (CompilerIdentity::Clang, 4)] {
        with_configuration(source, gnu(identity), |context, unit| {
            assert_eq!(context.error_count(), 0, "{identity:?}");
            let binding = unit
                .bindings
                .iter()
                .rposition(|b| context.string_cache.at(b.name.name) == "dst")
                .unwrap();
            assert_eq!(
                unit.types.storage_alignment(unit.bindings[binding].ty),
                Some(expected),
                "{identity:?}"
            );
        });
    }
}

/// Written sections keep main's verdict, a warning; a copy carrying a
/// section that conflicts with another the destination is given, or whose
/// source's kind of section differs from the destination's, is refused
/// naming `copy`, where GCC errors or keeps another.
/// GNU extension: GCC manual, "Common Variable Attributes", `section`.
#[test]
fn conflicting_copied_sections_are_refused() {
    for written in [
        "__attribute__((section(\".a\"), section(\".b\"))) int y;\n",
        "__attribute__((section(\".s1\"))) int a;\n__attribute__((section(\".s1\"))) const int b \
         = 4;\n",
        "extern int x __attribute__((section(\".s1\")));\nextern int x \
         __attribute__((section(\".s2\"))) __attribute__((section(\".rodata\")));\nint x = 1;\n",
    ] {
        assert!(
            kinds(written, CompilerIdentity::Gcc)
                .iter()
                .all(|&kind| kind != SemanticErrorKind::AttributeError),
            "{written}"
        );
    }
    for copied in [
        "__attribute__((section(\".s1\"))) int src;\n__attribute__((section(\".d1\"), copy(src))) \
         int dst;\n",
        "__attribute__((section(\".s1\"))) int a;\n__attribute__((section(\".s2\"))) int \
         b;\n__attribute__((copy(a), copy(b))) int dst;\n",
        "__attribute__((aligned(32), section(\".s1\"))) int src;\n__attribute__((copy(src))) \
         const int dst = 4;\n",
        "__attribute__((section(\".s1\"))) int src;\nextern int dst \
         __attribute__((section(\".s2\")));\n__attribute__((copy(src))) int dst;\n",
    ] {
        assert!(refused(copied), "{copied}");
    }
    let same = "__attribute__((section(\".s1\"))) int src;\n__attribute__((copy(src), \
                section(\".s1\"))) int dst;\n";
    assert_eq!(kinds(same, CompilerIdentity::Gcc), []);
}

/// GCC's identity accepts a valid `tls_model` silently and does not apply
/// it, written or copied, as GCC accepts it; GCC's warnings where GCC
/// ignores it and its error for an unknown model stay. Clang's identity is
/// silent.
/// GNU extension: GCC manual, "Common Variable Attributes", `tls_model`.
#[test]
fn tls_model_is_accepted_silently_where_gcc_is() {
    let warning = SemanticErrorKind::AttributeWarning(DiagnosticGroup::GccAttributes);
    for silent in [
        "__thread int a __attribute__((tls_model(\"initial-exec\")));\n",
        "__thread int src \
         __attribute__((tls_model(\"initial-exec\")));\n__attribute__((copy(src))) __thread int \
         dst;\n",
    ] {
        assert_eq!(kinds(silent, CompilerIdentity::Gcc), [], "{silent}");
    }
    for warned in [
        "int b __attribute__((tls_model(\"initial-exec\")));\n",
        "int f(void) __attribute__((tls_model(\"local-exec\")));\n",
        "__thread int src \
         __attribute__((tls_model(\"initial-exec\")));\n__attribute__((copy(src))) int dst;\n",
    ] {
        assert_eq!(kinds(warned, CompilerIdentity::Gcc), [warning], "{warned}");
    }
    assert_eq!(
        kinds(
            "__thread int c __attribute__((tls_model(\"bogus\")));\n",
            CompilerIdentity::Gcc
        ),
        [SemanticErrorKind::AttributeError]
    );
    assert_eq!(
        kinds(
            "__thread int a __attribute__((tls_model(\"initial-exec\")));\n",
            CompilerIdentity::Clang
        ),
        []
    );
}

/// A declaration with an implicit `int` has no specifier for GCC's caret:
/// the diagnostic points at the attribute instead.
/// C90: §6.5.2 (implicit `int`).
#[test]
fn tls_model_on_an_implicit_int_points_at_the_attribute() {
    let source = "f(void) __attribute__((tls_model(\"local-exec\")));\nstatic __thread x \
                  __attribute__((tls_model(\"initial-exec\")));\n";
    let configuration = crate::configuration::CompilerConfiguration::new(
        CStandard::C89,
        crate::configuration::ExtensionPolicy::Allow,
    )
    .with_gnu_extensions(true)
    .with_compiler_identity(CompilerIdentity::Gcc);
    with_configuration(source, configuration, |context, _| {
        // GCC's warning that `f` is no variable, at the attribute.
        assert_eq!(context.take_pending_errors().len(), 1);
    });
}

/// A copied `common` or `nocommon` on a declaration that defines nothing
/// is dropped, as GCC drops it (the object's last definition decides);
/// on a definition it applies.
#[test]
fn copied_common_applies_on_definitions_only() {
    for (source, expected) in [
        (
            "__attribute__((common)) int src;\n__attribute__((copy(src))) extern int dst;\nint \
             dst;\n",
            None,
        ),
        (
            "__attribute__((common)) int src;\n__attribute__((copy(src))) int dst;\n",
            Some(true),
        ),
    ] {
        with_configuration(source, gnu(CompilerIdentity::Gcc), |context, unit| {
            assert_eq!(context.error_count(), 0, "{source}");
            let binding = unit
                .bindings
                .iter()
                .rposition(|b| context.string_cache.at(b.name.name) == "dst")
                .unwrap();
            let common = unit
                .entity_attributes(binding)
                .and_then(|attributes| attributes.common);
            assert_eq!(common, expected, "{source}");
        });
    }
}

/// `copy` naming the entity its own first declaration declares is GCC's
/// "undeclared"; on a later declaration it names the earlier one.
#[test]
fn copy_naming_its_own_first_declaration_is_undeclared() {
    assert_eq!(
        kinds(
            "extern int a __attribute__((copy(a), aligned(32)));\nint a = 1;\n",
            CompilerIdentity::Gcc
        ),
        [SemanticErrorKind::AttributeError]
    );
    assert_eq!(
        kinds(
            "int dst;\n__attribute__((copy(dst))) int dst;\n",
            CompilerIdentity::Gcc
        ),
        []
    );
}

/// On an anonymous structure member GCC gives `copy` to the member's type,
/// which a source of a plain type does not change.
#[test]
fn copy_on_an_anonymous_member_changes_nothing() {
    let source = "__attribute__((aligned(32))) int v0;\nstruct S1 { char c; \
                  __attribute__((copy(v0))) struct { int a; }; } \
                  v1;\n_Static_assert(sizeof(struct S1) == 8, \"GCC 14: 8\");\n";
    assert_eq!(kinds(source, CompilerIdentity::Gcc), []);
}
