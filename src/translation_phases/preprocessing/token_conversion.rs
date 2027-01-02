//! Conversion of preprocessing tokens into parser tokens.
//!
//! C99: translation phases 5-7, §5.1.1.2 paragraph 1 items 5-7, p. 10; PDF
//! p. 22. Phase 5 decodes the escape sequences of character constants and
//! string literals (§6.4.4.4, pp. 59-61; PDF pp. 71-73); phase 6
//! concatenates adjacent string literals (§6.4.5 paragraph 4, p. 62; PDF
//! p. 74); phase 7 converts each preprocessing token into a token, which
//! must have the lexical form of one (§6.4 paragraph 2, p. 49; PDF p. 61).
//! Identifiers become keywords where they can (§6.4.2.1 paragraph 4, p. 51;
//! PDF p. 63), and pp-numbers become integer or floating constants (§6.4.8
//! paragraph 4, p. 65; PDF p. 77).
//!
//! Source characters map to the execution character set as UTF-8: a narrow
//! literal holds UTF-8 bytes and a wide one Unicode code points. The mapping
//! is implementation-defined (§6.4.4.4 paragraph 2, p. 60; PDF p. 72).

use super::{
    Expander,
    errors::{
        PreprocessorError,
        PreprocessorErrorType,
    },
    runtime::{
        TokenizerFrame,
        TokenizerFrameType,
    },
    token::{
        CharacterTokenType,
        FloatTokenType,
        HalfConstant,
        ImaginaryIntegerKind,
        IntegerSuffix,
        IntegerTokenType,
        InterchangeFloat,
        KeywordTokenType,
        LiteralEncoding,
        LiteralId,
        LiteralUnit,
        OperatorTokenType,
        SignedIntegerLiteralType,
        StringTokenType,
        Token,
        TokenType,
        UnsignedIntegerLiteralType,
    },
};
use crate::{
    configuration::{
        CStandard,
        CompilerIdentity,
        DiagnosticGroup,
        Feature,
        RuleSet,
    },
    decimal_float::{
        Decimal,
        DecimalFormat,
    },
    float_parsing::{
        FloatRangeError,
        ParseFloatError,
        string_to_double,
        string_to_float,
        string_to_long_double,
    },
    half_precision::HalfFormat,
    translation_phases::{
        Context,
        SourceVectors,
        TranslationError,
        interface::StrExt,
        preprocessor_tokenizer::{
            PreprocessorToken,
            PreprocessorTokenType,
            PreprocessorTokenizerError,
            TokenSpacing,
        },
    },
    util::{
        bump::{
            ArenaString,
            ArenaVec,
            Bump,
        },
        packed::Packed,
        raw_bytes,
        string_cache::StringCacheId,
    },
};

impl<'pp> Expander<'_, '_, 'pp, '_> {
    /// Converts one preprocessing token into a token, or returns `None` for
    /// one that is not passed on: a new-line, a directive that `#` begins,
    /// or a token in no token's lexical form, which is diagnosed. A name
    /// whose macro was being replaced is an ordinary identifier again, since
    /// macros mean nothing after phase 4 (§6.10.3.5 paragraph 1, p. 155; PDF
    /// p. 167).
    ///
    /// C99: §6.4 paragraphs 2-3, p. 49; PDF p. 61.
    pub(super) fn map_preprocessor_token(&mut self, token: PreprocessorToken) -> Option<Token> {
        // A directive's operands are read as tokens even for a text.
        if self.state.as_text && !self.state.in_directive && spelled_only_in_text(token.kind) {
            return Some(Self::build_token(token, TokenType::Identifier));
        }
        Some(match token.kind {
            | PreprocessorTokenType::Other => {
                let character = self
                    .context
                    .string_cache
                    .at(token.contents)
                    .chars()
                    .next()
                    .expect("Other tokens contain one character");
                let source = self
                    .context
                    .first_source_vector(token.source_vectors)
                    .clone();
                self.context.preprocessor_tokenizer_error(
                    PreprocessorTokenizerError::unknown_character(source, character),
                );
                return None;
            },
            | PreprocessorTokenType::Number =>
                self.parse_number(token, IntegerRepresentation::Target),
            | PreprocessorTokenType::Newline => return None,
            | PreprocessorTokenType::Hash => {
                if matches!(
                    self.tokenizer_stack.last(),
                    Some(TokenizerFrame {
                        frame_type: TokenizerFrameType::FunctionLikeMacroInvocation { .. },
                        ..
                    })
                ) {
                    unreachable!("Handled in next_preprocessor_token");
                }
                if !self.begins_directive() {
                    // A text keeps the punctuator; a translation unit has
                    // no use for it.
                    if self.state.as_text {
                        return Some(Self::build_token(token, TokenType::Identifier));
                    }
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     PreprocessorErrorType::HashMustBeFirstCharacterOnLine,
                        source_vectors: token.source_vectors,
                    });
                    return None;
                }
                // C99 §6.10p2: expanded directive operands still end at
                // the first new-line, including within query operators.
                let in_directive = std::mem::replace(&mut self.state.in_directive, true);
                self.parse_directive(token);
                self.state.in_directive = in_directive;
                // The directive took its whole line, so the next token, a
                // `#` included, starts one, whichever directive it was.
                self.resume_at_line_start();
                return None;
            },
            | PreprocessorTokenType::GeneratedString
            | PreprocessorTokenType::WideGeneratedString => {
                let wide = token.kind == PreprocessorTokenType::WideGeneratedString;
                let spelling = self.context.string_cache.at(token.contents);
                let encoding = wide.then(|| literal_encoding(spelling)).flatten();
                let prefix_length = encoding.map_or(usize::from(wide), |e| e.prefix().len());
                let text = &spelling[prefix_length..];
                let mut units = self.state.literal_scratch.take_units();
                units.extend(text.chars().map(LiteralUnit::Character));
                let id = self.context.intern_literal(&units);
                self.state.literal_scratch.return_units(units);
                Token {
                    kind: TokenType::String(string_token_type(id, encoding, wide)),
                    ..Self::build_token(token, TokenType::Identifier)
                }
            },
            | PreprocessorTokenType::String => Token {
                kind:           TokenType::String(self.parse_string(token)),
                contents:       token.contents,
                source_vectors: token.source_vectors,
            },
            | PreprocessorTokenType::Character => Token {
                kind:           TokenType::Character(self.parse_character(token)),
                contents:       token.contents,
                source_vectors: token.source_vectors,
            },
            | PreprocessorTokenType::Identifier
            | PreprocessorTokenType::UniversalIdentifier
            | PreprocessorTokenType::UnavailableIdentifier
            | PreprocessorTokenType::UnavailableUniversalIdentifier
            | PreprocessorTokenType::Defined => {
                let contents = token.identifier_id(self.context);
                let classification =
                    KeywordTokenType::classify(contents, self.context.configuration);
                if let Some(keyword) = classification
                    && let Some(origin) = keyword.origin
                {
                    self.context.report_keyword_extension(
                        keyword.spelling,
                        origin,
                        token.source_vectors,
                    );
                }
                Token {
                    kind: classification.map_or(TokenType::Identifier, |keyword| {
                        TokenType::Keyword(keyword.kind)
                    }),
                    contents,
                    source_vectors: token.source_vectors,
                }
            },
            | PreprocessorTokenType::Plus =>
                Self::build_operator_token(token, OperatorTokenType::Plus),
            | PreprocessorTokenType::Minus =>
                Self::build_operator_token(token, OperatorTokenType::Minus),
            | PreprocessorTokenType::Asterisk =>
                Self::build_operator_token(token, OperatorTokenType::Asterisk),
            | PreprocessorTokenType::ForwardSlash =>
                Self::build_operator_token(token, OperatorTokenType::ForwardSlash),
            | PreprocessorTokenType::Percent =>
                Self::build_operator_token(token, OperatorTokenType::Percent),
            | PreprocessorTokenType::LessThanLessThan =>
                Self::build_operator_token(token, OperatorTokenType::LessThanLessThan),
            | PreprocessorTokenType::GreaterThanGreaterThan =>
                Self::build_operator_token(token, OperatorTokenType::GreaterThanGreaterThan),
            | PreprocessorTokenType::LessThan =>
                Self::build_operator_token(token, OperatorTokenType::LessThan),
            | PreprocessorTokenType::LessThanEquals =>
                Self::build_operator_token(token, OperatorTokenType::LessThanEquals),
            | PreprocessorTokenType::GreaterThan =>
                Self::build_operator_token(token, OperatorTokenType::GreaterThan),
            | PreprocessorTokenType::GreaterThanEquals =>
                Self::build_operator_token(token, OperatorTokenType::GreaterThanEquals),
            | PreprocessorTokenType::EqualsEquals =>
                Self::build_operator_token(token, OperatorTokenType::EqualsEquals),
            | PreprocessorTokenType::ExclamationMarkEquals =>
                Self::build_operator_token(token, OperatorTokenType::ExclamationMarkEquals),
            | PreprocessorTokenType::Ampersand =>
                Self::build_operator_token(token, OperatorTokenType::Ampersand),
            | PreprocessorTokenType::Caret =>
                Self::build_operator_token(token, OperatorTokenType::Caret),
            | PreprocessorTokenType::Pipe =>
                Self::build_operator_token(token, OperatorTokenType::Pipe),
            | PreprocessorTokenType::AmpersandAmpersand =>
                Self::build_operator_token(token, OperatorTokenType::AmpersandAmpersand),
            | PreprocessorTokenType::PipePipe =>
                Self::build_operator_token(token, OperatorTokenType::PipePipe),
            | PreprocessorTokenType::QuestionMark =>
                Self::build_operator_token(token, OperatorTokenType::QuestionMark),
            | PreprocessorTokenType::Colon =>
                Self::build_operator_token(token, OperatorTokenType::Colon),
            | PreprocessorTokenType::SemiColon =>
                Self::build_operator_token(token, OperatorTokenType::Semicolon),
            | PreprocessorTokenType::OpeningParenthesis =>
                Self::build_operator_token(token, OperatorTokenType::OpeningParenthesis),
            | PreprocessorTokenType::ClosingParenthesis =>
                Self::build_operator_token(token, OperatorTokenType::ClosingParenthesis),
            | PreprocessorTokenType::OpeningSquareBracket =>
                Self::build_operator_token(token, OperatorTokenType::OpeningSquareBracket),
            | PreprocessorTokenType::ClosingSquareBracket =>
                Self::build_operator_token(token, OperatorTokenType::ClosingSquareBracket),
            | PreprocessorTokenType::OpeningCurlyBrace =>
                Self::build_operator_token(token, OperatorTokenType::OpeningCurlyBrace),
            | PreprocessorTokenType::ClosingCurlyBrace =>
                Self::build_operator_token(token, OperatorTokenType::ClosingCurlyBrace),
            | PreprocessorTokenType::Period =>
                Self::build_operator_token(token, OperatorTokenType::Period),
            | PreprocessorTokenType::Arrow =>
                Self::build_operator_token(token, OperatorTokenType::Arrow),
            | PreprocessorTokenType::PlusPlus =>
                Self::build_operator_token(token, OperatorTokenType::PlusPlus),
            | PreprocessorTokenType::MinusMinus =>
                Self::build_operator_token(token, OperatorTokenType::MinusMinus),
            | PreprocessorTokenType::AsteriskEquals =>
                Self::build_operator_token(token, OperatorTokenType::AsteriskEquals),
            | PreprocessorTokenType::ForwardSlashEquals =>
                Self::build_operator_token(token, OperatorTokenType::ForwardSlashEquals),
            | PreprocessorTokenType::PercentEquals =>
                Self::build_operator_token(token, OperatorTokenType::PercentEquals),
            | PreprocessorTokenType::PlusEquals =>
                Self::build_operator_token(token, OperatorTokenType::PlusEquals),
            | PreprocessorTokenType::MinusEquals =>
                Self::build_operator_token(token, OperatorTokenType::MinusEquals),
            | PreprocessorTokenType::LessThanLessThanEquals =>
                Self::build_operator_token(token, OperatorTokenType::LessThanLessThanEquals),
            | PreprocessorTokenType::GreaterThanGreaterThanEquals =>
                Self::build_operator_token(token, OperatorTokenType::GreaterThanGreaterThanEquals),
            | PreprocessorTokenType::AmpersandEquals =>
                Self::build_operator_token(token, OperatorTokenType::AmpersandEquals),
            | PreprocessorTokenType::CaretEquals =>
                Self::build_operator_token(token, OperatorTokenType::CaretEquals),
            | PreprocessorTokenType::PipeEquals =>
                Self::build_operator_token(token, OperatorTokenType::PipeEquals),
            | PreprocessorTokenType::Equals =>
                Self::build_operator_token(token, OperatorTokenType::Equals),
            | PreprocessorTokenType::Comma =>
                Self::build_operator_token(token, OperatorTokenType::Comma),
            | PreprocessorTokenType::Tilde =>
                Self::build_operator_token(token, OperatorTokenType::Tilde),
            | PreprocessorTokenType::ExclamationMark =>
                Self::build_operator_token(token, OperatorTokenType::ExclamationMark),
            | PreprocessorTokenType::Ellipsis =>
                Self::build_operator_token(token, OperatorTokenType::Ellipsis),
            // `##` is a punctuator (C99 §6.4.6p1) that only replacement
            // lists give a meaning (§6.10.3.3).
            | PreprocessorTokenType::HashHash => {
                let error_type = if matches!(
                    self.tokenizer_stack.last(),
                    Some(TokenizerFrame {
                        frame_type: TokenizerFrameType::FunctionLikeMacroArgument { .. }
                            | TokenizerFrameType::FunctionLikeMacroInvocation { .. }
                            | TokenizerFrameType::ObjectLikeMacroInvocation { .. },
                        ..
                    })
                ) {
                    PreprocessorErrorType::CannotUseHashHashAfterFunctionLikeMacroCall
                } else {
                    PreprocessorErrorType::HashHashUsedOutsideOfMacro
                };
                self.context.preprocessor_error(PreprocessorError {
                    error_type,
                    source_vectors: token.source_vectors,
                });
                return None;
            },

            | PreprocessorTokenType::Placeholder | PreprocessorTokenType::Whitespace => {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::UnexpectedTokenAtPhase7(token.kind),
                    source_vectors: token.source_vectors,
                });
                return None;
            },
        })
    }

    /// Whether the `#` just read begins a directive: it is the first token
    /// of a line of a source file. A `#` elsewhere on a line, or one that a
    /// macro's replacement produced even at the start of a line, is an
    /// ordinary punctuator.
    ///
    /// C99: §6.10 paragraph 2, p. 146; PDF p. 158; §6.10.3.4 paragraph 3,
    /// p. 155; PDF p. 167.
    fn begins_directive(&self) -> bool {
        self.last_was_newline
            && matches!(
                self.tokenizer_stack.last(),
                Some(TokenizerFrame {
                    frame_type: TokenizerFrameType::SourceFile { .. },
                    ..
                })
            )
    }

    /// Joins `first` with the string literals that follow it. The result is
    /// wide if any part is. Escapes were decoded per literal beforehand, so
    /// `"\x12" "3"` holds two characters.
    ///
    /// C99: §6.4.5 paragraph 4, p. 62; PDF p. 74, and paragraph 7, p. 63;
    /// PDF p. 75.
    pub(super) fn concatenate_adjacent_strings(&mut self, first: Token) -> Token {
        let TokenType::String(first_kind) = first.kind else {
            return first;
        };
        let mut wide = matches!(first_kind, StringTokenType::WideString(_));
        let mut encoding = if let StringTokenType::EncodedString(_, e) = first_kind {
            Some(e)
        } else {
            None
        };
        let first_contents = match first_kind {
            | StringTokenType::String(contents)
            | StringTokenType::WideString(contents)
            | StringTokenType::EncodedString(contents, _) => contents,
        };
        // Most literals stand alone: fill the reused builders only after
        // adjacency.
        let mut builder: Option<LiteralBuilder<'pp>> = None;

        loop {
            // Diagnostics reported while reading the next token stay after
            // the ones already pending.
            let existing_errors = self.context.pending_queue_length();
            let next = self.next_parser_token();

            if self.context.source_segment_count() > self.source_segment_limit {
                self.pending_parser_token = next;
                self.pending_parser_errors
                    .extend(self.context.split_off_pending_errors(existing_errors));
                break;
            }

            let Some(next) = next else {
                self.pending_parser_errors
                    .extend(self.context.split_off_pending_errors(existing_errors));
                break;
            };
            let TokenType::String(next_kind) = next.kind else {
                self.pending_parser_token = Some(next);
                self.pending_parser_errors
                    .extend(self.context.split_off_pending_errors(existing_errors));
                break;
            };
            let next_encoding = if let StringTokenType::EncodedString(_, e) = next_kind {
                Some(e)
            } else {
                None
            };
            if (encoding.is_some() && next_encoding.is_some() && encoding != next_encoding)
                || (wide && next_encoding.is_some())
                || (encoding.is_some() && matches!(next_kind, StringTokenType::WideString(_)))
            {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::LanguageConstraint(
                        "incompatible string literal encoding prefixes",
                    ),
                    source_vectors: next.source_vectors,
                });
            }
            encoding = encoding.or(next_encoding);
            let next_contents = match next_kind {
                | StringTokenType::EncodedString(contents, _)
                | StringTokenType::String(contents) => contents,
                | StringTokenType::WideString(contents) => {
                    wide = true;
                    contents
                },
            };
            let builder = builder.get_or_insert_with(|| {
                let mut builder = self.state.literal_scratch.take_builder();
                builder
                    .units
                    .extend_from_slice(self.context.literal_units(first_contents));
                builder.sources.push(first.source_vectors);
                if matches!(first_kind, StringTokenType::String(_))
                    && holds_raw_bytes(self.context, first.contents)
                {
                    builder.raw.push(first.source_vectors);
                }
                builder
                    .spelling
                    .push_str(self.context.string_cache.at(first.contents));
                builder
            });
            builder
                .units
                .extend_from_slice(self.context.literal_units(next_contents));
            builder.sources.push(next.source_vectors);
            if matches!(next_kind, StringTokenType::String(_))
                && holds_raw_bytes(self.context, next.contents)
            {
                builder.raw.push(next.source_vectors);
            }
            builder.spelling.push(' ');
            builder
                .spelling
                .push_str(self.context.string_cache.at(next.contents));
        }

        let Some(builder) = builder else {
            return first;
        };
        if wide || encoding.is_some() {
            let wide = wide || encoding != Some(LiteralEncoding::Utf8);
            for &source_vectors in &builder.raw {
                Self::report_joined_raw_bytes(self.context, source_vectors, wide);
            }
        }
        let contents = self.context.intern_literal(&builder.units);
        let token = Token {
            kind:           TokenType::String(string_token_type(contents, encoding, wide)),
            contents:       self.context.string_cache.intern(&*builder.spelling),
            source_vectors: self.context.merge_vector_list(&builder.sources),
        };
        self.state.literal_scratch.return_builder(builder);
        token
    }
}

