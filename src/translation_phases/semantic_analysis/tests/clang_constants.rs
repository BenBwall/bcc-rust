//! [`Analyzer::clang_integer_constant`] against the pinned Clang's answers
//! for a table of builtin calls (each with an argument of every kind) and
//! operator forms, recorded by `scripts/clang_constant_table.py`, whose
//! `--check` re-records them from the pinned Clang.

use super::*;
use crate::{
    configuration::{
        CompilerConfiguration,
        CompilerIdentity,
        ExtensionPolicy,
    },
    translation_phases::semantic_analysis::clang_constants::ClangConstant,
};

/// bcc's answer for every `case` value of `source`, in order.
fn case_answers(source: &str) -> Vec<ClangConstant> {
    let tu = Bump::new();
    let scratch = Bump::new();
    let configuration = CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow)
        .with_gnu_extensions(true)
        .with_compiler_identity(CompilerIdentity::Clang)
        .with_compiler_extensions(true);
    let mut context = Context::with_configuration(&tu, configuration);
    let unit = crate::pipeline::parse_translation_unit(
        &mut context,
        Path::new("<input>"),
        tu.alloc_str(source),
        crate::headers::HeaderSearch::default(),
    );
    let mut analyzer = Analyzer::new(&mut context, &scratch);
    for &root in unit.external_declarations().iter().rev() {
        analyzer.work.push(Work::Root(root));
    }
    while let Some(work) = analyzer.work.pop() {
        analyzer.step(work);
    }
    analyzer.finish_translation_unit();
    analyzer.constant_probes.iter().copied().collect()
}

/// Each row's Clang answer (`ice V`, `fold V` or `none`), whether bcc
/// answers it as unknown, and the expression.
fn recorded_rows(expected: &str) -> Vec<(&str, bool, &str)> {
    expected
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                | [answer, "unknown", expression] => (*answer, true, *expression),
                | [answer, expression] => (*answer, false, *expression),
                | _ => panic!("malformed row {line:?}"),
            }
        })
        .collect()
}

/// Clang's `getIntegerConstantExpr` in C: a value for an integer constant
/// expression, a builtin's call reading a `const` object included; nothing
/// for what Clang only folds as an extension or refuses; and unknown only
/// for the rows bcc cannot evaluate, which Clang finds a value for or
/// fails to size.
/// C99: §6.6 paragraph 6, p. 95; PDF p. 107.
#[test]
fn clang_integer_constants_match_the_recorded_table() {
    let source = include_str!("../../../../tests/fixtures/semantic/clang-constants.c");
    let expected = include_str!("../../../../tests/fixtures/semantic/clang-constants.expected");
    let rows = recorded_rows(expected);
    let answers = case_answers(source);
    // Each row's value is written twice, so that Clang names it as a
    // duplicate.
    assert_eq!(answers.len(), 2 * rows.len(), "one answer per case value");
    let mut mismatches = Vec::new();
    for (index, &(clang, unknown, expression)) in rows.iter().enumerate() {
        let bcc = answers[2 * index];
        let agrees = match (clang.split_once(' '), bcc) {
            | (_, ClangConstant::Unknown) => unknown,
            | (Some(("ice", value)), ClangConstant::Value(integer)) =>
                !unknown && integer.to_i128() == value.parse::<i128>().ok(),
            | (Some(("fold", _)) | None, ClangConstant::None) => !unknown,
            | _ => false,
        };
        if !agrees {
            mismatches.push(format!("{expression}: Clang {clang}, bcc {bcc:?}"));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
