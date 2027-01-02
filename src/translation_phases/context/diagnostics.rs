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
        // Past the error limit nothing more of it is shown
        // ([`Self::drop_diagnostics_past_error_limit`]).
        if self.error_limit_queue_cut.is_some() {
            return;
        }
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
    pub(crate) fn record_readings(&mut self) {
        if self.recorded_errors < self.pending_errors.len() {
            self.record_readings_from(self.recorded_errors);
        }
    }

    #[cold]
    #[inline(never)]
    fn record_readings_from(&mut self, first: usize) {
        if let Some(segment) = self.source_map.reading() {
            let reading = ErrorReading {
                segment,
                after: self.output_position(),
            };
            let readings = &mut self.error_readings[SourceArena::Preprocessor as usize];
            for error in self.pending_errors.iter_mut_from(first) {
                error.for_each_source_vectors_mut(&mut |source| {
                    if source.length() != 0
                        && SourceArena::decode(*source).0 == SourceArena::Preprocessor
                    {
                        _ = readings.entry(*source).or_insert(reading);
                    }
                });
            }
        }
        self.recorded_errors = self.pending_errors.len();
    }

    /// Where the preprocessor's output has reached: just past the place in
    /// the user's input of the last phase-6 token it handed on, or `None`
    /// before the first. A diagnostic queued now arose after that token was
    /// read, whatever place it names, such as a `##` in a macro's
    /// definition; Clang reports it then.
    fn output_position(&self) -> Option<ReadingPosition> {
        let count = u32::try_from(self.parser_token_vectors.len()).ok()?;
        let last = SourceArena::ParserTokens.encode(count.checked_sub(1)?, count);
        let end = self.user_source_end(last)?;
        let (segment, offset) =
            self.reading_position(last, end.source_file_index, end.index, None)?;
        Some((segment, offset.saturating_add(end.length)))
    }

    /// Where the parser token after `token`, a parser token's vector, was
    /// read: the place a diagnostic Clang reports once it has read past
    /// `token` comes after, with any directive before it. `None` at the end
    /// of the input.
    pub(crate) fn position_after(&self, token: SourceVectors) -> Option<ReadingPosition> {
        let (arena, start) = SourceArena::decode(token);
        if arena != SourceArena::ParserTokens || token.length() == 0 {
            return None;
        }
        self.parser_vector_position(start.checked_add(token.length())?)
    }

    /// Of two parser tokens' vectors, the one read later.
    pub(crate) fn later_parser_token(left: SourceVectors, right: SourceVectors) -> SourceVectors {
        let start = |source: SourceVectors| {
            (source.length() != 0)
                .then(|| SourceArena::decode(source))
                .filter(|(arena, _)| *arena == SourceArena::ParserTokens)
                .map(|(_, start)| start)
        };
        match (start(left), start(right)) {
            | (Some(l), Some(r)) if r > l => right,
            | (Some(_), _) => left,
            | _ => right,
        }
    }

    /// Where `token`, a parser token's vectors, was read.
    pub(crate) fn token_position(&self, token: SourceVectors) -> Option<ReadingPosition> {
        let (arena, start) = SourceArena::decode(token);
        if arena != SourceArena::ParserTokens || token.length() == 0 {
            return None;
        }
        self.parser_vector_position(start)
    }

    /// Where the end of `range`, a diagnostic's range, was read: its last
    /// parser token, or the last place it names in a file.
    pub(crate) fn range_end_position(&self, range: SourceVectors) -> Option<ReadingPosition> {
        if range.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(range);
        if arena == SourceArena::ParserTokens {
            return self.parser_vector_position(start + range.length() - 1);
        }
        let last = self.get_source_vectors(range).last()?.clone();
        self.reading_position(range, last.source_file_index, last.index, None)
    }

    /// Where the parser token vector at `index` was read: a token a macro
    /// wrote, once the end of its outermost invocation was, with whatever
    /// the invocation holds.
    fn parser_vector_position(&self, index: u32) -> Option<ReadingPosition> {
        if index as usize >= self.parser_token_vectors.len() {
            return None;
        }
        let vectors = SourceArena::ParserTokens.encode(index, index + 1);
        let starts = &self.expansion_starts[SourceArena::ParserTokens as usize];
        let place = match starts.get(index) {
            // The table of invocation starts keeps where each ends.
            | Some(id) => starts.spans[id as usize].clone(),
            | None => self.get_source_vectors(vectors).first()?.clone(),
        };
        self.reading_position(vectors, place.source_file_index, place.index, None)
    }

    /// The place the preprocessor's output had reached when it queued the
    /// diagnostic about `source` ([`Self::output_position`]), when it
    /// recorded one.
    pub(crate) fn output_position_at(&self, source: SourceVectors) -> Option<ReadingPosition> {
        if source.length() == 0 {
            return None;
        }
        let (arena, _) = SourceArena::decode(source);
        self.error_readings[arena as usize].get(&source)?.after
    }

    /// Records that `phase` begins to queue diagnostics, so the reporter
    /// tells its diagnostics from the earlier phases' even where both
    /// queue the same kind, such as an extension diagnostic.
    pub(crate) fn begin_diagnostic_phase(&mut self, phase: DiagnosticPhase) {
        let start = self.popped_errors + self.pending_errors.len();
        match phase {
            | DiagnosticPhase::Preprocessing => {},
            | DiagnosticPhase::Parsing => self.diagnostic_phase_starts[0] = start,
            | DiagnosticPhase::Semantic => self.diagnostic_phase_starts[1] = start,
        }
    }

    /// The phase that queued the diagnostic [`Self::pop_pending_error`]
    /// returned last.
    pub(crate) fn popped_phase(&self) -> DiagnosticPhase {
        let position = self.popped_errors.saturating_sub(1);
        if position >= self.diagnostic_phase_starts[1] {
            DiagnosticPhase::Semantic
        } else if position >= self.diagnostic_phase_starts[0] {
            DiagnosticPhase::Parsing
        } else {
            DiagnosticPhase::Preprocessing
        }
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
            self.popped_errors += 1;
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

    /// Whether `phase` should stop because the reporter will write at least
    /// the error limit's early stop of errors before anything it would
    /// report later ([`crate::configuration::ErrorStop::queued_errors`]);
    /// records the stop when it will. The queue's length is checked first,
    /// so the preprocessor can ask after every token.
    ///
    /// The reporter writes the diagnostics of all phases in the order of the
    /// places they arose at in the unit as it was read
    /// ([`crate::diagnostics::DiagnosticReporter`]), and folds an error only
    /// into an earlier one at the same place, so the distinct places of
    /// errors are a lower bound on the errors it writes up to the last of
    /// them. Only the stopping phase's own errors are counted: they arose
    /// behind its reading, so once their places pass twice the stopping
    /// error, the stopping error sorts before everything the phase would
    /// have read later, and so before whatever a later phase would have
    /// reported there (C99 §5.1.1.3p1 asks for one diagnostic). The lexer's
    /// diagnostics, made when a file is opened, and extension diagnostics,
    /// which `__extension__` may still suppress, are left out. The
    /// preprocessor ends the parser's input only when it has handed on no
    /// token yet ([`Self::input_cut_at_error_limit`]), so the parser loses
    /// nothing, and its report of an empty unit sorts last. Otherwise it
    /// reads on, so that the parser and analysis see the whole unit and
    /// report what they would before the stop, and only its own later
    /// diagnostics are dropped ([`Self::drop_diagnostics_past_error_limit`]):
    /// cutting the tokens would leave the construct being read open, and
    /// recovery from that would change what analysis reports before it.
    pub(crate) fn stop_at_error_limit(&mut self, phase: StoppingPhase) -> bool {
        let Some(stop) = self.configuration.error_stop() else {
            self.error_places.next_check = usize::MAX;
            return false;
        };
        if phase == StoppingPhase::Preprocessing && self.error_limit_queue_cut.is_some() {
            self.error_places.next_check = usize::MAX;
            return false;
        }
        // Before any token is handed on, nothing the parser or analysis
        // reports can come before the preprocessor's errors, so they need
        // only reach the stopping error itself.
        let errors =
            if phase == StoppingPhase::Preprocessing && self.parser_token_vectors.is_empty() {
                stop.stopping_error
            } else {
                stop.queued_errors()
            };
        self.error_places.next_check = errors.max(self.pending_errors.len() + 1);
        if self.pending_errors.len() < errors || self.error_count() < errors {
            return false;
        }
        if self.distinct_error_places(phase) < errors {
            return false;
        }
        match phase {
            // Before any token, ending the input loses nothing the parser
            // would have read before the stop.
            | StoppingPhase::Preprocessing if self.parser_token_vectors.is_empty() =>
                self.input_cut_at_error_limit = true,
            // Otherwise the parser still reads all of it, so that what it and
            // analysis report before the stop is what they would report;
            // only what the preprocessor queues from here on is dropped
            // before parsing ([`Self::drop_diagnostics_past_error_limit`]).
            | StoppingPhase::Preprocessing => {
                self.error_limit_queue_cut = Some(self.pending_errors.len());
                self.error_places.next_check = usize::MAX;
                return false;
            },
            | StoppingPhase::Parsing => self.stopped_at_error_limit = true,
        }
        true
    }

    /// Drops what the preprocessor queued after its errors reached the error
    /// limit while it went on reading ([`Self::stop_at_error_limit`]). Its
    /// diagnostics come in the order it read the unit, merged at the places
    /// it had reached, so every dropped one comes after the errors at
    /// distinct places that reached twice the stopping error, and so after
    /// the stopping error: none of them is written. The lexer's diagnostics
    /// of a file opened later lie after them too.
    pub(crate) fn drop_diagnostics_past_error_limit(&mut self) {
        if let Some(cut) = self.error_limit_queue_cut.take() {
            self.diagnostics_dropped_at_error_limit = true;
            _ = self.split_off_pending_errors(cut).count();
        }
    }

    /// Whether [`Self::stop_at_error_limit`] could answer differently from
    /// its last answer: the queue has grown since. A cheap test for the
    /// preprocessor's loops.
    #[inline]
    pub(crate) fn error_limit_check_due(&self) -> bool {
        self.pending_errors.len() >= self.error_places.next_check
    }

    /// How many distinct places the queued errors of `phase` have, each at
    /// no place counting as its own. Counting resumes where it stopped while
    /// the queue has only grown and the phase is the same.
    fn distinct_error_places(&mut self, phase: StoppingPhase) -> usize {
        use std::hash::BuildHasher as _;
        if self.error_places.edits != self.queue_edits
            || self.error_places.counted > self.pending_errors.len()
            || self.error_places.phase != Some(phase)
        {
            self.error_places.places.clear();
            self.error_places.counted = 0;
            self.error_places.distinct = 0;
            self.error_places.edits = self.queue_edits;
            self.error_places.phase = Some(phase);
        }
        let tu = self.tu_arena();
        let errors = std::mem::replace(&mut self.pending_errors, ArenaQueue::new_in(tu));
        for error in errors.iter_from(self.error_places.counted) {
            let counted = match error.unclassified() {
                | TranslationError::Preprocessing(_) => phase == StoppingPhase::Preprocessing,
                | TranslationError::Parsing(_) => phase == StoppingPhase::Parsing,
                | _ => false,
            };
            if !counted
                || error.is_suppressed()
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
    /// `keep` is a raw queue position, suppressed entries included, which
    /// callers take from [`Self::pending_queue_length`]: phase 6 withdraws
    /// diagnostics too (an invalid imaginary constant's extension report),
    /// so [`Self::pending_error_count`], which leaves suppressed entries
    /// out, would land too early. The suppressed entries split off take
    /// their count with them, and [`Self::append_pending_errors`] counts
    /// any it queues again, so the count is always that of the suppressed
    /// entries in the queue.
    pub(crate) fn split_off_pending_errors(
        &mut self,
        keep: usize,
    ) -> impl Iterator<Item = TranslationError<'tu>> + '_ {
        let moved = self
            .pending_errors
            .iter_from(keep)
            .filter(|error| error.is_suppressed())
            .count();
        self.suppressed_errors -= moved;
        debug_assert!(
            self.suppressed_errors <= keep.min(self.pending_errors.len()),
            "the suppressed entries kept lie within the kept queue"
        );
        // The diagnostics split off keep the reading they were queued in.
        self.record_readings();
        self.relocated_errors = self.relocated_errors.min(keep);
        self.recorded_errors = keep;
        self.queue_edits += 1;
        self.pending_errors.split_off(keep)
    }

    /// Queues `errors`: ones [`Self::split_off_pending_errors`] took out, or
    /// new ones (semantic analysis queues its own), counting the suppressed
    /// among them.
    pub(crate) fn append_pending_errors(
        &mut self,
        errors: impl IntoIterator<Item = TranslationError<'tu>>,
    ) {
        for error in errors {
            self.suppressed_errors += usize::from(error.is_suppressed());
            self.pending_errors.push_back(error);
        }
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
/// distinct place of one phase's errors, as far as the queue position
/// `counted`, while the queue has seen `edits` removals or suppressions. A
/// hash collision only lowers the count, which keeps it a lower bound.
pub(super) struct ErrorPlaces<'tu> {
    places:     crate::util::bump::ArenaMap<'tu, u64, ()>,
    counted:    usize,
    edits:      u64,
    distinct:   usize,
    /// The phase whose errors were counted.
    phase:      Option<StoppingPhase>,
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
            phase:      None,
            next_check: 0,
        }
    }
}

/// The phase that queued a diagnostic, which places it among the others: the
/// reporter merges the phases' diagnostics by the places they arose at
/// ([`crate::diagnostics::DiagnosticReporter`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DiagnosticPhase {
    /// Translation phases 1-6, and the conversion of their tokens.
    Preprocessing,
    /// The syntax half of phase 7.
    Parsing,
    /// The semantic half of phase 7.
    Semantic,
}

/// A phase that may end its reading at the error limit
/// ([`Context::stop_at_error_limit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoppingPhase {
    Preprocessing,
    Parsing,
}

/// What the preprocessor recorded of a diagnostic it queued: the stretch of
/// source it was reading, and how far its output had come
/// ([`Context::output_position`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct ErrorReading {
    pub(super) segment: u32,
    pub(super) after:   Option<ReadingPosition>,
}
