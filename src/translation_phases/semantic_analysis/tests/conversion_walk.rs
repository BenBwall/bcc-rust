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

/// The depth of [`conversions`]' nested conditionals: each arm's range is
/// asked at its own level and inside every enclosing one, so only the range
/// memo keeps their count linear.
const NESTED: usize = 16;

/// `n` statements, each with integer and floating conversions, a
/// comparison, a compound assignment and conditionals `NESTED` deep; every
/// fourth also stores a constant `short` does not hold, the one conversion
/// a group on by default may report.
fn conversions(n: usize) -> String {
    let mut source =
        String::from("void f(int i, long l, short s, unsigned u, double d, float g) {\n");
    let nested = format!("{}l{}", "i ? (".repeat(NESTED), ") : l".repeat(NESTED));
    for k in 0..n {
        writeln!(
            source,
            "s = i + {k}; u += l; g = d * i; if (i < u) l = s ? i : u; s = {nested};"
        )
        .unwrap();
        if k % 4 == 0 {
            writeln!(source, "s = {};", 70_000 + k).unwrap();
        }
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
/// default flags (its constant conversions are on) it walks only the full
/// expressions with a candidate conversion, and under `-Wconversion` its
/// work grows with the statements, nested ones included.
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
    for n in [64, 512] {
        // Under the default groups only the full expressions with a
        // candidate conversion are walked.
        let [roots, examined, ranges] = walk_steps(&conversions(n), clang());
        assert_eq!(roots, n / 4, "default flags, {n} statements");
        assert!(
            examined <= 2 * n / 4,
            "{examined} conversions for {n} statements"
        );
        assert!(ranges <= roots, "{ranges} ranges for {roots} candidates");
        let conversion =
            clang().with_warning_option(DiagnosticGroup::Conversion, WarningOption::Enable(true));
        let [roots, examined, ranges] = walk_steps(&conversions(n), conversion);
        eprintln!("{n}: {roots} roots, {examined} conversions, {ranges} ranges");
        assert!(
            roots >= 6 * n && roots <= 9 * n,
            "{roots} roots for {n} statements"
        );
        assert!(
            examined <= (16 + 2 * NESTED) * n,
            "{examined} conversions for {n} statements"
        );
        assert!(
            ranges <= (32 + 4 * NESTED) * n,
            "{ranges} ranges for {n} statements"
        );
    }
}
