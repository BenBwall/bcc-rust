//! Preprocessing reads a stack of source files and macro replacements. It
//! executes directives, substitutes macro arguments, and rescans replacements.
//! Surviving tokens have their escapes decoded, adjacent strings joined, and
//! their kinds converted for the parser. Temporary expansion memory is reused
//! when reading reaches a point with no active macro expansion. The parser
//! consumes the finished token array; syntax and semantic analysis belong to
//! later modules.
//!
//! For `#define TWICE(x) x + x` followed by `TWICE(2) "a" "b"`, the directive
//! stores a definition. The reader collects `2`, substitutes it twice, and
//! rescans `2 + 2`. Conversion turns `2 + 2` into three parser tokens and
//! joins the two following string literals into a fourth, one string
//! containing `ab`.
//!
//! Read [`Preprocessor::preprocess_into_arena`], [`Preprocessor::run`], and
//! [`Expander::next_iterator_item`] first. Then follow
//! [`Expander::next_preprocessor_token`] for the macro-replacing reader.
//! [`Preprocessor`] and [`Expander`] hold the state those loops run on.
//!
//! Files by role:
//!
//! - Input and working state: `command_line.rs`, `runtime.rs`, and `runtime/`.
//! - Directive handling: `directives.rs` and `directives/`; conditional
//!   inclusion is in `conditional.rs`, with its integer evaluator in
//!   `expression.rs`.
//! - Macro replacement: `macro_expansion.rs` and `macro_expansion/`.
//! - Dialect queries and embedding: `language_features.rs`.
//! - Parser tokens and literal conversion: `token.rs`, `token_conversion.rs`.
//! - Diagnostics and regression coverage: `errors.rs`, `tests.rs`, and
//!   `tests/`.
//!
//! C99: translation phases 4-7, §5.1.1.2 paragraph 1 items 4-7, p. 10; PDF p.
//! 22.
//!
//! C99: preprocessing directives, §6.10, pp. 145-162; PDF pp. 157-174;
//! grammar summary §A.3, pp. 416-418; PDF pp. 428-430.
//!
//! C99: adjacent string literals, §6.4.5 paragraph 4, p. 62; PDF p. 74.
//!
//! C99: preprocessing-token conversion, §6.4 paragraphs 2-3, p. 49; PDF p. 61.
//! Phases 1-3 belong to `initial_processing` and `preprocessor_tokenizer`.
//! The syntax and semantics of phase 7 belong to the parser and semantic
//! analysis.

// Input and working state.
mod command_line;
mod runtime;

// Directives and conditional inclusion.
mod conditional;
mod directives;
mod expression;

// Macro replacement and dialect features.
mod language_features;
mod lazy_headers;
mod macro_expansion;

// Parser tokens and literal conversion.
mod token;
mod token_conversion;

// Diagnostics.
mod errors;

use std::ops::ControlFlow;

pub(crate) use directives::WarningSpecifier;
pub(crate) use errors::{
    FenvRoundProblem,
    PreprocessorError,
    PreprocessorErrorType,
};
use expression::PreprocessorExpressionParser;
pub(crate) use lazy_headers::IntrinsicHeaders;
pub(crate) use macro_expansion::HashHash;
use macro_expansion::{
    MacroDefinition,
    SpacingState,
};
use runtime::{
    OutputPurpose,
    PreprocessorState,
    QueryExpansion,
    RESET_EXPANSIONS_AFTER_FRAMES,
    Resting,
    TokenizerFrame,
    TokenizerFrameType,
};
pub(crate) use runtime::{
    ReadAt,
    TraceEvent,
    Truncated,
};
pub(crate) use token::{
    CharacterTokenType,
    FloatTokenType,
    HalfConstant,
    ImaginaryIntegerKind,
    IntegerTokenType,
    InterchangeFloat,
    KeywordTokenType,
    LiteralEncoding,
    LiteralId,
    LiteralUnit,
    OperatorTokenType,
    StringTokenType,
    Token,
    TokenType,
};
pub(crate) use token_conversion::bit_precise_magnitude;

use crate::{
    translation_phases::{
        ArgumentSubstitution,
        Context,
        GetSourceFileIndex,
        SourcePosition,
        StoppingPhase,
        TranslationError,
        preprocessor_tokenizer::{
            PreprocessorToken,
            PreprocessorTokenType,
            TokenSource,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
            Bump,
        },
        region_vec::RegionVec,
    },
};

