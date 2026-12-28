//! Parser diagnostics and their rendering.
//!
//! Translation phase 7 syntax analysis (§5.1.1.2 paragraph 1, p. 10;
//! PDF p. 22) must produce at least one diagnostic for every syntax-rule or
//! constraint violation in a translation unit (§5.1.1.3 paragraph 1, p. 11;
//! PDF p. 23). Their form is implementation-defined; bcc-rust renders each
//! as a structured message with source provenance. Diagnostics the standard
//! does not require, such as repeated qualifiers, are warnings (footnote 8,
//! p. 11; PDF p. 23 lets an implementation emit any number).

use std::fmt::{
    self,
    Debug,
    Display,
    Formatter,
    Result as FmtResult,
};

use super::{
    Parser,
    grammar::ProductionKind,
    syntax::{
        Expression,
        ExpressionType,
        StorageClass,
    },
};
use crate::{
    diagnostics::{
        Diagnostic,
        Explanation,
        ToDiagnostic,
        format_in,
        quote_spelling,
    },
    translation_phases::{
        Context,
        ErrorSeverity,
        GetPosition,
        GetSeverity,
        GetSourceFileIndex,
        GetSourceVectors,
        SourcePosition,
        SourceVector,
        SourceVectors,
        TranslationError,
        preprocessing::{
            KeywordTokenType,
            OperatorTokenType,
            StringTokenType,
            Token,
            TokenType,
        },
    },
    util::bump::Bump,
};

impl<'tu> Parser<'_, 'tu, '_> {
    /// Emits one structured diagnostic and records whether it was a hard error.
    ///
    /// C99: syntax-rule and constraint violations require at least one
    /// diagnostic under §5.1.1.3, p. 11; PDF p. 23: implementations must
    /// “produce at least one diagnostic message”.
    #[cold]
    #[inline(never)]
    pub(super) fn report(&mut self, error_type: ParserErrorType<'tu>, token: Option<Token>) {
        self.report_with_feature(error_type, token, None);
    }

    /// Typed extension diagnostic, including non-accepted syntax.
    /// C99: §4p6, p. 7; PDF p. 19; §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn extension_diagnostic(
        &mut self,
        feature: crate::configuration::Feature,
        error_type: ParserErrorType<'tu>,
        token: Option<Token>,
    ) {
        self.report_with_feature(error_type, token, Some(feature));
    }

    fn report_with_feature(
        &mut self,
        error_type: ParserErrorType<'tu>,
        token: Option<Token>,
        feature: Option<crate::configuration::Feature>,
    ) {
        let warning_group = error_type.warning_group();
        if warning_group == Some(ParserWarningGroup::RepeatedSpecifiers)
            && !self.context.configuration.repeated_specifier_warnings()
        {
            return;
        }
        if error_type.severity() == ErrorSeverity::Error
            && !error_type.leaves_syntax_intact()
            && !matches!(error_type, ParserErrorType::EmptyTranslationUnit)
        {
            self.hard_error_count += 1;
        }
        let found_spelling = token.map(|token| -> &str {
            match token.kind {
                | TokenType::String(StringTokenType::String(contents)) => self
                    .context
                    .literal_spelling_in(self.context.tu_arena(), self.arena, contents, ""),
                | TokenType::String(StringTokenType::WideString(contents)) => self
                    .context
                    .literal_spelling_in(self.context.tu_arena(), self.arena, contents, "L"),
                | _ => self.context.diagnostic_text(
                    self.context
                        .string_cache
                        .at(token.contents)
                        .trim_end_matches('\0'),
                ),
            }
        });
        let source_vectors = match token {
            | Some(token) => token.source_vectors,
            | None => self.missing_syntax_source(),
        };
        // Clang's missing-declarations warning remains suppressible in system
        // headers even when -pedantic-errors promotes it to an error.
        if matches!(error_type, ParserErrorType::MemberDeclaresNothing)
            && self
                .context
                .withholds(ErrorSeverity::Warning, false, source_vectors)
        {
            return;
        }
        // Plain `_Complex` means `_Complex double`: Clang warns, GCC only
        // under `-pedantic`; `-pedantic-errors` makes it an error in both,
        // though `-w` and a system header silence it first. TCC refuses
        // `_Complex` altogether.
        let plain_complex = matches!(error_type, ParserErrorType::IncompleteComplexTypeSpecifier)
            && self.context.configuration.compiler_identity()
                != crate::configuration::CompilerIdentity::Tcc;
        if plain_complex
            && (self.context.configuration.suppress_warnings()
                || self
                    .context
                    .withholds(ErrorSeverity::Warning, false, source_vectors))
        {
            return;
        }
        // Clang's warning has no group, so the command line decides it, an
        // error wherever `-pedantic-errors` appeared, and only a pragma naming
        // `-Weverything` reaches it.
        // GCC's is a `-Wpedantic` diagnostic, which its pedantic options enable
        // and make errors, and a pragma naming that option governs it.
        let clang_rules = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang;
        let plain_complex_severity = plain_complex.then(|| {
            if clang_rules {
                use crate::configuration::PragmaClass as Class;
                let class = self.context.everything_class_at(source_vectors);
                let error = match class {
                    | Some(class) => class == Class::Error,
                    | None => self.context.configuration.pedantic_errors(),
                };
                (class != Some(Class::Ignored)).then_some(if error {
                    ErrorSeverity::Error
                } else {
                    ErrorSeverity::Warning
                })
            } else {
                let configuration = self.context.configuration_at(source_vectors);
                // `-Werror=pedantic` enables it as an error, or as a warning
                // after `-Wno-error=pedantic`; `-w` silenced it above.
                let policy = crate::translation_phases::policy_severity(
                    configuration.extension_policy(),
                    crate::translation_phases::DiagnosticPolicy::Extension,
                );
                match (policy, configuration.werror_pedantic()) {
                    | (Some(ErrorSeverity::Error), _) | (_, Some(true)) =>
                        Some(ErrorSeverity::Error),
                    | (Some(severity), _) => Some(severity),
                    | (None, Some(false)) => Some(ErrorSeverity::Warning),
                    | (None, None) => None,
                }
            }
        });
        if plain_complex_severity == Some(None) {
            return;
        }
        let insertion_point = if error_type.expects_terminating_semicolon() {
            self.semicolon_insertion_point(token)
        } else {
            None
        };
        let error = ParserError {
            code: error_type.code(),
            // Neither compiler files this one under `-Wpedantic`, so a pragma
            // naming that option does not reach what `-pedantic-errors` did.
            severity: if matches!(error_type, ParserErrorType::MemberDeclaresNothing) {
                crate::translation_phases::policy_severity(
                    self.context.configuration.extension_policy(),
                    crate::translation_phases::DiagnosticPolicy::Warning,
                )
                .unwrap_or(ErrorSeverity::Warning)
            } else if let Some(Some(severity)) = plain_complex_severity {
                severity
            } else if matches!(error_type, ParserErrorType::EmptyTranslationUnit) {
                crate::translation_phases::policy_severity(
                    self.context
                        .configuration_at(source_vectors)
                        .extension_policy(),
                    crate::translation_phases::DiagnosticPolicy::Extension,
                )
                .unwrap_or(ErrorSeverity::Warning)
            } else {
                error_type.severity()
            },
            severity_is_final: false,
            pragma_mapped: false,
            fatal: false,
            cl_coded: false,
            warning_group,
            production: self.active_production,
            expected: error_type.expected_syntax(),
            found: token.map(|token| token.kind),
            found_spelling,
            insertion_point,
            error_type,
            source_vectors,
            ranges: &mut [],
            related: &mut [],
            recovery: None,
            consumed_tokens: self.cursor.consumed,
            ordering_location: self
                .context
                .user_source_end(source_vectors)
                .map(|location| (location.source_file_index, location.index)),
        };
        if let Some(feature) = feature {
            self.context.report_extension_diagnostic(
                feature,
                crate::translation_phases::DiagnosticPolicy::Extension,
                source_vectors,
                |severity| TranslationError::Parsing(ParserError { severity, ..error }),
            );
        } else {
            // These two take their severity from the settings here, which
            // `-Werror` must not then overrule when they are reported.
            let pedantic = matches!(error.error_type, ParserErrorType::EmptyTranslationUnit)
                || (plain_complex && !clang_rules);
            let everything = plain_complex
                && clang_rules
                && self.context.everything_class_at(source_vectors)
                    == Some(crate::configuration::PragmaClass::Warning);
            let severity_is_final = error.severity == ErrorSeverity::Warning
                && (everything || (pedantic && self.context.pedantic_warning_at(source_vectors)));
            // An error those settings made is a pragma's.
            let pragma_error =
                if error.severity == ErrorSeverity::Error && (pedantic || plain_complex) {
                    self.context
                        .pedantic_error_at(source_vectors, plain_complex && clang_rules)
                } else {
                    None
                };
            self.context.parser_error(ParserError {
                severity_is_final,
                pragma_mapped: pragma_error.is_some(),
                fatal: pragma_error == Some(true),
                ..error
            });
        }
        // Parsing stops at the next block item or external declaration
        // once the errors reach the error limit (`Parser::drive`).
        if !self.context.stopped_at_error_limit {
            _ = self
                .context
                .stop_at_error_limit(crate::translation_phases::StoppingPhase::Parsing);
        }
    }

    /// Attaches a "missing `;`" suggestion after `source` to the diagnostic
    /// just reported, explaining why the following input was misread.
    pub(super) fn suggest_semicolon_after(&mut self, source: SourceVectors) {
        let Some(last) = self.context.user_source_end(source) else {
            return;
        };
        let insertion_point = self.context.retain_source_end(&last);
        let related = self.context.diagnostic_slice(&[RelatedParserDiagnostic {
            message:        "not a function, so later declarations were read as its parameters",
            source_vectors: source,
        }]);
        if let Some(TranslationError::Parsing(error)) = self.context.pending_errors.back_mut() {
            error.insertion_point = Some(insertion_point);
            error.related = related;
        }
    }

    /// Makes the end-of-input error just reported about the block that
    /// `open` begins `cl`'s fatal error C1075, at that `{`, under its
    /// formats: `cl` stops there. Microsoft Learn: "Fatal Error C1075".
    /// C99: §6.8.2p1, p. 132; PDF p. 144.
    pub(super) fn cl_unmatched_brace(&mut self, open: SourceVectors) {
        if !self.context.configuration.msvc_wording() {
            return;
        }
        let ordering = self
            .context
            .user_source_end(open)
            .map(|location| (location.source_file_index, location.index));
        if let Some(TranslationError::Parsing(error)) = self.context.pending_errors.back_mut()
            && matches!(
                error.error_type,
                ParserErrorType::ExpectedClosingCurlyBraceInCompoundStatement(None)
            )
        {
            error.source_vectors = open;
            error.ordering_location = ordering;
            error.fatal = true;
        }
    }

    /// Makes the error just reported about an assignment whose left operand
    /// is no unary expression `cl`'s error C2106, at that operand's
    /// operator, under its formats. Microsoft Learn: "Compiler Error C2106".
    /// C99: §6.5.16p1, p. 91; PDF p. 103.
    pub(super) fn cl_assignment_operand(&mut self, mut operand: &'tu Expression<'tu>) {
        if !self.context.configuration.msvc_wording() {
            return;
        }
        while let ExpressionType::Parenthesized { expression } = operand.kind {
            operand = expression;
        }
        let Some(site) = operand.operator_source_vectors.filter(|_| {
            matches!(
                operand.kind,
                ExpressionType::Binary { .. }
                    | ExpressionType::Unary { .. }
                    | ExpressionType::Conditional(_)
            )
        }) else {
            return;
        };
        let ordering = self
            .context
            .user_source_end(site)
            .map(|location| (location.source_file_index, location.index));
        if let Some(TranslationError::Parsing(error)) = self.context.pending_errors.back_mut()
            && matches!(
                error.error_type,
                ParserErrorType::ExpectedStatementExpression(
                    "unary-expression left operand of assignment",
                    Some(_)
                )
            )
        {
            error.source_vectors = site;
            error.ordering_location = ordering;
            error.cl_coded = true;
        }
    }

    /// Returns a zero-width anchor just after the previous token when `found`
    /// starts a later line of the same file: the likely place of a missing
    /// `;`.
    fn semicolon_insertion_point(&mut self, found: Option<Token>) -> Option<SourceVectors> {
        let previous = self.cursor.previous?;
        let previous = self.context.user_source_end(previous.source_vectors)?;
        let next = self
            .context
            .get_source_vectors(found?.source_vectors)
            .first()?
            .clone();
        if previous.source_file_index != next.source_file_index || previous.line >= next.line {
            return None;
        }
        Some(self.context.retain_source_end(&previous))
    }

    /// Returns a zero-width location for syntax the input left out: the start
    /// of the current token, or the end of input when no token remains.
    ///
    /// Unlike the upstream position, this does not depend on how far the
    /// preprocessor has read ahead, so every preprocessing strategy places
    /// recovered and missing nodes identically.
    #[cold]
    #[inline(never)]
    pub(super) fn missing_syntax_source(&mut self) -> SourceVectors {
        let token = self.cursor.current();
        let anchor = if let Some(token) = token
            && let Some(first) = self
                .context
                .get_source_vectors(token.source_vectors)
                .first()
        {
            let (position, source_file_index) =
                (first.position(self.context), first.source_file_index);
            self.context
                .create_retained_source_vectors(position, source_file_index, 0)
        } else {
            self.context.create_retained_source_vectors(
                self.position(),
                self.source_file_index(),
                0,
            )
        };
        self.context
            .record_retained_pragma_anchor(anchor, token.map(|token| token.source_vectors));
        anchor
    }

    /// Adds a token's provenance to an optional accumulated source range.
    ///
    /// C99: diagnostics should identify the violation where possible under
    /// §5.1.1.3 and footnote 8, p. 11; PDF p. 23. `SourceVectors` is the
    /// implementation's macro/include provenance mechanism.
    pub(super) fn merge_source(&mut self, existing: &mut Option<SourceVectors>, token: Token) {
        self.context.merge_into(existing, token.source_vectors);
    }
}

