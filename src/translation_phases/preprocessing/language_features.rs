//! Later-standard and dialect preprocessing operations, translation phase 4.
//!
//! C99: §5.1.1.2p1 item 4, p. 10; PDF p. 22; extensions under §4p6,
//! p. 7; PDF p. 19. C23: conditional queries §6.10.2, pp. 166-169;
//! PDF pp. 179-182; resource inclusion §6.10.4, pp. 171-176;
//! PDF pp. 184-189. Resource elements are 8-bit unsigned bytes.

use std::{
    fmt::Write,
    io::Read,
    path::Path,
};

use super::{
    Expander,
    errors::{
        C23Directive,
        PreprocessorError,
        PreprocessorErrorType,
    },
    runtime::{
        QueryExpansion,
        TokenizerFrame,
        TokenizerFrameType,
    },
    token::KeywordTokenType,
};
use crate::{
    configuration::{
        CompilerConfiguration,
        CompilerIdentity,
        Feature,
        FeatureOrigin,
        clang_has_warning_group,
    },
    translation_phases::{
        Context,
        DiagnosticPolicy,
        SourceVector,
        SourceVectors,
        TranslationPhase,
        preprocessor_tokenizer::{
            PreprocessorToken,
            PreprocessorTokenType as T,
            TokenSource,
            TokenSpacing,
        },
    },
    util::bump::{
        ArenaString,
        ArenaVec,
        Bump,
    },
};

impl<'pp: 'x, 'x> Expander<'_, '_, 'pp, 'x> {
    /// Evaluates query operators and consumes the MSVC token-form pragma
    /// operator. C23: §6.10.2p6-11, pp. 166-167; PDF pp. 179-180.
    pub(super) fn language_builtin(
        &mut self,
        token: PreprocessorToken,
    ) -> Option<PreprocessorToken> {
        // Invalid nested query operands must not exhaust the native call stack.
        if self.state.query_depth == 64 {
            self.language_error(
                "preprocessing query nesting limit exceeded",
                token.source_vectors,
            );
            return Some(self.integer_pp_token(0, token.source_vectors));
        }
        self.state.query_depth += 1;
        let result = self.language_builtin_inner(token);
        self.state.query_depth -= 1;
        // A malformed conditional operand still occupies its expression
        // position. C99: diagnostics and recovery, §5.1.1.3p1, p. 11;
        // PDF p. 23. Keep its boundary replay, but avoid diagnosing a second
        // missing operand at the following directive. Token-form pragmas
        // intentionally disappear and must never introduce an integer.
        if result.is_none() && self.context.string_cache.at(token.contents) != "__pragma" {
            Some(self.integer_pp_token(0, token.source_vectors))
        } else {
            result
        }
    }

    /// Expands conditional queries, resource status macros and vendor
    /// preprocessing operators.
    /// GNU extension: GCC preprocessor manual, "Common Predefined Macros".
    /// <https://gcc.gnu.org/onlinedocs/cpp/Common-Predefined-Macros.html>
    /// Clang extension: Clang Language Extensions, "Feature Checking Macros".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#feature-checking-macros>
    /// MSVC extension: Microsoft Learn, "Pragma directives and the __pragma
    /// keyword".
    /// <https://learn.microsoft.com/en-us/cpp/preprocessor/pragma-directives-and-the-pragma-keyword>
    /// GNU extension: GCC preprocessor manual, "Wrapper Headers".
    /// <https://gcc.gnu.org/onlinedocs/cpp/Wrapper-Headers.html>
    /// C23: §6.10.2 paragraphs 6-11, pp. 166-167; PDF pp. 179-180.
    /// C23: §6.10.4.1 paragraph 7, p. 171; PDF p. 184.
    fn language_builtin_inner(&mut self, token: PreprocessorToken) -> Option<PreprocessorToken> {
        let name = self.context.string_cache.at(token.contents);
        // C23 §6.10.4.2p3: only the limit's evaluation uses conditional
        // inclusion rules. Keep query calls intact during the directive's
        // initial replacement, including their written header names.
        if self.query_expansion == QueryExpansion::Defer
            && matches!(
                name,
                "__has_include"
                    | "__has_embed"
                    | "__has_c_attribute"
                    | "__has_warning"
                    | "__is_target_arch"
                    | "__is_target_vendor"
                    | "__is_target_os"
                    | "__is_target_environment"
            )
        {
            let arguments = self.query_arguments::<true>(token)?.leak();
            let tokenizer = TokenSource::replay(
                self.context,
                self.scratch,
                &[arguments],
                SourceVector::default(),
            );
            self.push_tokenizer_frame(TokenizerFrame {
                frame_type: TokenizerFrameType::DeferredQuery,
                tokenizer,
            });
            return Some(token);
        }
        let &(name, feature) = LANGUAGE_BUILTINS
            .iter()
            .find(|(spelling, _)| *spelling == name)
            .expect("registered language builtin");
        if !self.context.configuration.always_tests_feature(feature) {
            self.context
                .report_extension(feature, name, token.source_vectors);
        }
        let name = self.context.string_cache.at(token.contents);
        // C23 §6.10.2p11, p. 167; PDF p. 180: these names are
        // conditional-inclusion operators, not ordinary expression macros.
        // GNU `__has_include_next` follows `__has_include`.
        if matches!(
            name,
            "__has_include" | "__has_include_next" | "__has_embed" | "__has_c_attribute"
        ) && !self.state.conditional_queries
        {
            self.language_error(
                "resource and C attribute queries require a preprocessing conditional expression",
                token.source_vectors,
            );
            drop(self.query_arguments::<false>(token));
            return Some(self.integer_pp_token(0, token.source_vectors));
        }
        let value = match name {
            | "__COUNTER__" => {
                let value = self.state.counter;
                self.state.counter = value.wrapping_add(1);
                value
            },
            | "__STDC_EMBED_NOT_FOUND__" => 0,
            | "__STDC_EMBED_FOUND__" => 1,
            | "__STDC_EMBED_EMPTY__" => 2,
            | _ => {
                let name = self.context.string_cache.at(token.contents);
                // Deferred in a prescan, as `_Pragma` is.
                if name == "__pragma" && self.in_prescan() {
                    return Some(token);
                }
                let from = self.invocation_location(token).index;
                let operator = if name == "__pragma" {
                    self.pragma_operator(token)
                } else {
                    None
                };
                let tokens = self.query_arguments::<false>(token)?.leak();
                let name = self.context.string_cache.at(token.contents);
                if name == "__pragma" {
                    let newline = PreprocessorToken {
                        spacing:        TokenSpacing::NONE,
                        kind:           T::Newline,
                        contents:       self.context.string_cache.intern("\n"),
                        source_vectors: token.source_vectors,
                    };
                    let at = self.reading_position();
                    let old = std::mem::replace(
                        &mut self.tokenizer,
                        TokenSource::replay(
                            self.context,
                            self.scratch,
                            &[tokens, &[newline]],
                            SourceVector::default(),
                        ),
                    );
                    _ = self.parse_pragma_directive(from, at, operator);
                    self.tokenizer = old;
                    return None;
                }
                if name == "__has_warning" {
                    self.has_warning(tokens, token.source_vectors)
                } else if matches!(name, "__has_include" | "__has_include_next" | "__has_embed") {
                    let embed = name == "__has_embed";
                    // GNU `__has_include_next` answers whether
                    // `#include_next` would find the header, with its
                    // diagnostics for a lookup that cannot continue.
                    let start = (name == "__has_include_next")
                        .then(|| {
                            self.include_next_start("__has_include_next", token.source_vectors)
                        })
                        .flatten();
                    let (name, system, end) =
                        self.resource_operand(tokens, token.source_vectors)?;
                    let params =
                        self.embed_parameters(&tokens[end..], token.source_vectors, embed, true)?;
                    if !params.supported {
                        return Some(self.integer_pp_token(0, token.source_vectors));
                    }
                    if let Some(path) = self.find_resource(name, system, embed, start) {
                        if embed
                            && (params.limit == Some(0)
                                || self
                                    .context
                                    .resource_length(self.context.get_source_file(path))
                                    == Some(0))
                        {
                            2
                        } else {
                            1
                        }
                    } else {
                        0
                    }
                } else {
                    let mut operand = ArenaString::new_in(self.scratch);
                    for t in tokens.iter().filter(|t| t.kind != T::Whitespace) {
                        let spelling = self.context.string_cache.at(t.contents);
                        let spelling = if name != "__has_builtin" && t.kind.is_identifier() {
                            spelling
                                .strip_prefix("__")
                                .and_then(|s| s.strip_suffix("__"))
                                .unwrap_or(spelling)
                        } else {
                            spelling
                        };
                        operand.push_str(spelling);
                    }
                    let mut significant = ArenaVec::new_in(self.scratch);
                    significant.extend(tokens.iter().filter(|t| t.kind != T::Whitespace).copied());
                    if !matches!(&significant[..], [t] if t.kind.is_identifier())
                        && !matches!(&significant[..], [a,b,c,d] if name != "__has_builtin" && !name.starts_with("__is_target_") && a.kind.is_identifier() && b.kind == T::Colon && c.kind == T::Colon && d.kind.is_identifier())
                    {
                        self.language_error(
                            "expected an identifier in preprocessing feature query",
                            token.source_vectors,
                        );
                        return Some(self.integer_pp_token(0, token.source_vectors));
                    }
                    let gcc =
                        self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
                    match (name, &*operand) {
                        // GCC 14.2's answers, for the attributes bcc
                        // implements (`catalog::gcc_attribute_version`).
                        | ("__has_attribute" | "__has_cpp_attribute" | "__has_c_attribute", attribute)
                            if gcc =>
                        {
                            let (namespace, attribute) = attribute
                                .split_once("::")
                                .map_or((None, attribute), |(namespace, attribute)| {
                                    (Some(namespace), attribute)
                                });
                            crate::translation_phases::semantic_analysis::gcc_attribute_version(
                                namespace,
                                attribute,
                                name == "__has_c_attribute",
                                self.context.configuration,
                            )
                        },
                        | ("__has_builtin", builtin) =>
                            u64::from(has_builtin(self.context, builtin)),
                        // The component's own spelling: Clang strips no
                        // underscores here.
                        | (query, _) if query.starts_with("__is_target_") => u64::from(is_target(
                            self.context.configuration.target(),
                            query,
                            self.context.string_cache.at(significant[0].contents),
                        )),
                        | ("__has_feature", feature) =>
                            u64::from(clang_feature(self.context.configuration, feature, false)),
                        | ("__has_extension", feature) =>
                            u64::from(clang_feature(self.context.configuration, feature, true)),
                        // C23 §6.7.13.2p2, p. 143; PDF p. 156: the standard
                        // attributes, `_Noreturn` included (§6.7.13.7p1).
                        | (
                            "__has_c_attribute",
                            "deprecated" | "fallthrough" | "nodiscard" | "maybe_unused"
                            | "noreturn" | "_Noreturn" | "unsequenced" | "reproducible",
                        ) => 202_311,
                        // Vendor attributes answer as bundled Clang does, from
                        // the attribute catalog: GNU spellings for
                        // `__has_attribute`, `gnu::` and `clang::` scopes for
                        // `__has_c_attribute`.
                        | ("__has_c_attribute", scoped) => scoped
                            .split_once("::")
                            .map_or(0, |(namespace, attribute)| {
                                crate::translation_phases::semantic_analysis::clang_attribute_version(
                                    Some(namespace),
                                    attribute,
                                    self.context.configuration,
                                )
                            }),
                        | ("__has_attribute", attribute) if !attribute.contains(':') =>
                            crate::translation_phases::semantic_analysis::clang_attribute_version(
                                None,
                                attribute,
                                self.context.configuration,
                            ),
                        | _ => 0,
                    }
                }
            },
        };
        Some(self.integer_pp_token(value, token.source_vectors))
    }

    /// Reports `directive`, a directive C23 adds, read before C23: Clang's
    /// personality reports `#elifdef`, `#elifndef` and `#embed` under its
    /// `-Wc23-extensions`, a warning by default; otherwise the extension
    /// policy decides, as it does for `#warning` everywhere. The caller has
    /// accepted the directive. C23: §6.10.2 paragraph 2, p. 166; PDF p. 179;
    /// §6.10.4.1 paragraph 7, p. 171; PDF p. 184; §6.10.7 paragraph 1,
    /// p. 186; PDF p. 199.
    pub(super) fn report_c23_directive(&mut self, directive: C23Directive, source: SourceVectors) {
        if directive != C23Directive::Warning && self.context.configuration.reports_c23_directives()
        {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::C23DirectiveExtension(directive),
                source_vectors: source,
            });
            return;
        }
        let feature = match directive {
            | C23Directive::Warning => Feature::WarningDirective,
            | C23Directive::Elifdef | C23Directive::Elifndef => Feature::Elifdef,
            | C23Directive::Embed => Feature::Embed,
        };
        self.context.preprocessor_extension(
            feature,
            DiagnosticPolicy::Extension,
            source,
            |severity| PreprocessorErrorType::DirectiveExtension(directive, severity),
        );
    }

    /// Replaces resource inclusion with ordinary integer preprocessing tokens.
    /// C23: §6.10.4.1p7, p. 171; PDF p. 184, and §6.10.4.2p4,
    /// p. 174; PDF p. 187.
    pub(super) fn parse_embed_directive(&mut self, directive: PreprocessorToken) {
        self.report_c23_directive(C23Directive::Embed, directive.source_vectors);
        let mut tokens = ArenaVec::new_in(self.scratch);
        _ = self.collect_written_resource(&mut tokens);
        let query_expansion = std::mem::replace(&mut self.query_expansion, QueryExpansion::Defer);
        // The rest of the line, through its new-line, belongs to the
        // directive whether or not the resource is valid. C99: §6.10p2,
        // pp. 146-147; PDF pp. 158-159.
        // A line that ends the file without a new-line ends with the file's
        // frame, which stays: the embedded tokens go above it, and reading
        // past it would pop it first.
        while !self.source_frame_exhausted()
            && let Some(token) = self.next_preprocessor_token::<false>()
        {
            if token.kind == T::Newline {
                break;
            }
            tokens.push(token);
        }
        self.query_expansion = query_expansion;
        self.resume_at_line_start();
        let tokens = tokens.leak();
        let Some((name, system, end)) = self.resource_operand(tokens, directive.source_vectors)
        else {
            return;
        };
        let Some(params) =
            self.embed_parameters(&tokens[end..], directive.source_vectors, true, false)
        else {
            return;
        };
        let Some(path) = self.find_resource(name, system, true, None) else {
            self.embed_error(
                PreprocessorErrorType::EmbeddedResourceNotFound(self.context.diagnostic_text(name)),
                directive,
            );
            return;
        };
        let read = self
            .context
            .open_resource(self.context.get_source_file(path));
        let (mut file, length) = match read {
            | Ok(opened) => opened,
            | Err(error) => {
                self.embed_unreadable(name, &error, directive);
                return;
            },
        };
        let length = length.min(params.limit.unwrap_or(u64::MAX));
        let Ok(length) = usize::try_from(length) else {
            self.embed_error(
                PreprocessorErrorType::EmbeddedResourceTooLarge(self.context.diagnostic_text(name)),
                directive,
            );
            return;
        };
        let bytes = self
            .scratch
            .alloc_slice_fill_iter(std::iter::repeat_n(0u8, length));
        if let Err(error) = file.read_exact(bytes) {
            self.embed_unreadable(name, &error, directive);
            return;
        }
        let mut output = ArenaVec::new_in(self.scratch);
        if bytes.is_empty() {
            output.extend_from_slice(params.if_empty);
        } else {
            output.extend_from_slice(params.prefix);
            for (index, byte) in bytes.iter().enumerate() {
                if index != 0 {
                    output.push(PreprocessorToken {
                        spacing:        TokenSpacing::NONE,
                        kind:           T::Comma,
                        contents:       self.context.string_cache.intern(","),
                        source_vectors: directive.source_vectors,
                    });
                }
                output.push(self.integer_pp_token(u64::from(*byte), directive.source_vectors));
            }
            output.extend_from_slice(params.suffix);
        }
        output.push(PreprocessorToken {
            spacing:        TokenSpacing::NONE,
            kind:           T::Newline,
            contents:       self.context.string_cache.intern("\n"),
            source_vectors: directive.source_vectors,
        });
        let tokenizer = TokenSource::replay(
            self.context,
            self.scratch,
            &[&output],
            SourceVector::default(),
        );
        self.push_tokenizer_frame(TokenizerFrame {
            frame_type: TokenizerFrameType::Rescan {
                argument:      None,
                end:           TokenSpacing::NONE,
                substitutions: None,
            },
            tokenizer,
        });
        self.resume_at_line_start();
    }
}

