//! Runs compilation for the selected view, reports diagnostics, and prints
//! tokens, syntax, or semantic information.

use std::{
    fmt::Write as _,
    io::{
        self,
        Write,
    },
    path::Path,
};

use clap::Args;

use super::diagnostic_stream::DiagnosticStream;
use crate::{
    diagnostics::{
        ColorChoice as RenderColor,
        DiagnosticReporter,
    },
    headers::HeaderSearch,
    pipeline::{
        describe_token,
        parse_translation_unit,
        preprocess_with_diagnostics,
        with_preprocessor,
    },
    translation_phases::{
        Context,
        parsing::{
            InspectionOptions,
            ParsedTranslationUnit,
        },
    },
    util::bump::{
        ArenaString,
        Bump,
    },
};

/// Parses and analyzes the input, prints the views `output` asks for and
/// the diagnostics, and returns the number of errors.
pub(super) fn print_parser_output<'tu>(
    context: &mut Context<'tu>,
    source_filename: &Path,
    input_string: &'tu str,
    search: HeaderSearch<'_>,
    output: &ParserOutput,
) -> usize {
    let unit = parse_translation_unit(context, source_filename, input_string, search);
    // A lazy pass that met an AVX-512 name prints nothing; the unit is
    // compiled again (`driver/job.rs`).
    if context.restarts_for_lazy_headers() {
        return 0;
    }
    let semantic = (output.semantic_types || (!output.syntax_tree && !output.raw_syntax))
        .then(|| crate::pipeline::analyze_translation_unit(context, &unit));
    #[cfg(feature = "memory-trace")]
    crate::util::trace::checkpoint("analyzed");
    let reporter_arena = Bump::new();
    let mut reporter = DiagnosticReporter::new(
        &reporter_arena,
        context.tu_arena(),
        RenderColor::for_stderr(context.configuration.diagnostic_color()),
    );
    let stderr = &mut DiagnosticStream;
    expect_stderr(reporter.report_pending(context, stderr));

    if output.syntax_tree {
        let inspection = Bump::new();
        eprint!(
            "{}",
            unit.inspect(
                &inspection,
                context,
                InspectionOptions {
                    show_locations: output.syntax_locations,
                },
            )
        );
    }
    if output.raw_syntax {
        print_raw_syntax(&unit);
    }
    if let Some(semantic) = semantic
        && output.semantic_types
    {
        let inspection = Bump::new();
        eprint!(
            "{}",
            semantic.inspect(context, &inspection, output.syntax_locations)
        );
    }
    expect_stderr(reporter.finish(context, stderr));
    reporter.errors
}

/// Prints the preprocessed translation unit, each token after the
/// diagnostics its production reported, and returns the number of errors.
pub(super) fn print_preprocessor_output<'tu>(
    context: &mut Context<'tu>,
    source_filename: &Path,
    input_string: &'tu str,
    search: HeaderSearch<'_>,
) -> usize {
    let mut reporter_arena = Bump::new();
    let mut stderr = DiagnosticStream;
    print_preprocessor_output_in(
        context,
        source_filename,
        input_string,
        search,
        TokenOutput {
            out:            &mut stderr,
            reporter_arena: &mut reporter_arena,
            color:          RenderColor::for_stderr(context.configuration.diagnostic_color()),
        },
    )
}

