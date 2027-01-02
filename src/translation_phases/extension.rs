//! Shared extension diagnostics for translation phases 1-7.
//!
//! C99: §4p6, p. 7; PDF p. 19 permits extensions that preserve conforming
//! programs. Diagnostics follow §5.1.1.3p1, p. 11; PDF p. 23.

use std::{
    cell::Cell,
    fmt::{
        Display,
        Formatter,
        Result as FmtResult,
    },
};

use super::{
    Context,
    ErrorSeverity,
    GetPosition,
    GetSeverity,
    GetSourceVectors,
    SourcePosition,
    SourceVectors,
    TranslationError,
    context::GroupPragma,
    errors::ClassifiedError,
};
use crate::{
    configuration::{
        ClangGroups,
        CompilerIdentity,
        ExtensionClass,
        ExtensionGroup,
        ExtensionPolicy,
        Feature,
        FeatureOrigin,
        GccFiling,
        PragmaClass,
        RuleSet,
    },
    diagnostics::{
        Diagnostic,
        Explanation,
        ToDiagnostic,
        format_in,
    },
    util::bump::Bump,
};

/// The words of the C23 extension of a parameter without a name in a function
/// definition, which the parser and
/// [`Context::unnamed_parameter_left_to_analysis`] share.
pub(crate) const UNNAMED_PARAMETER: &str = "unnamed parameter in function definition";

impl<'tu> Context<'tu> {
    /// Feature-based adapter for lexer, preprocessor, and parser consumers.
    /// A standard feature native to the selected revision has a native
    /// origin, so the origin check alone decides whether it is reported.
    pub(crate) fn report_extension(
        &mut self,
        feature: Feature,
        spelling: &str,
        source: SourceVectors,
    ) {
        if self.report_pre_c2y_compat(Some(feature), spelling, source) {
            return;
        }
        if !self.configuration.silent_extension(feature) {
            let mut reach = ExtensionReach {
                clang_groups: self.clang_groups(Some(feature), spelling),
                ..self.reach(feature.origin(), Some(feature), ExtensionOption::Pedantic)
            };
            // Clang 23 files an imaginary constant, which C2y adopts, among
            // C2y's syntax (`ext_c2y_imaginary_constant`), though not a
            // complex integer type, which bcc gates with it.
            if feature == Feature::ImaginaryConstants
                && spelling == "imaginary constant"
                && self.configuration.compiler_identity().rules() == RuleSet::Clang
            {
                reach.clang = ExtensionClass::C2y;
                reach.group = ExtensionGroup::C2yExtensions;
            }
            self.report_extension_in(spelling, feature.origin(), source, reach);
        }
    }