/// Resource inclusion parameter values and replacement token sequences.
/// C23: §6.10.4.2 paragraphs 1-4, p. 174; PDF p. 187.
/// C23: §6.10.4.3 paragraphs 1-2, p. 176; PDF p. 189.
/// C23: §6.10.4.4 paragraphs 1-2, p. 176; PDF p. 189.
/// C23: §6.10.4.5 paragraphs 1-2, p. 177; PDF p. 190.
struct EmbedParameters<'x> {
    supported: bool,
    limit:     Option<u64>,
    prefix:    &'x [PreprocessorToken],
    suffix:    &'x [PreprocessorToken],
    if_empty:  &'x [PreprocessorToken],
}

impl<'tu, 'pp: 'x, 'x> Expander<'_, 'tu, 'pp, 'x> {
    /// Reports the C99 allowance for empty macro arguments in older modes.
    /// C99: §6.10.3 paragraph 4, p. 151; PDF p. 163.
    pub(super) fn report_empty_macro_argument(&mut self, source: SourceVectors) {
        self.context
            .report_extension(Feature::EmptyMacroArguments, "empty macro argument", source);
    }

    /// Reports malformed later-standard operations with their original
    /// provenance. C99: §5.1.1.3p1, p. 11; PDF p. 23.
    #[cold]
    #[inline(never)]
    pub(super) fn language_error(&mut self, message: &'static str, source_vectors: SourceVectors) {
        self.context.preprocessor_error(PreprocessorError {
            error_type: PreprocessorErrorType::LanguageConstraint(message),
            source_vectors,
        });
    }

