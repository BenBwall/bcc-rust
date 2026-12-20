//! Conditional inclusion and skipping of excluded groups.
//!
//! C99: the `if-section` grammar of §6.10 paragraph 1, p. 145; PDF p. 157
//! (also §A.3, pp. 416-417; PDF pp. 428-429), and conditional inclusion,
//! §6.10.1 paragraphs 3-6, pp. 148-149; PDF pp. 160-161. The controlling
//! expressions of `#if` and `#elif` are evaluated in `expression`.
//!
//! Nesting depth is not limited; §5.2.4.1 paragraph 1, p. 20; PDF p. 32
//! requires at least 63 levels.

use std::{
    fmt::Debug,
    ops::ControlFlow,
};

use super::{
    Expander,
    errors::{
        C23Directive,
        PreprocessorError,
        PreprocessorErrorType,
    },
    runtime::TokenizerFrameType,
};
use crate::{
    configuration::Feature,
    translation_phases::{
        Context,
        GetSourceFileIndex,
        SourceVector,
        SourceVectors,
        TextEventKind,
        TranslationPhase,
        preprocessor_tokenizer::{
            PreprocessorToken,
            PreprocessorTokenType,
        },
    },
    util::bump::Bump,
};

impl Expander<'_, '_, '_, '_> {
    /// Opens a conditional and processes its group when the controlling
    /// expression is nonzero.
    ///
    /// C99: §6.10.1 paragraph 3, p. 148; PDF p. 160.
    pub(super) fn parse_if_directive(&mut self, directive: PreprocessorToken) {
        self.state.open_conditionals.push(ConditionalGroup::new(
            self.state.arena,
            self.context,
            directive,
        ));
        let taken =
            self.eval_preprocessor_expression(PreprocessorErrorType::NoConditionInIfDirective);
        if self.tracing() {
            self.trace_condition(directive.source_vectors, taken, true);
        }
        if taken {
            self.resume_at_line_start();
        } else {
            self.skip_over_dead_code(true, SkipMode::FalseGroup);
        }
    }

    /// `#elif` and `#else` reached while translating a group end that group:
    /// the rest of the conditional is skipped through its `#endif`.
    ///
    /// C99: §6.10.1 paragraph 6, p. 149; PDF p. 161. The skipped `#elif`'s
    /// expression is not evaluated.
    ///
    /// GCC reports an `#elifdef` or `#elifndef` its `gnu` modes read before
    /// C23, `gcc_extension`, only as an arm of an open conditional, after
    /// any error in its place (GCC 14, `libcpp/directives.cc`, `do_elif`).
    pub(super) fn parse_elif_directive(
        &mut self,
        directive: PreprocessorToken,
        gcc_extension: Option<C23Directive>,
    ) {
        let name = conditional_directive_name(self.context, directive);
        self.skip_remaining_groups(
            directive,
            PreprocessorErrorType::ElifDirectiveWithoutIfDirective(name),
            gcc_extension,
        );
    }

    /// Handles `#else`: the group it controls is processed only when no
    /// earlier condition held, which reaching it here rules out.
    ///
    /// C99: §6.10.1 paragraph 6, p. 149; PDF p. 161.
    pub(super) fn parse_else_directive(&mut self, directive: PreprocessorToken) {
        self.skip_remaining_groups(
            directive,
            PreprocessorErrorType::ElseDirectiveWithoutIfDirective,
            None,
        );
    }