/// Storage that string-literal conversion reuses, kept with the
/// preprocessor's long-lived state so that converting a literal leaves
/// nothing behind.
pub(super) struct LiteralScratch<'pp> {
    arena:   &'pp Bump,
    /// The units of the literal being decoded.
    units:   ArenaVec<'pp, LiteralUnit>,
    /// A spare builder for adjacent-literal concatenation.
    builder: Option<LiteralBuilder<'pp>>,
}

/// The integer representation an integer constant is typed against.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum IntegerRepresentation {
    /// Translation phase 7 using the configured target scalar widths.
    ///
    /// C99: the widths are implementation-defined (§5.2.4.2.1 paragraph 1,
    /// pp. 21-22; PDF pp. 33-34).
    Target,
    /// An `#if` or `#elif` expression, where every signed type acts as
    /// `intmax_t` and every unsigned type as `uintmax_t`, here 64 bits. So
    /// `0xFFFFFFFF` is a signed, positive `int` there although it is
    /// `unsigned int` in phase 7.
    ///
    /// C99: §6.10.1 paragraph 4 and footnote 145, p. 148; PDF p. 160.
    IntMax,
}

/// A type an integer constant can have.
///
/// C99: §6.4.4.1 paragraph 5, pp. 55-56; PDF pp. 67-68.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum IntegerConstantType {
    Int,
    UnsignedInt,
    Long,
    UnsignedLong,
    LongLong,
    UnsignedLongLong,
}

/// One concatenation of adjacent string literals in progress.
struct LiteralBuilder<'pp> {
    units:    ArenaVec<'pp, LiteralUnit>,
    sources:  ArenaVec<'pp, SourceVectors>,
    /// The unprefixed literals that hold bytes of malformed UTF-8.
    raw:      ArenaVec<'pp, SourceVectors>,
    spelling: ArenaString<'pp>,
}

