//! Pragma directive execution, destringizing, and implementation-defined
//! operands.
//!
//! C99: #pragma, §6.10.6, p. 159; PDF p. 171; _Pragma destringizing,
//! §6.10.9 paragraph 1, p. 161; PDF p. 173.

mod clang_fp;
mod comment;
mod diagnostic;
mod ms_struct;
mod target;

use std::fmt::Write as _;

pub(crate) use diagnostic::WarningSpecifier;

use super::super::{
    Expander,
    errors::{
        PreprocessorError,
        PreprocessorErrorType,
    },
    runtime::MacroDeprecation,
    token::{
        StringTokenType,
        TokenType,
    },
};
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        Context,
        SourcePosition,
        SourceVectors,
        TextEvent,
        TextEventKind,
        interface::StrExt,
        pragma_fenv::FenvPragmaKind,
        preprocessor_tokenizer::{
            OutputSpacing,
            PreprocessorToken,
            PreprocessorTokenType,
            ucn,
        },
    },
    util::{
        bump::ArenaString,
        string_cache::StringCacheId,
    },
};

/// A pragma operator, `_Pragma` or `__pragma`, whose pragma `cl`'s text
/// writes back where the operator stood ([`TextEventKind::PragmaOperator`]):
/// the place a token there would have, as a text of phase 4 places tokens.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::preprocessing) struct PragmaOperator<'tu> {
    file:    u32,
    line:    u32,
    column:  u32,
    spacing: OutputSpacing,
    /// `_Pragma`'s string literal destringized, which `cl` writes as it is;
    /// `None` for `__pragma`, whose tokens are written.
    string:  Option<&'tu str>,
}

impl<'tu> PragmaOperator<'tu> {
    /// This `_Pragma` operator, whose literal destringized to `string`.
    pub(in crate::translation_phases::preprocessing) fn with_string(
        self,
        string: &'tu str,
    ) -> Self {
        Self {
            string: Some(string.strip_suffix('\n').unwrap_or(string)),
            ..self
        }
    }
}

