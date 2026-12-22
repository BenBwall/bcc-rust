//! Preprocessor diagnostics and their rendering.
//!
//! These diagnose translation phases 4-7 as far as the preprocessor carries
//! them. C99 requires a diagnostic for every violated syntax rule or
//! constraint (§5.1.1.3 paragraph 1, p. 11; PDF p. 23); the other variants
//! report undefined behavior, recovery, or extensions that the extension
//! policy governs (§4 paragraph 6, p. 7; PDF p. 19). Each variant's comment
//! names the clause it comes from, and the rendered notes cite clauses in
//! the compact `C99 §6.10.3p2:` form.

use std::{
    fmt::{
        Debug,
        Display,
        Formatter,
        Result as FmtResult,
        Write as _,
    },
    path::Path,
};

use super::{
    expression::PreprocessorExpressionOperator,
    token::{
        SignedIntegerLiteralType,
        UnsignedIntegerLiteralType,
    },
};
use crate::{
    configuration::ExtensionPolicy,
    diagnostics::{
        Diagnostic,
        Explanation,
        ToDiagnostic,
        closest_match,
        count_of,
        format_in,
        quote_spelling,
    },
    float_parsing::FloatRangeError,
    translation_phases::{
        Context,
        ErrorSeverity,
        GetPosition,
        GetSeverity,
        GetSourceVectors,
        SourcePosition,
        SourceVector,
        SourceVectors,
        preprocessor_tokenizer::PreprocessorTokenType,
    },
    util::bump::{
        ArenaString,
        Bump,
    },
};

#[derive(Debug)]
pub(crate) struct PreprocessorError<'tu> {
    pub(crate) error_type:     PreprocessorErrorType<'tu>,
    pub(crate) source_vectors: SourceVectors,
}