    /// Clang's `-Wpre-c2y-compat` report of C2y syntax in C2y, which only
    /// that option or `-Weverything` turns on, and which `-pedantic` does
    /// not: `feature` (or a keyword, without one) written as `spelling`, in
    /// Clang 23's words (`warn_c2y_compat_*`). Returns whether the syntax is
    /// one Clang reports there, under its rules in C2y, so that nothing else
    /// does. Pragmas naming the group do not reach it.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn report_pre_c2y_compat(
        &mut self,
        feature: Option<Feature>,
        spelling: &str,
        source: SourceVectors,
    ) -> bool {
        if self.configuration.compiler_identity().rules() != RuleSet::Clang
            || self.configuration.standard() < crate::configuration::CStandard::C2y
            || clang_pre_c2y_words(feature, spelling).is_none()
        {
            return false;
        }
        let origin = FeatureOrigin::Standard(crate::configuration::CStandard::C2y);
        let reach = ExtensionReach {
            clang: ExtensionClass::PreC2yCompat,
            group: ExtensionGroup::PreC2yCompat,
            clang_groups: Some(ClangGroups::pre_c2y_compat()),
            ..self.reach(origin, feature, ExtensionOption::None)
        };
        // `-w` silences it whatever maps it, since it is a warning; then the
        // latest pragma naming a group that holds it maps it, as it maps an
        // extension diagnostic, and a system header withholds what is not
        // an error by default.
        if self.configuration.suppress_warnings() {
            return true;
        }
        let severity = match self.clang_group_pragma_at(ClangGroups::pre_c2y_compat(), source) {
            | GroupPragma::Mapped(PragmaClass::Ignored, _) => None,
            | GroupPragma::Mapped(PragmaClass::Warning, _) => Some(ErrorSeverity::Warning),
            | GroupPragma::Mapped(PragmaClass::Error, _) => Some(ErrorSeverity::Error),
            | GroupPragma::Elsewhere | GroupPragma::Unnamed => self
                .configuration
                .clang_extension_severity(ExtensionClass::PreC2yCompat),
        };
        if let Some(severity) = severity
            && !self.withholds(severity, true, source)
        {
            self.emit_extension(spelling, origin, severity, source, reach);
        }
        true
    }

    /// [`Self::report_extension`] for syntax Clang warns of by default (an
    /// `ExtWarn` of `-Wc23-extensions`, such as a label at the end of a
    /// block), which its `-Wpedantic` does not hold (`InferPedantic` in
    /// `ClangDiagnosticsEmitter.cpp`): a pragma naming that option maps none
    /// of it, so `-Wfatal-errors` makes fatal the error `-pedantic-errors`
    /// made of it. Only a pragma naming `-Weverything` maps it
    /// ([`ExtensionOption::Everything`]); otherwise the command line's
    /// extension policy decides it, which such a pragma can only turn on as
    /// a warning ([`Self::extension_policy_at`]).
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn report_extension_outside_pedantic(
        &mut self,
        feature: Feature,
        spelling: &str,
        source: SourceVectors,
    ) {
        if !self.configuration.silent_extension(feature) {
            let reach = ExtensionReach {
                clang_groups: self.clang_groups(Some(feature), spelling),
                ..self.reach(feature.origin(), Some(feature), ExtensionOption::Everything)
            };
            self.report_extension_in(spelling, feature.origin(), source, reach);
        }
    }

    /// [`Self::report_extension`] for syntax inside an `__extension__`
    /// operand or a declaration `__extension__` marks, where GCC and Clang
    /// are silent about what only `-pedantic` reports. GCC still reports
    /// there what it files under an option that is on by its own name
    /// ([`ExtensionGroup::gcc_outlasts_extension`]): mixed declarations and
    /// code under `-Wdeclaration-after-statement`, also as `-Werror=` or a
    /// pragma made it, as the plain warning `pedwarn_c90` gives while
    /// `pedantic` is clear. Everything else is silent, and so is Clang.
    /// GNU extension: GCC manual, "Alternate Keywords". C99: §5.1.1.3
    /// paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn report_extension_inside_mark(
        &mut self,
        feature: Feature,
        spelling: &str,
        source: SourceVectors,
    ) {
        if !self.configuration.silent_extension(feature) {
            let reach = ExtensionReach {
                cleared: true,
                ..self.reach(feature.origin(), Some(feature), ExtensionOption::Pedantic)
            };
            if self.gcc_option_decides(reach) {
                self.report_extension_in(spelling, feature.origin(), source, reach);
            }
        }
    }

    /// Reports syntax from `origin` under the extension policy. GNU/MSVC
    /// extensions remain non-ISO even when enabled; standard features cease
    /// being extensions in a revision that has them.
    pub(crate) fn report_extension_since(
        &mut self,
        spelling: &str,
        origin: FeatureOrigin,
        source_vectors: SourceVectors,
    ) {
        let reach = self.reach(origin, None, ExtensionOption::Pedantic);
        self.report_extension_in(spelling, origin, source_vectors, reach);
    }

    /// Clang's note that `_Alignof` or `alignof` of an array type of unknown
    /// size, which C23 forbids (§6.5.4.4p1, p. 82; PDF p. 95), is a C2y
    /// extension: under `-Wpedantic` and `-Wc2y-extensions`, in its words
    /// ("'alignof' on an incomplete array type is a C2y extension"). GCC 14
    /// refuses the operand instead.
    pub(crate) fn report_alignof_incomplete_array(&mut self, source_vectors: SourceVectors) {
        let origin = FeatureOrigin::Standard(crate::configuration::CStandard::C2y);
        let mut reach = self.reach(origin, None, ExtensionOption::Pedantic);
        reach.clang = ExtensionClass::C2y;
        reach.group = ExtensionGroup::C2yExtensions;
        // Clang's pragmas naming `-Wc2y-extensions`, `-Wpedantic` or
        // `-Weverything` map it.
        reach.clang_groups = self.clang_groups(None, "alignof");
        self.report_extension_in("alignof", origin, source_vectors, reach);
    }

    /// [`Self::report_extension_since`] for syntax GCC files under an option
    /// of its own that `-Wpedantic` does not classify, which its tag names in
    /// place of `-Wpedantic`, as GCC 14 files a variable length array before
    /// C99 under `-Wvla` (`pedwarn_c90` in `c-errors.cc`). `inside_mark`
    /// says whether an `__extension__` operand or marked declaration
    /// encloses the syntax, where only GCC reports it, and only for an
    /// option that is on by its own name
    /// ([`Self::report_extension_inside_mark`]).
    pub(crate) fn report_extension_under_gcc_option(
        &mut self,
        spelling: &str,
        origin: FeatureOrigin,
        source_vectors: SourceVectors,
        group: ExtensionGroup,
        inside_mark: bool,
    ) {
        let mut reach = self.reach(origin, None, ExtensionOption::Pedantic);
        reach.gcc = GccFiling::Unclassified;
        reach.cleared = inside_mark;
        if self.configuration.compiler_identity().rules() == RuleSet::Gcc {
            reach.group = group;
        }
        if !inside_mark || self.gcc_option_decides(reach) {
            self.report_extension_in(spelling, origin, source_vectors, reach);
        }
    }

    /// [`Self::report_extension_since`] for a keyword, which GCC's C front
    /// end reports under `-Wpedantic`, though bcc reads keywords while it
    /// converts preprocessing tokens.
    pub(crate) fn report_keyword_extension(
        &mut self,
        spelling: &str,
        origin: FeatureOrigin,
        source_vectors: SourceVectors,
    ) {
        if self.report_pre_c2y_compat(None, spelling, source_vectors) {
            return;
        }
        let reach = ExtensionReach {
            gcc: GccFiling::Pedantic,
            clang_groups: self.clang_groups(None, spelling),
            ..self.reach(origin, None, ExtensionOption::Pedantic)
        };
        self.report_extension_in(spelling, origin, source_vectors, reach);
    }

    /// [`Self::report_extension_since`], for a diagnostic the options reach
    /// as `reach` says.
    fn report_extension_in(
        &mut self,
        spelling: &str,
        origin: FeatureOrigin,
        source_vectors: SourceVectors,
        reach: ExtensionReach,
    ) {
        let Some(severity) =
            self.extension_severity(origin, DiagnosticPolicy::Extension, source_vectors, reach)
        else {
            return;
        };
        self.emit_extension(spelling, origin, severity, source_vectors, reach);
    }

    /// How the warning options reach an extension diagnostic of syntax from
    /// `origin`, of `feature` where the caller names it, which a pragma
    /// names by `option`.
    fn reach(
        &self,
        origin: FeatureOrigin,
        feature: Option<Feature>,
        option: ExtensionOption,
    ) -> ExtensionReach {
        let gcc = match feature.and_then(Feature::gcc_filing) {
            | Some(filing) => filing,
            | None if self.parsing_started => GccFiling::Pedantic,
            | None => GccFiling::Preprocessor,
        };
        let clang = ExtensionClass::of(origin, feature, option == ExtensionOption::Everything);
        let group = match self.configuration.compiler_identity().rules() {
            | RuleSet::Clang => clang.clang_group(),
            | RuleSet::Gcc => match feature.and_then(Feature::gcc_group) {
                | Some(group) => group,
                | None => ExtensionGroup::Pedantic,
            },
        };
        ExtensionReach {
            option,
            clang,
            gcc,
            group,
            feature,
            clang_groups: None,
            cleared: false,
        }
    }

    /// What the settings at `source` make of an extension diagnostic the
    /// options reach as `reach` says, if they report it.
    fn extension_severity(
        &self,
        origin: FeatureOrigin,
        baseline: DiagnosticPolicy,
        source: SourceVectors,
        reach: ExtensionReach,
    ) -> Option<ErrorSeverity> {
        // GCC reports what it files under `-Wvla` or
        // `-Wdeclaration-after-statement` in every mode once the option is
        // on by its own name ([`Self::gcc_option_severity`]).
        let native = matches!(
            origin,
            FeatureOrigin::Standard(_) | FeatureOrigin::Removed { .. }
        ) && self.configuration.origin_is_native(origin);
        if native && !self.gcc_option_decides(reach) {
            return None;
        }
        // Clang's `-w` silences every diagnostic that is not an error by
        // default, whatever an option or a pragma made of it
        // (`DiagnosticIDs::getDiagnosticSeverity`), and GCC's every pedantic
        // warning before `-pedantic-errors` can make it an error
        // (`diagnostic_report_diagnostic` in `diagnostic.cc`). Only syntax the
        // mode does not accept stays an error.
        if self.configuration.suppress_warnings() && !matches!(baseline, DiagnosticPolicy::Error) {
            return None;
        }
        // A Clang pragma naming a group that holds the diagnostic.
        match self.group_pragma(reach, source) {
            | GroupPragma::Elsewhere => {},
            | GroupPragma::Unnamed => {
                let severity = self.command_line_extension_severity(baseline, reach)?;
                return (!self.withholds(
                    severity,
                    !matches!(baseline, DiagnosticPolicy::Error),
                    source,
                ))
                .then_some(severity);
            },
            | GroupPragma::Mapped(class, _) => {
                let severity = match class {
                    | PragmaClass::Ignored => return None,
                    | PragmaClass::Warning => ErrorSeverity::Warning,
                    | PragmaClass::Error => ErrorSeverity::Error,
                };
                return (!self.withholds(
                    severity,
                    !matches!(baseline, DiagnosticPolicy::Error),
                    source,
                ))
                .then_some(severity);
            },
        }
        let option = reach.option;
        // GCC makes no `-Wpedantic` report where an `__extension__` that
        // held the pragmas setting its `pedantic` flag has ended and
        // restored the flag clear, though their class is still in force.
        // The end restores an option the command line turned on by its
        // own name on, so its reports stay.
        if !matches!(baseline, DiagnosticPolicy::Error)
            && option != ExtensionOption::None
            && self.configuration.compiler_identity() == CompilerIdentity::Gcc
            && !self.gcc_option_decides(reach)
            && !self.gcc_option_on_by_name(reach)
            && self.gcc_pedantic_restored_clear(source)
        {
            return None;
        }
        let severity = if self.gcc_option_decides(reach) {
            self.gcc_option_severity(baseline, native, reach, source)?
        } else if reach.cleared {
            return None;
        } else if self.command_line_classifies(reach, source) {
            self.command_line_extension_severity(baseline, reach)?
        } else {
            match self.everything_class_outside_pedantic(option, source) {
                | Some(PragmaClass::Ignored) => return None,
                | Some(PragmaClass::Warning) => ErrorSeverity::Warning,
                | Some(PragmaClass::Error) => ErrorSeverity::Error,
                | None => policy_severity(self.extension_policy_at(option, source), baseline)?,
            }
        };
        (!self.withholds(
            severity,
            !matches!(baseline, DiagnosticPolicy::Error),
            source,
        ))
        .then_some(severity)
    }

    /// What the command line's warning options alone make of an extension
    /// diagnostic the options reach as `reach` says, where they classify it
    /// ([`Self::command_line_classifies`]): Clang's mapping of it
    /// ([`CompilerConfiguration::clang_extension_severity`]), or GCC's
    /// classification of a pedantic warning
    /// ([`CompilerConfiguration::gcc_pedantic_severity`]). The severity is
    /// final: `-w` and `-Werror` have had their say.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    ///
    /// [`CompilerConfiguration::clang_extension_severity`]: crate::configuration::CompilerConfiguration::clang_extension_severity
    /// [`CompilerConfiguration::gcc_pedantic_severity`]: crate::configuration::CompilerConfiguration::gcc_pedantic_severity
    fn command_line_extension_severity(
        &self,
        baseline: DiagnosticPolicy,
        reach: ExtensionReach,
    ) -> Option<ErrorSeverity> {
        let configuration = self.configuration;
        if configuration.compiler_identity().rules() == RuleSet::Clang {
            return configuration.clang_extension_severity(reach.clang);
        }
        // GCC files what Clang warns of by default under `-Wpedantic` too,
        // which enables it.
        let baseline = match reach.option {
            | ExtensionOption::Everything => DiagnosticPolicy::Extension,
            | _ => baseline,
        };
        let enabled = policy_severity(configuration.extension_policy(), baseline).is_some();
        configuration.gcc_pedantic_severity(enabled, reach.gcc, reach.group)
    }

    /// Whether GCC's own option alone decides an extension diagnostic the
    /// options reach as `reach` says: one GCC files under `-Wvla` or
    /// `-Wdeclaration-after-statement`
    /// ([`ExtensionGroup::gcc_outlasts_extension`]), which `pedwarn_c90`
    /// reports by the option's variable, the `pedantic` flag and the
    /// option's classification, the command line's or a pragma's
    /// ([`Self::gcc_option_severity`]).
    fn gcc_option_decides(&self, reach: ExtensionReach) -> bool {
        self.configuration.compiler_identity() == CompilerIdentity::Gcc
            && reach.gcc == GccFiling::Unclassified
            && reach.group.gcc_outlasts_extension()
    }

    /// Whether the command line turned on, by its own name, the GCC option
    /// an extension diagnostic the options reach as `reach` says is filed
    /// under (`-Wpointer-arith`, `-Wlong-long`), so that GCC reports it
    /// while its `pedantic` flag is clear: the option's variable is on at
    /// file scope, where the end of an `__extension__` restores it
    /// (`restore_extension_diagnostics` in GCC 14's `c-parser.cc`). The
    /// preprocessor's reports under `-Wvariadic-macros` need the flag too
    /// ([`CompilerConfiguration::gcc_own_option_severity`]).
    ///
    /// [`CompilerConfiguration::gcc_own_option_severity`]: crate::configuration::CompilerConfiguration::gcc_own_option_severity
    fn gcc_option_on_by_name(&self, reach: ExtensionReach) -> bool {
        reach.group != ExtensionGroup::Pedantic
            && self
                .configuration
                .gcc_own_option_severity(false, reach.gcc, reach.group, (false, None))
                .is_some()
    }

    /// GCC's severity for a diagnostic its own option decides
    /// ([`Self::gcc_option_decides`]) at `source`, as `pedwarn_c90` gives
    /// it: nothing while the option is off; a report in every mode whenever
    /// its `-W` or `-Werror=` form, or a `warning` or `error` pragma naming
    /// it, turned it on; and otherwise one only while GCC is pedantic about
    /// C90: its `pedantic` flag is set ([`Self::gcc_pedantic_at`]), the mode
    /// is one before C99 (`native` says the syntax belongs to the mode), and
    /// no `__extension__` encloses the syntax (`reach.cleared`), which
    /// clears `warn_c90_c99_compat` as well as the flag. The report is a
    /// pedantic warning, which `-pedantic-errors` makes an error, only
    /// while GCC is pedantic about C90; elsewhere, so from C99 on and
    /// inside `__extension__`, it is the plain warning `-Werror` alone
    /// promotes. A pragma naming `-Wpedantic` classifies none of these
    /// diagnostics. The severity is final.
    /// GCC 14, `c-errors.cc` (`pedwarn_c90`) and `c-parser.cc`
    /// (`disable_extension_diagnostics`). C99: §5.1.1.3 paragraph 1, p. 11;
    /// PDF p. 23.
    fn gcc_option_severity(
        &self,
        baseline: DiagnosticPolicy,
        native: bool,
        reach: ExtensionReach,
        source: SourceVectors,
    ) -> Option<ErrorSeverity> {
        if matches!(baseline, DiagnosticPolicy::Error) {
            return Some(ErrorSeverity::Error);
        }
        let pragmas = self.gcc_option_pragmas_at(reach.group, source);
        let severity = |pedantic| {
            self.configuration
                .gcc_own_option_severity(pedantic, reach.gcc, reach.group, pragmas)
        };
        let by_name = severity(false);
        let pedantic = !native && self.gcc_pedantic_at(source, reach.cleared);
        if !pedantic || (reach.cleared && by_name.is_none()) {
            return by_name;
        }
        severity(true)
    }

    /// Whether the options have settled the severity of an extension
    /// diagnostic they reach as `reach` says at `source`, so that no pragma
    /// classifies it again when it is queued: the command line's
    /// ([`Self::command_line_classifies`]), or GCC's own option's
    /// ([`Self::gcc_option_decides`]).
    fn severity_is_settled(&self, reach: ExtensionReach, source: SourceVectors) -> bool {
        self.gcc_option_decides(reach) || self.command_line_classifies(reach, source)
    }

    /// Whether the command line alone classifies an extension diagnostic the
    /// options reach as `reach` says at `source`: where no pragma naming an
    /// option that reaches it governs it, under Clang's rules or GCC's, as
    /// their pragmas leave the command line's classification of every other
    /// option standing. What GCC's preprocessor reports
    /// ([`GccFiling::Preprocessor`]) stays the extension policy's.
    fn command_line_classifies(&self, reach: ExtensionReach, source: SourceVectors) -> bool {
        reach.option != ExtensionOption::None
            && (self.configuration.compiler_identity().rules() == RuleSet::Clang
                || (self.configuration.compiler_identity() == CompilerIdentity::Gcc
                    && reach.gcc != GccFiling::Preprocessor))
            && !self.extension_pragma_governs(reach.group, source)
    }

    /// Queues an extension diagnostic the options reach as `reach` says: one
    /// whose severity the options settled is final
    /// ([`Self::severity_is_settled`]); a pragma classifies the others.
    fn queue_extension(
        &mut self,
        source: SourceVectors,
        error: TranslationError<'tu>,
        severity: ErrorSeverity,
        reach: ExtensionReach,
    ) {
        match self.group_pragma(reach, source) {
            | GroupPragma::Mapped(_, fatal) => self.push_mapped_extension(error, severity, fatal),
            | GroupPragma::Unnamed => self.push_final_extension(error, severity),
            | GroupPragma::Elsewhere if self.severity_is_settled(reach, source) =>
                self.push_final_extension(error, severity),
            | GroupPragma::Elsewhere => self.classified_extension(source, error, reach.option),
        }
    }

    /// The Clang groups that hold the extension diagnostic of `feature`
    /// spelled `spelling`, under Clang's rules where bcc knows them.
    fn clang_groups(&self, feature: Option<Feature>, spelling: &str) -> Option<ClangGroups> {
        (self.configuration.compiler_identity().rules() == RuleSet::Clang)
            .then(|| crate::configuration::clang_extension_groups(feature, spelling))
            .flatten()
    }

    /// What the Clang pragmas make of an extension diagnostic the options
    /// reach as `reach` says: one of `-Wc11-extensions` or `-Wc23-extensions`
    /// follows the latest pragma naming a group that holds it while a pragma
    /// naming either is in force ([`Self::clang_group_pragma_at`]); any other
    /// is decided as before such pragmas were read.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    fn group_pragma(&self, reach: ExtensionReach, source: SourceVectors) -> GroupPragma {
        match reach.clang_groups {
            | Some(groups) if !reach.cleared => self.clang_group_pragma_at(groups, source),
            | _ => GroupPragma::Elsewhere,
        }
    }

    /// Whether GCC's `-Werror`, or its `-Werror=pedantic`, made the extension
    /// diagnostic at `source` the error `severity` says, which its format
    /// names, unlike one `-pedantic-errors` made
    /// (`print_option_information` in `diagnostic.cc`).
    fn gcc_promoted(
        &self,
        severity: ErrorSeverity,
        reach: ExtensionReach,
        source: SourceVectors,
    ) -> bool {
        severity == ErrorSeverity::Error
            && self.configuration.compiler_identity() == CompilerIdentity::Gcc
            && !self.configuration.pedantic_errors()
            && self.severity_is_settled(reach, source)
    }

    /// Queues an extension diagnostic at the `severity` the command line's
    /// options settled, which the reporter must not change: `-Werror` has had
    /// its say, and `-Wno-error=` may have kept it a warning. Only where the
    /// reporter would give it another severity does it carry this one
    /// ([`TranslationError::configured_severity`]). `-Wfatal-errors` still
    /// makes such an error fatal. The diagnostic keeps its own severity for
    /// its words, which may name the `-Werror` that promoted it.
    fn push_final_extension(&mut self, error: TranslationError<'tu>, severity: ErrorSeverity) {
        if error.configured_severity(self) == severity {
            self.pending_errors.push_back(error);
        } else {
            self.push_reclassified_extension(error, severity);
        }
    }

    #[cold]
    #[inline(never)]
    fn push_reclassified_extension(
        &mut self,
        mut error: TranslationError<'tu>,
        severity: ErrorSeverity,
    ) {
        if let TranslationError::Parsing(parsing) = &mut error {
            parsing.severity = severity;
            parsing.severity_is_final = true;
            self.pending_errors.push_back(error);
            return;
        }
        let error = self.tu_arena().alloc(error);
        self.pending_errors
            .push_back(TranslationError::Classified(ClassifiedError {
                error,
                severity,
                fatal: false,
                mapped: false,
            }));
    }

    /// Queues the diagnostic the options reach as `reach` says once the policy
    /// has asked for one. Callers inline only the policy checks above.
    #[cold]
    #[inline(never)]
    fn emit_extension(
        &mut self,
        spelling: &str,
        origin: FeatureOrigin,
        severity: ErrorSeverity,
        source_vectors: SourceVectors,
        reach: ExtensionReach,
    ) {
        let spelling = self.diagnostic_text(spelling);
        let at = source_vectors;
        let source_vectors = self.file_location(source_vectors);
        let suppressed = self.tu_arena().alloc(Cell::new(false));
        let gcc_promotion = match reach.gcc {
            | _ if !self.gcc_names_werror_pedantic(severity, reach) => GccPromotion::None,
            | GccFiling::Unclassified if reach.group == ExtensionGroup::Pedantic =>
                GccPromotion::Werror,
            | _ => GccPromotion::WerrorGroup,
        };
        self.queue_extension(
            at,
            TranslationError::Extension(ExtensionDiagnostic {
                suppressed,
                spelling,
                origin,
                severity,
                // `pedwarn_c23` names `-Wpedantic` unless the command line
                // named `-Wc23-c2y-compat`.
                group: if reach.group == ExtensionGroup::C23C2yCompat
                    && !self.gcc_option_on_by_name(reach)
                {
                    ExtensionGroup::Pedantic
                } else {
                    reach.group
                },
                feature: reach.feature,
                gcc_promotion,
                source_vectors,
            }),
            severity,
            reach,
        );
    }

    /// Retains a phase's typed explanation while sharing suppression and
    /// severity. Non-accepted features always diagnose as errors.
    /// C99: §4p6, p. 7; PDF p. 19; §5.1.1.3p1, p. 11; PDF p. 23.
    pub(crate) fn report_extension_diagnostic(
        &mut self,
        feature: Feature,
        baseline: DiagnosticPolicy,
        source: SourceVectors,
        diagnostic: impl FnOnce(ErrorSeverity) -> TranslationError<'tu>,
    ) {
        self.report_gcc_tagged_extension(feature, baseline, source, |severity, _| {
            diagnostic(severity)
        });
    }

    /// [`Self::report_extension_diagnostic`] for a diagnostic that writes
    /// GCC's option tag itself: `diagnostic` also learns whether GCC names
    /// `-Werror=pedantic` there ([`Self::gcc_names_werror_pedantic`]).
    pub(crate) fn report_gcc_tagged_extension(
        &mut self,
        feature: Feature,
        baseline: DiagnosticPolicy,
        source: SourceVectors,
        diagnostic: impl FnOnce(ErrorSeverity, bool) -> TranslationError<'tu>,
    ) {
        let baseline = if self.configuration.accepts(feature) {
            baseline
        } else {
            DiagnosticPolicy::Error
        };
        // Clang's `-Wpedantic` holds what it reports only on request, not
        // what it warns of by default (`InferPedantic` in
        // `ClangDiagnosticsEmitter.cpp`), and no option holds an error.
        let option = match baseline {
            | DiagnosticPolicy::Extension => ExtensionOption::Pedantic,
            | DiagnosticPolicy::Warning => ExtensionOption::Everything,
            | DiagnosticPolicy::WarningOnly | DiagnosticPolicy::Error => ExtensionOption::None,
        };
        let reach = ExtensionReach {
            clang_groups: self.clang_groups(Some(feature), ""),
            ..self.reach(feature.origin(), Some(feature), option)
        };
        if let Some(severity) = self.extension_severity(feature.origin(), baseline, source, reach) {
            let own = if self.gcc_promoted(severity, reach, source) {
                ErrorSeverity::Warning
            } else {
                severity
            };
            let werror = self.gcc_names_werror_pedantic(severity, reach);
            self.queue_extension(source, diagnostic(own, werror), severity, reach);
        }
    }

    /// Whether GCC's format names `-Werror=pedantic` after a `-pedantic`
    /// report the options reach as `reach` says, of `severity`: an error
    /// that `-pedantic-errors` did not make, so one that `-Werror`,
    /// `-Werror=pedantic` or `#pragma GCC diagnostic error "-Wpedantic"`
    /// made of the warning (`compiler_diagnostic_option_name` in GCC's
    /// `opts.cc`, which names the option alone for an error
    /// `-pedantic-errors` made, as `diagnostic_report_diagnostic` takes it
    /// for the report's own kind).
    fn gcc_names_werror_pedantic(&self, severity: ErrorSeverity, reach: ExtensionReach) -> bool {
        severity == ErrorSeverity::Error
            && self.configuration.compiler_identity() == CompilerIdentity::Gcc
            && !self.configuration.pedantic_errors()
            && reach.option != ExtensionOption::None
            && reach.gcc != GccFiling::Preprocessor
    }

    /// Whether semantic analysis reports a parameter without a name in a
    /// function definition at `source`, in its own words, rather than the
    /// parser as a C23 extension: where a diagnostic pragma governs it (or
    /// the identity's rules are neither Clang's nor GCC's), the extension
    /// policy leaves the extension unreported, and no pragma naming Clang's
    /// `-Weverything` reaches it. Where the command line alone classifies it
    /// ([`Self::command_line_classifies`]), the parser reports it as its
    /// compiler does, in order with the other C23 extensions.
    /// C99: §6.9.1 paragraph 5, p. 141; PDF p. 153.
    pub(crate) fn unnamed_parameter_left_to_analysis(&self, source: SourceVectors) -> bool {
        let reach = ExtensionReach {
            option:       ExtensionOption::Everything,
            clang:        ExtensionClass::C23ByDefault,
            gcc:          GccFiling::Pedantic,
            group:        ExtensionGroup::C23Extensions,
            feature:      Some(Feature::UnnamedDefinitionParameters),
            clang_groups: self.clang_groups(
                Some(Feature::UnnamedDefinitionParameters),
                UNNAMED_PARAMETER,
            ),
            cleared:      false,
        };
        self.group_pragma(reach, source) == GroupPragma::Elsewhere
            && !self.command_line_classifies(reach, source)
            && self.extension_policy_at(reach.option, source) == ExtensionPolicy::Allow
            && self
                .everything_class_outside_pedantic(reach.option, source)
                .is_none()
    }

    /// Typed preprocessor adapter; payloads keep their labels, notes and help.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(crate) fn preprocessor_extension(
        &mut self,
        feature: Feature,
        baseline: DiagnosticPolicy,
        source: SourceVectors,
        payload: impl FnOnce(ErrorSeverity) -> super::preprocessing::PreprocessorErrorType<'tu>,
    ) {
        self.report_extension_diagnostic(feature, baseline, source, |severity| {
            TranslationError::Preprocessing(super::preprocessing::PreprocessorError {
                error_type:     payload(severity),
                source_vectors: source,
            })
        });
    }

    /// Reports `__VA_OPT__` outside a variadic macro, which Clang warns of
    /// by default under `-Wvariadic-macros` alone (`ext_pp_bad_vaopt_use`,
    /// an `ExtWarn`): under Clang's rules, where no diagnostic pragma
    /// governs it, that option's forms classify it with the rest of its
    /// group ([`ExtensionClass::VariadicMacrosByDefault`]); elsewhere the
    /// extension policy decides, as for any preprocessing diagnostic.
    /// C23: §6.10.5 paragraph 5, p. 178; PDF p. 191.
    pub(crate) fn report_misplaced_va_opt(
        &mut self,
        error: super::preprocessing::PreprocessorError<'tu>,
    ) {
        let reach = ExtensionReach {
            option:       ExtensionOption::Everything,
            clang:        ExtensionClass::VariadicMacrosByDefault,
            gcc:          GccFiling::Preprocessor,
            group:        ExtensionGroup::VariadicMacros,
            feature:      None,
            clang_groups: None,
            cleared:      false,
        };
        let source = error.source_vectors;
        if self.configuration.compiler_identity().rules() != RuleSet::Clang
            || !self.command_line_classifies(reach, source)
        {
            self.preprocessor_error(error);
            return;
        }
        if let Some(severity) = self.configuration.clang_extension_severity(reach.clang)
            && !self.withholds(severity, true, source)
        {
            self.push_final_extension(TranslationError::Preprocessing(error), severity);
        }
    }

    /// Withdraws the pending preprocessing or extension diagnostic at
    /// `index`. An already suppressed placeholder takes its place, so every
    /// other pending diagnostic keeps its queue position, which the parser
    /// records while it runs.
    pub(crate) fn withdraw_pending_error(&mut self, index: usize) {
        let suppressed = self.tu_arena().alloc(Cell::new(false));
        let Some(slot) = self.pending_errors.iter_mut().nth(index) else {
            return;
        };
        debug_assert!(
            matches!(
                slot,
                TranslationError::Preprocessing(_)
                    | TranslationError::Extension(_)
                    | TranslationError::Classified(_)
            ),
            "only preprocessing and extension diagnostics are withdrawn"
        );
        if slot.is_suppressed() {
            return;
        }
        *slot = TranslationError::Extension(ExtensionDiagnostic {
            suppressed,
            spelling: "",
            origin: FeatureOrigin::Gnu,
            severity: ErrorSeverity::Warning,
            group: ExtensionGroup::Pedantic,
            feature: None,
            gcc_promotion: GccPromotion::None,
            source_vectors: SourceVectors::default(),
        });
        self.suppress_extension(suppressed);
    }
}