impl<'tu, 'pp> Preprocessor<'tu, 'pp> {
    /// Appends phase-6 output to the caller's token buffer before parsing
    /// starts. Diagnostics stay pending in `context`; retained provenance
    /// survives compaction of preprocessor working storage between tokens.
    pub(crate) fn preprocess_into_arena(
        &mut self,
        context: &mut Context<'tu>,
        source_segment_limit: usize,
        tokens: &mut RegionVec<Token>,
    ) -> Option<Token> {
        self.collect_with_limit(context, source_segment_limit, |token| tokens.push(token))
    }

    /// Stops after the first token that exceeds the configured provenance
    /// budget, letting the parser report the existing resource diagnostic,
    /// and ends the input early once its errors reach the error limit
    /// ([`Context::stop_at_error_limit`]).
    fn collect_with_limit(
        &mut self,
        context: &mut Context<'tu>,
        source_segment_limit: usize,
        mut push: impl FnMut(Token),
    ) -> Option<Token> {
        self.resting_mut().source_segment_limit = source_segment_limit;
        self.run(context, |preprocessor| {
            let Some(mut token) = preprocessor.next_iterator_item() else {
                return ControlFlow::Break(None);
            };
            let context = &mut *preprocessor.context;
            // What producing the token queued arose before it was handed on
            // ([`Context::output_position`]).
            context.record_readings();
            token.source_vectors = context.retain_token_source(token.source_vectors);
            push(token);
            if context.source_segment_count() > source_segment_limit {
                let mut limit_token = preprocessor.pending_parser_token.unwrap_or(token);
                limit_token.source_vectors =
                    context.retain_token_source(limit_token.source_vectors);
                context.append_pending_errors(preprocessor.pending_parser_errors.drain(..));
                return ControlFlow::Break(Some(limit_token));
            }
            if context.error_limit_check_due()
                && context.stop_at_error_limit(StoppingPhase::Preprocessing)
            {
                context.append_pending_errors(preprocessor.pending_parser_errors.drain(..));
                return ControlFlow::Break(None);
            }
            ControlFlow::Continue(())
        })
    }

