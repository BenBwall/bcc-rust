//! Folding, ordering, and rendering of the diagnostics one compilation
//! reports, for the CLI's output and the explorer.

use std::io::{
    self,
    Write,
};

use rustc_hash::FxBuildHasher;

use super::{
    ColorChoice as RenderColor,
    Diagnostic,
    Explanation,
    Renderer,
    ToDiagnostic,
    TreatedAsError,
    count_of,
    format_in,
};
use crate::{
    translation_phases::{
        Context,
        DiagnosticPhase,
        ErrorSeverity,
        GetSourceVectors,
        ReadingPosition,
        SourceVector,
        SourceVectors,
        TranslationError,
        preprocessing::{
            PreprocessorError,
            PreprocessorErrorType,
        },
        semantic_analysis::ReportOrder,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

/// Renders diagnostics to a caller's writer (stderr, for the CLI) and
/// summarizes them at the end, like `N errors and M warnings generated`.
///
/// The phases run one after the other, but the reporter writes their
/// diagnostics in the order of the places in the unit where they arose, as
/// Clang and GCC, which run them together, report them
/// ([`Self::order_source_runs`], `docs/design/diagnostic-order.md`).
///
/// An error reported at exactly the same place as an earlier error from the
/// same mistake is folded into it rather than printed again: a parser error
/// into the parser error just before it when no input was consumed between
/// them, otherwise into a lexing or preprocessing error at that place; a
/// preprocessing error into the preprocessing error just before it. The
/// parser and the preprocessor are considered separately. Only errors in the
/// input's syntax fold ([`TranslationError::may_fold`]): a semantic error, an
/// extension report or a warning made an error never does.
///
/// Pending diagnostics are built in the translation-unit arena (`'tu`). The
/// pending list, the folding map, and the locations live in the reporter's
/// own arena (`'r`). Parser mode keeps it for the whole compilation; token
/// mode resets it between flushed batches.
pub(crate) struct DiagnosticReporter<'r, 'tu> {
    arena:                     &'r Bump,
    /// Sees each diagnostic as it is rendered, with its text.
    observer:                  Option<&'r mut Observer<'r>>,
    diagnostics:               &'tu Bump,
    renderer:                  Renderer,
    pending:                   ArenaVec<'r, PendingDiagnostic<'r, 'tu>>,
    /// The parser diagnostic reported last: where it was folded or stored,
    /// and the input the parser had consumed by then.
    last_parser:               Option<(usize, usize)>,
    /// Where the preprocessing diagnostic reported last was folded or stored.
    last_other:                Option<usize>,
    /// The latest pending preprocessing error at each location.
    other_errors:              ArenaMap<'r, &'r [SourceVector], usize>,
    pub(crate) errors:         usize,
    pub(crate) warnings:       usize,
    /// A fatal diagnostic was written, so nothing further is.
    pub(crate) fatal_reported: bool,
    /// GCC's error limit ended the compilation after the error written
    /// last, so nothing further is written
    /// ([`crate::configuration::CompilerConfiguration::error_stop`]).
    pub(crate) limit_reached:  bool,
    /// A warning `cl`'s `/WX` made an error was written, after `cl`'s
    /// error C2220.
    treated_as_error:          bool,
    /// The warnings written as errors that GCC's format counts
    /// (`DK_WERROR`), which end its diagnostics with a line saying so.
    pub(crate) promoted:       usize,
}

/// What a compiler says about its own command line with each translation
/// unit it compiles, which bcc says with the unit's diagnostics: Clang's
/// front end warns about the warning options it does not know before
/// anything else and counts the warnings with the others, and GCC's
/// compiler notes the `-Wno-` options it did not recognize after the
/// others, only when there were others.
#[derive(Debug, Default)]
pub(crate) struct CommandLineDiagnostics<'tu> {
    /// Clang's warnings, each message ending with its `[-W…]`, at the
    /// severity the options give it; the first reporter of the unit takes
    /// them.
    pub(crate) leading:      std::cell::Cell<&'tu [(ErrorSeverity, &'tu str)]>,
    /// GCC's unrecognized `-Wno-` options, in command-line order.
    pub(crate) unrecognized: &'tu [&'tu str],
    /// How many of [`Self::leading`] are errors, which leave the unit
    /// without code.
    pub(crate) errors:       usize,
}

