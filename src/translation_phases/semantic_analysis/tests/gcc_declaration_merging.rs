//! How declarations of one entity merge their attributes, as GCC 14 merges
//! them under its identity: alignment from a hidden block-scope `extern`,
//! sections within one declaration and across entities, `tls_model`, and
//! `common`.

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

/// A block-scope `extern` declaration's alignment reaches the object's
/// file-scope definition, which it no longer sees, as in GCC 14 and
/// Clang 23.
/// C99: §6.2.2 paragraph 4, p. 30; PDF p. 42.
#[test]
fn a_hidden_block_scope_declaration_gives_its_alignment() {
    let source = "void g(void) { extern __attribute__((aligned(32))) int dst; }\nint \
                  dst;\n_Static_assert(__alignof__(dst) == 32, \"32\");\n";
    for identity in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        assert_eq!(kinds(source, identity), [], "{identity:?}");
    }
}

/// Two sections in one declaration are GCC's error, written or copied; on
/// two declarations GCC keeps the first (and bcc warns, as before).
/// GNU extension: GCC manual, "Common Variable Attributes", `section`.
#[test]
fn two_sections_in_one_declaration_are_gcc_s_error() {
    for source in [
        "__attribute__((section(\".a\"), section(\".b\"))) int y;\n",
        "__attribute__((section(\".s1\"))) int src;\n__attribute__((section(\".d1\"), copy(src))) \
         int dst;\n",
        "__attribute__((section(\".s1\"))) int a;\n__attribute__((section(\".s2\"))) int \
         b;\n__attribute__((copy(a), copy(b))) int dst;\n",
    ] {
        let found = kinds(source, CompilerIdentity::Gcc);
        assert_eq!(
            found
                .iter()
                .filter(|&&kind| kind == SemanticErrorKind::AttributeError)
                .count(),
            1,
            "{source}: {found:?}"
        );
    }
    let same = "__attribute__((section(\".s1\"))) int src;\n__attribute__((copy(src), \
                section(\".s1\"))) int dst;\n";
    assert_eq!(kinds(same, CompilerIdentity::Gcc), []);
}

/// Entities of different kinds in one section are GCC's section type
/// conflict under its identity: a writable and a read-only object, an
/// object and a function.
#[test]
fn a_section_holding_different_kinds_is_gcc_s_error() {
    for source in [
        "__attribute__((section(\".s1\"))) int src;\n__attribute__((section(\".s1\"))) const int \
         dst = 4;\n",
        "__attribute__((section(\".s1\"))) int src(void) { return 0; \
         }\n__attribute__((section(\".s1\"))) int dst = 4;\n",
        "__attribute__((aligned(32), section(\".s1\"))) int src;\n__attribute__((copy(src))) \
         const int dst = 4;\n",
    ] {
        assert_eq!(
            kinds(source, CompilerIdentity::Gcc),
            [SemanticErrorKind::AttributeError],
            "{source}"
        );
    }
    let alike =
        "__attribute__((section(\".s1\"))) int a;\n__attribute__((section(\".s1\"))) int b = 1;\n";
    assert_eq!(kinds(alike, CompilerIdentity::Gcc), []);
    assert_eq!(
        kinds(
            "__attribute__((section(\".s1\"))) int a;\n__attribute__((section(\".s1\"))) const \
             int b = 1;\n",
            CompilerIdentity::Clang
        ),
        []
    );
}

/// GCC's identity says it ignores `tls_model`, written or copied, with
/// GCC's own warnings where GCC ignores it too and its error for a model
/// it does not know; Clang's keeps it silently.
/// GNU extension: GCC manual, "Common Variable Attributes", `tls_model`.
#[test]
fn tls_model_is_ignored_with_a_warning_under_gcc() {
    let warning = SemanticErrorKind::AttributeWarning(DiagnosticGroup::GccAttributes);
    for source in [
        "__thread int a __attribute__((tls_model(\"initial-exec\")));\n",
        "int b __attribute__((tls_model(\"initial-exec\")));\n",
        "int f(void) __attribute__((tls_model(\"local-exec\")));\n",
        "__thread int src \
         __attribute__((tls_model(\"initial-exec\")));\n__attribute__((copy(src))) int dst;\n",
    ] {
        let found = kinds(source, CompilerIdentity::Gcc);
        assert!(found.contains(&warning), "{source}: {found:?}");
        // Clang knows no `copy`, which is all it says of these.
        let clang = kinds(source, CompilerIdentity::Clang);
        assert!(
            clang
                .iter()
                .all(|&kind| kind == SemanticErrorKind::UnknownAttribute),
            "{source}: {clang:?}"
        );
    }
    let copied = "__thread int src \
                  __attribute__((tls_model(\"initial-exec\")));\n__attribute__((copy(src))) \
                  __thread int dst;\n";
    assert_eq!(kinds(copied, CompilerIdentity::Gcc), [warning, warning]);
    assert_eq!(
        kinds(
            "__thread int c __attribute__((tls_model(\"bogus\")));\n",
            CompilerIdentity::Gcc
        ),
        [SemanticErrorKind::AttributeError]
    );
}

/// Under GCC's identity the object's last definition decides whether it is
/// a common symbol; under Clang's, `common` on any declaration does.
/// GNU extension: GCC manual, "Common Variable Attributes", `common`.
#[test]
fn the_last_definition_decides_common_under_gcc() {
    for (source, gcc, clang) in [
        (
            "__attribute__((common)) extern int x;\nint x;\n",
            None,
            Some(true),
        ),
        ("__attribute__((common)) int x;\nint x;\n", None, Some(true)),
        (
            "int x;\n__attribute__((common)) int x;\n",
            Some(true),
            Some(true),
        ),
        (
            "__attribute__((common)) int x;\nextern int x;\n",
            Some(true),
            Some(true),
        ),
    ] {
        for (identity, expected) in [
            (CompilerIdentity::Gcc, gcc),
            (CompilerIdentity::Clang, clang),
        ] {
            with_configuration(source, gnu(identity), |context, unit| {
                assert_eq!(context.error_count(), 0, "{source}");
                let binding = unit
                    .bindings
                    .iter()
                    .rposition(|b| context.string_cache.at(b.name.name) == "x")
                    .unwrap();
                let common = unit
                    .entity_attributes(binding)
                    .and_then(|attributes| attributes.common);
                assert_eq!(common, expected, "{identity:?}: {source}");
            });
        }
    }
}