    /// Calls `visit` with each phase-6 token. Preprocessor provenance is
    /// compacted before each token is produced, so `visit` must retain the
    /// provenance it keeps.
    pub(crate) fn for_each_iterator_item(
        &mut self,
        context: &mut Context<'tu>,
        mut visit: impl FnMut(&mut Context<'tu>, Token),
    ) {
        self.run(context, |preprocessor| {
            match preprocessor.next_iterator_item() {
                | Some(token) => {
                    visit(preprocessor.context, token);
                    ControlFlow::Continue(())
                },
                | None => ControlFlow::Break(()),
            }
        });
    }

    /// Calls `step` until it breaks. Between calls, once enough frames were
    /// pushed and no expansion is active, the expansion arena is reset.
    ///
    /// When `step` breaks inside an expansion, that expansion's state is
    /// released with its arena and preprocessing cannot resume.
    fn run<B>(
        &mut self,
        context: &mut Context<'tu>,
        mut step: impl for<'c, 'x> FnMut(&mut Expander<'c, 'tu, 'pp, 'x>) -> ControlFlow<B>,
    ) -> B {
        loop {
            // The previous expander was suspended or dropped; resting state
            // retains no expansion allocations or raw pointers, and output
            // and diagnostics have been copied into longer-lived storage.
            self.expansion.reset();
            let resting = self
                .resting
                .take()
                .expect("preprocessing does not resume after stopping inside an expansion");
            let mut expander = Expander::resume(resting, context, &self.expansion);
            let stopped = loop {
                if let ControlFlow::Break(value) = step(&mut expander) {
                    break Some(value);
                }
                if expander.pushed_frames >= RESET_EXPANSIONS_AFTER_FRAMES
                    && expander.is_between_expansions()
                {
                    break None;
                }
            };
            self.end = (expander.position(), expander.source_file_index());
            if expander.is_between_expansions() {
                self.resting = Some(expander.suspend());
            }
            if let Some(value) = stopped {
                return value;
            }
        }
    }

    /// Runs translation phases 4 through 6 without the parser's resource
    /// budget, for direct preprocessing tests.
    #[cfg(test)]
    pub(crate) fn preprocess_all(&mut self, context: &mut Context<'tu>) -> RegionVec<Token> {
        let mut tokens = RegionVec::new();
        let _ = self.preprocess_into_arena(context, usize::MAX, &mut tokens);
        tokens
    }

    /// Calls `visit` with each phase-6 token as [`Expander::next_item`]
    /// produces it, without compacting provenance.
    #[cfg(test)]
    pub(crate) fn for_each_item(
        &mut self,
        context: &mut Context<'tu>,
        mut visit: impl FnMut(&mut Context<'tu>, Token),
    ) {
        self.run(context, |preprocessor| match preprocessor.next_item() {
            | Some(token) => {
                visit(preprocessor.context, token);
                ControlFlow::Continue(())
            },
            | None => ControlFlow::Break(()),
        });
    }
}

impl Expander<'_, '_, '_, '_> {
    /// Produces the next iterator item while keeping buffered provenance alive.
    ///
    /// Adjacent-string concatenation may already have mapped a later token or
    /// EOF diagnostic. Source-vector compaction therefore belongs to the
    /// producer that owns that buffered work, not to each iterator consumer.
    fn next_iterator_item(&mut self) -> Option<Token> {
        // A lazy pass that met an AVX-512 name ends: the command line
        // compiles the unit again with the headers (`lazy_headers.rs`).
        if self.context.intrinsic_headers == IntrinsicHeaders::Restart {
            return None;
        }
        if self.next_iterator_item_compacts() {
            self.context.compact_preprocessor_vectors();
        }
        self.next_item()
    }
}

impl Expander<'_, '_, '_, '_> {
    /// A `##` operand with the paint it has where it was read: a name of a
    /// macro being replaced there is marked unavailable. A paste with a
    /// placemarker yields the other operand itself, which keeps that paint;
    /// any other paste makes a new token, which only the replacement list
    /// holding the `##` can paint ([`Self::pasted_macro_is_disabled`]).
    ///
    /// C99: §6.10.3.3 paragraphs 2-3, p. 154; PDF p. 166; §6.10.3.4
    /// paragraph 2, p. 155; PDF p. 167.
    fn paint_operand(&self, mut token: PreprocessorToken) -> PreprocessorToken {
        let kind = match token.kind {
            | PreprocessorTokenType::Identifier => PreprocessorTokenType::UnavailableIdentifier,
            | PreprocessorTokenType::UniversalIdentifier =>
                PreprocessorTokenType::UnavailableUniversalIdentifier,
            | _ => return token,
        };
        if self.macro_is_disabled(token.identifier_id(self.context)) {
            token.kind = kind;
        }
        token
    }

    /// Returns the next completely macro-replaced preprocessing token.
    ///
    /// Placemarkers left by `##` are dropped here (C99: §6.10.3.4 paragraph
    /// 1, p. 155; PDF p. 167), and a name met while its macro is being
    /// replaced is marked unavailable for good (§6.10.3.4 paragraph 2).
    fn next_preprocessor_token<const SHOULD_IGNORE_WHITESPACE: bool>(
        &mut self,
    ) -> Option<PreprocessorToken> {
        self.last_was_newline = self.current_is_newline;
        let mut formation = Formation::Read;
        let mut ret = 'base: loop {
            self.generate_placeholders = true;
            let Some((mut token, mut is_pasted)) =
                self.handle_hash_hash_operator::<SHOULD_IGNORE_WHITESPACE>()
            else {
                break 'base None;
            };
            // Such a paste joins two tokens of the list.
            formation = if is_pasted {
                Formation::Pasted
            } else {
                Formation::Read
            };
            self.generate_placeholders = false;
            if !self.hash_hash_stack.is_empty() {
                'merge: loop {
                    let next_is_end = self.macro_argument_is_at_end();
                    let argument_continues = matches!(
                        self.tokenizer_stack.last(),
                        Some(TokenizerFrame {
                            frame_type: TokenizerFrameType::FunctionLikeMacroArgument { .. },
                            ..
                        })
                    ) && !next_is_end;
                    if matches!(
                        token.kind,
                        PreprocessorTokenType::Whitespace | PreprocessorTokenType::Newline
                    ) {
                        // Whitespace is never a `##` operand, only the
                        // tokens around it.
                        if next_is_end
                            || matches!(self.hash_hash_stack.last(), Some(HashHash::Lhs(..)))
                        {
                            continue 'base;
                        }
                        break 'merge;
                    }
                    let operands = match self.hash_hash_stack.last() {
                        | None | Some(HashHash::Empty(_)) => None,
                        | Some(HashHash::Lhs(lhs, kept, site)) => {
                            let (lhs, kept, site) = (*lhs, *kept, site.clone());
                            _ = self.hash_hash_stack.pop();
                            Some((lhs, kept, self.paint_operand(token), formation, site))
                        },
                        | Some(HashHash::Rhs(rhs, site)) => {
                            // Paste the last token of the left argument.
                            if argument_continues {
                                break 'merge;
                            }
                            let (rhs, site) = (*rhs, site.clone());
                            _ = self.hash_hash_stack.pop();
                            Some((
                                self.paint_operand(token),
                                formation,
                                rhs,
                                Formation::Read,
                                site,
                            ))
                        },
                    };
                    let new =
                        operands.and_then(|(lhs, lhs_formation, rhs, rhs_formation, site)| {
                            // A placemarker leaves the other operand as it
                            // was, its substitution included.
                            formation = match (lhs.kind, rhs.kind) {
                                | (_, PreprocessorTokenType::Placeholder) => lhs_formation,
                                | (PreprocessorTokenType::Placeholder, _) => rhs_formation,
                                | _ => Formation::Pasted,
                            };
                            self.merge_tokens(lhs, rhs, &site)
                        });
                    if (next_is_end || token.kind == PreprocessorTokenType::Placeholder)
                        && let Some(HashHash::Empty(site)) = self.hash_hash_stack.last()
                    {
                        let site = site.clone();
                        let operand = match new {
                            | Some(new) => new,
                            | None => self.paint_operand(token),
                        };
                        // The frames move on before the right operand comes,
                        // so the operand keeps the substitution read now.
                        let kept = Formation::Kept(self.substitution_of(formation));
                        *self.hash_hash_stack.last_mut().expect("checked above") =
                            HashHash::Lhs(operand, kept, site);
                        continue 'base;
                    }
                    if let Some(new) = new {
                        token = new;
                        is_pasted = true;
                        if let Some(spacing) = self.text_spacing() {
                            spacing.pad_after_next();
                        }
                    } else {
                        break 'merge;
                    }
                }
            }
            if token.kind == PreprocessorTokenType::Placeholder && !self.state.retain_placeholders {
                if let Some(spacing) = self.text_spacing() {
                    spacing.empty_replacement();
                }
                continue 'base;
            }
            if !token.kind.is_identifier()
                || matches!(
                    token.kind,
                    PreprocessorTokenType::UnavailableIdentifier
                        | PreprocessorTokenType::UnavailableUniversalIdentifier
                )
            {
                break 'base Some(token);
            }
            // C23: §6.10.5p5, p. 178; PDF p. 191. Valid optional
            // replacements have already been consumed by prepare_variadic_body,
            // and a replacement list was checked where it was defined.
            if token.identifier_id(self.context) == self.state.va_opt_name
                && !matches!(
                    self.tokenizer_stack.last().map(|frame| &frame.frame_type),
                    Some(
                        TokenizerFrameType::ObjectLikeMacroInvocation { .. }
                            | TokenizerFrameType::FunctionLikeMacroInvocation { .. }
                    )
                )
            {
                self.check_va_args_use(token);
            }
            // C99 §6.10.3.1: parameters are replaced before the replacement
            // list is rescanned, so a parameter hides a macro of its name.
            // `##` runs after replacement, so its result names no parameter.
            // Only a replacement list with parameters has any; most names
            // are read elsewhere, without the call.
            if !is_pasted && self.get_arguments().is_some() && self.handle_macro_argument(token) {
                continue;
            }
            if self.is_reading_operand() {
                // A `#` or `##` operand is not macro-replaced (C99
                // §6.10.3.1p1).
                break 'base Some(token);
            }
            // Preprocessed input is not replaced again, as GCC's
            // `-fpreprocessed` reads it: its names are the program's.
            if self.context.preprocessed_input {
                break 'base Some(token);
            }

            // C99 §6.10.3.4p2: a name met while its macro is being replaced
            // stays unreplaced, even when it is rescanned later.
            let name = token.identifier_id(self.context);
            let disabled = if is_pasted {
                self.pasted_macro_is_disabled(name)
            } else {
                self.macro_is_disabled(name)
            };
            if disabled {
                token.kind = if token.kind == PreprocessorTokenType::UniversalIdentifier {
                    PreprocessorTokenType::UnavailableUniversalIdentifier
                } else {
                    PreprocessorTokenType::UnavailableIdentifier
                };
                break 'base Some(token);
            }
            // The bulk of replacement is out of line, so that the frame of
            // this loop, which argument prescans nest, stays small.
            if let Some(token) = self.replace_macro_name(token) {
                break 'base Some(token);
            }
            // Even an empty replacement is a token before any `#` that
            // follows on the line, which therefore begins no directive
            // (C99 §6.10 paragraph 2, p. 146; PDF p. 158).
            self.last_was_newline = false;
        };
        self.generate_placeholders = false;
        self.formation = if ret.is_some() {
            formation
        } else {
            Formation::Read
        };
        self.current_is_newline = ret.is_none_or(|t| t.kind == PreprocessorTokenType::Newline);
        if self.state.as_text
            && let Some(token) = &mut ret
        {
            self.spacing.give(token);
        }
        ret
    }
}