impl<'tu> Expander<'_, 'tu, '_, '_> {
    /// Converts a pp-number into an integer or floating constant, which then
    /// acquires its type and value.
    ///
    /// C99: §6.4.8 paragraph 4, p. 65; PDF p. 77; the forms are those of
    /// §6.4.4.1 paragraph 1, pp. 54-55; PDF pp. 66-67, and §6.4.4.2
    /// paragraph 1, p. 57; PDF p. 69.
    ///
    /// Integer constants are typed under `representation`: phase 7 uses
    /// [`IntegerRepresentation::Target`] and `#if` evaluation
    /// [`IntegerRepresentation::IntMax`].
    pub(super) fn parse_number(
        &mut self,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        let contents = self.context.string_cache.at(token.contents);
        let spelling = contents.trim_end_matches('\0');
        let imaginary = match spelling.as_bytes() {
            // An integer's imaginary letter may stand anywhere among its
            // suffix letters (`1ill`, `1uil`, `2LLj`).
            | _ if let Some(letter) = integer_imaginary(spelling) => match letter {
                | IntegerImaginary::At(index) => Some(index),
                | IntegerImaginary::JoinsLongs => None,
            },
            | [.., b'i' | b'I' | b'j' | b'J'] => Some(spelling.len() - 1),
            // Joined to a hexadecimal integer, an `f` suffix would read as a
            // digit; an integer takes no `f` suffix (C99 §6.4.4.1p1).
            | [.., b'i' | b'I' | b'j' | b'J', b'f' | b'F']
                if (spelling.starts_with("0x") || spelling.starts_with("0X"))
                    && !spelling.contains(['p', 'P']) =>
                None,
            // GNU imaginary and binary128 suffixes extend C99 §6.4.4.2p1;
            // either suffix order preserves the real component's precision.
            | [
                ..,
                b'i' | b'I' | b'j' | b'J',
                b'f' | b'F' | b'l' | b'L' | b'q' | b'Q',
            ] => Some(spelling.len() - 2),
            // GCC and Clang also take an imaginary suffix before an
            // interchange one (`1.0if16`, GCC's `2.0jf64x`).
            | _ => half_suffix(contents)
                .map(|(_, length)| length)
                .or_else(|| interchange_suffix(contents).map(|(_, length)| length))
                .and_then(|length| spelling.len().checked_sub(length + 1))
                .filter(|&index| matches!(spelling.as_bytes()[index], b'i' | b'I' | b'j' | b'J')),
        };
        if self
            .context
            .configuration
            .accepts(Feature::ImaginaryConstants)
            && let Some(index) = imaginary
        {
            let mut real = ArenaString::new_in(self.scratch);
            real.push_str(&spelling[..index]);
            real.push_str(&spelling[index + 1..]);
            real.push('\0');
            let real_contents = self.context.string_cache.intern(&*real);
            let queued = self.context.pending_queue_length();
            self.context.report_extension(
                Feature::ImaginaryConstants,
                "imaginary constant",
                token.source_vectors,
            );
            // An invalid constant reports only its error, as both
            // compilers do.
            let reported = (self.context.pending_queue_length() > queued).then_some(queued);
            let errors_from = self.context.pending_queue_length();
            let real_token = self.parse_plain_number(
                PreprocessorToken {
                    spacing: TokenSpacing::NONE,
                    contents: real_contents,
                    ..token
                },
                representation,
            );
            let kind = match real_token.kind {
                | TokenType::Float(FloatTokenType::Float(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat(v)),
                | TokenType::Float(FloatTokenType::Double(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryDouble(v)),
                | TokenType::Float(FloatTokenType::Float128(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat128(v)),
                | TokenType::Float(FloatTokenType::LongDouble(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryLongDouble(v)),
                | TokenType::Float(FloatTokenType::LongDouble128(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryLongDouble128(v)),
                | TokenType::Float(FloatTokenType::Float16(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat16(v)),
                | TokenType::Float(FloatTokenType::Float32(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat32(v)),
                | TokenType::Float(FloatTokenType::Float64(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat64(v)),
                | TokenType::Float(FloatTokenType::Float32x(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat32x(v)),
                | TokenType::Float(FloatTokenType::Float64x(v)) =>
                    TokenType::Float(FloatTokenType::ImaginaryFloat64x(v)),
                // GCC's complex `__bf16` has no name, and bcc no such type;
                // GCC has no imaginary decimal constant (`1.0ddi`).
                | TokenType::Float(
                    FloatTokenType::BFloat16(_)
                    | FloatTokenType::Decimal32(_)
                    | FloatTokenType::Decimal64(_)
                    | FloatTokenType::Decimal128(_),
                ) => {
                    if let Some(index) = reported {
                        self.context.withdraw_pending_error(index);
                    }
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     PreprocessorErrorType::InvalidDecimalFloatLiteral,
                        source_vectors: token.source_vectors,
                    });
                    real_token.kind
                },
                | TokenType::Integer(v) => {
                    let component = match v {
                        | IntegerTokenType::Int(_) => ImaginaryIntegerKind::Int,
                        | IntegerTokenType::Long(_) => ImaginaryIntegerKind::Long,
                        | IntegerTokenType::LongLong(_) => ImaginaryIntegerKind::LongLong,
                        | IntegerTokenType::UnsignedInt(_) => ImaginaryIntegerKind::UnsignedInt,
                        | IntegerTokenType::UnsignedLong(_) => ImaginaryIntegerKind::UnsignedLong,
                        | _ => ImaginaryIntegerKind::UnsignedLongLong,
                    };
                    TokenType::Integer(IntegerTokenType::Imaginary(
                        Packed::new(
                            u64::try_from(i128::from(v))
                                .expect("integer constant magnitudes fit u64"),
                        ),
                        component,
                    ))
                },
                | kind => kind,
            };
            if let Some(index) = reported
                && self.context.preprocessing_error_since(errors_from)
            {
                self.context.withdraw_pending_error(index);
            }
            return Self::build_token(token, kind);
        }
        self.parse_plain_number(token, representation)
    }

    /// Converts the real component without recursively stripping imaginary
    /// suffixes. C99: §6.4.4.1-2, pp. 54-58; PDF pp. 66-70.
    fn parse_plain_number(
        &mut self,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        let contents = self.context.string_cache.at(token.contents);
        let is_hex = contents.starts_with("0x") || contents.starts_with("0X");
        let is_binary = contents.starts_with("0b") || contents.starts_with("0B");
        let prefixed_octal = contents.starts_with("0o") || contents.starts_with("0O");
        if prefixed_octal && self.context.configuration.accepts(Feature::OctalPrefix) {
            _ = self.context.report_pre_c2y_compat(
                Some(Feature::OctalPrefix),
                "0o",
                token.source_vectors,
            );
            return self.parse_integer_radix(
                8,
                2,
                PreprocessorErrorType::InvalidOctalIntegerLiteral,
                token,
                representation,
            );
        }
        let is_octal = contents.starts_with('0') && !is_hex && !is_binary;
        if is_hex {
            if contents.contains(['.', 'p', 'P']) {
                self.context.report_extension(
                    Feature::HexFloats,
                    "hexadecimal floating constant",
                    token.source_vectors,
                );
                self.parse_hexadecimal_float(token)
            } else {
                self.parse_hexadecimal_integer(token, representation)
            }
        } else if is_binary
            && self.context.configuration.compiler_identity() == CompilerIdentity::Tcc
            && contents.contains(['.', 'p', 'P'])
            && let Some(hexadecimal) = binary_float_as_hexadecimal(contents, self.scratch)
        {
            // TCC's binary floating constant, `0b1.01p3`, is the hexadecimal
            // constant with the same bits.
            let contents = self.context.string_cache.intern(hexadecimal.as_str());
            self.parse_hexadecimal_float(PreprocessorToken { contents, ..token })
        } else if is_binary {
            if self.context.configuration.accepts(Feature::BinaryConstants) {
                self.context.report_extension(
                    Feature::BinaryConstants,
                    "binary integer constant",
                    token.source_vectors,
                );
            } else {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::InvalidBinaryIntegerLiteral,
                    source_vectors: token.source_vectors,
                });
            }
            self.parse_binary_integer(token, representation)
        } else if contents.contains(['.', 'e', 'E']) {
            self.parse_decimal_float(token)
        } else if is_octal {
            self.parse_octal_integer(token, representation)
        } else {
            self.parse_decimal_integer(token, representation)
        }
    }

    pub(super) fn parse_character(&mut self, token: PreprocessorToken) -> CharacterTokenType {
        self.check_literal_closed(token);
        let mut units = self.state.literal_scratch.take_units();
        let had_escape_error = Self::eval_escape_sequences(self.context, token, &mut units);
        let wide = self
            .context
            .string_cache
            .at(token.contents)
            .starts_with('L');
        _ = self.context.intern_literal(&units);
        let character = if let Some(encoding) =
            literal_encoding(self.context.string_cache.at(token.contents))
        {
            let value = units.first().map_or(0, |unit| match *unit {
                | LiteralUnit::Character(c) => u32::from(c),
                | LiteralUnit::Numeric(v) => v,
            });
            let max = match encoding {
                | LiteralEncoding::Utf8 if matches!(units.first(), Some(LiteralUnit::Numeric(_))) =>
                    255,
                | LiteralEncoding::Utf8 => 127,
                | LiteralEncoding::Utf16 => 65535,
                | LiteralEncoding::Utf32
                    if matches!(units.first(), Some(LiteralUnit::Numeric(_))) =>
                    u32::MAX,
                | LiteralEncoding::Utf32 => 0x0010_FFFF,
            };
            if (units.len() != 1 && (!units.is_empty() || !had_escape_error)) || value > max {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::LanguageConstraint(
                        "character constant must encode exactly one code unit",
                    ),
                    source_vectors: token.source_vectors,
                });
            }
            CharacterTokenType::EncodedChar(value, encoding)
        } else {
            Self::character_value(self.context, token, &units, wide, had_escape_error)
        };
        self.state.literal_scratch.return_units(units);
        character
    }

    /// Decodes a character or wide string literal.
    ///
    /// C99: §6.4.5 paragraphs 1-3, p. 62; PDF p. 74.
    fn parse_string(&mut self, token: PreprocessorToken) -> StringTokenType {
        self.check_literal_closed(token);
        let mut units = self.state.literal_scratch.take_units();
        _ = Self::eval_escape_sequences(self.context, token, &mut units);
        let cached_contents = self.context.intern_literal(&units);
        self.state.literal_scratch.return_units(units);
        let spelling = self.context.string_cache.at(token.contents);
        string_token_type(
            cached_contents,
            literal_encoding(spelling),
            spelling.starts_with('L'),
        )
    }

    /// Rejects a literal that a text of phase 4 kept unclosed
    /// ([`Context::phase_four_text`]) once a directive reads it as a
    /// literal, as GCC and Clang do; the lexer closes it otherwise.
    /// C99: §6.4.4.4 paragraph 1, p. 59; PDF p. 71; §6.4.5 paragraph 1,
    /// p. 62; PDF p. 74.
    fn check_literal_closed(&mut self, token: PreprocessorToken) {
        if !self.state.as_text {
            return;
        }
        let spelling = self.context.string_cache.at(token.contents);
        let Some(open) = spelling.find(['"', '\'']) else {
            return;
        };
        let quote = spelling.as_bytes()[open];
        let mut bytes = spelling.as_bytes()[open + 1..].iter();
        while let Some(&byte) = bytes.next() {
            if byte == b'\\' {
                _ = bytes.next();
            } else if byte == quote {
                return;
            }
        }
        let source = self
            .context
            .first_source_vector(token.source_vectors)
            .clone();
        self.context
            .preprocessor_tokenizer_error(PreprocessorTokenizerError::unclosed_literal(
                source, quote,
            ));
    }

    /// Appends the units `token` spells to `units`, which start empty, and
    /// returns whether an escape sequence was invalid.
    ///
    /// C99: phase 5, §5.1.1.2 paragraph 1 item 5, p. 10; PDF p. 22, and
    /// `escape-sequence`, §6.4.4.4 paragraphs 1 and 3-8, pp. 59-60; PDF
    /// pp. 71-72. An octal escape takes at most three digits and a hex escape
    /// all that follow (paragraph 7). A narrow octal or hex escape must fit
    /// in an 8-bit `unsigned char` (paragraph 9, p. 61; PDF p. 73), and a
    /// wide one in 32 bits. A universal character name needs exactly 4 or 8
    /// digits and must not name a surrogate or a character below U+00A0 other
    /// than `$`, `@`, and `` ` `` (§6.4.3 paragraphs 1-2, p. 53; PDF p. 65).
    /// Any other character after `\` requires a diagnostic (footnote 65,
    /// p. 60; PDF p. 72): GNU `\e` and `\E` are ESC, an extension (GCC
    /// manual, "The Character ESC in Constants"), and any other stands for
    /// itself after an `unknown-escape-sequence` warning, as in GCC and
    /// Clang.
    fn eval_escape_sequences(
        context: &mut Context<'_>,
        token: PreprocessorToken,
        units: &mut ArenaVec<'_, LiteralUnit>,
    ) -> bool {
        let string = context.string_cache.at(token.contents);
        let prefix = string.find(['"', '\'']).unwrap_or(0);
        let wide = prefix != 0 && !string.starts_with("u8");
        // The largest value a numeric escape may give one code unit of the
        // literal's element type: C99 §6.4.4.4p9, p. 61; PDF p. 73, with
        // C11's 16-bit `u` literals.
        let max_escape = if (string.starts_with('u') && !string.starts_with("u8"))
            || (string.starts_with('L') && context.configuration.layout().wide_utf16())
        {
            65535
        } else if wide {
            u32::MAX
        } else {
            255
        };
        let mut index = prefix + 1;
        let quote = string.as_bytes().get(index - 1).copied();
        let end = if string.len() > index && string.as_bytes().last().copied() == quote {
            string.len() - 1
        } else {
            string.len()
        };
        let mut failed = false;
        let mut escape_character = false;
        let mut delimited = false;
        let mut kept_bytes = false;
        while index < end {
            let c = string[index..].chars().next().unwrap();
            index += c.len_utf8();
            if c != '\\' {
                // A byte of malformed UTF-8 stays a byte, as one numeric
                // escape is, which fits every element type.
                if context.raw_source_bytes
                    && let Some(byte) = raw_bytes::raw_byte(c)
                {
                    kept_bytes = true;
                    units.push(LiteralUnit::Numeric(u32::from(byte)));
                } else {
                    units.push(LiteralUnit::Character(c));
                }
                continue;
            }
            let mut error = None;
            let unit = if index == end {
                error = Some(PreprocessorErrorType::UnterminatedEscapeSequence);
                None
            } else {
                let c = string[index..].chars().next().unwrap();
                index += c.len_utf8();
                match c {
                    | 'a' => Some(LiteralUnit::Character('\x07')),
                    | 'b' => Some(LiteralUnit::Character('\x08')),
                    | 'f' => Some(LiteralUnit::Character('\x0c')),
                    | 'n' => Some(LiteralUnit::Character('\n')),
                    | 'r' => Some(LiteralUnit::Character('\r')),
                    | 't' => Some(LiteralUnit::Character('\t')),
                    | 'v' => Some(LiteralUnit::Character('\x0b')),
                    | '\'' | '"' | '?' | '\\' => Some(LiteralUnit::Character(c)),
                    | 'e' | 'E' => {
                        escape_character = true;
                        Some(LiteralUnit::Character('\x1b'))
                    },
                    | 'x' | 'o'
                        if string.as_bytes().get(index) == Some(&b'{')
                            && context.configuration.accepts(Feature::DelimitedEscapes) =>
                    {
                        delimited = true;
                        index += 1;
                        let radix = if c == 'x' { 16 } else { 8 };
                        let mut value = Some(0u32);
                        let mut count = 0;
                        while index < end {
                            let Some(digit) = string.as_bytes()[index]
                                .is_ascii()
                                .then(|| char::from(string.as_bytes()[index]).to_digit(radix))
                                .flatten()
                            else {
                                break;
                            };
                            value = value
                                .and_then(|v| v.checked_mul(radix))
                                .and_then(|v| v.checked_add(digit));
                            count += 1;
                            index += 1;
                        }
                        if count == 0 || string.as_bytes().get(index) != Some(&b'}') {
                            error = Some(PreprocessorErrorType::LanguageConstraint(
                                "invalid delimited escape sequence",
                            ));
                            None
                        } else {
                            index += 1;
                            if let Some(value) = value.filter(|v| *v <= max_escape) {
                                Some(LiteralUnit::Numeric(value))
                            } else {
                                error = Some(PreprocessorErrorType::LanguageConstraint(
                                    "delimited escape sequence is too large",
                                ));
                                None
                            }
                        }
                    },
                    | 'x' | '0'..='7' => {
                        let hex = c == 'x';
                        let radix = if hex { 16 } else { 8 };
                        let mut count = usize::from(!hex);
                        let mut value = Some(if hex { 0u32 } else { c.to_digit(8).unwrap() });
                        while index < end && (hex || count < 3) {
                            let Some(digit) = string[index..]
                                .chars()
                                .next()
                                .and_then(|c| c.to_digit(radix))
                            else {
                                break;
                            };
                            index += 1;
                            count += 1;
                            value = value
                                .and_then(|value| value.checked_mul(radix))
                                .and_then(|value| value.checked_add(digit));
                        }
                        if count == 0 {
                            error = Some(PreprocessorErrorType::InvalidHexEscapeSequence);
                            None
                        } else if let Some(value) = value.filter(|value| *value <= max_escape) {
                            Some(LiteralUnit::Numeric(value))
                        } else {
                            error = Some(if hex {
                                PreprocessorErrorType::HexEscapeSequenceTooLarge
                            } else {
                                PreprocessorErrorType::OctalEscapeSequenceTooLarge
                            });
                            None
                        }
                    },
                    | 'u' | 'U' => {
                        let required = if c == 'u' { 4 } else { 8 };
                        let mut count = 0;
                        let mut value = 0u32;
                        while count < required && index < end {
                            let Some(digit) =
                                string[index..].chars().next().and_then(|c| c.to_digit(16))
                            else {
                                break;
                            };
                            value = value * 16 + digit;
                            index += 1;
                            count += 1;
                        }
                        if count != required {
                            error = Some(if c == 'u' {
                                PreprocessorErrorType::SmallUnicodeEscapeSequenceTooShort
                            } else {
                                PreprocessorErrorType::LargeUnicodeEscapeSequenceTooSmall
                            });
                            None
                        } else if let Some(character) = char::from_u32(value).filter(|_| {
                            // C23 §6.4.3p2, p. 56; PDF p. 69 permits basic
                            // and control characters inside literals.
                            context.configuration.standard() >= CStandard::C23
                                || value >= 0xA0
                                || matches!(value, 0x24 | 0x40 | 0x60)
                        }) {
                            Some(LiteralUnit::Character(character))
                        } else {
                            error = Some(if c == 'u' {
                                PreprocessorErrorType::InvalidSmallUnicodeEscapeSequence
                            } else {
                                PreprocessorErrorType::InvalidLargeUnicodeEscapeSequence
                            });
                            None
                        }
                    },
                    // An unknown escape stands for its character, as in GCC
                    // and Clang, which warn (C99 §6.11.4p1 reserves the
                    // lowercase letters and leaves others to extensions).
                    | _ => {
                        if context
                            .group_severity(
                                DiagnosticGroup::UnknownEscapeSequence,
                                token.source_vectors,
                            )
                            .is_some()
                        {
                            let classified = context.pragma_classification(
                                DiagnosticGroup::UnknownEscapeSequence,
                                token.source_vectors,
                            );
                            Context::raw_classified_preprocessor_error(
                                &mut context.pending_errors,
                                classified,
                                PreprocessorError {
                                    error_type:     PreprocessorErrorType::UnknownEscapeSequence(c),
                                    source_vectors: token.source_vectors,
                                },
                            );
                        }
                        Some(LiteralUnit::Character(c))
                    },
                }
            };
            if let Some(unit) = unit {
                units.push(unit);
            }
            if let Some(error_type) = error {
                failed = true;
                Context::raw_preprocessor_error(
                    &mut context.pending_errors,
                    PreprocessorError {
                        error_type,
                        source_vectors: token.source_vectors,
                    },
                );
            }
        }
        if escape_character {
            context.report_extension(
                Feature::EscapeCharacter,
                "\\e escape sequence",
                token.source_vectors,
            );
        }
        if delimited {
            _ = context.report_pre_c2y_compat(
                Some(Feature::DelimitedEscapes),
                "delimited escape sequence",
                token.source_vectors,
            );
        }
        if kept_bytes {
            failed |= Self::report_raw_bytes(context, token, prefix != 0, wide, quote);
        }
        failed
    }

    /// Reports the bytes of malformed UTF-8 in a literal as the identity's
    /// compiler does, and returns whether that was an error. GCC and Clang
    /// keep them in an unprefixed literal; Clang warns there and rejects
    /// every prefixed literal, and GCC accepts `u8` ones too but cannot
    /// convert them to the wide encodings.
    /// C99: phase 1, §5.1.1.2 paragraph 1, p. 10; PDF p. 22; C11: §6.4.5
    /// paragraph 6, p. 71; PDF p. 89.
    fn report_raw_bytes(
        context: &mut Context<'_>,
        token: PreprocessorToken,
        prefixed: bool,
        wide: bool,
        quote: Option<u8>,
    ) -> bool {
        let error_type = match context.configuration.source_encoding_rules() {
            | RuleSet::Clang => PreprocessorErrorType::IllegalCharacterEncoding {
                character: quote == Some(b'\''),
                prefixed,
            },
            | RuleSet::Gcc if wide => PreprocessorErrorType::UnconvertibleSourceCharacter,
            | RuleSet::Gcc => return false,
        };
        let error = prefixed;
        if error
            || context
                .group_severity(DiagnosticGroup::InvalidSourceEncoding, token.source_vectors)
                .is_some()
        {
            context.preprocessor_error(PreprocessorError {
                error_type,
                source_vectors: token.source_vectors,
            });
        }
        error
    }

    /// Reports an unprefixed literal holding bytes of malformed UTF-8 that
    /// joins a prefixed one, whose prefix it takes (C11 §6.4.5p5): Clang
    /// turns the piece's warning into the prefixed literal's error, and GCC
    /// cannot convert the bytes to a wide encoding.
    /// C11: §6.4.5 paragraph 5, p. 71; PDF p. 89.
    fn report_joined_raw_bytes(
        context: &mut Context<'_>,
        source_vectors: SourceVectors,
        wide: bool,
    ) {
        let error_type = match context.configuration.source_encoding_rules() {
            | RuleSet::Clang => PreprocessorErrorType::IllegalCharacterEncoding {
                character: false,
                prefixed:  true,
            },
            | RuleSet::Gcc if wide => PreprocessorErrorType::UnconvertibleSourceCharacter,
            | RuleSet::Gcc => return,
        };
        // The warning may wear a pragma's classification, which the error it
        // becomes does not keep.
        let warning = context.pending_errors.iter_mut().rev().find(|error| {
            matches!(
                error.unclassified(),
                TranslationError::Preprocessing(PreprocessorError {
                    error_type: PreprocessorErrorType::IllegalCharacterEncoding {
                        prefixed: false,
                        ..
                    },
                    source_vectors: warned,
                }) if *warned == source_vectors
            )
        });
        let error = PreprocessorError {
            error_type,
            source_vectors,
        };
        if let Some(warning) = warning {
            *warning = TranslationError::Preprocessing(error);
        } else {
            Context::raw_preprocessor_error(&mut context.pending_errors, error);
        }
    }

    /// A `wb` or `uwb` constant whose magnitude needs more than 64 bits:
    /// its type is the narrowest bit-precise type that holds it, with a
    /// sign bit for `wb`; `None` when that is wider than `BITINT_MAXWIDTH`,
    /// which leaves the constant too large, as GCC and Clang report it.
    /// C23: §6.4.4.2 paragraphs 2 and 6, pp. 63-64; PDF pp. 76-77.
    fn wide_bit_int(&mut self, token: PreprocessorToken, unsigned: bool) -> Option<Token> {
        let spelling = self.context.string_cache.at(token.contents);
        // At most four bits per digit, plus a limb of slack.
        let limbs = spelling.len() / 16 + 2;
        let magnitude = self
            .context
            .tu_arena()
            .alloc_slice_fill_iter(std::iter::repeat_n(0_u64, limbs));
        bit_precise_magnitude(spelling, magnitude);
        let length = magnitude
            .iter()
            .rposition(|&limb| limb != 0)
            .map_or(0, |top| {
                64 * top as u64 + u64::from(64 - magnitude[top].leading_zeros())
            });
        let width = length + u64::from(!unsigned);
        if width > self.context.configuration.bit_int_max_width() {
            return None;
        }
        Some(Self::build_token(
            token,
            TokenType::Integer(IntegerTokenType::WideBitInt(
                token.contents,
                u32::try_from(width).ok()?,
                unsigned,
            )),
        ))
    }

    /// Converts an integer pp-number in `radix`, giving it the first type of
    /// the list for its radix and suffix that holds the value under
    /// `representation`.
    ///
    /// C99: §6.4.4.1 paragraphs 1-6, pp. 54-56; PDF pp. 66-68. A value beyond
    /// 64 bits is an error, and its wrapped value is typed without further
    /// diagnostics.
    ///
    /// A decimal constant without `u` that no type in its list can represent
    /// has no type under paragraph 6, p. 56; PDF p. 68, since there are no
    /// extended integer types here. It is given `unsigned long long`, as
    /// Clang does, with a warning, whichever of `l` or `ll` it carries.
    ///
    /// TCC 0.9.27 warns instead of either diagnostic and keeps the wrapped
    /// value, which it types `unsigned long` in the second case unless the
    /// constant asks for `long long` (`parse_number` in `tccpp.c`).
    ///
    /// The widening warnings, for a constant that leaves `int` for `long` or
    /// `unsigned int` for `unsigned long`, flag valid code and are not
    /// required by C99.
    #[inline(always)]
    fn parse_integer_radix(
        &mut self,
        radix: u32,
        start_index: usize,
        invalid_integer_literal_error: PreprocessorErrorType<'tu>,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        let target = self.context.configuration.target().layout();
        let mut index = start_index;
        let (result, did_overflow) = {
            let contents = self.context.string_cache.at(token.contents);
            let mut result = 0u64;
            let mut did_overflow = false;
            loop {
                if contents.as_bytes().get(index) == Some(&b'\'')
                    && self.context.configuration.accepts(Feature::DigitSeparators)
                    && (index > start_index || (radix == 8 && start_index == 1 && index == 1))
                    && contents
                        .char_at(index - 1)
                        .and_then(|c| c.to_digit(radix))
                        .is_some()
                    && contents
                        .char_at(index + 1)
                        .and_then(|c| c.to_digit(radix))
                        .is_some()
                {
                    index += 1;
                }
                let Some(digit) = contents.char_at(index).and_then(|c| c.to_digit(radix)) else {
                    break;
                };
                let (new_result, overflow) = result.overflowing_mul(u64::from(radix));
                if overflow {
                    did_overflow = true;
                }
                result = new_result;
                let (new_result, overflow) = result.overflowing_add(u64::from(digit));
                if overflow {
                    did_overflow = true;
                }
                result = new_result;
                index += 1;
            }
            (result, did_overflow)
        };
        let missing_digits = index == start_index && (radix != 8 || start_index == 2);
        let contents = self.context.string_cache.at(token.contents);
        let tail = &contents[index..contents.len() - 1];
        let bit_precise = self.context.configuration.accepts(Feature::BitIntSuffixes)
            && matches!(
                tail,
                "wb" | "WB" | "uwb" | "Uwb" | "uWB" | "UWB" | "wbu" | "wbU" | "WBu" | "WBU"
            )
            && !missing_digits;
        let unsigned = tail.contains(['u', 'U']);
        let long_long = matches!(
            tail,
            "ll" | "LL" | "ull" | "Ull" | "uLL" | "ULL" | "llu" | "llU" | "LLu" | "LLU"
        );
        let microsoft = self
            .context
            .configuration
            .accepts(Feature::MsIntTypes)
            .then(|| microsoft_suffix(tail))
            .flatten();
        // GCC and Clang take the suffixes before C23 too, as they take
        // `_BitInt`; Clang warns by default, GCC under `-pedantic`.
        // C23: §6.4.4.1 paragraph 1, p. 57; PDF p. 70.
        if bit_precise {
            self.context.report_extension_outside_pedantic(
                Feature::BitIntSuffixes,
                crate::translation_phases::parsing::BIT_INT_SUFFIX,
                token.source_vectors,
            );
        }
        let wide_bit_precise =
            did_overflow && bit_precise && representation == IntegerRepresentation::Target;
        if wide_bit_precise && let Some(token) = self.wide_bit_int(token, unsigned) {
            return token;
        }
        let tcc = self.context.configuration.compiler_identity() == CompilerIdentity::Tcc;
        if did_overflow {
            // A bit-precise constant overflows the widest `_BitInt`, which
            // may be wider or narrower than `unsigned long long`.
            self.context.preprocessor_error(PreprocessorError {
                error_type:     if tcc {
                    PreprocessorErrorType::TccIntegerOverflow
                } else if wide_bit_precise {
                    PreprocessorErrorType::BitIntLiteralOverflow {
                        max_width: self.context.configuration.bit_int_max_width(),
                        unsigned,
                    }
                } else {
                    PreprocessorErrorType::IntegerLiteralOverflow
                },
                source_vectors: token.source_vectors,
            });
        }
        let contents = self.context.string_cache.at(token.contents);
        let bitint_unsigned = if bit_precise {
            if representation == IntegerRepresentation::Target {
                let width = (64 - result.leading_zeros()).max(1) + u32::from(!unsigned);
                return Self::build_token(
                    token,
                    TokenType::Integer(IntegerTokenType::BitInt(
                        Packed::new(result),
                        u8::try_from(width).expect("64-bit magnitudes require at most 65 bits"),
                        unsigned,
                    )),
                );
            }
            // C23: §6.10.2p13, p. 167; PDF p. 180: even bit-precise
            // integer types act as intmax_t/uintmax_t in #if. Apply the
            // ordinary magnitude checks instead of wrapping a signed 65-bit
            // constant into the frontend's signed 64-bit evaluator.
            index = contents.len() - 1;
            Some(unsigned)
        } else {
            None
        };
        if long_long {
            self.context.report_extension(
                Feature::LongLong,
                "long long integer constant",
                token.source_vectors,
            );
        }
        let contents = self.context.string_cache.at(token.contents);
        let suffix_type = if let Some(unsigned) = bitint_unsigned {
            unsigned.then_some(IntegerSuffix::Unsigned)
        } else if let Some((unsigned, wide)) = microsoft {
            index = contents.len() - 1;
            match (unsigned, wide) {
                | (false, true) => Some(IntegerSuffix::LongLong),
                | (true, true) => Some(IntegerSuffix::UnsignedLongLong),
                | (false, false) => None,
                | (true, false) => Some(IntegerSuffix::Unsigned),
            }
        } else {
            match (
                contents.char_at(index),
                contents.char_at(index + 1),
                contents.char_at(index + 2),
            ) {
                | (Some('u' | 'U'), Some('l'), Some('l'))
                | (Some('u' | 'U'), Some('L'), Some('L'))
                | (Some('l'), Some('l'), Some('u' | 'U'))
                | (Some('L'), Some('L'), Some('u' | 'U')) => {
                    index += 3;
                    Some(IntegerSuffix::UnsignedLongLong)
                },
                | (Some('u' | 'U'), Some('l' | 'L'), _) | (Some('l' | 'L'), Some('u' | 'U'), _) => {
                    index += 2;
                    Some(IntegerSuffix::UnsignedLong)
                },
                | (Some('u' | 'U'), _, _) => {
                    index += 1;
                    Some(IntegerSuffix::Unsigned)
                },
                | (Some('l'), Some('l'), _) | (Some('L'), Some('L'), _) => {
                    index += 2;
                    Some(IntegerSuffix::LongLong)
                },
                | (Some('l' | 'L'), _, _) => {
                    index += 1;
                    Some(IntegerSuffix::Long)
                },
                | _ => None,
            }
        };
        if missing_digits || index != contents.len() - 1 {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     invalid_integer_literal_error,
                source_vectors: token.source_vectors,
            });
        }
        let is_decimal = radix == 10;
        let candidates = IntegerConstantType::candidates(
            suffix_type,
            is_decimal,
            self.context.configuration.standard(),
        );
        let constant_type = match candidates
            .iter()
            .copied()
            .find(|candidate| result <= candidate.max(representation, &target))
        {
            | Some(constant_type) => constant_type,
            // Only a decimal list without `u` can run out, and only once its
            // last type, a 64-bit signed one, cannot hold the value.
            | None => {
                debug_assert!(
                    result > candidates.last().unwrap().max(representation, &target),
                    "only a signed decimal list runs out of types"
                );
                if !did_overflow {
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     if tcc {
                            PreprocessorErrorType::TccIntegerOverflow
                        } else {
                            PreprocessorErrorType::ForcedSignedToUnsignedConversion {
                                to: UnsignedIntegerLiteralType::UnsignedLongLong,
                            }
                        },
                        source_vectors: token.source_vectors,
                    });
                }
                // TCC makes it unsigned, keeping the `long` the value's
                // size chose or an `ll` suffix asked for.
                if tcc && suffix_type != Some(IntegerSuffix::LongLong) {
                    IntegerConstantType::UnsignedLong
                } else {
                    IntegerConstantType::UnsignedLongLong
                }
            },
        };
        if !did_overflow
            && self
                .context
                .group_severity(DiagnosticGroup::ConstantPromotion, token.source_vectors)
                .is_some()
        {
            match (candidates[0], constant_type) {
                | (IntegerConstantType::Int, IntegerConstantType::Long) =>
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     PreprocessorErrorType::ForcedSignedPromotion {
                            from: SignedIntegerLiteralType::Int,
                            to:   SignedIntegerLiteralType::Long,
                        },
                        source_vectors: token.source_vectors,
                    }),
                | (IntegerConstantType::UnsignedInt, IntegerConstantType::UnsignedLong) =>
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     PreprocessorErrorType::ForcedUnsignedPromotion {
                            from: UnsignedIntegerLiteralType::UnsignedInt,
                            to:   UnsignedIntegerLiteralType::UnsignedLong,
                        },
                        source_vectors: token.source_vectors,
                    }),
                | _ => {},
            }
        }
        Token {
            kind:           TokenType::Integer(constant_type.token_type(
                result,
                representation,
                &target,
            )),
            source_vectors: token.source_vectors,
            contents:       token.contents,
        }
    }

    fn parse_hexadecimal_integer(
        &mut self,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        self.parse_integer_radix(
            16,
            2,
            PreprocessorErrorType::InvalidHexadecimalIntegerLiteral,
            token,
            representation,
        )
    }

    /// Converts an enabled `0b`/`0B` constant after the mode/policy check.
    /// Native in C23 §6.4.4.1p1; a GNU extension in earlier GNU modes.
    fn parse_binary_integer(
        &mut self,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        self.parse_integer_radix(
            2,
            2,
            PreprocessorErrorType::InvalidBinaryIntegerLiteral,
            token,
            representation,
        )
    }

    fn parse_octal_integer(
        &mut self,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        self.parse_integer_radix(
            8,
            1,
            PreprocessorErrorType::InvalidOctalIntegerLiteral,
            token,
            representation,
        )
    }

    fn parse_decimal_integer(
        &mut self,
        token: PreprocessorToken,
        representation: IntegerRepresentation,
    ) -> Token {
        self.parse_integer_radix(
            10,
            0,
            PreprocessorErrorType::InvalidDecimalIntegerLiteral,
            token,
            representation,
        )
    }

    /// Converts a floating pp-number to the type its suffix names.
    ///
    /// C99: §6.4.4.2 paragraphs 1-4, pp. 57-58; PDF pp. 69-70. A value its
    /// type cannot represent violates §6.4.4 paragraph 2, p. 54; PDF p. 66.
    #[inline(always)]
    fn parse_float(
        &mut self,
        invalid_float_literal_error: PreprocessorErrorType<'tu>,
        token: PreprocessorToken,
    ) -> Token {
        let contents = self.context.string_cache.at(token.contents);

        let mut normalized = ArenaString::new_in(self.scratch);
        if contents.contains('\'') && self.context.configuration.accepts(Feature::DigitSeparators) {
            let hex = contents.starts_with("0x") || contents.starts_with("0X");
            for (index, byte) in contents
                .bytes()
                .enumerate()
                .filter(|(_, byte)| *byte == b'\'')
            {
                let radix = if hex && !contents[..index].contains(['p', 'P']) {
                    16
                } else {
                    10
                };
                if index == 0
                    || !contents
                        .char_at(index - 1)
                        .is_some_and(|c| c.is_digit(radix))
                    || !contents
                        .char_at(index + 1)
                        .is_some_and(|c| c.is_digit(radix))
                {
                    self.context.preprocessor_error(PreprocessorError {
                        error_type:     invalid_float_literal_error,
                        source_vectors: token.source_vectors,
                    });
                    return Self::build_token(
                        token,
                        TokenType::Float(FloatTokenType::Double(Packed::new(0.0))),
                    );
                }
                _ = byte;
            }
            for c in contents.chars().filter(|c| *c != '\'') {
                normalized.push(c);
            }
        }
        let contents = if normalized.is_empty() {
            contents
        } else {
            &normalized
        };
        // Clang has no decimal floating constants, and bcc reads them under
        // GCC's rules only.
        if self.context.configuration.accepts(Feature::DecimalTypes)
            && self.context.configuration.compiler_identity().rules() == RuleSet::Gcc
            && let Some((format, length)) = decimal_suffix(contents)
        {
            let mut digits = ArenaString::new_in(self.scratch);
            digits.push_str(&contents[..contents.len() - 1 - length]);
            return self.parse_decimal(invalid_float_literal_error, token, &digits, format);
        }
        // A target without the type has no suffix for it either: the pinned
        // Clang calls `1.5f16` an invalid suffix on WebAssembly.
        let target = self.context.configuration.target();
        if self.context.configuration.accepts(Feature::Float16)
            && let Some((format, length)) = half_suffix(contents)
            && match format {
                | HalfFormat::Binary16 => target.float16_type(),
                | HalfFormat::BFloat16 =>
                    target.bfloat16_type()
                        && self.context.configuration.compiler_identity() == CompilerIdentity::Gcc,
            }
        {
            let mut quad = ArenaString::new_in(self.scratch);
            quad.push_str(&contents[..contents.len() - 1 - length]);
            quad.push_str("q\0");
            return self.parse_half(invalid_float_literal_error, token, &quad, format);
        }
        // An interchange or extended suffix reads its value as the standard
        // suffix of the same representation would, then names its own type.
        let interchange = self
            .context
            .configuration
            .accepts(Feature::InterchangeFloatTypes)
            .then(|| interchange_suffix(contents))
            .flatten();
        let mut standard = ArenaString::new_in(self.scratch);
        let contents = if let Some((format, length)) = interchange {
            standard.push_str(&contents[..contents.len() - 1 - length]);
            standard.push_str(match format {
                | InterchangeFloat::Float32 => "f",
                | InterchangeFloat::Float64 | InterchangeFloat::Float32x => "",
                | InterchangeFloat::Float64x => "l",
                // `f16` constants read through `parse_half`.
                | InterchangeFloat::Float128
                | InterchangeFloat::Float16
                | InterchangeFloat::BFloat16
                | InterchangeFloat::Fp16 => "q",
            });
            standard.push('\0');
            &standard
        } else {
            contents
        };
        let suffix = contents.char_at(contents.len() - 2);
        let res = match suffix {
            | Some('q' | 'Q') =>
                crate::binary128::parse(contents, self.scratch).map(FloatTokenType::Float128),
            | Some('f' | 'F') => string_to_float(contents).map(FloatTokenType::Float),
            | Some('l' | 'L')
                if self
                    .context
                    .configuration
                    .target()
                    .layout()
                    .long_double_is_binary128() =>
            {
                // binary128 reads the constant spelled with its own suffix.
                let mut quad = ArenaString::new_in(self.scratch);
                quad.push_str(&contents[..contents.len() - 2]);
                quad.push_str("q\0");
                crate::binary128::parse(&quad, self.scratch).map(FloatTokenType::LongDouble128)
            },
            | Some('l' | 'L')
                if self
                    .context
                    .configuration
                    .target()
                    .layout()
                    .long_double_is_double() =>
                crate::float_parsing::string_to_binary64_long_double(contents)
                    .map(FloatTokenType::LongDouble),
            | Some('l' | 'L') => string_to_long_double(contents).map(FloatTokenType::LongDouble),
            | _ =>
                string_to_double(contents).map(|value| FloatTokenType::Double(Packed::new(value))),
        };
        let res = match interchange {
            | Some((format, _)) => {
                let retype = |kind| match (format, kind) {
                    | (InterchangeFloat::Float32, FloatTokenType::Float(v)) =>
                        FloatTokenType::Float32(v),
                    | (InterchangeFloat::Float64, FloatTokenType::Double(v)) =>
                        FloatTokenType::Float64(v),
                    | (InterchangeFloat::Float32x, FloatTokenType::Double(v)) =>
                        FloatTokenType::Float32x(v),
                    | (InterchangeFloat::Float64x, FloatTokenType::LongDouble(v)) =>
                        FloatTokenType::Float64x(v),
                    | (_, kind) => kind,
                };
                match res {
                    | Ok(kind) => Ok(retype(kind)),
                    | Err(ParseFloatError::Invalid(kind)) =>
                        Err(ParseFloatError::Invalid(retype(kind))),
                    | Err(ParseFloatError::OutOfRange(kind, error)) =>
                        Err(ParseFloatError::OutOfRange(retype(kind), error)),
                }
            },
            | None => res,
        };
        match res {
            | Ok(kind) => Token {
                kind:           TokenType::Float(kind),
                source_vectors: token.source_vectors,
                contents:       token.contents,
            },
            | Err(ParseFloatError::Invalid(kind)) => {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     invalid_float_literal_error,
                    source_vectors: token.source_vectors,
                });
                Token {
                    kind:           TokenType::Float(kind),
                    source_vectors: token.source_vectors,
                    contents:       token.contents,
                }
            },
            | Err(ParseFloatError::OutOfRange(kind, error)) => {
                // After a constant rounding mode other than to nearest,
                // a standard constant's range depends on the mode it is
                // converted in, which semantic analysis knows.
                if self.context.fenv_round_directed
                    && matches!(
                        kind,
                        FloatTokenType::Float(_)
                            | FloatTokenType::Double(_)
                            | FloatTokenType::LongDouble(_)
                            | FloatTokenType::ImaginaryFloat(_)
                            | FloatTokenType::ImaginaryDouble(_)
                            | FloatTokenType::ImaginaryLongDouble(_)
                    )
                    && let Some(place) = self
                        .context
                        .get_source_vectors(token.source_vectors)
                        .first()
                        .map(|vector| (vector.source_file_index, vector.range().start))
                {
                    _ = self.context.deferred_float_ranges.insert(place);
                    return Token {
                        kind:           TokenType::Float(kind),
                        source_vectors: token.source_vectors,
                        contents:       token.contents,
                    };
                }
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::FloatConstantOutOfRange {
                        type_name: kind.type_name(),
                        error,
                    },
                    source_vectors: token.source_vectors,
                });
                Token {
                    kind:           TokenType::Float(kind),
                    source_vectors: token.source_vectors,
                    contents:       token.contents,
                }
            },
        }
    }

    /// Converts a pp-number with an `f16` or `F16` suffix (or GCC's `bf16`
    /// or `BF16`), respelled with `q` in `quad`, to `format`, and to
    /// binary32 for GCC's evaluation format, rounding each once: the
    /// spelling is read rounded to odd at binary128's precision, which both
    /// formats round to nearest exactly.
    ///
    /// C23: §H.5.2 paragraph 2, p. 560; PDF p. 573. A value the type cannot
    /// represent violates C99 §6.4.4 paragraph 2, p. 54; PDF p. 66.
    fn parse_half(
        &mut self,
        invalid_float_literal_error: PreprocessorErrorType<'tu>,
        token: PreprocessorToken,
        quad: &str,
        format: HalfFormat,
    ) -> Token {
        let type_name = match format {
            | HalfFormat::Binary16 => "_Float16",
            | HalfFormat::BFloat16 => "__bf16",
        };
        let constant = |value: crate::binary128::Binary128| HalfConstant {
            bits:   format.round_binary128(value),
            single: value.to_f32(),
        };
        let (kind, error) = match crate::binary128::parse_to_odd(quad, self.scratch) {
            | Ok(value) => {
                let constant = constant(value);
                let range = if constant.bits & 0x7FFF == format.infinity() {
                    Some(FloatRangeError::Overflow)
                } else if constant.bits.trailing_zeros() >= 15 && !value.is_zero() {
                    Some(FloatRangeError::Underflow)
                } else {
                    None
                };
                (
                    constant,
                    range.map(|error| PreprocessorErrorType::FloatConstantOutOfRange {
                        type_name,
                        error,
                    }),
                )
            },
            // Beyond binary128's range: infinity or zero in both formats.
            | Err(ParseFloatError::OutOfRange(_, error)) => (
                constant(if error == FloatRangeError::Overflow {
                    crate::binary128::Binary128::infinity(false)
                } else {
                    crate::binary128::Binary128::zero(false)
                }),
                Some(PreprocessorErrorType::FloatConstantOutOfRange { type_name, error }),
            ),
            | Err(ParseFloatError::Invalid(_)) => (
                constant(crate::binary128::Binary128::zero(false)),
                Some(invalid_float_literal_error),
            ),
        };
        if let Some(error_type) = error {
            self.context.preprocessor_error(PreprocessorError {
                error_type,
                source_vectors: token.source_vectors,
            });
        }
        let kind = match format {
            | HalfFormat::Binary16 => FloatTokenType::Float16(kind),
            | HalfFormat::BFloat16 => FloatTokenType::BFloat16(kind),
        };
        Self::build_token(token, TokenType::Float(kind))
    }

    /// Converts a decimal floating constant, `digits` without its suffix,
    /// to `format`: its coefficient is the digits as written, rounded to
    /// nearest even when there are more than the format holds, so `1.50dd`
    /// keeps its trailing zero. GCC warns of a value that becomes infinite
    /// or, nonzero, becomes zero, as for a binary constant.
    /// C23: §6.4.4.3 paragraphs 5-7, pp. 61-62; PDF pp. 74-75; a value the
    /// type cannot represent violates C99 §6.4.4 paragraph 2, p. 54; PDF p. 66.
    fn parse_decimal(
        &mut self,
        invalid_float_literal_error: PreprocessorErrorType<'tu>,
        token: PreprocessorToken,
        digits: &str,
        format: DecimalFormat,
    ) -> Token {
        self.context.report_extension(
            Feature::DecimalTypes,
            "decimal floating constant",
            token.source_vectors,
        );
        let Some(parsed) = crate::decimal_float::parse(digits, format) else {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     invalid_float_literal_error,
                source_vectors: token.source_vectors,
            });
            return Self::build_token(
                token,
                TokenType::Float(FloatTokenType::decimal(Decimal::zero(format, false))),
            );
        };
        let kind = FloatTokenType::decimal(parsed.value);
        let error = if parsed.value.is_infinite() {
            Some(FloatRangeError::Overflow)
        } else if parsed.nonzero && parsed.value.is_zero() {
            Some(FloatRangeError::Underflow)
        } else {
            None
        };
        if let Some(error) = error {
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::FloatConstantOutOfRange {
                    type_name: kind.type_name(),
                    error,
                },
                source_vectors: token.source_vectors,
            });
        }
        Self::build_token(token, TokenType::Float(kind))
    }

    fn parse_hexadecimal_float(&mut self, token: PreprocessorToken) -> Token {
        self.parse_float(PreprocessorErrorType::InvalidHexadecimalFloatLiteral, token)
    }

    fn parse_decimal_float(&mut self, token: PreprocessorToken) -> Token {
        self.parse_float(PreprocessorErrorType::InvalidDecimalFloatLiteral, token)
    }

    fn build_token(token: PreprocessorToken, kind: TokenType) -> Token {
        Token {
            kind,
            contents: token.contents,
            source_vectors: token.source_vectors,
        }
    }

    fn build_operator_token(token: PreprocessorToken, kind: OperatorTokenType) -> Token {
        Self::build_token(token, TokenType::Operator(kind))
    }

    /// The value of a character constant whose units are `units`.
    ///
    /// C99: §6.4.4.4 paragraphs 10-11, p. 61; PDF p. 73. A narrow constant
    /// whose character takes several UTF-8 bytes, or that has several
    /// characters, gets an implementation-defined multi-character value. A
    /// wide constant with more than one character, also
    /// implementation-defined, is rejected, except under TCC's identity,
    /// which takes the last one and packs a narrow constant's bytes as signed
    /// `char`s (`parse_escape_string` in `tccpp.c`), and GCC's, which
    /// encodes a wide constant in `wchar_t` units (UTF-16 with a 16-bit
    /// `wchar_t`) and keeps the last unit with a warning when there are
    /// several (libcpp's `cpp_interpret_charconst`). An empty constant does
    /// not match `c-char-sequence` (paragraph 1, p. 59; PDF p. 71).
    fn character_value(
        context: &mut Context<'_>,
        token: PreprocessorToken,
        units: &[LiteralUnit],
        wide: bool,
        had_escape_error: bool,
    ) -> CharacterTokenType {
        let tcc = context.configuration.compiler_identity() == CompilerIdentity::Tcc;
        let gcc = context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        if wide && gcc && !units.is_empty() {
            // GCC encodes the characters in `wchar_t` units, UTF-16 where it
            // is 16 bits, and keeps the last unit, with a warning when there
            // is more than one (libcpp `cpp_interpret_charconst`).
            let utf16 = context.configuration.layout().wide_utf16();
            let mut count = 0_usize;
            let mut last = 0_u32;
            for unit in units {
                match *unit {
                    | LiteralUnit::Character(c) if utf16 && u32::from(c) > 0xFFFF => {
                        let mut buffer = [0_u16; 2];
                        let pair = c.encode_utf16(&mut buffer);
                        count += 2;
                        last = u32::from(pair[1]);
                    },
                    | LiteralUnit::Character(c) => {
                        count += 1;
                        last = u32::from(c);
                    },
                    | LiteralUnit::Numeric(code) => {
                        count += 1;
                        last = code;
                    },
                }
            }
            if count > 1 {
                context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::GccWideCharacterTooLong,
                    source_vectors: token.source_vectors,
                });
            }
            return CharacterTokenType::WideChar(last);
        }
        if wide {
            // TCC takes a wide constant's last character, with a warning.
            if tcc && units.len() > 1 {
                context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::TccMulticharacterConstant,
                    source_vectors: token.source_vectors,
                });
            } else if units.len() != 1 && (!units.is_empty() || !had_escape_error) {
                context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::MultiCharacterLiteralsUnsupported,
                    source_vectors: token.source_vectors,
                });
            }
            let unit = if tcc { units.last() } else { units.first() };
            let value = unit.map_or(0, |unit| match *unit {
                | LiteralUnit::Character(c) => u32::from(c),
                | LiteralUnit::Numeric(code) => code,
            });
            if context.configuration.layout().wide_utf16() && value > 65535 {
                context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::WideCharacterOutOfRange,
                    source_vectors: token.source_vectors,
                });
            }
            CharacterTokenType::WideChar(value)
        } else {
            let bytes = units.iter().flat_map(|unit| {
                let mut encoded = [0; 4];
                let length = match *unit {
                    | LiteralUnit::Character(c) => c.encode_utf8(&mut encoded).len(),
                    | LiteralUnit::Numeric(code) => {
                        encoded[0] =
                            u8::try_from(code).expect("narrow escape checked during decoding");
                        1
                    },
                };
                encoded.into_iter().take(length)
            });
            let mut first_two = bytes.clone();
            match (first_two.next(), first_two.next()) {
                | (Some(byte), None) => CharacterTokenType::Char(char::from(byte)),
                | (None, _) => {
                    if !had_escape_error {
                        context.preprocessor_error(PreprocessorError {
                            error_type:
                                PreprocessorErrorType::MultiCharacterLiteralsUnsupported,
                            source_vectors: token.source_vectors,
                        });
                    }
                    CharacterTokenType::Char('\0')
                },
                // TCC reads each byte as its own (signed) `char`.
                | _ if tcc => CharacterTokenType::MultiChar(bytes.fold(0_i32, |value, byte| {
                    value.wrapping_shl(8) | i32::from(byte.cast_signed())
                })),
                | _ => CharacterTokenType::MultiChar(
                    bytes.fold(0_i32, |value, byte| value.wrapping_shl(8) | i32::from(byte)),
                ),
            }
        }
    }
}