    /// Clang's `__has_warning("-Wgroup")`: whether its front end has the
    /// warning group the option names. The operand is one or more ordinary
    /// string literals, concatenated and not macro-expanded; anything else
    /// is Clang's error. An option that is not `-W` and a group is 0; one
    /// that is not `-W` and a name at all also gets Clang's warning, at the
    /// first literal (`-Wmalformed-warning-check`).
    /// Clang extension: Clang Language Extensions, "`__has_warning`".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#has-warning>
    #[inline(never)]
    fn has_warning(&mut self, tokens: &[PreprocessorToken], source: SourceVectors) -> u64 {
        let mut option = ArenaString::new_in(self.scratch);
        let mut literals = 0;
        for t in tokens.iter().filter(|t| t.kind != T::Whitespace) {
            let spelling = self.context.string_cache.at(t.contents);
            let body = (t.kind == T::String)
                .then(|| spelling.strip_prefix('"')?.strip_suffix('"'))
                .flatten();
            let Some(body) = body else {
                literals = 0;
                break;
            };
            option.push_str(body);
            literals += 1;
        }
        if literals == 0 {
            self.language_error("expected string literal in '__has_warning'", source);
            return 0;
        }
        if option.len() < 3 || !option.starts_with("-W") {
            let at = tokens
                .iter()
                .find(|t| t.kind != T::Whitespace)
                .map_or(source, |t| t.source_vectors);
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::MalformedWarningCheck,
                source_vectors: at,
            });
        }
        u64::from(
            option
                .strip_prefix("-W")
                .is_some_and(|name| !name.is_empty() && clang_has_warning_group(name)),
        )
    }

    fn integer_pp_token(&mut self, value: u64, source_vectors: SourceVectors) -> PreprocessorToken {
        let mut spelling = ArenaString::new_in(self.scratch);
        _ = write!(spelling, "{value}\0");
        PreprocessorToken {
            spacing: TokenSpacing::NONE,
            kind: T::Number,
            contents: self.context.string_cache.intern(&*spelling),
            source_vectors,
        }
    }

    /// Leaves a rejected token available to its enclosing directive or source
    /// frame. C99: directives end at a newline, §6.10p2, pp. 146-147;
    /// PDF pp. 158-159.
    fn replay_query_boundary(&mut self, token: PreprocessorToken) {
        let tokenizer = TokenSource::replay(
            self.context,
            self.scratch,
            &[&[token]],
            SourceVector::default(),
        );
        self.push_tokenizer_frame(TokenizerFrame {
            frame_type: TokenizerFrameType::Rescan {
                argument:      None,
                end:           TokenSpacing::NONE,
                substitutions: None,
            },
            tokenizer,
        });
    }

    /// Collects an operator argument with an explicit delimiter counter,
    /// retaining its delimiters and their provenance for deferred replay.
    /// GNU/MSVC extension: ordinary-text invocations treat new-lines as
    /// whitespace, following C99 §6.10.3p10-11, p. 152; PDF p. 164.
    /// Directives and replacement lists retain their new-line boundary:
    /// C99: §6.10p2, pp. 146-147; PDF pp. 158-159.
    fn query_arguments<const KEEP_DELIMITERS: bool>(
        &mut self,
        operator: PreprocessorToken,
    ) -> Option<ArenaVec<'x, PreprocessorToken>> {
        let newline_ends_operand = self.state.in_directive
            || matches!(
                self.tokenizer_stack.last().map(|frame| &frame.frame_type),
                Some(
                    TokenizerFrameType::ObjectLikeMacroInvocation { .. }
                        | TokenizerFrameType::FunctionLikeMacroInvocation { .. }
                )
            );
        let open = loop {
            match self.next_preprocessor_token::<false>() {
                | Some(token)
                    if token.kind == T::Whitespace
                        || (token.kind == T::Newline && !newline_ends_operand) => {},
                | token => break token,
            }
        };
        let Some(open) = open else {
            self.language_error(
                "expected '(' after preprocessing operator",
                operator.source_vectors,
            );
            return None;
        };
        if open.kind != T::OpeningParenthesis {
            self.language_error(
                "expected '(' after preprocessing operator",
                open.source_vectors,
            );
            self.replay_query_boundary(open);
            return None;
        }
        let mut tokens = ArenaVec::new_in(self.scratch);
        if KEEP_DELIMITERS {
            tokens.push(open);
        }
        let resource_query = matches!(
            self.context.string_cache.at(operator.contents),
            "__has_include" | "__has_include_next" | "__has_embed"
        );
        if resource_query && !self.collect_written_resource(&mut tokens) {
            self.language_error("unterminated resource query", operator.source_vectors);
            return None;
        }
        let mut resource_started = tokens
            .iter()
            .skip(usize::from(KEEP_DELIMITERS))
            .any(|t| t.kind != T::Whitespace);
        let mut in_header = false;
        let mut depth = 1usize;
        // Clang reads a target query's component as written, unexpanded:
        // `linux` is a macro in the GNU modes. So it reads `__has_warning`'s
        // string literals (`FinishLexStringLiteral` without macro expansion).
        let operator_name = self.context.string_cache.at(operator.contents);
        let written = operator_name.starts_with("__is_target_") || operator_name == "__has_warning";
        while let Some(mut token) = if written {
            self.expand_macros::<false>()
        } else {
            self.next_preprocessor_token::<false>()
        } {
            if token.kind == T::Newline && !newline_ends_operand {
                token.kind = T::Whitespace;
                token.contents = self.context.string_cache.intern(" ");
            }
            if resource_query && !resource_started && token.kind != T::Whitespace {
                resource_started = true;
                in_header = self
                    .context
                    .string_cache
                    .at(token.contents)
                    .starts_with('<');
            }
            if in_header && token.kind != T::Newline {
                in_header = !self.context.string_cache.at(token.contents).contains('>');
                tokens.push(token);
                continue;
            }
            match token.kind {
                | T::OpeningParenthesis => depth += 1,
                | T::ClosingParenthesis => {
                    depth -= 1;
                    if depth == 0 {
                        if KEEP_DELIMITERS {
                            tokens.push(token);
                        }
                        return Some(tokens);
                    }
                },
                | T::Newline => {
                    self.language_error(
                        "unterminated preprocessing operator",
                        operator.source_vectors,
                    );
                    self.replay_query_boundary(token);
                    return None;
                },
                | _ => {},
            }
            tokens.push(token);
        }
        self.language_error(
            "unterminated preprocessing operator",
            operator.source_vectors,
        );
        None
    }

    /// A written header name is not macro-replaced inside its delimiters.
    /// Returns false when a new-line ends the line, or the replacement list,
    /// before the name does; the new-line is left unread for the frame that
    /// owns it.
    /// C99: §6.10.2p2-4, pp. 149-150; PDF pp. 161-162.
    fn collect_written_resource(&mut self, tokens: &mut ArenaVec<'x, PreprocessorToken>) -> bool {
        let position = self.position();
        let ignored = self.context.ignore_tokenizer_errors();
        self.context.set_ignore_tokenizer_errors(true);
        let first = Self::next_ignore_whitespace(&mut self.tokenizer, self.context);
        self.context.set_ignore_tokenizer_errors(ignored);
        self.set_position(position);
        let Some(first) = first.filter(|t| {
            t.kind == T::String || self.context.string_cache.at(t.contents).starts_with('<')
        }) else {
            return true;
        };
        self.context.set_ignore_tokenizer_errors(true);
        let mut terminated = true;
        loop {
            let position = self.position();
            let Some(token) = self.tokenizer.next_item(self.context) else {
                break;
            };
            if token.kind == T::Newline {
                self.set_position(position);
                terminated = false;
                break;
            }
            tokens.push(token);
            if (first.kind == T::String && token.kind == T::String)
                || self.context.string_cache.at(token.contents).contains('>')
            {
                break;
            }
        }
        self.context.set_ignore_tokenizer_errors(ignored);
        terminated
    }

    /// Reads the macro-expanded header operand common to queries and embedding.
    /// C23: §6.10.2p7, pp. 166-167; PDF pp. 179-180.
    fn resource_operand(
        &mut self,
        tokens: &[PreprocessorToken],
        source: SourceVectors,
    ) -> Option<(&'x str, bool, usize)> {
        let mut index = 0;
        while tokens.get(index).is_some_and(|t| t.kind == T::Whitespace) {
            index += 1;
        }
        let Some(&first) = tokens.get(index) else {
            self.language_error("expected a quoted or angle-bracket resource name", source);
            return None;
        };
        let spelling = self.context.string_cache.at(first.contents);
        let mut name = ArenaString::new_in(self.scratch);
        if let Some(rest) = spelling.strip_prefix('<') {
            name.push_str(rest);
            index += 1;
            while let Some(token) = tokens.get(index) {
                index += 1;
                let spelling = self.context.string_cache.at(token.contents);
                if let Some(end) = spelling.find('>') {
                    if end + 1 != spelling.len() {
                        self.language_error(
                            "extra tokens after resource header name",
                            token.source_vectors,
                        );
                        return None;
                    }
                    name.push_str(&spelling[..end]);
                    if let ([open], [close]) = (
                        self.context.get_source_vectors(first.source_vectors),
                        self.context.get_source_vectors(token.source_vectors),
                    ) && open.source_file_index == close.source_file_index
                        && open.index < close.index
                        && let Some(text) = self.context.source_text(open.source_file_index)
                        && text.as_bytes().get(open.index as usize) == Some(&b'<')
                        && let Some(closing) =
                            text.get(close.index as usize..(close.index + close.length) as usize)
                        && let Some(offset) = closing.find('>')
                    {
                        name.clear();
                        for c in
                            crate::translation_phases::preprocessor_tokenizer::logical_characters(
                                self.scratch,
                                text,
                                open.index as usize + 1..close.index as usize + offset,
                                self.context.configuration.accepts(Feature::Trigraphs),
                            )
                        {
                            name.push(c.character);
                        }
                    }
                    if name.is_empty() {
                        self.language_error("resource name must not be empty", source);
                        return None;
                    }
                    return Some((name.into_str(), true, index));
                }
                name.push_str(spelling.trim_end_matches('\0'));
            }
        } else if first.kind == T::GeneratedString {
            if !spelling.is_empty() {
                name.push_str(spelling);
                return Some((name.into_str(), false, index + 1));
            }
        } else if first.kind == T::String && spelling.starts_with('"') {
            if let [location] = self.context.get_source_vectors(first.source_vectors)
                && let Some(text) = self.context.source_text(location.source_file_index)
                && text.as_bytes().get(location.index as usize) == Some(&b'"')
            {
                let characters =
                    crate::translation_phases::preprocessor_tokenizer::logical_characters(
                        self.scratch,
                        text,
                        location.index as usize + 1..(location.index + location.length) as usize,
                        self.context.configuration.accepts(Feature::Trigraphs),
                    );
                let Some(end) = characters.iter().position(|c| c.character == '"') else {
                    self.language_error("unterminated quoted resource name", source);
                    return None;
                };
                if end + 1 != characters.len() {
                    self.language_error("extra tokens after resource header name", source);
                    return None;
                }
                for c in &characters[..end] {
                    name.push(c.character);
                }
            } else if spelling.ends_with('"') && spelling.len() > 2 {
                name.push_str(&spelling[1..spelling.len() - 1]);
            }
            if !name.is_empty() {
                return Some((name.into_str(), false, index + 1));
            }
        }
        self.language_error("expected a quoted or angle-bracket resource name", source);
        None
    }

    /// Resolves a resource without diagnostics or pragma-once filtering,
    /// searching the places an `#include` of the same name would.
    /// C99: header search is implementation-defined, §6.10.2p2-3,
    /// pp. 149-150; PDF pp. 161-162. C23: embed queries use the embed
    /// search, §6.10.2p7, pp. 166-167; PDF pp. 179-180. `start` continues an
    /// `__has_include_next` lookup.
    fn find_resource(
        &mut self,
        name: &str,
        system: bool,
        embed: bool,
        start: Option<usize>,
    ) -> Option<u32> {
        let path = Path::new(name);
        if path.is_absolute() {
            return self
                .context
                .file_exists(path)
                .then(|| self.context.intern_source_file(path));
        }
        let places = self.header_search_places(self.physical_source_file_index(), system, start);
        places.into_iter().find_map(|(_, directory)| {
            // Built-in headers supply source text, not filesystem resources.
            // C23 §6.10.2p7: the query must use the matching #embed search.
            if embed && crate::headers::is_embedded(directory) {
                None
            } else {
                self.probe_header(directory, path)
            }
        })
    }

    /// Scans parameter clauses using the balanced-token grammar shared by
    /// resource inclusion and its conditional query.
    /// C23: §6.10.1p1, pp. 163-164; PDF pp. 176-177.
    fn embed_parameters(
        &mut self,
        tokens: &'x [PreprocessorToken],
        source: SourceVectors,
        allowed: bool,
        query: bool,
    ) -> Option<EmbedParameters<'x>> {
        let mut result = EmbedParameters {
            limit:     None,
            prefix:    &[],
            suffix:    &[],
            if_empty:  &[],
            supported: true,
        };
        let mut index = 0;
        let mut seen = 0u8;
        while index < tokens.len() {
            if tokens[index].kind == T::Whitespace {
                index += 1;
                continue;
            }
            if !allowed {
                self.language_error(
                    "extra tokens after header query",
                    tokens[index].source_vectors,
                );
                return None;
            }
            let name = self.context.string_cache.at(tokens[index].contents);
            let bit = match name {
                | "limit" | "__limit__" => 1,
                | "prefix" | "__prefix__" => 2,
                | "suffix" | "__suffix__" => 4,
                | "if_empty" | "__if_empty__" => 8,
                | _ =>
                    if query {
                        result.supported = false;
                        0
                    } else {
                        self.language_error(
                            "unsupported embed parameter",
                            tokens[index].source_vectors,
                        );
                        return None;
                    },
            };
            if seen & bit != 0 {
                self.language_error("duplicate embed parameter", tokens[index].source_vectors);
                return None;
            }
            seen |= bit;
            index += 1;
            let significant = |mut index: usize| {
                while tokens.get(index).is_some_and(|t| t.kind == T::Whitespace) {
                    index += 1;
                }
                index
            };
            if bit == 0 {
                // C23 §6.10.1p1: `pp-prefixed-parameter: identifier ::
                // identifier`.
                let first = significant(index);
                let second = significant(first + 1);
                let suffix = significant(second + 1);
                if tokens.get(first).is_some_and(|t| t.kind == T::Colon)
                    && tokens.get(second).is_some_and(|t| t.kind == T::Colon)
                    && tokens.get(suffix).is_some_and(|t| t.kind.is_identifier())
                {
                    index = suffix + 1;
                }
            }
            index = significant(index);
            if tokens
                .get(index)
                .is_none_or(|t| t.kind != T::OpeningParenthesis)
            {
                // Only a standard parameter requires its clause (C23
                // §6.10.4.2p1, §6.10.4.3p1, §6.10.4.4p1, §6.10.4.5p1).
                if bit == 0 {
                    continue;
                }
                self.language_error("expected '(' after embed parameter", source);
                return None;
            }
            index += 1;
            let start = index;
            let mut delimiters = ArenaVec::new_in(self.scratch);
            delimiters.push(T::ClosingParenthesis);
            while index < tokens.len() {
                // A query's header-name is opaque, even if its characters
                // include delimiters (C99 §6.4.7p1, C23 §6.10.2p7).
                if tokens[index].kind.is_identifier()
                    && matches!(
                        self.context.string_cache.at(tokens[index].contents),
                        "__has_include" | "__has_embed"
                    )
                {
                    let open = significant(index + 1);
                    if tokens
                        .get(open)
                        .is_some_and(|t| t.kind == T::OpeningParenthesis)
                    {
                        let header = significant(open + 1);
                        let (_, _, end) =
                            self.resource_operand(&tokens[header..], tokens[index].source_vectors)?;
                        delimiters.push(T::ClosingParenthesis);
                        index = header + end;
                        continue;
                    }
                }
                match tokens[index].kind {
                    | T::OpeningParenthesis => delimiters.push(T::ClosingParenthesis),
                    | T::OpeningSquareBracket => delimiters.push(T::ClosingSquareBracket),
                    | T::OpeningCurlyBrace => delimiters.push(T::ClosingCurlyBrace),
                    | T::ClosingParenthesis | T::ClosingSquareBracket | T::ClosingCurlyBrace => {
                        if delimiters.pop() != Some(tokens[index].kind) {
                            self.language_error(
                                "mismatched delimiter in embed parameter",
                                tokens[index].source_vectors,
                            );
                            return None;
                        }
                        if delimiters.is_empty() {
                            break;
                        }
                    },
                    | _ => {},
                }
                index += 1;
            }
            if !delimiters.is_empty() {
                self.language_error("unterminated embed parameter", source);
                return None;
            }
            let body = &tokens[start..index];
            index += 1;
            match bit {
                | 1 => {
                    let value = self.eval_fenced_resource_limit(body, source);
                    result.limit = value;
                    _ = value?;
                },
                | 2 => result.prefix = body,
                | 4 => result.suffix = body,
                | 8 => result.if_empty = body,
                | _ => {},
            }
        }
        Some(result)
    }

    /// Evaluates a `limit` operand as its own fenced frame, ended by a
    /// sentinel new-line, like an argument prescan. The operand may come from
    /// a replacement list that is still being read: its frames and cursors
    /// stay below the fence, so the sentinel cannot end them.
    /// C23: §6.10.4.2 paragraphs 1, 3, p. 174; PDF p. 187.
    fn eval_fenced_resource_limit(
        &mut self,
        body: &[PreprocessorToken],
        source: SourceVectors,
    ) -> Option<u64> {
        let end = PreprocessorToken {
            spacing:        TokenSpacing::NONE,
            kind:           T::Newline,
            contents:       self.context.string_cache.intern("\n"),
            source_vectors: source,
        };
        let location = self.context.first_source_vector_or_default(source);
        let tokenizer = TokenSource::replay(self.context, self.scratch, &[body, &[end]], location);
        let hash_hash_stack =
            std::mem::replace(&mut self.hash_hash_stack, ArenaVec::new_in(self.scratch));
        let generate_placeholders = self.generate_placeholders;
        self.push_tokenizer_frame(TokenizerFrame {
            frame_type: TokenizerFrameType::Rescan {
                argument:      None,
                end:           TokenSpacing::NONE,
                substitutions: None,
            },
            tokenizer,
        });
        let depth = self.tokenizer_stack.len();
        let operand_fence = std::mem::replace(&mut self.operand_fence, 0);
        let expansion_fence = std::mem::replace(&mut self.expansion_fence, depth);
        let verbatim_fence = std::mem::replace(&mut self.verbatim_fence, 0);
        let query_expansion =
            std::mem::replace(&mut self.query_expansion, QueryExpansion::Evaluate);
        let conditional_queries = std::mem::replace(&mut self.state.conditional_queries, true);
        let value = self.eval_resource_limit();
        self.state.conditional_queries = conditional_queries;
        self.query_expansion = query_expansion;
        // An expression that stopped early leaves its remaining operand
        // frames above the fence.
        while self.tokenizer_stack.len() >= depth {
            self.pop_tokenizer_frame();
        }
        self.operand_fence = operand_fence;
        self.expansion_fence = expansion_fence;
        self.verbatim_fence = verbatim_fence;
        self.generate_placeholders = generate_placeholders;
        self.hash_hash_stack = hash_hash_stack;
        value
    }

    #[cold]
    #[inline(never)]
    fn embed_error(
        &mut self,
        error_type: PreprocessorErrorType<'tu>,
        directive: PreprocessorToken,
    ) {
        self.context.preprocessor_error(PreprocessorError {
            error_type,
            source_vectors: directive.source_vectors,
        });
    }

    /// Diagnoses a resource whose contents cannot be read for resource
    /// inclusion.
    /// C23: §6.10.4.1 paragraph 3, p. 171; PDF p. 184.
    #[cold]
    fn embed_unreadable(
        &mut self,
        name: &str,
        error: &std::io::Error,
        directive: PreprocessorToken,
    ) {
        let mut reason = ArenaString::new_in(self.scratch);
        _ = write!(reason, "{error}");
        let error_type = PreprocessorErrorType::EmbeddedResourceUnreadable {
            name:   self.context.diagnostic_text(name),
            reason: self.context.diagnostic_text(&reason),
        };
        self.embed_error(error_type, directive);
    }
}