impl<'r, 'tu> DiagnosticReporter<'r, 'tu> {
    pub(crate) fn report(&mut self, error: &TranslationError<'_>, context: &mut Context<'_>) {
        let source = error.source_vectors(context);
        // Folded parser recovery keeps spelling provenance so its secondary
        // ranges remain relative to the preprocessing error it joins.
        let diagnostic = error.diagnostic_in(context, source, self.diagnostics);
        let location = context.get_source_vectors(source);
        let tcc = context.configuration.diagnostic_format()
            == crate::configuration::DiagnosticFormat::Tcc;
        // TCC reports in one pass, so a semantic warning `-Werror` makes an
        // error keeps its place among the others: TCC stops at the first
        // error in the unit, whichever phase reports it.
        let warning = diagnostic.severity == ErrorSeverity::Warning
            || (tcc && is_semantic(error) && error.group().is_some());
        let phase = diagnostic_phase(error, context);
        // Where the diagnostic arose, in the file it names: the parser's
        // token, or the place, the closing brace or the unit's end that
        // semantic analysis reports it at.
        let place = match error {
            | TranslationError::Parsing(error) => error.ordering_location,
            | _ => match report_order(error) {
                | ReportOrder::AtSite
                | ReportOrder::Reached(_)
                | ReportOrder::ReadAt(_)
                | ReportOrder::AfterRead(_)
                | ReportOrder::SiteAtUnitEnd
                | ReportOrder::AtOwnPlace
                | ReportOrder::AtMainFileEnd => location
                    .first()
                    .map(|source| (source.source_file_index, source.index)),
                | ReportOrder::After(token) | ReportOrder::FunctionEnd { place: token, .. } =>
                    context
                        .get_source_vectors(token)
                        .first()
                        .map(|source| (source.source_file_index, source.index)),
                | ReportOrder::UnitEnd => location
                    .first()
                    .map(|source| (source.source_file_index, u32::MAX)),
            },
        };
        // An unclosed conditional is found at the end of its file, which is
        // where the compilers report it.
        let place = match error.unclassified() {
            | TranslationError::Preprocessing(PreprocessorError {
                error_type: PreprocessorErrorType::MoreIfDirectivesThanEndifDirectives,
                ..
            }) => place.map(|(file, offset)| {
                let end = context
                    .source_text(file)
                    .and_then(|text| u32::try_from(text.len()).ok());
                (file, end.unwrap_or(offset))
            }),
            | _ => place,
        };
        // The lexer's diagnostics, made for a whole file when it is opened.
        let lexical = matches!(
            error.unclassified(),
            TranslationError::InitialProcessing(_) | TranslationError::PreprocessorTokenizining(_)
        );
        // Within their phase, the errors of semantic analysis and the
        // parser's extension errors keep the order they were found in, and so
        // do the preprocessor's, which come in the order it read the unit;
        // the lexer's are placed by where they are.
        let ordering_location = place.filter(|_| match phase {
            | DiagnosticPhase::Preprocessing => lexical,
            | _ => warning || matches!(error, TranslationError::Parsing(_)),
        });
        // TCC reports as it reads, in one pass, so the warnings of one line
        // come in the order it compiles them, which semantic analysis
        // follows, rather than in the order of the places they point at:
        // `return c ? p : q;` reports the conditional's mismatch before the
        // conversion the `return` makes, whose range starts first. A line
        // that also has a warning of the other phases keeps the order of
        // places ([`Self::order_source_runs`]).
        let tcc_line = ordering_location
            .filter(|_| {
                warning
                    && tcc
                    && matches!(
                        report_order(error),
                        ReportOrder::AtSite | ReportOrder::AfterRead(_)
                    )
            })
            .map(|(file, index)| {
                let line_start = context
                    .source_text(file)
                    .and_then(|text| text.get(..index as usize))
                    .and_then(|before| before.rfind('\n'))
                    .map_or(0, |newline| newline + 1);
                (
                    u32::try_from(line_start).unwrap_or(index),
                    is_semantic(error),
                )
            });
        let (parser, consumed) = match error {
            | TranslationError::Parsing(error) => (true, error.consumed_tokens),
            | _ => (false, 0),
        };
        let foldable = error.may_fold();
        let empty_translation_unit =
            matches!(error, TranslationError::Parsing(error) if error.is_empty_translation_unit());
        let target =
            if diagnostic.severity == ErrorSeverity::Error && foldable && !location.is_empty() {
                self.fold_target(parser.then_some(consumed), empty_translation_unit, location)
                    // A file read twice puts two mistakes at one place.
                    .filter(|&index| {
                        self.pending[index]
                            .diagnostic
                            .reading
                            .is_none_or(|reading| context.same_reading(reading, source))
                    })
            } else {
                None
            };
        let index = if let Some(index) = target {
            self.pending[index].diagnostic.absorb(diagnostic, context);
            index
        } else {
            let location: &'r [SourceVector] =
                self.arena.alloc_slice_fill_iter(location.iter().cloned());
            let diagnostic = if parser {
                let primary = context.file_location(source);
                if primary == source {
                    diagnostic
                } else {
                    error.diagnostic_in(context, primary, self.diagnostics)
                }
            } else {
                diagnostic
            };
            let mut diagnostic = diagnostic;
            diagnostic.reading = diagnostic.reading.or(Some(source));
            if !parser && diagnostic.severity == ErrorSeverity::Error && !location.is_empty() {
                _ = self.other_errors.insert(location, self.pending.len());
            }
            self.pending.push(PendingDiagnostic {
                diagnostic,
                location,
                ordering_location,
                place,
                phase,
                // The parser's reports of the end of an input the error
                // limit cut short come after everything it reports.
                kind: if lexical {
                    PendingKind::Lexical
                } else if report_order(error) == ReportOrder::AtOwnPlace {
                    PendingKind::OwnPlace
                } else if context.input_cut_at_error_limit
                    && matches!(error, TranslationError::Parsing(error) if error.found.is_none())
                {
                    PendingKind::AtCutEnd
                } else {
                    PendingKind::Ordinary
                },
                // A preprocessing diagnostic arose after the last token the
                // preprocessor had handed on, wherever it points; a semantic
                // one once its construct was read.
                after: match report_order(error) {
                    | _ if phase == DiagnosticPhase::Preprocessing =>
                        context.output_position_at(source),
                    | ReportOrder::AtSite => construct_end(error, context),
                    | ReportOrder::AfterRead(value) =>
                        construct_end(error, context).max(context.range_end_position(value)),
                    | _ => None,
                },
                // One Clang reports on leaving a scope, once the next token
                // was read; one GCC places before the name it reports once
                // it has read the name.
                report_at: match report_order(error) {
                    | ReportOrder::Reached(closing) | ReportOrder::FunctionEnd { closing, .. } =>
                        Some(context.position_after(closing).unwrap_or(UNIT_END)),
                    | ReportOrder::ReadAt(token) => context.token_position(token),
                    | ReportOrder::SiteAtUnitEnd | ReportOrder::UnitEnd => Some(UNIT_END),
                    | ReportOrder::AtMainFileEnd =>
                        Some(context.main_file_end().unwrap_or(UNIT_END)),
                    | _ => None,
                },
                position: None,
                merged: (0, 0),
                rank: (0, 0),
                // Clang's reports after the unit come in the order of
                // their places.
                ties_by_place: report_order(error) == ReportOrder::SiteAtUnitEnd,
                tcc_line,
                sequence: self.pending.len(),
                foldable,
                preserve_empty_translation_unit: matches!(
                    error,
                    TranslationError::Preprocessing(error)
                        if matches!(error.error_type, PreprocessorErrorType::UnterminatedHeaderName('>'))
                ),
            });
            self.pending.len() - 1
        };
        if parser {
            self.last_parser = Some((index, consumed));
        } else {
            self.last_other = Some(index);
        }
    }