impl IntegerConstantType {
    /// The list of types an integer constant tries in order, taking the
    /// first that can represent its value. A decimal constant without `u`
    /// tries only signed types; an octal or hexadecimal constant also tries
    /// the unsigned counterpart after each signed type. Binary constants, an
    /// extension, use the octal and hexadecimal lists, as GCC and Clang do.
    ///
    /// C99: §6.4.4.1 paragraph 5, pp. 55-56; PDF pp. 67-68.
    fn candidates(
        suffix: Option<IntegerSuffix>,
        is_decimal: bool,
        standard: CStandard,
    ) -> &'static [Self] {
        use IntegerConstantType::{
            Int,
            Long,
            LongLong,
            UnsignedInt,
            UnsignedLong,
            UnsignedLongLong,
        };
        // C89: §3.1.3.2; PDF p. 42. Decimal constants may have unsigned
        // long type, and long-long types are absent from the native lists.
        // Explicit ll suffixes keep the later-standard extension below.
        if standard < CStandard::C99 {
            match (suffix, is_decimal) {
                | (None, true) => return &[Int, Long, UnsignedLong, LongLong, UnsignedLongLong],
                | (None, false) =>
                    return &[
                        Int,
                        UnsignedInt,
                        Long,
                        UnsignedLong,
                        LongLong,
                        UnsignedLongLong,
                    ],
                | (Some(IntegerSuffix::Unsigned), _) =>
                    return &[UnsignedInt, UnsignedLong, UnsignedLongLong],
                | (Some(IntegerSuffix::Long), _) =>
                    return &[Long, UnsignedLong, LongLong, UnsignedLongLong],
                | (Some(IntegerSuffix::UnsignedLong), _) =>
                    return &[UnsignedLong, UnsignedLongLong],
                | _ => {},
            }
        }
        match (suffix, is_decimal) {
            | (None, true) => &[Int, Long, LongLong],
            | (None, false) => &[
                Int,
                UnsignedInt,
                Long,
                UnsignedLong,
                LongLong,
                UnsignedLongLong,
            ],
            | (Some(IntegerSuffix::Unsigned), _) => &[UnsignedInt, UnsignedLong, UnsignedLongLong],
            | (Some(IntegerSuffix::Long), true) => &[Long, LongLong],
            | (Some(IntegerSuffix::Long), false) =>
                &[Long, UnsignedLong, LongLong, UnsignedLongLong],
            | (Some(IntegerSuffix::UnsignedLong), _) => &[UnsignedLong, UnsignedLongLong],
            | (Some(IntegerSuffix::LongLong), true) => &[LongLong],
            | (Some(IntegerSuffix::LongLong), false) => &[LongLong, UnsignedLongLong],
            | (Some(IntegerSuffix::UnsignedLongLong), _) => &[UnsignedLongLong],
        }
    }

    /// The largest value this type holds under `representation`.
    fn max(
        self,
        representation: IntegerRepresentation,
        target: &crate::target::TargetLayout,
    ) -> u64 {
        if representation == IntegerRepresentation::Target {
            let scalar = match self {
                | Self::Int => crate::target::Scalar::Int,
                | Self::UnsignedInt => crate::target::Scalar::UnsignedInt,
                | Self::Long => crate::target::Scalar::Long,
                | Self::UnsignedLong => crate::target::Scalar::UnsignedLong,
                | Self::LongLong => crate::target::Scalar::LongLong,
                | Self::UnsignedLongLong => crate::target::Scalar::UnsignedLongLong,
            };
            let (bits, signed) = target
                .integer(scalar)
                .expect("integer literal candidate is an integer type");
            return u64::MAX >> (64 - bits + u32::from(signed));
        }
        let scalar = match self {
            | Self::Int | Self::Long | Self::LongLong => target.intmax_t,
            | Self::UnsignedInt | Self::UnsignedLong | Self::UnsignedLongLong => target.uintmax_t,
        };
        let (bits, signed) = target.integer(scalar).unwrap();
        u64::MAX >> (64 - bits + u32::from(signed))
    }

    /// A token holding `value`, which this type can represent. Under
    /// [`IntegerRepresentation::IntMax`] every type is 64 bits wide, so the
    /// token is `long long` or `unsigned long long` by signedness.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "`max` has bounded `value` by this type's range."
    )]
    fn token_type(
        self,
        value: u64,
        representation: IntegerRepresentation,
        target: &crate::target::TargetLayout,
    ) -> IntegerTokenType {
        debug_assert!(
            value <= self.max(representation, target),
            "the type was chosen to hold the value"
        );
        match (self, representation) {
            | (Self::Int, IntegerRepresentation::Target) => IntegerTokenType::Int(value as i32),
            | (Self::UnsignedInt, IntegerRepresentation::Target) =>
                IntegerTokenType::UnsignedInt(value as u32),
            | (Self::Long, IntegerRepresentation::Target) =>
                IntegerTokenType::Long(Packed::new(value as i64)),
            | (Self::UnsignedLong, IntegerRepresentation::Target) =>
                IntegerTokenType::UnsignedLong(Packed::new(value)),
            | (Self::Int | Self::Long | Self::LongLong, _) =>
                IntegerTokenType::LongLong(Packed::new(value as i64)),
            | (Self::UnsignedInt | Self::UnsignedLong | Self::UnsignedLongLong, _) =>
                IntegerTokenType::UnsignedLongLong(Packed::new(value)),
        }
    }
}

