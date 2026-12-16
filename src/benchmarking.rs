//! Benchmark entry points run selected compiler stages on generated or
//! caller-provided input. They count tokens and syntax or semantic results and
//! measure arena use. Prepared parsing holds preprocessing results separately
//! so a benchmark can time parsing without preprocessing again.
//!
//! For `parse_source("int x;")`, the source is copied into the
//! translation-unit arena, the declaration is parsed, and the summary counts
//! the external declarations and diagnostics.
//!
//! Read [`parse`], [`ParseBenchmarkSummary`], and [`BenchmarkInput`], then
//! [`with_prepared_parse`] for parser-only measurements.
//!
//! Files by role:
//! - Input generation: `input.rs`.
//! - Lexing and preprocessing: `preprocessing.rs`.
//! - Parsing: `inspection.rs`, `prepared.rs`.
//! - Semantic analysis: `semantic.rs`.
//! - Lowering, the optimizer, ABI lowering and the back ends: `back_half.rs`.
//! - Arena measurements: `measurements.rs`.

// Inputs
mod input;

// Compiler stages
mod back_half;
mod inspection;
#[cfg(feature = "recursive-lowering-study")]
mod lowering_study;
mod prepared;
mod preprocessing;
mod semantic;

// Memory measurements
mod measurements;

use std::path::Path;

pub use back_half::{
    BackHalfArenaUsage,
    BackHalfStage,
    OptimizerPass,
    back_half_arena_usage,
    back_half_corpus_size,
    time_back_half,
};
pub use input::BenchmarkInput;
use inspection::summarize_parse;
pub use inspection::{
    parse_file,
    parse_file_with_library,
    parse_gcc_source,
    parse_msvc_source,
    parse_source,
};
pub use measurements::{
    ArenaUsage,
    arena_usage,
};
pub use prepared::{
    PreparedParse,
    with_prepared_parse,
};
pub use preprocessing::{
    lex,
    preprocess,
    preprocess_one_million,
};
pub use semantic::{
    sema,
    sema_source,
};

use crate::util::bump::Bump;

/// Runs translation phases 1 through 7 and summarizes the parse.
#[doc(hidden)]
#[must_use]
pub fn parse(input: BenchmarkInput) -> ParseBenchmarkSummary {
    let tu = Bump::new();
    summarize_parse(
        &tu,
        Path::new("<input>"),
        input.source(),
        crate::headers::HeaderSearch::default(),
    )
}

/// Summary of one benchmarked parse, returned so the work cannot be elided
/// and so benchmark setup can reject inputs that produce diagnostics.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseBenchmarkSummary {
    pub external_declarations: usize,
    pub diagnostics:           usize,
}

#[cfg(feature = "recursive-lowering-study")]
pub use lowering_study::{
    LoweringMeasurement,
    measure_lowering_source,
};
