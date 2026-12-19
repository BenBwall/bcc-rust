//! Directive dispatch reads the name after a line-leading `#` and selects the
//! handler for it. Each handler consumes its directive line. Include handling
//! opens a source-file frame; definitions update the macro table; conditional
//! directives delegate to the conditional reader. Operands are macro-replaced
//! only where the directive requires it. Language syntax is left to the parser.
//!
//! For `#define N 2` followed by `#if N`, dispatch first calls the definition
//! handler, which stores `2` as N's replacement. The conditional handler then
//! evaluates N after macro replacement and keeps the following group.
//!
//! Read [`Expander::parse_directive`] first, then
//! [`Expander::parse_include_directive`] and
//! [`Expander::parse_define_directive`]. The shared reading state is
//! [`Expander`].
//!
//! Files by role:
//!
//! - Source files and presumed locations: `directives/include.rs`,
//!   `directives/line.rs`.
//! - Macro definitions: `directives/definitions.rs`.
//! - Messages and pragmas: `directives/error.rs`, `directives/pragma.rs`, with
//!   the diagnostic pragmas in `directives/pragma/diagnostic.rs`.
//! - Conditional groups: the sibling `conditional.rs` and `expression.rs`.
//!
//! C99: directive grammar, §6.10 paragraph 1, pp. 145-146; PDF pp. 157-158;
//! grammar summary §A.3, pp. 416-418; PDF pp. 428-430.
//!
//! C99: includes, §6.10.2, pp. 149-151; PDF pp. 161-163.
//!
//! C99: definitions, §6.10.3, pp. 151-153; PDF pp. 163-165;
//! undefinition, §6.10.3.5, p. 155; PDF p. 167.
//!
//! C99: line control, §6.10.4, p. 158; PDF p. 170.
//!
//! C99: error and pragma directives, §§6.10.5-6.10.6, p. 159; PDF p. 171;
//! null directive, §6.10.7, p. 160; PDF p. 172.
//!
//! C99: operand replacement, §6.10 paragraph 7, p. 147; PDF p. 159.
//! Pragma operands are not replaced, as §6.10.6 paragraph 1 footnote 152
//! permits.

// Source files and presumed locations.
mod include;
mod line;

// Macro definitions.
mod definitions;

// Messages and pragmas.
mod error;
mod pragma;

pub(in crate::translation_phases::preprocessing) use pragma::PragmaOperator;
pub(crate) use pragma::WarningSpecifier;

use super::{
    Expander,
    LiteralUnit,
    errors::{
        C23Directive,
        PreprocessorError,
        PreprocessorErrorType,
    },
    language_features,
};
use crate::{
    configuration::{
        CompilerIdentity,
        Feature,
    },
    translation_phases::preprocessor_tokenizer::{
        PreprocessorToken,
        PreprocessorTokenType,
    },
};