impl<'pp> LiteralScratch<'pp> {
    /// The empty unit storage, which a nested conversion would not share.
    fn take_units(&mut self) -> ArenaVec<'pp, LiteralUnit> {
        std::mem::replace(&mut self.units, ArenaVec::new_in(self.arena))
    }

    fn return_units(&mut self, mut units: ArenaVec<'pp, LiteralUnit>) {
        units.clear();
        self.units = units;
    }

    fn take_builder(&mut self) -> LiteralBuilder<'pp> {
        self.builder.take().unwrap_or_else(|| LiteralBuilder {
            units:    ArenaVec::new_in(self.arena),
            sources:  ArenaVec::new_in(self.arena),
            raw:      ArenaVec::new_in(self.arena),
            spelling: ArenaString::new_in(self.arena),
        })
    }

    fn return_builder(&mut self, mut builder: LiteralBuilder<'pp>) {
        builder.units.clear();
        builder.sources.clear();
        builder.raw.clear();
        builder.spelling.clear();
        self.builder = Some(builder);
    }

    pub(super) fn new(arena: &'pp Bump) -> Self {
        Self {
            arena,
            units: ArenaVec::new_in(arena),
            builder: None,
        }
    }
}

/// Whether the literal spelled by `contents` holds a byte of malformed
/// UTF-8.
fn holds_raw_bytes(context: &Context<'_>, contents: StringCacheId) -> bool {
    context.raw_source_bytes
        && context
            .string_cache
            .at(contents)
            .chars()
            .any(|c| raw_bytes::raw_byte(c).is_some())
}

