//! The cost of the implicit conversion walk: nothing when no group it
//! reports can be on, and linear in the expressions otherwise.

use std::fmt::Write;

use super::*;
use crate::configuration::{
    CompilerConfiguration,
    CompilerIdentity,
    DiagnosticGroup,
    ExtensionPolicy,
    WarningOption,
};

/// The walk's roots, conversions examined and ranges computed on `source`.
fn walk_steps(source: &str, configuration: CompilerConfiguration) -> [usize; 3] {
    let tu = Bump::new();
    let scratch = Bump::new();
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
    let [.., roots, conversions, ranges] = analyzer.review_steps.get();
    [roots, conversions, ranges]
}

/// `n` statements, each with integer and floating conversions, a
/// comparison and a compound assignment.
fn conversions(n: usize) -> String {
    let mut source =
        String::from("void f(int i, long l, short s, unsigned u, double d, float g) {\n");
    for k in 0..n {
        writeln!(
            source,
            "s = i + {k}; u += l; g = d * i; if (i < u) l = s ? i : u;"
        )
        .unwrap();
    }
    source.push_str("}\n");
    source
}

fn clang() -> CompilerConfiguration {
    CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
        .with_gnu_extensions(true)
        .with_compiler_identity(CompilerIdentity::Clang)
}

/// `-w`, `-Wno-everything` and the GCC identity turn every group the walk
/// reports off, so it queues no root and computes nothing; under Clang's
/// default flags (its constant conversions are on) and `-Wconversion` its
/// work grows with the statements.
#[test]
fn conversion_walk_work_is_nothing_when_off_and_linear_when_on() {
    let off = [
        clang().with_suppress_warnings(true),
        clang().with_everything(false),
        clang()
            .with_warning_option(DiagnosticGroup::Conversion, WarningOption::Enable(true))
            .with_suppress_warnings(true),
        CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
            .with_gnu_extensions(true)
            .with_compiler_identity(CompilerIdentity::Gcc)
            .with_warning_option(DiagnosticGroup::Conversion, WarningOption::Enable(true)),
    ];
    for configuration in off {
        assert_eq!(walk_steps(&conversions(64), configuration), [0; 3]);
    }
    let on = [
        clang(),
        clang().with_warning_option(DiagnosticGroup::Conversion, WarningOption::Enable(true)),
    ];
    for configuration in on {
        for n in [64, 512] {
            let [roots, examined, ranges] = walk_steps(&conversions(n), configuration);
            assert!(
                roots >= 5 * n && roots <= 8 * n,
                "{roots} roots for {n} statements"
            );
            assert!(
                examined <= 16 * n,
                "{examined} conversions for {n} statements"
            );
            assert!(ranges <= 32 * n, "{ranges} ranges for {n} statements");
        }
    }
}