/// Shared severity for extensions and policy-governed constraints or quality.
/// C99: §4p6, p. 7; PDF p. 19; §5.1.1.3p1, p. 11; PDF p. 23.
pub(crate) fn policy_severity(
    policy: ExtensionPolicy,
    baseline: DiagnosticPolicy,
) -> Option<ErrorSeverity> {
    if matches!(baseline, DiagnosticPolicy::Error) {
        return Some(ErrorSeverity::Error);
    }
    if matches!(baseline, DiagnosticPolicy::WarningOnly) {
        return Some(ErrorSeverity::Warning);
    }
    match policy {
        | ExtensionPolicy::Allow =>
            matches!(baseline, DiagnosticPolicy::Warning).then_some(ErrorSeverity::Warning),
        | ExtensionPolicy::Warn => Some(ErrorSeverity::Warning),
        | ExtensionPolicy::Deny => Some(ErrorSeverity::Error),
    }
}

/// The warning option that holds an extension diagnostic, which decides the
/// diagnostic pragmas that reach it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExtensionOption {
    /// `-Wpedantic`, and Clang's `-Weverything`, which holds it.
    Pedantic,
    /// Only Clang's `-Weverything`, for what Clang warns of by default outside
    /// `-Wpedantic`, such as its `-Wc23-extensions`. GCC files it under
    /// `-Wpedantic`.
    Everything,
    /// One this code does not track, whose own group, if any, classifies it.
    None,
}