/// Whether the language builtin `name`, gated by `feature`, is defined
/// under `configuration`: GCC defines `__has_cpp_attribute` in C as well,
/// and Clang does not, so only GCC's identity has it.
/// GNU extension: GCC preprocessor manual, "`__has_cpp_attribute`".
pub(super) fn language_builtin_defined(
    configuration: CompilerConfiguration,
    name: &str,
    feature: Feature,
) -> bool {
    (configuration.accepts(feature) || configuration.always_tests_feature(feature))
        && (name != "__has_cpp_attribute"
            || configuration.compiler_identity() == CompilerIdentity::Gcc)
        // GCC 14 has no `#embed` and defines none of its macros.
        && (!name.starts_with("__STDC_EMBED_")
            || configuration.compiler_identity() != CompilerIdentity::Gcc)
        && (!(name.starts_with("__is_target_") || name == "__has_warning")
            || matches!(
                configuration.compiler_identity(),
                CompilerIdentity::Clang | CompilerIdentity::ClangCl
            ))
}

/// Clang's answer to `query` (`__is_target_arch`, `__is_target_vendor`,
/// `__is_target_os` or `__is_target_environment`) about the component
/// `name` of `target`'s triple: whether it names it, in any case, with the
/// aliases Clang 23 takes for bcc's targets (`amd64`, `win32`).
/// Clang extension: Clang Language Extensions, "`__is_target_arch`",
/// "`__is_target_vendor`", "`__is_target_os`", "`__is_target_environment`".
/// <https://clang.llvm.org/docs/LanguageExtensions.html#is-target-arch>
fn is_target(target: crate::target::Target, query: &str, name: &str) -> bool {
    use crate::target::Target as T;
    let wasm = matches!(target, T::Wasm32Unknown | T::Wasm32Wasi);
    let names: &[&str] = match query {
        | "__is_target_arch" if wasm => &["wasm32"],
        | "__is_target_arch" => &["x86_64", "amd64"],
        | "__is_target_vendor" => match target {
            | T::WindowsMsvc => &["pc"],
            | T::WindowsGnu => &["w64"],
            | _ => &["unknown"],
        },
        | "__is_target_os" => match target {
            | T::LinuxGnu | T::LinuxMusl => &["linux"],
            | T::WindowsGnu | T::WindowsMsvc => &["windows", "win32"],
            | T::Wasm32Wasi => &["wasip1"],
            | T::Wasm32Unknown => &["unknown"],
        },
        | _ => match target {
            | T::LinuxGnu | T::WindowsGnu => &["gnu"],
            | T::LinuxMusl => &["musl"],
            | T::WindowsMsvc => &["msvc"],
            | T::Wasm32Unknown | T::Wasm32Wasi => &["unknown"],
        },
    };
    names
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(name))
}

/// Predefined dialect macros and later-standard conditional query operators.
/// GNU extension: GCC preprocessor manual, "Common Predefined Macros".
/// <https://gcc.gnu.org/onlinedocs/cpp/Common-Predefined-Macros.html>
/// Clang extension: Clang Language Extensions, "Feature Checking Macros".
/// <https://clang.llvm.org/docs/LanguageExtensions.html#feature-checking-macros>
/// MSVC extension: Microsoft Learn, "Pragma directives and the __pragma
/// keyword".
/// <https://learn.microsoft.com/en-us/cpp/preprocessor/pragma-directives-and-the-pragma-keyword>
/// C23: §6.10.2 paragraph 1, p. 166; PDF p. 179.
/// C23: §6.10.4.1 paragraph 7, p. 171; PDF p. 184.
pub(super) const LANGUAGE_BUILTINS: &[(&str, Feature)] = &[
    ("__COUNTER__", Feature::Counter),
    ("__has_include", Feature::HasInclude),
    ("__has_include_next", Feature::IncludeNext),
    ("__has_embed", Feature::HasEmbed),
    ("__has_c_attribute", Feature::HasCAttribute),
    ("__has_attribute", Feature::HasAttribute),
    // GCC defines it in C too, and only GCC's identity does
    // ([`language_builtin_defined`]).
    ("__has_cpp_attribute", Feature::HasAttribute),
    ("__has_builtin", Feature::HasBuiltin),
    // Clang's other feature-checking macros share `__has_attribute`'s gate.
    ("__has_feature", Feature::HasAttribute),
    ("__has_extension", Feature::HasAttribute),
    // Clang's target queries, which only Clang's identities have
    // ([`language_builtin_defined`], [`is_target`]).
    ("__is_target_arch", Feature::HasAttribute),
    ("__is_target_vendor", Feature::HasAttribute),
    ("__is_target_os", Feature::HasAttribute),
    ("__is_target_environment", Feature::HasAttribute),
    // Clang's warning query, which only Clang's identities have
    // ([`language_builtin_defined`], [`Expander::has_warning`]).
    ("__has_warning", Feature::HasAttribute),
    ("__pragma", Feature::MsPragma),
    ("__STDC_EMBED_NOT_FOUND__", Feature::Embed),
    ("__STDC_EMBED_FOUND__", Feature::Embed),
    ("__STDC_EMBED_EMPTY__", Feature::Embed),
];

/// The definitions among `definitions` that `-undef` keeps: those of the
/// language's macros `__STDC_UTF_16__` and `__STDC_UTF_32__`. `__STDC__`,
/// `__STDC_VERSION__`, `__STDC_HOSTED__` and the `#embed` macros are built
/// in and stay; the target's macros, `__STDC_NO_THREADS__` among them, go.
/// GCC 14 and Clang 23 predefine nothing else under it (`-undef -dM -E`).
///
/// C99 §6.10.8 "Predefined macro names", paragraphs 1-2, pp. 160-161; PDF
/// pp. 172-173.
pub(super) fn standard_macros<'a>(arena: &'a Bump, definitions: &str) -> &'a str {
    let mut out = ArenaString::new_in(arena);
    for line in definitions.split_inclusive('\n') {
        if line.starts_with("#define __STDC_UTF_16__ ")
            || line.starts_with("#define __STDC_UTF_32__ ")
        {
            out.push_str(line);
        }
    }
    out.into_str()
}