    /// Reports an error found after semantic analysis, such as a construct
    /// lowering does not handle, at `source` (or at no place, for the whole
    /// unit). Such errors never fold into another diagnostic.
    pub(crate) fn report_late(
        &mut self,
        error: &dyn ToDiagnostic,
        source: Option<SourceVectors>,
        context: &Context<'_>,
    ) {
        let diagnostic = error.diagnostic_in(context, source.unwrap_or_default(), self.diagnostics);
        self.pending.push(PendingDiagnostic {
            diagnostic,
            location: &[],
            ordering_location: None,
            place: None,
            phase: DiagnosticPhase::Semantic,
            kind: PendingKind::Ordinary,
            after: None,
            report_at: None,
            position: None,
            merged: (0, 0),
            rank: (0, 0),
            ties_by_place: false,
            tcc_line: None,
            sequence: self.pending.len(),
            foldable: false,
            preserve_empty_translation_unit: false,
        });
    }

    /// Renders and counts every pending diagnostic. Later errors can no
    /// longer fold into them, so the folding targets are forgotten.
    pub(crate) fn flush(&mut self, context: &Context<'_>, out: &mut dyn Write) -> io::Result<()> {
        self.last_parser = None;
        self.last_other = None;
        self.other_errors.clear();
        // TCC stops compiling at the first error, as GCC's `-Wfatal-errors`
        // does, so nothing follows it.
        let stops_at_error = context.configuration.diagnostic_format()
            == crate::configuration::DiagnosticFormat::Tcc
            || context.configuration.fatal_errors();
        let leading = context.command_line.leading.take();
        if !leading.is_empty() {
            let pending = std::mem::replace(&mut self.pending, ArenaVec::new_in(self.arena));
            self.pending
                .extend(leading.iter().map(|&(severity, message)| {
                    PendingDiagnostic {
                        diagnostic: Explanation::new(
                            self.diagnostics,
                            self.diagnostics.alloc_str(message),
                        )
                        .option_suffix()
                        .at(severity, SourceVectors::default()),
                        location: &[],
                        ordering_location: None,
                        place: None,
                        phase: DiagnosticPhase::Preprocessing,
                        kind: PendingKind::Ordinary,
                        after: None,
                        report_at: None,
                        position: None,
                        merged: (0, 0),
                        rank: (0, 0),
                        ties_by_place: false,
                        tcc_line: None,
                        sequence: 0,
                        foldable: false,
                        preserve_empty_translation_unit: false,
                    }
                }));
            self.pending.extend(pending);
        }
        let gcc = context.configuration.diagnostic_format()
            == crate::configuration::DiagnosticFormat::Gcc;
        let errors_fatal = context.configuration.errors_fatal();
        let error_stop = context.configuration.error_stop();
        for PendingDiagnostic { mut diagnostic, .. } in self.pending.drain(..) {
            // Clang's `-Wfatal-errors` leaves an error a pragma made one
            // (`DiagnosticIDs::getDiagnosticSeverity`).
            if errors_fatal
                && diagnostic.severity == ErrorSeverity::Error
                && !diagnostic.fatal
                && !diagnostic.pragma_mapped
            {
                diagnostic.fatal = true;
            }
            // Clang's fatal error names the warning option alone, without
            // the `-Werror` it writes for an error
            // (`printDiagnosticOptions` in `TextDiagnosticPrinter.cpp`).
            if diagnostic.fatal
                && diagnostic.option_suffix
                && let Some(at) = diagnostic.message.rfind(" [-Werror,-W")
            {
                let message = diagnostic.message;
                diagnostic.message = format_in!(
                    self.diagnostics,
                    "{} [{}",
                    &message[..at],
                    &message[at + " [-Werror,".len()..]
                );
            }
            // A warning no option names, then, names nothing.
            if diagnostic.fatal
                && context.configuration.diagnostic_format()
                    == crate::configuration::DiagnosticFormat::Clang
                && let Some(message) = diagnostic.message.strip_suffix(" [-Werror]")
            {
                diagnostic.message = message;
            }
            if diagnostic.severity == ErrorSeverity::Warning
                && context.configuration.suppress_warnings()
            {
                continue;
            }
            // Clang's `fatal` ends the compilation, counts and all, and so
            // does the error limit.
            if self.fatal_reported || self.limit_reached {
                continue;
            }
            // GCC reads an overlong `-fmax-errors=` as the largest
            // `unsigned`, which its signed check takes for -1, so it stops
            // before the first diagnostic of any kind (`check_max_errors`),
            // with a failing status.
            if error_stop.is_some_and(|stop| !stop.replaced && stop.limit == u32::MAX as usize) {
                self.limit_reached = true;
                self.errors = self.errors.max(1);
                continue;
            }
            let stopped = stops_at_error && self.errors != 0;
            // The error the limit stops at: Clang writes its fatal error in
            // its place, GCC writes it and stops after it.
            let stopping = error_stop.filter(|stop| {
                !stopped
                    && diagnostic.severity == ErrorSeverity::Error
                    && self.errors + 1 == stop.stopping_error
            });
            // Clang replaces only an error, never a fatal error of its own,
            // such as a missing header, which counts and ends the unit
            // (`DiagnosticIDs::ProcessDiag` checks for `Error`).
            // bcc's own format reports a missing header as an ordinary
            // error; at the limit it stands for Clang's fatal one.
            let replaced = stopping.is_some_and(|stop| stop.replaced);
            if replaced && !diagnostic.fatal && !diagnostic.ends_unit_in_clang {
                diagnostic = too_many_errors(self.diagnostics, context);
            }
            // What `-Wfatal-errors` or TCC's first error left unwritten ends
            // nothing: GCC then says that option ended the compilation.
            if !stopped {
                self.limit_reached = stopping.is_some_and(|stop| !stop.replaced);
                self.fatal_reported =
                    diagnostic.fatal || (replaced && diagnostic.ends_unit_in_clang);
            }
            match diagnostic.severity {
                | ErrorSeverity::Error => self.errors += 1,
                | ErrorSeverity::Warning => self.warnings += 1,
            }
            if stopped {
                continue;
            }
            // `cl` announces only a unit's first such warning, and none after
            // an error it reported (this one is counted already); its code
            // generator announces each of its own.
            if diagnostic.treated_as_error != TreatedAsError::No && !diagnostic.back_end {
                diagnostic.treated_as_error = if self.treated_as_error || self.errors > 1 {
                    TreatedAsError::Later
                } else {
                    TreatedAsError::First
                };
                self.treated_as_error = true;
            }
            if gcc && diagnostic.severity == ErrorSeverity::Error && diagnostic.option_suffix {
                let message = diagnostic.message;
                if message.ends_with(" [-Werror]") || message.contains(" [-Werror=") {
                    self.promoted += 1;
                }
            }
            let text = self.renderer.render_text(&diagnostic, context);
            if let Some(observer) = &mut self.observer {
                observer(&diagnostic, text, context);
            }
            out.write_all(text.as_bytes())?;
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self, context: &Context<'_>, out: &mut dyn Write) -> io::Result<()> {
        self.flush(context, out)?;
        let gcc = context.configuration.diagnostic_format()
            == crate::configuration::DiagnosticFormat::Gcc;
        // A phase stops early at the error limit only once the errors it
        // queued are sure to reach the stopping error here
        // (`Context::stop_at_error_limit`).
        debug_assert!(
            !(context.stopped_at_error_limit
                || context.input_cut_at_error_limit
                || context.diagnostics_dropped_at_error_limit)
                || self.fatal_reported
                || self.limit_reached
                || context.configuration.fatal_errors()
                || context.configuration.diagnostic_format()
                    == crate::configuration::DiagnosticFormat::Tcc
                || self.errors == 0,
            "a phase stopped at the error limit before the reporter reached it"
        );
        let terminated = (context.configuration.fatal_errors() || (gcc && self.fatal_reported))
            && self.errors != 0;
        if let Some(stop) = context.configuration.error_stop()
            && self.limit_reached
            && !terminated
        {
            // GCC ends there, without its closing lines
            // (`diagnostic_context::check_max_errors` exits).
            writeln!(
                out,
                "compilation terminated due to -fmax-errors={}.",
                stop.limit
            )?;
            return Ok(());
        }
        if terminated {
            // GCC names `-Wfatal-errors` when it, not a fatal error, ends
            // the compilation (`diagnostic_context::action_after_output`).
            writeln!(
                out,
                "{}",
                if gcc && !self.fatal_reported {
                    "compilation terminated due to -Wfatal-errors."
                } else {
                    "compilation terminated."
                }
            )?;
        }
        if gcc {
            self.finish_gcc(context, out, terminated)?;
        }
        // GCC, MSVC and TCC print no summary, and Clang prints it only with
        // its snippets (`CompilerInstance::printDiagnosticStats` checks
        // `ShowCarets`), warnings first.
        let format = context.configuration.diagnostic_format();
        let clang = format == crate::configuration::DiagnosticFormat::Clang;
        if matches!(
            format,
            crate::configuration::DiagnosticFormat::Gcc
                | crate::configuration::DiagnosticFormat::Msvc { .. }
                | crate::configuration::DiagnosticFormat::Tcc
        ) || (clang && !context.configuration.diagnostic_presentation().caret)
        {
            return Ok(());
        }
        let errors = count_of(self.errors, "error");
        let warnings = count_of(self.warnings, "warning");
        match (self.errors, self.warnings) {
            | (0, 0) => Ok(()),
            | (_, 0) => writeln!(out, "{errors} generated."),
            | (0, _) => writeln!(out, "{warnings} generated."),
            | _ if clang => writeln!(out, "{warnings} and {errors} generated."),
            | _ => writeln!(out, "{errors} and {warnings} generated."),
        }
    }

    /// GCC's last lines for a translation unit. Unless an error ended the
    /// compilation, a note for each `-Wno-` option it did not recognize,
    /// last first, when it reported anything (`print_ignored_options` in
    /// `opts-global.cc`), at top level; then whether `-Werror` or a
    /// `-Werror=` made the warnings it wrote as errors so
    /// (`diagnostic_context::finish`).
    fn finish_gcc(
        &self,
        context: &Context<'_>,
        out: &mut dyn Write,
        terminated: bool,
    ) -> io::Result<()> {
        let unrecognized = context.command_line.unrecognized;
        if !terminated && self.errors + self.warnings != 0 && !unrecognized.is_empty() {
            if self.renderer.leave_gcc_function() {
                writeln!(out, "At top level:")?;
            }
            for option in unrecognized.iter().rev() {
                writeln!(
                    out,
                    "cc1: note: unrecognized command-line option '{option}' may have been \
                     intended to silence earlier diagnostics"
                )?;
            }
        }
        if self.promoted != 0 {
            writeln!(
                out,
                "cc1: {} warnings being treated as errors",
                if context.configuration.warnings_are_errors() {
                    "all"
                } else {
                    "some"
                }
            )?;
        }
        Ok(())
    }

    /// The pending error that a foldable error at `location` folds into. A
    /// parser error, which `parser_consumed` gives the input consumed before,
    /// folds into the parser error just before it when nothing was consumed
    /// between them, or else into a preprocessing error at that place; any
    /// other error folds into the preprocessing error just before it.
    fn fold_target(
        &self,
        parser_consumed: Option<usize>,
        empty_translation_unit: bool,
        location: &[SourceVector],
    ) -> Option<usize> {
        let Some(consumed) = parser_consumed else {
            return self
                .last_other
                .filter(|&index| self.pending[index].absorbs(location));
        };
        self.last_parser
            .filter(|&(index, last_consumed)| {
                last_consumed == consumed && self.pending[index].absorbs(location)
            })
            .map(|(index, _)| index)
            .or_else(|| {
                self.other_errors.get(location).copied().filter(|&index| {
                    self.pending[index].absorbs(location)
                        && !(empty_translation_unit
                            && self.pending[index].preserve_empty_translation_unit)
                })
            })
    }

    /// Reports every pending diagnostic of a parsed translation unit, in
    /// source order, and writes them to `out`.
    pub(crate) fn report_pending(
        &mut self,
        context: &mut Context<'_>,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        while let Some(error) = context.pop_pending_error() {
            self.report(&error, context);
        }
        self.order_source_runs(context);
        self.flush(context, out)
    }