/// A string literal's token type: encoding-prefixed, wide (`L`), or plain.
fn string_token_type(
    contents: LiteralId,
    encoding: Option<LiteralEncoding>,
    wide: bool,
) -> StringTokenType {
    match encoding {
        | Some(encoding) => StringTokenType::EncodedString(contents, encoding),
        | None if wide => StringTokenType::WideString(contents),
        | None => StringTokenType::String(contents),
    }
}

/// C11 §6.4.5p1: the prefix determines the literal's encoding.
fn literal_encoding(spelling: &str) -> Option<LiteralEncoding> {
    if spelling.starts_with("u8") {
        Some(LiteralEncoding::Utf8)
    } else if spelling.starts_with('u') {
        Some(LiteralEncoding::Utf16)
    } else if spelling.starts_with('U') {
        Some(LiteralEncoding::Utf32)
    } else {
        None
    }
}

/// Whether `tail` is one of Microsoft's sized integer suffixes, `i8`,
/// `i16`, `i32` and `i64` (or with `I`), after an optional `u` or `U`, and
/// if so whether it is unsigned and 64 bits wide. A constant takes the
/// standard suffix of its size: `ll` for `i64` and `ull` for `ui64`, as
/// `cl` and Clang type them, and none (`u` for unsigned) for the narrower
/// ones, which have `int`'s type while the value fits it, where Clang gives
/// `0i8` `char`'s and `0i16` `short`'s; promotion makes that difference
/// visible only to `sizeof`. A value that does not fit the signed type of
/// the suffix's width takes the type the C rules give it unsuffixed, so
/// `0xffffffffi32` is an `unsigned int` and `0xffffffffffffffffi64` an
/// `unsigned long long`, both positive, where `cl` 19.44 and Clang wrap the
/// value into the signed type, -1 (driver-modes.md, "Checked against
/// `cl.exe` under Wine").
/// Microsoft extension: Clang 23, `NumericLiteralParser` in
/// `LiteralSupport.cpp`. C99: §6.4.4.1 paragraphs 1-6, pp. 54-56; PDF pp.
/// 66-68.
fn microsoft_suffix(tail: &str) -> Option<(bool, bool)> {
    let (unsigned, sized) = match tail.strip_prefix(['u', 'U']) {
        | Some(sized) => (true, sized),
        | None => (false, tail),
    };
    match sized.strip_prefix(['i', 'I'])? {
        | "64" => Some((unsigned, true)),
        | "8" | "16" | "32" => Some((unsigned, false)),
        | _ => None,
    }
}