impl<'tu> Expander<'_, 'tu, '_, '_> {
    /// The pragma operator `operator` (`_Pragma` or `__pragma`), just read,
    /// as `cl`'s text writes it back; `None` unless this is a text of phase 4
    /// under the `cl` identity. The operator takes the spacing a token read
    /// in its place would, so the token after it is spaced as the source
    /// spaces it from the operator. It stands where such a token would: at
    /// the outermost invocation that produced it, or where it is spelled.
    pub(in crate::translation_phases::preprocessing) fn pragma_operator(
        &mut self,
        operator: PreprocessorToken,
    ) -> Option<PragmaOperator<'tu>> {
        if !self.state.as_text
            || self.context.configuration.compiler_identity() != CompilerIdentity::Msvc
        {
            return None;
        }
        let (file, position) = self.reading_position()?;
        // The caller restores the state after the operator and notes there
        // that it stood in for a token (`SpacingState::stood_in`).
        let mut spaced = operator;
        let mut state = self.spacing;
        state.give(&mut spaced);
        let spelled = self
            .context
            .get_source_vectors(operator.source_vectors)
            .first()
            .map(|vector| (vector.source_file_index, vector.line, vector.column));
        let invocation = self
            .outermost_invocation()
            .map(|vector| (vector.source_file_index, vector.line, vector.column));
        let (line, column) = match (invocation, spelled) {
            | (Some((spelled_in, line, column)), _) | (None, Some((spelled_in, line, column)))
                if spelled_in == file =>
                (line, column),
            | _ => (position.line, 0),
        };
        Some(PragmaOperator {
            file,
            line,
            column,
            spacing: spaced.spacing.output(),
            string: None,
        })
    }

    /// Executes a `#pragma` directive, or the pragma of a `_Pragma` operator,
    /// returning whether its new-line was consumed. Most operands are not
    /// macro-replaced; pack operands are replaced for GCC/Clang compatibility.
    ///
    /// C99: §6.10.6 paragraphs 1-2, p. 159; PDF p. 171. `STDC` pragmas must
    /// name `FP_CONTRACT`, `FENV_ACCESS`, or `CX_LIMITED_RANGE` and an
    /// `on-off-switch`; they are checked but have no effect yet. `#pragma
    /// once`, `#pragma pack`, `#pragma GCC system_header`, `#pragma GCC
    /// warning`/`error` and the diagnostic pragmas are bcc's
    /// implementation-defined pragmas. `#pragma
    /// weak` keeps only the name it makes weak, for the emission model of
    /// semantic analysis, and TCC's `#pragma comment` its bit-field layout
    /// (`comment.rs`). Other pragmas
    /// are ignored (paragraph 1), and one that does not begin with an
    /// identifier draws a warning first. `from` is the physical
    /// invocation's byte offset, including when `_Pragma` supplies tokens
    /// from a synthetic string (C99 §6.10.9p1, p. 161; PDF p. 173), and `at`
    /// the source file being read and the reader's position in it.
    ///
    /// A text of phase 4 ([`Context::phase_four_text`]) writes the pragma
    /// back where it was, spelled as written, unless the preprocessor alone
    /// carries it out ([`pragma_is_consumed`]), as GCC and Clang do; `cl`'s
    /// text writes a pragma `operator`'s back as `__pragma(...)`.
    pub(in crate::translation_phases::preprocessing) fn parse_pragma_directive(
        &mut self,
        from: u32,
        at: Option<(u32, SourcePosition)>,
        operator: Option<PragmaOperator<'tu>>,
    ) -> bool {
        if !self.context.pragma_content {
            let rules = self.context.configuration.compiler_identity().rules();
            self.context.pragma_content = pragma_is_content(rules, self.pragma_names());
        }
        let line = if self.state.as_text {
            self.pragma_line(operator)
        } else {
            None
        };
        let position = self.context.preprocessed_tokens;
        let packs = self.context.pack_pragmas.len();
        let consumed_newline = self.execute_pragma(from, at);
        // TCC writes a pack pragma's operands as it replaced them, so that
        // its text compiles as the source does.
        let line = match line {
            | Some(_)
                if self.context.configuration.compiler_identity() == CompilerIdentity::Tcc
                    && self.context.pack_pragmas.len() > packs =>
                Some(self.replaced_pack_line()),
            | line => line,
        };
        if let Some(text) = line
            && let Some((file, at)) = at
        {
            self.context.text_events.push(match operator {
                | Some(operator) => TextEvent {
                    position,
                    file: operator.file,
                    line: operator.line,
                    kind: TextEventKind::PragmaOperator {
                        text,
                        column: operator.column,
                        spacing: operator.spacing,
                    },
                },
                | None => TextEvent {
                    position,
                    file,
                    line: at.line,
                    kind: TextEventKind::Pragma(text),
                },
            });
        }
        consumed_newline
    }

    /// Carries out the pragma [`Self::parse_pragma_directive`] reads, which
    /// begins `at`.
    fn execute_pragma(&mut self, from: u32, at: Option<(u32, SourcePosition)>) -> bool {
        let mut consumed_newline = false;
        let mut completed_stdc = false;
        'base: loop {
            let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
            else {
                let source_vectors = self.current_location();
                self.context.preprocessor_error(PreprocessorError {
                    error_type: PreprocessorErrorType::UnexpectedEndOfInput(
                        "parsing pragma directive",
                    ),
                    source_vectors,
                });
                break 'base;
            };
            match token.kind {
                | PreprocessorTokenType::Newline => {
                    consumed_newline = true;
                    break 'base;
                },
                | PreprocessorTokenType::Identifier
                | PreprocessorTokenType::UniversalIdentifier => {
                    match self.context.string_cache.at(token.contents) {
                        | "pack" => {
                            self.retain_pack_pragma(token.source_vectors);
                            consumed_newline = true;
                            break 'base;
                        },
                        | "scalar_storage_order"
                            if self.context.configuration.compiler_identity()
                                == CompilerIdentity::Gcc =>
                        {
                            consumed_newline = self.pragma_storage_order(token);
                            break 'base;
                        },
                        | "comment"
                            if self.context.configuration.compiler_identity()
                                == CompilerIdentity::Tcc =>
                        {
                            self.pragma_comment(token);
                            consumed_newline = true;
                            break 'base;
                        },
                        | "ms_struct"
                            if matches!(
                                self.context.configuration.compiler_identity(),
                                CompilerIdentity::Clang | CompilerIdentity::ClangCl
                            ) =>
                        {
                            self.pragma_ms_struct(token);
                            consumed_newline = true;
                            break 'base;
                        },
                        | "once" => {
                            // `cl` accepts the pragma in any file without a
                            // word, as compiling its own `/P` text needs.
                            if !self.current_is_header()
                                && self.context.configuration.compiler_identity()
                                    != CompilerIdentity::Msvc
                            {
                                self.context.preprocessor_error(PreprocessorError {
                                    error_type:     PreprocessorErrorType::PragmaOnceInNonHeader,
                                    source_vectors: token.source_vectors,
                                });
                            }
                            let identity = self
                                .context
                                .file_identity(self.physical_source_file_index());
                            if self.state.once_set.insert(identity) {
                                self.state
                                    .once_files
                                    .push(self.physical_source_file_index());
                            }
                            match Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
                                | Some(token) if token.kind == PreprocessorTokenType::Newline => {
                                    consumed_newline = true;
                                    break 'base;
                                },
                                | Some(extra) => {
                                    self.context.preprocessor_error(PreprocessorError {
                                        error_type:
                                            PreprocessorErrorType::ExtraTokensAfterPragmaOnce(
                                                extra.kind,
                                            ),
                                        source_vectors: extra.source_vectors,
                                    });
                                    break 'base;
                                },
                                | None => {
                                    let source_vectors = self.current_location();
                                    self.context.preprocessor_error(PreprocessorError {
                                        error_type: PreprocessorErrorType::UnexpectedEndOfInput(
                                            "parsing pragma directive",
                                        ),
                                        source_vectors,
                                    });
                                    break 'base;
                                },
                            }
                        },
                        | "weak" => {
                            self.weak_pragma(token.source_vectors);
                            consumed_newline = true;
                            break 'base;
                        },
                        | kind @ ("push_macro" | "pop_macro") => {
                            if !self.pragma_macro_stack(kind == "push_macro") {
                                let line_state = (self.last_was_newline, self.current_is_newline);
                                self.skip_until_newline();
                                (self.last_was_newline, self.current_is_newline) = line_state;
                            }
                            consumed_newline = true;
                            break 'base;
                        },
                        | "warning"
                            if self.context.configuration.compiler_identity().rules()
                                == RuleSet::Clang
                                && self
                                    .context
                                    .configuration
                                    .accepts(crate::configuration::Feature::MsPragma)
                                || self.context.configuration.compiler_identity()
                                    == CompilerIdentity::Msvc =>
                        {
                            self.pragma_warning(at);
                            consumed_newline = true;
                            break 'base;
                        },
                        | "clang"
                            if self.pragma_names()[0] == Some("diagnostic")
                                && self.context.configuration.compiler_identity()
                                    != CompilerIdentity::Gcc =>
                        {
                            self.pragma_diagnostic_namespace(token);
                            consumed_newline = true;
                            break 'base;
                        },
                        | "clang"
                            if self.pragma_names()[0] == Some("attribute")
                                && self.context.configuration.compiler_identity().rules()
                                    == RuleSet::Clang
                                && !self.context.configuration.target().is_wasm() =>
                        {
                            self.pragma_clang_attribute(token);
                            consumed_newline = true;
                            break 'base;
                        },
                        | "clang"
                            if self.pragma_names()[0] == Some("fp")
                                && self.context.configuration.compiler_identity().rules()
                                    == RuleSet::Clang =>
                        {
                            self.pragma_clang_fp();
                            consumed_newline = true;
                            break 'base;
                        },
                        | "clang" => {
                            // Only Clang knows these: an unknown pragma is
                            // ignored, whatever macro it names.
                            // C99: §6.10.6p1, p. 159; PDF p. 171.
                            let clang = self.context.configuration.compiler_identity().rules()
                                == RuleSet::Clang;
                            if !clang {
                                let second = self.pragma_names()[0]
                                    .map(|name| self.context.diagnostic_text(name));
                                self.gcc_ignored_pragma(token, second);
                            }
                            if !clang || !self.pragma_deprecated_macro() {
                                let line_state = (self.last_was_newline, self.current_is_newline);
                                self.skip_until_newline();
                                (self.last_was_newline, self.current_is_newline) = line_state;
                            }
                            consumed_newline = true;
                            break 'base;
                        },
                        | "GCC" => {
                            let Some(operand) =
                                Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
                            else {
                                break 'base;
                            };
                            if operand.kind == PreprocessorTokenType::Newline {
                                consumed_newline = true;
                                break 'base;
                            }
                            if operand.kind.is_identifier() {
                                match self.context.string_cache.at(operand.contents) {
                                    | "system_header" => {
                                        self.pragma_system_header(operand.source_vectors, from);
                                    },
                                    | kind @ ("warning" | "error") => {
                                        self.pragma_gcc_message(operand, kind == "error");
                                        consumed_newline = true;
                                        break 'base;
                                    },
                                    | "diagnostic" => {
                                        self.pragma_diagnostic(token.source_vectors);
                                        consumed_newline = true;
                                        break 'base;
                                    },
                                    | "optimize"
                                        if self.context.configuration.compiler_identity()
                                            == CompilerIdentity::Gcc =>
                                    {
                                        self.pragma_gcc_optimize(token);
                                        consumed_newline = true;
                                        break 'base;
                                    },
                                    | "target" | "push_options" | "pop_options"
                                    | "reset_options"
                                        if self.context.configuration.compiler_identity()
                                            == CompilerIdentity::Gcc
                                            && !self.context.configuration.target().is_wasm() =>
                                    {
                                        self.pragma_gcc_options(operand);
                                        consumed_newline = true;
                                        break 'base;
                                    },
                                    // Clang knows fewer of the namespace
                                    // (`PragmaNamespace` "GCC" in its
                                    // `Preprocessor::RegisterBuiltinPragmas`
                                    // and its parser's handlers): it
                                    // ignores `target`, `push_options` and
                                    // their kin with `-Wunknown-pragmas`.
                                    | name if matches!(
                                        self.context.configuration.compiler_identity(),
                                        CompilerIdentity::Clang | CompilerIdentity::ClangCl
                                    ) && !clang_knows_gcc_pragma(name) =>
                                        if self
                                            .context
                                            .group_severity(
                                                DiagnosticGroup::UnknownPragmas,
                                                operand.source_vectors,
                                            )
                                            .is_some()
                                        {
                                            self.context.preprocessor_error(PreprocessorError {
                                                error_type:
                                                    PreprocessorErrorType::UnknownPragmaDirective,
                                                source_vectors: operand.source_vectors,
                                            });
                                        },
                                    | known if gcc_knows_gcc_pragma(known) => {},
                                    | other => {
                                        let other = self.context.diagnostic_text(other);
                                        self.gcc_ignored_pragma(token, Some(other));
                                    },
                                }
                            }
                            // Other GCC pragmas, and any operands, are ignored.
                            let line_state = (self.last_was_newline, self.current_is_newline);
                            self.skip_until_newline();
                            (self.last_was_newline, self.current_is_newline) = line_state;
                            consumed_newline = true;
                            break 'base;
                        },
                        // GCC knows one `STDC` pragma, and ignores the rest.
                        | "STDC"
                            if self.context.configuration.compiler_identity()
                                == CompilerIdentity::Gcc
                                && self.pragma_names()[0] != Some("FLOAT_CONST_DECIMAL64") =>
                        {
                            // GCC ignores `FENV_ACCESS` and warns; the program
                            // that asks for the flags still gets code that
                            // keeps them.
                            let fenv = match self.pragma_names() {
                                | [Some("FENV_ACCESS"), Some("ON")] => Some(true),
                                | [Some("FENV_ACCESS"), Some("OFF" | "DEFAULT")] => Some(false),
                                | _ => None,
                            };
                            if let Some(on) = fenv {
                                self.retain_fenv_pragma(
                                    FenvPragmaKind::Access(on),
                                    token.source_vectors,
                                );
                            }
                            let second = self.pragma_names()[0]
                                .map(|name| self.context.diagnostic_text(name));
                            self.gcc_ignored_pragma(token, second);
                            let line_state = (self.last_was_newline, self.current_is_newline);
                            self.skip_until_newline();
                            (self.last_was_newline, self.current_is_newline) = line_state;
                            consumed_newline = true;
                            break 'base;
                        },
                        | "STDC" => {
                            let fenv_access;
                            let fp_contract;
                            let fenv_source;
                            match Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
                                | Some(token) if token.kind == PreprocessorTokenType::Newline => {
                                    consumed_newline = true;
                                    self.context.preprocessor_error(PreprocessorError {
                                                error_type:     PreprocessorErrorType::STDCPragmaDirectiveWithoutArgument,
                                                source_vectors: token.source_vectors,
                                            },
                                        );
                                    break 'base;
                                },
                                | Some(token) => {
                                    let s = self.context.string_cache.at(token.contents);
                                    fenv_access = token.kind.is_identifier() && s == "FENV_ACCESS";
                                    fp_contract = token.kind.is_identifier() && s == "FP_CONTRACT";
                                    fenv_source = token.source_vectors;
                                    if token.kind.is_identifier()
                                        && s == "FENV_ROUND"
                                        && self.context.configuration.compiler_identity().rules()
                                            == RuleSet::Clang
                                    {
                                        self.pragma_fenv_round(token.source_vectors);
                                        consumed_newline = true;
                                        break 'base;
                                    }
                                    if !token.kind.is_identifier()
                                        || !matches!(
                                            s,
                                            "FP_CONTRACT" | "FENV_ACCESS" | "CX_LIMITED_RANGE"
                                        )
                                    {
                                        if self
                                            .context
                                            .group_severity(
                                                DiagnosticGroup::UnknownStdcPragma,
                                                token.source_vectors,
                                            )
                                            .is_some()
                                        {
                                            self.context.preprocessor_error(PreprocessorError {
                                                error_type:
                                                    PreprocessorErrorType::UnknownPragmaSTDCArgument(
                                                        self.context.diagnostic_text(s),
                                                    ),
                                                source_vectors: token.source_vectors,
                                            });
                                        }
                                        break 'base;
                                    }
                                },
                                | None => {
                                    let source_vectors = self.current_location();
                                    self.context.preprocessor_error(PreprocessorError {
                                        error_type: PreprocessorErrorType::UnexpectedEndOfInput(
                                            "parsing pragma directive",
                                        ),
                                        source_vectors,
                                    });
                                    break 'base;
                                },
                            }

                            match Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
                                | Some(token) if token.kind == PreprocessorTokenType::Newline => {
                                    consumed_newline = true;
                                    self.context.preprocessor_error(PreprocessorError {
                                                error_type:     PreprocessorErrorType::STDCPragmaDirectiveWithoutOnOffSwitch,
                                                source_vectors: token.source_vectors,
                                            },
                                        );
                                    break 'base;
                                },
                                | Some(token) => {
                                    let s = self.context.string_cache.at(token.contents);
                                    if !token.kind.is_identifier()
                                        || !matches!(s, "ON" | "OFF" | "DEFAULT")
                                    {
                                        self.context.preprocessor_error(PreprocessorError {
                                                    error_type:     PreprocessorErrorType::MissingOnOffSwitchInSTDCPragma(self.context.diagnostic_text(s)),
                                                    source_vectors: token.source_vectors,
                                                },
                                            );
                                        break 'base;
                                    }
                                    // `-ffp-contract=fast-honor-pragmas`
                                    // gives up contraction for a unit with
                                    // one (`fast_math_flags`).
                                    if fp_contract && s != "DEFAULT" {
                                        self.context.fp_pragmas.stdc_contract = true;
                                    }
                                    if fenv_access {
                                        self.retain_fenv_pragma(
                                            FenvPragmaKind::Access(s == "ON"),
                                            fenv_source,
                                        );
                                    }
                                },
                                | None => {
                                    let source_vectors = self.current_location();
                                    self.context.preprocessor_error(PreprocessorError {
                                        error_type: PreprocessorErrorType::UnexpectedEndOfInput(
                                            "parsing pragma directive",
                                        ),
                                        source_vectors,
                                    });
                                    break 'base;
                                },
                            }
                            completed_stdc = true;
                        },
                        | name => {
                            if !completed_stdc && !gcc_knows_pragma(name) {
                                let second = self.pragma_names()[0]
                                    .map(|name| self.context.diagnostic_text(name));
                                self.gcc_ignored_pragma(token, second);
                            }
                            if !completed_stdc {
                                // An unknown pragma is ignored as a whole.
                                // Preserve the caller's line state for _Pragma,
                                // whose payload uses a temporary tokenizer.
                                let line_state = (self.last_was_newline, self.current_is_newline);
                                self.skip_until_newline();
                                (self.last_was_newline, self.current_is_newline) = line_state;
                                consumed_newline = true;
                            }
                            break 'base;
                        },
                    }
                },
                | _ => {
                    if self
                        .context
                        .group_severity(DiagnosticGroup::UnknownPragmas, token.source_vectors)
                        .is_some()
                    {
                        self.context.preprocessor_error(PreprocessorError {
                            error_type:     PreprocessorErrorType::UnknownPragmaDirective,
                            source_vectors: token.source_vectors,
                        });
                    }
                    break 'base;
                },
            }
        }
        consumed_newline
    }

    /// GCC's `-Wunknown-pragmas`, under GCC's identity, for the pragma whose
    /// first token is `first`: GCC names its first two names, or one and a
    /// space. A `_Pragma` operator's is reported where the operator was
    /// invoked, and withheld where that is in a system header.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171; §6.10.9p1, p. 161;
    /// PDF p. 173.
    fn gcc_ignored_pragma(&mut self, first: PreprocessorToken, second: Option<&str>) {
        let site = match &self.state.pragma_operator {
            | Some(invocation) => self
                .context
                .push_source_vectors(std::slice::from_ref(invocation)),
            | None => first.source_vectors,
        };
        if self.context.configuration.compiler_identity() != CompilerIdentity::Gcc
            || self
                .context
                .group_severity(DiagnosticGroup::UnknownPragmas, site)
                .is_none()
        {
            return;
        }
        let mut text = ArenaString::new_in(self.scratch);
        text.push_str(self.context.string_cache.at(first.contents));
        text.push(' ');
        text.push_str(second.unwrap_or(""));
        let text = self.context.diagnostic_text(&text);
        self.context.preprocessor_error(PreprocessorError {
            error_type:     PreprocessorErrorType::IgnoredPragma(text),
            source_vectors: site,
        });
    }

    /// The pragma's first two tokens, when identifiers, looked at and not
    /// read.
    fn pragma_names(&self) -> [Option<&str>; 2] {
        let mut names = [None; 2];
        let mut count = 0;
        for (kind, contents) in self.tokenizer.spellings() {
            match kind {
                | PreprocessorTokenType::Newline => break,
                | PreprocessorTokenType::Whitespace => {},
                | _ => {
                    let Some(name) = names.get_mut(count) else {
                        break;
                    };
                    *name = kind.is_identifier().then(|| {
                        self.context
                            .string_cache
                            .at(contents)
                            .trim_end_matches('\0')
                    });
                    count += 1;
                },
            }
        }
        names
    }

    /// The line of the pragma about to be read, as a text of phase 4 writes
    /// it: `#pragma` and its tokens as spelled, each run of white space as
    /// one space, in the translation-unit arena; `None` for a pragma that
    /// [`pragma_is_consumed`]. Its tokens are looked at, not read, so
    /// nothing is reported twice. `cl` writes an `operator`'s pragma as
    /// `__pragma(` and `_Pragma`'s destringized literal as written, or
    /// `__pragma`'s tokens with the white space after the last, and `)`.
    fn pragma_line(&self, operator: Option<PragmaOperator<'tu>>) -> Option<&'tu str> {
        let mut text = ArenaString::new_in(self.context.tu_arena());
        let string = operator.and_then(|operator| operator.string);
        text.push_str(if operator.is_some() {
            "__pragma("
        } else {
            "#pragma"
        });
        let mut names = [None; 2];
        let mut count = 0;
        let mut space = true;
        for (kind, contents) in self.tokenizer.spellings() {
            match kind {
                | PreprocessorTokenType::Newline => break,
                | PreprocessorTokenType::Whitespace => space = true,
                | _ => {
                    let spelling = self
                        .context
                        .string_cache
                        .at(contents)
                        .trim_end_matches('\0');
                    let separated = if operator.is_some() {
                        space && count > 0
                    } else {
                        space || count == 0
                    };
                    if separated && string.is_none() {
                        text.push(' ');
                    }
                    space = false;
                    if let Some(name) = names.get_mut(count) {
                        *name = kind.is_identifier().then_some(spelling);
                    }
                    count += 1;
                    if string.is_none() {
                        text.push_str(spelling);
                    }
                },
            }
        }
        let identity = self.context.configuration.compiler_identity();
        if pragma_is_consumed(identity, names) {
            return None;
        }
        if operator.is_some() {
            match string {
                | Some(string) => text.push_str(string),
                | None if space && count > 0 => text.push(' '),
                | None => {},
            }
            text.push(')');
        } else if count == 0 && identity.rules() == RuleSet::Gcc {
            // GCC writes the space after `#pragma` even before nothing.
            text.push(' ');
        }
        Some(text.into_str())
    }

    /// The last pack pragma's line with its operands as they were replaced,
    /// as TCC's `-E` writes it: `#pragma pack(push, 2)` for `#define N 2`
    /// and `#pragma pack(push, N)`.
    fn replaced_pack_line(&self) -> &'tu str {
        let mut text = ArenaString::new_in(self.context.tu_arena());
        text.push_str("#pragma pack");
        if let Some(pack) = self.context.pack_pragmas.last() {
            for operand in pack.operands {
                let spelling = self.context.string_cache.at(operand.spelling);
                text.push_str(spelling.trim_end_matches('\0'));
                if spelling == "," {
                    text.push(' ');
                }
            }
        }
        text.into_str()
    }

    /// `#pragma weak NAME` makes `NAME` weak, and `#pragma weak NAME =
    /// TARGET` makes `NAME` a weak alias of `TARGET`: semantic analysis keeps
    /// the names and where they appear, which decides their symbols and
    /// keeps Clang's evaluator from folding them. Clang macro-replaces the
    /// operands, as for `pack`; GCC does not (with `#define N m`, GCC 13's
    /// `#pragma weak N` leaves `m` strong and Clang 23's makes it weak, and
    /// the same holds for both operands of the alias form). A pragma without
    /// an identifier where one belongs is ignored with each compiler's
    /// warning; tokens after the operands make Clang ignore it too, while
    /// GCC warns and carries it out.
    /// Clang: `PragmaWeakHandler` in `clang/lib/Parse/ParsePragma.cpp`; GCC:
    /// `handle_pragma_weak` in `gcc/c-family/c-pragma.cc`.
    /// GNU extension: GCC manual, "Weak Pragmas".
    fn weak_pragma(&mut self, source: SourceVectors) {
        let mut operands = crate::util::bump::ArenaVec::new_in(self.scratch);
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let end = if gcc {
            let mut end = None;
            while let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
            {
                if token.kind == PreprocessorTokenType::Newline {
                    end = Some(token.source_vectors);
                    break;
                }
                operands.push(token);
            }
            end
        } else {
            self.expand_pragma_line(source, |_, token| {
                if token.kind != PreprocessorTokenType::Whitespace {
                    operands.push(token);
                }
            })
            .0
        };
        let identifier = |index: usize| {
            operands
                .get(index)
                .copied()
                .filter(|token: &PreprocessorToken| token.kind.is_identifier())
        };
        let equals = operands
            .get(1)
            .is_some_and(|next| self.context.string_cache.at(next.contents) == "=");
        let (name, target, rest) = match (identifier(0), equals, identifier(2)) {
            | (Some(name), false, _) => (name, None, 1),
            | (Some(name), true, Some(target)) => (name, Some(target), 3),
            | (name, ..) => {
                // GCC reports at `weak`, Clang at what it found instead.
                let at = if gcc {
                    source
                } else {
                    let missing = if name.is_some() { 2 } else { 0 };
                    operands
                        .get(missing)
                        .map_or(end.unwrap_or(source), |token| token.source_vectors)
                };
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::WeakPragma {
                        gcc,
                        extra_tokens: false,
                    },
                    source_vectors: at,
                });
                return;
            },
        };
        if let Some(extra) = operands.get(rest) {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::WeakPragma {
                    gcc,
                    extra_tokens: true,
                },
                source_vectors: if gcc { source } else { extra.source_vectors },
            });
            if !gcc {
                return;
            }
        }
        let id = name.identifier_id(self.context);
        let position = self.context.preprocessed_tokens;
        let name_source = self.context.retain_token_source(name.source_vectors);
        let Some(target) = target else {
            self.context.weak_pragmas.push((position, id, name_source));
            return;
        };
        let target_id = target.identifier_id(self.context);
        self.context
            .weak_alias_pragmas
            .push(crate::translation_phases::context::WeakAliasPragma {
                position,
                name: id,
                target: target_id,
                source: name_source,
            });
    }

    /// Pass a pack pragma's tokens and output boundary to phase 7 for
    /// interpretation. Clang macro-replaces the operands, unlike ordinary
    /// pragmas, and so do TCC and `cl` as clang-cl models it; GCC alone
    /// does not, so with `#define N 2`, `#pragma pack(N)` is an unknown
    /// action it ignores. A compiler's own identity decides this, not the
    /// rule set it shares. Either way `-E` writes the operands as spelled,
    /// so only GCC's rule compiles its own `-E` text the same.
    /// C99: §6.10.6p1 and footnote 152, p. 159; PDF p. 171 permit this choice.
    /// Clang: <https://clang.llvm.org/doxygen/ParsePragma_8cpp_source.html>.
    fn retain_pack_pragma(&mut self, source: SourceVectors) {
        use crate::translation_phases::pragma_pack::{
            PackPragma,
            PackToken,
        };
        let arena = self.context.tu_arena();
        let mut operands = crate::util::bump::ArenaVec::new_in(arena);
        let operand = |token: PreprocessorToken| PackToken {
            spelling:   token.contents,
            identifier: token.kind.is_identifier(),
        };
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            while let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context)
                && token.kind != PreprocessorTokenType::Newline
            {
                operands.push(operand(token));
            }
        } else {
            _ = self.expand_pragma_line(source, |_, token| operands.push(operand(token)));
        }
        let source = self.context.retain_preprocessor_range(source);
        self.context.pack_pragmas.push(PackPragma {
            position: self.context.preprocessed_tokens,
            operands: operands.leak(),
            source,
        });
    }

    /// Keeps a `#pragma STDC FENV_ACCESS` or `FENV_ROUND` with its
    /// output-token ordinal for the parser to place and semantic analysis
    /// and lowering to apply (`pragma_fenv.rs`). GCC ignores
    /// `FENV_ACCESS` and warns; bcc still keeps the flags and the rounding
    /// mode where the program asks for them, under every identity.
    /// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199.
    fn retain_fenv_pragma(&mut self, kind: FenvPragmaKind, source: SourceVectors) {
        use crate::translation_phases::pragma_fenv::{
            FenvPlacement,
            FenvPragma,
        };
        match kind {
            | FenvPragmaKind::Access(on) => self.context.fenv_access |= on,
            | FenvPragmaKind::Round(direction) => {
                self.context.fenv_round |= direction.constant().is_some();
                self.context.fenv_round_directed |= direction.directed().is_some();
            },
        }
        let source = self.context.retain_preprocessor_range(source);
        self.context.fenv_pragmas.push(FenvPragma {
            position: self.context.preprocessed_tokens,
            kind,
            source,
            placement: FenvPlacement::FileScope,
        });
    }

    /// `#pragma STDC FENV_ROUND direction` under Clang's rules, whose name
    /// is at `name`. As Clang 23 does, the direction is macro-replaced (so
    /// glibc's `<fenv.h>`, which defines `FE_UPWARD` as `0x800`, makes the
    /// pragma one Clang ignores), and every pragma it takes is reported as
    /// not supported; bcc then keeps it and computes in its mode, which
    /// Clang's code does only where LLVM folds (`middle-end.md`, "Constant
    /// rounding modes"). `FE_TONEARESTFROMZERO`, which Clang takes, is
    /// refused: no target bcc compiles for can round in it.
    /// C23 (N3220): §7.6.2 paragraphs 1-3, p. 213; PDF p. 226.
    /// Clang: `clang/lib/Parse/ParsePragma.cpp`, `PragmaFEnvRoundHandler`.
    fn pragma_fenv_round(&mut self, name: SourceVectors) {
        use crate::translation_phases::{
            pragma_fenv::RoundingDirection,
            preprocessing::FenvRoundProblem as P,
        };
        let mut tokens = crate::util::bump::ArenaVec::new_in(self.scratch);
        let (end, written) = self.expand_pragma_line(name, |_, token| tokens.push(token));
        let end = end.unwrap_or_else(|| tokens.last().map_or(name, |token| token.source_vectors));
        // Clang reports a replaced direction where the macro was used.
        let written = written.unwrap_or(end);
        let report = |this: &mut Self, problem, source_vectors| {
            let error_type = PreprocessorErrorType::FenvRound(problem);
            this.context.preprocessor_error(PreprocessorError {
                error_type,
                source_vectors,
            });
        };
        let Some(&direction) = tokens.first().filter(|token| token.kind.is_identifier()) else {
            let at = if tokens.is_empty() { end } else { written };
            report(self, P::ExpectedIdentifier, at);
            return;
        };
        let spelling = self
            .context
            .string_cache
            .at(direction.contents)
            .trim_end_matches('\0');
        let named = RoundingDirection::named(spelling);
        let ties_away = spelling == crate::translation_phases::pragma_fenv::TIES_AWAY;
        if named.is_none() && !ties_away {
            report(self, P::InvalidMode, written);
            return;
        }
        if let Some(extra) = tokens.get(1) {
            report(self, P::ExtraTokens, extra.source_vectors);
            return;
        }
        report(self, P::NotSupported, end);
        match named {
            | Some(direction) => self.retain_fenv_pragma(FenvPragmaKind::Round(direction), end),
            | None => report(self, P::TiesAway, written),
        }
    }

    /// GCC's `#pragma scalar_storage_order`, kept for semantic analysis
    /// with its output-token ordinal. As in GCC, the operand is not
    /// macro-replaced and only its first identifier counts: `big` and
    /// `little`, written as `big-endian` and `little-endian`, or `default`.
    /// Anything else is ignored with GCC's warning. Returns whether the
    /// new-line was consumed. C99: §6.10.6p1, p. 159; PDF p. 171.
    /// GCC: <https://gcc.gnu.org/onlinedocs/gcc/Scalar-Storage-Order-Pragmas.html>.
    fn pragma_storage_order(&mut self, pragma: PreprocessorToken) -> bool {
        use crate::translation_phases::pragma_storage_order::{
            StorageOrder,
            StorageOrderPragma,
        };
        let Some(operand) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) else {
            return false;
        };
        let order = if operand.kind.is_identifier() {
            match self.context.string_cache.at(operand.contents) {
                | "default" => Ok(StorageOrder::Default),
                | "big" => Ok(StorageOrder::BigEndian),
                | "little" => Ok(StorageOrder::LittleEndian),
                | _ => Err(false),
            }
        } else {
            Err(true)
        };
        match order {
            | Ok(order) => {
                self.context.storage_order_pragmas.push(StorageOrderPragma {
                    position: self.context.preprocessed_tokens,
                    order,
                });
            },
            | Err(missing) => self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::StorageOrderPragmaOperand { missing },
                source_vectors: pragma.source_vectors,
            }),
        }
        if operand.kind != PreprocessorTokenType::Newline {
            let line_state = (self.last_was_newline, self.current_is_newline);
            self.skip_until_newline();
            (self.last_was_newline, self.current_is_newline) = line_state;
        }
        true
    }

    /// `#pragma GCC warning` and `#pragma GCC error` report their operand,
    /// one or more ordinary string literals after macro replacement,
    /// optionally parenthesized, as a warning or an error at the pragma's
    /// kind, as GCC and Clang do. Any other operand is an error, as in Clang.
    /// C99: implementation-defined pragma behavior, §6.10.6p1, p. 159; PDF
    /// p. 171; string literal concatenation, §6.4.5p4, p. 62; PDF p. 74.
    /// GCC: <https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html>.
    fn pragma_gcc_message(&mut self, kind: PreprocessorToken, error: bool) {
        let mut tokens = crate::util::bump::ArenaVec::new_in(self.scratch);
        _ = self.expand_pragma_line(kind.source_vectors, |_, token| tokens.push(token));
        let mut rest = tokens.as_slice();
        let parenthesized = rest
            .first()
            .is_some_and(|token| token.kind == PreprocessorTokenType::OpeningParenthesis);
        if parenthesized {
            rest = &rest[1..];
        }
        let count = rest
            .iter()
            .take_while(|token| self.is_deprecation_message_literal(**token))
            .count();
        let (literals, mut rest) = rest.split_at(count);
        let mut closed = !parenthesized;
        if parenthesized
            && rest
                .first()
                .is_some_and(|token| token.kind == PreprocessorTokenType::ClosingParenthesis)
        {
            rest = &rest[1..];
            closed = true;
        }
        if literals.is_empty() || !rest.is_empty() || !closed {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::LanguageConstraint(if error {
                    "`#pragma GCC error` requires a string literal"
                } else {
                    "`#pragma GCC warning` requires a string literal"
                }),
                source_vectors: kind.source_vectors,
            });
            return;
        }
        let mut text = ArenaString::new_in(self.scratch);
        for &literal in literals {
            self.append_deprecation_message(literal, &mut text);
        }
        let message = self.context.diagnostic_text(&text);
        self.context.preprocessor_error(PreprocessorError {
            error_type:     PreprocessorErrorType::PragmaMessage { error, message },
            source_vectors: kind.source_vectors,
        });
    }

    /// Macro-replaces the rest of a pragma line and passes each resulting
    /// token to `each`, as GCC and Clang do for the pragmas whose operands
    /// they replace. Returns where the line ends, its new-line, if it has
    /// one, and where its first token was written, before replacement.
    /// C99: §6.10.6p1 and footnote 152, p. 159; PDF p. 171 permit this choice.
    fn expand_pragma_line(
        &mut self,
        source: SourceVectors,
        mut each: impl FnMut(&mut Self, PreprocessorToken),
    ) -> (Option<SourceVectors>, Option<SourceVectors>) {
        let mut raw = crate::util::bump::ArenaVec::new_in(self.scratch);
        let line_state = (self.last_was_newline, self.current_is_newline);
        let mut end = None;
        while let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
            if token.kind == PreprocessorTokenType::Newline {
                end = Some(token.source_vectors);
                break;
            }
            raw.push(token);
        }
        let first = raw
            .first()
            .map(|token: &PreprocessorToken| token.source_vectors);
        // A pragma operator temporarily replaces the tokenizer while its
        // caller's macro frames remain active. Expand only the captured line:
        // its parentheses/newline must never end or resume those frames.
        let location = self.context.first_source_vector_or_default(source);
        let tokenizer = crate::translation_phases::preprocessor_tokenizer::TokenSource::replay(
            self.context,
            self.scratch,
            &[&raw],
            location,
        );
        let hash_hash_stack = std::mem::replace(
            &mut self.hash_hash_stack,
            crate::util::bump::ArenaVec::new_in(self.scratch),
        );
        let generate_placeholders = self.generate_placeholders;
        self.push_tokenizer_frame(super::super::runtime::TokenizerFrame {
            frame_type: super::super::runtime::TokenizerFrameType::Rescan {
                argument:      None,
                end:
                    crate::translation_phases::preprocessor_tokenizer::TokenSpacing::NONE,
                substitutions: None,
            },
            tokenizer,
        });
        let depth = self.tokenizer_stack.len();
        let operand_fence = std::mem::replace(&mut self.operand_fence, 0);
        let expansion_fence = std::mem::replace(&mut self.expansion_fence, depth);
        let verbatim_fence = std::mem::replace(&mut self.verbatim_fence, 0);
        while let Some(token) = self.next_preprocessor_token::<true>() {
            each(self, token);
        }
        self.operand_fence = operand_fence;
        self.expansion_fence = expansion_fence;
        self.verbatim_fence = verbatim_fence;
        self.generate_placeholders = generate_placeholders;
        self.hash_hash_stack = hash_hash_stack;
        (self.last_was_newline, self.current_is_newline) = line_state;
        (end, first)
    }

    /// The source text a `_Pragma` string literal stands for (C99 §6.10.9p1),
    /// with a final newline, in the translation-unit arena, where diagnostics
    /// can still quote it.
    ///
    /// C99: §6.10.9 paragraph 1, p. 161; PDF p. 173: destringizing drops an
    /// `L` prefix and the quotes, and turns `\"` into `"` and `\\` into `\`.
    pub(in crate::translation_phases::preprocessing) fn prepare_pragma_operator_string<'c>(
        context: &Context<'c>,
        string: StringCacheId,
    ) -> &'c str {
        let string = context.string_cache.at(string);
        // Nothing else is allocated in the arena while the text is written.
        let mut text = context.tu_arena().tail_vec::<u8>();
        // A quote is written only once another character follows it, so the
        // literal's closing quote is never written.
        let mut quote_pending = false;
        let mut write = |c: char| {
            if std::mem::take(&mut quote_pending) {
                text.push(b'"');
            }
            if c == '"' {
                quote_pending = true;
            } else {
                for &byte in c.encode_utf8(&mut [0; 4]).as_bytes() {
                    text.push(byte);
                }
            }
        };
        // Skip the leading quote.
        let mut index = 1;
        if string.char_at(0) == Some('L') {
            index += 1;
        }
        while let Some(c) = string.char_at(index) {
            match c {
                | '\\' => match string.char_at(index + 1) {
                    | Some('"') => {
                        write('"');
                        index += 2;
                    },
                    | Some('\\') => {
                        write('\\');
                        index += 2;
                    },
                    | _ => {
                        // Only escaped quotes and backslashes are removed by
                        // C99 §6.10.9p1. Preserve other escapes and progress.
                        write('\\');
                        index += 1;
                    },
                },
                | _ => {
                    write(c);
                    index += c.len_utf8();
                },
            }
        }
        // A final pending quote is the trailing quote, which is dropped.
        text.push(b'\n');
        let text = text.into_slice();
        // SAFETY: only complete UTF-8 encodings of characters were written.
        unsafe { std::str::from_utf8_unchecked(text) }
    }

    /// `#pragma GCC system_header`: the rest of the current header is a
    /// system header, as in GCC and Clang. The primary source file never is.
    /// C99: an implementation-defined pragma, §6.10.6 paragraph 1, p. 159;
    /// PDF p. 171.
    fn pragma_system_header(&mut self, source_vectors: SourceVectors, from: u32) {
        if !self.current_is_header() {
            self.context.preprocessor_error(PreprocessorError {
                error_type: PreprocessorErrorType::SystemHeaderPragmaInMainFile,
                source_vectors,
            });
            return;
        }
        let file = self.physical_source_file_index();
        self.context.mark_system_header(file, from);
    }

    /// Clang's implementation-defined macro deprecation pragma.
    /// C99: §6.10.6p1, p. 159; PDF p. 171.
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#deprecating-macros>
    fn pragma_deprecated_macro(&mut self) -> bool {
        let Some(kind) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) else {
            return false;
        };
        if !kind.kind.is_identifier() || self.context.string_cache.at(kind.contents) != "deprecated"
        {
            return kind.kind == PreprocessorTokenType::Newline;
        }
        if let Err(consumed_newline) = self.deprecated_pragma_token(
            |_, token| token.kind == PreprocessorTokenType::OpeningParenthesis,
            "expected ( in #pragma clang deprecated",
        ) {
            return consumed_newline;
        }
        let name = match self.deprecated_pragma_token(
            |_, token| token.kind.is_identifier(),
            "expected macro name in #pragma clang deprecated",
        ) {
            | Ok(name) => name,
            | Err(consumed_newline) => return consumed_newline,
        };
        let name_id = name.identifier_id(self.context);
        if !self.state.macro_definitions.contains_key(&name_id) {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::LanguageConstraint(
                    self.context.diagnostic_format(format_args!(
                        "no macro named `{}`",
                        self.context.string_cache.at(name.contents),
                    )),
                ),
                source_vectors: name.source_vectors,
            });
            return false;
        }
        let mut closing = match self.deprecated_pragma_token(
            |_, token| {
                matches!(
                    token.kind,
                    PreprocessorTokenType::Comma | PreprocessorTokenType::ClosingParenthesis
                )
            },
            "expected ) in #pragma clang deprecated",
        ) {
            | Ok(token) => token,
            | Err(consumed_newline) => return consumed_newline,
        };
        let mut message = None;
        if closing.kind == PreprocessorTokenType::Comma {
            let mut text = ArenaString::new_in(self.scratch);
            let mut literal = match self.deprecated_pragma_token(
                Self::is_deprecation_message_literal,
                "expected string literal in #pragma clang deprecated",
            ) {
                | Ok(token) => token,
                | Err(consumed_newline) => return consumed_newline,
            };
            loop {
                self.append_deprecation_message(literal, &mut text);
                let next = match self.deprecated_pragma_token(
                    |this, token| {
                        this.is_deprecation_message_literal(token)
                            || token.kind == PreprocessorTokenType::ClosingParenthesis
                    },
                    "expected ) in #pragma clang deprecated",
                ) {
                    | Ok(token) => token,
                    | Err(consumed_newline) => return consumed_newline,
                };
                if next.kind == PreprocessorTokenType::ClosingParenthesis {
                    closing = next;
                    break;
                }
                literal = next;
            }
            message = Some(&*self.state.arena.alloc_str(&text));
        }
        _ = self.state.deprecated_macros.insert(
            name_id,
            MacroDeprecation {
                message,
                location: self
                    .context
                    .first_source_vector(closing.source_vectors)
                    .clone(),
            },
        );
        false
    }

    /// `#pragma push_macro("NAME")` saves the current definition of `NAME`,
    /// or that it has none; `#pragma pop_macro("NAME")` restores the latest
    /// saved state and forgets it. A pop without a matching push is ignored,
    /// and a malformed operand ignores the pragma, as in GCC and Clang.
    /// Returns whether the operand's new-line was consumed; otherwise the
    /// caller skips the rest of the line.
    /// C99: implementation-defined pragma behavior, §6.10.6p1, p. 159; PDF
    /// p. 171. GCC manual, "Push/Pop Macro Pragmas"; Clang and MSVC accept
    /// the same pragmas.
    fn pragma_macro_stack(&mut self, push: bool) -> bool {
        let mut literal = None;
        for expected in [
            PreprocessorTokenType::OpeningParenthesis,
            PreprocessorTokenType::String,
            PreprocessorTokenType::ClosingParenthesis,
        ] {
            match Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
                | Some(token) if token.kind == expected => {
                    if expected == PreprocessorTokenType::String {
                        literal = Some(token);
                    }
                },
                | token =>
                    return token.is_none_or(|token| token.kind == PreprocessorTokenType::Newline),
            }
        }
        let Some(literal) = literal else {
            return false;
        };
        // The literal holds the macro name as written, which must spell one
        // identifier; a macro's identity is its canonical spelling.
        let spelling = self.context.string_cache.at(literal.contents);
        let Some(name) = spelling
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .map(|name| &*self.scratch.alloc_str(name))
            .and_then(|name| ucn::identifier_name(self.context, self.scratch, name))
        else {
            return false;
        };
        if push {
            let saved = self.state.macro_definitions.get(&name).cloned();
            self.state.pushed_macros.push((name, saved));
            return false;
        }
        let Some(index) = self
            .state
            .pushed_macros
            .iter()
            .rposition(|&(pushed, _)| pushed == name)
        else {
            return false;
        };
        self.disown_optimize_macro(name);
        match self.state.pushed_macros.remove(index).1 {
            | Some(definition) => {
                _ = self.state.macro_definitions.insert(name, definition);
            },
            | None => {
                _ = self.state.macro_definitions.remove(&name);
            },
        }
        false
    }

    /// A pragma operand, with recovery that preserves the following line.
    /// C99: implementation-defined pragma grammar, §6.10.6p1, p. 159;
    /// PDF p. 171. Unknown Clang pragmas are still ignored by the caller.
    fn deprecated_pragma_token(
        &mut self,
        accepts: impl Fn(&Self, PreprocessorToken) -> bool,
        message: &'static str,
    ) -> Result<PreprocessorToken, bool> {
        let token = Self::next_ignore_whitespace(&mut self.tokenizer, self.context);
        if let Some(token) = token
            && accepts(self, token)
        {
            return Ok(token);
        }
        let source_vectors =
            token.map_or_else(|| self.current_location(), |token| token.source_vectors);
        self.context.preprocessor_error(PreprocessorError {
            error_type: PreprocessorErrorType::LanguageConstraint(message),
            source_vectors,
        });
        Err(token.is_none_or(|token| token.kind == PreprocessorTokenType::Newline))
    }

    /// Clang permits only ordinary, unexpanded string literals in messages.
    /// C99: §6.4.5p1, p. 62; PDF p. 74, as an implementation-defined
    /// pragma operand (§6.10.6p1, p. 159; PDF p. 171).
    fn is_deprecation_message_literal(&self, token: PreprocessorToken) -> bool {
        token.kind == PreprocessorTokenType::String
            && self
                .context
                .string_cache
                .at(token.contents)
                .starts_with('"')
    }

    /// Decode and concatenate message literals, escaping non-printing bytes
    /// as Clang does so diagnostics never carry a raw NUL. This pragma uses
    /// ordinary phase-5 decoding and phase-6 concatenation rules.
    /// C99: §6.4.5p4, p. 62; PDF p. 74; implementation-defined pragma
    /// behavior §6.10.6p1, p. 159; PDF p. 171.
    fn append_deprecation_message(&mut self, token: PreprocessorToken, text: &mut ArenaString<'_>) {
        let Some(token) = self.map_preprocessor_token(token) else {
            return;
        };
        let TokenType::String(StringTokenType::String(contents)) = token.kind else {
            return;
        };
        let append = |text: &mut ArenaString<'_>, character: char| {
            if character.is_control() && !matches!(character, '\n' | '\r' | '\t') {
                let _ = write!(text, "<U+{:04X}>", u32::from(character));
            } else {
                text.push(character);
            }
        };
        if let Some(decoded) = self.context.literal_text_in(self.scratch, contents, false) {
            for character in decoded.chars() {
                append(text, character);
            }
        } else {
            // Non-UTF-8 execution bytes are still valid message contents.
            for unit in self.context.literal_units(contents) {
                match *unit {
                    | super::LiteralUnit::Character(character) => append(text, character),
                    | super::LiteralUnit::Numeric(value) if value < 128 => {
                        if let Some(character) = char::from_u32(value) {
                            append(text, character);
                        }
                    },
                    | super::LiteralUnit::Numeric(value) => {
                        let _ = write!(text, "<{value:02X}>");
                    },
                }
            }
        }
    }
}