/// Appends the compiler-identity macros to the target's predefined
/// `definitions`, as source read before user input. Following Clang, every
/// language mode claims GCC 4.2.1 with its inline-semantics macro, and
/// `-fms-extensions` claims MSVC 19.33, Clang's default
/// `-fms-compatibility-version`. Clang's own identity (`__clang__`, its
/// version and literal encodings) is frozen with the target's definitions
/// (`Target::predefined_macros`). `__bcc__` and its version are defined in
/// every mode, `__PIC__`, `__pic__`, `__PIE__` and `__pie__` follow the
/// relocation model, and `__BITINT_MAXWIDTH__` the identity's widest
/// `_BitInt`, and the Clang identities define the `__FPCLASS_*` masks of
/// `__builtin_isfpclass`. They are ordinary macros, so `#undef` works as in
/// Clang. The TCC identity on Linux claims TCC's own set instead
/// ([`tcc_linux_macros`]).
///
/// C99: further predefined macro names begin with `__` or `_` and an
/// uppercase letter, §6.10.8 paragraph 4, p. 161; PDF p. 173; reserved
/// identifiers, §7.1.3 paragraph 1, p. 166; PDF p. 178.
pub(super) fn with_identity_macros<'a>(
    arena: &'a Bump,
    definitions: &str,
    configuration: CompilerConfiguration,
) -> &'a str {
    let identity = configuration.compiler_identity();
    if identity == CompilerIdentity::Tcc
        && matches!(
            configuration.target(),
            crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
        )
    {
        return tcc_linux_macros(arena, definitions, configuration);
    }
    let mut out = ArenaString::new_in(arena);
    // The frozen Clang tables describe `_Float16` as Clang does; GCC spells
    // its constants to 36 digits, and MSVC and TCC have no such type.
    // GCC defines none of Clang's own macros, which the Clang tables the
    // GCC identity falls back to (`Target::gcc_predefined_macros`) hold; it
    // spells the lock-free macros `__GCC_ATOMIC_*`, which Clang's MSVC
    // target lacks, so the Clang spelling is renamed rather than dropped.
    if configuration.half_precision_types() && identity != CompilerIdentity::Gcc {
        out.push_str(definitions);
    } else {
        for line in definitions.split_inclusive('\n') {
            let name = line
                .strip_prefix("#define ")
                .and_then(|definition| definition.split([' ', '(', '\n']).next())
                .unwrap_or("");
            if identity == CompilerIdentity::Gcc
                && let Some(atomic) = line.strip_prefix("#define __CLANG_ATOMIC_")
            {
                out.push_str("#define __GCC_ATOMIC_");
                out.push_str(atomic);
            } else if !name.starts_with("__FLT16_")
                && (identity != CompilerIdentity::Gcc || !clang_only_macro(name))
            {
                out.push_str(line);
            }
        }
        if identity == CompilerIdentity::Gcc {
            configuration.target().write_half_float_macros(&mut out);
            configuration.target().write_decimal_float_macros(&mut out);
        }
    }
    write_bcc_macros(&mut out);
    // The class bits of `__builtin_isfpclass`, which only Clang has.
    // Clang extension: Clang Language Extensions, "`__builtin_isfpclass`".
    if matches!(
        identity,
        CompilerIdentity::Clang | CompilerIdentity::ClangCl
    ) {
        // Clang's `char16_t` and `char32_t` literals are UTF-16 and UTF-32
        // in every language mode, C89 included, and it says so
        // (`InitPreprocessor.cpp`); GCC's identity writes them from C11.
        // C11: §6.10.8.2 paragraph 1, p. 176; PDF p. 194.
        out.push_str("#define __STDC_UTF_16__ 1\n#define __STDC_UTF_32__ 1\n");
        out.push_str(concat!(
            "#define __FPCLASS_SNAN 0x0001\n#define __FPCLASS_QNAN 0x0002\n",
            "#define __FPCLASS_NEGINF 0x0004\n#define __FPCLASS_NEGNORMAL 0x0008\n",
            "#define __FPCLASS_NEGSUBNORMAL 0x0010\n#define __FPCLASS_NEGZERO 0x0020\n",
            "#define __FPCLASS_POSZERO 0x0040\n#define __FPCLASS_POSSUBNORMAL 0x0080\n",
            "#define __FPCLASS_POSNORMAL 0x0100\n#define __FPCLASS_POSINF 0x0200\n",
        ));
    }
    if identity == CompilerIdentity::Gcc {
        out.push_str(
            "#define __GNUC__ 14\n#define __GNUC_MINOR__ 2\n#define __GNUC_PATCHLEVEL__ 0\n",
        );
    } else {
        out.push_str(
            "#define __GNUC__ 4\n#define __GNUC_MINOR__ 2\n#define __GNUC_PATCHLEVEL__ 1\n",
        );
    }
    // GNU optimization macros (reserved implementation names, C99 §7.1.3p1).
    // `-fno-inline` defines `__NO_INLINE__` at any level, in GCC ("Common
    // Predefined Macros") and in Clang.
    let (optimized, size) = configuration.optimization();
    if optimized {
        out.push_str("#define __OPTIMIZE__ 1\n");
    }
    if !optimized || configuration.no_inline() {
        out.push_str("#define __NO_INLINE__ 1\n");
    }
    if size {
        out.push_str("#define __OPTIMIZE_SIZE__ 1\n");
    }
    // Identity follows the effective inline mode, including flag overrides.
    out.push_str(if configuration.gnu89_inline() {
        "#define __GNUC_GNU_INLINE__ 1\n"
    } else {
        "#define __GNUC_STDC_INLINE__ 1\n"
    });
    // Clang claims MSVC only for the MSVC target, and not without the
    // umbrella flag; MinGW-w64 and Linux with `-fms-extensions` keep their
    // GNU header paths (MinGW's `__CRT_INLINE` tests `_MSC_VER`).
    if configuration.msvc_compatibility()
        && configuration.target() == crate::target::Target::WindowsMsvc
    {
        out.push_str("#define _MSC_VER 1933\n#define _MSC_FULL_VER 193300000\n");
        // Clang defines a build number of 1; `cl` 19.44 defines 0.
        out.push_str(if identity == CompilerIdentity::Msvc {
            "#define _MSC_BUILD 0\n"
        } else {
            "#define _MSC_BUILD 1\n"
        });
        out.push_str("#define _MSC_EXTENSIONS 1\n");
    }
    if configuration.accepts(Feature::C23Keywords) {
        let atomics = configuration.target().atomic_c23_macros();
        if identity == CompilerIdentity::Gcc {
            // GCC 14 names `char8_t`'s type for C23's `<uchar.h>`, beside
            // its lock-free macro, and has no Clang spelling of the latter.
            // C23: §7.30 paragraph 2, p. 408; PDF p. 421.
            out.push_str("#define __CHAR8_TYPE__ unsigned char\n");
            for line in atomics.split_inclusive('\n') {
                match line.strip_prefix("#define __CLANG_ATOMIC_") {
                    | Some(atomic) => {
                        out.push_str("#define __GCC_ATOMIC_");
                        out.push_str(atomic);
                    },
                    | None => out.push_str(line),
                }
            }
        } else {
            out.push_str(atomics);
        }
    }
    // `-fshort-wchar` describes its `unsigned short` `wchar_t` as each
    // compiler does with the option (GCC 14 and Clang 23 `-dM -E`), over
    // the target's macros; `<stdint.h>` and `<wchar.h>` read them for
    // `WCHAR_MIN` and `WCHAR_MAX`.
    if configuration.short_wchar() {
        out.push_str(concat!(
            "#undef __WCHAR_TYPE__
#undef __WCHAR_MAX__
#undef __WCHAR_MIN__
",
            "#undef __WCHAR_WIDTH__
#undef __SIZEOF_WCHAR_T__
",
            "#define __WCHAR_WIDTH__ 16
#define __SIZEOF_WCHAR_T__ 2
",
        ));
        out.push_str(if identity == CompilerIdentity::Gcc {
            "#define __WCHAR_TYPE__ short unsigned int
#define __WCHAR_MAX__ 0xffff
             #define __WCHAR_MIN__ 0
"
        } else {
            "#define __WCHAR_TYPE__ unsigned short
#define __WCHAR_MAX__ 65535
             #define __WCHAR_UNSIGNED__ 1
"
        });
    }
    // GCC and Clang mark an unsigned plain `char`, which `<limits.h>` reads
    // for `CHAR_MIN` and `CHAR_MAX` (C99 §5.2.4.2.1p2, p. 23; PDF p. 35).
    // On the MSVC target Clang also defines `_CHAR_UNSIGNED`, the macro
    // `cl /J` defines.
    if !configuration.layout().char_signed {
        out.push_str("#define __CHAR_UNSIGNED__ 1\n");
        if configuration.target() == crate::target::Target::WindowsMsvc {
            out.push_str("#define _CHAR_UNSIGNED 1\n");
        }
    }
    // GCC 7 and later describe the interchange and extended floating types
    // they provide; glibc's GCC paths read these macros. A GCC identity
    // without the types (`-fno-floatn-types`) still makes glibc use their
    // names, so bcc spells them as the standard types of the same
    // representation, which are not distinct types.
    if configuration.interchange_float_types() {
        configuration
            .target()
            .write_interchange_float_macros(&mut out);
    } else if identity == CompilerIdentity::Gcc {
        out.push_str(
            "#define _Float32 float\n#define _Float64 double\n#define _Float32x double\n#define \
             _Float64x long double\n#define _Float128 __float128\n",
        );
    }
    if identity == CompilerIdentity::Gcc {
        write_gcc_floating_point_macros(configuration, &mut out);
        write_gcc_environment_macros(configuration, &mut out);
    }
    if matches!(identity, CompilerIdentity::Gcc | CompilerIdentity::Clang) {
        write_fast_math_macros(configuration, identity, &mut out);
    }
    // `-fexceptions`, as GCC defines it and Clang does for every target but
    // the MSVC one, whose exceptions are not the Itanium ABI's (GCC's
    // `c-family/c-cppbuiltin.cc`, Clang's `InitPreprocessor.cpp`).
    if configuration.exceptions()
        && matches!(identity, CompilerIdentity::Gcc | CompilerIdentity::Clang)
        && configuration.target() != crate::target::Target::WindowsMsvc
    {
        out.push_str("#define __EXCEPTIONS 1\n");
    }
    // Inline assembly may write `.cfi_*` directives where the compiler
    // writes its own: on ELF targets, when functions have unwind tables or
    // debug information describes their frames (GCC's
    // `dwarf2out_do_cfi_asm`; Clang's driver passes the macro on the same
    // terms). Both bcc back ends then describe each frame with those
    // directives and take inline ones within it, and refuse them otherwise,
    // as the assemblers do.
    if matches!(identity, CompilerIdentity::Gcc | CompilerIdentity::Clang)
        && configuration.inline_cfi_directives()
    {
        out.push_str("#define __GCC_HAVE_DWARF2_CFI_ASM 1\n");
    }
    // The relocation model `-fpic` and its family select, as Clang spells
    // it (GCC manual, "Code Gen Options").
    let relocation = configuration
        .code_options()
        .relocation(configuration.target());
    if let Some((level, pie)) = relocation.macro_level() {
        _ = write!(out, "#define __PIC__ {level}\n#define __pic__ {level}\n");
        if pie {
            _ = write!(out, "#define __PIE__ {level}\n#define __pie__ {level}\n");
        }
    }
    // The WebAssembly tail-call proposal, which `-mtail-call` adds to
    // Clang's default CPU.
    // The WebAssembly processor `-mcpu=` names, where bcc's code has the
    // feature: Clang's default processor's macros (`generic`, the frozen
    // definitions') that it leaves out are undefined. A feature bcc's code
    // does not use (SIMD, atomics) stays undefined, as an x86 feature
    // without intrinsics does; tail calls follow `wasm_tail_call`.
    if let Some(row) = configuration.code_options().wasm_cpu {
        let (_, own) = crate::target::WASM_CPUS[usize::from(row)];
        let (_, default) = crate::target::WASM_CPUS[0];
        for name in default.iter().filter(|name| !own.contains(name)) {
            _ = writeln!(out, "#undef {name}");
        }
    }
    if configuration.code_options().wasm_tail_call {
        out.push_str("#define __wasm_tail_call__ 1\n");
    }
    // What `-mavx2` and `-march=` ask for, and the processor `-march=` and
    // `-mtune=` name in place of the target definitions' own.
    let x86 = configuration.code_options().x86_features;
    // `cl` defines for its `/arch:` only the `__AVX*__` macros it documents,
    // and no processor's. Microsoft C++ documentation, "Predefined macros".
    let msvc = identity == CompilerIdentity::Msvc;
    for feature in x86.macros() {
        if !msvc || MSVC_ARCH_MACROS.contains(&feature) {
            _ = writeln!(out, "#define {feature} 1");
        }
    }
    let (removed, added) = x86.processor_macros();
    for name in removed
        .iter()
        .copied()
        .chain(x86.baseline_removed())
        .filter(|_| !msvc)
    {
        _ = writeln!(out, "#undef {name}");
    }
    for name in added.filter(|_| !msvc) {
        _ = writeln!(out, "#define {name} 1");
    }
    if identity == CompilerIdentity::Gcc && x86.fast_fma() {
        for name in ["", "F", "F32", "F32x", "F64"] {
            _ = writeln!(out, "#define __FP_FAST_FMA{name} 1");
        }
    }
    if x86.has_compare_and_swap_16() && !msvc {
        out.push_str("#define __GCC_HAVE_SYNC_COMPARE_AND_SWAP_16 1\n");
    }
    // The compilers number their protector macros differently.
    let hardening = configuration.code_options().hardening;
    let gcc = identity == CompilerIdentity::Gcc;
    match hardening.stack_protector {
        | crate::target::StackProtector::Off => {},
        | crate::target::StackProtector::Basic => out.push_str("#define __SSP__ 1\n"),
        | crate::target::StackProtector::Strong =>
            _ = writeln!(out, "#define __SSP_STRONG__ {}", if gcc { 3 } else { 2 }),
        | crate::target::StackProtector::All =>
            _ = writeln!(out, "#define __SSP_ALL__ {}", if gcc { 2 } else { 3 }),
        // GCC's own option; Clang has none.
        | crate::target::StackProtector::Explicit => out.push_str("#define __SSP_EXPLICIT__ 4\n"),
    }
    if hardening.sanitize_address {
        out.push_str("#define __SANITIZE_ADDRESS__ 1\n");
    }
    if hardening.sanitize_thread {
        out.push_str("#define __SANITIZE_THREAD__ 1\n");
    }
    let cet = u8::from(hardening.branch_protection)
        + 2 * u8::from(hardening.return_protection)
        + 8 * u8::from(configuration.cf_check());
    if cet != 0 {
        _ = writeln!(out, "#define __CET__ {cet}");
    }
    // The widest `_BitInt` the identity's compiler accepts, which
    // semantic analysis enforces (C23 §5.2.5.3.2p1, pp. 22-23; PDF pp. 35-36).
    _ = writeln!(
        out,
        "#define __BITINT_MAXWIDTH__ {}",
        configuration.bit_int_max_width()
    );
    out.push_str(identity_claim(identity));
    // TCC defines glibc's `__REDIRECT` family, which glibc's `<sys/cdefs.h>`
    // defines only for GCC, so its headers rename functions with assembler
    // labels (`fscanf` as `__isoc99_fscanf`), as with TCC; its `tccdefs.h`
    // leaves the family out for Windows.
    if identity == CompilerIdentity::Tcc
        && !matches!(
            configuration.target(),
            crate::target::Target::WindowsGnu | crate::target::Target::WindowsMsvc
        )
    {
        out.push_str(concat!(
            "#define __REDIRECT(name,proto,alias) name proto __asm__(#alias)\n",
            "#define __REDIRECT_NTH(name,proto,alias) name proto __asm__(#alias)__THROW\n",
            "#define __REDIRECT_NTHNL(name,proto,alias) name proto __asm__(#alias)__THROWNL\n",
        ));
    }
    // MinGW-w64 targets spell `__declspec(a)` as a GNU attribute, unless
    // Microsoft extensions make `__declspec` a keyword: Clang then defines
    // it as itself, so Microsoft modifier lists are retained.
    if configuration.target() == crate::target::Target::WindowsGnu
        && configuration.accepts(Feature::MsDeclspec)
    {
        out.push_str("#undef __declspec\n#define __declspec __declspec\n");
    }
    // Clang defines MinGW's convention macros (`__cdecl` as
    // `__attribute__((__cdecl__))`, ...) only without Microsoft extensions,
    // which make them keywords (`addCygMingDefines` in Clang's
    // `Targets.cpp`). The single-underscore ones (`_cdecl`) stay macros:
    // bcc has no such keywords.
    if configuration.target() == crate::target::Target::WindowsGnu
        && configuration.accepts(Feature::MsCallingConventions)
    {
        out.push_str(
            "#undef __cdecl\n#undef __stdcall\n#undef __fastcall\n#undef __thiscall\n#undef \
             __pascal\n",
        );
    }
    out.into_str()
}