impl Expander<'_, '_, '_, '_> {
    /// Executes the directive that `token`, a `#`, introduces.
    ///
    /// C99: §6.10 paragraphs 1-3, pp. 145-147; PDF pp. 157-159. A `#` begins
    /// a directive only at the start of a line, which the caller checked
    /// ([`Expander::begins_directive`]). A name that is
    /// not a directive makes a `non-directive`, to which C99 gives no
    /// meaning; it is diagnosed and skipped, as GCC and Clang do.
    /// `# new-line` is the null directive (§6.10.7 paragraph 1, p. 160; PDF
    /// p. 172). Already preprocessed input takes only the directives GCC's
    /// `-fpreprocessed` reads; that mode is an extension, as is TCC's
    /// script line.
    pub(super) fn parse_directive(&mut self, token: PreprocessorToken) {
        // GCC's `-fpreprocessed` reads a directive only when its `#` starts
        // the line; an indented one is not a directive there.
        if self.context.preprocessed_input
            && self
                .context
                .first_source_vector(token.source_vectors)
                .column
                != 1
        {
            self.language_error(
                "preprocessed input takes a directive only at the start of a line",
                token.source_vectors,
            );
            self.skip_until_newline();
            return;
        }
        let Some(directive) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
        else {
            return;
        };
        match directive.kind {
            // Null directive (C99 §6.10.7p1).
            | PreprocessorTokenType::Newline => {
                self.resume_at_line_start();
                return;
            },
            // This is the general case. We handle it in the function body.
            // If token is defined, it'll be handled when we match on contents.
            | PreprocessorTokenType::Defined
            | PreprocessorTokenType::Identifier
            | PreprocessorTokenType::UniversalIdentifier => (),
            // A GNU line marker, as preprocessed output spells `#line`.
            | PreprocessorTokenType::Number => {
                self.parse_line_marker(directive);
                return;
            },
            // TCC skips a `#!` line that starts a file, so a C source can be
            // a script (`#!/usr/bin/tcc -run`).
            | PreprocessorTokenType::ExclamationMark if self.starts_tcc_script(token) => {
                self.skip_until_newline();
                return;
            },
            | _ => {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::HashMustBeFollowedByIdentifier,
                    source_vectors: directive.source_vectors,
                });
                self.skip_until_newline();
                return;
            },
        }
        if self.tracing() {
            self.trace_directive(directive);
        }
        let name = self.context.string_cache.at(directive.contents);
        if self.context.preprocessed_input
            && !matches!(name, "pragma" | "ident" | "sccs" | "define" | "undef")
        {
            // GCC's `-fpreprocessed` reads only these directives; it hands
            // any other to the parser, which rejects the stray `#`.
            self.language_error(
                "preprocessed input takes no directive other than a line marker, #pragma, #ident, \
                 #define or #undef",
                directive.source_vectors,
            );
            self.skip_until_newline();
            return;
        }
        match name {
            | "if" => self.parse_if_directive(directive),
            | "ifdef" => self.parse_ifdef_directive(directive),
            | "ifndef" => self.parse_ifndef_directive(directive),
            | "elif" => self.parse_elif_directive(directive, None),
            // GCC's `gnu` modes report one met after a group they took, where
            // an older compiler would reject it, though not in a skipped
            // group (GCC 14, `libcpp/directives.cc`, `do_elif`).
            | name @ ("elifdef" | "elifndef")
                if self.context.configuration.accepts(Feature::Elifdef) =>
            {
                let extension = if name == "elifdef" {
                    C23Directive::Elifdef
                } else {
                    C23Directive::Elifndef
                };
                let configuration = self.context.configuration;
                if configuration.reports_elifdef_as_gcc() {
                    self.parse_elif_directive(directive, Some(extension));
                } else {
                    if !configuration.silent_extension(Feature::Elifdef) {
                        self.report_c23_directive(extension, directive.source_vectors);
                    }
                    self.parse_elif_directive(directive, None);
                }
            },
            | "else" => self.parse_else_directive(directive),
            | "endif" => self.parse_endif_directive(directive),
            | "include" => self.parse_include_directive(directive),
            | "include_next" => {
                self.context.report_extension(
                    Feature::IncludeNext,
                    "#include_next",
                    directive.source_vectors,
                );
                self.parse_include_directive(directive);
            },
            // GCC has no `#embed` until its version 15.
            | "embed"
                if self.context.configuration.accepts(Feature::Embed)
                    && !(self.context.configuration.compiler_extensions()
                        && self.context.configuration.compiler_identity().rules()
                            == crate::configuration::RuleSet::Gcc) =>
                self.parse_embed_directive(directive),
            // GCC's deprecated assertions, which bcc reads no further; they
            // have no meaning without its `#if #predicate`.
            // GNU extension: GCC manual, "Obsolete Features".
            | "assert" | "unassert"
                if self.context.configuration.compiler_extensions()
                    && self.context.configuration.compiler_identity().rules()
                        == crate::configuration::RuleSet::Gcc =>
            {
                self.gcc_deprecated_directive(
                    if name == "assert" {
                        "assert"
                    } else {
                        "unassert"
                    },
                    directive.source_vectors,
                );
                self.skip_until_newline();
                self.resume_at_line_start();
            },
            // `#import` includes a header once, as `#pragma once` in it
            // would: a GCC extension GCC deprecates, and a Clang one it
            // reports only under `-pedantic`, which bcc does not model.
            // GNU extension: GCC manual, "Alternatives to Wrapper #ifndef".
            | "import" if self.context.configuration.compiler_extensions() => {
                if self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Gcc
                {
                    self.gcc_deprecated_directive("import", directive.source_vectors);
                } else {
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     PreprocessorErrorType::ImportExtension,
                        source_vectors: directive.source_vectors,
                    });
                }
                self.parse_include_directive(directive);
            },
            | "ident" | "sccs" => {
                self.context.report_extension(
                    Feature::IdentDirective,
                    "#ident/#sccs",
                    directive.source_vectors,
                );
                let operand = Self::next_ignore_whitespace(&mut self.tokenizer, self.context);
                if operand.is_none_or(|t| t.kind != PreprocessorTokenType::String) {
                    self.language_error(
                        "expected a string literal after #ident/#sccs",
                        directive.source_vectors,
                    );
                }
                if operand.is_none_or(|t| t.kind != PreprocessorTokenType::Newline) {
                    self.skip_until_newline();
                }
                self.resume_at_line_start();
            },
            | "define" => self.parse_define_directive(),
            | "undef" => self.parse_undef_directive(),
            | "line" => self.parse_line_directive(),
            | "error" => self.parse_error_directive(directive),
            | "warning"
                if self
                    .context
                    .configuration
                    .accepts(Feature::WarningDirective) =>
            {
                self.report_c23_directive(C23Directive::Warning, directive.source_vectors);
                self.parse_error_directive(directive);
                self.resume_at_line_start();
            },
            | "pragma" => {
                let from = self
                    .context
                    .first_source_vector(directive.source_vectors)
                    .index;
                let at = self.reading_position();
                if !self.parse_pragma_directive(from, at, None) {
                    self.skip_until_newline();
                }
                self.resume_at_line_start();
            },
            // GCC and Clang refuse what bcc itself only warns of.
            // C99: §6.10 paragraph 2, p. 145; PDF p. 157 (a non-directive).
            // GCC names the directive.
            | _ if self.context.configuration.compiler_extensions() => {
                let message = if self.context.configuration.compiler_identity()
                    == CompilerIdentity::Gcc
                {
                    self.context
                        .diagnostic_format(format_args!("invalid preprocessing directive #{name}"))
                } else {
                    "invalid preprocessing directive"
                };
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::LanguageConstraint(message),
                    source_vectors: directive.source_vectors,
                });
                self.skip_until_newline();
            },
            | _ => {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::UnknownDirective,
                    source_vectors: directive.source_vectors,
                });
                self.skip_until_newline();
            },
        }
    }

    /// Whether the `#` token starts its file under the TCC identity, which
    /// reads a following `!` as a script line to skip (`tccpp.c`,
    /// `preprocess`). TCC extension; GCC and Clang reject the line as a
    /// non-directive.
    fn starts_tcc_script(&self, hash: PreprocessorToken) -> bool {
        self.context.configuration.compiler_identity() == CompilerIdentity::Tcc
            && self.context.first_source_vector(hash.source_vectors).index == 0
    }
}

impl Expander<'_, '_, '_, '_> {
    /// GCC's report of a directive it keeps for compatibility: as an
    /// extension under `-pedantic`, and otherwise under `-Wdeprecated`
    /// (`directive_diagnostics` in GCC 14's `libcpp/directives.cc`).
    /// GNU extension: GCC manual, "Obsolete Features".
    fn gcc_deprecated_directive(
        &mut self,
        name: &'static str,
        source_vectors: crate::translation_phases::SourceVectors,
    ) {
        if self.context.configuration.extension_policy()
            == crate::configuration::ExtensionPolicy::Allow
        {
            self.context.preprocessor_error(PreprocessorError {
                error_type: PreprocessorErrorType::DeprecatedDirective(name),
                source_vectors,
            });
        } else {
            let spelling = match name {
                | "assert" => "#assert",
                | "unassert" => "#unassert",
                | _ => "#import",
            };
            self.context
                .report_extension(Feature::IdentDirective, spelling, source_vectors);
        }
    }
}