    /// Puts the pending diagnostics in the order the imitated compiler
    /// reports them, which reads the unit once with all its phases
    /// together: by the place in the unit, as it was read, where each arose
    /// ([`ReadingPosition`]). Each phase keeps its own order, in which runs
    /// of placed diagnostics are ordered by place: the parser's lookahead
    /// can fetch a warning beyond its current error, and the preprocessor
    /// lexes a file whole when it opens it. Unplaced diagnostics and the
    /// errors of semantic analysis stay where their phase reported them
    /// ([`Self::order_phase_runs`]). The phases are then merged by place,
    /// earlier phases first at one place ([`Self::merge_phases`]). Runs after
    /// folding and before the error limit and fatal errors stop the output,
    /// so those stop where the imitated compiler stops. Must be followed by
    /// [`Self::flush`], since the pending indices that folding remembers no
    /// longer hold.
    fn order_source_runs(&mut self, context: &Context<'_>) {
        // Under TCC's format, a line whose warnings all come from semantic
        // analysis orders them as they were reported.
        let mut mixed_lines = ArenaMap::with_hasher_in(FxBuildHasher, self.arena);
        for pending in &self.pending {
            if let (Some((file, _)), Some((line, semantic))) =
                (pending.ordering_location, pending.tcc_line)
            {
                *mixed_lines.entry((file, line)).or_insert(false) |= !semantic;
            }
        }
        for pending in &mut self.pending {
            if let (Some((file, _)), Some((line, true))) =
                (pending.ordering_location, pending.tcc_line)
                && mixed_lines.get(&(file, line)) == Some(&false)
            {
                pending.ordering_location = Some((file, line));
                pending.place = Some((file, line));
            }
        }
        self.place_in_unit(context);
        self.merge_phases();
    }