/// How the warning options reach an extension diagnostic: by the option a
/// pragma names it by, the class Clang's command-line options map, and where
/// GCC files it; and the group its tag names under the identity's rules.
#[derive(Clone, Copy)]
struct ExtensionReach {
    option:       ExtensionOption,
    clang:        ExtensionClass,
    gcc:          GccFiling,
    group:        ExtensionGroup,
    feature:      Option<Feature>,
    /// The Clang groups that hold the diagnostic, where bcc knows them
    /// ([`crate::configuration::clang_extension_groups`]).
    clang_groups: Option<ClangGroups>,
    /// Whether an `__extension__` operand or marked declaration encloses
    /// the syntax, which GCC reads with `pedantic` cleared. Only a
    /// diagnostic GCC still makes there is reported with it set
    /// ([`Context::report_extension_inside_mark`]).
    cleared:      bool,
}

/// Baseline for a diagnostic controlled by the extension policy.
/// C99: §5.1.1.3p1, p. 11; PDF p. 23 leaves severity to the implementation.
#[derive(Clone, Copy)]
pub(crate) enum DiagnosticPolicy {
    Extension,
    Warning,
    /// Clang's object-like -Wexpansion-to-defined is not pedantic-promoted.
    WarningOnly,
    Error,
}

#[derive(Debug)]
pub(crate) struct ExtensionDiagnostic<'tu> {
    /// Arena-stable suppression marker; FIFO diagnostics keep their order.
    pub(crate) suppressed:     &'tu Cell<bool>,
    spelling:                  &'tu str,
    origin:                    FeatureOrigin,
    severity:                  ErrorSeverity,
    /// The group the tag names.
    group:                     ExtensionGroup,
    /// The feature, where the reporter named it.
    feature:                   Option<Feature>,
    gcc_promotion:             GccPromotion,
    pub(super) source_vectors: SourceVectors,
}