/// Where the imaginary letter of an integer constant's suffix stands, if
/// `spelling` is an integer constant whose suffix letters (`u`, `l` and the
/// imaginary `i` or `j`, in either case) hold one.
/// GNU extension: GCC manual, "Complex Numbers" (imaginary integer
/// constants); the integer suffixes are C99 §6.4.4.1p1, p. 54; PDF p. 66.
fn integer_imaginary(spelling: &str) -> Option<IntegerImaginary> {
    let bytes = spelling.as_bytes();
    let hexadecimal = bytes.len() > 1 && bytes[0] == b'0' && matches!(bytes[1], b'x' | b'X');
    let exponent: &[char] = if hexadecimal {
        &['p', 'P']
    } else {
        &['e', 'E']
    };
    if spelling.contains('.') || spelling.contains(exponent) {
        return None;
    }
    let suffix = bytes
        .iter()
        .rev()
        .take_while(|&&byte| matches!(byte, b'u' | b'U' | b'l' | b'L' | b'i' | b'I' | b'j' | b'J'))
        .count();
    let start = bytes.len() - suffix;
    let mut letters =
        (start..bytes.len()).filter(|&i| matches!(bytes[i], b'i' | b'I' | b'j' | b'J'));
    let index = letters.next()?;
    if letters.next().is_some() {
        return Some(IntegerImaginary::JoinsLongs);
    }
    let joins = index > start
        && index + 1 < bytes.len()
        && matches!(bytes[index - 1], b'l' | b'L')
        && matches!(bytes[index + 1], b'l' | b'L');
    Some(if joins {
        IntegerImaginary::JoinsLongs
    } else {
        IntegerImaginary::At(index)
    })
}