    /// Finds where in the unit, as it was read, each pending diagnostic
    /// arose: its place in the reading of its file that holds it, the last
    /// of its phase's earlier diagnostics or the preprocessor's output then
    /// telling the readings of a file read twice apart.
    fn place_in_unit(&mut self, context: &Context<'_>) {
        let mut last: [Option<ReadingPosition>; 3] = [None; 3];
        for pending in &mut self.pending {
            let phase = pending.phase as usize;
            let preprocessing = pending.phase == DiagnosticPhase::Preprocessing;
            let reading = pending.diagnostic.reading.unwrap_or_default();
            let position = pending.place.and_then(|(file, offset)| {
                if offset == u32::MAX {
                    return Some(UNIT_END);
                }
                // A directive's diagnostic is in the reading it was queued
                // in, though its place lies past an `#include` that ends it.
                if preprocessing
                    && let Some(position) = context.queued_reading_position(reading, file, offset)
                {
                    return Some(position);
                }
                // One placed by its own report point takes no hint from the
                // diagnostics queued before it.
                let hint = if preprocessing {
                    pending.after.or(last[phase])
                } else if pending.independent() {
                    None
                } else {
                    last[phase]
                };
                context.reading_position(reading, file, offset, hint)
            });
            if let Some(position) = position.filter(|&position| position != UNIT_END)
                && (preprocessing || !pending.independent())
            {
                last[phase] = Some(position);
            }
            pending.position = if pending.kind == PendingKind::AtCutEnd {
                Some(UNIT_END)
            } else if preprocessing {
                // Placed among the preprocessor's own diagnostics no earlier
                // than its output had come.
                match (position, pending.after) {
                    | (Some(position), Some(after)) => Some(position.max(after)),
                    | (position, after) => position.or(after),
                }
            } else {
                position
            };
            if pending.kind == PendingKind::OwnPlace {
                pending.report_at = pending.position;
            }
        }
    }