/// What GCC's format names in place of the group after an extension
/// diagnostic that its `-Werror` or `-Werror=pedantic` made an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GccPromotion {
    None,
    /// `-Werror`, for a warning GCC files under no option.
    Werror,
    /// `-Werror=` and the group.
    WerrorGroup,
}

impl<'tu> ExtensionDiagnostic<'tu> {
    pub(crate) fn spelling(&self) -> &'tu str {
        self.spelling
    }
}

impl Display for ExtensionDiagnostic<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self.origin {
            // GCC 15's words for a named jump
            // (`c_parser_statement_after_labels`).
            | FeatureOrigin::Standard(_)
                if self.feature == Some(Feature::NamedLoops)
                    && matches!(self.spelling, "break" | "continue") =>
                write!(
                    f,
                    "ISO C does not support '{}' statement with an identifier operand before C2Y",
                    self.spelling
                ),
            // Clang's words (`ext_c2y_alignof_incomplete_array`), for
            // `Context::report_alignof_incomplete_array`, the one diagnostic
            // under `-Wc2y-extensions` that names no feature.
            | FeatureOrigin::Standard(standard)
                if self.group == ExtensionGroup::C2yExtensions
                    && self.feature.is_none()
                    && self.spelling == "alignof" =>
                write!(
                    f,
                    "'{}' on an incomplete array type is a {} extension",
                    self.spelling,
                    standard.name()
                ),
            | FeatureOrigin::Standard(standard) =>
                write!(f, "'{}' is a {} extension", self.spelling, standard.name()),
            | FeatureOrigin::Removed { since, removed } => write!(
                f,
                "'{}' is a {} feature removed in {}",
                self.spelling,
                since.name(),
                removed.name()
            ),
            | FeatureOrigin::Gnu => write!(f, "'{}' is a GNU extension", self.spelling),
            | FeatureOrigin::Msvc(_) => write!(f, "'{}' is an MSVC extension", self.spelling),
        }
    }
}