    /// Handles `#endif`, which closes the innermost open conditional of the
    /// current file.
    ///
    /// C99: `endif-line`, §6.10 paragraph 1, p. 145; PDF p. 157.
    pub(super) fn parse_endif_directive(&mut self, directive: PreprocessorToken) {
        if self.state.open_conditionals.len() <= self.current_file_conditional_base() {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::MoreEndifDirectivesThanIfDirectives,
                source_vectors: directive.source_vectors,
            });
        } else {
            let _ = self.state.open_conditionals.pop();
        }
        self.record_group_end(directive);
        self.finish_conditional_directive("endif");
    }

    /// C99: `# ifdef identifier new-line`, §6.10.1 paragraph 5, pp. 148-149;
    /// PDF pp. 160-161.
    pub(super) fn parse_ifdef_directive(&mut self, directive: PreprocessorToken) {
        self.parse_macro_test_directive(directive, "ifdef");
    }

    /// C99: `# ifndef identifier new-line`, §6.10.1 paragraph 5, pp. 148-149;
    /// PDF pp. 160-161.
    pub(super) fn parse_ifndef_directive(&mut self, directive: PreprocessorToken) {
        self.parse_macro_test_directive(directive, "ifndef");
    }

    /// Skips the lines of a conditional group that is not being translated
    /// (C99 §6.10.1p6). Only conditional directives are recognized inside
    /// skipped lines; every other line, including malformed directives, is
    /// ignored.
    ///
    /// `at_line_start` says whether the directive that started the skip has
    /// already consumed its terminating newline.
    ///
    /// C99: §6.10.1 paragraph 6, p. 149; PDF p. 161, and the relaxed syntax
    /// of skipped groups, §6.10 paragraph 4, p. 147; PDF p. 159.
    fn skip_over_dead_code(&mut self, at_line_start: bool, mode: SkipMode) {
        self.context.skipping_group = true;
        self.skip_group_lines(at_line_start, mode);
        self.context.skipping_group = false;
    }

    /// The loop of [`Self::skip_over_dead_code`].
    fn skip_group_lines(&mut self, mut at_line_start: bool, mode: SkipMode) {
        let depth = self.state.open_conditionals.len();
        // Where the skipped group starts and where the directive that ends
        // it starts, as byte offsets, for the trace: `#line` changes the
        // lines it counts, not the bytes.
        let file = self.source_file_index();
        let mut after = (self.position().index, at_line_start);
        let mut until = None;
        self.context.set_ignore_tokenizer_errors(true);
        'lines: while depth > 0 && self.state.open_conditionals.len() >= depth {
            if !at_line_start {
                loop {
                    match self.tokenizer.next_item(self.context) {
                        | Some(token) if token.kind == PreprocessorTokenType::Newline => break,
                        | Some(_) => {},
                        | None => break 'lines,
                    }
                }
            }
            at_line_start = false;
            let Some(first) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
            else {
                break 'lines;
            };
            match first.kind {
                | PreprocessorTokenType::Newline => {
                    at_line_start = true;
                    continue 'lines;
                },
                | PreprocessorTokenType::Hash => {},
                | _ => continue 'lines,
            }
            let Some(name) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) else {
                break 'lines;
            };
            match name.kind {
                | PreprocessorTokenType::Newline => {
                    at_line_start = true;
                    continue 'lines;
                },
                | PreprocessorTokenType::Identifier
                | PreprocessorTokenType::UniversalIdentifier => {},
                | _ => continue 'lines,
            }
            let innermost = self.state.open_conditionals.len() == depth;
            if innermost
                && self.tracing()
                && matches!(
                    self.context.string_cache.at(name.contents),
                    "endif" | "elif" | "elifdef" | "elifndef" | "else"
                )
            {
                until = Some(
                    self.context
                        .first_source_vector_or_default(name.source_vectors)
                        .index as usize,
                );
            }
            match self.context.string_cache.at(name.contents) {
                | "if" | "ifdef" | "ifndef" => self
                    .state
                    .open_conditionals
                    .push(ConditionalGroup::new(self.state.arena, self.context, name)),
                | "endif" => {
                    let _ = self.state.open_conditionals.pop();
                    if innermost {
                        self.context.set_ignore_tokenizer_errors(false);
                        self.record_group_end(name);
                        self.finish_conditional_directive("endif");
                        at_line_start = true;
                    }
                },
                | "elif" if innermost => {
                    let valid = self.check_conditional_arm(name, false);
                    if !valid || mode == SkipMode::ToEndif {
                        if valid {
                            self.trace_unevaluated_arm(name, file, &mut after, until);
                        }
                        continue 'lines;
                    }
                    self.context.set_ignore_tokenizer_errors(false);
                    let taken = self.eval_preprocessor_expression(
                        PreprocessorErrorType::NoConditionInElifDirective,
                    );
                    if self.tracing() {
                        self.trace_condition(name.source_vectors, taken, true);
                    }
                    self.trace_skip_end(file, after, until);
                    if taken {
                        self.record_group_end(name);
                        self.resume_at_line_start();
                        return;
                    }
                    // The next group is skipped on its own.
                    after = (until.unwrap_or(after.0), false);
                    self.context.set_ignore_tokenizer_errors(true);
                    at_line_start = true;
                },
                | "elifdef" | "elifndef"
                    if innermost && self.context.configuration.accepts(Feature::Elifdef) =>
                {
                    let valid = self.check_conditional_arm(name, false);
                    let directive = c23_conditional(self.context, name);
                    // Clang reports each one it meets, in a skipped group
                    // too.
                    let clang = self.context.configuration.reports_c23_directives();
                    if clang {
                        self.report_c23_directive(directive, name.source_vectors);
                    }
                    if !valid || mode == SkipMode::ToEndif {
                        if valid {
                            self.trace_unevaluated_arm(name, file, &mut after, until);
                        }
                        continue 'lines;
                    }
                    self.context.set_ignore_tokenizer_errors(false);
                    // GCC's `gnu` modes report it only where taking the group
                    // tells it from an older compiler's skipping it, at the
                    // end of the line it has read; the other identities with
                    // its rules, at its name.
                    let configuration = self.context.configuration;
                    let silent = configuration.silent_extension(Feature::Elifdef);
                    if !clang && !silent {
                        self.report_c23_directive(directive, name.source_vectors);
                    }
                    let (taken, end) = self.eval_macro_test(directive.name());
                    if taken && silent {
                        let at = end
                            .filter(|_| configuration.reports_elifdef_as_gcc())
                            .unwrap_or(name.source_vectors);
                        self.report_c23_directive(directive, at);
                    }
                    if self.tracing() {
                        self.trace_condition(name.source_vectors, taken, true);
                    }
                    at_line_start = true;
                    self.trace_skip_end(file, after, until);
                    if taken {
                        self.record_group_end(name);
                        self.resume_at_line_start();
                        return;
                    }
                    after = (until.unwrap_or(after.0), false);
                    self.context.set_ignore_tokenizer_errors(true);
                },
                // Clang reports one in a nested skipped group too.
                // Clang extension: Clang 23, `Lexer`'s
                // `SkipExcludedConditionalBlock`.
                | "elifdef" | "elifndef" if self.context.configuration.reports_c23_directives() => {
                    let directive = c23_conditional(self.context, name);
                    self.report_c23_directive(directive, name.source_vectors);
                },
                | "else" if innermost => {
                    let valid = self.check_conditional_arm(name, true);
                    self.context.set_ignore_tokenizer_errors(false);
                    self.finish_conditional_directive("else");
                    at_line_start = true;
                    let taken = valid && mode == SkipMode::FalseGroup;
                    if self.tracing() {
                        self.trace_condition(name.source_vectors, taken, taken);
                    }
                    if taken {
                        break 'lines;
                    }
                    // The `#else` group is skipped on its own.
                    self.trace_skip_end(file, after, until);
                    after = (until.unwrap_or(after.0), false);
                    self.context.set_ignore_tokenizer_errors(true);
                },
                | _ => {},
            }
        }
        self.context.set_ignore_tokenizer_errors(false);
        if !at_line_start {
            self.skip_until_newline();
        }
        self.trace_skip_end(file, after, until);
        self.resume_at_line_start();
    }

    /// Records the lines a skip passed over: from `after` up to the
    /// directive at byte `until` that ended the group, or to the end of the
    /// file.
    fn trace_skip_end(&mut self, file: u32, after: (usize, bool), until: Option<usize>) {
        if self.tracing() {
            self.trace_skipped(file, after, until);
        }
    }

    /// Records an `#elif` met after a processed group, whose condition is
    /// not evaluated, and the group before it; the group after it is
    /// skipped on its own.
    ///
    /// C99: §6.10.1 paragraph 6, p. 149; PDF p. 161.
    fn trace_unevaluated_arm(
        &mut self,
        name: PreprocessorToken,
        file: u32,
        after: &mut (usize, bool),
        until: Option<usize>,
    ) {
        if self.tracing() {
            self.trace_condition(name.source_vectors, false, false);
            self.trace_skip_end(file, *after, until);
            *after = (until.unwrap_or(after.0), false);
        }
    }
}