    /// Merges the phases' diagnostics by place, keeping each phase's order.
    ///
    /// The rule: walking each phase's diagnostics in the order it queued
    /// them, a diagnostic placed by its own report point (the lexer's, or
    /// one with a [`ReportOrder`] report point, or at its own place) is
    /// merged at that point and nowhere else, and the walk skips it. Every
    /// other diagnostic is merged no earlier than its phase's diagnostics
    /// walked before it (a running maximum over their places, and over the
    /// ends of what they are about), and runs of those that have a place
    /// are ordered by place first. So where a diagnostic is merged depends
    /// only on itself and on what its phase queued before it, outside the
    /// independent ones: an early stop that leaves out what a phase would
    /// have queued later changes nothing it kept, and each phase queues all
    /// but the independent diagnostics in the order it read the unit. At one
    /// place an earlier phase comes first, and then the phase's own order.
    fn merge_phases(&mut self) {
        let mut reached: [ReadingPosition; 3] = [(0, 0); 3];
        let mut run = ArenaVec::new_in(self.arena);
        let mut run_phase = None;
        for index in 0..=self.pending.len() {
            // What the walk needs of the next diagnostic: whether it stands
            // alone, whether it has a place to be ordered by in its run,
            // and its phase.
            let next = self.pending.get(index).map(|pending| {
                (
                    pending.independent(),
                    pending.ordering_location.is_some() && pending.position.is_some(),
                    pending.phase,
                )
            });
            if let Some((true, _, phase)) = next {
                let pending = &mut self.pending[index];
                let own = pending.position.unwrap_or(reached[phase as usize]);
                pending.merged = pending.report_at.map_or(own, |at| at.max(own));
                pending.rank = (index, 0);
                continue;
            }
            let sortable = next.is_some_and(|(_, sortable, _)| sortable);
            if (!sortable || next.map(|(_, _, phase)| phase) != run_phase) && !run.is_empty() {
                self.close_run(&mut run, &mut reached);
            }
            let Some((_, _, phase)) = next else {
                break;
            };
            if sortable {
                run.push(index);
                run_phase = Some(phase);
                continue;
            }
            run_phase = None;
            let pending = &mut self.pending[index];
            let reach = &mut reached[phase as usize];
            if let Some(position) = pending.position {
                *reach = (*reach).max(position);
            }
            if let Some(after) = pending.after {
                *reach = (*reach).max(after);
            }
            pending.merged = *reach;
            pending.rank = (index, 0);
        }
        self.pending.sort_unstable_by_key(|diagnostic| {
            (
                diagnostic.merged,
                diagnostic.phase,
                diagnostic.position.filter(|_| diagnostic.ties_by_place),
                diagnostic.rank,
            )
        });
    }