/// Whether the pragma whose first two tokens, when identifiers, are
/// `names` keeps a translation unit that declares nothing from being empty,
/// as each compiler's parser sees it: GCC's sees the pragmas its front end
/// registers (`pack`, `weak`, `message`, `redefine_extname`,
/// `scalar_storage_order` and `GCC diagnostic`, `visibility`,
/// `push_options` and their relatives), Clang's the ones it turns into
/// tokens for its parser (`pack`, `weak`, `align`, `ms_struct`, `options`,
/// `float_control`, `unused`, `redefine_extname`, `GCC visibility`,
/// `clang fp`, `clang attribute` and its four `STDC` pragmas). The
/// preprocessor consumes the rest (`once`, `GCC system_header`, an unknown
/// pragma).
fn pragma_is_content(rules: RuleSet, names: [Option<&str>; 2]) -> bool {
    let gcc = rules == RuleSet::Gcc;
    let [first, second] = names;
    match first {
        | Some("pack" | "weak" | "redefine_extname") => true,
        | Some("message" | "scalar_storage_order") => gcc,
        | Some("align" | "ms_struct" | "options" | "float_control" | "unused") => !gcc,
        | Some("clang") => !gcc && matches!(second, Some("fp" | "attribute")),
        | Some("GCC") =>
            second == Some("visibility")
                || (gcc
                    && matches!(
                        second,
                        Some(
                            "diagnostic"
                                | "push_options"
                                | "pop_options"
                                | "reset_options"
                                | "optimize"
                                | "target"
                                | "ivdep"
                                | "unroll"
                                | "novector"
                        )
                    )),
        | Some("STDC") if gcc => second == Some("FLOAT_CONST_DECIMAL64"),
        | Some("STDC") => matches!(
            second,
            Some("FP_CONTRACT" | "FENV_ACCESS" | "FENV_ROUND" | "CX_LIMITED_RANGE")
        ),
        | _ => false,
    }
}