/// Structured parser diagnostic paired with original-source provenance.
///
/// C99: the diagnostic requirement is §5.1.1.3, p. 11; PDF p. 23.
#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact of how the diagnostic is written."
)]
pub(crate) struct ParserError<'tu> {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only parser tests assert on this diagnostic field."
        )
    )]
    pub(crate) code:              ParserDiagnosticCode,
    pub(crate) severity:          ErrorSeverity,
    /// `warning "-Wpedantic"` set `severity` where this arose, so `-Werror`
    /// does not promote it when it is reported.
    pub(crate) severity_is_final: bool,
    /// A diagnostic pragma set `severity`, so Clang's `-Wfatal-errors` leaves
    /// an error an error ([`Context::pedantic_error_at`]).
    pub(crate) pragma_mapped:     bool,
    /// Clang's `#pragma clang diagnostic fatal` made it a fatal error.
    pub(crate) fatal:             bool,
    /// It takes `cl`'s code and words, at the place
    /// `Parser::cl_assignment_operand` moved it to.
    pub(crate) cl_coded:          bool,
    pub(crate) warning_group:     Option<ParserWarningGroup>,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only parser tests assert on this diagnostic field."
        )
    )]
    pub(crate) production:        ProductionKind,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only parser tests assert on this diagnostic field."
        )
    )]
    pub(crate) expected:          ExpectedSyntax,
    pub(crate) found:             Option<TokenType>,
    /// Source spelling of the found token, captured when the diagnostic is
    /// reported so messages can quote what was written.
    pub(crate) found_spelling:    Option<&'tu str>,
    /// Where a missing `;` most likely belongs, when the found token starts
    /// a new line.
    pub(crate) insertion_point:   Option<SourceVectors>,
    /// Dedicated diagnostic kind and its grammar-specific payload.
    pub(crate) error_type:        ParserErrorType<'tu>,
    /// Source segments to underline when the diagnostic is rendered.
    pub(crate) source_vectors:    SourceVectors,
    pub(crate) ranges:            &'tu mut [SourceVectors],
    pub(crate) related:           &'tu mut [RelatedParserDiagnostic],
    pub(crate) recovery:          Option<RecoverySummary>,
    /// Tokens the parser had consumed when it reported this diagnostic. Two
    /// errors at one place with no input consumed between them come from one
    /// mistake; equal locations alone can also be two uses of one macro.
    pub(crate) consumed_tokens:   usize,
    /// Physical use-site position captured before macro metadata is reclaimed.
    pub(crate) ordering_location: Option<(u32, u32)>,
}

/// Which requirement a parser diagnostic reports: a syntax rule, a
/// constraint, or neither.
///
/// C99: the diagnostic requirement is §5.1.1.3, p. 11; PDF p. 23.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ParserDiagnosticCode {
    /// Violation of a syntax rule (§5.1.1.3 paragraph 1, p. 11; PDF p. 23).
    Syntax,
    /// Violation of a Constraints paragraph (§5.1.1.3 paragraph 1, p. 11;
    /// PDF p. 23; constraint is defined in §3.8, p. 5; PDF p. 17).
    Constraint,
    /// A diagnostic C99 does not require (footnote 8, p. 11; PDF p. 23).
    Quality,
    /// A bcc-rust resource ceiling; see `ParserResource`.
    ResourceLimit,
}

/// A parser resource with a catchable ceiling.
///
/// C99: §5.2.4.1, pp. 20-21; PDF pp. 32-33 sets minimum translation limits
/// only, and footnote 13, p. 20; PDF p. 32 asks implementations to avoid
/// fixed ones, so these ceilings are representation bounds.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ParserResource {
    ExternalDeclarations,
    SyntaxNodes,
    NestingDepth,
    SourceSegments,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ParserWarningGroup {
    RepeatedSpecifiers,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ExpectedSyntax {
    ExternalDeclaration,
    DeclarationSpecifier,
    TypeSpecifier,
    Declarator,
    Expression,
    Statement,
    Identifier,
    DeclarationContinuation,
    SeparatorOrCloser,
    OwnedDelimiter,
    /// A required component of a later ISO grammar production.
    IsoSyntax,
    /// A required component of a GNU grammar production.
    GnuSyntax,
    /// A required component of an MSVC grammar production.
    MsSyntax,
    None,
}

/// Grammar position of a declaration whose continuation was rejected.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum DeclarationPlace {
    /// A file-scope external declaration.
    /// C99: §6.9 paragraph 1, p. 140; PDF p. 152.
    External,
    /// A block-item declaration.
    /// C99: §6.8.2 paragraph 1, p. 132; PDF p. 144.
    Block,
    /// The declaration clause of a `for` statement.
    /// C99: §6.8.5 paragraph 1, p. 135; PDF p. 147.
    ForInitializer,
    /// A declaration in an old-style function's declaration list.
    /// C99: §6.9.1 paragraph 1, p. 141; PDF p. 153.
    OldStyleParameter,
}

/// Tokens that could still continue a declaration after its latest
/// declarator, so a diagnostic never offers the token it rejects.
///
/// C99: init-declarator-list is §6.7, p. 97; PDF p. 109; a function body
/// follows only a sole external declarator under §6.9.1, p. 141; PDF p. 153.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct DeclarationContinuation {
    pub(crate) place:         DeclarationPlace,
    /// The latest declarator has no initializer yet, so `=` may follow.
    pub(crate) initializer:   bool,
    /// The declaration is a sole uninitialized external declarator, so `{`
    /// may begin a function body.
    pub(crate) function_body: bool,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) struct RelatedParserDiagnostic {
    pub(crate) message:        &'static str,
    pub(crate) source_vectors: SourceVectors,
}

#[derive(Debug, Clone, Copy)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct RecoverySummary {
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Only parser tests assert on this recovery field.")
    )]
    pub(crate) owner:            ProductionKind,
    pub(crate) discarded:        Option<SourceVectors>,
    pub(crate) discarded_tokens: usize,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Only parser tests assert on this recovery field.")
    )]
    pub(crate) stopped_at:       Option<TokenType>,
}

