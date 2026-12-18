//! Queues phase errors and keeps their source ranges valid until reporting.
//! Tokenizer errors can be withdrawn when include handling has interpreted
//! the same source as a quoted header name.
//!
//! C99: required diagnostics, §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
//! Error creation remains the responsibility of each translation phase.

use super::Context;
use crate::{
    configuration::DiagnosticGroup,
    translation_phases::{
        ErrorSeverity,
        GetSeverity,
        GetSourceVectors,
        ReadingPosition,
        TranslationError,
        initial_processing::InitialProcessorError,
        parsing::ParserError,
        preprocessing::PreprocessorError,
        preprocessor_tokenizer::PreprocessorTokenizerError,
        provenance::{
            SourceArena,
            SourceVector,
            SourceVectors,
        },
    },
    util::bump::ArenaQueue,
};

impl<'tu> Context<'tu> {
    #[cold]
    #[inline(never)]
    pub(crate) fn parser_error(&mut self, error: ParserError<'tu>) {
        if self.withholds(error.severity, false, error.source_vectors) {
            return;
        }
        self.pending_errors
            .push_back(TranslationError::Parsing(error));
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn preprocessor_error(&mut self, error: PreprocessorError<'tu>) {
        // GCC and Clang emit a `#warning` message even in a system header.
        if !matches!(
            error.error_type,
            super::super::preprocessing::PreprocessorErrorType::WarningDirective(_)
        ) && self.withholds(
            error.severity(),
            error.error_type.is_extension(),
            error.source_vectors,
        ) {
            return;
        }
        let source = error.source_vectors;
        let error = TranslationError::Preprocessing(error);
        // A group that is off there reports nothing; `-Wno-cpp` silences
        // `#warning` even where a system header would not.
        if let Some(group) = error.group()
            && self
                .configuration_at(source)
                .diagnostic_severity(group)
                .is_none()
        {
            return;
        }
        self.classified_error(source, error);
    }

    /// Records the stretch of source being read for each diagnostic queued
    /// since the last call, which says which reading of a file read more
    /// than once it is in when no parser token's order can (see
    /// [`Self::reading_segment`]). Every producer queues into
    /// `pending_errors`, some through a borrow of that queue alone, so the
    /// queue is read here rather than at each producer: before the stretch
    /// being read changes, before compaction drops the preprocessor's
    /// ranges, and before diagnostics leave the queue. A range in the
    /// preprocessor's arena was formed while that stretch was read; the
    /// parser's ranges say where they were read themselves.
    #[inline]
    pub(super) fn record_readings(&mut self) {
        if self.recorded_errors < self.pending_errors.len() {
            self.record_readings_from(self.recorded_errors);
        }
    }

    #[cold]
    #[inline(never)]
    fn record_readings_from(&mut self, first: usize) {
        if let Some(segment) = self.source_map.reading() {
            let readings = &mut self.error_readings[SourceArena::Preprocessor as usize];
            for error in self.pending_errors.iter_mut_from(first) {
                error.for_each_source_vectors_mut(&mut |source| {
                    if source.length() != 0
                        && SourceArena::decode(*source).0 == SourceArena::Preprocessor
                    {
                        _ = readings.entry(*source).or_insert(segment);
                    }
                });
            }
        }
        self.recorded_errors = self.pending_errors.len();
    }

    /// A preprocessor diagnostic of `-Wpedantic` that its caller gave the
    /// severity the settings at its place ask for.
    #[cold]
    #[inline(never)]
    pub(crate) fn pedantic_preprocessor_error(&mut self, error: PreprocessorError<'tu>) {
        if !self.withholds(
            error.severity(),
            error.error_type.is_extension(),
            error.source_vectors,
        ) {
            self.classified_extension(
                error.source_vectors,
                TranslationError::Preprocessing(error),
                crate::translation_phases::ExtensionOption::Pedantic,
            );
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn preprocessor_tokenizer_error(&mut self, error: PreprocessorTokenizerError) {
        if !self.ignore_tokenizer_errors() {
            self.classified_error(
                SourceVectors::default(),
                TranslationError::PreprocessorTokenizining(error),
            );
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn raw_preprocessor_error(
        self_pending_errors: &mut impl Extend<TranslationError<'tu>>,
        error: PreprocessorError<'tu>,
    ) {
        self_pending_errors.extend([TranslationError::Preprocessing(error)]);
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn pop_pending_error(&mut self) -> Option<TranslationError<'tu>> {
        loop {
            let error = self.pending_errors.pop_front()?;
            self.queue_edits += 1;
            self.relocated_errors = self.relocated_errors.saturating_sub(1);
            self.recorded_errors = self.recorded_errors.saturating_sub(1);
            if error.is_suppressed() {
                self.suppressed_errors -= 1;
            } else {
                self.drained_errors +=
                    usize::from(error.configured_severity(self) == ErrorSeverity::Error);
                return Some(error);
            }
        }
    }

    /// The severity of a warning-group diagnostic at `source`, or `None`
    /// when the group is off there or a system header withholds it.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn group_severity(
        &self,
        group: DiagnosticGroup,
        source: SourceVectors,
    ) -> Option<ErrorSeverity> {
        self.group_severity_read_at(group, source, source)
    }

    /// [`Self::group_severity`] of a diagnostic at `source` whose settings are
    /// those at `settings_at`, for a warning a compiler reports at one place
    /// and classifies at another.
    pub(crate) fn group_severity_read_at(
        &self,
        group: DiagnosticGroup,
        source: SourceVectors,
        settings_at: SourceVectors,
    ) -> Option<ErrorSeverity> {
        let configuration = self.configuration_at(settings_at);
        let severity = configuration.diagnostic_severity(group)?;
        (configuration.reported_in_system_headers(group, severity)
            || !self.withholds(severity, true, source))
        .then_some(severity)
    }

    pub(crate) fn ignore_tokenizer_errors(&self) -> bool {
        self.ignore_tokenizer_errors
    }

    pub(crate) fn set_ignore_tokenizer_errors(&mut self, value: bool) {
        self.ignore_tokenizer_errors = value;
    }

    /// Off unless `-Wnewline-eof` asks for it, as in Clang.
    #[inline(always)]
    pub(crate) fn missing_final_newline(&mut self, vector: SourceVector) {
        if !self.ignore_tokenizer_errors()
            && !self.in_system_header(&vector)
            && self
                .configuration_at(SourceVectors::default())
                .diagnostic_severity(DiagnosticGroup::NewlineEof)
                .is_some()
        {
            self.classified_error(
                SourceVectors::default(),
                TranslationError::InitialProcessing(InitialProcessorError::MissingFinalNewline(
                    vector,
                )),
            );
        }
    }

    /// Clang has no such diagnostic; bcc reports it with `-Wnewline-eof`.
    pub(crate) fn escaped_final_newline(&mut self, vector: SourceVector) {
        if !self.ignore_tokenizer_errors()
            && !self.in_system_header(&vector)
            && self
                .configuration_at(SourceVectors::default())
                .diagnostic_severity(DiagnosticGroup::NewlineEof)
                .is_some()
        {
            self.classified_error(
                SourceVectors::default(),
                TranslationError::InitialProcessing(InitialProcessorError::EscapedFinalNewline(
                    vector,
                )),
            );
        }
    }

    /// The quoted include extension treats the first quote after a backslash
    /// as the header delimiter, even though phase 3 lexed it as an escape.
    pub(crate) fn withdraw_quoted_header_lexer_error(&mut self, source: &SourceVector) {
        self.record_readings();
        self.queue_edits += 1;
        self.pending_errors.retain(|error| {
            !matches!(error.unclassified(), TranslationError::PreprocessorTokenizining(error) if error.is_unclosed_header_string_at(source))
        });
        // Retaining can remove a diagnostic from the relocated prefix.
        // Rechecking already-retained ranges during the next compaction is
        // safe.
        self.relocated_errors = 0;
        self.recorded_errors = self.pending_errors.len();
    }

    /// Error-severity diagnostics reported in every phase so far, whether
    /// still pending or already taken by a reporter; warnings are excluded.
    /// Withdrawn and suppressed diagnostics do not count, so the result can
    /// fall when a phase withdraws one. Code generation must not start while
    /// it is nonzero.
    /// Semantic analysis asks after each function under Clang's rules, so
    /// the count resumes where the last one stopped while the queue has
    /// only grown since ([`ErrorTally`]); recounting every warning each
    /// time cost the product of functions and warnings.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn error_count(&self) -> usize {
        let tally = self.error_tally.get();
        let (start, counted) =
            if tally.edits == self.queue_edits && tally.counted <= self.pending_errors.len() {
                (tally.counted, tally.errors)
            } else {
                (0, 0)
            };
        let errors = counted
            + self
                .pending_errors
                .iter_from(start)
                .filter(|error| {
                    !error.is_suppressed()
                        && error.configured_severity(self) == ErrorSeverity::Error
                })
                .count();
        self.error_tally.set(ErrorTally {
            edits: self.queue_edits,
            counted: self.pending_errors.len(),
            errors,
        });
        self.drained_errors + errors
    }

    /// Whether a phase on the parse path should stop because the reporter
    /// will write at least the error limit's early stop of errors
    /// ([`crate::configuration::ErrorStop::queued_errors`]); records the
    /// stop when it will. The queue's length is checked first, so the
    /// preprocessor can ask after every token.
    ///
    /// The reporter folds an error only into an earlier one at the same
    /// place, so the errors at distinct places are a lower bound on what it
    /// writes; extension diagnostics, which `__extension__` may still
    /// suppress, are left out of it. The reporter writes the preprocessor's
    /// errors first, then the parser's in source order with the warnings,
    /// then semantic analysis's errors in the order they were found; so once
    /// that bound passes twice the stopping error, what a stopped phase
    /// would have reported later comes after the stopping error, and is
    /// never written (C99 §5.1.1.3p1 asks for one diagnostic).
    pub(crate) fn stop_at_error_limit(&mut self) -> bool {
        let Some(stop) = self.configuration.error_stop() else {
            self.error_places.next_check = usize::MAX;
            return false;
        };
        let errors = stop.queued_errors();
        self.error_places.next_check = errors.max(self.pending_errors.len() + 1);
        if self.pending_errors.len() < errors || self.error_count() < errors {
            return false;
        }
        if self.distinct_error_places() < errors {
            return false;
        }
        self.stopped_at_error_limit = true;
        true
    }

    /// Whether [`Self::stop_at_error_limit`] could answer differently from
    /// its last answer: the queue has grown since. A cheap test for the
    /// preprocessor's loops.
    #[inline]
    pub(crate) fn error_limit_check_due(&self) -> bool {
        self.pending_errors.len() >= self.error_places.next_check
    }

    /// How many distinct places the queued errors other than extension
    /// diagnostics have, each at no place counting as its own. Counting
    /// resumes where it stopped while the queue has only grown.
    fn distinct_error_places(&mut self) -> usize {
        use std::hash::BuildHasher as _;
        if self.error_places.edits != self.queue_edits
            || self.error_places.counted > self.pending_errors.len()
        {
            self.error_places.places.clear();
            self.error_places.counted = 0;
            self.error_places.distinct = 0;
            self.error_places.edits = self.queue_edits;
        }
        let tu = self.tu_arena();
        let errors = std::mem::replace(&mut self.pending_errors, ArenaQueue::new_in(tu));
        for error in errors.iter_from(self.error_places.counted) {
            if error.is_suppressed()
                || matches!(error.unclassified(), TranslationError::Extension(_))
                || error.configured_severity(self) != ErrorSeverity::Error
            {
                continue;
            }
            let source = error.source_vectors(self);
            let place = self.get_source_vectors(source);
            if place.is_empty() {
                self.error_places.distinct += 1;
                continue;
            }
            let hash = rustc_hash::FxBuildHasher.hash_one(place);
            if self.error_places.places.insert(hash, ()).is_none() {
                self.error_places.distinct += 1;
            }
        }
        self.error_places.counted = errors.len();
        self.pending_errors = errors;
        self.error_places.distinct
    }

    /// Where the first queued error that is an error by default, rather than
    /// a warning the settings made one, was read: GCC's `errorcount` counts
    /// these, leaving out what `-Werror` promotes (`DK_WERROR` in GCC's
    /// `diagnostic.cc`), once it reads that far. A parser error at no place
    /// is taken to be at the end of the input, and any other error at no
    /// place to come first. Under Clang's rules (`clang`) an extension
    /// diagnostic is never one: Clang's are warnings or ignored by default,
    /// and one that `-pedantic-errors`, `-Werror=` or a pragma makes an error
    /// is not an uncompilable error (`DiagnosticIDs::ProcessDiag` sets
    /// `UncompilableErrorOccurred` only for an error by default).
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn first_default_error(&mut self, clang: bool) -> Option<ReadingPosition> {
        let tu = self.tu_arena();
        let errors = std::mem::replace(&mut self.pending_errors, ArenaQueue::new_in(tu));
        let mut first = None;
        // A parser error's tokens say which reading of a file read twice it
        // is in, and so does the reading the preprocessor recorded for its
        // own. Otherwise the errors of each phase come in reading order,
        // which tells the readings apart, but the parser's come after all the
        // others, so each phase keeps its own place.
        let mut last = [None; 2];
        for error in errors.iter() {
            if error.is_suppressed()
                || error.configured_severity(self) != ErrorSeverity::Error
                || error.unclassified().severity() != ErrorSeverity::Error
                || (clang && matches!(error.unclassified(), TranslationError::Extension(_)))
            {
                continue;
            }
            let (place, reading, phase, unplaced) = match error.unclassified() {
                | TranslationError::Parsing(error) => (
                    error.ordering_location,
                    error.source_vectors,
                    1,
                    (u32::MAX, u32::MAX),
                ),
                | error => {
                    let source = error.source_vectors(self);
                    let place = self
                        .get_source_vectors(source)
                        .first()
                        .map(|vector| (vector.source_file_index, vector.index));
                    (place, source, 0, (0, 0))
                },
            };
            let position = place.and_then(|(file, offset)| {
                self.reading_position(reading, file, offset, last[phase])
            });
            if position.is_some() {
                last[phase] = position;
            }
            let position = position.unwrap_or(unplaced);
            first = Some(first.map_or(position, |first: ReadingPosition| first.min(position)));
        }
        self.pending_errors = errors;
        first
    }

    /// Where byte `offset` of the file behind `file` was read: in the reading
    /// of `reading`, parser tokens or a recorded preprocessing diagnostic's
    /// range, when it holds it, and otherwise in the first reading after
    /// `last` when the file was read more than once.
    pub(crate) fn reading_position(
        &self,
        reading: SourceVectors,
        file: u32,
        offset: u32,
        last: Option<ReadingPosition>,
    ) -> Option<ReadingPosition> {
        let file = self.physical_source_file(file);
        let segment = self
            .reading_segment(reading, file, offset)
            .or_else(|| self.source_map.segment_at(file, offset, last))?;
        Some((segment, offset))
    }

    pub(crate) fn pending_error_count(&self) -> usize {
        if self.pending_errors.is_empty() {
            return 0;
        }
        self.pending_errors.len() - self.suppressed_errors
    }

    /// The number of queued diagnostics, suppressed ones included: the
    /// queue position the next one takes, which
    /// [`Self::withdraw_pending_error`] accepts.
    pub(crate) fn pending_queue_length(&self) -> usize {
        self.pending_errors.len()
    }

    /// Whether a preprocessing error was queued at or after position
    /// `start`.
    pub(crate) fn preprocessing_error_since(&self, start: usize) -> bool {
        self.pending_errors
            .iter()
            .skip(start)
            .any(|error| match error {
                | TranslationError::Preprocessing(error) =>
                    error.severity() == ErrorSeverity::Error,
                | TranslationError::Classified(classified) =>
                    classified.severity == ErrorSeverity::Error
                        && matches!(*classified.error, TranslationError::Preprocessing(_)),
                | _ => false,
            })
    }

    /// Marks one arena-stable occurrence without scanning the diagnostic FIFO.
    pub(crate) fn suppress_extension(&mut self, marker: &std::cell::Cell<bool>) {
        if !marker.replace(true) {
            self.suppressed_errors += 1;
            self.queue_edits += 1;
        }
    }

    #[cfg(test)]
    #[expect(
        clippy::disallowed_types,
        reason = "Test-only owned list of the pending errors, compiled only under `cfg(test)`."
    )]
    pub(crate) fn take_pending_errors(&mut self) -> Vec<TranslationError<'tu>> {
        self.relocated_errors = 0;
        std::iter::from_fn(|| self.pop_pending_error()).collect()
    }