/// The imaginary letter [`integer_imaginary`] finds in an integer suffix.
enum IntegerImaginary {
    /// At this byte.
    At(usize),
    /// Where taking it out would join two `l`s into one suffix (`1lil`), or
    /// beside another, which GCC and Clang refuse: the constant is then
    /// read, and refused, as written.
    JoinsLongs,
}

/// The format and length of a floating constant's `f16` or `F16` suffix,
/// or GCC's `bf16` or `BF16`, if it has one after a significand (a
/// hexadecimal one after its binary exponent). `contents` ends with a NUL.
/// C23: §H.5.2 paragraph 2, p. 560; PDF p. 573.
fn half_suffix(contents: &str) -> Option<(HalfFormat, usize)> {
    let spelling = contents.strip_suffix('\0').unwrap_or(contents);
    let hexadecimal = spelling.starts_with("0x") || spelling.starts_with("0X");
    let rest = spelling.strip_suffix("16")?;
    let (format, rest) =
        if let Some(rest) = rest.strip_suffix("bf").or_else(|| rest.strip_suffix("BF")) {
            (HalfFormat::BFloat16, rest)
        } else {
            (HalfFormat::Binary16, rest.strip_suffix(['f', 'F'])?)
        };
    let length = spelling.len() - rest.len();
    (!rest.is_empty() && (!hexadecimal || rest.contains(['p', 'P']))).then_some((format, length))
}

/// The interchange or extended format a floating constant's suffix names,
/// and the suffix's length: `f` or `F` followed by `32`, `64` or `128`, or by
/// `32` or `64` and then a lowercase `x` (`fNx`, `FNx`; GCC rejects `f32X`).
/// `contents` ends with a NUL.
/// C23: §H.5.2 paragraph 2, p. 560; PDF p. 573. `f16` and `f128x` name
/// types bcc does not provide.
fn interchange_suffix(contents: &str) -> Option<(InterchangeFloat, usize)> {
    let spelling = contents.strip_suffix('\0').unwrap_or(contents);
    // A hexadecimal significand ends at its binary exponent, so `f` there
    // starts a suffix only after the exponent's digits.
    let hexadecimal = spelling.starts_with("0x") || spelling.starts_with("0X");
    let (format, length) = [
        ("32", InterchangeFloat::Float32),
        ("64", InterchangeFloat::Float64),
        ("128", InterchangeFloat::Float128),
        ("32x", InterchangeFloat::Float32x),
        ("64x", InterchangeFloat::Float64x),
    ]
    .into_iter()
    .find_map(|(digits, format)| {
        let rest = spelling.strip_suffix(digits)?;
        let rest = rest.strip_suffix(['f', 'F'])?;
        (!hexadecimal || rest.contains(['p', 'P'])).then_some((format, digits.len() + 1))
    })?;
    // The significand must remain: `1.f32` keeps `1.`.
    (spelling.len() > length).then_some((format, length))
}

/// The decimal floating format a decimal floating constant's suffix names,
/// and the suffix's length: `df`, `dd` or `dl`, or `DF`, `DD` or `DL`, not
/// mixed in case, as GCC requires. A hexadecimal constant has none.
/// `contents` ends with a NUL.
/// C23: §6.4.4.3 paragraphs 1-2, pp. 60-61; PDF pp. 73-74.
fn decimal_suffix(contents: &str) -> Option<(DecimalFormat, usize)> {
    let spelling = contents.trim_end_matches('\0');
    if spelling.starts_with("0x") || spelling.starts_with("0X") {
        return None;
    }
    let format = match spelling.get(spelling.len().checked_sub(2)?..)? {
        | "df" | "DF" => DecimalFormat::Decimal32,
        | "dd" | "DD" => DecimalFormat::Decimal64,
        | "dl" | "DL" => DecimalFormat::Decimal128,
        | _ => return None,
    };
    Some((format, 2))
}

/// Writes the magnitude of the integer constant `spelling` (a decimal,
/// octal, hexadecimal or binary pp-number, with digit separators and a
/// suffix) to `limbs` as little-endian 64-bit limbs, truncated to their
/// length: how a `wb` constant of more than 64 bits keeps its value.
/// C23: §6.4.4.2 paragraphs 1-4, p. 63; PDF p. 76.
pub(crate) fn bit_precise_magnitude(spelling: &str, limbs: &mut [u64]) {
    let bytes = spelling.as_bytes();
    let (radix, start) = match bytes {
        | [b'0', b'x' | b'X', ..] => (16, 2),
        | [b'0', b'b' | b'B', ..] => (2, 2),
        | [b'0', ..] => (8, 1),
        | _ => (10, 0),
    };
    limbs.fill(0);
    // Digits gather into chunks below 2^64, each folded in with one pass
    // over the limbs in use.
    let mut used = 0;
    let (mut chunk, mut scale) = (0_u64, 1_u64);
    let mut fold = |chunk: u64, scale: u64, used: &mut usize| {
        let mut carry = u128::from(chunk);
        for limb in &mut limbs[..*used] {
            let product = u128::from(*limb) * u128::from(scale) + carry;
            *limb = low_limb(product);
            carry = product >> 64;
        }
        if carry != 0
            && let Some(limb) = limbs.get_mut(*used)
        {
            *limb = low_limb(carry);
            *used += 1;
        }
    };
    for &byte in &bytes[start..] {
        if byte == b'\'' {
            continue;
        }
        let Some(digit) = char::from(byte).to_digit(radix) else {
            break;
        };
        if scale.checked_mul(u64::from(radix)).is_none() {
            fold(chunk, scale, &mut used);
            (chunk, scale) = (0, 1);
        }
        chunk = chunk * u64::from(radix) + u64::from(digit);
        scale *= u64::from(radix);
    }
    fold(chunk, scale, &mut used);
}

/// The low 64 bits of a double-limb intermediate.
fn low_limb(value: u128) -> u64 {
    u64::try_from(value & u128::from(u64::MAX)).unwrap_or(0)
}

/// Whether a text of phase 4
/// ([`Context::phase_four_text`](crate::translation_phases::Context::phase_four_text))
/// writes a token of `kind` by its spelling alone, unconverted and
/// unchecked, which is all the text uses of it. An operator keeps its kind,
/// a directive is still carried out, and a new-line still ends a line; a
/// `##` outside a replacement list is only punctuation (C99 §6.4.6p3).
const fn spelled_only_in_text(kind: PreprocessorTokenType) -> bool {
    matches!(
        kind,
        PreprocessorTokenType::Other
            | PreprocessorTokenType::HashHash
            | PreprocessorTokenType::Number
            | PreprocessorTokenType::String
            | PreprocessorTokenType::Character
            | PreprocessorTokenType::GeneratedString
            | PreprocessorTokenType::WideGeneratedString
            | PreprocessorTokenType::Identifier
            | PreprocessorTokenType::UniversalIdentifier
            | PreprocessorTokenType::UnavailableIdentifier
            | PreprocessorTokenType::UnavailableUniversalIdentifier
            | PreprocessorTokenType::Defined
    )
}

/// TCC's binary floating constant `contents`, written in `scratch` as the
/// hexadecimal floating constant with the same value: binary digits, an
/// optional point, a required binary exponent, and a suffix. `None` for
/// anything else. Like TCC, a mantissa without digits (`0b.p0`, `0bp0`) is
/// zero, and the constant may be of any length.
/// TCC extension: `tccpp.c`, `parse_number`.
fn binary_float_as_hexadecimal<'x>(contents: &str, scratch: &'x Bump) -> Option<ArenaString<'x>> {
    let digits = contents.get(2..)?;
    let exponent_at = digits.find(['p', 'P'])?;
    let (mantissa, rest) = digits.split_at(exponent_at);
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if !whole
        .bytes()
        .chain(fraction.bytes())
        .all(|b| b == b'0' || b == b'1')
    {
        return None;
    }
    // Four bits make a hexadecimal digit, plus `0x0.` and the exponent.
    let mut text = ArenaString::with_capacity_in(mantissa.len() / 4 + rest.len() + 6, scratch);
    text.push_str("0x");
    // Whole digits group from the point leftward, fraction digits rightward.
    let lead = (4 - whole.len() % 4) % 4;
    let whole_bits = core::iter::repeat_n(b'0', lead).chain(whole.bytes());
    if whole.is_empty() {
        text.push('0');
    }
    let mut nibble = 0_u8;
    for (index, bit) in whole_bits.enumerate() {
        nibble = nibble * 2 + (bit - b'0');
        if index % 4 == 3 {
            text.push(hex_digit(nibble));
            nibble = 0;
        }
    }
    if !fraction.is_empty() {
        text.push('.');
        let trail = (4 - fraction.len() % 4) % 4;
        for (index, bit) in fraction
            .bytes()
            .chain(core::iter::repeat_n(b'0', trail))
            .enumerate()
        {
            nibble = nibble * 2 + (bit - b'0');
            if index % 4 == 3 {
                text.push(hex_digit(nibble));
                nibble = 0;
            }
        }
    }
    text.push_str(rest);
    Some(text)
}

const fn hex_digit(value: u8) -> char {
    (if value < 10 {
        b'0' + value
    } else {
        b'a' + value - 10
    }) as char
}