/// Every diagnostic produced by the language parser.
///
/// Variants accepting `Option<TokenType>` use `Some` for an unexpected token
/// and `None` for EOF, keeping token and EOF messages specific without
/// stringly-typed context. The diagnostic code, which decides severity, and
/// the display text are exhaustively defined below, so adding a new parser
/// failure requires an explicit policy.
///
/// C99: the obligation to diagnose syntax and constraint violations is
/// §5.1.1.3, p. 11; PDF p. 23. Each variant below also cites the production,
/// constraint, or semantic rule it concerns.
#[derive(Debug, Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) enum ParserErrorType<'tu> {
    /// The preprocessed token stream contained no external declaration.
    /// C99: §6.9, p. 140; PDF p. 152.
    EmptyTranslationUnit,
    /// A configured, catchable parser resource ceiling was exceeded.
    /// C99: an implementation limit, not a rule of the standard; see
    /// §5.2.4.1 and footnote 13, p. 20; PDF p. 32.
    ResourceLimitExceeded {
        resource: ParserResource,
        limit:    usize,
    },
    /// A function-definition head was not followed by its compound body.
    /// C99: §6.9.1 paragraph 1, p. 141; PDF p. 153.
    ExpectedFunctionBody(Option<TokenType>),
    /// A declaration list followed a prototype-style function declarator.
    /// C99: §6.9.1 paragraph 5, p. 141; PDF p. 153.
    DeclarationListAfterParameterTypeList,
    /// A compound statement did not begin with `{`.
    /// C99: §6.8.2 paragraph 1, p. 132; PDF p. 144.
    ExpectedOpeningCurlyBraceInCompoundStatement(Option<TokenType>),
    /// A compound statement did not end with `}`.
    /// C99: §6.8.2 paragraph 1, p. 132; PDF p. 144.
    ExpectedClosingCurlyBraceInCompoundStatement(Option<TokenType>),
    /// No valid statement production began at the current token.
    /// C99: §6.8 paragraph 1, p. 131; PDF p. 143.
    ExpectedStatement(Option<TokenType>),
    /// `goto` was not followed by an identifier.
    /// C99: §6.8.6 paragraph 1, p. 136; PDF p. 148.
    ExpectedGotoLabel(Option<TokenType>),
    /// A required expression or operator was absent; the string names the
    /// position.
    /// C99: statement expressions are §6.8.1-§6.8.6, pp. 131-136;
    /// PDF pp. 143-148; operands and operators are §6.5, pp. 67-94;
    /// PDF pp. 79-106; a postfix suffix needs a postfix-expression and a
    /// compound literal its brace list (§6.5.2 paragraph 1, p. 69;
    /// PDF p. 81); an assignment's left operand is a unary-expression
    /// (§6.5.16 paragraph 1, p. 91; PDF p. 103).
    ExpectedStatementExpression(&'static str, Option<TokenType>),
    /// A required delimiter, attribute component, or assertion message is
    /// absent. C11: §6.5.1.1p1, p. 78; PDF p. 96; §6.7.10p1, p. 145; PDF p.
    /// 163. C23: §6.7.13.2p1, pp. 142-143; PDF pp. 155-156.
    ExpectedIsoSyntax(&'static str, Option<TokenType>),
    /// A required component of a GNU assembly, builtin or local-label
    /// production. C99: vendor extension to §6.5 and §6.8, pp. 67-139; PDF
    /// pp. 79-151.
    ExpectedGnuSyntax(&'static str, Option<TokenType>),
    /// A missing MSVC attribute, SEH or assembly component. C99: vendor
    /// extension to §6.7.5, p. 114; PDF p. 126 and §6.8, p. 131; PDF p. 143.
    ExpectedMsSyntax(&'static str, Option<TokenType>),
    /// `.` or `->` was not followed by a member identifier.
    /// C99: `postfix-expression . identifier` is §6.5.2 paragraph 1, p. 69;
    /// PDF p. 81; member access is §6.5.2.3, pp. 72-73; PDF pp. 84-85.
    ExpectedMemberIdentifier(Option<TokenType>),
    /// A postfix subscript omitted its closing `]`.
    /// C99: §6.5.2 paragraph 1, p. 69; PDF p. 81; §6.5.2.1, p. 70;
    /// PDF p. 82.
    ExpectedClosingSquareBracketInSubscript(Option<TokenType>),
    /// An array designator omitted its closing `]`.
    /// C99: §6.7.8, p. 125; PDF p. 137.
    ExpectedClosingSquareBracketInArrayDesignator(Option<TokenType>),
    /// A brace-enclosed initializer list omitted its closing `}`.
    /// C99: §6.7.8 paragraph 1, p. 125; PDF p. 137.
    ExpectedClosingCurlyBraceInInitializerList(Option<TokenType>),
    /// A designator list omitted its required `=`.
    /// C99: `designation` is §6.7.8 paragraph 1, p. 125; PDF p. 137.
    ExpectedEqualsAfterInitializerDesignation(Option<TokenType>),
    /// A statement header omitted its opening parenthesis.
    /// C99: §6.8.4 paragraph 1, p. 133; PDF p. 145; §6.8.5 paragraph 1,
    /// p. 135; PDF p. 147.
    ExpectedOpeningParenthesisInStatement(&'static str, Option<TokenType>),
    /// A statement header, grouped expression, call, or parenthesized type
    /// name omitted its closing parenthesis.
    /// C99: §6.8.4 paragraph 1, p. 133; PDF p. 145; §6.8.5 paragraph 1,
    /// p. 135; PDF p. 147; §6.5.1-§6.5.4, pp. 69-81; PDF pp. 81-93.
    ExpectedClosingParenthesisInStatement(&'static str, Option<TokenType>),
    /// A statement omitted its owned semicolon.
    /// C99: §6.8.3 paragraph 1, p. 132; PDF p. 144; §6.8.5 paragraph 1,
    /// p. 135; PDF p. 147; §6.8.6 paragraph 1, p. 136; PDF p. 148.
    ExpectedSemicolonInStatement(&'static str, Option<TokenType>),
    /// A label or conditional expression omitted its colon.
    /// C99: §6.8.1 paragraph 1, p. 131; PDF p. 143; §6.5.15 paragraph 1,
    /// p. 90; PDF p. 102.
    ExpectedColonInLabel(&'static str, Option<TokenType>),
    /// A switch body contained more than one `default` label.
    /// C99: §6.8.4.2 paragraph 3, p. 134; PDF p. 146.
    DuplicateDefaultLabel,
    /// A function definition in a block, which only GCC accepts, as a GNU
    /// nested function; the identity's compiler's message.
    /// C99: §6.9.1 paragraph 1, p. 141; PDF p. 153 (function definitions
    /// are external declarations).
    NestedFunctionDefinition(&'static str),
    /// A `do` body was not followed by `while`.
    /// C99: §6.8.5 paragraph 1, p. 135; PDF p. 147.
    ExpectedWhileAfterDoBody(Option<TokenType>),
    /// A typedef declaration ended before naming its typedef.
    /// C99: §6.7, p. 97; PDF p. 109; §6.7.7, pp. 123-124;
    /// PDF pp. 135-136.
    ExpectedDeclaratorInTypedef(Option<TokenType>),
    /// A typedef declaration without declarators whose specifiers declare a
    /// tag or enumeration constants. It satisfies the constraint, but the
    /// `typedef` names nothing, so this is a warning, as in GCC.
    /// C99: §6.7 paragraph 2, p. 97; PDF p. 109; §6.7.7 paragraph 3, p. 123;
    /// PDF p. 135.
    TypedefDeclaresNoName,
    /// A label that ends a compound statement, which TCC 0.9.27 accepts
    /// with a warning (`block` in `tccgen.c`), as C23 makes it valid.
    /// C23 (N3220): §6.8.3 paragraph 1, p. 153; PDF p. 166.
    TccLabelAtBlockEnd,
    /// A declaration required a named declarator but none could be parsed.
    /// C99: §6.7, p. 97; PDF p. 109.
    ExpectedDeclaratorInDeclaration(Option<TokenType>),
    /// Token after a declarator was not a legal declaration continuation.
    /// C99: §6.7, p. 97; PDF p. 109; function-definition continuation is
    /// §6.9.1, p. 141; PDF p. 153.
    ExpectedDeclarationContinuationAfterDeclarator(Option<TokenType>, DeclarationContinuation),
    /// EOF occurred before the first declaration specifier.
    /// C99: §6.7, p. 97; PDF p. 109.
    UnexpectedEndBeforeDeclarationSpecifier,
    /// EOF occurred after other specifiers but before a type specifier.
    /// C99: §6.7.2 paragraph 2, p. 99; PDF p. 111.
    UnexpectedEndBeforeTypeSpecifier,
    /// Named direct declarator did not begin with an identifier or `(`.
    /// C99: §6.7.5, p. 114; PDF p. 126.
    DirectDeclaratorMustStartWithIdentifierOrOpeningParenthesis(Option<TokenType>),
    /// Parenthesized direct declarator had no nested declarator.
    /// C99: §6.7.5, p. 114; PDF p. 126.
    ExpectedDeclaratorAfterOpeningParenthesisInDirectDeclarator(Option<TokenType>),
    /// Parenthesized declarator was not closed by `)`.
    /// C99: §6.7.5, p. 114; PDF p. 126; abstract form §6.7.6,
    /// p. 122; PDF p. 134.
    ExpectedClosingParenthesisAfterParenthesizedDeclarator(Option<TokenType>),
    /// Array declarator was not closed by `]`.
    /// C99: §6.7.5, p. 114; PDF p. 126; abstract form §6.7.6,
    /// p. 122; PDF p. 134.
    ExpectedClosingSquareBracketInArrayDirectDeclarator(Option<TokenType>),
    /// EOF occurred inside a function declarator parameter list.
    /// C99: §6.7.5, p. 114; PDF p. 126.
    UnexpectedEndOfFunctionDeclaratorParameterList,
    /// K&R identifier list contained no legal non-typedef identifier.
    /// C99: identifier-list is §6.7.5, p. 114; PDF p. 126; typedef preference
    /// is §6.7.5.3 paragraph 11, p. 119; PDF p. 131.
    ExpectedIdentifierInKAndRFunctionDeclaratorParameterList(Option<TokenType>),
    /// K&R identifier was not followed by `,` or `)`.
    /// C99: identifier-list is §6.7.5, p. 114; PDF p. 126.
    ExpectedCommaOrClosingParenthesisInKAndRFunctionDeclaratorParameterList(Option<TokenType>),
    /// Prototype parameter was not followed by `,` or `)`.
    /// C99: parameter-list is §6.7.5, p. 114; PDF p. 126.
    ExpectedCommaOrClosingParenthesisInFunctionDeclaratorParameterList(Option<TokenType>),
    /// A prototype comma was not followed by a parameter or `...`.
    /// C99: parameter-type-list and parameter-list are §6.7.5,
    /// p. 114; PDF p. 126.
    ExpectedParameterDeclarationAfterCommaInFunctionDeclarator(Option<TokenType>),
    /// A function-call argument was not followed by `,` or `)`.
    /// C99: argument-expression-list is §6.5.2, p. 70; PDF p. 82.
    ExpectedCommaOrClosingParenthesisInFunctionCall(Option<TokenType>),
    /// Struct/union child was entered without its owning keyword.
    /// C99: §6.7.2.1, p. 101; PDF p. 113.
    ExpectedStructOrUnionKeyword(Option<TokenType>),
    /// Struct/union specifier had neither a tag nor a body.
    /// C99: §6.7.2.1, p. 101; PDF p. 113.
    StructOrUnionSpecifierWithoutNameAndBody(Option<TokenType>),
    /// Struct member list was not closed by `}`.
    /// C99: §6.7.2.1, p. 101; PDF p. 113.
    ExpectedClosingCurlyBraceInStructDeclarationList(Option<TokenType>),
    /// Struct member declaration reached `}` without its semicolon.
    /// C99: struct-declaration is §6.7.2.1, p. 101; PDF p. 113.
    ExpectedSemicolonBeforeClosingCurlyBraceInStructDeclaratorList,
    /// Struct declarator was not followed by `,` or `;`.
    /// C99: struct-declarator-list and struct-declaration are §6.7.2.1,
    /// p. 101; PDF p. 113.
    ExpectedCommaOrSemicolonInStructDeclaratorList(Option<TokenType>),
    /// Enum child was entered without its owning keyword.
    /// C99: §6.7.2.2, p. 105; PDF p. 117.
    ExpectedEnumKeyword(Option<TokenType>),
    /// Enum specifier had neither a tag nor a body.
    /// C99: §6.7.2.2, p. 105; PDF p. 117.
    EnumSpecifierWithoutNameAndBody(Option<TokenType>),
    /// Enumerator list expected a name or its closing brace.
    /// C99: §6.7.2.2, p. 105; PDF p. 117.
    ExpectedEnumerationConstantOrClosingCurlyInEnumeratorList(Option<TokenType>),
    /// An enum definition had no enumerator.
    /// C99: enumerator-list is nonempty in §6.7.2.2, p. 105; PDF p. 117.
    ExpectedEnumeratorBeforeClosingCurlyBrace,
    /// Enumerator was not followed by `,` or `}`.
    /// C99: §6.7.2.2, p. 105; PDF p. 117.
    ExpectedCommaOrClosingCurlyInEnumeratorList(Option<TokenType>),
    /// Declaration specified more than one storage class.
    /// C99: §6.7.1 paragraph 2, p. 98; PDF p. 110.
    StorageClassRedefinition(StorageClass, TokenType),
    /// A thread storage-class specifier beside a storage class other than
    /// `static` or `extern`, beside `constexpr`, or GNU `__thread` beside a
    /// standard spelling; `conflicting` is the later of the two.
    /// C11: §6.7.1 paragraph 2, p. 109; PDF p. 127. C23 (N3220): §6.7.2
    /// paragraph 2, p. 99; PDF p. 112.
    /// GNU extension: GCC manual, "Thread-Local Storage".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Thread-Local.html>
    ThreadStorageConflict {
        previous:    &'static str,
        conflicting: &'static str,
    },
    /// `constexpr` beside `extern` or `typedef`, which it does not join;
    /// `conflicting` is the later of the two.
    /// C23 (N3220): §6.7.2 paragraph 2, p. 99; PDF p. 112.
    ConstexprStorageConflict {
        previous:    &'static str,
        conflicting: &'static str,
    },
    /// `constexpr` occurred twice, which GCC and Clang reject.
    /// C23 (N3220): §6.7.2 paragraph 2, p. 99; PDF p. 112.
    ConstexprSpecifiedTwice,
    /// The same thread storage-class specifier occurred twice. C11 allows
    /// one, but GCC and Clang accept the repetition with a warning.
    /// C11: §6.7.1 paragraph 2, p. 109; PDF p. 127.
    ThreadLocalSpecifiedTwice(&'static str),
    /// A declaration-only specifier appeared in a specifier-qualifier list.
    /// C99: struct member specifier-qualifier-list is §6.7.2.1, p. 101;
    /// PDF p. 113, and type-name is §6.7.6, p. 122; PDF p. 134.
    DeclarationSpecifierNotAllowedHere(TokenType),
    /// Under Clang's rules, a standard attribute specifier sequence where
    /// Clang takes none: between two declaration specifiers, after a
    /// file-scope `__extension__`, or after a pointer's qualifiers. Clang
    /// drops the attributes (`Parser::ProhibitAttributes`); C23 lets a
    /// sequence follow any declaration specifier (§6.7.1 paragraph 1,
    /// p. 97; PDF p. 110), but after a `*` only before its qualifiers
    /// (§6.7.7.1 paragraph 1, pp. 126-127; PDF pp. 139-140).
    AttributeListNotAllowedHere,
    /// A Microsoft convention keyword Clang does not take straight after a
    /// structure or union definition (`__pascal`, `__regcall`), where it
    /// ends the declaration ("expected ';' after struct"); the keyword is
    /// read as a specifier all the same. The payload is the tag keyword.
    /// Clang: `Parser::isValidAfterTypeSpecifier` in
    /// `clang/lib/Parse/ParseDeclCXX.cpp`.
    ExpectedSemicolonAfterRecord(&'static str),
    /// `const` occurred more than once in one qualifier sequence.
    /// C99: §6.7.3 paragraph 4, p. 108; PDF p. 120 says repetition has the
    /// same behavior as one occurrence; this diagnostic is therefore a warning.
    ConstSpecifiedTwice,
    /// `volatile` occurred more than once in one qualifier sequence.
    /// C99: §6.7.3 paragraph 4, p. 108; PDF p. 120 says repetition has the
    /// same behavior as one occurrence; this diagnostic is therefore a warning.
    VolatileSpecifiedTwice,
    /// `restrict` occurred more than once in one qualifier sequence.
    /// C99: §6.7.3 paragraph 4, p. 108; PDF p. 120 says repetition has the
    /// same behavior as one occurrence; this diagnostic is therefore a warning.
    RestrictSpecifiedTwice,
    /// `inline` occurred more than once in declaration specifiers.
    /// C99: inline is specified by §6.7.4, p. 112; PDF p. 124. The warning is
    /// an implementation quality diagnostic, not a required C99 diagnostic.
    InlineSpecifiedTwice,
    /// `static` occurred more than once in an array declarator.
    /// C99: §6.7.5 and §6.7.5.2, pp. 114 and 116-117;
    /// PDF pp. 126 and 128-129.
    StaticSpecifiedTwice,
    /// Array qualifiers appeared on both sides of `static`.
    /// C99: §6.7.5, p. 114; PDF p. 126.
    TypeQualifiersBothBeforeAndAfterStaticInArrayDirectDeclarator,
    /// A new type specifier conflicts with the already accumulated type.
    /// C99: the permitted specifier sets are §6.7.2 paragraph 2,
    /// pp. 99-100; PDF pp. 111-112. Both fields are user-facing spellings
    /// resolved when the diagnostic is reported.
    ConflictingTypeSpecifiers {
        existing:    &'tu str,
        conflicting: &'tu str,
    },
    /// A type keyword was repeated where no repetition is legal.
    /// C99: the permitted specifier sets are §6.7.2 paragraph 2,
    /// pp. 99-100; PDF pp. 111-112.
    TypeSpecifierSpecifiedTwice(TokenType),
    /// `_Imaginary` is reserved but is not a normative C99 type specifier.
    /// C99: keyword inventory §6.4.1, p. 50; PDF p. 62; type-specifiers
    /// §6.7.2, pp. 99-100; PDF pp. 111-112. §6.4.1 paragraph 2 and
    /// footnote 59, p. 50; PDF p. 62 reserve it for imaginary types, which
    /// only the informative Annex G describes; bcc-rust does not implement
    /// them.
    UnsupportedImaginaryTypeSpecifier,
    /// A call of GCC's `__builtin_has_attribute`, which bcc refuses under
    /// GCC's identity rather than answer 0 for an attribute it does not
    /// keep: the answer is an integer constant expression a program
    /// branches on. GNU extension: GCC manual, "Other Builtins".
    UnsupportedHasAttribute,
    /// More than two `long` keywords occurred in one type.
    /// C99: the permitted specifier sets are §6.7.2 paragraph 2,
    /// pp. 99-100; PDF pp. 111-112.
    LongSpecifiedThrice,
    /// `double` was combined with `long long`.
    /// C99: the permitted specifier sets are §6.7.2 paragraph 2,
    /// pp. 99-100; PDF pp. 111-112.
    LongLongDoubleSpecified,
    /// Declaration-specifier parsing started on a non-specifier token.
    /// C99: declaration-specifiers are §6.7, p. 97; PDF p. 109.
    EmptyDeclarationSpecifiers(TokenType),
    /// A specifier sequence ended without a C99 type specifier.
    /// C99: §6.7.2 paragraph 2, p. 99; PDF p. 111.
    NoTypeSpecifiersInDeclarationSpecifiers(
        #[cfg_attr(
            not(test),
            expect(dead_code, reason = "Only parser tests assert on the offending token.")
        )]
        TokenType,
    ),
    /// An identifier that is not a visible typedef-name stood in the type
    /// specifier slot, directly before another declarator.
    /// C99: typedef-name is §6.7.7, pp. 123-124; PDF pp. 135-136.
    UnknownTypeName,
    /// `_Complex` appeared without `float`, `double`, or `long double`.
    /// C99: the permitted specifier sets are §6.7.2 paragraph 2,
    /// pp. 99-100; PDF pp. 111-112.
    IncompleteComplexTypeSpecifier,
    /// An array declarator combined `static` and the `*` form.
    /// C99: the array alternatives are distinct productions in §6.7.5,
    /// p. 114; PDF p. 126.
    BothStaticAndPointerInArrayDirectDeclarator,
    /// `static` array syntax omitted its required assignment expression.
    /// C99: §6.7.5, p. 114; PDF p. 126.
    ExpectedAssignmentExpressionAfterStaticInArrayDirectDeclarator,
    /// A token other than `]` followed `*` in an array declarator.
    /// C99: §6.7.5, p. 114; PDF p. 126; abstract form §6.7.6,
    /// p. 122; PDF p. 134.
    ExpectedClosingSquareBracketAfterPointerInArrayDirectDeclarator(TokenType),
    /// EOF followed `*` in an array declarator.
    /// C99: §6.7.5, p. 114; PDF p. 126; abstract form §6.7.6,
    /// p. 122; PDF p. 134.
    UnexpectedEndOfArrayDeclaratorAfterPointer,
    /// The `*` variable-length-array marker occurred more than once.
    /// C99: §6.7.5, p. 114; PDF p. 126; abstract form §6.7.6,
    /// p. 122; PDF p. 134.
    PointerSpecifiedTwice,
    /// Pointer qualifiers were present without a direct declarator.
    /// C99: named declarator requires direct-declarator under §6.7.5,
    /// p. 114; PDF p. 126.
    TypeQualifiersWithoutDeclarator,
    /// Abstract array qualifiers illegally preceded the `*` marker.
    /// C99: direct-abstract-declarator permits `[*]`, not a qualified `*`,
    /// under §6.7.6, p. 122; PDF p. 134.
    TypeQualifiersBeforePointerInArrayAbstractDirectDeclarator,
    /// One function suffix mixed K&R names with prototype declarations.
    /// C99: function suffix alternatives are distinct productions in §6.7.5,
    /// p. 114; PDF p. 126.
    KAndRFunctionDeclaratorMixedWithModernDeclarator,
    /// A token other than `)` followed `...`.
    /// C99: parameter-type-list ends in `, ...` under §6.7.5,
    /// p. 114; PDF p. 126.
    ExpectedClosingParenthesisAfterEllipsisInFunctionDeclaratorParameterList(TokenType),
    /// EOF followed `...` before its closing parenthesis.
    /// C99: parameter-type-list ends in `, ...` under §6.7.5,
    /// p. 114; PDF p. 126.
    UnexpectedEndOfVariadicFunctionDeclaratorParameterList,
    /// Struct member declaration contained no declarator or bit-field.
    /// C99: struct-declarator-list is nonempty under §6.7.2.1,
    /// p. 101; PDF p. 113.
    /// C11: §6.7.2.1p2, p. 113; PDF p. 131. Clang's
    /// -Wmissing-declarations accepts type-only declarations with a warning;
    /// they declare no member unless anonymous-member syntax applies.
    MemberDeclaresNothing,
    /// Clang's `#pragma ms_struct` inside the body of a structure or union,
    /// which it refuses there and does not carry out.
    /// Clang: `err_pragma_misplaced_in_decl` in `ParseDecl.cpp`.
    /// C99: implementation-defined pragma, §6.10.6 paragraph 1, p. 159;
    /// PDF p. 171.
    PragmaInRecord(super::declaration_syntax::StructOrUnion),
}

const SPECIFIER_COMBINATIONS_NOTE: &str =
    "C99 §6.7.2p2 lists every valid combination of type specifiers";

impl DeclarationContinuation {
    /// Returns the "expected ..." phrase and the primary label.
    fn expected(self, arena: &Bump) -> (&str, &str) {
        let mut phrases = ["`,`"; 4];
        let mut tokens = ["`,`"; 4];
        let mut count = 1;
        let mut offer = |phrase, token| {
            phrases[count] = phrase;
            tokens[count] = token;
            count += 1;
        };
        if self.initializer {
            offer("`=`", "`=`");
        }
        // In a `for` header, `)` only ends recovery: the declaration still
        // needs its `;` (C99 6.8.5p1), so it is not offered here.
        offer("`;`", "`;`");
        if self.function_body {
            offer("a function body", "`{`");
        }
        let (phrases, tokens) = (&phrases[..count], &tokens[..count]);
        let label = if tokens.len() == 2 {
            format_in!(arena, "expected {}", alternatives(tokens))
        } else {
            format_in!(arena, "expected one of {}", alternatives(tokens))
        };
        (
            format_in!(arena, "{} after the declarator", alternatives(phrases)),
            label,
        )
    }

    /// Explains why a found `{` cannot begin a function body here.
    fn function_body_note(self, found: Option<TokenType>) -> Option<&'static str> {
        if self.function_body
            || !matches!(
                found,
                Some(TokenType::Operator(OperatorTokenType::OpeningCurlyBrace))
            )
        {
            return None;
        }
        Some(match self.place {
            | DeclarationPlace::OldStyleParameter =>
                "C99 §6.9.1: each declaration before an old-style function body ends with `;`",
            | DeclarationPlace::Block | DeclarationPlace::ForInitializer =>
                "C99 §6.9.1: functions can only be defined at file scope",
            | DeclarationPlace::External =>
                "C99 §6.9.1: a function definition has exactly one declarator and no initializer",
        })
    }
}

impl ParserError<'_> {
    /// Whether a later error at the same place may be folded into this one,
    /// or this one into an earlier error. A resource limit always shows,
    /// because it explains why the rest of the input was not parsed.
    pub(crate) fn may_fold(&self) -> bool {
        !matches!(
            self.error_type,
            ParserErrorType::ResourceLimitExceeded { .. }
        )
    }

    pub(crate) fn is_empty_translation_unit(&self) -> bool {
        matches!(self.error_type, ParserErrorType::EmptyTranslationUnit)
    }

    /// Visits every provenance range this diagnostic reads from a context
    /// arena.
    pub(crate) fn for_each_source_vectors_mut(
        &mut self,
        visit: &mut impl FnMut(&mut SourceVectors),
    ) {
        visit(&mut self.source_vectors);
        if let Some(insertion_point) = &mut self.insertion_point {
            visit(insertion_point);
        }
        for range in self.ranges.iter_mut() {
            visit(range);
        }
        for related in self.related.iter_mut() {
            visit(&mut related.source_vectors);
        }
        if let Some(discarded) = self
            .recovery
            .as_mut()
            .and_then(|recovery| recovery.discarded.as_mut())
        {
            visit(discarded);
        }
    }
}

impl ParserResource {
    fn description(self) -> &'static str {
        match self {
            | Self::ExternalDeclarations => "external declaration",
            | Self::SyntaxNodes => "syntax node",
            | Self::NestingDepth => "nesting depth",
            | Self::SourceSegments => "source segment",
        }
    }
}

/// Describes where a statement-level error occurred, quoting the keyword of
/// statement names such as "if statement".
fn statement_position(position: &str) -> impl Display {
    fmt::from_fn(move |f| match position.split_once(' ') {
        | Some((
            keyword @ ("if" | "while" | "for" | "do" | "switch" | "return" | "goto" | "case"),
            rest,
        )) => write!(f, "`{keyword}` {rest}"),
        | _ => f.write_str(position),
    })
}

/// The spelling of a keyword token, or a description of any other token.
fn token_spelling(token: TokenType) -> impl Display {
    fmt::from_fn(move |f| match token {
        | TokenType::Keyword(keyword) => f.write_str(keyword.spelling()),
        | TokenType::Operator(operator) => f.write_str(operator.spelling()),
        | other => write!(f, "{}", other.found(None)),
    })
}

/// Lists alternatives as "a or b" or "a, b, or c".
fn alternatives<'a>(items: &'a [&'a str]) -> impl Display {
    fmt::from_fn(move |f| match items {
        | [first, second] => write!(f, "{first} or {second}"),
        | [rest @ .., last] => {
            for (index, item) in rest.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                f.write_str(item)?;
            }
            write!(f, ", or {last}")
        },
        | [] => Ok(()),
    })
}

/// Describes a found token, or the end of the file when there is none.
/// `cl`'s syntax error for a missing `;` before `token`: C2146 names an
/// identifier, C2143 any other token, a type keyword as `type` and a
/// constant or string literal by its kind. `None` for the end of the file
/// (`cl`'s fatal error C1004) and for a keyword whose naming in `cl`'s
/// message bcc does not know. Microsoft Learn: "Compiler Error C2143",
/// "Compiler Error C2146".
/// C99: §6.7p1, p. 97; PDF p. 109 (a declaration ends with `;`); §6.8.3p1,
/// p. 132; PDF p. 144 (so does an expression statement).
fn msvc_missing_semicolon<'d>(
    token: Option<TokenType>,
    spelling: Option<&str>,
    arena: &'d Bump,
) -> Option<(&'static str, &'d str)> {
    use KeywordTokenType as K;
    let before = match token? {
        | TokenType::Identifier =>
            return Some((
                "C2146",
                format_in!(
                    arena,
                    "syntax error: missing ';' before identifier '{}'",
                    spelling?
                ),
            )),
        | TokenType::Integer(_) | TokenType::Float(_) | TokenType::Character(_) => "constant",
        | TokenType::String(_) => "string",
        | TokenType::Keyword(
            K::Void
            | K::Char
            | K::Short
            | K::Int
            | K::Long
            | K::Float
            | K::Double
            | K::Signed
            | K::Unsigned
            | K::Bool,
        ) => "type",
        | TokenType::Keyword(
            K::Return
            | K::If
            | K::Else
            | K::While
            | K::Do
            | K::For
            | K::Switch
            | K::Case
            | K::Default
            | K::Break
            | K::Continue
            | K::Goto,
        )
        | TokenType::Operator(_) => spelling?,
        | TokenType::Keyword(_) => return None,
    };
    Some((
        "C2143",
        format_in!(arena, "syntax error: missing ';' before '{before}'"),
    ))
}

fn found_token(token: Option<TokenType>, spelling: Option<&str>) -> impl Display {
    fmt::from_fn(move |f| match token {
        | Some(token) => write!(f, "{}", token.found(spelling)),
        | None => f.write_str("end of file"),
    })
}

impl ParserErrorType<'_> {
    /// Classifies the diagnostic: `Constraint` for a rule stated in a
    /// Constraints paragraph, `Syntax` for a grammar violation, both required
    /// by §5.1.1.3 paragraph 1, p. 11; PDF p. 23, and `Quality` for one C99
    /// does not require. Every variant is listed, so a new one needs a code.
    pub(super) fn code(&self) -> ParserDiagnosticCode {
        match self {
            | Self::ResourceLimitExceeded { .. } => ParserDiagnosticCode::ResourceLimit,
            | Self::ConstSpecifiedTwice
            | Self::VolatileSpecifiedTwice
            | Self::RestrictSpecifiedTwice
            | Self::InlineSpecifiedTwice
            | Self::ThreadLocalSpecifiedTwice(_)
            | Self::TypedefDeclaresNoName
            | Self::TccLabelAtBlockEnd
            | Self::MemberDeclaresNothing => ParserDiagnosticCode::Quality,
            | Self::StorageClassRedefinition(..)
            | Self::ThreadStorageConflict { .. }
            | Self::ConstexprStorageConflict { .. }
            | Self::ConstexprSpecifiedTwice
            | Self::StaticSpecifiedTwice
            | Self::TypeQualifiersBothBeforeAndAfterStaticInArrayDirectDeclarator
            | Self::ConflictingTypeSpecifiers { .. }
            | Self::TypeSpecifierSpecifiedTwice(..)
            | Self::LongSpecifiedThrice
            | Self::LongLongDoubleSpecified
            | Self::IncompleteComplexTypeSpecifier
            | Self::BothStaticAndPointerInArrayDirectDeclarator
            | Self::PointerSpecifiedTwice
            | Self::TypeQualifiersBeforePointerInArrayAbstractDirectDeclarator
            | Self::KAndRFunctionDeclaratorMixedWithModernDeclarator
            | Self::DeclarationListAfterParameterTypeList
            | Self::DuplicateDefaultLabel
            | Self::NestedFunctionDefinition(_) => ParserDiagnosticCode::Constraint,
            | Self::PragmaInRecord(_)
            | Self::EmptyTranslationUnit
            | Self::ExpectedFunctionBody(..)
            | Self::ExpectedOpeningCurlyBraceInCompoundStatement(..)
            | Self::ExpectedClosingCurlyBraceInCompoundStatement(..)
            | Self::ExpectedStatement(..)
            | Self::ExpectedGotoLabel(..)
            | Self::ExpectedStatementExpression(..)
            | Self::ExpectedMsSyntax(..)
            | Self::ExpectedGnuSyntax(..)
            | Self::ExpectedIsoSyntax(..)
            | Self::ExpectedMemberIdentifier(..)
            | Self::ExpectedClosingSquareBracketInSubscript(..)
            | Self::ExpectedClosingSquareBracketInArrayDesignator(..)
            | Self::ExpectedClosingCurlyBraceInInitializerList(..)
            | Self::ExpectedEqualsAfterInitializerDesignation(..)
            | Self::ExpectedOpeningParenthesisInStatement(..)
            | Self::ExpectedClosingParenthesisInStatement(..)
            | Self::ExpectedSemicolonInStatement(..)
            | Self::ExpectedColonInLabel(..)
            | Self::ExpectedWhileAfterDoBody(..)
            | Self::ExpectedDeclaratorInTypedef(..)
            | Self::ExpectedDeclaratorInDeclaration(..)
            | Self::ExpectedDeclarationContinuationAfterDeclarator(..)
            | Self::UnexpectedEndBeforeDeclarationSpecifier
            | Self::UnexpectedEndBeforeTypeSpecifier
            | Self::DirectDeclaratorMustStartWithIdentifierOrOpeningParenthesis(..)
            | Self::ExpectedDeclaratorAfterOpeningParenthesisInDirectDeclarator(..)
            | Self::ExpectedClosingParenthesisAfterParenthesizedDeclarator(..)
            | Self::ExpectedClosingSquareBracketInArrayDirectDeclarator(..)
            | Self::UnexpectedEndOfFunctionDeclaratorParameterList
            | Self::ExpectedIdentifierInKAndRFunctionDeclaratorParameterList(..)
            | Self::ExpectedCommaOrClosingParenthesisInKAndRFunctionDeclaratorParameterList(..)
            | Self::ExpectedCommaOrClosingParenthesisInFunctionDeclaratorParameterList(..)
            | Self::ExpectedParameterDeclarationAfterCommaInFunctionDeclarator(..)
            | Self::ExpectedCommaOrClosingParenthesisInFunctionCall(..)
            | Self::ExpectedStructOrUnionKeyword(..)
            | Self::StructOrUnionSpecifierWithoutNameAndBody(..)
            | Self::ExpectedClosingCurlyBraceInStructDeclarationList(..)
            | Self::ExpectedSemicolonBeforeClosingCurlyBraceInStructDeclaratorList
            | Self::ExpectedCommaOrSemicolonInStructDeclaratorList(..)
            | Self::ExpectedEnumKeyword(..)
            | Self::EnumSpecifierWithoutNameAndBody(..)
            | Self::ExpectedEnumerationConstantOrClosingCurlyInEnumeratorList(..)
            | Self::ExpectedEnumeratorBeforeClosingCurlyBrace
            | Self::ExpectedCommaOrClosingCurlyInEnumeratorList(..)
            | Self::EmptyDeclarationSpecifiers(..)
            | Self::NoTypeSpecifiersInDeclarationSpecifiers(..)
            | Self::UnknownTypeName
            | Self::ExpectedAssignmentExpressionAfterStaticInArrayDirectDeclarator
            | Self::UnexpectedEndOfArrayDeclaratorAfterPointer
            | Self::TypeQualifiersWithoutDeclarator
            | Self::ExpectedClosingParenthesisAfterEllipsisInFunctionDeclaratorParameterList(
                ..,
            )
            | Self::UnexpectedEndOfVariadicFunctionDeclaratorParameterList
            | Self::ExpectedClosingSquareBracketAfterPointerInArrayDirectDeclarator(..)
            | Self::UnsupportedImaginaryTypeSpecifier
            | Self::UnsupportedHasAttribute
            | Self::DeclarationSpecifierNotAllowedHere(..)
            | Self::AttributeListNotAllowedHere
            | Self::ExpectedSemicolonAfterRecord(_) => ParserDiagnosticCode::Syntax,
        }
    }

    /// Whether the error is a missing declaration or statement terminator.
    pub(super) fn expects_terminating_semicolon(&self) -> bool {
        matches!(
            self,
            Self::ExpectedDeclarationContinuationAfterDeclarator(Some(_), _)
                | Self::ExpectedSemicolonInStatement(_, Some(_))
                | Self::ExpectedStatementExpression("operator in expression", Some(_))
                | Self::ExpectedCommaOrSemicolonInStructDeclaratorList(Some(_))
        )
    }

    /// Constraint errors on specifier combinations leave the parsed syntax
    /// exactly as written, so they do not mark the enclosing construct as
    /// recovered.
    pub(super) fn leaves_syntax_intact(&self) -> bool {
        matches!(
            self,
            Self::PragmaInRecord(_)
                | Self::AttributeListNotAllowedHere
                | Self::ExpectedSemicolonAfterRecord(_)
                | Self::StorageClassRedefinition(..)
                | Self::ThreadStorageConflict { .. }
                | Self::ConstexprStorageConflict { .. }
                | Self::ConstexprSpecifiedTwice
                | Self::StaticSpecifiedTwice
                | Self::ConflictingTypeSpecifiers { .. }
                | Self::TypeSpecifierSpecifiedTwice(..)
                | Self::LongSpecifiedThrice
                | Self::LongLongDoubleSpecified
                | Self::IncompleteComplexTypeSpecifier
        )
    }

    pub(super) fn warning_group(&self) -> Option<ParserWarningGroup> {
        match self {
            | Self::ConstSpecifiedTwice
            | Self::VolatileSpecifiedTwice
            | Self::RestrictSpecifiedTwice
            | Self::InlineSpecifiedTwice
            | Self::ThreadLocalSpecifiedTwice(_) => Some(ParserWarningGroup::RepeatedSpecifiers),
            | _ => None,
        }
    }

    pub(super) fn expected_syntax(&self) -> ExpectedSyntax {
        match self {
            | Self::EmptyTranslationUnit => ExpectedSyntax::ExternalDeclaration,
            | Self::UnexpectedEndBeforeDeclarationSpecifier
            | Self::EmptyDeclarationSpecifiers(..) => ExpectedSyntax::DeclarationSpecifier,
            | Self::UnexpectedEndBeforeTypeSpecifier
            | Self::NoTypeSpecifiersInDeclarationSpecifiers(..)
            | Self::UnknownTypeName => ExpectedSyntax::TypeSpecifier,
            | Self::ExpectedDeclaratorInTypedef(..)
            | Self::ExpectedDeclaratorInDeclaration(..)
            | Self::DirectDeclaratorMustStartWithIdentifierOrOpeningParenthesis(..)
            | Self::ExpectedDeclaratorAfterOpeningParenthesisInDirectDeclarator(..) =>
                ExpectedSyntax::Declarator,
            | Self::ExpectedStatement(..) => ExpectedSyntax::Statement,
            | Self::ExpectedMsSyntax(..) => ExpectedSyntax::MsSyntax,
            | Self::ExpectedGnuSyntax(..) => ExpectedSyntax::GnuSyntax,
            | Self::ExpectedIsoSyntax(..) => ExpectedSyntax::IsoSyntax,
            | Self::ExpectedStatementExpression(..)
            | Self::ExpectedAssignmentExpressionAfterStaticInArrayDirectDeclarator =>
                ExpectedSyntax::Expression,
            | Self::ExpectedGotoLabel(..)
            | Self::ExpectedMemberIdentifier(..)
            | Self::ExpectedIdentifierInKAndRFunctionDeclaratorParameterList(..)
            | Self::ExpectedEnumerationConstantOrClosingCurlyInEnumeratorList(..) =>
                ExpectedSyntax::Identifier,
            | Self::ExpectedDeclarationContinuationAfterDeclarator(..) =>
                ExpectedSyntax::DeclarationContinuation,
            | Self::ExpectedCommaOrClosingParenthesisInKAndRFunctionDeclaratorParameterList(..)
            | Self::ExpectedCommaOrClosingParenthesisInFunctionDeclaratorParameterList(..)
            | Self::ExpectedParameterDeclarationAfterCommaInFunctionDeclarator(..)
            | Self::ExpectedCommaOrClosingParenthesisInFunctionCall(..)
            | Self::ExpectedCommaOrSemicolonInStructDeclaratorList(..)
            | Self::ExpectedCommaOrClosingCurlyInEnumeratorList(..) =>
                ExpectedSyntax::SeparatorOrCloser,
            | Self::ExpectedFunctionBody(..)
            | Self::ExpectedOpeningCurlyBraceInCompoundStatement(..)
            | Self::ExpectedClosingCurlyBraceInCompoundStatement(..)
            | Self::ExpectedClosingSquareBracketInSubscript(..)
            | Self::ExpectedClosingSquareBracketInArrayDesignator(..)
            | Self::ExpectedClosingCurlyBraceInInitializerList(..)
            | Self::ExpectedEqualsAfterInitializerDesignation(..)
            | Self::ExpectedOpeningParenthesisInStatement(..)
            | Self::ExpectedClosingParenthesisInStatement(..)
            | Self::ExpectedSemicolonInStatement(..)
            | Self::ExpectedColonInLabel(..)
            | Self::ExpectedWhileAfterDoBody(..)
            | Self::ExpectedClosingParenthesisAfterParenthesizedDeclarator(..)
            | Self::ExpectedClosingSquareBracketInArrayDirectDeclarator(..)
            | Self::UnexpectedEndOfFunctionDeclaratorParameterList
            | Self::ExpectedClosingCurlyBraceInStructDeclarationList(..)
            | Self::ExpectedSemicolonBeforeClosingCurlyBraceInStructDeclaratorList
            | Self::ExpectedClosingSquareBracketAfterPointerInArrayDirectDeclarator(..)
            | Self::UnexpectedEndOfArrayDeclaratorAfterPointer
            | Self::ExpectedClosingParenthesisAfterEllipsisInFunctionDeclaratorParameterList(
                ..,
            )
            | Self::UnexpectedEndOfVariadicFunctionDeclaratorParameterList =>
                ExpectedSyntax::OwnedDelimiter,
            | Self::ResourceLimitExceeded { .. }
            | Self::DeclarationListAfterParameterTypeList
            | Self::ExpectedStructOrUnionKeyword(..)
            | Self::StructOrUnionSpecifierWithoutNameAndBody(..)
            | Self::ExpectedEnumKeyword(..)
            | Self::EnumSpecifierWithoutNameAndBody(..)
            | Self::ExpectedEnumeratorBeforeClosingCurlyBrace
            | Self::StorageClassRedefinition(..)
            | Self::ThreadStorageConflict { .. }
            | Self::ConstexprStorageConflict { .. }
            | Self::ConstexprSpecifiedTwice
            | Self::ThreadLocalSpecifiedTwice(_)
            | Self::DeclarationSpecifierNotAllowedHere(..)
            | Self::AttributeListNotAllowedHere
            | Self::ExpectedSemicolonAfterRecord(_)
            | Self::ConstSpecifiedTwice
            | Self::VolatileSpecifiedTwice
            | Self::RestrictSpecifiedTwice
            | Self::InlineSpecifiedTwice
            | Self::StaticSpecifiedTwice
            | Self::TypeQualifiersBothBeforeAndAfterStaticInArrayDirectDeclarator
            | Self::ConflictingTypeSpecifiers { .. }
            | Self::TypeSpecifierSpecifiedTwice(..)
            | Self::UnsupportedImaginaryTypeSpecifier
            | Self::UnsupportedHasAttribute
            | Self::LongSpecifiedThrice
            | Self::LongLongDoubleSpecified
            | Self::IncompleteComplexTypeSpecifier
            | Self::BothStaticAndPointerInArrayDirectDeclarator
            | Self::PointerSpecifiedTwice
            | Self::TypeQualifiersWithoutDeclarator
            | Self::TypeQualifiersBeforePointerInArrayAbstractDirectDeclarator
            | Self::KAndRFunctionDeclaratorMixedWithModernDeclarator
            | Self::TypedefDeclaresNoName
            | Self::TccLabelAtBlockEnd
            | Self::MemberDeclaresNothing
            | Self::PragmaInRecord(_)
            | Self::DuplicateDefaultLabel
            | Self::NestedFunctionDefinition(_) => ExpectedSyntax::None,
        }
    }

    /// Describes the error; `spelling` is the source spelling of the token
    /// the parser found, when there was one.
    fn explain_in<'d>(&self, arena: &'d Bump, spelling: Option<&str>) -> Explanation<'d> {
        let new = |message: &'d str| Explanation::new(arena, message);
        let found = |token: Option<TokenType>| found_token(token, spelling);
        // "expected X, found Y", labelled with what was expected.
        let expected = |what: &str, token: Option<TokenType>| {
            new(format_in!(arena, "expected {what}, found {}", found(token)))
                .label(format_in!(arena, "expected {what}"))
        };
        let expected_with_label = |what: &str, label: &'d str, token: Option<TokenType>| {
            new(format_in!(arena, "expected {what}, found {}", found(token))).label(label)
        };
        let missing_semicolon_help = |explanation: Explanation<'d>, token: Option<TokenType>| {
            if matches!(token, Some(TokenType::Keyword(_) | TokenType::Identifier)) {
                explanation.help("if this starts a new declaration, add `;` before it")
            } else {
                explanation
            }
        };
        match self {
            | Self::EmptyTranslationUnit => new("translation unit is empty")
                .label("expected a declaration or function definition")
                .note("C99 §6.9: a translation unit contains at least one external declaration"),
            | Self::ResourceLimitExceeded { resource, limit } => new(format_in!(
                arena,
                "input exceeds the parser's {} limit of {limit}",
                resource.description()
            ))
            .label("parsing stopped here")
            .note(if *resource == ParserResource::NestingDepth {
                "raise the limit with --max-nesting-depth=N, or simplify this input"
            } else {
                "bcc bounds parser memory and nesting; split or simplify this input"
            }),
            | Self::ExpectedFunctionBody(token) =>
                expected_with_label("a function body", "expected `{`", *token),
            | Self::DeclarationListAfterParameterTypeList =>
                new("parameter declarations after a prototype")
                    .label("old-style parameter declarations need an identifier list")
                    .note(
                        "C99 §6.9.1p5-6: declarations between `)` and `{` are only allowed when \
                         the declarator lists bare parameter names",
                    ),
            | Self::ExpectedOpeningCurlyBraceInCompoundStatement(token) => expected("`{`", *token),
            | Self::ExpectedClosingCurlyBraceInCompoundStatement(token) => expected("`}`", *token),
            | Self::ExpectedStatement(token) => expected("a statement", *token),
            | Self::ExpectedGotoLabel(token) => expected_with_label(
                "a label name after `goto`",
                "expected an identifier",
                *token,
            ),
            | Self::ExpectedStatementExpression("operator in expression", token) =>
                missing_semicolon_help(
                    expected_with_label(
                        "an operator",
                        "expected an operator or the end of the expression",
                        *token,
                    ),
                    *token,
                ),
            | Self::ExpectedStatementExpression("expression operand", token) =>
                expected("an expression", *token),
            | Self::ExpectedStatementExpression("operator before brace list", token) =>
                expected_with_label(
                    "an operator",
                    "a brace list follows only a parenthesized type name",
                    *token,
                )
                .note("C99 §6.5.2.5: a compound literal is `( type-name ) { initializer-list }`"),
            | Self::ExpectedStatementExpression("operator in delimited expression", token) =>
                expected_with_label(
                    "an operator",
                    "expected an operator or the closing delimiter",
                    *token,
                ),
            | Self::ExpectedStatementExpression(
                "postfix operator after a non-postfix expression",
                token,
            ) => new(format_in!(
                arena,
                "postfix {} cannot follow a cast, `sizeof`, or unary expression",
                found(*token)
            ))
            .label("add parentheses around the expression it applies to")
            .note("C99 §6.5.2: a postfix operator applies only to a postfix-expression"),
            | Self::ExpectedStatementExpression("compound literal initializer", token) =>
                expected_with_label(
                    "`{` to begin a compound literal after the parenthesized type name",
                    "expected `{`",
                    *token,
                )
                .note(
                    "C99 §6.5.3p1: the operand of `++`, `--`, or `sizeof` is a unary-expression, \
                     so a cast cannot appear there",
                ),
            | Self::ExpectedStatementExpression(
                "unary-expression left operand of assignment",
                _,
            ) => new("invalid left-hand side of assignment")
                .label("cannot assign to this expression")
                .note(
                    "C99 §6.5.16: the left operand of an assignment operator is a unary \
                     expression, such as a name, `*p`, `a[i]`, or `s.m`",
                ),
            | Self::ExpectedStatementExpression(position, token) => expected_with_label(
                format_in!(arena, "an expression in {}", statement_position(position)),
                "expected an expression",
                *token,
            ),
            | Self::ExpectedMsSyntax(component, token)
            | Self::ExpectedGnuSyntax(component, token)
            | Self::ExpectedIsoSyntax(component, token) => expected(component, *token),
            | Self::ExpectedMemberIdentifier(token) => expected_with_label(
                "a member name after `.` or `->`",
                "expected an identifier",
                *token,
            ),
            | Self::ExpectedClosingSquareBracketInSubscript(token) =>
                expected_with_label("`]` to close the subscript", "expected `]`", *token),
            | Self::ExpectedClosingSquareBracketInArrayDesignator(token) =>
                expected_with_label("`]` to close the array designator", "expected `]`", *token),
            | Self::ExpectedClosingCurlyBraceInInitializerList(token) => expected_with_label(
                "`,` or `}` in the initializer list",
                "expected `,` or `}`",
                *token,
            ),
            | Self::ExpectedEqualsAfterInitializerDesignation(token) =>
                expected_with_label("`=` after the designator", "expected `=`", *token).note(
                    "C99 §6.7.8: a designation is written `[index] = value` or `.member = value`",
                ),
            | Self::ExpectedOpeningParenthesisInStatement(position, token) => expected_with_label(
                format_in!(arena, "`(` in {}", statement_position(position)),
                "expected `(`",
                *token,
            ),
            | Self::ExpectedClosingParenthesisInStatement(position, token) => expected_with_label(
                format_in!(arena, "`)` in {}", statement_position(position)),
                "expected `)`",
                *token,
            ),
            | Self::ExpectedSemicolonInStatement(position, token) => missing_semicolon_help(
                expected_with_label(
                    format_in!(arena, "`;` after {}", statement_position(position)),
                    "expected `;`",
                    *token,
                ),
                *token,
            ),
            | Self::ExpectedColonInLabel(position, token) => expected_with_label(
                format_in!(arena, "`:` after {}", statement_position(position)),
                "expected `:`",
                *token,
            ),
            | Self::UnsupportedImaginaryTypeSpecifier => new("`_Imaginary` is not supported")
                .label("imaginary types are not implemented")
                .note(
                    "C99 §6.4.1p2 reserves `_Imaginary`; imaginary types are only defined by the \
                     optional Annex G (footnote 59)",
                ),
            | Self::UnsupportedHasAttribute => new("`__builtin_has_attribute` is not supported")
                .label("GCC's attribute query")
                .note(
                    "bcc does not keep every attribute GCC would find on the operand, so it \
                     refuses the query rather than answer 0",
                ),
            | Self::NestedFunctionDefinition(message) => new(message)
                .label("a function defined in a block")
                .note("only GCC accepts this, as a GNU nested function"),
            | Self::DuplicateDefaultLabel => new("multiple `default` labels in one `switch`")
                .label("second `default` label")
                .note("C99 §6.8.4.2p3: a `switch` body has at most one `default` label"),
            | Self::ExpectedWhileAfterDoBody(token) =>
                expected_with_label("`while` after the `do` body", "expected `while`", *token)
                    .note("C99 §6.8.5: write `do statement while (condition);`"),
            | Self::ExpectedDeclaratorInTypedef(token) =>
                expected_with_label("a name for the typedef", "expected an identifier", *token)
                    .note("a `typedef` declaration must name the type it defines"),
            | Self::TypedefDeclaresNoName => new("`typedef` declares no type name")
                .label("no name follows the type")
                .note("C99 §6.7p2: the declaration still declares its tag or enumeration constants")
                .help("name the type before `;`, or remove `typedef`"),
            | Self::TccLabelAtBlockEnd =>
                new("deprecated use of label at end of compound statement"),
            | Self::ExpectedDeclaratorInDeclaration(token) =>
                expected_with_label("a declarator", "expected a name to declare", *token),
            | Self::ExpectedDeclarationContinuationAfterDeclarator(token, continuation) => {
                let (what, label) = continuation.expected(arena);
                let explanation = expected_with_label(what, label, *token);
                let explanation = match continuation.function_body_note(*token) {
                    | Some(note) => explanation.note(note),
                    | None => explanation,
                };
                missing_semicolon_help(explanation, *token)
            },
            | Self::UnexpectedEndBeforeDeclarationSpecifier =>
                expected("declaration specifiers", None),
            | Self::UnexpectedEndBeforeTypeSpecifier => expected("a type specifier", None),
            | Self::DirectDeclaratorMustStartWithIdentifierOrOpeningParenthesis(token) => {
                let explanation = expected_with_label(
                    "an identifier or `(` in the declarator",
                    "expected a name",
                    *token,
                );
                // An alternate keyword spelling, such as `__thread`, is named
                // as written.
                match token {
                    | Some(TokenType::Keyword(keyword)) => explanation.note(format_in!(
                        arena,
                        "`{}` is a keyword and cannot be used as a name",
                        spelling.unwrap_or(keyword.spelling())
                    )),
                    | _ => explanation,
                }
            },
            | Self::ExpectedDeclaratorAfterOpeningParenthesisInDirectDeclarator(token) =>
                expected_with_label("a declarator after `(`", "expected a declarator", *token),
            | Self::ExpectedClosingParenthesisAfterParenthesizedDeclarator(token) =>
                expected_with_label("`)` to close the declarator", "expected `)`", *token),
            | Self::ExpectedClosingSquareBracketInArrayDirectDeclarator(token) =>
                expected_with_label("`]` to close the array declarator", "expected `]`", *token),
            | Self::UnexpectedEndOfFunctionDeclaratorParameterList =>
                expected_with_label("`)` to close the parameter list", "expected `)`", None),
            | Self::ExpectedIdentifierInKAndRFunctionDeclaratorParameterList(token) =>
                expected_with_label(
                    "a parameter name in the identifier list",
                    "expected an identifier",
                    *token,
                )
                .note(
                    "C99 §6.7.5: an old-style identifier list contains only parameter names \
                     separated by commas",
                ),
            | Self::ExpectedCommaOrClosingParenthesisInKAndRFunctionDeclaratorParameterList(
                token,
            ) => expected_with_label(
                "`,` or `)` after the parameter name",
                "expected `,` or `)`",
                *token,
            ),
            | Self::ExpectedCommaOrClosingParenthesisInFunctionDeclaratorParameterList(token) =>
                expected_with_label(
                    "`,` or `)` after the parameter",
                    "expected `,` or `)`",
                    *token,
                ),
            | Self::ExpectedParameterDeclarationAfterCommaInFunctionDeclarator(token) =>
                expected_with_label(
                    "a parameter declaration or `...` after `,`",
                    "expected a parameter",
                    *token,
                ),
            | Self::ExpectedCommaOrClosingParenthesisInFunctionCall(token) => expected_with_label(
                "`,` or `)` after the argument",
                "expected `,` or `)`",
                *token,
            ),
            | Self::ExpectedStructOrUnionKeyword(token) => expected("`struct` or `union`", *token),
            | Self::StructOrUnionSpecifierWithoutNameAndBody(token) => expected_with_label(
                "a tag name or `{` after `struct` or `union`",
                "expected a tag name or `{`",
                *token,
            ),
            | Self::ExpectedClosingCurlyBraceInStructDeclarationList(token) =>
                expected_with_label("`}` to close the member list", "expected `}`", *token),
            | Self::ExpectedSemicolonBeforeClosingCurlyBraceInStructDeclaratorList =>
                new("expected `;` after the last member declaration, found `}`")
                    .label("expected `;`")
                    .note(
                        "C99 §6.7.2.1: every member declaration ends with `;`, including the last",
                    ),
            | Self::ExpectedCommaOrSemicolonInStructDeclaratorList(token) => expected_with_label(
                "`,` or `;` after the member declarator",
                "expected `,` or `;`",
                *token,
            ),
            | Self::ExpectedEnumKeyword(token) => expected("`enum`", *token),
            | Self::EnumSpecifierWithoutNameAndBody(token) => expected_with_label(
                "a tag name or `{` after `enum`",
                "expected a tag name or `{`",
                *token,
            ),
            | Self::ExpectedEnumerationConstantOrClosingCurlyInEnumeratorList(token) =>
                expected_with_label(
                    "an enumerator name or `}`",
                    "expected an identifier or `}`",
                    *token,
                ),
            | Self::ExpectedEnumeratorBeforeClosingCurlyBrace => new("enum has no enumerators")
                .label("expected an enumerator before `}`")
                .note("C99 §6.7.2.2: an enumerator list contains at least one enumerator"),
            | Self::ExpectedCommaOrClosingCurlyInEnumeratorList(token) => expected_with_label(
                "`,` or `}` after the enumerator",
                "expected `,` or `}`",
                *token,
            ),
            | Self::StorageClassRedefinition(previous, repeated) => new(format_in!(
                arena,
                "cannot combine storage classes `{}` and `{}`",
                previous.spelling(),
                token_spelling(*repeated)
            ))
            .label(format_in!(
                arena,
                "`{}` was already specified",
                previous.spelling()
            ))
            .note("C99 §6.7.1p2: a declaration has at most one storage-class specifier"),
            // An alternate keyword spelling, such as `__thread`, is named as
            // written.
            | Self::ExpectedSemicolonAfterRecord(tag) =>
                new(format_in!(arena, "expected `;` after the {tag} definition"))
                    .label("Clang ends the declaration before this keyword")
                    .note(
                        "Clang takes `__pascal` and `__regcall` among declaration specifiers, but \
                         not straight after a structure or union body",
                    ),
            | Self::AttributeListNotAllowedHere => new("an attribute list cannot appear here")
                .label("Clang takes no attribute list here")
                .note(
                    "Clang takes a standard attribute list in the declaration specifiers only \
                     after the last of them, and after a `*` only before its qualifiers",
                ),
            | Self::DeclarationSpecifierNotAllowedHere(token) => new(format_in!(
                arena,
                "`{}` is not allowed here",
                fmt::from_fn(|f| match spelling {
                    | Some(spelling) => f.write_str(spelling),
                    | None => write!(f, "{}", token_spelling(*token)),
                })
            ))
            .label("only type specifiers and qualifiers may appear here")
            .note(
                if matches!(token, TokenType::Keyword(KeywordTokenType::Alignas)) {
                    "C17 §6.7.5p2: an alignment specifier appears only in a declaration, a member \
                     declaration, or the type name of a compound literal"
                } else {
                    "C99 §6.7.2.1 and §6.7.6: member declarations and type names use a \
                     specifier-qualifier list, which excludes storage classes and `inline`"
                },
            ),
            | Self::ConstSpecifiedTwice => new("duplicate `const`")
                .label("`const` was already specified")
                .note("C99 §6.7.3p4: repeating a qualifier has no effect"),
            | Self::VolatileSpecifiedTwice => new("duplicate `volatile`")
                .label("`volatile` was already specified")
                .note("C99 §6.7.3p4: repeating a qualifier has no effect"),
            | Self::RestrictSpecifiedTwice => new("duplicate `restrict`")
                .label("`restrict` was already specified")
                .note("C99 §6.7.3p4: repeating a qualifier has no effect"),
            | Self::InlineSpecifiedTwice => new("duplicate `inline`")
                .label("`inline` was already specified")
                .note("repeating `inline` has no effect"),
            | Self::ThreadLocalSpecifiedTwice(spelling) =>
                new(format_in!(arena, "duplicate `{spelling}`"))
                    .label(format_in!(arena, "`{spelling}` was already specified"))
                    .note("repeating the thread storage-class specifier has no effect"),
            | Self::ThreadStorageConflict {
                previous,
                conflicting,
            } => new(format_in!(
                arena,
                "cannot combine `{previous}` and `{conflicting}`"
            ))
            .label(format_in!(arena, "`{previous}` was already specified"))
            .note(
                "C11 §6.7.1p2: thread storage combines only with `static` or `extern`, and GNU \
                 `__thread` does not combine with `_Thread_local`",
            ),
            | Self::ConstexprStorageConflict {
                previous,
                conflicting,
            } => new(format_in!(
                arena,
                "cannot combine `{previous}` and `{conflicting}`"
            ))
            .label(format_in!(arena, "`{previous}` was already specified"))
            .note("C23 §6.7.2p2: `constexpr` combines only with `auto`, `register` or `static`"),
            | Self::ConstexprSpecifiedTwice => new("duplicate `constexpr`")
                .label("`constexpr` was already specified")
                .note("C23 §6.7.2p2: a declaration gives `constexpr` at most once"),
            | Self::StaticSpecifiedTwice => new("duplicate `static` in array declarator")
                .label("`static` was already specified")
                .note("C99 §6.7.5: an array declarator takes `static` at most once"),
            | Self::TypeQualifiersBothBeforeAndAfterStaticInArrayDirectDeclarator =>
                new("type qualifiers on both sides of `static`")
                    .label("qualifiers may appear before or after `static`, not both")
                    .note("C99 §6.7.5: write `[static const 3]` or `[const static 3]`"),
            | Self::ConflictingTypeSpecifiers {
                existing,
                conflicting,
            } => new(format_in!(
                arena,
                "cannot combine `{conflicting}` with `{existing}`"
            ))
            .label(format_in!(arena, "conflicts with `{existing}`"))
            .note(SPECIFIER_COMBINATIONS_NOTE),
            | Self::TypeSpecifierSpecifiedTwice(token) => {
                let keyword = token_spelling(*token);
                new(format_in!(arena, "duplicate `{keyword}`"))
                    .label(format_in!(arena, "`{keyword}` was already specified"))
                    .note(SPECIFIER_COMBINATIONS_NOTE)
                    .help(format_in!(arena, "remove the repeated `{keyword}`"))
            },
            | Self::LongSpecifiedThrice => new("`long long long` is too long")
                .label("third `long`")
                .note("C99 §6.7.2p2: `long long` is the longest integer type"),
            | Self::LongLongDoubleSpecified => new("cannot combine `long long` with `double`")
                .label("`long long double` is not a type")
                .note(SPECIFIER_COMBINATIONS_NOTE)
                .help("use `long double` for extended precision"),
            | Self::EmptyDeclarationSpecifiers(token) => {
                let explanation = expected_with_label(
                    "a declaration",
                    "expected a type or storage class",
                    Some(*token),
                );
                if matches!(*token, TokenType::Operator(OperatorTokenType::Semicolon)) {
                    explanation
                        .note("C99 §6.7p2: a declaration must declare something")
                        .help("remove this `;`")
                } else {
                    explanation
                }
            },
            | Self::NoTypeSpecifiersInDeclarationSpecifiers(_) => new("missing type specifier")
                .label("expected a type such as `int` before this")
                .note(
                    "C99 §6.7.2p2: every declaration needs at least one type specifier; C99 \
                     removed implicit `int`",
                ),
            | Self::UnknownTypeName => new(match spelling {
                | Some(spelling) =>
                    format_in!(arena, "unknown type name {}", quote_spelling(spelling)),
                | None => "unknown type name",
            })
            .label("not a type name in scope")
            .note("C99 §6.7.7: an identifier names a type only after a `typedef` declares it"),
            | Self::IncompleteComplexTypeSpecifier =>
                new("plain `_Complex` requires a type specifier; assuming `_Complex double`")
                    .label("no `float`, `double` or `long double` here")
                    .note(SPECIFIER_COMBINATIONS_NOTE),
            | Self::BothStaticAndPointerInArrayDirectDeclarator =>
                new("`static` and `*` in one array declarator")
                    .label("`[*]` cannot be combined with `static`")
                    .note("C99 §6.7.5: `[static N]` and `[*]` are separate forms"),
            | Self::ExpectedAssignmentExpressionAfterStaticInArrayDirectDeclarator =>
                new("expected an array size after `static`")
                    .label("expected an expression")
                    .note("C99 §6.7.5: `[static N]` requires the minimum size `N`"),
            | Self::ExpectedClosingSquareBracketAfterPointerInArrayDirectDeclarator(token) =>
                expected_with_label("`]` after `*`", "expected `]`", Some(*token))
                    .note("C99 §6.7.5: `[*]` declares a variable-length array of unspecified size"),
            | Self::UnexpectedEndOfArrayDeclaratorAfterPointer =>
                expected_with_label("`]` after `*`", "expected `]`", None),
            | Self::PointerSpecifiedTwice => new("duplicate `*` in array declarator")
                .label("`*` was already specified")
                .note("C99 §6.7.5: write `[*]` with a single `*`"),
            | Self::TypeQualifiersWithoutDeclarator =>
                new("expected a declarator after the pointer")
                    .label("qualifiers must be followed by the declared name"),
            | Self::TypeQualifiersBeforePointerInArrayAbstractDirectDeclarator =>
                new("type qualifiers before `*` in an abstract array declarator")
                    .label("not allowed in a type name")
                    .note("C99 §6.7.6: an abstract array declarator allows only `[*]` here"),
            | Self::KAndRFunctionDeclaratorMixedWithModernDeclarator =>
                new("identifier list mixed with parameter declarations")
                    .label("prototype parameter in an old-style identifier list")
                    .note(
                        "C99 §6.7.5: a parameter list is either all names (old style) or all \
                         declarations (prototype)",
                    ),
            | Self::ExpectedClosingParenthesisAfterEllipsisInFunctionDeclaratorParameterList(
                token,
            ) => expected_with_label("`)` after `...`", "expected `)`", Some(*token))
                .note("C99 §6.7.5: `...` must be the last parameter"),
            | Self::UnexpectedEndOfVariadicFunctionDeclaratorParameterList =>
                expected_with_label("`)` after `...`", "expected `)`", None),
            | Self::MemberDeclaresNothing => new("declaration does not declare anything")
                .label("this declaration declares a type but no member"),
            | Self::PragmaInRecord(kind) => new(match kind {
                | super::declaration_syntax::StructOrUnion::Struct =>
                    "this pragma cannot appear in struct declaration",
                | super::declaration_syntax::StructOrUnion::Union =>
                    "this pragma cannot appear in union declaration",
            })
            .label("ignored"),
        }
    }
}