#[derive(Debug)]
pub(crate) enum PreprocessorErrorType<'tu> {
    /// C99: implementation-defined wide encoding §6.4.4.4p11, p. 61;
    /// PDF p. 73. A UTF-16 wide character must occupy one `wchar_t`.
    WideCharacterOutOfRange,
    /// A character or string literal holds bytes of malformed UTF-8, as
    /// Clang reports them: a warning in the `invalid-source-encoding` group
    /// for an unprefixed literal, which keeps the bytes, and an error for a
    /// prefixed one. `character` tells a character constant from a string.
    ///
    /// C99: the mapping of source bytes is implementation-defined, phase 1,
    /// §5.1.1.2 paragraph 1, p. 10; PDF p. 22.
    IllegalCharacterEncoding {
        character: bool,
        prefixed:  bool,
    },
    /// A `u`, `U` or `L` literal holds bytes of malformed UTF-8, which no
    /// wide execution character encodes: GCC's error. GCC keeps the bytes
    /// of other literals silently.
    ///
    /// C11: §6.4.5 paragraph 6, p. 71; PDF p. 89.
    UnconvertibleSourceCharacter,
    /// A violated lexical or directive constraint of a later standard, with
    /// its message.
    ///
    /// C99: diagnostics are required by §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    LanguageConstraint(&'tu str),
    /// An `#embed` resource that no search place holds.
    ///
    /// C23: §6.10.4.1 paragraph 3, p. 171; PDF p. 184.
    EmbeddedResourceNotFound(&'tu str),
    /// An `#embed` resource that was found but could not be opened, sized,
    /// or read, with the system's reason.
    ///
    /// C23: §6.10.4.1 paragraph 3, p. 171; PDF p. 184.
    EmbeddedResourceUnreadable {
        name:   &'tu str,
        reason: &'tu str,
    },
    /// An `#embed` resource larger than the host can address.
    ///
    /// C23: §6.10.4.1 paragraph 3, p. 171; PDF p. 184.
    EmbeddedResourceTooLarge(&'tu str),
    /// `__VA_OPT__` in a variadic macro's replacement list in a mode that
    /// lacks it. The definition is discarded.
    ///
    /// C23: §6.10.5.1 paragraph 1, p. 179; PDF p. 192.
    VaOptUnavailable,
    /// `__VA_OPT__` without its parenthesized replacement. The definition is
    /// discarded.
    ///
    /// C23: §6.10.5.1 paragraphs 1 and 3, p. 179; PDF p. 192.
    MissingOpeningParenthesisAfterVaOpt,
    /// `__VA_OPT__` within another's replacement. The definition is
    /// discarded.
    ///
    /// C23: §6.10.5.1 paragraph 3, p. 179; PDF p. 192.
    NestedVaOpt,
    /// A `__VA_OPT__` replacement without its closing parenthesis. The
    /// definition is discarded.
    ///
    /// C23: §6.10.5.1 paragraph 3, p. 179; PDF p. 192.
    UnterminatedVaOpt,
    /// `##` first or last in a `__VA_OPT__` replacement, which must form a
    /// valid replacement list. The definition is discarded.
    ///
    /// C23: §6.10.5.1 paragraph 3, p. 179; PDF p. 192, and §6.10.5.3
    /// paragraph 1, p. 181; PDF p. 194.
    HashHashAtVaOptBoundary,
    /// A `#warning` and its message, reported like `#error` but without
    /// failing translation. C23: §6.10.7 paragraph 1, p. 186; PDF p. 199;
    /// a GNU extension in earlier modes.
    WarningDirective(&'tu str),
    /// A pp-number with `0x` that is not a `hexadecimal-floating-constant`.
    ///
    /// C99: §6.4 paragraph 2, p. 49; PDF p. 61, and §6.4.4.2 paragraph 1,
    /// p. 57; PDF p. 69.
    InvalidHexadecimalFloatLiteral,
    /// A pp-number that is not a `decimal-floating-constant`.
    ///
    /// C99: §6.4 paragraph 2, p. 49; PDF p. 61, and §6.4.4.2 paragraphs 1-2,
    /// pp. 57-58; PDF pp. 69-70.
    InvalidDecimalFloatLiteral,
    /// A floating constant outside its type's range.
    ///
    /// C99: §6.4.4 paragraph 2, p. 54; PDF p. 66.
    FloatConstantOutOfRange {
        type_name: &'static str,
        error:     FloatRangeError,
    },
    // C99: a pp-number that is not an `integer-constant`, §6.4 paragraph 2,
    // p. 49; PDF p. 61, and §6.4.4.1 paragraph 1, pp. 54-55; PDF pp. 66-67.
    InvalidHexadecimalIntegerLiteral,
    /// A malformed binary constant. C99 has none; they are an extension.
    ///
    /// C99: extensions are permitted by §4 paragraph 6, p. 7; PDF p. 19.
    InvalidBinaryIntegerLiteral,
    InvalidOctalIntegerLiteral,
    InvalidDecimalIntegerLiteral,
    /// An integer constant beyond 64 bits, which no type can represent.
    ///
    /// C99: §6.4.4.1 paragraph 6, p. 56; PDF p. 68, and §6.4.4 paragraph 2,
    /// p. 54; PDF p. 66.
    IntegerLiteralOverflow,
    /// A `wb` or `uwb` constant wider than the target's widest bit-precise
    /// type, `_BitInt(max_width)` (`BITINT_MAXWIDTH`), which may be wider or
    /// narrower than `unsigned long long`'s 64 bits. Extension before C23.
    ///
    /// C23: §6.4.4.2 paragraph 6, p. 64; PDF p. 77, and §5.2.5.3.2
    /// paragraph 1, pp. 22-23; PDF pp. 35-36.
    BitIntLiteralOverflow {
        max_width: u64,
        unsigned:  bool,
    },
    /// A decimal constant without `u` that no signed type in its list can
    /// represent. C99 gives it no type; it is given `to` instead, an
    /// implementation choice that matches Clang.
    ///
    /// C99: §6.4.4.1 paragraphs 5-6, pp. 55-56; PDF pp. 67-68.
    ForcedSignedToUnsignedConversion {
        to: UnsignedIntegerLiteralType,
    },
    // A constant that takes a later, wider type of its list: valid C99
    // (§6.4.4.1 paragraph 5, pp. 55-56; PDF pp. 67-68), warned about for
    // portability to a narrower `long`. Neither GCC nor Clang diagnoses it.
    ForcedUnsignedPromotion {
        from: UnsignedIntegerLiteralType,
        to:   UnsignedIntegerLiteralType,
    },
    ForcedSignedPromotion {
        from: SignedIntegerLiteralType,
        to:   SignedIntegerLiteralType,
    },
    /// A `#` that begins no directive, outside a replacement list: no
    /// token of the language uses it. A `-E` text keeps it.
    ///
    /// C99: §6.10 paragraph 2, p. 146; PDF p. 158; §6.4.6 paragraph 3,
    /// p. 64; PDF p. 76.
    HashMustBeFirstCharacterOnLine,
    /// A `#` followed by neither a directive name nor a new-line: a
    /// `non-directive`, which C99 gives no meaning.
    ///
    /// C99: §6.10 paragraph 1, p. 146; PDF p. 158.
    HashMustBeFollowedByIdentifier,
    /// A `non-directive` whose name is not a directive name.
    ///
    /// C99: §6.10 paragraphs 1 and 3, pp. 146-147; PDF pp. 158-159.
    UnknownDirective,
    // C99: the `#if` expression is a `constant-expression`, §6.10.1
    // paragraph 1, p. 147; PDF p. 159, and §6.6 paragraph 1, p. 95; PDF
    // p. 107, whose operators take the operands that the syntax of §6.5,
    // pp. 67-94; PDF pp. 79-106, gives them.
    EmptyParenthesesInPreprocessorExpression,
    UnaryPlusWithoutOperand,
    UnaryMinusWithoutOperand,
    BitwiseNotWithoutOperand,
    LogicalNotWithoutOperand,
    BinaryPlusWithoutRhs,
    BinaryMinusWithoutRhs,
    MultiplyWithoutRhs,
    DivideWithoutRhs,
    ModuloWithoutRhs,
    LessThanWithoutRhs,
    LessThanEqualsWithoutRhs,
    GreaterThanWithoutRhs,
    GreaterThanEqualsWithoutRhs,
    EqualsWithoutRhs,
    NotEqualsWithoutRhs,
    LeftShiftWithoutRhs,
    RightShiftWithoutRhs,
    BitwiseAndWithoutRhs,
    BitwiseXorWithoutRhs,
    BitwiseOrWithoutRhs,
    LogicalAndWithoutRhs,
    LogicalOrWithoutRhs,
    // C99: `conditional-expression`, §6.5.15 paragraph 1, p. 90; PDF p. 102.
    TernaryOperatorWithoutMhs,
    TernaryOperatorWithoutColon,
    TernaryOperatorWithoutRhs,
    ColonWithoutMatchingQuestionMark,
    /// An evaluated comma operator, an extension under the policy.
    ///
    /// C99: §6.6 paragraph 3, p. 95; PDF p. 107.
    CommaOperatorInPreprocessorExpression(ErrorSeverity),
    BinaryOperatorInsteadOfUnaryExpressionInPreprocessorExpression(PreprocessorExpressionOperator),
    // C99: a zero divisor is undefined, §6.5.5 paragraph 5, p. 82; PDF p. 94.
    DivideByZero,
    ModuloByZero,
    // C99: a constant expression must stay in its type's range, §6.6
    // paragraph 4, p. 95; PDF p. 107, in `intmax_t` or `uintmax_t`, §6.10.1
    // paragraph 4, p. 148; PDF p. 160. Shift counts: §6.5.7 paragraph 3,
    // p. 84; PDF p. 96.
    UnaryMinusOverflow,
    BinaryPlusOverflow,
    BinaryMinusOverflow,
    MultiplyOverflow,
    DivideOverflow,
    ModuloOverflow,
    LeftShiftOverflow,
    RightShiftOverflow,
    /// C99: `( expression )`, §6.5.1 paragraph 1, p. 69; PDF p. 81.
    UnterminatedOpeningParenthesisInPreprocessorExpression,
    TildeInsteadOfBinaryOperatorInPreprocessorExpression,
    ExclamationMarkInsteadOfBinaryOperatorInPreprocessorExpression,
    /// C99: a constant expression has no function call, §6.6 paragraph 3,
    /// p. 95; PDF p. 107.
    FunctionCallOperatorNotSupportedInPreprocessorExpression,
    DefinedOperatorInsteadOfBinaryOperatorInPreprocessorExpression,
    // C99: the `#if` expression is an integer constant expression, §6.10.1
    // paragraph 1, p. 147; PDF p. 159, and §6.6 paragraph 6, p. 95; PDF
    // p. 107, with no addresses.
    AddressOfOperatorNotSupportedInPreprocessorExpression,
    DereferenceOperatorNotSupportedInPreprocessorExpression,
    ExpectedRightHandSideOfBinaryOperatorInPreprocessorExpression(PreprocessorExpressionOperator),
    NumberInsteadOfBinaryOperatorInPreprocessorExpression,
    IdentifierInsteadOfBinaryOperatorInPreprocessorExpression,
    CharacterInsteadOfBinaryOperatorInPreprocessorExpression,
    /// C99: §6.10.1 paragraph 1, p. 147; PDF p. 159.
    UnexpectedTokenInPreprocessorExpression(PreprocessorTokenType),
    /// A preprocessing token with no token's lexical form.
    ///
    /// C99: §6.4 paragraph 2, p. 49; PDF p. 61.
    UnexpectedTokenAtPhase7(PreprocessorTokenType),
    /// C99: floating constants appear in an integer constant expression only
    /// as cast operands, §6.6 paragraph 6, p. 95; PDF p. 107, and `#if` has
    /// no casts, §6.10.1 paragraph 1, p. 147; PDF p. 159.
    FloatInsteadOfIntegerInPreprocessorExpression,
    ExpectedBinaryOperatorInPreprocessorExpression,
    // C99: `defined identifier` or `defined ( identifier )`, §6.10.1
    // paragraph 1, p. 148; PDF p. 160.
    MissingOpeningParenthesisOrIdentifierInDefinedDirective(PreprocessorTokenType),
    MissingIdentifierInDefinedDirective(PreprocessorTokenType),
    MissingClosingParenthesisInDefinedDirective(PreprocessorTokenType),
    /// A `defined` operator that an object-like macro or a macro argument
    /// produced. The behavior is undefined; it is evaluated as GCC and Clang
    /// do, and like Clang's default `-Wexpansion-to-defined` it is a warning
    /// under every policy.
    ///
    /// C99: §6.10.1 paragraph 4, p. 148; PDF p. 160.
    DefinedFromObjectLikeMacroExpansion(ErrorSeverity),
    /// A `defined` operator that a function-like macro's replacement list
    /// produced. The behavior is undefined; it is evaluated as GCC and Clang
    /// do, and like Clang's pedantic `-Wexpansion-to-defined` it is an
    /// extension under the policy.
    ///
    /// C99: §6.10.1 paragraph 4, p. 148; PDF p. 160.
    DefinedFromFunctionLikeMacroExpansion(ErrorSeverity),
    // C99: `# if constant-expression` and `# elif constant-expression`,
    // §6.10 paragraph 1, p. 145; PDF p. 157.
    NoConditionInIfDirective,
    NoConditionInElifDirective,
    // C99: an `if-section` opens with an `if-group`, may hold one
    // `else-group` last, and closes with an `endif-line`, §6.10 paragraph 1,
    // p. 145; PDF p. 157.
    MoreIfDirectivesThanEndifDirectives,
    MoreEndifDirectivesThanIfDirectives,
    /// An `#elif`, or the named C23 `#elifdef` or `#elifndef`, outside a
    /// conditional.
    ElifDirectiveWithoutIfDirective(&'static str),
    ElseDirectiveWithoutIfDirective,
    ConditionalArmAfterElse(&'static str),
    /// C99: `# else new-line` and `# endif new-line`, §6.10 paragraph 1,
    /// p. 145; PDF p. 157, and footnote 147, p. 149; PDF p. 161.
    ExtraTokensAfterConditionalDirective(&'static str),
    // C99: `# ifdef identifier new-line`, §6.10 paragraph 1, p. 145; PDF
    // p. 157. The name is `ifdef` or `ifndef`, or C23's `elifdef` or
    // `elifndef`, §6.10.2 paragraph 16, p. 168; PDF p. 181.
    ExpectedIdentifierInIfdefDirective(&'static str, PreprocessorTokenType),
    ExpectedIdentifierInIfndefDirective(&'static str, PreprocessorTokenType),
    /// C99: `# define identifier`, §6.10 paragraph 1, p. 146; PDF p. 158.
    ExpectedIdentifierInDefineDirective(PreprocessorTokenType),
    /// C99: §6.10.8 paragraph 4, p. 161; PDF p. 173.
    RedefinitionOfBuiltInMacro(&'tu str),
    /// `#undef` of a predefined macro name, which stays defined.
    ///
    /// C99: §6.10.8 paragraph 4, p. 161; PDF p. 173. The rule is not a
    /// constraint, so this is a warning, like a redefinition.
    UndefinitionOfBuiltInMacro(&'tu str),
    /// An object-like macro whose replacement list follows its name with no
    /// whitespace between. The definition is kept, as GCC and Clang do.
    ///
    /// C99: §6.10.3 paragraph 3, p. 151; PDF p. 163.
    MissingWhitespaceAfterMacroName(&'tu str),
    /// `__VA_ARGS__` in a `#define` other than in the replacement list of a
    /// variadic macro. It is kept as an ordinary identifier, so this is a
    /// warning promoted to an error by pedantic-errors, as in GCC and Clang.
    ///
    /// C99: §6.10.3 paragraph 5, p. 151; PDF p. 163.
    VaArgsOutsideVariadicMacro(ExtensionPolicy),
    /// `__VA_OPT__` outside a variadic macro replacement list, retained
    /// as an identifier with a warning promoted to an error by pedantic-errors,
    /// like GCC and Clang.
    /// C23: §6.10.5p5, p. 178; PDF p. 191.
    VaOptOutsideVariadicMacro(ExtensionPolicy),
    /// A function-like macro that names one parameter twice. The definition
    /// is discarded.
    ///
    /// C99: §6.10.3 paragraph 6, p. 151; PDF p. 163.
    DuplicateMacroParameter(&'tu str),
    /// An identifier that `#if` replaces with 0, worth a warning.
    ///
    /// C99: §6.10.1 paragraph 4, p. 148; PDF p. 160.
    UndefinedIdentifierInPreprocessorExpression(&'tu str),
    /// C99: §6.10.2 paragraph 4, p. 150; PDF p. 162.
    ExpectedIncludeStringOrAngleBracketString(PreprocessorTokenType),
    /// A header name containing one of the sequences C99 §6.4.7p3 leaves
    /// undefined there: `'`, `\`, `"`, `//`, or `/*`.
    ///
    /// C99: §6.4.7 paragraph 3, pp. 64-65; PDF pp. 76-77.
    InvalidCharacterInHeaderName(&'static str),
    /// A header name without its closing `>` or `"`.
    ///
    /// C99: `header-name`, §6.4.7 paragraph 1, p. 64; PDF p. 76.
    UnterminatedHeaderName(char),
    /// A `\` in a `"…"` header name, accepted as a path character by the
    /// backslash extension.
    ///
    /// C99: undefined by §6.4.7 paragraph 3, pp. 64-65; PDF pp. 76-77; the
    /// extension is permitted by §4 paragraph 6, p. 7; PDF p. 19.
    BackslashInQuotedHeaderName(ErrorSeverity),
    UnexpectedEndOfInput(&'static str),
    /// C99: §6.10.3 paragraph 4, p. 151; PDF p. 163.
    WrongNumberOfArgumentsInFunctionLikeMacroInvocation {
        expected: usize,
        found:    usize,
    },
    /// A variadic macro invocation that supplies no argument for `...`.
    ///
    /// C99: §6.10.3 paragraph 4, p. 151; PDF p. 163, requires one; omitting
    /// it is an extension under the policy.
    MissingVariadicArgument(ErrorSeverity),
    // C99: a `#include` must name a header or source file that can be
    // processed, §6.10.2 paragraph 1, p. 149; PDF p. 161.
    HeaderNotFound {
        name:             &'tu str,
        is_system_header: bool,
        searched:         &'tu [&'tu Path],
    },
    HeaderFileInaccessible(&'tu str),
    /// C99: the nesting limit is implementation-defined, §6.10.2 paragraph 6,
    /// p. 150; PDF p. 162, and at least 15, §5.2.4.1 paragraph 1, p. 21; PDF
    /// p. 33.
    IncludeNestingLimitExceeded(usize),
    // C99: `##` is a punctuator, §6.4.6 paragraph 1, p. 63; PDF p. 75, that
    // only a replacement list gives a meaning, §6.10.3.3, p. 154; PDF p. 166.
    HashHashUsedOutsideOfMacro,
    CannotUseHashHashAfterFunctionLikeMacroCall,
    /// A `\` followed by a character that begins no escape sequence, which
    /// stands for that character, as in GCC and Clang. A warning in the
    /// `unknown-escape-sequence` group; `-pedantic-errors` makes it an error.
    ///
    /// C99: §6.4.4.4 paragraph 1 and footnote 65, pp. 59-60; PDF pp. 71-72
    /// require a diagnostic; using the character is an extension (§6.11.4,
    /// p. 163; PDF p. 175 reserves the lowercase letters).
    UnknownEscapeSequence(char),
    /// A `#line` file name that is not a path; how names map to files is the
    /// implementation's.
    ///
    /// C99: §6.10.4 paragraph 4, p. 158; PDF p. 170.
    InvalidLineFilename,
    // C99: `escape-sequence`, §6.4.4.4 paragraph 1, p. 59; PDF p. 71.
    UnterminatedEscapeSequence,
    InvalidHexEscapeSequence,
    // C99: §6.4.4.4 paragraph 9, p. 61; PDF p. 73.
    HexEscapeSequenceTooLarge,
    OctalEscapeSequenceTooLarge,
    // C99: `universal-character-name` and its constraint, §6.4.3 paragraphs
    // 1-2, p. 53; PDF p. 65.
    InvalidSmallUnicodeEscapeSequence,
    SmallUnicodeEscapeSequenceTooShort,
    InvalidLargeUnicodeEscapeSequence,
    LargeUnicodeEscapeSequenceTooSmall,
    /// An empty character constant, which matches no `c-char-sequence`, or a
    /// wide one with several characters, whose implementation-defined value
    /// bcc does not assign.
    ///
    /// C99: §6.4.4.4 paragraphs 1 and 11, pp. 59-61; PDF pp. 71-73.
    MultiCharacterLiteralsUnsupported,
    /// A macro redefined with the other form. C99 §6.10.3 paragraph 2, p.
    /// 151; PDF p. 163 requires only a diagnostic; like GCC and Clang it is
    /// a warning, an error under `-pedantic-errors`, and the new definition
    /// replaces the old.
    RedefinitionOfFunctionLikeMacroAsObjectLikeMacro(&'tu str, ExtensionPolicy),
    RedefinitionOfObjectLikeMacroAsFunctionLikeMacro(&'tu str, ExtensionPolicy),
    // C99: the `# define` forms with `identifier-list` and `...`, §6.10
    // paragraph 1, p. 146; PDF p. 158.
    ExpectedIdentifierInMacroDefinition(PreprocessorTokenType),
    VariadicMacroMustBeLastParameter(&'tu str),
    ExpectedCommaOrClosingParenthesisInMacroDefinition(PreprocessorTokenType),
    /// A macro redefined with different parameters or replacement list; a
    /// warning, an error under `-pedantic-errors`, as for the variants above.
    ///
    /// C99: §6.10.3 paragraphs 1-2, p. 151; PDF p. 163.
    MacroRedefinedWithDifferentDefinition(&'tu str, ExtensionPolicy),
    // C99: `# undef identifier new-line`, §6.10 paragraph 1, p. 146; PDF
    // p. 158.
    ExpectedIdentifierInUndefDirective(PreprocessorTokenType),
    ExpectedNewlineAfterUndefDirective(PreprocessorTokenType),
    // C99: §6.10.3.2 paragraph 1, p. 153; PDF p. 165.
    HashOperatorMustBeFollowedByAMacroArgument(PreprocessorTokenType),
    IdentifierNotMacroArgumentAfterHashOperator(&'tu str),
    // C99: §6.10.3.3 paragraph 1, p. 154; PDF p. 166.
    MissingRightHandSideOfHashHashOperator,
    MissingLeftHandSideOfHashHashOperator,
    /// A paste whose result is not one preprocessing token, which is
    /// undefined.
    ///
    /// C99: §6.10.3.3 paragraph 3, p. 154; PDF p. 166.
    TokenMergingError(&'tu str, &'tu str),
    // C99: `# line digit-sequence "s-char-sequence(opt)" new-line`, after
    // macro replacement, §6.10.4 paragraphs 3-5, p. 158; PDF p. 170.
    MissingNumberInLineDirective(PreprocessorTokenType),
    MissingNewlineAfterLineDirective(PreprocessorTokenType),
    LineDirectiveIsNotASimpleDigitSequence,
    /// A line-marker flag out of GCC's order `[1|2] [3 [4]]`, or not a
    /// flag at all; the flags after it are ignored, as in GCC.
    /// GNU extension: GCC preprocessor manual, "Preprocessor Output".
    InvalidLineMarkerFlag(&'tu str),
    /// A `#line` number above 2147483647. As in Clang, a number up to
    /// 4294967295 is applied and reported only under -pedantic; a larger one
    /// is an error and is ignored.
    ///
    /// C99: §6.10.4 paragraph 3, p. 158; PDF p. 170.
    LineDirectiveNumberTooLarge(&'tu str, ErrorSeverity),
    /// A `#line` number that specifies zero, which is undefined. As in
    /// Clang, it is applied and reported only under -pedantic
    /// (`-Wgnu-zero-line-directive`).
    ///
    /// C99: §6.10.4 paragraph 3, p. 158; PDF p. 170.
    LineDirectiveNumberZero(&'tu str, ErrorSeverity),
    /// A nonzero `#line` number (a line marker's when the field is true)
    /// written with a leading zero, which is still decimal: Clang warns
    /// that it is not octal, in no group.
    ///
    /// C99: §6.10.4 paragraph 3, p. 158; PDF p. 170.
    LineNumberLeadingZero(bool),
    /// A wide string literal as the `#line` file name; the name is ignored.
    ///
    /// C99: §6.10.4 paragraph 1, p. 158; PDF p. 170.
    WideStringInLineDirective,
    /// A `u`, `U` or `u8` string literal as the `#line` file name; the name
    /// is ignored. The field is the encoding prefix.
    ///
    /// C11: §6.10.4 paragraph 1, p. 173; PDF p. 191.
    EncodedStringInLineDirective(&'static str),
    // C99: `_Pragma ( string-literal )`, §6.10.9 paragraph 1, p. 161; PDF
    // p. 173.
    MissingOpeningParenthesisInPragmaOperator(PreprocessorTokenType),
    MissingClosingParenthesisInPragmaOperator(PreprocessorTokenType),
    MissingStringLiteralInPragmaOperator(PreprocessorTokenType),
    /// A pragma bcc does not recognize, which is ignored.
    ///
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    UnknownPragmaDirective,
    /// GCC's words for a pragma it does not know: the pragma's first one or
    /// two names, as `ignoring '#pragma omp parallel'`.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    IgnoredPragma(&'tu str),
    /// Clang's `#pragma ms_struct` with an operand other than `on`, `off`
    /// or `reset`, or with tokens after it (`extra_tokens`), which it
    /// ignores.
    /// Clang: `PragmaMSStructHandler` in `clang/lib/Parse/ParsePragma.cpp`.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    MsStructPragma {
        extra_tokens: bool,
    },
    /// `#pragma ms_struct on` on MinGW under `-mno-ms-bitfields`, which bcc
    /// does not carry out: its Microsoft bit-field layout there follows
    /// GCC, where Clang's `ms_struct` layout differs.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    MsStructPragmaNotApplied,
    /// Clang: `__has_warning` given a string that is not `-W` and a name,
    /// which answers 0.
    /// Clang extension: Clang Language Extensions, "`__has_warning`".
    MalformedWarningCheck,
    /// A malformed `#pragma weak`: no identifier where one belongs, or tokens
    /// after the operands (`extra_tokens`). Clang ignores the pragma either
    /// way (`-Wignored-pragmas`); GCC ignores it when it is malformed and
    /// carries it out despite the junk after it (`-Wpragmas`, `gcc`).
    /// Clang: `PragmaWeakHandler` in `clang/lib/Parse/ParsePragma.cpp`; GCC:
    /// `handle_pragma_weak` in `gcc/c-family/c-pragma.cc`.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    WeakPragma {
        gcc:          bool,
        extra_tokens: bool,
    },
    /// A `#pragma clang fp` setting bcc does not carry out (an exception
    /// mode or evaluation method other than its own), as option and value.
    /// Clang: `PragmaFPHandler` in `clang/lib/Parse/ParsePragma.cpp`.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    ClangFpPragmaNotApplied(&'tu str, &'tu str),
    /// C99: §6.10.6 paragraph 2, p. 159; PDF p. 171.
    UnknownPragmaSTDCArgument(&'tu str),
    /// A `#pragma STDC FENV_ROUND` that Clang ignores or reports, or one
    /// naming a direction bcc cannot compute in.
    /// C23 (N3220): §7.6.2 paragraphs 1-3, p. 213; PDF p. 226.
    FenvRound(FenvRoundProblem),
    // C99: `#pragma once` is an implementation-defined pragma, §6.10.6
    // paragraph 1, p. 159; PDF p. 171.
    ExtraTokensAfterPragmaOnce(PreprocessorTokenType),
    /// C99: §6.10.9 paragraph 1, p. 161; PDF p. 173.
    ExtraTokensAfterPragmaOperator,
    /// C99: after replacement the directive must match `# include
    /// <h-char-sequence>` or `# include "q-char-sequence"`, §6.10.2
    /// paragraph 4, p. 150; PDF p. 162.
    ExtraTokensAfterIncludeDirective,
    // C99: `# ifdef identifier new-line`, §6.10 paragraph 1, p. 145; PDF
    // p. 157, named as for `ExpectedIdentifierInIfdefDirective`.
    ExtraTokensAfterIfdefDirective(&'static str),
    ExtraTokensAfterIfndefDirective(&'static str),
    // C99: `#pragma STDC` takes a pragma name and an `on-off-switch`,
    // §6.10.6 paragraph 2, p. 159; PDF p. 171.
    STDCPragmaDirectiveWithoutArgument,
    STDCPragmaDirectiveWithoutOnOffSwitch,
    MissingOnOffSwitchInSTDCPragma(&'tu str),
    PragmaOnceInNonHeader,
    /// GCC: a directive it keeps only for compatibility (`#assert`,
    /// `#unassert`, `#import`), which `-Wdeprecated` reports unless
    /// `-pedantic` reports it as an extension (`directive_diagnostics` in
    /// GCC 14's `libcpp/directives.cc`).
    DeprecatedDirective(&'static str),
    /// Clang: `#import`, a language extension `-pedantic` reports
    /// (`ext_pp_import_directive`).
    ImportExtension,
    /// `#pragma GCC system_header` in the primary source file, which is never
    /// a system header; the pragma is ignored, as in GCC and Clang. An
    /// implementation-defined pragma, C99 §6.10.6 paragraph 1, p. 159; PDF
    /// p. 171.
    SystemHeaderPragmaInMainFile,
    /// `#` spelled an argument ending in an odd `\`, which would escape
    /// the closing quote; the final `\` is dropped, as GCC and Clang drop
    /// it with this warning. C99: the result is not a valid character
    /// string literal, so the behavior is undefined, §6.10.3.2 paragraph 2,
    /// p. 153; PDF p. 165.
    StringizedTrailingBackslash,
    /// GCC's `#pragma scalar_storage_order` without `big-endian`,
    /// `little-endian` or `default` (`missing` when no identifier follows),
    /// which GCC ignores with a `-Wpragmas` warning. C99: implementation-
    /// defined pragma behavior, §6.10.6p1, p. 159; PDF p. 171. GCC manual,
    /// "Scalar Storage Order Pragmas".
    /// A `#pragma GCC diagnostic` or `#pragma clang diagnostic` that sets
    /// nothing, or that names an option that controls nothing.
    /// GCC: <https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html>.
    /// C99: implementation-defined pragma behavior, §6.10.6 paragraph 1,
    /// p. 159; PDF p. 171.
    PragmaDiagnostic(PragmaDiagnosticProblem<'tu>),
    /// A `#pragma GCC target` or one of its option pragmas that GCC
    /// ignores, in GCC's words (`pragma_target.rs`).
    /// C99: implementation-defined pragma behavior, §6.10.6 paragraph 1,
    /// p. 159; PDF p. 171.
    TargetPragma(TargetPragmaProblem<'tu>),
    StorageOrderPragmaOperand {
        missing: bool,
    },
    /// TCC's `#pragma comment` not in the form `comment(kind, "text")`,
    /// which TCC refuses with this error. C99: implementation-defined
    /// pragma behavior, §6.10.6p1, p. 159; PDF p. 171.
    MalformedTccPragma,
    /// An option in TCC's `#pragma comment(option, "...")` that bcc does
    /// not apply from a pragma, and why. C99: §6.10.6p1, p. 159; PDF p. 171.
    TccPragmaOption {
        option: &'tu str,
        reason: &'static str,
    },
    /// TCC's `#pragma comment(lib, "name")` naming a library bcc's link
    /// does not already have, which TCC would add. C99: §6.10.6p1, p. 159;
    /// PDF p. 171.
    TccPragmaLibrary(&'tu str),
    /// An integer constant whose digits overflow 64 bits, or a decimal one
    /// without `u` of 2^63 or more, which TCC 0.9.27 takes with a warning,
    /// as its wrapped value (`parse_number` in `tccpp.c`). C99: §6.4.4.1
    /// paragraph 6, p. 56; PDF p. 68.
    TccIntegerOverflow,
    /// A character constant of more than one character in a conditional
    /// directive, or a wide one anywhere, which TCC 0.9.27 reports as it
    /// reads it (`parse_escape_string` in `tccpp.c`); semantic analysis
    /// reports the others. C99: §6.4.4.4 paragraphs 10-11, p. 61; PDF p. 73.
    TccMulticharacterConstant,
    /// A wide character constant that takes more than one `wchar_t` unit
    /// (several characters, or one outside the BMP where `wchar_t` is 16
    /// bits): GCC warns and keeps the last unit (`cpp_interpret_charconst`
    /// in libcpp's `charset.cc`). The value is implementation-defined.
    /// C99: §6.4.4.4 paragraph 11, p. 61; PDF p. 73.
    GccWideCharacterTooLong,
    /// `#include_next` or `__has_include_next`, named by the payload, in the
    /// primary source file, where there is no entry to continue after; the
    /// lookup searches as `#include` would, as GCC's and Clang's do. The
    /// directive is an extension (C99 §4p6, p. 7; PDF p. 19) over
    /// implementation-defined header places, §6.10.2 paragraphs 2-3, pp.
    /// 149-150; PDF pp. 161-162.
    IncludeNextInPrimarySource(&'static str),
    /// `#include_next` or `__has_include_next` in a header with no
    /// configured search entry to continue after: one found by an absolute
    /// path, or beside the primary source file or such a header. The lookup
    /// searches exactly as `#include` would, as Clang's does
    /// (`-Winclude-next-absolute-path`). C99: §4p6, p. 7; PDF p. 19;
    /// §6.10.2 paragraphs 2-3, pp. 149-150; PDF pp. 161-162.
    IncludeNextWithoutSearchEntry(&'static str),
    /// C99: §6.10.5 paragraph 1, p. 159; PDF p. 171; translation fails,
    /// §4 paragraph 4, p. 7; PDF p. 19.
    ErrorDirective(&'tu str),
    /// Clang `#pragma clang deprecated(name[, message])` warning.
    /// C99: implementation-defined pragma behavior, §6.10.6p1, p. 159;
    /// PDF p. 171.
    DeprecatedMacro(&'tu DeprecatedMacroDiagnostic<'tu>),
    /// The message of `#pragma GCC warning` (`error` false) or `#pragma GCC
    /// error` (`error` true); only the error fails translation, as in GCC
    /// and Clang. C99: implementation-defined pragma behavior, §6.10.6p1,
    /// p. 159; PDF p. 171. GCC: "Diagnostic Pragmas".
    PragmaMessage {
        error:   bool,
        message: &'tu str,
    },
    /// A directive C23 adds, written before C23 where the extension policy
    /// asks for a report, at the severity it gives: `#warning`, which GCC
    /// and Clang read in every mode, and `#elifdef`, `#elifndef` and
    /// `#embed`, which GNU modes read. C99 leaves each a non-directive
    /// (§6.10 paragraph 1, pp. 145-146; PDF pp. 157-158).
    /// C23: §6.10.2 paragraph 2, p. 166; PDF p. 179; §6.10.4.1 paragraph 7,
    /// p. 171; PDF p. 184; §6.10.7 paragraph 1, p. 186; PDF p. 199.
    DirectiveExtension(C23Directive, ErrorSeverity),
    /// Clang's `-Wc23-extensions` report of `#elifdef`, `#elifndef` or
    /// `#embed` before C23, a warning by default
    /// ([`crate::configuration::CompilerConfiguration::reports_c23_directives`]).
    /// Clang extension: Clang 23, `DiagnosticLexKinds.td`,
    /// `ext_c23_pp_directive` and `ext_pp_embed_directive`.
    C23DirectiveExtension(C23Directive),
}

/// A directive that C23 adds and GCC or Clang read in earlier modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum C23Directive {
    Warning,
    Elifdef,
    Elifndef,
    Embed,
}

impl C23Directive {
    /// The directive's name, without its `#`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Warning => "warning",
            | Self::Elifdef => "elifdef",
            | Self::Elifndef => "elifndef",
            | Self::Embed => "embed",
        }
    }
}

/// Owned related locations for Clang's implementation-defined pragma warning.
/// C99: §6.10.6p1, p. 159; PDF p. 171; macro rescanning §6.10.3.4p1,
/// p. 155; PDF p. 167.
#[derive(Debug)]
pub(crate) struct DeprecatedMacroDiagnostic<'tu> {
    pub(super) name:       &'tu str,
    pub(super) message:    Option<&'tu str>,
    pub(super) marked_at:  SourceVector,
    pub(super) expansions: &'tu [MacroExpansionNote<'tu>],
}

/// A macro replacement's spelling location, retained independently of frames.
/// C99: §6.10.3.4p1, p. 155; PDF p. 167.
#[derive(Debug, Clone)]
pub(super) struct MacroExpansionNote<'tu> {
    pub(super) name:     &'tu str,
    pub(super) location: SourceVector,
}

/// The directives of C99 §6.10, for suggestions.
const DIRECTIVE_NAMES: [&str; 12] = [
    "if", "ifdef", "ifndef", "elif", "else", "endif", "include", "define", "undef", "line",
    "error", "pragma",
];

const DIRECTIVE_LIST_NOTE: &str = "C99 §6.10: the directives are `#if`, `#ifdef`, `#ifndef`, \
                                   `#elif`, `#else`, `#endif`, `#include`, `#define`, `#undef`, \
                                   `#line`, `#error`, and `#pragma`";

const IF_EXPRESSION_NOTE: &str =
    "C99 §6.10.1p1: the condition must be an integer constant expression";

const ESCAPE_LIST_NOTE: &str = "C99 §6.4.4.4: the escapes are `\\'`, `\\\"`, `\\?`, `\\\\`, \
                                `\\a`, `\\b`, `\\f`, `\\n`, `\\r`, `\\t`, `\\v`, octal `\\ooo`, \
                                hexadecimal `\\xhh`, and universal `\\uXXXX` or `\\UXXXXXXXX`";

impl PreprocessorErrorType<'_> {
    /// Describes the error; `spelling` is the source text it points at, used
    /// to name what was actually written.
    #[expect(
        clippy::too_many_lines,
        reason = "One exhaustive table keeps every preprocessor message reviewable in one place."
    )]
    fn explain_in<'d>(&self, arena: &'d Bump, spelling: Option<&str>) -> Explanation<'d> {
        let new = |message: &'d str| Explanation::new(arena, message);
        let titled = |title: &'static str| match spelling {
            | Some(spelling) => format_in!(arena, "{title} {}", quote_spelling(spelling)),
            | None => title,
        };
        let missing_operand = |operator: &str, side: &str| {
            new(format_in!(
                arena,
                "expected an expression {side} `{operator}`"
            ))
            .label(format_in!(arena, "`{operator}` needs an operand here"))
        };
        let defined_from_expansion = || {
            new("macro expansion producing `defined` has undefined behavior")
                .label("this macro expansion produces `defined`")
                .note(
                    "C99 §6.10.1p4: the behavior is undefined if macro replacement generates \
                     `defined`; it is evaluated as GCC and Clang do",
                )
        };
        let overflow = |operation: &str| {
            new(format_in!(
                arena,
                "{operation} overflows in `#if` expression"
            ))
            .label("the result is out of range")
            .note(
                "C99 §6.10.1p4: `#if` arithmetic uses `intmax_t` and `uintmax_t`, and §6.6p4 \
                 requires constant expressions to stay in range",
            )
        };
        let instead_of_operator = |found: &dyn Display| {
            new(format_in!(arena, "expected an operator, found {found}"))
                .label("expected a binary operator before this")
                .note("operands in an `#if` expression must be joined by operators")
        };
        match self {
            | Self::InvalidHexadecimalFloatLiteral =>
                new(titled("invalid hexadecimal floating constant"))
                    .label("not a valid hexadecimal floating constant")
                    .note(
                        "C99 §6.4.4.2: a hexadecimal floating constant needs hexadecimal digits \
                         and a binary exponent, as in `0x1.8p3`",
                    ),
            | Self::InvalidDecimalFloatLiteral => new(titled("invalid floating constant"))
                .label("not a valid floating constant")
                .note(
                    "C99 §6.4.4.2: a floating constant is digits with a `.` or an exponent and an \
                     optional `f`, `F`, `l`, or `L` suffix, as in `1.5`, `2e10`, or `.5f`",
                ),
            | Self::FloatConstantOutOfRange { type_name, error } => match error {
                | FloatRangeError::Overflow => new(format_in!(
                    arena,
                    "floating constant is too large for `{type_name}`"
                ))
                .label("this value becomes infinity")
                .note("C99 §6.4.4p2: the value of a constant must be representable in its type"),
                | FloatRangeError::Underflow => new(format_in!(
                    arena,
                    "floating constant is too small for `{type_name}`"
                ))
                .label("this nonzero value becomes zero")
                .note("C99 §6.4.4p2: the value of a constant must be representable in its type"),
            },
            | Self::InvalidHexadecimalIntegerLiteral =>
                new(titled("invalid hexadecimal integer constant"))
                    .label("not a valid hexadecimal constant")
                    .note(
                        "C99 §6.4.4.1: hexadecimal digits are `0`-`9`, `a`-`f`, and `A`-`F`, \
                         optionally followed by an integer suffix such as `u`, `l`, or `ull`",
                    ),
            | Self::InvalidBinaryIntegerLiteral => new(titled("invalid binary integer constant"))
                .label("not a valid binary constant")
                .note("binary digits are `0` and `1`"),
            | Self::InvalidOctalIntegerLiteral => new(titled("invalid octal integer constant"))
                .label("not a valid octal constant")
                .note(
                    "C99 §6.4.4.1: a constant starting with `0` is octal, and octal digits are \
                     `0`-`7`",
                ),
            | Self::InvalidDecimalIntegerLiteral => new(titled("invalid integer constant"))
                .label("not a valid integer constant")
                .note(
                    "C99 §6.4.4.1: an integer constant is digits followed by an optional suffix \
                     such as `u`, `l`, `ll`, or `ull`",
                ),
            | Self::IntegerLiteralOverflow => new("integer constant is too large")
                .label("does not fit in `unsigned long long`")
                .note("the largest integer type, `unsigned long long`, has 64 bits"),
            // GCC 14: "integer constant is too large for '_BitInt(65535)'
            // type"; Clang 23: "... to be represented in any signed integer
            // type".
            | Self::BitIntLiteralOverflow {
                max_width,
                unsigned,
            } => {
                let sign = if *unsigned { "unsigned " } else { "" };
                let with_sign = if *unsigned { "" } else { ", with its sign bit" };
                new(format_in!(
                    arena,
                    "integer constant is too large for `{sign}_BitInt({max_width})`"
                ))
                .label(format_in!(
                    arena,
                    "needs more than {max_width} bits{with_sign}"
                ))
                .note(format_in!(
                    arena,
                    "the widest bit-precise integer type on this target, \
                     `{sign}_BitInt({max_width})`, has {max_width} bits (`BITINT_MAXWIDTH`)"
                ))
            },
            | Self::ForcedSignedToUnsignedConversion { to } =>
                new("integer constant is so large that it is unsigned")
                    .label(format_in!(
                        arena,
                        "this constant has type `{}`",
                        to.spelling()
                    ))
                    .note(
                        "C99 §6.4.4.1p5-6: no signed type in a decimal constant's list can \
                         represent this value, so C99 gives it no type",
                    )
                    .help("add a `u` suffix to make the unsigned type explicit"),
            | Self::ForcedUnsignedPromotion { from, to } => new(format_in!(
                arena,
                "integer constant does not fit in `{}`",
                from.spelling()
            ))
            .label(format_in!(
                arena,
                "this constant has type `{}`",
                to.spelling()
            )),
            | Self::ForcedSignedPromotion { from, to } => new(format_in!(
                arena,
                "integer constant does not fit in `{}`",
                from.spelling()
            ))
            .label(format_in!(
                arena,
                "this constant has type `{}`",
                to.spelling()
            )),
            | Self::HashMustBeFirstCharacterOnLine => new("stray `#` in program")
                .label("this `#` begins no directive")
                .note(
                    "C99 §6.10p2: `#` begins a directive only as the first token on a line of the \
                     source; elsewhere it is valid only inside a function-like macro definition",
                ),
            | Self::HashMustBeFollowedByIdentifier => new(match spelling {
                | Some(spelling) => format_in!(
                    arena,
                    "expected a directive name after `#`, found {}",
                    quote_spelling(spelling)
                ),
                | None => "expected a directive name after `#`, found a token",
            })
            .label("expected a directive name")
            .note(DIRECTIVE_LIST_NOTE),
            | Self::UnknownDirective => {
                let name = spelling.unwrap_or_default();
                let explanation = new(format_in!(
                    arena,
                    "unknown preprocessing directive `#{name}`"
                ))
                .label("not a C99 directive")
                .note(DIRECTIVE_LIST_NOTE);
                match closest_match(arena, name, &DIRECTIVE_NAMES) {
                    | Some(suggestion) =>
                        explanation.help(format_in!(arena, "did you mean `#{suggestion}`?")),
                    | None => explanation,
                }
            },
            | Self::EmptyParenthesesInPreprocessorExpression =>
                new("expected an expression inside `()`")
                    .label("empty parentheses")
                    .note(IF_EXPRESSION_NOTE),
            | Self::UnaryPlusWithoutOperand | Self::BinaryPlusWithoutRhs =>
                missing_operand("+", "after"),
            | Self::UnaryMinusWithoutOperand | Self::BinaryMinusWithoutRhs =>
                missing_operand("-", "after"),
            | Self::BitwiseNotWithoutOperand => missing_operand("~", "after"),
            | Self::LogicalNotWithoutOperand => missing_operand("!", "after"),
            | Self::MultiplyWithoutRhs => missing_operand("*", "after"),
            | Self::DivideWithoutRhs => missing_operand("/", "after"),
            | Self::ModuloWithoutRhs => missing_operand("%", "after"),
            | Self::LessThanWithoutRhs => missing_operand("<", "after"),
            | Self::LessThanEqualsWithoutRhs => missing_operand("<=", "after"),
            | Self::GreaterThanWithoutRhs => missing_operand(">", "after"),
            | Self::GreaterThanEqualsWithoutRhs => missing_operand(">=", "after"),
            | Self::EqualsWithoutRhs => missing_operand("==", "after"),
            | Self::NotEqualsWithoutRhs => missing_operand("!=", "after"),
            | Self::LeftShiftWithoutRhs => missing_operand("<<", "after"),
            | Self::RightShiftWithoutRhs => missing_operand(">>", "after"),
            | Self::BitwiseAndWithoutRhs => missing_operand("&", "after"),
            | Self::BitwiseXorWithoutRhs => missing_operand("^", "after"),
            | Self::BitwiseOrWithoutRhs => missing_operand("|", "after"),
            | Self::LogicalAndWithoutRhs => missing_operand("&&", "after"),
            | Self::LogicalOrWithoutRhs => missing_operand("||", "after"),
            | Self::TernaryOperatorWithoutColon =>
                new("expected `:` after `?` in preprocessor expression")
                    .label("this conditional operator has no colon"),
            | Self::TernaryOperatorWithoutMhs => missing_operand("?", "after"),
            | Self::TernaryOperatorWithoutRhs => missing_operand(":", "after"),
            | Self::ExpectedRightHandSideOfBinaryOperatorInPreprocessorExpression(operator) =>
                missing_operand(operator.spelling(), "after"),
            | Self::BinaryOperatorInsteadOfUnaryExpressionInPreprocessorExpression(operator) =>
                missing_operand(operator.spelling(), "before"),
            | Self::ColonWithoutMatchingQuestionMark => new("`:` without a matching `?`")
                .label("no `?` precedes this `:` in the same parentheses"),
            | Self::CommaOperatorInPreprocessorExpression(_) =>
                new("comma operator in `#if` expression")
                    .label("evaluated comma operator")
                    .note(
                        "C99 §6.6p3: constant expressions shall not contain comma operators, \
                         except within an operand that is not evaluated",
                    ),
            | Self::DivideByZero => new("division by zero in `#if` expression")
                .label("the divisor is zero")
                .note("C99 §6.5.5p5: the result of `/` by zero is undefined"),
            | Self::ModuloByZero => new("remainder by zero in `#if` expression")
                .label("the divisor is zero")
                .note("C99 §6.5.5p5: the result of `%` by zero is undefined"),
            | Self::UnaryMinusOverflow => overflow("negation"),
            | Self::BinaryPlusOverflow => overflow("addition"),
            | Self::BinaryMinusOverflow => overflow("subtraction"),
            | Self::MultiplyOverflow => overflow("multiplication"),
            | Self::DivideOverflow => overflow("division"),
            | Self::ModuloOverflow => overflow("remainder"),
            | Self::LeftShiftOverflow => overflow("left shift"),
            | Self::RightShiftOverflow => overflow("right shift"),
            | Self::UnterminatedOpeningParenthesisInPreprocessorExpression =>
                new("unclosed `(` in `#if` expression").label("expected `)`"),
            | Self::TildeInsteadOfBinaryOperatorInPreprocessorExpression =>
                instead_of_operator(&"`~`"),
            | Self::ExclamationMarkInsteadOfBinaryOperatorInPreprocessorExpression =>
                instead_of_operator(&"`!`"),
            | Self::NumberInsteadOfBinaryOperatorInPreprocessorExpression =>
                instead_of_operator(&PreprocessorTokenType::Number.found(spelling)),
            | Self::IdentifierInsteadOfBinaryOperatorInPreprocessorExpression =>
                instead_of_operator(&PreprocessorTokenType::Identifier.found(spelling)),
            | Self::CharacterInsteadOfBinaryOperatorInPreprocessorExpression =>
                instead_of_operator(&PreprocessorTokenType::Character.found(spelling)),
            | Self::DefinedOperatorInsteadOfBinaryOperatorInPreprocessorExpression =>
                instead_of_operator(&"`defined`"),
            | Self::ExpectedBinaryOperatorInPreprocessorExpression =>
                new("expected an operator between the operands of `#if`")
                    .label("the expression ends with an operand still unjoined")
                    .note(IF_EXPRESSION_NOTE),
            | Self::AddressOfOperatorNotSupportedInPreprocessorExpression =>
                new("`&` cannot take an address in `#if` expression")
                    .label("addresses do not exist during preprocessing")
                    .note(IF_EXPRESSION_NOTE),
            | Self::DereferenceOperatorNotSupportedInPreprocessorExpression =>
                new("`*` cannot dereference in `#if` expression")
                    .label("pointers do not exist during preprocessing")
                    .note(IF_EXPRESSION_NOTE),
            | Self::FunctionCallOperatorNotSupportedInPreprocessorExpression =>
                new("function call in `#if` expression")
                    .label("functions cannot be called during preprocessing")
                    .note(
                        "C99 §6.10.1p4: identifiers that are not macros evaluate to `0`, so this \
                         looks like a call of an undefined function-like macro",
                    )
                    .help("define the function-like macro before this directive"),
            | Self::FloatInsteadOfIntegerInPreprocessorExpression =>
                new("floating constant in `#if` expression")
                    .label("not an integer")
                    .note(IF_EXPRESSION_NOTE),
            | Self::UnexpectedTokenInPreprocessorExpression(kind) => new(format_in!(
                arena,
                "unexpected {} in `#if` expression",
                kind.found(spelling)
            ))
            .label("not valid in an integer constant expression")
            .note(IF_EXPRESSION_NOTE),
            | Self::UnexpectedTokenAtPhase7(kind) => new(format_in!(
                arena,
                "stray {} in program",
                kind.found(spelling)
            ))
            .label("only meaningful inside a preprocessing directive"),
            | Self::MissingOpeningParenthesisOrIdentifierInDefinedDirective(kind) =>
                new(format_in!(
                    arena,
                    "expected a macro name after `defined`, found {}",
                    kind.found(spelling)
                ))
                .label("expected a macro name")
                .note("C99 §6.10.1p1: write `defined NAME` or `defined(NAME)`"),
            | Self::MissingIdentifierInDefinedDirective(kind) => new(format_in!(
                arena,
                "expected a macro name inside `defined(`, found {}",
                kind.found(spelling)
            ))
            .label("expected a macro name")
            .note("C99 §6.10.1p1: write `defined NAME` or `defined(NAME)`"),
            | Self::MissingClosingParenthesisInDefinedDirective(kind) => new(format_in!(
                arena,
                "expected `)` to close `defined(`, found {}",
                kind.found(spelling)
            ))
            .label("expected `)`"),
            | Self::DefinedFromObjectLikeMacroExpansion(_) => defined_from_expansion().help(
                "test the macro name in `#if defined(NAME)` and define this macro as `1` or `0` \
                 instead",
            ),
            | Self::DefinedFromFunctionLikeMacroExpansion(_) => defined_from_expansion(),
            | Self::NoConditionInIfDirective => new("`#if` with no condition")
                .label("expected an expression")
                .help("write the condition to test, as in `#if VERSION >= 2`"),
            | Self::NoConditionInElifDirective => new("`#elif` with no condition")
                .label("expected an expression")
                .help("write the condition to test, or use `#else`"),
            | Self::MoreIfDirectivesThanEndifDirectives => new(format_in!(
                arena,
                "unterminated `#{}`",
                spelling.unwrap_or("if")
            ))
            .label("this conditional has no matching `#endif`")
            .help("add `#endif` where the conditional section should end"),
            | Self::MoreEndifDirectivesThanIfDirectives =>
                new("`#endif` without `#if`").label("no conditional directive is open here"),
            | Self::ElifDirectiveWithoutIfDirective(name) =>
                new(format_in!(arena, "`#{name}` without `#if`"))
                    .label("no conditional directive is open here"),
            | Self::ConditionalArmAfterElse(name) =>
                new(format_in!(arena, "`#{name}` after `#else`"))
                    .label("the final arm of this conditional has already begun")
                    .note("C99 §6.10.1: a conditional group permits one final #else arm"),
            | Self::ExtraTokensAfterConditionalDirective(name) =>
                new(format_in!(arena, "extra tokens after `#{name}`"))
                    .label("expected the end of the directive"),
            | Self::ElseDirectiveWithoutIfDirective =>
                new("`#else` without `#if`").label("no conditional directive is open here"),
            | Self::ExpectedIdentifierInIfdefDirective(name, kind)
            | Self::ExpectedIdentifierInIfndefDirective(name, kind) => new(format_in!(
                arena,
                "expected a macro name after `#{name}`, found {}",
                kind.found(spelling)
            ))
            .label("expected a macro name"),
            | Self::ExpectedIdentifierInDefineDirective(kind) => new(format_in!(
                arena,
                "expected a macro name after `#define`, found {}",
                kind.found(spelling)
            ))
            .label("expected a macro name")
            .note("C99 §6.10.3: a macro name is an identifier"),
            | Self::RedefinitionOfBuiltInMacro(name)
                if super::language_features::overridable_gnu_builtin(name) =>
                new(format_in!(arena, "redefining builtin macro `{name}`"))
                    .label("replacement overrides the implementation definition"),
            | Self::RedefinitionOfBuiltInMacro(name) => new(format_in!(
                arena,
                "cannot redefine predefined macro `{name}`"
            ))
            .label("predefined by the implementation")
            .note("C99 §6.10.8p4: predefined macro names shall not be redefined"),
            | Self::UndefinitionOfBuiltInMacro(name)
                if super::language_features::overridable_gnu_builtin(name) =>
                new(format_in!(arena, "undefining builtin macro `{name}`"))
                    .label("implementation definition removed"),
            | Self::UndefinitionOfBuiltInMacro(name) => new(format_in!(
                arena,
                "cannot undefine predefined macro `{name}`"
            ))
            .label("predefined by the implementation")
            .note("C99 §6.10.8p4: predefined macro names shall not be undefined"),
            | Self::MissingWhitespaceAfterMacroName(name) => new(format_in!(
                arena,
                "missing whitespace after the macro name `{name}`"
            ))
            .label("the replacement list starts here")
            .note(
                "C99 §6.10.3p3: an object-like macro's name and replacement list are separated by \
                 whitespace",
            ),
            | Self::VaArgsOutsideVariadicMacro(_) =>
                new("`__VA_ARGS__` can only appear in the replacement list of a variadic macro")
                    .label("not in a variadic macro's replacement list")
                    .note(
                        "C99 §6.10.3p5: `__VA_ARGS__` is reserved for macros whose parameters end \
                         in `...`",
                    ),
            | Self::VaOptOutsideVariadicMacro(_) =>
                new("`__VA_OPT__` can only appear in the replacement list of a variadic macro")
                    .label("not in a variadic macro's replacement list")
                    .note(
                        "C23 §6.10.5p5: `__VA_OPT__` is reserved for macros whose parameters end \
                         in `...`",
                    ),
            | Self::DuplicateMacroParameter(name) =>
                new(format_in!(arena, "duplicate macro parameter `{name}`"))
                    .label("already a parameter of this macro")
                    .note("C99 §6.10.3p6: parameter names must be unique; the macro is not defined"),
            | Self::UndefinedIdentifierInPreprocessorExpression(name) => new(format_in!(
                arena,
                "`{name}` is not defined; it evaluates to 0"
            ))
            .label("not a macro")
            .note(
                "C99 §6.10.1p4: identifiers that are not macro names are replaced with `0` in \
                 `#if`",
            )
            .help(format_in!(
                arena,
                "use `defined({name})` to test whether it is defined"
            )),
            | Self::ExpectedIncludeStringOrAngleBracketString(kind) => new(format_in!(
                arena,
                "expected a header name after `#include`, found {}",
                kind.found(spelling)
            ))
            .label("expected `\"file.h\"` or `<file.h>`")
            .note(
                "C99 §6.10.2: `#include` takes `\"name\"`, `<name>`, or macros that expand to one \
                 of them",
            ),
            | Self::InvalidCharacterInHeaderName(sequence) => new(format_in!(
                arena,
                "header name in `#include` cannot contain `{sequence}`"
            ))
            .label("not allowed in a header name")
            .note(
                "C99 §6.4.7p3: the behavior is undefined if `'`, `\\`, `//`, or `/*` occurs in a \
                 header name, or `\"` occurs between `<` and `>`",
            ),
            | Self::UnterminatedHeaderName(delimiter) => new(format_in!(
                arena,
                "header name in `#include` is missing its closing `{delimiter}`"
            ))
            .label(format_in!(arena, "expected `{delimiter}` here"))
            .note("C99 §6.4.7p1: a header name is `<h-char-sequence>` or `\"q-char-sequence\"`")
            .help(format_in!(
                arena,
                "close the header name with `{delimiter}` on this line"
            )),
            | Self::BackslashInQuotedHeaderName(_) =>
                new("a backslash in a header name is an extension")
                    .label("read as a path character")
                    .note("C99 §6.4.7p3: the behavior is undefined if `\\` occurs in a header name"),
            | Self::UnexpectedEndOfInput(activity) => new(format_in!(
                arena,
                "unexpected end of file while {}",
                activity.trim_end_matches('.')
            ))
            .label("the file ends here"),
            | Self::WrongNumberOfArgumentsInFunctionLikeMacroInvocation { expected, found } =>
                new(format_in!(
                    arena,
                    "this macro takes {} but {} {} supplied",
                    count_of(*expected, "argument"),
                    count_of(*found, "argument"),
                    if *found == 1 { "was" } else { "were" }
                ))
                .label(format_in!(
                    arena,
                    "expected {}",
                    count_of(*expected, "argument")
                ))
                .note(
                    "C99 §6.10.3p4: an invocation must supply one argument per parameter, plus \
                     any for `...`",
                ),
            | Self::MissingVariadicArgument(_) =>
                new("this invocation supplies no argument for `...`")
                    .label("`__VA_ARGS__` is empty here")
                    .note(
                        "C99 §6.10.3p4: an invocation of a macro with `...` must supply more \
                         arguments than the macro has named parameters",
                    ),
            | Self::HeaderNotFound {
                name,
                is_system_header,
                searched,
            } => {
                let mut explanation = new(format_in!(arena, "cannot find header `{name}`"))
                    .label("not found in any search directory");
                if searched.is_empty() {
                    explanation =
                        explanation.note("the path is absolute; no directory was searched");
                } else {
                    let mut note = ArenaString::new_in(arena);
                    note.push_str("searched these directories:");
                    for directory in *searched {
                        if directory.as_os_str().is_empty() {
                            note.push_str("\n  . (the working directory)");
                        } else {
                            let _ = write!(note, "\n  {}", directory.display());
                        }
                    }
                    explanation = explanation.note(note.into_str());
                }
                explanation.help(if *is_system_header {
                    "add the directory containing it with `--isystem <dir>`"
                } else {
                    "add the directory containing it with `--iquote <dir>` or `--isystem <dir>`"
                })
            },
            | Self::HeaderFileInaccessible(error) =>
                new(format_in!(arena, "cannot read included file: {error}")).label("included here"),
            | Self::IncludeNestingLimitExceeded(limit) => new(format_in!(
                arena,
                "include nesting exceeds the maximum of {limit}"
            ))
            .label("this include exceeds the implementation limit")
            .note("C99 §5.2.4.1: at least 15 nested included files are supported"),
            | Self::HashHashUsedOutsideOfMacro => new("`##` outside a macro definition")
                .label("token pasting only happens in replacement lists")
                .note("C99 §6.10.3.3: `##` is an operator of macro replacement lists"),
            | Self::CannotUseHashHashAfterFunctionLikeMacroCall =>
                new("`##` cannot follow a function-like macro invocation")
                    .label("pasting onto an invocation is not supported"),
            | Self::InvalidLineFilename => new("line filename is not representable as a path")
                .label("use a UTF-8 filename without NUL characters"),
            | Self::UnknownEscapeSequence(character) => new(format_in!(
                arena,
                "unknown escape sequence `\\{}` [-Wunknown-escape-sequence]",
                character.escape_debug()
            ))
            .option_suffix()
            .label("contains an escape C99 does not define")
            .note(ESCAPE_LIST_NOTE)
            .help(format_in!(
                arena,
                "it stands for `{}`; write `\\\\` for a backslash",
                character.escape_debug()
            )),
            | Self::UnterminatedEscapeSequence => new("incomplete escape sequence")
                .label("`\\` ends the literal")
                .help("write `\\\\` for a backslash character"),
            | Self::InvalidHexEscapeSequence =>
                new("hexadecimal escape sequence is not a valid character")
                    .label("contains an invalid `\\x` escape"),
            | Self::HexEscapeSequenceTooLarge => new("hexadecimal escape sequence is out of range")
                .label("contains an oversized `\\x` escape"),
            | Self::OctalEscapeSequenceTooLarge => new("octal escape sequence is out of range")
                .label("contains an oversized octal escape"),
            | Self::InvalidSmallUnicodeEscapeSequence =>
                new("`\\u` escape does not name a valid character")
                    .label("contains an invalid universal character name")
                    .note(
                        "C99 §6.4.3: values below U+00A0 are forbidden except U+0024, U+0040 and \
                         U+0060; surrogates are forbidden",
                    ),
            | Self::SmallUnicodeEscapeSequenceTooShort =>
                new("`\\u` escape needs exactly four hexadecimal digits")
                    .label("contains a short `\\u` escape"),
            | Self::InvalidLargeUnicodeEscapeSequence =>
                new("`\\U` escape does not name a valid character")
                    .label("contains an invalid universal character name")
                    .note(
                        "C99 §6.4.3: values below U+00A0 are forbidden except U+0024, U+0040 and \
                         U+0060; surrogates are forbidden",
                    ),
            | Self::LargeUnicodeEscapeSequenceTooSmall =>
                new("`\\U` escape needs exactly eight hexadecimal digits")
                    .label("contains a short `\\U` escape"),
            | Self::MultiCharacterLiteralsUnsupported => {
                if spelling.is_some_and(|spelling| spelling.ends_with("''")) {
                    new("empty character constant")
                        .label("contains no character")
                        .note("C99 §6.4.4.4: a character constant contains at least one character")
                } else {
                    new("wide character constant with more than one character")
                        .label("its value is implementation-defined")
                        .note(
                            "C99 §6.4.4.4p11: bcc does not assign a value to multi-character wide \
                             constants",
                        )
                }
            },
            | Self::RedefinitionOfFunctionLikeMacroAsObjectLikeMacro(name, _) => new(format_in!(
                arena,
                "function-like macro `{name}` redefined as an object-like macro"
            ))
            .label("redefined here")
            .note("C99 §6.10.3p2: a macro may only be redefined identically")
            .help(format_in!(
                arena,
                "add `#undef {name}` before this definition"
            )),
            | Self::RedefinitionOfObjectLikeMacroAsFunctionLikeMacro(name, _) => new(format_in!(
                arena,
                "object-like macro `{name}` redefined as a function-like macro"
            ))
            .label("redefined here")
            .note("C99 §6.10.3p2: a macro may only be redefined identically")
            .help(format_in!(
                arena,
                "add `#undef {name}` before this definition"
            )),
            | Self::ExpectedIdentifierInMacroDefinition(kind) => new(format_in!(
                arena,
                "expected a parameter name, found {}",
                kind.found(spelling)
            ))
            .label("expected an identifier or `...`"),
            | Self::VariadicMacroMustBeLastParameter(name) => new(format_in!(
                arena,
                "`...` must be the last parameter of `{name}`"
            ))
            .label("parameter after `...`")
            .note("C99 §6.10p1: the `# define` grammar puts `...` last in the parameter list"),
            | Self::ExpectedCommaOrClosingParenthesisInMacroDefinition(kind) => new(format_in!(
                arena,
                "expected `,` or `)` in macro parameter list, found {}",
                kind.found(spelling)
            ))
            .label("expected `,` or `)`"),
            | Self::MacroRedefinedWithDifferentDefinition(name, _) =>
                new(format_in!(arena, "macro `{name}` redefined differently"))
                    .label("this definition differs from the previous one")
                    .note(
                        "C99 §6.10.3p2: a redefinition must have the same parameters and an \
                         identical replacement list",
                    )
                    .help(format_in!(
                        arena,
                        "add `#undef {name}` before this definition"
                    )),
            | Self::ExpectedIdentifierInUndefDirective(kind) => new(format_in!(
                arena,
                "expected a macro name after `#undef`, found {}",
                kind.found(spelling)
            ))
            .label("expected a macro name"),
            | Self::ExpectedNewlineAfterUndefDirective(kind) => new(format_in!(
                arena,
                "unexpected {} after the macro name in `#undef`",
                kind.found(spelling)
            ))
            .label("`#undef` takes one name"),
            | Self::HashOperatorMustBeFollowedByAMacroArgument(kind) => new(format_in!(
                arena,
                "expected a macro parameter after `#`, found {}",
                kind.found(spelling)
            ))
            .label("expected a parameter name")
            .note("C99 §6.10.3.2p1: in a function-like macro, `#` must be followed by a parameter"),
            | Self::IdentifierNotMacroArgumentAfterHashOperator(name) => new(format_in!(
                arena,
                "`{name}` is not a parameter of this macro"
            ))
            .label("`#` can only stringify a parameter")
            .note("C99 §6.10.3.2p1: in a function-like macro, `#` must be followed by a parameter"),
            | Self::MissingRightHandSideOfHashHashOperator =>
                new("`##` cannot end a replacement list")
                    .label("nothing follows this `##`")
                    .note("C99 §6.10.3.3p1: `##` needs a token on each side"),
            | Self::MissingLeftHandSideOfHashHashOperator =>
                new("`##` cannot start a replacement list")
                    .label("nothing precedes this `##`")
                    .note("C99 §6.10.3.3p1: `##` needs a token on each side"),
            | Self::TokenMergingError(lhs, rhs) => new(format_in!(
                arena,
                "pasting `{lhs}` and `{rhs}` does not give a valid token"
            ))
            .label("invalid token paste")
            .note("C99 §6.10.3.3p3: the result of `##` must be a single valid preprocessing token"),
            | Self::MissingNumberInLineDirective(kind) => new(format_in!(
                arena,
                "expected a line number after `#line`, found {}",
                kind.found(spelling)
            ))
            .label("expected a line number"),
            | Self::MissingNewlineAfterLineDirective(kind) => new(format_in!(
                arena,
                "unexpected {} after `#line`",
                kind.found(spelling)
            ))
            .label("`#line` takes a number and an optional file name"),
            | Self::InvalidLineMarkerFlag(flag) =>
                new(format_in!(arena, "invalid flag `{flag}` in line marker"))
                    .label("not a flag here")
                    .note(
                        "GCC line markers take the flags 1 or 2, then 3, then 4, each at most \
                         once and in increasing order; 4 only after 3",
                    ),
            | Self::LineDirectiveIsNotASimpleDigitSequence =>
                new("`#line` needs a plain decimal line number")
                    .label("not a digit sequence")
                    .note("C99 §6.10.4p3: the line number is a digit sequence, not any constant"),
            | Self::LineDirectiveNumberTooLarge(number, _) =>
                new(format_in!(arena, "line number {number} is out of range"))
                    .label("too large")
                    .note("C99 §6.10.4p3: the line number must be at most 2147483647"),
            | Self::LineDirectiveNumberZero(number, _) =>
                new(format_in!(arena, "line number {number} is out of range"))
                    .label("zero")
                    .note("C99 §6.10.4p3: the line number must be at least 1"),
            | Self::LineNumberLeadingZero(_) => new("line number with a leading zero")
                .label("decimal, not octal")
                .note("C99 §6.10.4p3: the line number is a decimal digit sequence"),
            | Self::WideStringInLineDirective => new("`#line` file name is a wide string literal")
                .label("not a character string literal")
                .note("C99 §6.10.4p1: the file name of `#line` shall be a character string literal")
                .help("remove the `L` prefix"),
            | Self::EncodedStringInLineDirective(prefix) => new(format_in!(
                arena,
                "`#line` file name is a `{prefix}` string literal"
            ))
            .label("not a character string literal")
            .note("C11 §6.10.4p1: the file name of `#line` shall be a character string literal")
            .help(format_in!(arena, "remove the `{prefix}` prefix")),
            | Self::MissingOpeningParenthesisInPragmaOperator(kind) => new(format_in!(
                arena,
                "expected `(` after `_Pragma`, found {}",
                kind.found(spelling)
            ))
            .label("expected `(`")
            .note("C99 §6.10.9: write `_Pragma(\"...\")`"),
            | Self::MissingClosingParenthesisInPragmaOperator(kind) => new(format_in!(
                arena,
                "expected `)` to close `_Pragma(`, found {}",
                kind.found(spelling)
            ))
            .label("expected `)`"),
            | Self::MissingStringLiteralInPragmaOperator(kind) => new(format_in!(
                arena,
                "expected a string literal in `_Pragma`, found {}",
                kind.found(spelling)
            ))
            .label("expected a string literal")
            .note("C99 §6.10.9: write `_Pragma(\"...\")`"),
            | Self::IgnoredPragma(text) => new(format_in!(
                arena,
                "ignoring '#pragma {text}' [-Wunknown-pragmas]"
            ))
            .option_suffix()
            .label("GCC knows no such pragma")
            .note("C99 §6.10.6p1: a pragma the implementation does not recognize is ignored"),
            | Self::MsStructPragma {
                extra_tokens: false,
            } => new("incorrect use of '#pragma ms_struct on|off' - ignored [-Wignored-pragmas]")
                .option_suffix()
                .label("expected `on`, `off` or `reset`"),
            | Self::MsStructPragma { extra_tokens: true } =>
                new("extra tokens at end of '#pragma ms_struct' - ignored [-Wignored-pragmas]")
                    .option_suffix()
                    .label("the pragma takes one operand"),
            | Self::MalformedWarningCheck =>
                new("__has_warning expected option name (e.g. \"-Wundef\") \
                     [-Wmalformed-warning-check]")
                .option_suffix()
                .label("not a `-W` option"),
            | Self::WeakPragma {
                gcc: false,
                extra_tokens: false,
            } => new("expected identifier in '#pragma weak' - ignored [-Wignored-pragmas]")
                .option_suffix()
                .label("expected an identifier"),
            | Self::WeakPragma {
                gcc: false,
                extra_tokens: true,
            } => new("extra tokens at end of '#pragma weak' - ignored [-Wignored-pragmas]")
                .option_suffix()
                .label("the pragma ends after its operands"),
            | Self::WeakPragma {
                gcc: true,
                extra_tokens: false,
            } => new("malformed '#pragma weak', ignored [-Wpragmas]")
                .option_suffix()
                .label("expected `NAME` or `NAME = TARGET`"),
            | Self::WeakPragma {
                gcc: true,
                extra_tokens: true,
            } => new("junk at end of '#pragma weak' [-Wpragmas]")
                .option_suffix()
                .label("the pragma ends after its operands"),
            | Self::ClangFpPragmaNotApplied(option, setting) => new(format_in!(
                arena,
                "'#pragma clang fp {option}({setting})' is not applied [-Wignored-pragmas]"
            ))
            .option_suffix()
            .label("ignored")
            .note(
                "bcc evaluates floating operations in their own types and does not keep them in \
                 order with the exception flags, as `exceptions(ignore)` and \
                 `eval_method(source)` ask",
            ),
            | Self::MsStructPragmaNotApplied =>
                new("'#pragma ms_struct on' is not applied on MinGW targets [-Wignored-pragmas]")
                    .option_suffix()
                    .label("ignored")
                    .note(
                        "bcc's Microsoft bit-field layout on MinGW follows GCC, where Clang's \
                         ms_struct layout differs; -mms-bitfields or the ms_struct attribute \
                         select it",
                    ),
            | Self::UnknownPragmaDirective => new("unknown pragma ignored")
                .label("not recognized")
                .note("bcc recognizes `#pragma once` and the `#pragma STDC` pragmas"),
            | Self::UnknownPragmaSTDCArgument(argument) => new(format_in!(
                arena,
                "unknown `STDC` pragma `{argument}` [-Wunknown-pragmas]"
            ))
            .option_suffix()
            .label("not a standard pragma")
            .note(
                "C99 §6.10.6: the standard pragmas are `FP_CONTRACT`, `FENV_ACCESS`, and \
                 `CX_LIMITED_RANGE`",
            ),
            | Self::ExtraTokensAfterPragmaOnce(kind) => new(format_in!(
                arena,
                "unexpected {} after `#pragma once`",
                kind.found(spelling)
            ))
            .label("`#pragma once` takes no arguments"),
            | Self::ExtraTokensAfterPragmaOperator =>
                new("extra tokens after the pragma in `_Pragma`").label("not part of the pragma"),
            | Self::ExtraTokensAfterIncludeDirective =>
                new("extra tokens at end of `#include` directive").label("ignored"),
            | Self::ExtraTokensAfterIfdefDirective(name)
            | Self::ExtraTokensAfterIfndefDirective(name) => new(format_in!(
                arena,
                "extra tokens at end of `#{name}` directive"
            ))
            .label("ignored"),
            | Self::STDCPragmaDirectiveWithoutArgument =>
                new("expected a pragma name after `#pragma STDC`")
                    .label("expected `FP_CONTRACT`, `FENV_ACCESS`, or `CX_LIMITED_RANGE`"),
            | Self::STDCPragmaDirectiveWithoutOnOffSwitch =>
                new("expected `ON`, `OFF`, or `DEFAULT` in `#pragma STDC`")
                    .label("the pragma ends here")
                    .note("C99 §6.10.6p2: each standard pragma takes an on-off switch"),
            | Self::MissingOnOffSwitchInSTDCPragma(argument) => new(format_in!(
                arena,
                "expected `ON`, `OFF`, or `DEFAULT` after `{argument}`"
            ))
            .label("expected an on-off switch")
            .note("C99 §6.10.6p2: each standard pragma takes an on-off switch"),
            | Self::FenvRound(problem) => match problem {
                | FenvRoundProblem::NotSupported =>
                    new("pragma STDC FENV_ROUND is not supported [-Wunknown-pragmas]")
                        .option_suffix()
                        .label("Clang's warning; bcc computes in the mode the pragma names")
                        .note(
                            "C23 §7.6.2p4: operators, conversions and floating constants in its \
                             scope round in that mode",
                        ),
                | FenvRoundProblem::ExpectedIdentifier =>
                    new("expected identifier in '#pragma FENV_ROUND' - ignored [-Wignored-pragmas]")
                        .option_suffix()
                        .label("the direction is macro-replaced first, as Clang does")
                        .note(
                            "C23 §7.6.2p3: the direction is a rounding direction macro's name or \
                             `FE_DYNAMIC`",
                        ),
                | FenvRoundProblem::InvalidMode => new("invalid or unsupported rounding mode in \
                                                        '#pragma STDC FENV_ROUND' - ignored \
                                                        [-Wignored-pragmas]")
                .option_suffix()
                .label("not a rounding direction"),
                | FenvRoundProblem::ExtraTokens => new("extra tokens at end of '#pragma STDC \
                                                        FENV_ROUND' - ignored [-Wignored-pragmas]")
                .option_suffix()
                .label("the pragma names one direction"),
                | FenvRoundProblem::TiesAway =>
                    new("rounding to nearest with ties away from zero is not supported")
                        .label("`FE_TONEARESTFROMZERO`")
                        .note(
                            "C23 §F.3p10: roundTiesToAway is optional, and the processors bcc \
                             compiles for have no such mode; Clang accepts the pragma but cannot \
                             compute in it either",
                        ),
            },
            | Self::PragmaOnceInNonHeader =>
                new("`#pragma once` in main file").label("only affects files that are included"),
            | Self::DeprecatedDirective(name) =>
                new(format_in!(arena, "#{name} is a deprecated GCC extension"))
                    .label("kept for compatibility"),
            | Self::ImportExtension =>
                new("#import is a language extension").label("an extension to C99 §6.10.2"),
            | Self::StringizedTrailingBackslash =>
                new("invalid string literal, ignoring final '\\'")
                    .label("this `\\` would escape the closing quote"),
            | Self::SystemHeaderPragmaInMainFile =>
                new("`#pragma GCC system_header` ignored in main file")
                    .label("only a header can be a system header"),
            | Self::PragmaDiagnostic(problem) => new(problem.message(arena))
                .option_suffix()
                .label(problem.label()),
            | Self::TargetPragma(problem) => new(problem.message(arena))
                .option_suffix()
                .label(problem.label()),
            | Self::StorageOrderPragmaOperand { missing } => new(if *missing {
                "missing `big-endian`, `little-endian`, or `default` after `#pragma \
                 scalar_storage_order` [-Wpragmas]"
            } else {
                "expected `big-endian`, `little-endian`, or `default` after `#pragma \
                 scalar_storage_order` [-Wpragmas]"
            })
            .label("pragma ignored"),
            | Self::MalformedTccPragma =>
                new("malformed #pragma directive").label("TCC reads `comment(kind, \"text\")` here"),
            | Self::TccPragmaOption { option, reason } => new(format_in!(
                arena,
                "'{option}' is not supported in `#pragma comment(option)`: {reason}"
            ))
            .label("TCC would apply it from here on"),
            | Self::TccIntegerOverflow => new("integer constant overflow"),
            | Self::TccMulticharacterConstant => new("multi-character character constant"),
            | Self::GccWideCharacterTooLong => new("character constant too long for its type")
                .label("GCC keeps the last wchar_t unit"),
            | Self::TccPragmaLibrary(library) => new(format_in!(
                arena,
                "'#pragma comment(lib, \"{library}\")' is ignored: bcc adds no library from a \
                 pragma; link with -l{library}"
            ))
            .label("TCC would link this library"),
            | Self::IncludeNextInPrimarySource(spelling) =>
                new(format_in!(arena, "`{spelling}` in the primary source file"))
                    .label("searches from the start of the include path")
                    .note(
                        "it continues after the search directory that provided the current \
                         header, and the primary source file came from none",
                    )
                    .help("use `#include` or `__has_include` outside headers"),
            | Self::IncludeNextWithoutSearchEntry(spelling) => new(format_in!(
                arena,
                "`{spelling}` in a file found relative to the primary source file or by an \
                 absolute path"
            ))
            .label("searches from the start of the include path")
            .note(
                "it continues after the search directory that provided the current header, and \
                 this header came from none",
            ),
            | Self::LanguageConstraint(message) => new(format_in!(arena, "{message}")),
            | Self::IllegalCharacterEncoding {
                character,
                prefixed,
            } => ({
                let explanation = new(format_in!(
                    arena,
                    "illegal character encoding in {} literal{}",
                    if *character { "character" } else { "string" },
                    if *prefixed {
                        ""
                    } else {
                        " [-Winvalid-source-encoding]"
                    }
                ));
                if *prefixed {
                    explanation
                } else {
                    explanation.option_suffix()
                }
            })
            .label("holds bytes that are not UTF-8")
            .note(if *prefixed {
                "a prefixed literal must spell characters"
            } else {
                "an unprefixed literal keeps the bytes as they are"
            }),
            | Self::UnconvertibleSourceCharacter => new("converting to execution character set: \
                                                         Invalid or incomplete multibyte or wide \
                                                         character")
            .label("holds bytes that are not UTF-8")
            .note("a `u`, `U` or `L` literal must spell characters"),
            | Self::WideCharacterOutOfRange =>
                new("wide character constant does not fit in wchar_t")
                    .label("requires more than one UTF-16 code unit")
                    .note("C99 §6.4.4.4p11: wide character encoding is implementation-defined"),
            | Self::EmbeddedResourceNotFound(name) =>
                new(format_in!(arena, "cannot find embedded resource `{name}`"))
                    .label("not found in any search directory")
                    .note("C23 §6.10.4.1p3: `#embed` must identify a resource it can process"),
            | Self::EmbeddedResourceUnreadable { name, reason } => new(format_in!(
                arena,
                "cannot read embedded resource `{name}`: {reason}"
            ))
            .label("embedded here")
            .note("C23 §6.10.4.1p3: `#embed` must identify a resource it can process"),
            | Self::EmbeddedResourceTooLarge(name) =>
                new(format_in!(arena, "embedded resource `{name}` is too large"))
                    .label("its size exceeds the host's address space")
                    .help("add a `limit` parameter to embed a prefix of the resource"),
            | Self::VaOptUnavailable => new("`__VA_OPT__` is not available in this mode")
                .label("the macro is not defined")
                .help("select C23 or a GNU mode for `__VA_OPT__`"),
            | Self::MissingOpeningParenthesisAfterVaOpt => new("expected `(` after `__VA_OPT__`")
                .label("the macro is not defined")
                .note("C23 §6.10.5.1p1: the form is `__VA_OPT__ ( pp-tokens(opt) )`"),
            | Self::NestedVaOpt => new("`__VA_OPT__` cannot be nested")
                .label("inside another `__VA_OPT__` replacement")
                .note(
                    "C23 §6.10.5.1p3: the pp-tokens of a `__VA_OPT__` replacement shall not \
                     contain `__VA_OPT__`; the macro is not defined",
                ),
            | Self::UnterminatedVaOpt => new("unterminated `__VA_OPT__` replacement")
                .label("no matching `)` before the end of the definition")
                .note("C23 §6.10.5.1p3: the macro is not defined"),
            | Self::HashHashAtVaOptBoundary =>
                new("`##` cannot begin or end a `__VA_OPT__` replacement")
                    .label("the macro is not defined")
                    .note(
                        "C23 §6.10.5.1p3: the replacement must form a valid replacement list, \
                         which `##` cannot begin or end (§6.10.5.3p1)",
                    ),
            | Self::WarningDirective(message) => {
                let message = message.trim();
                new(if message.is_empty() {
                    "#warning"
                } else {
                    format_in!(arena, "#warning {message}")
                })
                .label("`#warning` directive")
            },
            | Self::DirectiveExtension(directive, _) => new(format_in!(
                arena,
                "'#{}' is a C23 extension [-Wpedantic]",
                directive.name()
            ))
            .option_suffix(),
            | Self::C23DirectiveExtension(directive) => new(format_in!(
                arena,
                "'#{}' is a C23 extension [-Wc23-extensions]",
                directive.name()
            ))
            .option_suffix(),
            | Self::DeprecatedMacro(deprecation) => {
                let message = format_in!(
                    arena,
                    "macro `{}` has been marked as deprecated",
                    deprecation.name,
                );
                new(match deprecation.message {
                    | Some(detail) if !detail.is_empty() =>
                        format_in!(arena, "{message}: {detail}"),
                    | _ => message,
                })
                .label("deprecated macro")
            },
            | Self::ErrorDirective(message) => {
                let message = message.trim();
                new(if message.is_empty() {
                    "#error"
                } else {
                    format_in!(arena, "#error {message}")
                })
                .label("`#error` directive")
            },
            | Self::PragmaMessage { error, message } =>
                new(format_in!(arena, "{message}")).label(if *error {
                    "`#pragma GCC error`"
                } else {
                    "`#pragma GCC warning`"
                }),
        }
    }
}

impl PreprocessorErrorType<'_> {
    /// Whether the diagnostic reports a construct the extension policy
    /// governs, so a system header withholds it at every severity.
    pub(crate) fn is_extension(&self) -> bool {
        matches!(
            self,
            Self::CommaOperatorInPreprocessorExpression(_)
                | Self::DefinedFromFunctionLikeMacroExpansion(_)
                | Self::MissingVariadicArgument(_)
                | Self::BackslashInQuotedHeaderName(_)
                | Self::VaArgsOutsideVariadicMacro(_)
                | Self::VaOptOutsideVariadicMacro(_)
                | Self::RedefinitionOfFunctionLikeMacroAsObjectLikeMacro(..)
                | Self::RedefinitionOfObjectLikeMacroAsFunctionLikeMacro(..)
                | Self::MacroRedefinedWithDifferentDefinition(..)
                | Self::LineDirectiveNumberZero(..)
                | Self::DirectiveExtension(..)
                | Self::C23DirectiveExtension(_)
        ) || matches!(
            self,
            Self::LineDirectiveNumberTooLarge(_, ErrorSeverity::Warning)
        )
    }

    /// Clang's words for the preprocessing errors its users meet most, in
    /// its diagnostic format, for the errors bcc reports where Clang does.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23 leaves the form of a
    /// diagnostic implementation-defined.
    fn clang_message<'d>(&self, arena: &'d Bump) -> Option<&'d str> {
        Some(match self {
            | Self::TildeInsteadOfBinaryOperatorInPreprocessorExpression
            | Self::ExclamationMarkInsteadOfBinaryOperatorInPreprocessorExpression
            | Self::NumberInsteadOfBinaryOperatorInPreprocessorExpression
            | Self::IdentifierInsteadOfBinaryOperatorInPreprocessorExpression
            | Self::CharacterInsteadOfBinaryOperatorInPreprocessorExpression
            | Self::DefinedOperatorInsteadOfBinaryOperatorInPreprocessorExpression =>
                "token is not a valid binary operator in a preprocessor subexpression",
            | Self::ExpectedIdentifierInDefineDirective(_)
            | Self::ExpectedIdentifierInUndefDirective(_)
            | Self::ExpectedIdentifierInIfdefDirective(..)
            | Self::ExpectedIdentifierInIfndefDirective(..)
            | Self::MissingIdentifierInDefinedDirective(_)
            | Self::MissingOpeningParenthesisOrIdentifierInDefinedDirective(_) =>
                "macro name must be an identifier",
            | Self::MissingClosingParenthesisInDefinedDirective(_) => "missing ')' after 'defined'",
            | Self::FloatInsteadOfIntegerInPreprocessorExpression =>
                "floating point literal in preprocessor expression",
            | Self::DivideByZero => "division by zero in preprocessor expression",
            | Self::ModuloByZero => "remainder by zero in preprocessor expression",
            | Self::MoreIfDirectivesThanEndifDirectives => "unterminated conditional directive",
            | Self::MoreEndifDirectivesThanIfDirectives => "#endif without #if",
            | Self::ElseDirectiveWithoutIfDirective => "#else without #if",
            | Self::ElifDirectiveWithoutIfDirective(name) =>
                format_in!(arena, "#{name} without #if"),
            | Self::ConditionalArmAfterElse(name) => format_in!(arena, "#{name} after #else"),
            | Self::DuplicateMacroParameter(name) =>
                format_in!(arena, "duplicate macro parameter name '{name}'"),
            | Self::HashOperatorMustBeFollowedByAMacroArgument(_)
            | Self::IdentifierNotMacroArgumentAfterHashOperator(_) =>
                "'#' is not followed by a macro parameter",
            | Self::MissingLeftHandSideOfHashHashOperator =>
                "'##' cannot appear at start of macro expansion",
            | Self::MissingRightHandSideOfHashHashOperator =>
                "'##' cannot appear at end of macro expansion",
            | Self::LineNumberLeadingZero(false) =>
                "#line directive interprets number as decimal, not octal",
            | Self::LineNumberLeadingZero(true) =>
                "GNU line marker directive interprets number as decimal, not octal",
            | _ => return None,
        })
    }

    /// TCC 0.9.27's words for the warnings of `tccpp.c` bcc reports where
    /// it does: `define_push` (a redefinition), `preprocess` (an unknown
    /// directive) and `parse_escape_string` (an unknown escape, which names
    /// its byte in hexadecimal unless it is a printable ASCII character).
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23 leaves the form of a
    /// diagnostic implementation-defined.
    fn tcc_message<'d>(&self, arena: &'d Bump, spelling: Option<&str>) -> Option<&'d str> {
        Some(match self {
            | Self::MacroRedefinedWithDifferentDefinition(name, _) =>
                format_in!(arena, "{name} redefined"),
            | Self::UnknownDirective => format_in!(
                arena,
                "Ignoring unknown preprocessing directive #{}",
                spelling.unwrap_or_default()
            ),
            | Self::UnknownEscapeSequence(character) => {
                let mut bytes = [0; 4];
                match character.encode_utf8(&mut bytes).as_bytes()[0] {
                    | byte @ b'!'..=b'~' =>
                        format_in!(arena, "unknown escape sequence: '\\{}'", char::from(byte)),
                    | byte => format_in!(arena, "unknown escape sequence: '\\x{byte:x}'"),
                }
            },
            | _ => return None,
        })
    }
}

impl Display for PreprocessorError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.error_type)
    }
}

impl ToDiagnostic for PreprocessorError<'_> {
    fn diagnostic_in<'d>(
        &self,
        context: &Context<'_>,
        source: SourceVectors,
        arena: &'d Bump,
    ) -> Diagnostic<'d> {
        let compiler = match &self.error_type {
            | PreprocessorErrorType::HeaderNotFound { name, .. } =>
                header_not_found(context, name, arena),
            // `cl` stops at `#error` with its fatal error C1189, and writes
            // the directive's text as it stands after `#error`. Microsoft
            // Learn: "Fatal Error C1189". C99: §6.10.5 paragraph 1, p. 159;
            // PDF p. 171.
            | PreprocessorErrorType::ErrorDirective(message)
                if context.configuration.msvc_wording() =>
                Some(
                    Explanation::new(arena, format_in!(arena, "#error: {}", message.trim_end()))
                        .msvc_code("C1189"),
                ),
            | _ => None,
        };
        // TCC writes it as a plain error, and stops at its first anyway.
        let fatal = compiler.is_some()
            && context.configuration.diagnostic_format()
                != crate::configuration::DiagnosticFormat::Tcc;
        let mut diagnostic = compiler
            .unwrap_or_else(|| {
                let mut explanation = self
                    .error_type
                    .explain_in(arena, context.source_spelling(source));
                if context.configuration.diagnostic_format()
                    == crate::configuration::DiagnosticFormat::Clang
                    && let Some(words) = self.error_type.clang_message(arena)
                {
                    explanation.message = words;
                }
                if context.configuration.diagnostic_format()
                    == crate::configuration::DiagnosticFormat::Tcc
                    && let Some(words) = self
                        .error_type
                        .tcc_message(arena, context.source_spelling(source))
                {
                    explanation.message = words;
                }
                explanation
            })
            .at(self.severity(), source);
        diagnostic.fatal |= fatal;
        diagnostic.ends_unit_in_clang = matches!(
            self.error_type,
            PreprocessorErrorType::HeaderNotFound { .. }
        );
        // Clang marks only the place of a conditional directive that no
        // open conditional can take. Clang 23, `DiagnosticLexKinds.td`:
        // `err_pp_endif_without_if`, `pp_err_else_without_if`,
        // `pp_err_elif_without_if` and `pp_err_*_after_else`.
        diagnostic.point |= context.configuration.diagnostic_format()
            == crate::configuration::DiagnosticFormat::Clang
            && matches!(
                self.error_type,
                PreprocessorErrorType::MoreEndifDirectivesThanIfDirectives
                    | PreprocessorErrorType::ElseDirectiveWithoutIfDirective
                    | PreprocessorErrorType::ElifDirectiveWithoutIfDirective(_)
                    | PreprocessorErrorType::ConditionalArmAfterElse(_)
            );
        if let PreprocessorErrorType::DeprecatedMacro(deprecation) = &self.error_type {
            for expansion in deprecation.expansions {
                diagnostic = diagnostic.secondary_segments(
                    arena.alloc_slice_fill_iter([expansion.location.clone()]),
                    format_in!(arena, "expanded from macro `{}`", expansion.name),
                );
            }
            diagnostic = diagnostic.secondary_segments(
                arena.alloc_slice_fill_iter([deprecation.marked_at.clone()]),
                "macro marked deprecated here",
            );
        }
        diagnostic
    }
}

impl std::error::Error for PreprocessorError<'_> {}

impl PreprocessorError<'_> {
    /// Rewords `diagnostic`, whose severity is final, in GCC's or Clang's
    /// words where its diagnostic format is theirs: the message of a
    /// `#warning` directive with the option that controls it, a C23
    /// directive written before C23, an omitted variadic argument, and
    /// Clang's `__VA_OPT__` outside a variadic macro. Clang marks a place for
    /// each.
    /// GCC 14, `libcpp/directives.cc`: `do_diagnostic` and `do_elif`, and
    /// `libcpp/macro.cc`: `_cpp_arguments_ok`; Clang 23,
    /// `DiagnosticLexKinds.td`: `pp_hash_warning`, `ext_pp_warning_directive`,
    /// `ext_c23_pp_directive`, `ext_pp_embed_directive`,
    /// `ext_c_missing_varargs_arg` and `ext_pp_bad_vaopt_use`.
    pub(crate) fn reword_for_compiler<'d>(
        &self,
        diagnostic: &mut Diagnostic<'d>,
        context: &Context<'_>,
        arena: &'d Bump,
    ) {
        use crate::configuration::DiagnosticFormat as F;
        let format = context.configuration.diagnostic_format();
        if !matches!(format, F::Gcc | F::Clang) {
            return;
        }
        let error = diagnostic.severity == ErrorSeverity::Error;
        // GCC's `-Werror=X` and Clang's `-Werror,-WX` on a warning made an
        // error; GCC's pedantic warnings name no option.
        let option = |name: &str| match (format, error) {
            | (F::Gcc, true) => format_in!(arena, "-Werror={name}"),
            | (F::Clang, true) => format_in!(arena, "-Werror,-W{name}"),
            | _ => format_in!(arena, "-W{name}"),
        };
        let (message, suffixed) = match (format, &self.error_type) {
            // `-Wundef` (GCC 14's `libcpp/expr.cc` and Clang 23's
            // `warn_pp_undef_identifier`).
            | (
                F::Gcc,
                PreprocessorErrorType::UndefinedIdentifierInPreprocessorExpression(name),
            ) => (
                format_in!(
                    arena,
                    "\"{name}\" is not defined, evaluates to 0 [{}]",
                    option("undef")
                ),
                true,
            ),
            | (
                F::Clang,
                PreprocessorErrorType::UndefinedIdentifierInPreprocessorExpression(name),
            ) => (
                format_in!(
                    arena,
                    "'{name}' is not defined, evaluates to 0 [{}]",
                    option("undef")
                ),
                true,
            ),
            | (_, PreprocessorErrorType::ImportExtension) => (
                format_in!(
                    arena,
                    "#import is a language extension [{}]",
                    option("import-preprocessor-directive-pedantic")
                ),
                true,
            ),
            | (_, PreprocessorErrorType::DeprecatedDirective(name)) => (
                format_in!(
                    arena,
                    "#{name} is a deprecated GCC extension [{}]",
                    option("deprecated")
                ),
                true,
            ),
            | (F::Gcc, PreprocessorErrorType::WarningDirective(message)) => (
                format_in!(arena, "#warning {} [{}]", message.trim(), option("cpp")),
                true,
            ),
            | (F::Clang, PreprocessorErrorType::WarningDirective(message)) => (
                format_in!(arena, "{} [{}]", message.trim_start(), option("#warnings")),
                true,
            ),
            | (
                F::Gcc,
                PreprocessorErrorType::DirectiveExtension(directive, _)
                | PreprocessorErrorType::C23DirectiveExtension(directive),
            ) => {
                // GCC's pedantic warning names no option: `-pedantic-errors`
                // makes it an error as it is, and `-Werror` names itself.
                let message =
                    format_in!(arena, "#{} before C23 is a GCC extension", directive.name());
                if error && self.severity() == ErrorSeverity::Warning {
                    (format_in!(arena, "{message} [-Werror]"), true)
                } else {
                    (message, false)
                }
            },
            | (F::Clang, PreprocessorErrorType::DirectiveExtension(directive, _)) => (
                format_in!(
                    arena,
                    "{} [{}]",
                    clang_directive_words(*directive, arena),
                    option("pedantic")
                ),
                true,
            ),
            | (F::Clang, PreprocessorErrorType::C23DirectiveExtension(directive)) => (
                format_in!(
                    arena,
                    "{} [{}]",
                    clang_directive_words(*directive, arena),
                    option("c23-extensions")
                ),
                true,
            ),
            // GCC files it under no option, as its pedantic C23 directives.
            | (F::Gcc, PreprocessorErrorType::MissingVariadicArgument(_)) => {
                let message =
                    "ISO C99 requires at least one argument for the \"...\" in a variadic macro";
                if error && self.severity() == ErrorSeverity::Warning {
                    (format_in!(arena, "{message} [-Werror]"), true)
                } else {
                    (message, false)
                }
            },
            | (F::Clang, PreprocessorErrorType::MissingVariadicArgument(_)) => (
                format_in!(
                    arena,
                    "passing no argument for the '...' parameter of a variadic macro is a C23 \
                     extension [{}]",
                    option("variadic-macro-arguments-omitted")
                ),
                true,
            ),
            // Clang's `PragmaWeakHandler` and GCC's `handle_pragma_weak`.
            | (_, PreprocessorErrorType::WeakPragma { gcc, extra_tokens }) => (
                match (gcc, extra_tokens) {
                    | (false, false) => format_in!(
                        arena,
                        "expected identifier in '#pragma weak' - ignored [{}]",
                        option("ignored-pragmas")
                    ),
                    | (false, true) => format_in!(
                        arena,
                        "extra tokens at end of '#pragma weak' - ignored [{}]",
                        option("ignored-pragmas")
                    ),
                    | (true, false) => format_in!(
                        arena,
                        "malformed '#pragma weak', ignored [{}]",
                        option("pragmas")
                    ),
                    | (true, true) => format_in!(
                        arena,
                        "junk at end of '#pragma weak' [{}]",
                        option("pragmas")
                    ),
                },
                true,
            ),
            | (_, PreprocessorErrorType::MalformedWarningCheck) => (
                format_in!(
                    arena,
                    "__has_warning expected option name (e.g. \"-Wundef\") [{}]",
                    option("malformed-warning-check")
                ),
                true,
            ),
            | (F::Clang, PreprocessorErrorType::VaOptOutsideVariadicMacro(_)) => (
                format_in!(
                    arena,
                    "__VA_OPT__ can only appear in the expansion of a variadic macro [{}]",
                    option("variadic-macros")
                ),
                true,
            ),
            | _ => return,
        };
        diagnostic.message = message;
        diagnostic.option_suffix = suffixed;
        diagnostic.point |= format == F::Clang;
    }
}

/// Clang's words for a C23 directive written before C23.
fn clang_directive_words(directive: C23Directive, arena: &Bump) -> &str {
    match directive {
        | C23Directive::Elifdef | C23Directive::Elifndef => format_in!(
            arena,
            "use of a '#{}' directive is a C23 extension",
            directive.name()
        ),
        | C23Directive::Warning | C23Directive::Embed =>
            format_in!(arena, "#{} is a C23 extension", directive.name()),
    }
}

/// A header `#include` cannot find, in the words of the compiler whose
/// diagnostic format is in use, each of which stops the compilation there:
/// GCC's `cpp` ("No such file or directory"), Clang's ("file not found"),
/// `cl`'s fatal error C1083 and TCC's ("include file ... not found").
/// `None` for bcc's own format, which goes on and lists the directories it
/// searched. Microsoft Learn: "Fatal Error C1083".
/// C99: §6.10.2p2-3, p. 149; PDF p. 161.
fn header_not_found<'d>(
    context: &Context<'_>,
    name: &str,
    arena: &'d Bump,
) -> Option<Explanation<'d>> {
    use crate::configuration::DiagnosticFormat as F;
    let message = match context.configuration.diagnostic_format() {
        | F::Bcc => return None,
        | F::Gcc => format_in!(arena, "{name}: No such file or directory"),
        | F::Msvc { .. } if context.configuration.msvc_wording() =>
            return Some(
                Explanation::new(
                    arena,
                    format_in!(
                        arena,
                        "Cannot open include file: '{name}': No such file or directory"
                    ),
                )
                .msvc_code("C1083"),
            ),
        // clang-cl writes Clang's words in `cl`'s format.
        | F::Clang | F::Msvc { .. } => format_in!(arena, "'{name}' file not found"),
        | F::Tcc => format_in!(arena, "include file '{name}' not found"),
    };
    Some(Explanation::new(arena, message))
}

impl GetPosition for PreprocessorError<'_> {
    fn position(&self, context: &Context<'_>) -> SourcePosition {
        self.source_vectors.position(context)
    }
}

impl GetSourceVectors for PreprocessorError<'_> {
    fn source_vectors(&self, _context: &mut Context<'_>) -> SourceVectors {
        self.source_vectors
    }
}

impl GetSeverity for PreprocessorError<'_> {
    fn severity(&self) -> ErrorSeverity {
        match self.error_type {
            | PreprocessorErrorType::UnexpectedEndOfInput(_)
            | PreprocessorErrorType::InvalidLineMarkerFlag(_)
            | PreprocessorErrorType::InvalidHexadecimalFloatLiteral
            | PreprocessorErrorType::InvalidDecimalFloatLiteral
            | PreprocessorErrorType::InvalidHexadecimalIntegerLiteral
            | PreprocessorErrorType::InvalidBinaryIntegerLiteral
            | PreprocessorErrorType::InvalidOctalIntegerLiteral
            | PreprocessorErrorType::InvalidDecimalIntegerLiteral
            | PreprocessorErrorType::IntegerLiteralOverflow
            | PreprocessorErrorType::BitIntLiteralOverflow { .. }
            | PreprocessorErrorType::EmptyParenthesesInPreprocessorExpression
            | PreprocessorErrorType::WrongNumberOfArgumentsInFunctionLikeMacroInvocation {
                ..
            }
            | PreprocessorErrorType::MissingOpeningParenthesisOrIdentifierInDefinedDirective(
                ..,
            )
            | PreprocessorErrorType::MissingIdentifierInDefinedDirective(..)
            | PreprocessorErrorType::MissingClosingParenthesisInDefinedDirective(..)
            | PreprocessorErrorType::NoConditionInIfDirective
            | PreprocessorErrorType::NoConditionInElifDirective
            | PreprocessorErrorType::MoreIfDirectivesThanEndifDirectives
            | PreprocessorErrorType::MoreEndifDirectivesThanIfDirectives
            | PreprocessorErrorType::ElifDirectiveWithoutIfDirective(_)
            | PreprocessorErrorType::ConditionalArmAfterElse(_)
            | PreprocessorErrorType::ElseDirectiveWithoutIfDirective
            | PreprocessorErrorType::ExpectedIdentifierInIfdefDirective(..)
            | PreprocessorErrorType::ExpectedIdentifierInIfndefDirective(..)
            | PreprocessorErrorType::ExpectedIdentifierInDefineDirective(..)
            | PreprocessorErrorType::ExpectedIncludeStringOrAngleBracketString(..)
            | PreprocessorErrorType::InvalidCharacterInHeaderName(..)
            | PreprocessorErrorType::UnterminatedHeaderName(..)
            | PreprocessorErrorType::HeaderNotFound { .. }
            | PreprocessorErrorType::HeaderFileInaccessible(..)
            | PreprocessorErrorType::IncludeNestingLimitExceeded(..)
            | PreprocessorErrorType::HashHashUsedOutsideOfMacro
            | PreprocessorErrorType::CannotUseHashHashAfterFunctionLikeMacroCall
            | PreprocessorErrorType::InvalidLineFilename
            | PreprocessorErrorType::UnterminatedEscapeSequence
            | PreprocessorErrorType::InvalidHexEscapeSequence
            | PreprocessorErrorType::HexEscapeSequenceTooLarge
            | PreprocessorErrorType::OctalEscapeSequenceTooLarge
            | PreprocessorErrorType::InvalidSmallUnicodeEscapeSequence
            | PreprocessorErrorType::SmallUnicodeEscapeSequenceTooShort
            | PreprocessorErrorType::InvalidLargeUnicodeEscapeSequence
            | PreprocessorErrorType::LargeUnicodeEscapeSequenceTooSmall
            | PreprocessorErrorType::MultiCharacterLiteralsUnsupported
            | PreprocessorErrorType::ExpectedIdentifierInMacroDefinition(..)
            | PreprocessorErrorType::VariadicMacroMustBeLastParameter(..)
            | PreprocessorErrorType::DuplicateMacroParameter(..)
            | PreprocessorErrorType::ExpectedCommaOrClosingParenthesisInMacroDefinition(..)
            | PreprocessorErrorType::ExpectedIdentifierInUndefDirective(..)
            | PreprocessorErrorType::ExpectedNewlineAfterUndefDirective(..)
            | PreprocessorErrorType::HashOperatorMustBeFollowedByAMacroArgument(..)
            | PreprocessorErrorType::IdentifierNotMacroArgumentAfterHashOperator(..)
            | PreprocessorErrorType::MissingRightHandSideOfHashHashOperator
            | PreprocessorErrorType::MissingLeftHandSideOfHashHashOperator
            | PreprocessorErrorType::TokenMergingError(..)
            | PreprocessorErrorType::MissingNumberInLineDirective(..)
            | PreprocessorErrorType::MissingNewlineAfterLineDirective(..)
            | PreprocessorErrorType::WideStringInLineDirective
            | PreprocessorErrorType::EncodedStringInLineDirective(..)
            | PreprocessorErrorType::MissingOpeningParenthesisInPragmaOperator(..)
            | PreprocessorErrorType::MissingClosingParenthesisInPragmaOperator(..)
            | PreprocessorErrorType::MissingStringLiteralInPragmaOperator(..)
            | PreprocessorErrorType::STDCPragmaDirectiveWithoutArgument
            | PreprocessorErrorType::STDCPragmaDirectiveWithoutOnOffSwitch
            | PreprocessorErrorType::MissingOnOffSwitchInSTDCPragma(..)
            | PreprocessorErrorType::AddressOfOperatorNotSupportedInPreprocessorExpression
            | PreprocessorErrorType::DereferenceOperatorNotSupportedInPreprocessorExpression
            | PreprocessorErrorType::FunctionCallOperatorNotSupportedInPreprocessorExpression
            | PreprocessorErrorType::BinaryPlusOverflow
            | PreprocessorErrorType::BinaryMinusOverflow
            | PreprocessorErrorType::DivideOverflow
            | PreprocessorErrorType::DivideByZero
            | PreprocessorErrorType::ModuloOverflow
            | PreprocessorErrorType::ModuloByZero
            | PreprocessorErrorType::MultiplyOverflow
            | PreprocessorErrorType::UnaryMinusOverflow
            | PreprocessorErrorType::LeftShiftOverflow
            | PreprocessorErrorType::RightShiftOverflow
            | PreprocessorErrorType::BitwiseNotWithoutOperand
            | PreprocessorErrorType::LogicalNotWithoutOperand
            | PreprocessorErrorType::UnaryMinusWithoutOperand
            | PreprocessorErrorType::UnaryPlusWithoutOperand
            | PreprocessorErrorType::BinaryPlusWithoutRhs
            | PreprocessorErrorType::BinaryMinusWithoutRhs
            | PreprocessorErrorType::MultiplyWithoutRhs
            | PreprocessorErrorType::DivideWithoutRhs
            | PreprocessorErrorType::ModuloWithoutRhs
            | PreprocessorErrorType::BitwiseOrWithoutRhs
            | PreprocessorErrorType::BitwiseAndWithoutRhs
            | PreprocessorErrorType::BitwiseXorWithoutRhs
            | PreprocessorErrorType::LogicalAndWithoutRhs
            | PreprocessorErrorType::LogicalOrWithoutRhs
            | PreprocessorErrorType::LessThanWithoutRhs
            | PreprocessorErrorType::LessThanEqualsWithoutRhs
            | PreprocessorErrorType::GreaterThanWithoutRhs
            | PreprocessorErrorType::GreaterThanEqualsWithoutRhs
            | PreprocessorErrorType::EqualsWithoutRhs
            | PreprocessorErrorType::NotEqualsWithoutRhs
            | PreprocessorErrorType::LeftShiftWithoutRhs
            | PreprocessorErrorType::RightShiftWithoutRhs
            | PreprocessorErrorType::TernaryOperatorWithoutRhs
            | PreprocessorErrorType::TernaryOperatorWithoutColon
            | PreprocessorErrorType::TernaryOperatorWithoutMhs
            | PreprocessorErrorType::ColonWithoutMatchingQuestionMark
            | PreprocessorErrorType::FloatInsteadOfIntegerInPreprocessorExpression
            | PreprocessorErrorType::ExpectedRightHandSideOfBinaryOperatorInPreprocessorExpression(_)
            | PreprocessorErrorType::ExclamationMarkInsteadOfBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::TildeInsteadOfBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::NumberInsteadOfBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::IdentifierInsteadOfBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::CharacterInsteadOfBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::DefinedOperatorInsteadOfBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::ExpectedBinaryOperatorInPreprocessorExpression
            | PreprocessorErrorType::UnterminatedOpeningParenthesisInPreprocessorExpression
            | PreprocessorErrorType::BinaryOperatorInsteadOfUnaryExpressionInPreprocessorExpression(_)
            | PreprocessorErrorType::UnexpectedTokenInPreprocessorExpression(..)
            | PreprocessorErrorType::UnexpectedTokenAtPhase7(..)
            | PreprocessorErrorType::LanguageConstraint(..)
            | PreprocessorErrorType::WideCharacterOutOfRange
            | PreprocessorErrorType::IllegalCharacterEncoding { prefixed: true, .. }
            | PreprocessorErrorType::UnconvertibleSourceCharacter
            | PreprocessorErrorType::EmbeddedResourceNotFound(..)
            | PreprocessorErrorType::EmbeddedResourceUnreadable { .. }
            | PreprocessorErrorType::EmbeddedResourceTooLarge(..)
            | PreprocessorErrorType::VaOptUnavailable
            | PreprocessorErrorType::MissingOpeningParenthesisAfterVaOpt
            | PreprocessorErrorType::NestedVaOpt
            | PreprocessorErrorType::UnterminatedVaOpt
            | PreprocessorErrorType::HashHashAtVaOptBoundary
            | PreprocessorErrorType::ErrorDirective(..)
            | PreprocessorErrorType::PragmaMessage { error: true, .. }
            | PreprocessorErrorType::FenvRound(FenvRoundProblem::TiesAway)
            | PreprocessorErrorType::PragmaDiagnostic(
                PragmaDiagnosticProblem::ExpectedString
                | PragmaDiagnosticProblem::GccMissingArgument
                | PragmaDiagnosticProblem::GccNegativeArgument
                | PragmaDiagnosticProblem::GccArgumentTooLarge,
            )
            | PreprocessorErrorType::TargetPragma(
                TargetPragmaProblem::BadlyFormed | TargetPragmaProblem::Fault(_),
            )
            | PreprocessorErrorType::HashMustBeFirstCharacterOnLine
            | PreprocessorErrorType::MalformedTccPragma
            | PreprocessorErrorType::TccPragmaOption { .. }
             => ErrorSeverity::Error,
            | PreprocessorErrorType::CommaOperatorInPreprocessorExpression(severity)
            | PreprocessorErrorType::DefinedFromFunctionLikeMacroExpansion(severity)
            | PreprocessorErrorType::MissingVariadicArgument(severity)
            | PreprocessorErrorType::BackslashInQuotedHeaderName(severity)
            | PreprocessorErrorType::DefinedFromObjectLikeMacroExpansion(severity)
            | PreprocessorErrorType::LineDirectiveNumberTooLarge(_, severity)
            | PreprocessorErrorType::LineDirectiveNumberZero(_, severity)
            | PreprocessorErrorType::DirectiveExtension(_, severity) => severity,
            | PreprocessorErrorType::VaArgsOutsideVariadicMacro(policy) =>
                crate::translation_phases::policy_severity(policy, crate::translation_phases::DiagnosticPolicy::Extension)
                    .unwrap_or(ErrorSeverity::Warning),
            | PreprocessorErrorType::VaOptOutsideVariadicMacro(policy)
            | PreprocessorErrorType::RedefinitionOfFunctionLikeMacroAsObjectLikeMacro(_, policy)
            | PreprocessorErrorType::RedefinitionOfObjectLikeMacroAsFunctionLikeMacro(_, policy)
            | PreprocessorErrorType::MacroRedefinedWithDifferentDefinition(_, policy) =>
                crate::translation_phases::policy_severity(policy, crate::translation_phases::DiagnosticPolicy::Warning)
                    .unwrap_or(ErrorSeverity::Warning),
            | PreprocessorErrorType::RedefinitionOfBuiltInMacro(..)
            | PreprocessorErrorType::UndefinitionOfBuiltInMacro(..)
            | PreprocessorErrorType::MissingWhitespaceAfterMacroName(..)
            | PreprocessorErrorType::UndefinedIdentifierInPreprocessorExpression(..)
            | PreprocessorErrorType::FloatConstantOutOfRange { .. }
            | PreprocessorErrorType::ForcedSignedToUnsignedConversion { .. }
            | PreprocessorErrorType::ForcedUnsignedPromotion { .. }
            | PreprocessorErrorType::ForcedSignedPromotion { .. }
            | PreprocessorErrorType::UnknownDirective
            | PreprocessorErrorType::HashMustBeFollowedByIdentifier
            | PreprocessorErrorType::LineDirectiveIsNotASimpleDigitSequence
            | PreprocessorErrorType::LineNumberLeadingZero(_)
            | PreprocessorErrorType::PragmaDiagnostic(_)
            | PreprocessorErrorType::TargetPragma(_)
            | PreprocessorErrorType::UnknownPragmaDirective
            | PreprocessorErrorType::IgnoredPragma(_)
            | PreprocessorErrorType::MsStructPragma { .. }
            | PreprocessorErrorType::MsStructPragmaNotApplied
            | PreprocessorErrorType::WeakPragma { .. }
            | PreprocessorErrorType::MalformedWarningCheck
            | PreprocessorErrorType::ClangFpPragmaNotApplied(..)
            | PreprocessorErrorType::UnknownEscapeSequence(_)
            | PreprocessorErrorType::IllegalCharacterEncoding { prefixed: false, .. }
            | PreprocessorErrorType::UnknownPragmaSTDCArgument(..)
            | PreprocessorErrorType::FenvRound(
                FenvRoundProblem::NotSupported
                | FenvRoundProblem::ExpectedIdentifier
                | FenvRoundProblem::InvalidMode
                | FenvRoundProblem::ExtraTokens,
            )
            | PreprocessorErrorType::ExtraTokensAfterPragmaOnce(..)
            | PreprocessorErrorType::ExtraTokensAfterPragmaOperator
            | PreprocessorErrorType::ExtraTokensAfterIncludeDirective
            | PreprocessorErrorType::ExtraTokensAfterConditionalDirective(_)
            | PreprocessorErrorType::ExtraTokensAfterIfdefDirective(_)
            | PreprocessorErrorType::ExtraTokensAfterIfndefDirective(_)
            | PreprocessorErrorType::WarningDirective(..)
            | PreprocessorErrorType::C23DirectiveExtension(_)
            | PreprocessorErrorType::DeprecatedMacro(..)
            | PreprocessorErrorType::PragmaMessage { error: false, .. }
            | PreprocessorErrorType::PragmaOnceInNonHeader
            | PreprocessorErrorType::DeprecatedDirective(_)
            | PreprocessorErrorType::ImportExtension
            | PreprocessorErrorType::SystemHeaderPragmaInMainFile
            | PreprocessorErrorType::StringizedTrailingBackslash
            | PreprocessorErrorType::StorageOrderPragmaOperand { .. }
            | PreprocessorErrorType::IncludeNextInPrimarySource(..)
            | PreprocessorErrorType::IncludeNextWithoutSearchEntry(..)
            | PreprocessorErrorType::TccPragmaLibrary(..)
            | PreprocessorErrorType::TccIntegerOverflow
            | PreprocessorErrorType::TccMulticharacterConstant
            | PreprocessorErrorType::GccWideCharacterTooLong => ErrorSeverity::Warning,
        }
    }
}

impl Display for PreprocessorErrorType<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let arena = Bump::new();
        f.write_str(self.explain_in(&arena, None).message)
    }
}