/// One source-file-local conditional, including whether its final arm began.
///
/// C99: `if-section`, §6.10 paragraph 1, p. 145; PDF p. 157: an `if-group`,
/// any `elif-groups`, at most one `else-group`, and an `endif-line`.
#[derive(Debug)]
pub(super) struct ConditionalGroup<'pp> {
    pub(super) source: &'pp [SourceVector],
    saw_else:          bool,
}

/// How far [`Expander::skip_over_dead_code`] skips.
///
/// C99: §6.10.1 paragraph 6, p. 149; PDF p. 161: only the first group whose
/// condition is true is processed, else the `#else` group if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkipMode {
    /// A group whose condition was false: stop at the matching `#elif` whose
    /// condition holds, at `#else`, or at `#endif`.
    FalseGroup,
    /// The groups after a translated one: skip through the matching `#endif`.
    ToEndif,
}

impl<'tu> Expander<'_, 'tu, '_, '_> {
    /// Physical source frames own conditional groups. Presumed filenames
    /// changed by #line do not change the frame's boundary.
    fn current_file_conditional_base(&self) -> usize {
        self.tokenizer_stack
            .iter()
            .rev()
            .find_map(|frame| match &frame.frame_type {
                | TokenizerFrameType::SourceFile {
                    conditional_base, ..
                } => Some(*conditional_base),
                | _ => None,
            })
            .unwrap_or(0)
    }

    /// Skips the remaining `#elif` and `#else` groups of a conditional whose
    /// processed group has ended; an unmatched directive is diagnosed with
    /// `unmatched_error` instead.
    ///
    /// C99: only the first group whose condition holds is processed,
    /// §6.10.1 paragraph 6, p. 149; PDF p. 161.
    fn skip_remaining_groups(
        &mut self,
        directive: PreprocessorToken,
        unmatched_error: PreprocessorErrorType<'tu>,
        gcc_extension: Option<C23Directive>,
    ) {
        if self.state.open_conditionals.len() <= self.current_file_conditional_base() {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     unmatched_error,
                source_vectors: directive.source_vectors,
            });
            self.skip_until_newline();
            return;
        }
        let is_else = self.context.string_cache.at(directive.contents) == "else";
        _ = self.check_conditional_arm(directive, is_else);
        if let Some(extension) = gcc_extension {
            self.report_c23_directive(extension, directive.source_vectors);
        }
        if self.tracing() {
            self.trace_condition(directive.source_vectors, false, false);
        }
        if is_else {
            self.finish_conditional_directive("else");
        }
        self.skip_over_dead_code(is_else, SkipMode::ToEndif);
    }

    /// Whether an `#elif` or `#else` may follow the arms already seen: none
    /// may follow the `else-group`.
    ///
    /// C99: `if-section`, §6.10 paragraph 1, p. 145; PDF p. 157.
    fn check_conditional_arm(&mut self, directive: PreprocessorToken, is_else: bool) -> bool {
        let Some(group) = self.state.open_conditionals.last_mut() else {
            return false;
        };
        if group.saw_else {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::ConditionalArmAfterElse(
                    conditional_directive_name(self.context, directive),
                ),
                source_vectors: directive.source_vectors,
            });
            return false;
        }
        group.saw_else = is_else;
        true
    }

    /// Ends an `#else` or `#endif` line, which takes no tokens.
    ///
    /// C99: §6.10 paragraph 1, p. 145; PDF p. 157, and footnote 147, p. 149;
    /// PDF p. 161.
    /// Records for `cl`'s layout of the text the conditional directive
    /// `directive` names that ends a group: an `#endif`, or an `#elif` that
    /// takes its group after a skipped one (`cl` writes an `#else` as an
    /// empty line).
    fn record_group_end(&mut self, directive: PreprocessorToken) {
        let line = self
            .context
            .first_source_vector_or_default(directive.source_vectors)
            .line;
        self.record_cl_text_line(TextEventKind::ConditionalEnded, Some(line));
    }

    fn finish_conditional_directive(&mut self, name: &'static str) {
        if let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
            && token.kind != PreprocessorTokenType::Newline
        {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::ExtraTokensAfterConditionalDirective(name),
                source_vectors: token.source_vectors,
            });
            self.skip_until_newline();
        }
        self.resume_at_line_start();
    }

    /// Handles `#ifdef` and `#ifndef`, as `name` says. A missing macro name
    /// is diagnosed and the group is skipped, as GCC and Clang do.
    ///
    /// C99: §6.10.1 paragraph 5, pp. 148-149; PDF pp. 160-161: the same
    /// tests as `#if defined identifier` and `#if !defined identifier`.
    fn parse_macro_test_directive(&mut self, directive: PreprocessorToken, name: &'static str) {
        self.state.open_conditionals.push(ConditionalGroup::new(
            self.state.arena,
            self.context,
            directive,
        ));
        let (taken, _) = self.eval_macro_test(name);
        if self.tracing() {
            self.trace_condition(directive.source_vectors, taken, true);
        }
        if taken {
            self.resume_at_line_start();
        } else {
            self.skip_over_dead_code(true, SkipMode::FalseGroup);
        }
    }

    /// Reads the macro name that `#ifdef`, `#ifndef`, `#elifdef`, or
    /// `#elifndef` (named by `directive`) tests, and returns whether the
    /// test holds and the new-line that ends the directive, where GCC
    /// reports a pedantic `#elifdef`.
    ///
    /// C99: §6.10.1p5, pp. 148-149; PDF pp. 160-161. C23: §6.10.2p16,
    /// p. 168; PDF p. 181: elifdef tests a macro name directly. Clang's
    /// implementation-defined deprecation pragma also checks these uses
    /// (C99 §6.10.6p1, p. 159; PDF p. 171).
    fn eval_macro_test(&mut self, directive: &'static str) -> (bool, Option<SourceVectors>) {
        let wants_defined = matches!(directive, "ifdef" | "elifdef");
        let Some(name) = self.expect_token_from_previous_phase::<true>(
            |_, t| t.kind.is_identifier(),
            |_, token| {
                ControlFlow::Break(PreprocessorError {
                    error_type:     if wants_defined {
                        PreprocessorErrorType::ExpectedIdentifierInIfdefDirective(
                            directive, token.kind,
                        )
                    } else {
                        PreprocessorErrorType::ExpectedIdentifierInIfndefDirective(
                            directive, token.kind,
                        )
                    },
                    source_vectors: token.source_vectors,
                })
            },
            if wants_defined {
                "parsing ifdef directive"
            } else {
                "parsing ifndef directive"
            },
        ) else {
            if !self.current_is_newline {
                self.skip_until_newline();
            }
            return (false, None);
        };
        self.warn_deprecated_macro(name);
        let end = self.expect_token_from_previous_phase::<true>(
            |_, t| t.kind == PreprocessorTokenType::Newline,
            |_, t| {
                ControlFlow::Break(PreprocessorError {
                    error_type:     if wants_defined {
                        PreprocessorErrorType::ExtraTokensAfterIfdefDirective(directive)
                    } else {
                        PreprocessorErrorType::ExtraTokensAfterIfndefDirective(directive)
                    },
                    source_vectors: t.source_vectors,
                })
            },
            "parsing conditional directive",
        );
        if end.is_none() {
            self.skip_until_newline();
        }
        self.note_lazy_name(name.identifier_id(self.context));
        let defined = self
            .state
            .macro_definitions
            .contains_key(&name.identifier_id(self.context));
        (
            defined == wants_defined,
            end.map(|token| token.source_vectors),
        )
    }
}

impl<'pp> ConditionalGroup<'pp> {
    fn new(pp: &'pp Bump, context: &Context<'_>, directive: PreprocessorToken) -> Self {
        Self {
            source:   context.copy_source_vectors_in(directive.source_vectors, pp),
            saw_else: false,
        }
    }
}

/// Which of `#elifdef` and `#elifndef` `directive` names.
fn c23_conditional(context: &Context<'_>, directive: PreprocessorToken) -> C23Directive {
    if conditional_directive_name(context, directive) == "elifdef" {
        C23Directive::Elifdef
    } else {
        C23Directive::Elifndef
    }
}

/// The spelling of a conditional directive's name, for its diagnostics.
fn conditional_directive_name(context: &Context<'_>, directive: PreprocessorToken) -> &'static str {
    match context.string_cache.at(directive.contents) {
        | "else" => "else",
        | "elifdef" => "elifdef",
        | "elifndef" => "elifndef",
        | _ => "elif",
    }
}