impl ParserErrorType<'_> {
    /// The explanation with owned text, for tests to inspect.
    #[cfg(test)]
    pub(super) fn explain(&self, spelling: Option<&str>) -> crate::diagnostics::OwnedExplanation {
        let arena = Bump::new();
        self.explain_in(&arena, spelling).to_owned_explanation()
    }
}

impl Display for ParserError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.error_type)
    }
}

impl ParserError<'_> {
    /// GCC's and Clang's words for a missing expression, in their diagnostic
    /// formats, and Clang's for the other syntax it expects most often. GCC
    /// names what it found, as its `c_parse_error` does.
    fn gnu_message<'d>(&self, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
        use crate::configuration::DiagnosticFormat as Format;
        let format = context.configuration.diagnostic_format();
        if format == Format::Clang {
            return self.clang_message(context, arena);
        }
        if !matches!(
            self.error_type,
            ParserErrorType::ExpectedStatementExpression("expression operand", _)
        ) {
            return None;
        }
        match format {
            | Format::Gcc => Some(match (self.found, self.found_spelling) {
                | (None, _) | (_, None) => "expected expression at end of input",
                | (Some(TokenType::Identifier | TokenType::Keyword(_)), Some(spelling)) =>
                    format_in!(arena, "expected expression before '{spelling}'"),
                | (Some(TokenType::Integer(_) | TokenType::Float(_)), _) =>
                    "expected expression before numeric constant",
                | (Some(TokenType::String(_)), _) => "expected expression before string constant",
                | (Some(TokenType::Character(_)), _) =>
                    "expected expression before character constant",
                // The operator as C spells it, whatever digraph was written.
                | (Some(token @ TokenType::Operator(_)), spelling) => {
                    let found = format_in!(arena, "{}", token.found(spelling));
                    let found = found.trim_matches('`');
                    format_in!(arena, "expected expression before '{found}' token")
                },
            }),
            | _ => None,
        }
    }

    /// Clang's words for the syntax it expected, as its `err_expected`
    /// family and the declaration-specifier warnings word them, for the
    /// errors bcc reports where Clang does.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23 leaves the form of a
    /// diagnostic implementation-defined.
    fn clang_message<'d>(&self, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
        use ParserErrorType as E;
        // The keyword that begins a statement position, `if` in "if statement".
        let keyword = |position: &'static str| {
            let keyword = position
                .split_once(' ')
                .map_or(position, |(keyword, _)| keyword);
            matches!(
                keyword,
                "if" | "switch" | "while" | "for" | "do" | "case" | "default"
            )
            .then_some(keyword)
        };
        Some(match self.error_type {
            | E::ExpectedStatementExpression("expression operand", _) => "expected expression",
            | E::DirectDeclaratorMustStartWithIdentifierOrOpeningParenthesis(_) =>
                "expected identifier or '('",
            | E::EnumSpecifierWithoutNameAndBody(_) => "expected identifier or '{'",
            | E::ExpectedGotoLabel(_)
            | E::ExpectedEnumerationConstantOrClosingCurlyInEnumeratorList(_)
            | E::ExpectedIdentifierInKAndRFunctionDeclaratorParameterList(_) =>
                "expected identifier",
            | E::ExpectedClosingParenthesisAfterParenthesizedDeclarator(_)
            | E::ExpectedClosingParenthesisAfterEllipsisInFunctionDeclaratorParameterList(_)
            | E::ExpectedCommaOrClosingParenthesisInFunctionCall(_)
            | E::ExpectedCommaOrClosingParenthesisInFunctionDeclaratorParameterList(_)
            | E::ExpectedClosingParenthesisInStatement(..) => "expected ')'",
            | E::ExpectedClosingCurlyBraceInInitializerList(_)
            | E::ExpectedClosingCurlyBraceInCompoundStatement(_)
            | E::ExpectedClosingCurlyBraceInStructDeclarationList(_) => "expected '}'",
            | E::ExpectedClosingSquareBracketInSubscript(_) => "expected ']'",
            | E::ExpectedOpeningParenthesisInStatement(position, _) =>
                format_in!(arena, "expected '(' after '{}'", keyword(position)?),
            | E::ExpectedColonInLabel(position, _) =>
                format_in!(arena, "expected ':' after '{}'", keyword(position)?),
            | E::ExpectedWhileAfterDoBody(_) => "expected 'while' in do/while loop",
            | E::AttributeListNotAllowedHere => "an attribute list cannot appear here",
            | E::ExpectedSemicolonAfterRecord(tag) => format_in!(arena, "expected ';' after {tag}"),
            | E::ConstSpecifiedTwice => self.duplicate_specifier(context, arena, "const"),
            | E::VolatileSpecifiedTwice => self.duplicate_specifier(context, arena, "volatile"),
            | E::RestrictSpecifiedTwice => self.duplicate_specifier(context, arena, "restrict"),
            | E::InlineSpecifiedTwice => self.duplicate_specifier(context, arena, "inline"),
            | E::ThreadLocalSpecifiedTwice(spelling) =>
                self.duplicate_specifier(context, arena, spelling),
            | _ => return None,
        })
    }

    /// Clang's warning for a repeated qualifier, `inline` or thread storage
    /// class, which names `-Werror` when that made it an error.
    /// C99: §6.7.3 paragraph 4, p. 108; PDF p. 120; §6.7.4 paragraph 5,
    /// p. 112; PDF p. 124.
    fn duplicate_specifier<'d>(
        &self,
        context: &Context<'_>,
        arena: &'d Bump,
        specifier: &str,
    ) -> &'d str {
        let severity = if self.severity_is_final {
            self.severity
        } else {
            context.configuration.warning_severity(self.severity)
        };
        let promoted = if severity == ErrorSeverity::Error {
            "-Werror,"
        } else {
            ""
        };
        format_in!(
            arena,
            "duplicate '{specifier}' declaration specifier [{promoted}-Wduplicate-decl-specifier]"
        )
    }
}