/// Keeps only the diagnostic counts between token batches. Each batch's
/// folding state and copied locations are discarded before the next token.
/// Returns the number of errors.
pub(super) fn print_preprocessor_output_in<'tu>(
    context: &mut Context<'tu>,
    source_filename: &Path,
    input_string: &'tu str,
    search: HeaderSearch<'_>,
    TokenOutput {
        out,
        reporter_arena,
        color,
    }: TokenOutput<'_>,
) -> usize {
    let mut scratch = Bump::new();
    let items = with_preprocessor(
        context,
        source_filename,
        input_string,
        search,
        |preprocessor, context, _pp| preprocess_with_diagnostics(preprocessor, context),
    );
    if context.restarts_for_lazy_headers() {
        return 0;
    }
    let mut items = items.into_iter();
    let (mut errors, mut warnings, mut promoted) = (0, 0, 0);
    // An error limit, or a fatal error, ends the diagnostics of every later
    // batch too.
    let (mut fatal_reported, mut limit_reached) = (false, false);
    loop {
        let mut reporter = DiagnosticReporter::new(reporter_arena, context.tu_arena(), color);
        reporter.errors = errors;
        reporter.warnings = warnings;
        reporter.promoted = promoted;
        reporter.fatal_reported = fatal_reported;
        reporter.limit_reached = limit_reached;
        let token = loop {
            match items.next() {
                | Some(Err(error)) => reporter.report(&error, context),
                | Some(Ok(token)) => {
                    expect_stderr(reporter.flush(context, out));
                    break Some(token);
                },
                | None => {
                    expect_stderr(reporter.finish(context, out));
                    break None;
                },
            }
        };
        errors = reporter.errors;
        warnings = reporter.warnings;
        promoted = reporter.promoted;
        fatal_reported = reporter.fatal_reported;
        limit_reached = reporter.limit_reached;
        drop(reporter);
        // The reporter's copied locations and folding state are gone; only
        // counts survive, and no raw pointer into its arena is retained.
        reporter_arena.reset();
        match token {
            | Some(token) => {
                // The previous token description was written synchronously;
                // neither the token nor context borrows this scratch arena.
                scratch.reset();
                expect_stderr(writeln!(
                    out,
                    "{}",
                    describe_token(token, context, &scratch)
                ));
            },
            | None => break,
        }
    }
    errors
}

pub(super) struct TokenOutput<'a> {
    pub(super) out:            &'a mut dyn Write,
    pub(super) reporter_arena: &'a mut Bump,
    pub(super) color:          RenderColor,
}

/// Prints the whole syntax tree in Rust debug form to stderr, rendered in
/// an arena on a thread with a stack deep enough for deeply nested syntax.
#[expect(
    clippy::disallowed_methods,
    reason = "std's thread builder takes the name as a `String`; spawning the deep-stack thread \
              allocates in std anyway."
)]
fn print_raw_syntax(unit: &ParsedTranslationUnit<'_>) {
    let raw = unit.raw_debug();
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("raw-syntax".to_owned())
            .stack_size(RAW_SYNTAX_STACK_BYTES)
            .spawn_scoped(scope, move || {
                let arena = Bump::new();
                let mut text = ArenaString::new_in(&arena);
                _ = write!(text, "{raw:#?}");
                eprintln!("{text}");
            })
            .expect("the raw syntax thread starts")
            .join()
            .expect("raw syntax rendering finishes");
    });
}

#[derive(Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Clap owns independent inspection flags with explicit conflicts."
)]
pub(super) struct ParserOutput {
    /// Print resolved declarations, types, linkage and storage duration.
    #[clap(long, group = "located_view", conflicts_with_all = ["tokens", "syntax_tree", "raw_syntax"])]
    semantic_types:   bool,
    /// Print a deterministic, source-oriented C syntax tree.
    #[clap(long, group = "located_view", conflicts_with = "tokens")]
    syntax_tree:      bool,
    /// Include line and column locations in `--syntax-tree` or
    /// `--semantic-types` output.
    #[clap(long, requires = "located_view")]
    syntax_locations: bool,
    /// Print the raw syntax tree, in Rust debug form, for storage debugging.
    #[clap(long, conflicts_with = "tokens")]
    raw_syntax:       bool,
}

#[derive(Args)]
pub(super) struct CliOutput {
    /// Print preprocessor tokens instead of parser output.
    #[clap(long)]
    pub(super) tokens: bool,
    #[command(flatten)]
    pub(super) parser: ParserOutput,
}

/// Fails like `eprint!` when stderr cannot be written.
pub(super) fn expect_stderr(result: io::Result<()>) {
    if let Err(error) = result {
        panic!("failed printing to stderr: {error}");
    }
}

/// Stack reserved for rendering `--raw-syntax`. The derived `Debug` output
/// recurses once per nesting level of the tree, which the iterative parser
/// accepts far deeper than the main thread's stack allows. The stack is
/// reserved, not committed, so unused depth costs only address space.
const RAW_SYNTAX_STACK_BYTES: usize = 1 << 30;