/// Clang 23's words for the C2y syntax it reports before C2y in words of
/// its own (`ext_c2y_generic_with_type_arg`, `ext_c2y_case_range`,
/// `ext_c2y_octal_literal`, `ext_c2y_imaginary_constant`, `ext_counter`),
/// where `'SPELLING' is a C2y extension` is not them.
fn clang_c2y_words(feature: Option<Feature>) -> Option<&'static str> {
    Some(match feature? {
        | Feature::GenericTypeOperand =>
            "passing a type argument as the first operand to '_Generic' is a C2y extension",
        | Feature::CaseRanges => "case ranges are a C2y extension",
        | Feature::OctalPrefix => "octal integer literals are a C2y extension",
        | Feature::ImaginaryConstants => "imaginary constants are a C2y extension",
        | Feature::Counter => "'__COUNTER__' is a C2y extension",
        | _ => return None,
    })
}

/// Clang 23's `-Wpre-c2y-compat` words for C2y syntax in C2y: `feature`, or
/// the keyword `spelling` without one.
fn clang_pre_c2y_words(feature: Option<Feature>, spelling: &str) -> Option<&'static str> {
    Some(match (feature, spelling) {
        | (None, "_Countof") => "'_Countof' is incompatible with C standards before C2y",
        | (Some(Feature::GenericTypeOperand), _) =>
            "passing a type argument as the first operand to '_Generic' is incompatible with C \
             standards before C2y",
        | (Some(Feature::CaseRanges), _) =>
            "case ranges are incompatible with C standards before C2y",
        | (Some(Feature::OctalPrefix), _) =>
            "octal integer literals are incompatible with standards before C2y",
        | (Some(Feature::DelimitedEscapes), _) =>
            "delimited escape sequences are incompatible with C standards before C2y",
        | (Some(Feature::ImaginaryConstants), "imaginary constant") =>
            "imaginary constants are incompatible with C standards before C2y",
        | (Some(Feature::Counter), _) => "'__COUNTER__' is incompatible with standards before C2y",
        | _ => return None,
    })
}