/// What a `#pragma STDC FENV_ROUND` reports under Clang's rules: Clang
/// 23's own diagnostics, of which it gives `NotSupported` for every pragma
/// it takes, and bcc's refusal of `FE_TONEARESTFROMZERO`.
/// C23 (N3220): §7.6.2 paragraphs 1-3, p. 213; PDF p. 226.
/// Clang: `clang/lib/Parse/ParsePragma.cpp`, `PragmaFEnvRoundHandler`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FenvRoundProblem {
    /// Clang's warning that the pragma is not supported, which it gives for
    /// every pragma it takes.
    NotSupported,
    /// The direction is missing or, once macro-replaced, no identifier.
    ExpectedIdentifier,
    /// The direction names no rounding direction.
    InvalidMode,
    /// Tokens follow the direction.
    ExtraTokens,
    /// `FE_TONEARESTFROMZERO`, which bcc refuses.
    TiesAway,
}

/// How GCC's `#pragma GCC target` or an option pragma went wrong, in
/// GCC's words (`handle_pragma_target`, `handle_pragma_push_options` and
/// their kin in `c-family/c-pragma.cc`). The faults of the text are errors,
/// the others `-Wpragmas` warnings but `BadlyFormed`; GCC ignores the
/// pragma either way.
/// GCC manual, "Function Specific Option Pragmas".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetPragmaProblem<'tu> {
    /// No string where GCC wants one.
    NotString,
    /// No `)` after the strings that `(` began.
    NoFinalParenthesis,
    /// Tokens after the operand: an error.
    BadlyFormed,
    /// Tokens after `push_options`, `pop_options` or `reset_options`, as GCC
    /// names the pragma.
    Junk(&'static str),
    /// `pop_options` without a `push_options`.
    PopWithoutPush,
    /// What GCC refuses of the text, as of a `target` attribute's: an error.
    Fault(&'tu str),
    /// An option of `#pragma GCC optimize` that only permits more than the
    /// command line, which bcc ignores: a warning of bcc's own, in GCC's
    /// group of the pragma's warnings, once per unit and severity.
    OptimizeIgnored(&'tu str),
    /// An option of `#pragma GCC optimize` that is no optimization option,
    /// as GCC writes it, which GCC ignores (`parse_optimize_options`).
    BadOptimizeOption(&'tu str),
    /// An option of `#pragma GCC optimize` for other languages only, as GCC
    /// writes it, with those languages: GCC ignores it with a warning of no
    /// group.
    OtherLanguageOption(&'tu str, &'static str),
}

impl TargetPragmaProblem<'_> {
    /// GCC's `-Wpragmas` for its warnings.
    pub(crate) const fn group(self) -> Option<crate::configuration::DiagnosticGroup> {
        match self {
            | Self::BadlyFormed | Self::Fault(_) | Self::OtherLanguageOption(..) => None,
            | _ => Some(crate::configuration::DiagnosticGroup::Pragmas),
        }
    }

    fn message(self, arena: &Bump) -> &str {
        match self {
            | Self::NotString => "'#pragma GCC option' is not a string [-Wpragmas]",
            | Self::NoFinalParenthesis =>
                "'#pragma GCC target (string [,string]...)' does not have a final ')' [-Wpragmas]",
            | Self::BadlyFormed => "'#pragma GCC target' string is badly formed",
            | Self::Junk(pragma) =>
                format_in!(arena, "junk at end of '#pragma {pragma}' [-Wpragmas]"),
            | Self::PopWithoutPush =>
                "'#pragma GCC pop_options' without a corresponding '#pragma GCC push_options' \
                 [-Wpragmas]",
            | Self::Fault(fault) => arena.alloc_str(fault),
            | Self::BadOptimizeOption(option) => format_in!(
                arena,
                "bad option '{option}' to pragma 'optimize' [-Wpragmas]"
            ),
            | Self::OtherLanguageOption(option, languages) => format_in!(
                arena,
                "command-line option '{option}' is valid for {languages} but not for C"
            ),
            | Self::OptimizeIgnored(option) => format_in!(
                arena,
                "bcc ignores '{option}' in '#pragma GCC optimize': it compiles the functions \
                 after it with the command line's semantics, which the option only relaxes \
                 [-Wpragmas]"
            ),
        }
    }

    const fn label(self) -> &'static str {
        match self {
            | Self::NotString => "expected a string literal",
            | Self::NoFinalParenthesis => "expected `)`",
            | Self::BadlyFormed | Self::Junk(_) => "unexpected token",
            | Self::PopWithoutPush => "no matching `push_options`",
            | Self::Fault(_) => "the pragma is ignored",
            | Self::OptimizeIgnored(_) => "the functions after it keep strict semantics",
            | Self::BadOptimizeOption(_) | Self::OtherLanguageOption(..) =>
                "GCC applies no such option to a function",
        }
    }
}

/// How a diagnostic pragma went wrong, each in its compiler's terms.
/// GCC: <https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html>.
/// C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
/// PDF p. 171.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PragmaDiagnosticProblem<'tu> {
    /// GCC: nothing follows `diagnostic`.
    GccMissingKind,
    /// GCC: what follows `diagnostic` is no kind it knows.
    GccExpectedKind,
    /// GCC: no string literal follows the kind.
    GccMissingOption,
    /// GCC: the string names no option.
    GccUnknownOption,
    /// GCC: the string names an option that is no warning's.
    GccNotWarningOption(&'tu str),
    /// GCC: `ignored_attributes` without its operand.
    GccMissingAttribute,
    /// Clang: what follows `diagnostic` is no kind it knows.
    ClangInvalidKind,
    /// Clang: tokens after the pragma is complete.
    ClangUnexpectedToken,
    /// Clang: `pop` without a `push`.
    ClangCouldNotPop,
    /// Clang: the string does not begin `-W` or `-R`.
    ClangInvalidOption,
    /// Clang: the string names no warning group.
    ClangUnknownGroup(&'tu str),
    /// Clang: `#pragma warning` that does not read as it says here.
    ClangWarning(&'static str),
    /// Clang: tokens after `#pragma warning(...)`.
    ClangWarningExtraTokens,
    /// Clang: an error, no warning: no string literal follows the kind.
    ExpectedString,
    /// GCC: an error, `-Wimplicit-fallthrough=` without its value. These
    /// three are GCC's words, quoted as GCC quotes them in the C locale.
    GccMissingArgument,
    /// GCC: an error, a value of `-Wimplicit-fallthrough=` that is no
    /// non-negative integer.
    GccNegativeArgument,
    /// GCC: an error, a value of `-Wimplicit-fallthrough=` greater than
    /// `INT_MAX`.
    GccArgumentTooLarge,
}

impl PragmaDiagnosticProblem<'_> {
    /// The warning group that controls the problem, which each compiler
    /// picks: `-Wpragmas` in GCC, `-Wunknown-pragmas` and
    /// `-Wunknown-warning-option` in Clang.
    pub(crate) const fn group(self) -> Option<crate::configuration::DiagnosticGroup> {
        use crate::configuration::DiagnosticGroup as G;
        match self {
            | Self::GccMissingKind
            | Self::GccExpectedKind
            | Self::GccMissingOption
            | Self::GccUnknownOption
            | Self::GccNotWarningOption(_)
            | Self::GccMissingAttribute => Some(G::Pragmas),
            | Self::ClangInvalidKind
            | Self::ClangUnexpectedToken
            | Self::ClangCouldNotPop
            | Self::ClangInvalidOption
            | Self::ClangWarning(_) => Some(G::UnknownStdcPragma),
            | Self::ClangUnknownGroup(_) => Some(G::UnknownWarningOption),
            | Self::ClangWarningExtraTokens => Some(G::ExtraTokens),
            | Self::ExpectedString
            | Self::GccMissingArgument
            | Self::GccNegativeArgument
            | Self::GccArgumentTooLarge => None,
        }
    }

    fn message(self, arena: &Bump) -> &str {
        match self {
            | Self::GccMissingKind =>
                "missing `error`, `warning`, `ignored`, `push`, `pop`, or `ignored_attributes` \
                 after `#pragma GCC diagnostic` [-Wpragmas]",
            | Self::GccExpectedKind =>
                "expected `error`, `warning`, `ignored`, `push`, `pop`, `ignored_attributes` after \
                 `#pragma GCC diagnostic` [-Wpragmas]",
            | Self::GccMissingOption =>
                "missing option after `#pragma GCC diagnostic` kind [-Wpragmas]",
            | Self::GccUnknownOption =>
                "unknown option after `#pragma GCC diagnostic` kind [-Wpragmas]",
            | Self::GccNotWarningOption(option) => format_in!(
                arena,
                "`{option}` is not an option that controls warnings [-Wpragmas]"
            ),
            | Self::GccMissingAttribute =>
                "missing attribute name after `#pragma GCC diagnostic ignored_attributes` \
                 [-Wpragmas]",
            | Self::ClangInvalidKind =>
                "pragma diagnostic expected `error`, `warning`, `ignored`, `fatal`, `push`, or \
                 `pop` [-Wunknown-pragmas]",
            | Self::ClangUnexpectedToken =>
                "unexpected token in pragma diagnostic [-Wunknown-pragmas]",
            | Self::ClangCouldNotPop =>
                "pragma diagnostic pop could not pop, no matching push [-Wunknown-pragmas]",
            | Self::ClangInvalidOption =>
                "pragma diagnostic expected option name (e.g. \"-Wundef\") [-Wunknown-pragmas]",
            | Self::ClangUnknownGroup(option) => format_in!(
                arena,
                "unknown warning group `{option}`, ignored [-Wunknown-warning-option]"
            ),
            | Self::ClangWarning(expected) => format_in!(arena, "{expected} [-Wunknown-pragmas]"),
            | Self::ClangWarningExtraTokens =>
                "extra tokens at end of #pragma warning directive [-Wextra-tokens]",
            | Self::ExpectedString => "expected string literal in pragma diagnostic",
            | Self::GccMissingArgument => "missing argument to '-Wimplicit-fallthrough='",
            | Self::GccNegativeArgument =>
                "argument to '-Wimplicit-fallthrough=' should be a non-negative integer",
            | Self::GccArgumentTooLarge =>
                "argument to '-Wimplicit-fallthrough=' is bigger than 2147483647",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            | Self::GccMissingKind | Self::GccExpectedKind | Self::ClangInvalidKind =>
                "expected a kind of diagnostic pragma",
            | Self::GccMissingOption | Self::ExpectedString => "expected a string literal",
            | Self::GccMissingArgument | Self::GccNegativeArgument => "expected a number",
            | Self::GccArgumentTooLarge => "too large",
            | Self::GccUnknownOption | Self::ClangUnknownGroup(_) => "no such warning option",
            | Self::GccNotWarningOption(_) | Self::ClangInvalidOption => "no warning option",
            | Self::GccMissingAttribute => "expected an attribute name",
            | Self::ClangUnexpectedToken
            | Self::ClangWarning(_)
            | Self::ClangWarningExtraTokens => "unexpected token",
            | Self::ClangCouldNotPop => "no matching `push`",
        }
    }
}