    /// Removes and yields the pending errors after the first `keep`, in
    /// order.
    ///
    /// `keep` is a raw queue position, and callers take it from
    /// [`Self::pending_error_count`], which excludes suppressed entries.
    /// The two agree because only phase 7 suppresses diagnostics, and it
    /// starts after phases 4-6 have preprocessed the whole translation unit
    /// into a fresh context. A split with suppressed entries pending would
    /// land too early and could drop one without updating the count.
    pub(crate) fn split_off_pending_errors(
        &mut self,
        keep: usize,
    ) -> impl Iterator<Item = TranslationError<'tu>> + '_ {
        debug_assert_eq!(
            self.suppressed_errors, 0,
            "pending-error splits happen only before parsing suppresses diagnostics"
        );
        // The diagnostics split off keep the reading they were queued in.
        self.record_readings();
        self.relocated_errors = self.relocated_errors.min(keep);
        self.recorded_errors = keep;
        self.queue_edits += 1;
        self.pending_errors.split_off(keep)
    }

    pub(crate) fn append_pending_errors(
        &mut self,
        errors: impl IntoIterator<Item = TranslationError<'tu>>,
    ) {
        self.pending_errors.extend(errors);
    }
}

impl<'tu> Context<'tu> {
    /// Records where `-Wdangling-else` reports about `statement`: the `else`
    /// that introduces it, for Clang, and the `(` of the `if` it is the body
    /// of, for GCC.
    pub(crate) fn note_dangling_else_site(
        &mut self,
        statement: &'tu crate::translation_phases::parsing::syntax::Statement<'tu>,
        site: SourceVectors,
    ) {
        _ = self
            .dangling_else_sites
            .insert(core::ptr::from_ref(statement) as usize, site);
    }