/// Whether the preprocessor alone carries out the pragma whose first two
/// tokens, when identifiers, are `names`, so that a text of phase 4 does not
/// write it, as each compiler's `-E` leaves it out: `once`, `push_macro`,
/// `pop_macro` and `GCC system_header`, `poison` or `dependency` for both;
/// `GCC warning` and `GCC error` for GCC, which reports them while
/// preprocessing; and for Clang its own preprocessor's `clang` pragmas and
/// MSVC's `region`, `endregion` and `mark`. Every other pragma is for later
/// phases, or for none. `cl` keeps `once`, as `#pragma once` or
/// `__pragma(once)`, where the pragma was.
/// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
fn pragma_is_consumed(identity: CompilerIdentity, names: [Option<&str>; 2]) -> bool {
    let rules = identity.rules();
    match names {
        | [Some("once"), _] => identity != CompilerIdentity::Msvc,
        | [Some("push_macro" | "pop_macro"), _]
        | [Some("GCC"), Some("system_header" | "poison" | "dependency")] => true,
        | [Some("GCC"), Some("warning" | "error")] => rules == RuleSet::Gcc,
        | [
            Some("clang"),
            Some(
                "deprecated" | "poison" | "system_header" | "dependency" | "restrict_expansion"
                | "final" | "module",
            ),
        ]
        | [Some("region" | "endregion" | "mark"), _] => rules == RuleSet::Clang,
        | _ => false,
    }
}