impl ParserError<'_> {
    /// TCC's words for a missing `;` or expression, in TCC's diagnostic
    /// format: `skip` in TCC's `tccpp.c` and `unary` in its `tccgen.c` name
    /// the token found as TCC spells it, `<eof>` at the end of input.
    fn tcc_message<'d>(&self, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
        if context.configuration.diagnostic_format() != crate::configuration::DiagnosticFormat::Tcc
        {
            return None;
        }
        let found = match (self.found, self.found_spelling) {
            | (None, _) | (_, None) => "<eof>",
            | (Some(token @ TokenType::Operator(_)), spelling) => {
                let found = format_in!(arena, "{}", token.found(spelling));
                found.trim_matches('`')
            },
            | (Some(token), Some(spelling)) =>
                tcc_constant(token, context, arena).unwrap_or(spelling),
        };
        match self.error_type {
            | ParserErrorType::ExpectedStatementExpression("expression operand", _) =>
                Some(format_in!(arena, "expression expected before '{found}'")),
            | ParserErrorType::ExpectedDeclarationContinuationAfterDeclarator(..)
            | ParserErrorType::ExpectedSemicolonInStatement(..) =>
                Some(format_in!(arena, "';' expected (got '{found}')")),
            | _ if self.error_type.expects_terminating_semicolon() =>
                Some(format_in!(arena, "';' expected (got '{found}')")),
            | _ => None,
        }
    }
}