/// `__bcc__` and bcc's version, which every identity defines, as Clang and
/// GCC define their own vendor macros under each other's flags.
fn write_bcc_macros(out: &mut impl Write) {
    _ = write!(
        out,
        "#define __bcc__ 1\n#define __bcc_major__ {}\n#define __bcc_minor__ {}\n#define \
         __bcc_patchlevel__ {}\n#define __bcc_version__ \"{}\"\n",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
        env!("CARGO_PKG_VERSION"),
    );
}

/// The macros TCC 0.9.27 predefines for x86-64 Linux, which the TCC
/// identity claims there in place of the target's and the GNU ones, in
/// TCC's spellings: `tcc_new` and `tcc_set_output_type` in `libtcc.c` of
/// the 0.9.27 that Debian and Ubuntu ship (0.9.27+git20200814.62c30a4a,
/// which prints `tcc version 0.9.27`). `-funsigned-char` adds
/// `__CHAR_UNSIGNED__`; `-std=c11` adds C11's macros for the features TCC
/// lacks and its 16- and 32-bit character literals; and a positive `-O`
/// level `__OPTIMIZE__`. `__STDC__`, `__STDC_VERSION__`, `__STDC_HOSTED__`
/// and `__BASE_FILE__` are the preprocessor's built-ins.
///
/// Besides these, as `docs/design/driver-modes.md` lists: bcc's own
/// `__bcc__` family, as in every identity; `__BITINT_MAXWIDTH__` in C23;
/// TCC mob's `__REDIRECT_NTHNL`
/// (`tccdefs.h`), which glibc 2.34 and later use without checking
/// (`<glob.h>` with a 64-bit `off_t`), where 0.9.27 fails; and the target
/// macros that bcc's own `<float.h>`, `<limits.h>` and `<stdatomic.h>`
/// read ([`tcc_header_macro`]), where TCC's `<float.h>` spells the values
/// out and TCC has neither of the others; and the C library's fast-type
/// macros, from GCC's listing for the target, which bcc's freestanding
/// `<stdint.h>` reads ([`tcc_fast_type_macro`]).
/// C99: §6.10.8 paragraph 4, p. 161; PDF p. 173; §7.18.1.3, pp. 256-257;
/// PDF pp. 268-269.
fn tcc_linux_macros<'a>(
    arena: &'a Bump,
    definitions: &str,
    configuration: CompilerConfiguration,
) -> &'a str {
    let mut out = ArenaString::new_in(arena);
    out.push_str(concat!(
        "#define __TINYC__ 927\n",
        "#define __x86_64__ 1\n",
        "#define __unix__ 1\n#define __unix 1\n#define unix 1\n",
        "#define __linux__ 1\n#define __linux 1\n",
        "#define __SIZE_TYPE__ unsigned long\n#define __PTRDIFF_TYPE__ long\n",
        "#define __LP64__ 1\n#define __SIZEOF_POINTER__ 8\n",
        "#define __WCHAR_TYPE__ int\n#define __WINT_TYPE__ unsigned int\n",
        "#define __REDIRECT(name, proto, alias) name proto __asm__ (#alias)\n",
        "#define __REDIRECT_NTH(name, proto, alias) name proto __asm__ (#alias) __THROW\n",
        "#define __REDIRECT_NTHNL(name, proto, alias) name proto __asm__ (#alias) __THROWNL\n",
        "#define __builtin_extract_return_addr(x) x\n",
        "#define __SIZEOF_LONG__ 8\n#define __LONG_MAX__ 0x7fffffffffffffffL\n",
        "#define __SIZEOF_INT__ 4\n#define __SIZEOF_LONG_LONG__ 8\n",
        "#define __CHAR_BIT__ 8\n",
        "#define __ORDER_LITTLE_ENDIAN__ 1234\n#define __ORDER_BIG_ENDIAN__ 4321\n",
        "#define __BYTE_ORDER__ __ORDER_LITTLE_ENDIAN__\n",
        "#define __INT_MAX__ 0x7fffffff\n#define __LONG_LONG_MAX__ 0x7fffffffffffffffLL\n",
    ));
    if !configuration.layout().char_signed {
        out.push_str("#define __CHAR_UNSIGNED__ 1\n");
    }
    if configuration.standard() as u8 >= crate::configuration::CStandard::C11 as u8 {
        out.push_str(concat!(
            "#define __STDC_NO_ATOMICS__ 1\n#define __STDC_NO_COMPLEX__ 1\n",
            "#define __STDC_NO_THREADS__ 1\n",
            "#define __STDC_UTF_16__ 1\n#define __STDC_UTF_32__ 1\n",
        ));
    }
    if configuration.optimization().0 {
        out.push_str("#define __OPTIMIZE__ 1\n");
    }
    write_bcc_macros(&mut out);
    // bcc's `<limits.h>` names the widest `_BitInt` from C23, which only
    // bcc's own driver selects for this identity.
    if configuration.standard() as u8 >= crate::configuration::CStandard::C23 as u8 {
        _ = writeln!(
            out,
            "#define __BITINT_MAXWIDTH__ {}",
            configuration.bit_int_max_width()
        );
    }
    for line in definitions.split_inclusive('\n') {
        let name = line
            .strip_prefix("#define ")
            .and_then(|definition| definition.split([' ', '(', '\n']).next());
        if name.is_some_and(tcc_header_macro) {
            out.push_str(line);
        }
    }
    let gcc = configuration
        .target()
        .gcc_predefined_macros(configuration.gnu_extensions());
    for line in gcc.unwrap_or_default().split_inclusive('\n') {
        let name = line
            .strip_prefix("#define ")
            .and_then(|definition| definition.split(' ').next());
        if name.is_some_and(tcc_fast_type_macro) {
            out.push_str(line);
        }
    }
    out.into_str()
}