/// Translation phases 4 through 6 over one translation unit.
///
/// C99: §5.1.1.2 paragraph 1 items 4-6, p. 10; PDF p. 22. Each preprocessing
/// token that survives phase 4 is converted to a token here as well, ahead of
/// the phase-7 analysis the parser performs.
///
/// Macro expansion working memory comes from an expansion arena. It is reset
/// at points where no expansion is active, so per-invocation data does not
/// accumulate in the preprocessing arena for the whole phase. This is the
/// chunking seam's expansion arena, at the granularity of top-level
/// expansions.
pub(crate) struct Preprocessor<'tu, 'pp> {
    /// `None` only after a caller stopped preprocessing inside an expansion.
    resting:   Option<Resting<'tu, 'pp>>,
    expansion: Bump,
    /// Where reading stopped, and the presumed source file there.
    end:       (SourcePosition, u32),
}

/// The preprocessor while it reads input: its long-lived state plus the
/// expansion state, whose memory comes from the expansion arena `'x`.
struct Expander<'c, 'tu, 'pp: 'x, 'x> {
    /// The translation context, borrowed while this expander runs.
    context:               &'c mut Context<'tu>,
    state:                 PreprocessorState<'pp>,
    /// Source and include frames remain between expansions. Macro frames
    /// share this stack until the current expansion finishes.
    tokenizer_stack:       ArenaVec<'x, TokenizerFrame<'x>>,
    tokenizer:             TokenSource<'x>,
    /// Expansion working memory, reset between top-level expansions.
    scratch:               &'x Bump,
    hash_hash_stack:       ArenaVec<'x, HashHash>,
    current_is_newline:    bool,
    /// Collect use-site hint metadata only when a language parser will consume
    /// the output.
    output_purpose:        OutputPurpose,
    last_was_newline:      bool,
    generate_placeholders: bool,
    /// C23 §6.10.4.2p3: queries in embed operands wait for limit evaluation.
    query_expansion:       QueryExpansion,
    /// The tokenizer-stack depth of the `#` or `##` operand being replaced,
    /// at which reading stops when that operand ends, or 0 outside such
    /// replacement.
    operand_fence:         usize,
    /// Argument prescan stops here without suppressing expansion within it.
    expansion_fence:       usize,
    /// The tokenizer-stack depth from which no name is macro-replaced, or 0.
    /// A `__VA_OPT__` result is substituted but not rescanned.
    verbatim_fence:        usize,
    expression_parser:     PreprocessorExpressionParser<'pp>,
    pending_parser_token:  Option<Token>,
    pending_parser_errors: ArenaVec<'pp, TranslationError<'tu>>,
    /// Where macro replacement separated the tokens, for a text of phase 4.
    spacing:               SpacingState,
    /// Parser-supplied provenance budget, checked within string concatenation
    /// as well as between completed output tokens.
    source_segment_limit:  usize,
    /// Frames pushed since the expansion arena was last reset.
    pushed_frames:         usize,
    /// The number the next argument substitution takes. Argument frames
    /// end with their expansion, so numbering restarts with each expander.
    next_substitution:     ArgumentSubstitution,
    /// How the token last read came to be.
    formation:             Formation,
    /// For each `(` that collecting a macro call shared from a replay and
    /// saw closed there, keyed by its address, how many tokens later its
    /// `)` is. A call nested in that argument then skips the group rather
    /// than reading it again.
    paren_ends:            ArenaMap<'x, usize, usize>,
}

/// How a token that phase 4 read came to be, which tells the argument
/// substitution it keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Formation {
    /// Read as it was written, or left as it was by a paste with a
    /// placemarker: the frames it was read from tell its substitution.
    Read,
    /// Left as it was by a paste with a placemarker read after the frames
    /// moved on, as `"%d"` in `a ## b` for `CAT("%d",)`, keeping the
    /// substitution it was read with. A placemarker creates no new token.
    /// C99: §6.10.3.3 paragraph 3, p. 154; PDF p. 166.
    Kept(Option<ArgumentSubstitution>),
    /// Formed by `##` from two tokens. Clang places it at the `##`
    /// expression of the replacement list, so it comes from no argument.
    /// C99: §6.10.3.3 paragraph 3, p. 154; PDF p. 166.
    Pasted,
}

// Tests.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
mod tests;