impl std::error::Error for ExtensionDiagnostic<'_> {}

impl GetSeverity for ExtensionDiagnostic<'_> {
    fn severity(&self) -> ErrorSeverity {
        self.severity
    }
}

impl GetPosition for ExtensionDiagnostic<'_> {
    fn position(&self, context: &Context<'_>) -> SourcePosition {
        self.source_vectors.position(context)
    }
}

impl GetSourceVectors for ExtensionDiagnostic<'_> {
    fn source_vectors(&self, _context: &mut Context<'_>) -> SourceVectors {
        self.source_vectors
    }
}

impl ToDiagnostic for ExtensionDiagnostic<'_> {
    fn diagnostic_in<'d>(
        &self,
        context: &Context<'_>,
        source: SourceVectors,
        arena: &'d Bump,
    ) -> Diagnostic<'d> {
        use crate::configuration::DiagnosticFormat as F;
        // GCC names the option that made the warning an error; Clang names
        // `-Werror` before the group on every extension diagnostic that is
        // an error (`printDiagnosticOptions` in `TextDiagnosticPrinter.cpp`).
        let format = context.configuration.diagnostic_format();
        let group = self.group.name();
        let option = match (format, self.gcc_promotion) {
            | (F::Gcc, GccPromotion::Werror) => "-Werror",
            | (F::Gcc, GccPromotion::WerrorGroup) => format_in!(arena, "-Werror={group}"),
            | (F::Clang, _) if self.severity == ErrorSeverity::Error =>
                format_in!(arena, "-Werror,-W{group}"),
            | _ => format_in!(arena, "-W{group}"),
        };
        // GCC's own words for what it files under `-Wvla` and
        // `-Wdeclaration-after-statement`, the same in every mode
        // (`warn_variable_length_array` in `c-decl.cc`, though without the
        // declared name; `c_parser_compound_statement_nostart`).
        let message = match (format, self.group, self.origin) {
            | (
                F::Gcc,
                ExtensionGroup::Vla | ExtensionGroup::DeclarationAfterStatement,
                FeatureOrigin::Standard(crate::configuration::CStandard::C99),
            ) => format_in!(arena, "ISO C90 forbids {} [{option}]", self.spelling),
            // Each compiler's words for a bit-precise integer constant
            // before C23 (GCC 14's `cpp_classify_number`, Clang's
            // `ext_c23_bitint_suffix`).
            | (F::Gcc, ..) if self.feature == Some(Feature::BitIntSuffixes) => format_in!(
                arena,
                "ISO C does not support literal 'wb' suffixes before C23 [{option}]"
            ),
            | (F::Clang, ..) if self.feature == Some(Feature::BitIntSuffixes) => format_in!(
                arena,
                "'_BitInt' suffix for literals is a C23 extension [{option}]"
            ),
            | (_, ExtensionGroup::PreC2yCompat, _) => format_in!(
                arena,
                "{} [{option}]",
                clang_pre_c2y_words(self.feature, self.spelling).unwrap_or_default()
            ),
            | (_, ExtensionGroup::C2yExtensions, _) if clang_c2y_words(self.feature).is_some() =>
                format_in!(
                    arena,
                    "{} [{option}]",
                    clang_c2y_words(self.feature).unwrap_or_default()
                ),
            | _ => format_in!(arena, "{self} [{option}]"),
        };
        let explanation = Explanation::new(arena, message).option_suffix();
        // bcc's own format keeps the label and note semantic analysis gives
        // the same requirement where the parser leaves it to analysis.
        // C99: §6.9.1 paragraph 5, p. 141; PDF p. 153.
        let explanation = match (format, self.feature) {
            | (F::Bcc, Some(Feature::UnnamedDefinitionParameters)) => {
                let kind = super::semantic_analysis::SemanticErrorKind::UnnamedDefinitionParameter;
                explanation.label(kind.label()).note(kind.explanation().1)
            },
            | _ => explanation,
        };
        explanation.at(self.severity, source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuration::{
        CStandard,
        CompilerConfiguration,
        MsvcFeature,
    };
    #[test]
    fn shared_policy_covers_extension_warning_and_hard_error_baselines() {
        for (policy, extension, warning) in [
            (ExtensionPolicy::Allow, None, ErrorSeverity::Warning),
            (
                ExtensionPolicy::Warn,
                Some(ErrorSeverity::Warning),
                ErrorSeverity::Warning,
            ),
            (
                ExtensionPolicy::Deny,
                Some(ErrorSeverity::Error),
                ErrorSeverity::Error,
            ),
        ] {
            assert_eq!(
                policy_severity(policy, DiagnosticPolicy::Extension),
                extension
            );
            assert_eq!(
                policy_severity(policy, DiagnosticPolicy::Warning),
                Some(warning)
            );
            assert_eq!(
                policy_severity(policy, DiagnosticPolicy::WarningOnly),
                Some(ErrorSeverity::Warning)
            );
            assert_eq!(
                policy_severity(policy, DiagnosticPolicy::Error),
                Some(ErrorSeverity::Error)
            );
        }
    }

    #[test]
    fn shared_emitter_applies_policy_and_suppresses_native_standard_features() {
        for standard in [CStandard::C89, CStandard::C11] {
            for policy in [
                ExtensionPolicy::Allow,
                ExtensionPolicy::Warn,
                ExtensionPolicy::Deny,
            ] {
                let tu = Bump::new();
                let configuration = CompilerConfiguration::new(standard, policy)
                    .with_gnu_extensions(true)
                    .with_msvc_extensions(true);
                let mut context = Context::with_configuration(&tu, configuration);
                let file = context.add_synthetic_source_file(
                    std::path::Path::new("<extension>"),
                    "_Static_assert",
                );
                let source = context.create_source_vectors(
                    SourcePosition::default(),
                    file,
                    "_Static_assert".len(),
                );
                context.report_extension(Feature::StaticAssert, "_Static_assert", source);
                context.report_extension(Feature::ImplicitInt, "implicit int", source);
                context.report_extension(Feature::GnuAttribute, "__attribute__", source);
                context.report_extension_since(
                    "__declspec",
                    FeatureOrigin::Msvc(MsvcFeature::Declspec),
                    source,
                );
                let expected = if policy == ExtensionPolicy::Allow {
                    0
                } else {
                    2 + usize::from(standard < CStandard::C11)
                        + usize::from(standard >= CStandard::C99)
                };
                assert_eq!(context.pending_error_count(), expected);
                while let Some(error) = context.pop_pending_error() {
                    assert_eq!(
                        error.severity(),
                        if policy == ExtensionPolicy::Warn {
                            ErrorSeverity::Warning
                        } else {
                            ErrorSeverity::Error
                        }
                    );
                    let diagnostic = error.diagnostic_in(&context, source, &tu);
                    assert_ne!(diagnostic.message, "");
                }
            }
        }
    }
    /// A withdrawn report stays in the queue as a suppressed placeholder,
    /// which [`Context::pending_error_count`] leaves out and raw queue
    /// positions count: a split at a raw position takes the placeholder's
    /// count with it, and appending counts it back in, so the count of
    /// pending diagnostics is right at each step (an imaginary constant
    /// whose real part is no constant withdraws its report in phase 6).
    #[test]
    fn withdrawn_reports_split_and_append_at_raw_positions() {
        use crate::{
            translation_phases::preprocessing::{
                PreprocessorError,
                PreprocessorErrorType,
            },
            util::bump::ArenaVec,
        };
        let tu = Bump::new();
        let configuration = CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Warn)
            .with_gnu_extensions(true);
        let mut context = Context::with_configuration(&tu, configuration);
        let file = context.add_synthetic_source_file(std::path::Path::new("<queue>"), "1if");
        let source = context.create_source_vectors(SourcePosition::default(), file, 3);
        context.report_extension(Feature::GnuAttribute, "__attribute__", source);
        assert_eq!(context.pending_error_count(), 1);
        let report = context.pending_queue_length() - 1;
        context.preprocessor_error(PreprocessorError {
            error_type:     PreprocessorErrorType::LanguageConstraint("no constant"),
            source_vectors: source,
        });
        context.withdraw_pending_error(report);
        assert_eq!(context.pending_error_count(), 1);
        assert_eq!(context.pending_queue_length(), 2);
        // A split at the raw position before the placeholder takes both.
        let mut moved = ArenaVec::new_in(&tu);
        moved.extend(context.split_off_pending_errors(report));
        assert_eq!(moved.len(), 2);
        assert_eq!(context.pending_error_count(), 0);
        assert_eq!(context.pending_queue_length(), 0);
        context.append_pending_errors(moved.drain(..));
        assert_eq!(context.pending_error_count(), 1);
        assert_eq!(context.pending_queue_length(), 2);
        // One after it keeps the placeholder and takes the error.
        moved.extend(context.split_off_pending_errors(report + 1));
        assert_eq!(moved.len(), 1);
        assert_eq!(context.pending_error_count(), 0);
        assert_eq!(context.pending_queue_length(), 1);
        context.append_pending_errors(moved.drain(..));
        assert_eq!(context.pending_error_count(), 1);
        let error = context.pop_pending_error().expect("the error is pending");
        assert_eq!(error.severity(), ErrorSeverity::Error);
        assert!(context.pop_pending_error().is_none());
        assert_eq!(context.pending_error_count(), 0);
    }
}