    /// The site [`Self::note_dangling_else_site`] recorded for `statement`.
    pub(crate) fn dangling_else_site(
        &self,
        statement: &'tu crate::translation_phases::parsing::syntax::Statement<'tu>,
    ) -> Option<SourceVectors> {
        self.dangling_else_sites
            .get(&(core::ptr::from_ref(statement) as usize))
            .copied()
    }
}

/// How many of the first `counted` pending errors are errors, as
/// [`Context::error_count`] last counted them while `Context::queue_edits`
/// was `edits`. Appending to the queue leaves it valid; everything that
/// removes a queued diagnostic or suppresses one moves `queue_edits`.
#[derive(Clone, Copy, Default)]
pub(super) struct ErrorTally {
    edits:   u64,
    counted: usize,
    errors:  usize,
}

/// The places [`Context::stop_at_error_limit`] has counted: a hash of each
/// distinct place, as far as the queue position `counted`, while the queue
/// has seen `edits` removals or suppressions. A hash collision only lowers
/// the count, which keeps it a lower bound.
pub(super) struct ErrorPlaces<'tu> {
    places:     crate::util::bump::ArenaMap<'tu, u64, ()>,
    counted:    usize,
    edits:      u64,
    distinct:   usize,
    /// The queue length at which the answer could next change.
    next_check: usize,
}

impl<'tu> ErrorPlaces<'tu> {
    pub(super) fn new_in(arena: &'tu crate::util::bump::Bump) -> Self {
        Self {
            places:     crate::util::bump::ArenaMap::with_hasher_in(
                rustc_hash::FxBuildHasher,
                arena,
            ),
            counted:    0,
            edits:      0,
            distinct:   0,
            next_check: 0,
        }
    }
}