/// Whether GCC knows a pragma whose first name is `name`, so that its
/// `-Wunknown-pragmas` leaves it alone. The `GCC` and `STDC` namespaces have
/// their own checks.
const fn gcc_knows_pragma(name: &str) -> bool {
    matches!(
        name.as_bytes(),
        b"once"
            | b"weak"
            | b"pack"
            | b"redefine_extname"
            | b"message"
            | b"scalar_storage_order"
            | b"push_macro"
            | b"pop_macro"
            | b"region"
            | b"endregion"
            | b"GCC"
            | b"STDC"
            | b"clang"
    )
}

/// Whether Clang knows `#pragma GCC name`.
const fn clang_knows_gcc_pragma(name: &str) -> bool {
    matches!(
        name.as_bytes(),
        b"visibility"
            | b"diagnostic"
            | b"unroll"
            | b"poison"
            | b"system_header"
            | b"warning"
            | b"error"
            | b"dependency"
    )
}

/// Whether GCC knows `#pragma GCC name`.
const fn gcc_knows_gcc_pragma(name: &str) -> bool {
    matches!(
        name.as_bytes(),
        b"visibility"
            | b"diagnostic"
            | b"push_options"
            | b"pop_options"
            | b"reset_options"
            | b"optimize"
            | b"target"
            | b"ivdep"
            | b"unroll"
            | b"novector"
            | b"poison"
            | b"system_header"
            | b"pch_preprocess"
            | b"warning"
            | b"error"
            | b"dependency"
    )
}