    /// Orders a run of one phase's placed diagnostics, the pending indices
    /// `run`, by place, those at one place in the order they were reported,
    /// and merges each no earlier than the phase's diagnostics before it.
    fn close_run(&mut self, run: &mut ArenaVec<'r, usize>, reached: &mut [ReadingPosition; 3]) {
        let pending = &self.pending;
        run.sort_unstable_by_key(|&index| (pending[index].position, pending[index].sequence));
        let start = run.iter().copied().min().unwrap_or_default();
        for (order, &index) in run.iter().enumerate() {
            let pending = &mut self.pending[index];
            let reach = &mut reached[pending.phase as usize];
            if let Some(position) = pending.position {
                *reach = (*reach).max(position);
            }
            if let Some(after) = pending.after {
                *reach = (*reach).max(after);
            }
            pending.merged = *reach;
            pending.rank = (start, order + 1);
        }
        run.clear();
    }

    pub(crate) fn new(arena: &'r Bump, diagnostics: &'tu Bump, color: RenderColor) -> Self {
        Self {
            arena,
            observer: None,
            diagnostics,
            renderer: Renderer::new(color),
            pending: ArenaVec::new_in(arena),
            last_parser: None,
            last_other: None,
            other_errors: ArenaMap::with_hasher_in(FxBuildHasher, arena),
            errors: 0,
            warnings: 0,
            fatal_reported: false,
            limit_reached: false,
            treated_as_error: false,
            promoted: 0,
        }
    }
}

/// Clang's fatal error in place of the error after its error limit
/// (`diag::fatal_too_many_errors`), counted as an error.
fn too_many_errors<'tu>(diagnostics: &'tu Bump, context: &Context<'_>) -> Diagnostic<'tu> {
    let message = if context.configuration.diagnostic_presentation().option_names {
        "too many errors emitted, stopping now [-ferror-limit=]"
    } else {
        "too many errors emitted, stopping now"
    };
    let mut diagnostic =
        Explanation::new(diagnostics, message).at(ErrorSeverity::Error, SourceVectors::default());
    diagnostic.fatal = true;
    diagnostic
}

/// Where the unit ends, after every place in it.
const UNIT_END: ReadingPosition = (u32::MAX, u32::MAX);

/// The phase that reported `error`: its kind says so, but for the
/// extension diagnostics every phase reports, which the queue's order tells
/// apart ([`Context::popped_phase`]).
fn diagnostic_phase(error: &TranslationError<'_>, context: &Context<'_>) -> DiagnosticPhase {
    match error.unclassified() {
        | TranslationError::InitialProcessing(_)
        | TranslationError::PreprocessorTokenizining(_)
        | TranslationError::Preprocessing(_) => DiagnosticPhase::Preprocessing,
        | TranslationError::Parsing(_) => DiagnosticPhase::Parsing,
        | TranslationError::Semantic(_) => DiagnosticPhase::Semantic,
        | TranslationError::Extension(_) | TranslationError::Classified(_) =>
            context.popped_phase(),
    }
}

