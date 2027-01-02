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

/// A deep declarator's name, its size at the measured depth, and its
/// source at a given depth.
type Shape = (&'static str, usize, fn(usize) -> String);

/// Whether a declarator lies outside the shapes Clang's fold is measured on
/// is asked at each of its nesting levels, and each answer must not walk
/// the levels inside again: deep declarators cost time linear in their
/// depth under main's rules, Clang's with compiler extensions, and GCC's.
/// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
#[test]
fn deep_declarators_cost_linear_time() {
    use crate::test_support::processor_time::{
        assert_linear_cost,
        processor_time,
    };
    let configurations = [
        ("main's rules", CompilerConfiguration::default()),
        (
            "Clang's rules",
            CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
                .with_gnu_extensions(true)
                .with_compiler_identity(CompilerIdentity::Clang)
                .with_compiler_extensions(true),
        ),
        (
            "GCC's rules",
            CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
                .with_gnu_extensions(true)
                .with_compiler_identity(CompilerIdentity::Gcc)
                .with_compiler_extensions(true),
        ),
    ];
    let shapes: [Shape; 3] = [
        ("nested parentheses", 16_000, |depth| {
            let nested = format!("{}f{}", "(".repeat(depth), ")".repeat(depth));
            format!("extern int {nested}(int);\nextern int {nested}(int);\n")
        }),
        ("functions returning function pointers", 4_000, |depth| {
            let mut declarator = String::from("f(void)");
            for _ in 0..depth {
                declarator = format!("(*{declarator})(void)");
            }
            format!("int {declarator};\n")
        }),
        ("pointers to arrays", 4_000, |depth| {
            let mut declarator = String::from("a");
            for _ in 0..depth {
                declarator = format!("(*{declarator})[1]");
            }
            format!("int {declarator};\n")
        }),
    ];
    crate::test_support::on_compilation_stack(|| {
        for (rules, configuration) in &configurations {
            for (shape, size, source) in shapes {
                assert_linear_cost(format_args!("{shape} under {rules}"), size, |depth| {
                    let source = source(depth);
                    let (errors, time) = processor_time(shape, || {
                        let mut errors = 0;
                        with_configuration(&source, *configuration, |context, _| {
                            errors = context.take_pending_errors().len();
                        });
                        errors
                    });
                    assert_eq!(errors, 0, "{shape} under {rules}");
                    time
                });
            }
        }
    });
}