/// A constant token as TCC's `get_tok_str` in `tccpp.c` spells it: an
/// integer by its value in decimal, a floating constant by its type, and a
/// character or string by its values, each escaped as TCC's `add_char`
/// does; `None` keeps the source spelling.
fn tcc_constant<'d>(token: TokenType, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
    use crate::translation_phases::preprocessing::{
        CharacterTokenType as C,
        FloatTokenType as F,
        IntegerTokenType as I,
    };
    let quoted = |prefix: &str, quote: char, values: &mut dyn Iterator<Item = u32>| {
        let mut text = crate::util::bump::ArenaString::new_in(arena);
        text.push_str(prefix);
        text.push(quote);
        for value in values {
            if matches!(value, 0x27 | 0x22 | 0x5C) {
                text.push('\\');
            }
            match char::from_u32(value).filter(|_| (32..=126).contains(&value)) {
                | Some(printable) => text.push(printable),
                | None if value == 0x0A => text.push_str("\\n"),
                | None => text.push_str(format_in!(
                    arena,
                    "\\{}{}{}",
                    (value >> 6) & 7,
                    (value >> 3) & 7,
                    value & 7
                )),
            }
        }
        text.push(quote);
        text.into_str()
    };
    Some(match token {
        | TokenType::Integer(integer) => {
            let value = match integer {
                | I::Int(value) => u64::from(value.cast_unsigned()),
                | I::Long(value) | I::LongLong(value) => value.get().cast_unsigned(),
                | I::UnsignedInt(value) => u64::from(value),
                | I::UnsignedLong(value) | I::UnsignedLongLong(value) => value.get(),
                | _ => return None,
            };
            format_in!(arena, "{value}")
        },
        | TokenType::Float(F::Float(_) | F::Float32(_)) => "<float>",
        | TokenType::Float(F::Double(_) | F::Float64(_) | F::Float32x(_)) => "<double>",
        | TokenType::Float(F::LongDouble(_) | F::LongDouble128(_) | F::Float64x(_)) =>
            "<long double>",
        | TokenType::Character(C::Char(value)) =>
            quoted("", '\'', &mut [u32::from(value)].into_iter()),
        | TokenType::Character(C::MultiChar(value)) =>
            quoted("", '\'', &mut [value.cast_unsigned()].into_iter()),
        | TokenType::Character(C::WideChar(value)) => quoted("L", '\'', &mut [value].into_iter()),
        | TokenType::String(StringTokenType::String(id)) => {
            let text = context.literal_text_in(arena, id, false)?;
            quoted("", '"', &mut text.bytes().map(u32::from))
        },
        | TokenType::String(StringTokenType::WideString(id)) => {
            let text = context.literal_text_in(arena, id, true)?;
            quoted("L", '"', &mut text.chars().map(u32::from))
        },
        | _ => return None,
    })
}

