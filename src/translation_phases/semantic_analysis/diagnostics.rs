//! Phase-7 constraint and extension reporting. Recovered syntax suppresses
//! dependent diagnostics; extension severity follows the context's policy.
//! Diagnostic wording and source labels are defined in errors.rs.
//! C99: §4 paragraph 6, p. 7; PDF p. 19;
//! §5.1.1.3 paragraph 1, p. 11; PDF p. 23;
//! §6.6 paragraph 4, p. 95; PDF p. 107.

use super::{
    Analyzer,
    SemanticError,
    SemanticErrorKind,
    errors::ReportOrder,
};
use crate::{
    translation_phases::{
        SourceVectors,
        TranslationError,
    },
    util::string_cache::StringCacheId,
};

impl Analyzer<'_, '_, '_> {
    /// Where the error limit ends analysis: once analysis itself has
    /// reported the error that stops the compilation, it reads no further
    /// external declaration or block item. Its errors never fold into
    /// another, and the reporter keeps them in the order they were found,
    /// merged with the other phases' by the places they arose at, no
    /// earlier than the errors analysis found before them; what analysis
    /// would report later is in later block items or declarations, so
    /// nothing it would report comes before that error
    /// ([`crate::configuration::CompilerConfiguration::error_stop`],
    /// `docs/design/diagnostic-order.md`).
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(super) fn error_stop_from_here(&self) -> AnalysisErrorStop {
        AnalysisErrorStop {
            limit:   self
                .context
                .configuration
                .error_stop()
                .map(|stop| (self.context.error_count(), stop.stopping_error)),
            reached: false,
        }
    }

    /// Whether analysis has reported the stopping error of the error limit
    /// ([`Self::error_stop_from_here`]), which it records in the context.
    pub(super) fn past_error_limit(&mut self) -> bool {
        if self.error_stop.reached {
            return true;
        }
        let Some((before, stopping_error)) = self.error_stop.limit else {
            return false;
        };
        if self.context.error_count().saturating_sub(before) < stopping_error {
            return false;
        }
        self.error_stop.reached = true;
        self.context.stopped_at_error_limit = true;
        true
    }

    /// Runs `report` with `operands` as the ranges Clang underlines with `~`
    /// beside the caret of what it reports: an assignment's or initializer's
    /// value, a binary operator's operands (Clang's
    /// `TextDiagnostic::emitCaret` draws a diagnostic's ranges).
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn with_highlights<R>(
        &mut self,
        operands: [SourceVectors; 2],
        report: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = std::mem::replace(&mut self.highlights, operands);
        let result = report(self);
        self.highlights = outer;
        result
    }

    /// Runs `report` with `notes` following what it reports, as Clang's
    /// analyses follow a warning with `note:` lines of their own.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn with_related_notes<R>(
        &mut self,
        notes: super::RelatedNotes,
        report: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = std::mem::replace(&mut self.related_notes, notes);
        let result = report(self);
        self.related_notes = outer;
        result
    }

    /// Runs `report` with `extent` as the range GCC underlines with `~`
    /// around the caret of what it reports: the expression a location's
    /// range covers in GCC, where the caret is one point within it.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn with_gcc_extent<R>(
        &mut self,
        extent: SourceVectors,
        report: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = std::mem::replace(&mut self.gcc_extent, extent);
        let result = report(self);
        self.gcc_extent = outer;
        result
    }

    /// Runs `check` with `context` as Clang's context location for the
    /// implicit conversions it checks: the call whose arguments convert, the
    /// assignment operator, the `return`, the declarator, or the
    /// brace-enclosed list an element belongs to.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn with_conversion_context<R>(
        &mut self,
        context: SourceVectors,
        check: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = std::mem::replace(&mut self.conversion_context, context);
        let result = check(self);
        self.conversion_context = outer;
        result
    }

    /// Whether Clang drops a conversion warning because its context location
    /// is a system macro's body token: `CheckImplicitConversion` returns
    /// early on `SourceManager::isInSystemMacro(CC)` for nearly every
    /// conversion it reports, so `_mm256_dp_ps(a, b, 0xff)` is silent where
    /// the immediate converts to the builtin's `char` parameter, wherever
    /// the argument was written. Only Clang's identities (Clang and
    /// clang-cl) ask; GCC asks of the warning's own location
    /// ([`Self::spelled_group_diagnostic`]).
    /// C99: §5.1.1.3p1 and footnote 8, p. 11; PDF p. 23.
    pub(super) fn conversion_in_system_macro(&self) -> bool {
        self.in_system_macro_context(self.conversion_context)
    }

    /// [`Self::conversion_in_system_macro`] for the context location
    /// `context`, which a conversion's operand may have replaced with its
    /// own, as a comma does for its right operand.
    /// C99: §5.1.1.3p1 and footnote 8, p. 11; PDF p. 23.
    pub(super) fn in_system_macro_context(&self, context: SourceVectors) -> bool {
        self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
            && self.context.in_system_macro(context)
    }

    /// Runs `report` with what it reports placed `order` among the other
    /// diagnostics, for a warning GCC reports after the place it names.
    pub(super) fn with_report_order<R>(
        &mut self,
        order: ReportOrder,
        report: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = std::mem::replace(&mut self.report_order, order);
        let result = report(self);
        self.report_order = outer;
        result
    }

    /// The ranges the format draws beside the caret: the highlighted
    /// operands in Clang's, the extent in GCC's, and none in the others.
    /// They keep the places macros wrote them, which the renderer draws at
    /// the invocation and again in Clang's `expanded from macro` note, or,
    /// for GCC, where GCC would.
    fn format_highlights(&self) -> [SourceVectors; 2] {
        match self.context.configuration.diagnostic_format() {
            | crate::configuration::DiagnosticFormat::Clang => self.highlights,
            | crate::configuration::DiagnosticFormat::Gcc =>
                [self.gcc_extent, SourceVectors::default()],
            | _ => [SourceVectors::default(); 2],
        }
    }

    /// Central emitter for pointer constraints; classification has no severity
    /// decisions. Accepted warnings do not taint initializer/ICE recovery.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn pointer_diagnostic(
        &mut self,
        group: crate::configuration::DiagnosticGroup,
        source_vectors: SourceVectors,
    ) {
        self.group_diagnostic(
            group,
            SemanticErrorKind::PointerConstraint(group),
            source_vectors,
            None,
            None,
        );
    }

    /// Reports `kind` under its warning group's configuration, as Clang
    /// does for a diagnostic that belongs to a group. Every group is a Clang
    /// warning, some defaulting to an error, so a system header withholds it
    /// at any severity. It is reported at its expansion location, as Clang
    /// reports it, with the earlier source `previous` it refers to.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn group_diagnostic(
        &mut self,
        group: crate::configuration::DiagnosticGroup,
        kind: SemanticErrorKind,
        source_vectors: SourceVectors,
        name: Option<StringCacheId>,
        previous: Option<SourceVectors>,
    ) {
        self.group_diagnostic_read_at(group, kind, source_vectors, name, previous, source_vectors);
    }

    /// [`Self::group_diagnostic`] under the settings at `settings_at`, which
    /// is where a compiler that reports `kind` later, at another place, asks
    /// them.
    pub(super) fn group_diagnostic_read_at(
        &mut self,
        group: crate::configuration::DiagnosticGroup,
        kind: SemanticErrorKind,
        source_vectors: SourceVectors,
        name: Option<StringCacheId>,
        previous: Option<SourceVectors>,
        settings_at: SourceVectors,
    ) {
        if self.tainted || self.extension_silences(group) {
            return;
        }
        let Some(severity) =
            self.context
                .group_severity_read_at(group, source_vectors, settings_at)
        else {
            return;
        };
        if self.unused.cl && self.cl_shown_before(kind, settings_at) {
            return;
        }
        let origin = source_vectors;
        let source_vectors = self.context.file_location(source_vectors);
        // GCC's `note: here` names the label where it is spelled, a macro's
        // replacement list included.
        let spelled = matches!(
            kind,
            SemanticErrorKind::Fallthrough(
                crate::configuration::DiagnosticGroup::ImplicitFallthrough
            )
        ) && self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc;
        let previous = previous.map(|previous| {
            if spelled {
                previous
            } else {
                self.context.file_location(previous)
            }
        });
        let parameter = self.argument_parameter_note(kind);
        let highlights = self.format_highlights();
        let mut related = self.related_notes;
        // The notes' fix-its keep their ranges, which the renderer places.
        for (site, _) in related.notes.iter_mut().flatten() {
            *site = self.context.file_location(*site);
        }
        let errors = usize::from(severity == crate::translation_phases::ErrorSeverity::Error);
        self.semantic_errors += errors;
        self.error_diagnostics += errors;
        // GCC counts an error by default, not a warning `-Werror` made one.
        if group.default_severity() == crate::translation_phases::ErrorSeverity::Error {
            self.unused.gcc_errors += errors;
        }
        self.context.classified_group_error(
            group,
            settings_at,
            TranslationError::Semantic(SemanticError {
                extension_severity: Some(severity),
                gcc_werror: false,
                kind,
                source_vectors,
                name,
                previous,
                highlights,
                origin,
                order: self.report_order,
                parameter,
                related,
                fix_it: self.conversion_fix_it,
                function_anchor: self.function_anchor,
            }),
        );
    }

    /// Whether `cl` withholds its warning `kind`, which its settings at
    /// `settings_at` show only once (`/wo`, `#pragma warning(once: N)`), as
    /// it has already shown it so; otherwise this shows it.
    /// Microsoft Learn: "warning pragma".
    fn cl_shown_before(&mut self, kind: SemanticErrorKind, settings_at: SourceVectors) -> bool {
        let Some(index) = kind.cl_code().and_then(|code| {
            self.context
                .configuration_at(settings_at)
                .cl_warnings()
                .shown_once(code)
        }) else {
            return false;
        };
        let bit = 1 << index;
        let before = self.unused.cl_once & bit != 0;
        self.unused.cl_once |= bit;
        before
    }

    /// [`Self::group_diagnostic`] for a warning GCC also withholds when a
    /// system header spells its token, as a system macro's body does; most of
    /// GCC's type-conversion warnings move to the invocation instead, and
    /// Clang goes by the invocation alone. The settings are those at
    /// `settings_at`, as for [`Self::group_diagnostic_read_at`].
    pub(super) fn spelled_group_diagnostic(
        &mut self,
        group: crate::configuration::DiagnosticGroup,
        kind: SemanticErrorKind,
        source_vectors: SourceVectors,
        name: Option<StringCacheId>,
        settings_at: SourceVectors,
    ) {
        // `-Wsystem-headers` asks for them there too.
        if self.context.configuration.compiler_identity()
            != crate::configuration::CompilerIdentity::Gcc
            || self.context.configuration.system_header_warnings()
            || !self.context.spelled_in_system_header(source_vectors)
        {
            self.group_diagnostic_read_at(group, kind, source_vectors, name, None, settings_at);
        }
    }

    /// Reports `cl`'s error `code` in its `words`, at `site`, with its note
    /// `note` at a place of its own.
    #[cold]
    #[inline(never)]
    pub(super) fn cl_error(
        &mut self,
        code: super::ClErrorCode,
        site: SourceVectors,
        words: &str,
        note: Option<(SourceVectors, &str)>,
    ) {
        let name = self.context.string_cache.intern(words);
        let mut related = super::RelatedNotes::default();
        if let Some((place, text)) = note {
            related.notes[0] = Some((
                self.context.file_location(place),
                self.context.string_cache.intern(text),
            ));
        }
        self.with_related_notes(related, |analyzer| {
            analyzer.error_with_notes(SemanticErrorKind::ClError(code), site, Some(name));
        });
    }

    /// [`Self::error`] keeping the related notes, which `cl`'s errors carry,
    /// as do Clang's about a jump into a SEH block.
    pub(super) fn error_with_notes(
        &mut self,
        kind: SemanticErrorKind,
        site: SourceVectors,
        name: Option<StringCacheId>,
    ) {
        if self.tainted {
            self.tainted_errors += 1;
            return;
        }
        self.semantic_errors += 1;
        self.error_diagnostics += 1;
        self.hard_errors += 1;
        let error = SemanticError {
            extension_severity: None,
            gcc_werror: false,
            kind,
            source_vectors: self.context.file_location(site),
            name,
            previous: None,
            highlights: self.format_highlights(),
            origin: site,
            order: self.report_order,
            parameter: None,
            related: self.related_notes,
            fix_it: None,
            function_anchor: self.function_anchor,
        };
        self.context
            .classified_error(site, TranslationError::Semantic(error));
    }

    /// Reports a diagnostic of no group at `severity`, which the caller has
    /// decided: `cl`'s code generator's warnings, which its own settings
    /// govern.
    pub(super) fn report_with_severity(
        &mut self,
        kind: SemanticErrorKind,
        source_vectors: SourceVectors,
        name: Option<StringCacheId>,
        severity: crate::translation_phases::ErrorSeverity,
    ) {
        if self.tainted || self.context.withholds(severity, false, source_vectors) {
            return;
        }
        let errors = usize::from(severity == crate::translation_phases::ErrorSeverity::Error);
        self.semantic_errors += errors;
        self.error_diagnostics += errors;
        let at = source_vectors;
        let error = SemanticError {
            extension_severity: Some(severity),
            gcc_werror: false,
            kind,
            source_vectors: self.context.file_location(source_vectors),
            name,
            previous: None,
            highlights: self.format_highlights(),
            origin: at,
            order: self.report_order,
            parameter: None,
            related: super::RelatedNotes::default(),
            fix_it: None,
            function_anchor: SourceVectors::default(),
        };
        self.context
            .classified_error(at, TranslationError::Semantic(error));
    }

    #[cold]
    #[inline(never)]
    pub(super) fn error(
        &mut self,
        kind: SemanticErrorKind,
        source_vectors: SourceVectors,
        name: Option<StringCacheId>,
        previous: Option<SourceVectors>,
    ) {
        if let Some(group) = kind.attribute_group() {
            self.group_diagnostic(group, kind, source_vectors, name, previous);
            return;
        }
        if !self.tainted {
            self.semantic_errors += 1;
            let at = source_vectors;
            let source_vectors = self.context.file_location(source_vectors);
            let highlights = self.format_highlights();
            let error = SemanticError {
                extension_severity: None,
                gcc_werror: false,
                kind,
                source_vectors,
                name,
                previous,
                highlights,
                origin: at,
                order: self.report_order,
                parameter: self.argument_parameter_note(kind),
                related: super::RelatedNotes::default(),
                fix_it: None,
                function_anchor: SourceVectors::default(),
            };
            let severity = crate::translation_phases::GetSeverity::severity(&error);
            let hard = usize::from(severity == crate::translation_phases::ErrorSeverity::Error);
            self.error_diagnostics += hard;
            self.hard_errors += hard;
            if !self.context.withholds(severity, false, source_vectors) {
                self.context
                    .classified_error(at, TranslationError::Semantic(error));
            }
        } else {
            self.tainted_errors += 1;
        }
    }

    /// Reports `feature` under the extension policy unless an `__extension__`
    /// operand or a declaration marked `__extension__` encloses the current
    /// work ([`Self::under_extension`]), as GCC and Clang silence there what
    /// only `-pedantic` reports: GCC's parser clears `pedantic` and
    /// `warn_pointer_arith` while it reads the operand or the declaration
    /// (`disable_extension_diagnostics` in `c-parser.cc`), and Clang ignores
    /// an extension diagnostic that is off by default
    /// (`DiagnosticIDs::getDiagnosticSeverity`). A report either compiler
    /// makes once the marked syntax has ended, or that Clang makes by
    /// default, goes to the context directly.
    /// GNU extension: GCC manual, "Alternate Keywords"; C99 §4p6, p. 7; PDF
    /// p. 19.
    pub(super) fn report_extension(
        &mut self,
        feature: crate::configuration::Feature,
        spelling: &str,
        source: SourceVectors,
    ) {
        if !self.under_extension()
            || self
                .context
                .gcc_pedantic_set_inside_mark(feature.origin(), source)
        {
            self.context.report_extension(feature, spelling, source);
        }
    }

    /// [`Self::report_extension`] for syntax from `origin` that no feature
    /// names.
    /// GNU extension: GCC manual, "Alternate Keywords".
    pub(super) fn report_extension_since(
        &mut self,
        spelling: &str,
        origin: crate::configuration::FeatureOrigin,
        source: SourceVectors,
    ) {
        if !self.under_extension() || self.context.gcc_pedantic_set_inside_mark(origin, source) {
            self.context
                .report_extension_since(spelling, origin, source);
        }
    }

    /// Whether `__extension__` around the current work silences a diagnostic
    /// of `group`: one only `-pedantic` reports, in the claimed compiler
    /// ([`DiagnosticGroup::pedantic_only`]).
    /// GNU extension: GCC manual, "Alternate Keywords".
    ///
    /// [`DiagnosticGroup::pedantic_only`]: crate::configuration::DiagnosticGroup::pedantic_only
    fn extension_silences(&self, group: crate::configuration::DiagnosticGroup) -> bool {
        self.under_extension()
            && group.pedantic_only(self.context.configuration.compiler_identity().rules())
    }

    /// Reports a typed semantic extension without duplicating policy decisions.
    /// C99: §4p6, p. 7; PDF p. 19; §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn extension_error(
        &mut self,
        feature: crate::configuration::Feature,
        baseline: super::DiagnosticPolicy,
        kind: SemanticErrorKind,
        source_vectors: SourceVectors,
        name: Option<StringCacheId>,
    ) {
        if !self.tainted {
            let semantic_errors = &mut self.semantic_errors;
            let error_diagnostics = &mut self.error_diagnostics;
            let gcc_errors = &mut self.unused.gcc_errors;
            let order = self.report_order;
            self.context.report_gcc_tagged_extension(
                feature,
                baseline,
                source_vectors,
                |severity, gcc_werror| {
                    let errors =
                        usize::from(severity == crate::translation_phases::ErrorSeverity::Error);
                    *semantic_errors += errors;
                    *error_diagnostics += errors;
                    // `-pedantic-errors` makes GCC's pedantic warnings errors.
                    *gcc_errors += errors;
                    TranslationError::Semantic(SemanticError {
                        extension_severity: Some(severity),
                        gcc_werror,
                        kind,
                        source_vectors,
                        name,
                        previous: None,
                        highlights: [SourceVectors::default(); 2],
                        origin: SourceVectors::default(),
                        order,
                        parameter: None,
                        related: super::RelatedNotes::default(),
                        fix_it: None,
                        function_anchor: SourceVectors::default(),
                    })
                },
            );
        }
    }

    /// Exceptional evaluation violates the representability constraint where
    /// an integer constant expression is required; an array bound instead
    /// becomes variable length.
    /// C99: §6.6 paragraph 4, p. 95; PDF p. 107.
    /// C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129.
    pub(super) fn exceptional_constant(&mut self, source: SourceVectors) {
        if !self.runtime_bound {
            self.error(SemanticErrorKind::ConstantOverflow, source, None, None);
        }
    }
}

/// The errors queued before analysis began and the stopping error of the
/// error limit, if there is one, and whether analysis has reached it
/// ([`Analyzer::error_stop_from_here`]).
#[derive(Clone, Copy)]
pub(super) struct AnalysisErrorStop {
    limit:   Option<(usize, usize)>,
    reached: bool,
}

impl AnalysisErrorStop {
    /// No limit.
    pub(super) const NONE: Self = Self {
        limit:   None,
        reached: false,
    };
}