/// Where the last token of what a semantic diagnostic is about was read:
/// Clang analyzes a construct once it has parsed it, after whatever the
/// preprocessor reported within it, such as an initializer's string
/// concatenation.
fn construct_end(error: &TranslationError<'_>, context: &Context<'_>) -> Option<ReadingPosition> {
    let TranslationError::Semantic(error) = error.unclassified() else {
        return None;
    };
    [
        error.source_vectors,
        error.highlights[0],
        error.highlights[1],
    ]
    .into_iter()
    .filter(|range| range.length() != 0)
    .filter_map(|range| context.range_end_position(range))
    .max()
}

/// Whether semantic analysis reported `error`.
fn is_semantic(error: &TranslationError<'_>) -> bool {
    match error {
        | TranslationError::Semantic(_) => true,
        | TranslationError::Classified(classified) => is_semantic(classified.error),
        | _ => false,
    }
}

/// Where a diagnostic falls among the others: some of GCC's semantic warnings
/// come after the place they name.
fn report_order(error: &TranslationError<'_>) -> ReportOrder {
    match error {
        | TranslationError::Semantic(error) => error.order,
        | TranslationError::Classified(classified) => report_order(classified.error),
        | _ => ReportOrder::AtSite,
    }
}

/// Receives each rendered diagnostic, for callers that keep diagnostics
/// rather than print them.
pub(crate) type Observer<'r> = dyn FnMut(&Diagnostic<'_>, &str, &Context<'_>) + 'r;

impl<'r> DiagnosticReporter<'r, '_> {
    /// Also hands each diagnostic to `observer` as it is rendered.
    pub(crate) fn observed(mut self, observer: &'r mut Observer<'r>) -> Self {
        self.observer = Some(observer);
        self
    }
}

/// One diagnostic awaiting rendering, with any later errors folded in.
struct PendingDiagnostic<'r, 'tu> {
    diagnostic: Diagnostic<'tu>,
    location: &'r [SourceVector],
    /// Its place among its own phase's diagnostics, a physical file and byte
    /// offset; `None` keeps it where its phase reported it.
    ordering_location: Option<(u32, u32)>,
    /// Where it arose, a physical file and byte offset (`u32::MAX` for the
    /// end of the unit), which places it among the other phases'.
    place: Option<(u32, u32)>,
    phase: DiagnosticPhase,
    kind: PendingKind,
    /// For a preprocessing diagnostic, how far the preprocessor's output had
    /// come when it was queued ([`Context::output_position_at`]); for a
    /// semantic one, where its construct ends. It and its phase's later
    /// diagnostics are placed no earlier.
    after: Option<ReadingPosition>,
    /// Where a diagnostic reported later than its phase's others was
    /// reported: a scope's or a function's end, or a name read. It alone is
    /// placed no earlier ([`ReportOrder::Reached`], [`ReportOrder::ReadAt`]).
    report_at: Option<ReadingPosition>,
    /// Its place in the unit as it was read, once ordering finds it.
    position: Option<ReadingPosition>,
    /// The place it is merged at among the other phases'
    /// ([`DiagnosticReporter::merge_phases`]).
    merged: ReadingPosition,
    /// Its order among diagnostics merged at one place: the first queue
    /// position of its run and its place in the run.
    rank: (usize, usize),
    /// Among those merged at one place, ordered by its own place before the
    /// order its phase reported it in ([`ReportOrder::SiteAtUnitEnd`]).
    ties_by_place: bool,
    /// Under TCC's format, a warning's line, by where it starts, and whether
    /// semantic analysis reported it.
    tcc_line: Option<(u32, bool)>,
    /// Its place among the pending diagnostics when it was reported, which
    /// keeps the order of diagnostics at one location stable.
    sequence: usize,
    /// Whether errors at the same place may be folded into this one.
    foldable: bool,
    /// An unclosed angle header and an empty translation unit remain two
    /// separate diagnostics even when they point at the same EOF position.
    preserve_empty_translation_unit: bool,
}

/// What sets a pending diagnostic apart in ordering.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingKind {
    Ordinary,
    /// The lexer's, made for a whole file when it was opened: placed by its
    /// own place.
    Lexical,
    /// A parser report of the end of an input the error limit cut short.
    AtCutEnd,
    /// Reported at its own place, wherever its phase queued it
    /// ([`ReportOrder::AtOwnPlace`]).
    OwnPlace,
}

impl PendingDiagnostic<'_, '_> {
    /// Whether it is placed by its own report point alone
    /// ([`DiagnosticReporter::merge_phases`]).
    fn independent(&self) -> bool {
        self.report_at.is_some()
            || self.kind == PendingKind::OwnPlace
            || (self.kind == PendingKind::Lexical && self.position.is_some())
    }

    fn absorbs(&self, location: &[SourceVector]) -> bool {
        self.foldable
            && self.diagnostic.severity == ErrorSeverity::Error
            && self.location == location
    }
}