/// Whether the target macro `name` is one that bcc's own headers read
/// under the TCC identity: `<float.h>`'s characteristics of the three
/// standard floating types, `<limits.h>`'s `signed char` and `short`
/// limits, and `<stdatomic.h>`'s lock-free macros. bcc's `<stdatomic.h>`
/// spells the memory orders out when they are not predefined, as mob's
/// does.
/// C99: §5.2.4.2.1, pp. 21-23; PDF pp. 33-35; §5.2.4.2.2, pp. 23-27;
/// PDF pp. 35-39. C11: §7.17.1 paragraph 3, p. 273; PDF p. 291.
fn tcc_header_macro(name: &str) -> bool {
    let floating = ["__FLT_", "__DBL_", "__LDBL_"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .is_some_and(|characteristic| {
            matches!(
                characteristic,
                "MANT_DIG__"
                    | "DIG__"
                    | "MIN_EXP__"
                    | "MIN_10_EXP__"
                    | "MAX_EXP__"
                    | "MAX_10_EXP__"
                    | "MAX__"
                    | "MIN__"
                    | "EPSILON__"
                    | "DENORM_MIN__"
                    | "HAS_DENORM__"
                    | "DECIMAL_DIG__"
                    | "NORM_MAX__"
            )
        });
    floating
        || matches!(name, "__FLT_RADIX__" | "__SCHAR_MAX__" | "__SHRT_MAX__")
        || (name.starts_with("__GCC_ATOMIC_") && name.ends_with("_LOCK_FREE"))
}

/// Whether `name` is one of the `int_fast16_t` and `int_fast32_t` macros
/// that bcc's freestanding `<stdint.h>` reads under the TCC identity on
/// Linux, where TCC takes these types from the C library's `<stdint.h>`.
/// [`tcc_linux_macros`] takes them from GCC's target listing, which names
/// the C library's types (`long` in glibc, `int` in musl), where Clang's
/// names `short` and `int` for both.
/// C99: §7.18.1.3, pp. 256-257; PDF pp. 268-269.
fn tcc_fast_type_macro(name: &str) -> bool {
    matches!(
        name,
        "__INT_FAST16_TYPE__"
            | "__INT_FAST16_MAX__"
            | "__UINT_FAST16_TYPE__"
            | "__UINT_FAST16_MAX__"
            | "__INT_FAST32_TYPE__"
            | "__INT_FAST32_MAX__"
            | "__UINT_FAST32_TYPE__"
            | "__UINT_FAST32_MAX__"
    )
}

/// GCC's report of the floating-point semantics in effect, as
/// `cpp_iec_559_value`, `cpp_iec_559_complex_value` and `c_cpp_builtins` in
/// GCC's `c-family/c-cppbuiltin.cc` give it for x86-64: `__GCC_IEC_559` is 2
/// (IEC 60559 arithmetic) unless an option gives up signed zeros, exact
/// division, the order of operations, NaNs or infinities, or is
/// `-funsafe-math-optimizations`, and `__GCC_IEC_559_COMPLEX` is 2 unless
/// that is 0 or complex arithmetic takes the limited range or Fortran's
/// rules: `-f[no-]cx-fortran-rules` decides that when given (in GCC 15,
/// `-fcx-fortran-rules -fno-cx-limited-range` still limits it), and
/// `-f[no-]cx-limited-range` only otherwise. Each option also defines its
/// own macro. `-fassociative-math` counts only with `-fno-signed-zeros` and
/// `-fno-trapping-math`, as GCC drops it otherwise. `-fsignaling-nans`
/// defines `__SUPPORT_SNAN__`, as `c_cpp_builtins` does, and keeps trapping
/// math on, so it drops `-fno-trapping-math`. `__FINITE_MATH_ONLY__` and
/// `__FAST_MATH__` follow [`write_fast_math_macros`].
/// C99: Annex F, §F.1 paragraph 1, p. 444; PDF p. 456; Annex G, §G.1
/// paragraph 1, p. 467; PDF p. 479; extension to §6.10.8 paragraph 4,
/// p. 161; PDF p. 173.
fn write_gcc_floating_point_macros(configuration: CompilerConfiguration, out: &mut impl Write) {
    use crate::configuration::RelaxedFloatingPoint as Relaxed;
    let relaxed = |option| configuration.relaxes_floating_point(option);
    let associative = configuration.associative_math();
    let iec_559 = if associative
        || relaxed(Relaxed::ReciprocalMath)
        || relaxed(Relaxed::NoSignedZeros)
        || relaxed(Relaxed::UnsafeMath)
        || configuration.finite_math_only()
    {
        0
    } else {
        2
    };
    // `-f[no-]cx-fortran-rules`, when given, decides the complex
    // arithmetic alone; `-fcx-limited-range` only otherwise.
    let limited_complex = if configuration.gives_floating_point(Relaxed::CxFortranRules) {
        relaxed(Relaxed::CxFortranRules)
    } else {
        relaxed(Relaxed::CxLimitedRange)
    };
    // GCC's soft-float mode, as `-mgeneral-regs-only` selects it, claims no
    // IEC 60559 conformance.
    let iec_559 = if configuration.general_regs_only() {
        0
    } else {
        iec_559
    };
    let complex = if limited_complex { 0 } else { iec_559 };
    _ = write!(
        out,
        "#define __GCC_IEC_559 {iec_559}\n#define __GCC_IEC_559_COMPLEX {complex}\n"
    );
    for (defined, name) in gcc_floating_flag_macros(configuration) {
        if defined {
            _ = writeln!(out, "#define {name} 1");
        }
    }
}

/// The macros GCC defines as 1 for one floating-point option each, and
/// whether `configuration` defines them ([`write_gcc_floating_point_macros`]).
fn gcc_floating_flag_macros(configuration: CompilerConfiguration) -> [(bool, &'static str); 6] {
    use crate::configuration::RelaxedFloatingPoint as Relaxed;
    let relaxed = |option| configuration.relaxes_floating_point(option);
    [
        (configuration.associative_math(), "__ASSOCIATIVE_MATH__"),
        (relaxed(Relaxed::NoMathErrno), "__NO_MATH_ERRNO__"),
        (relaxed(Relaxed::NoSignedZeros), "__NO_SIGNED_ZEROS__"),
        (configuration.no_trapping_math(), "__NO_TRAPPING_MATH__"),
        (relaxed(Relaxed::ReciprocalMath), "__RECIPROCAL_MATH__"),
        (configuration.signaling_nans(), "__SUPPORT_SNAN__"),
    ]
}

/// The floating-point macros GCC 14's `c_cpp_builtins_optimize_pragma`
/// redefines after `#pragma GCC optimize` changes the options, and their
/// values under `configuration`: `None` where it leaves one undefined.
/// GCC leaves `__GCC_IEC_559` and `__GCC_IEC_559_COMPLEX` alone, and reads
/// `associative-math` as given, where its command line drops it without
/// `no-signed-zeros` and `no-trapping-math`.
pub(super) fn gcc_pragma_floating_macros(
    configuration: CompilerConfiguration,
) -> [(&'static str, Option<u8>); 8] {
    let [_, errno, zeros, traps, reciprocal, signaling] =
        gcc_floating_flag_macros(configuration).map(|(defined, name)| (name, defined.then_some(1)));
    let associative = configuration
        .relaxes_floating_point(crate::configuration::RelaxedFloatingPoint::AssociativeMath);
    [
        ("__ASSOCIATIVE_MATH__", associative.then_some(1)),
        errno,
        zeros,
        traps,
        reciprocal,
        signaling,
        (
            "__FINITE_MATH_ONLY__",
            Some(u8::from(configuration.finite_math_only())),
        ),
        ("__FAST_MATH__", gcc_fast_math(configuration).then_some(1)),
    ]
}

/// Whether GCC's `fast_math_flags_set_p` holds ([`write_fast_math_macros`]).
fn gcc_fast_math(configuration: CompilerConfiguration) -> bool {
    use crate::configuration::RelaxedFloatingPoint as Relaxed;
    let relaxed = |option| configuration.relaxes_floating_point(option);
    configuration.finite_math_only()
        && relaxed(Relaxed::UnsafeMath)
        && relaxed(Relaxed::NoSignedZeros)
        && relaxed(Relaxed::NoMathErrno)
        && configuration.no_trapping_math()
        && !configuration.standard_excess_precision()
}

/// `__FINITE_MATH_ONLY__`, 1 when NaNs and infinities are given up
/// (`-ffinite-math-only`, or Clang's `-fno-honor-nans` with
/// `-fno-honor-infinities`) and otherwise the 0 of the target's macros,
/// and `__FAST_MATH__`, which each compiler defines when its own set of
/// options is given up, whichever options gave them up. GCC's
/// `fast_math_flags_set_p` asks for `-funsafe-math-optimizations` itself,
/// finite math, no signed zeros, no traps (which `-fsignaling-nans` keeps)
/// and no `errno`; it also asks that `-fexcess-precision=standard` not be
/// given, though on x86-64 both settings evaluate each floating type in its
/// own format, as bcc does. Clang's driver asks for each option `-ffast-math`
/// implies but the complex arithmetic and contraction, and ignores
/// `-fsignaling-nans`. Clang also defines `__NO_MATH_ERRNO__` under
/// `-fno-math-errno`.
/// C99: extension to §6.10.8 paragraph 4, p. 161; PDF p. 173. GNU
/// extension: GCC's `c-family/c-cppbuiltin.cc` and `opts.cc`; Clang's
/// `InitPreprocessor.cpp` and `Driver/ToolChains/Clang.cpp`.
fn write_fast_math_macros(
    configuration: CompilerConfiguration,
    identity: CompilerIdentity,
    out: &mut impl Write,
) {
    use crate::configuration::RelaxedFloatingPoint as Relaxed;
    let relaxed = |option| configuration.relaxes_floating_point(option);
    let finite = configuration.finite_math_only();
    let fast = if identity == CompilerIdentity::Gcc {
        gcc_fast_math(configuration)
    } else {
        finite
            && relaxed(Relaxed::NoMathErrno)
            && relaxed(Relaxed::AssociativeMath)
            && relaxed(Relaxed::ReciprocalMath)
            && relaxed(Relaxed::NoSignedZeros)
            && relaxed(Relaxed::ApproxFunc)
            && relaxed(Relaxed::NoTrappingMath)
    };
    if finite {
        _ = out.write_str("#undef __FINITE_MATH_ONLY__\n#define __FINITE_MATH_ONLY__ 1\n");
    }
    if fast {
        _ = out.write_str("#define __FAST_MATH__ 1\n");
    }
    if identity == CompilerIdentity::Clang && relaxed(Relaxed::NoMathErrno) {
        _ = out.write_str("#define __NO_MATH_ERRNO__ 1\n");
    }
}

/// Macros GCC predefines that the pinned Clang's frozen target macros lack:
/// `__FLT_EVAL_METHOD__`, 0 as `<float.h>`'s `FLT_EVAL_METHOD`, since every
/// bcc target evaluates each floating type in its own format; GCC's
/// spellings of the widths of `signed char` and `long long`
/// (`__SCHAR_WIDTH__`, and `__LONG_LONG_WIDTH__`, which Clang spells
/// `__LLONG_WIDTH__`); and `__STDC_UTF_16__` and `__STDC_UTF_32__`,
/// since bcc's `u` and `U` literals are UTF-16 and UTF-32, wherever the
/// literals are accepted, as in GCC: from C11, and from gnu99 in the GNU
/// modes.
/// C99: §5.2.4.2.2 paragraph 8, p. 24; PDF p. 36; extension to §6.10.8
/// paragraph 4, p. 161; PDF p. 173. C11: §6.10.8.2 paragraph 1, p. 176;
/// PDF p. 194.
fn write_gcc_environment_macros(configuration: CompilerConfiguration, out: &mut impl Write) {
    let long_long = configuration
        .layout()
        .integer(crate::target::Scalar::LongLong)
        .map_or(64, |(bits, _)| bits);
    _ = write!(
        out,
        "#define __FLT_EVAL_METHOD__ 0\n#define __SCHAR_WIDTH__ 8\n#define __LONG_LONG_WIDTH__ \
         {long_long}\n"
    );
    if configuration.accepts(Feature::UnicodeLiteralPrefixes) {
        _ = out.write_str("#define __STDC_UTF_16__ 1\n#define __STDC_UTF_32__ 1\n");
    }
}

/// Whether `name` is a macro only Clang predefines, which GCC 14.2 does not
/// for any target: Clang's identity and literal encodings, its
/// `__CLANG_ATOMIC_*` spelling of the lock-free macros, the `printf` formats
/// (`__INT8_FMTd__`) and constant suffixes (`__INT64_C_SUFFIX__`) of the
/// integer types, the widths GCC leaves out or spells otherwise
/// (`__LLONG_WIDTH__` for GCC's `__LONG_LONG_WIDTH__`), and the target facts
/// GCC does not report. GCC extension: GCC preprocessor manual, "Common
/// Predefined Macros". <https://gcc.gnu.org/onlinedocs/cpp/Common-Predefined-Macros.html>
/// C99: §6.10.8 paragraph 4, p. 161; PDF p. 173.
fn clang_only_macro(name: &str) -> bool {
    let printf_format = name.strip_suffix("__").is_some_and(|stem| {
        stem.rsplit_once("_FMT")
            .is_some_and(|(_, conversion)| matches!(conversion, "d" | "i" | "o" | "u" | "x" | "X"))
    });
    printf_format
        || name.starts_with("__clang")
        || name.starts_with("__CLANG_ATOMIC_")
        || name.ends_with("_C_SUFFIX__")
        || matches!(
            name,
            "__llvm__"
                | "__VERSION__"
                | "__LITTLE_ENDIAN__"
                | "__POINTER_WIDTH__"
                | "__NO_MATH_INLINES"
                | "__FLOAT128__"
                | "__BOOL_WIDTH__"
                | "__LLONG_WIDTH__"
                | "__UINTMAX_WIDTH__"
                | "__UINTPTR_WIDTH__"
                | "__WINT_UNSIGNED__"
        )
}

/// The macros that change when bcc claims another compiler than Clang
/// (`--compiler-identity`), read after the target's definitions and the GNU
/// claim, which they adjust. GCC 14.2 defines no Clang macros, and its
/// `__VERSION__` and execution character set names are GCC's; it claims
/// IEC 60559 formats for the standard floating types
/// (`__FLT_IS_IEC_60559__`, which GCC 13 and later define as 1 for x86-64's
/// three formats), and its IEC 60559 arithmetic follows the options
/// ([`write_gcc_floating_point_macros`]); its `_FloatN`
/// keywords come with the identity (`interchange_float_types`), not from
/// here. MSVC 19.33 (`cl.exe`)
/// defines neither GNU nor Clang macros (not the optimization ones either,
/// which Microsoft Learn's "Predefined macros" does not list),
/// `_MSVC_TRADITIONAL` as 0 for bcc's
/// conforming preprocessor (MSVC's `/Zc:preprocessor`) and `_MT` for the
/// default static runtime; clang-cl keeps the Clang macros. On the targets
/// other than Linux, whose TCC set [`tcc_linux_macros`] writes whole, TCC
/// 0.9.27 defines `__TINYC__`, no GNU or Clang macros, none for the
/// `__int128` and `__float128` it lacks, and neither `linux` nor
/// `__NO_INLINE__`. The target's definitions, such as `__x86_64__`, stay,
/// as clang-cl keeps them.
/// C99: §6.10.8 paragraph 4, p. 161; PDF p. 173; extension to §4
/// paragraph 6, p. 7; PDF p. 19.
fn identity_claim(identity: CompilerIdentity) -> &'static str {
    match identity {
        | CompilerIdentity::Clang => "",
        | CompilerIdentity::Gcc => concat!(
            "#undef __clang__\n#undef __clang_major__\n#undef __clang_minor__\n#undef \
             __clang_patchlevel__\n#undef __clang_version__\n#undef \
             __clang_literal_encoding__\n#undef __clang_wide_literal_encoding__\n#undef \
             __llvm__\n#undef __VERSION__\n",
            "#define __VERSION__ \"14.2.0\"\n",
            "#define __GNUC_EXECUTION_CHARSET_NAME \"UTF-8\"\n",
            "#define __GNUC_WIDE_EXECUTION_CHARSET_NAME \"UTF-32LE\"\n",
            "#define __FLT_IS_IEC_60559__ 1\n#define __DBL_IS_IEC_60559__ 1\n#define \
             __LDBL_IS_IEC_60559__ 1\n",
        ),
        | CompilerIdentity::Msvc => concat!(
            "#undef __clang__\n#undef __clang_major__\n#undef __clang_minor__\n#undef \
             __clang_patchlevel__\n#undef __clang_version__\n#undef \
             __clang_literal_encoding__\n#undef __clang_wide_literal_encoding__\n#undef \
             __llvm__\n#undef __VERSION__\n",
            "#undef __GNUC__\n#undef __GNUC_MINOR__\n#undef __GNUC_PATCHLEVEL__\n",
            "#undef __GNUC_STDC_INLINE__\n#undef __GNUC_GNU_INLINE__\n",
            "#undef __OPTIMIZE__\n#undef __OPTIMIZE_SIZE__\n#undef __NO_INLINE__\n",
            "#define _MSVC_TRADITIONAL 0\n#define _MT 1\n",
        ),
        | CompilerIdentity::ClangCl => concat!(
            "#undef __GNUC__\n#undef __GNUC_MINOR__\n#undef __GNUC_PATCHLEVEL__\n",
            "#undef __GNUC_STDC_INLINE__\n#undef __GNUC_GNU_INLINE__\n#define _MT 1\n",
        ),
        | CompilerIdentity::Tcc => concat!(
            "#undef __clang__\n#undef __clang_major__\n#undef __clang_minor__\n#undef \
             __clang_patchlevel__\n#undef __clang_version__\n#undef \
             __clang_literal_encoding__\n#undef __clang_wide_literal_encoding__\n#undef \
             __llvm__\n#undef __VERSION__\n",
            "#undef __GNUC__\n#undef __GNUC_MINOR__\n#undef __GNUC_PATCHLEVEL__\n",
            "#undef __GNUC_STDC_INLINE__\n#undef __GNUC_GNU_INLINE__\n",
            "#undef __SIZEOF_INT128__\n#undef __SIZEOF_FLOAT128__\n#undef __FLOAT128__\n",
            "#undef __NO_INLINE__\n#undef linux\n",
            "#define __TINYC__ 927\n",
        ),
    }
}

/// Clang's `__has_feature` (`extension` false) and `__has_extension` answers
/// for the features bcc implements, after `__name__` normalization. A C11
/// language feature is a feature where it is native and an extension wherever
/// bcc accepts it, as in Clang. Every other name answers 0, including Clang
/// features bcc lacks (other sanitizers, blocks, nullability), so
/// headers take their portable paths.
/// Clang extension: Clang Language Extensions, "`__has_feature` and
/// `__has_extension`".
/// <https://clang.llvm.org/docs/LanguageExtensions.html#has-feature-and-has-extension>
/// Extension to C99 §6.10.1p4, p. 148; PDF p. 160.
fn clang_feature(configuration: CompilerConfiguration, name: &str, extension: bool) -> bool {
    let feature = match name {
        | "c_alignas" => Feature::Alignas,
        | "c_alignof" => Feature::Alignof,
        | "c_atomic" => Feature::Atomic,
        | "c_generic_selections" => Feature::Generic,
        | "c_static_assert" => Feature::StaticAssert,
        | "c_thread_local" => Feature::ThreadLocal,
        // GNU `deprecated` takes an optional message in every mode.
        | "attribute_deprecated_with_message" | "attribute_overloadable" => return true,
        | "overloadable_unmarked" => return extension,
        | "address_sanitizer" => return configuration.code_options().hardening.sanitize_address,
        | "thread_sanitizer" => return configuration.code_options().hardening.sanitize_thread,
        | "undefined_behavior_sanitizer" =>
            return !configuration
                .code_options()
                .hardening
                .undefined
                .checks
                .is_empty(),
        | _ => return false,
    };
    if extension {
        configuration.accepts(feature)
    } else {
        configuration.is_native(feature)
    }
}

/// GNU builtins, and Clang's `__FLT_EVAL_METHOD__`, can be overridden with
/// a warning, like GCC and Clang. ISO predefined macros and standard query
/// operators retain their protection.
/// GNU extension: GCC preprocessor manual, "Common Predefined Macros".
/// <https://gcc.gnu.org/onlinedocs/cpp/Common-Predefined-Macros.html>
/// C99: §6.10.8 paragraph 4, p. 161; PDF p. 173.
pub(super) fn overridable_gnu_builtin(name: &str) -> bool {
    matches!(
        name,
        "__BASE_FILE__"
            | "__FILE_NAME__"
            | "__INCLUDE_LEVEL__"
            | "__TIMESTAMP__"
            | "__FLT_EVAL_METHOD__"
    ) || LANGUAGE_BUILTINS.iter().any(|(spelling, feature)| {
        *spelling == name && matches!(feature.origin(), FeatureOrigin::Gnu)
    })
}

/// Queries the builtin registry, independently of local bindings and of
/// backend support. A keyword form is advertised where the keyword is
/// active; a reserved call spelling always, a Microsoft one with Microsoft
/// compatibility, and a plain GNU library name or a spelling only bcc's
/// headers call never. Under the GCC identity an x86 builtin is there only
/// once GCC would have declared it ([`crate::target::DeclaredIsa`]).
/// Clang Language Extensions, Feature Checking Macros:
/// <https://clang.llvm.org/docs/LanguageExtensions.html#has-builtin>
/// Extension to C99 §6.10.1p4, p. 148; PDF p. 160.
fn has_builtin(context: &mut Context<'_>, spelling: &str) -> bool {
    use crate::builtins::{
        NamingPolicy,
        SyntaxForm,
    };
    let Some(descriptor) = crate::builtins::lookup(spelling)
        .filter(|descriptor| descriptor.accepted(context.configuration))
    else {
        return false;
    };
    // Clang says it has no processor queries on WebAssembly, and refuses a call
    // in words of its own (`cpu_builtin`).
    if matches!(
        descriptor.operation,
        crate::builtins::BuiltinOperation::CpuInit | crate::builtins::BuiltinOperation::CpuQuery(_)
    ) && context.configuration.target().is_wasm()
    {
        return false;
    }
    if descriptor.syntax != SyntaxForm::OrdinaryCall {
        let id = context.string_cache.intern(spelling);
        return KeywordTokenType::classify(id, context.configuration).is_some();
    }
    // GCC declares an x86 builtin only once its extension is enabled.
    if !context.gcc_declares_builtin_now(spelling) {
        return false;
    }
    match descriptor.availability.naming {
        | NamingPolicy::Reserved => true,
        | NamingPolicy::Microsoft => context.configuration.msvc_compatibility(),
        | NamingPolicy::GnuOrdinary | NamingPolicy::Internal => false,
    }
}

/// The feature macros `cl` defines for its `/arch:` values: AVX and AVX2,
/// and AVX-512's foundation, conflict detection, byte and word, doubleword
/// and quadword, and vector length extensions. Microsoft C++ documentation,
/// "Predefined macros".
const MSVC_ARCH_MACROS: [&str; 7] = [
    "__AVX__",
    "__AVX2__",
    "__AVX512F__",
    "__AVX512CD__",
    "__AVX512BW__",
    "__AVX512DQ__",
    "__AVX512VL__",
];
