//! Working storage per output token of macro-heavy input. Each token and
//! each expression it forms may keep a bounded number of bytes through
//! semantic analysis; tables that grow with the input must not keep the
//! copies they outgrew. The parser's deepest stack is returned before
//! analysis starts.

use std::path::Path;

use crate::{
    headers::HeaderSearch,
    pipeline::{
        analyze_translation_unit,
        parse_translation_unit,
    },
    test_support::{
        committed_peak,
        macro_heavy_source,
    },
    translation_phases::Context,
    util::bump::Bump,
};

/// The bytes a compilation of `lines` macro-heavy declarations through
/// semantic analysis commits at its peak, and its output tokens.
fn analysis_peak(lines: usize) -> (usize, usize) {
    let source = macro_heavy_source(lines);
    committed_peak(|| {
        let tu = Bump::new();
        let mut context = Context::new(&tu);
        let source = tu.alloc_str(&source);
        let unit = parse_translation_unit(
            &mut context,
            Path::new("<input>"),
            source,
            HeaderSearch::default(),
        );
        let _semantic = analyze_translation_unit(&mut context, &unit);
        context.preprocessed_tokens
    })
}

/// Marginal commit per output token, between 400 and 800 lines: enough
/// that the per-expression tables pass the arena's large-block threshold,
/// and independent of the fixed cost of each region.
#[test]
fn macro_heavy_analysis_commits_a_bounded_amount_per_token() {
    let (small, small_tokens) = analysis_peak(400);
    let (large, large_tokens) = analysis_peak(800);
    let per_token = (large - small) / (large_tokens - small_tokens);
    assert!(
        per_token <= MAX_ANALYSIS_BYTES_PER_TOKEN,
        "{per_token} bytes per token ({small} for {small_tokens} tokens, {large} for \
         {large_tokens})"
    );
}

/// Bytes per token semantic analysis may commit for this input, most of them
/// in the expressions' retained records (160 bytes each) and the tables
/// keyed by expression. Growing the record table by copying within the
/// arena, which kept each outgrown copy, took 682 bytes per token; growing
/// it in its own region takes 548.
const MAX_ANALYSIS_BYTES_PER_TOKEN: usize = 615;

/// The parser recurses once per nesting level on the compilation worker's
/// stack, whose touched pages stayed resident after it returned, so a unit
/// with a deeply nested function held the parser's deepest stack through
/// all of semantic analysis (125 MiB of a debug build's stack for 2^15
/// levels). The pipeline now returns the stack below its frame once parsing
/// ends. The parser alone, which returns nothing, is the reference: after
/// it the worker's stack holds the recursion's pages, and after the
/// pipeline's parse less than a quarter of them. A ratio of the same
/// recursion holds in any build: an optimized parser's frames are a fifth
/// of a debug build's, too few beside the unit's syntax for the compiler's
/// peak to tell (`docs/research/test-suite-time-2026-12-19.md`).
#[cfg(target_os = "linux")]
#[test]
fn the_parser_stack_is_returned_before_analysis() {
    use std::path::PathBuf;

    use crate::{
        translation_phases::{
            parsing::Parser as LanguageParser,
            preprocessing::Preprocessor,
        },
        util::shared::SharedVec,
    };

    let depth = 1 << 15;
    let source = format!(
        "int deep(int a) {{ return {}a{}; }}\n",
        "(a + ".repeat(depth),
        ")".repeat(depth)
    );
    let resident_after = |pipeline: bool| {
        crate::compilation_stack::run(1 << 34, |bounds| {
            let tu = Bump::new();
            let mut context = Context::new(&tu);
            let source = tu.alloc_str(&source);
            let functions = if pipeline {
                parse_translation_unit(
                    &mut context,
                    Path::new("<input>"),
                    source,
                    HeaderSearch::default(),
                )
                .external_declarations()
                .len()
            } else {
                let preprocess = Bump::new();
                let parse = Bump::new();
                let preprocessor = Preprocessor::new(
                    &preprocess,
                    &mut context,
                    PathBuf::from("<input>").into_boxed_path(),
                    source,
                    SharedVec::default(),
                    SharedVec::default(),
                );
                LanguageParser::new(preprocessor, &mut context, &parse)
                    .parse_translation_unit()
                    .external_declarations()
                    .len()
            };
            assert_eq!(functions, 1, "the unit parses as one function");
            bounds.snapshot().resident_bytes
        })
        .expect("reserve the compilation stack")
    };
    let kept = resident_after(false);
    let returned = resident_after(true);
    assert!(
        kept >= 4 << 20,
        "the recursion left only {kept} bytes of stack resident"
    );
    assert!(
        returned * 4 < kept,
        "{returned} bytes of the worker's stack stayed resident after the pipeline's parse, \
         against {kept} after the parser alone"
    );
}