impl ToDiagnostic for ParserError<'_> {
    fn diagnostic_in<'d>(
        &self,
        context: &Context<'_>,
        source: SourceVectors,
        arena: &'d Bump,
    ) -> Diagnostic<'d> {
        let mut explanation = self.error_type.explain_in(arena, self.found_spelling);
        // The pedantic diagnostic in each compiler's words.
        if matches!(self.error_type, ParserErrorType::EmptyTranslationUnit) {
            explanation.message = if context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang
            {
                "ISO C requires a translation unit to contain at least one declaration \
                 [-Wempty-translation-unit]"
            } else {
                "ISO C forbids an empty translation unit [-Wpedantic]"
            };
        }
        let gnu_words = self.gnu_message(context, arena);
        if let Some(words) = gnu_words {
            explanation.message = words;
            // Clang's words for a repeated specifier name its option.
            if self.warning_group == Some(ParserWarningGroup::RepeatedSpecifiers) {
                explanation = explanation.option_suffix();
            }
        }
        let tcc = self.tcc_message(context, arena);
        // Moved to the left operand by `Parser::cl_assignment_operand`.
        if self.cl_coded
            && let Some(operator) = self.found_spelling
        {
            explanation.message = format_in!(arena, "'{operator}': left operand must be l-value");
            explanation = explanation.msvc_code("C2106");
        }
        // Moved to the `{` by `Parser::cl_unmatched_brace`.
        if self.fatal
            && context.configuration.msvc_wording()
            && matches!(
                self.error_type,
                ParserErrorType::ExpectedClosingCurlyBraceInCompoundStatement(None)
            )
        {
            explanation.message = "'{': no matching token found";
            explanation = explanation.msvc_code("C1075");
        }
        if self.insertion_point.is_some() {
            if self.error_type.expects_terminating_semicolon() {
                // The likely fix is known, so lead with it.
                explanation.message = format_in!(
                    arena,
                    "expected `;`, found {}",
                    found_token(self.found, self.found_spelling)
                );
                if context.configuration.msvc_wording()
                    && let Some((code, message)) =
                        msvc_missing_semicolon(self.found, self.found_spelling, arena)
                {
                    explanation.message = message;
                    explanation = explanation.msvc_code(code);
                }
            }
            explanation.help.clear();
        }
        if let Some(words) = tcc {
            explanation.message = words;
        }
        if self.warning_group == Some(ParserWarningGroup::RepeatedSpecifiers) {
            explanation = explanation.note(
                "`repeated-specifiers` warnings are on by default; pass \
                 `--no-repeated-specifier-warnings` to silence them",
            );
        }
        let mut diagnostic = explanation.at(self.severity, source);
        diagnostic.fatal = self.fatal;
        diagnostic.pragma_mapped = self.pragma_mapped;
        // Clang marks where it expected the syntax, not what it found.
        diagnostic.point = gnu_words.is_some()
            && context.configuration.diagnostic_format()
                == crate::configuration::DiagnosticFormat::Clang;
        let primary = context.get_source_vectors(source);
        for range in self.ranges.iter() {
            // Show only input skipped beyond the token the error is about.
            let skipped: &[SourceVector] = arena.alloc_slice_fill_iter(
                context
                    .get_source_vectors(*range)
                    .iter()
                    .filter(|vector| !primary.contains(vector))
                    .cloned(),
            );
            if !skipped.is_empty() {
                diagnostic = diagnostic.secondary_segments(skipped, "skipped to recover");
            }
        }
        if let Some(insertion_point) = self.insertion_point {
            diagnostic = diagnostic.secondary(insertion_point, "help: add `;` here");
        }
        // Where parsing resumes is only worth showing when it is on another
        // line than the error.
        let primary_line = primary
            .first()
            .map(|vector| (vector.source_file_index, vector.line));
        if self.insertion_point.is_some()
            || self
                .recovery
                .is_some_and(|recovery| recovery.discarded_tokens > 0)
        {
            for related in self.related.iter() {
                let related_line = context
                    .get_source_vectors(related.source_vectors)
                    .first()
                    .map(|vector| (vector.source_file_index, vector.line));
                if related_line != primary_line {
                    diagnostic = diagnostic.secondary(related.source_vectors, related.message);
                }
            }
        }
        diagnostic
    }
}

impl GetSeverity for ParserError<'_> {
    fn severity(&self) -> ErrorSeverity {
        self.severity
    }
}

impl GetPosition for ParserError<'_> {
    fn position(&self, context: &Context<'_>) -> SourcePosition {
        self.source_vectors.position(context)
    }
}

impl GetSourceVectors for ParserError<'_> {
    fn source_vectors(&self, _context: &mut Context<'_>) -> SourceVectors {
        self.source_vectors
    }
}

impl std::error::Error for ParserError<'_> {}

impl GetSeverity for ParserErrorType<'_> {
    /// Quality diagnostics, which C99 does not require, are warnings; every
    /// other parser diagnostic is an error.
    fn severity(&self) -> ErrorSeverity {
        match self.code() {
            | ParserDiagnosticCode::Quality => ErrorSeverity::Warning,
            | ParserDiagnosticCode::Syntax
            | ParserDiagnosticCode::Constraint
            | ParserDiagnosticCode::ResourceLimit => ErrorSeverity::Error,
        }
    }
}

impl Display for ParserErrorType<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let arena = Bump::new();
        f.write_str(self.explain_in(&arena, None).message)
    }
}
