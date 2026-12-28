//! Tokens produced for the parser.
//!
//! These are the tokens of translation phase 7: keywords, identifiers,
//! constants, string literals, and punctuators. C99: §5.1.1.2 paragraph 1
//! item 7, p. 10; PDF p. 22, and the `token` categories of §6.4 paragraphs
//! 1 and 3, p. 49; PDF p. 61 (also §A.1.1, p. 403; PDF p. 415).
//!
//! Literal carriers hold up to 64 bits; conversion selects types and bounds
//! values using the configured target. Those widths are
//! implementation-defined (§5.2.4.2.1 paragraph 1, pp. 21-22; PDF
//! pp. 33-34).

use std::fmt::{
    Debug,
    Display,
    Formatter,
    Result as FmtResult,
};

use crate::{
    configuration::{
        CStandard,
        CompilerConfiguration,
        Feature,
        FeatureOrigin,
    },
    decimal_float::{
        Decimal,
        DecimalFormat,
    },
    diagnostics::quote_spelling,
    float_parsing::LongDouble,
    translation_phases::{
        Context,
        GetPosition,
        GetSourceVectors,
        SourcePosition,
        SourceVectors,
    },
    util::{
        packed::Packed,
        string_cache::StringCacheId,
    },
};

/// A phase-7 `token`, with its spelling and provenance.
///
/// C99: §6.4 paragraph 1, p. 49; PDF p. 61.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Token {
    pub(crate) kind:           TokenType,
    pub(crate) source_vectors: SourceVectors,
    pub(crate) contents:       StringCacheId,
}

/// The category of a phase-7 token.
///
/// C99: §6.4 paragraph 3, p. 49; PDF p. 61. An `enumeration-constant` is an
/// identifier until declarations are analyzed (§6.4.4.3, p. 59; PDF p. 71).
// Structural equality remains available to unit tests, but production parser
// code must name the particular category and payload it needs to inspect.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) enum TokenType {
    Integer(IntegerTokenType),
    Float(FloatTokenType),
    Identifier,
    Keyword(KeywordTokenType),
    Operator(OperatorTokenType),
    String(StringTokenType),
    Character(CharacterTokenType),
}

/// A `keyword`.
///
/// C99: §6.4.1 paragraph 1, p. 50; PDF p. 62.
/// C11: §6.4.1p1, p. 58; PDF p. 76. C23: §6.4.1p1, p. 53;
/// PDF p. 66. GNU/MSVC entries and C2y `_Countof` are extensions.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum KeywordTokenType {
    Auto,
    Break,
    Case,
    Char,
    Const,
    Continue,
    Default,
    Do,
    Double,
    Else,
    Enum,
    Extern,
    Float,
    For,
    Goto,
    If,
    Inline,
    Int,
    Long,
    Register,
    Restrict,
    Return,
    Short,
    Signed,
    Sizeof,
    Static,
    Struct,
    Switch,
    Typedef,
    Union,
    Unsigned,
    Void,
    Volatile,
    While,
    Bool,
    Complex,
    Imaginary,
    Alignas,
    Alignof,
    Atomic,
    Generic,
    Noreturn,
    StaticAssert,
    ThreadLocal,
    BitInt,
    Decimal32,
    Decimal64,
    Decimal128,
    Constexpr,
    True,
    False,
    Nullptr,
    Typeof,
    TypeofUnqual,
    Countof,
    Attribute,
    Asm,
    Extension,
    BuiltinVaArg,
    BuiltinVaStart,
    BuiltinVaEnd,
    BuiltinVaCopy,
    BuiltinOffsetof,
    BuiltinTypesCompatible,
    BuiltinChooseExpr,
    LocalLabel,
    Int128,
    AutoType,
    Real,
    Imag,
    Declspec,
    Int8,
    Int16,
    Int32,
    Int64,
    Cdecl,
    Stdcall,
    Fastcall,
    Vectorcall,
    Thiscall,
    Pascal,
    Regcall,
    Ptr32,
    Ptr64,
    Unaligned,
    W64,
    Sptr,
    Uptr,
    Forceinline,
    Try,
    Except,
    Finally,
    Leave,
    MsAsm,
    Pragma,
    Float128,
    BuiltinConvertVector,
    BuiltinBitCast,
    Float32,
    Float64,
    /// `_Float128`; `Float128` is GNU `__float128`.
    InterchangeFloat128,
    Float32x,
    Float64x,
    Float16,
    /// `__bf16`.
    BFloat16,
    /// `__fp16`.
    Fp16,
}

/// The `_FloatN` and `_FloatNx` keywords bcc provides: the binary
/// interchange types `_Float16`, `_Float32`, `_Float64` and `_Float128`, and
/// the extended types `_Float32x` and `_Float64x`; and the other 16-bit
/// floating keywords, GCC's and Clang's `__bf16` and Clang's `__fp16`, which
/// combine with `_Complex` as these do (and are refused with it).
/// C23: §H.2.2 paragraph 3, p. 553; PDF p. 566; §H.2.4 paragraph 2, p. 554;
/// PDF p. 567.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum InterchangeFloat {
    Float16,
    BFloat16,
    Fp16,
    Float32,
    Float64,
    Float128,
    Float32x,
    Float64x,
}

impl InterchangeFloat {
    /// The format a type keyword names.
    pub(crate) const fn from_keyword(keyword: KeywordTokenType) -> Option<Self> {
        Some(match keyword {
            | KeywordTokenType::Float32 => Self::Float32,
            | KeywordTokenType::Float64 => Self::Float64,
            | KeywordTokenType::InterchangeFloat128 => Self::Float128,
            | KeywordTokenType::Float32x => Self::Float32x,
            | KeywordTokenType::Float64x => Self::Float64x,
            | KeywordTokenType::Float16 => Self::Float16,
            | KeywordTokenType::BFloat16 => Self::BFloat16,
            | KeywordTokenType::Fp16 => Self::Fp16,
            | _ => return None,
        })
    }

    /// The keyword as written in C source.
    pub(crate) const fn spelling(self) -> &'static str {
        match self {
            | Self::Float32 => "_Float32",
            | Self::Float64 => "_Float64",
            | Self::Float128 => "_Float128",
            | Self::Float32x => "_Float32x",
            | Self::Float64x => "_Float64x",
            | Self::Float16 => "_Float16",
            | Self::BFloat16 => "__bf16",
            | Self::Fp16 => "__fp16",
        }
    }
}

/// A `punctuator`. Digraphs map to the punctuators they behave as (§6.4.6
/// paragraph 3, p. 64; PDF p. 76). `#` and `##` are absent: no phase-7
/// grammar uses them, so they never become tokens.
///
/// C99: §6.4.6 paragraph 1, p. 63; PDF p. 75.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum OperatorTokenType {
    Plus,
    Minus,
    Asterisk,
    ForwardSlash,
    Percent,
    LessThanLessThan,
    GreaterThanGreaterThan,
    LessThan,
    LessThanEquals,
    GreaterThan,
    GreaterThanEquals,
    EqualsEquals,
    ExclamationMarkEquals,
    Ampersand,
    Caret,
    Pipe,
    AmpersandAmpersand,
    PipePipe,
    QuestionMark,
    Colon,
    Semicolon,
    OpeningParenthesis,
    ClosingParenthesis,
    OpeningSquareBracket,
    ClosingSquareBracket,
    OpeningCurlyBrace,
    ClosingCurlyBrace,
    Period,
    Arrow,
    PlusPlus,
    MinusMinus,
    Comma,
    Tilde,
    ExclamationMark,
    Equals,
    PlusEquals,
    MinusEquals,
    AsteriskEquals,
    ForwardSlashEquals,
    PercentEquals,
    LessThanLessThanEquals,
    GreaterThanGreaterThanEquals,
    AmpersandEquals,
    CaretEquals,
    PipeEquals,
    Ellipsis,
}

/// An `integer-constant` with the type its value and suffix give it.
///
/// 8-byte values are [`Packed`] so tokens and constants stay 4-byte aligned.
///
/// C99: §6.4.4.1 paragraph 5, pp. 55-56; PDF pp. 67-68.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub(crate) enum IntegerTokenType {
    Int(i32),
    Long(Packed<i64>),
    LongLong(Packed<i64>),
    UnsignedInt(u32),
    UnsignedLong(Packed<u64>),
    UnsignedLongLong(Packed<u64>),
    /// C23 bit-precise suffix: magnitude, minimum width, unsignedness.
    BitInt(Packed<u64>, u8, bool),
    /// C23 bit-precise suffix on a magnitude of more than 64 bits: the
    /// constant's spelling, its minimum width and unsignedness. Semantic
    /// analysis reads the value from the spelling
    /// ([`super::bit_precise_magnitude`]).
    /// C23: §6.4.4.2 paragraph 6, p. 64; PDF p. 77.
    WideBitInt(StringCacheId, u32, bool),
    /// GNU imaginary integer constant.
    Imaginary(Packed<u64>, ImaginaryIntegerKind),
}

/// A `floating-constant`: `double` unsuffixed, `float` with `f` or `F`, and
/// `long double` with `l` or `L`.
///
/// C99: §6.4.4.2 paragraph 4, p. 58; PDF p. 70.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum FloatTokenType {
    Float(f32),
    Double(Packed<f64>),
    LongDouble(LongDouble),
    /// GNU imaginary floating constants preserve their component precision.
    ImaginaryFloat(f32),
    ImaginaryDouble(Packed<f64>),
    ImaginaryLongDouble(LongDouble),
    Float128(crate::binary128::Binary128),
    ImaginaryFloat128(crate::binary128::Binary128),
    /// A `long double` constant of a target whose `long double` is IEEE
    /// binary128 (WebAssembly), with its exact binary128 value.
    /// C99: §6.4.4.2 paragraph 4, p. 58; PDF p. 70.
    LongDouble128(crate::binary128::Binary128),
    ImaginaryLongDouble128(crate::binary128::Binary128),
    /// `_Float32`, `_Float64`, `_Float32x` and `_Float64x` constants, with
    /// the values of the standard types whose representation they share;
    /// an `f128` constant is [`Self::Float128`].
    /// C23: §H.5.2 paragraph 2, p. 560; PDF p. 573.
    Float32(f32),
    Float64(Packed<f64>),
    Float32x(Packed<f64>),
    Float64x(LongDouble),
    /// An `f16` constant.
    /// C23: §H.5.2 paragraph 2, p. 560; PDF p. 573.
    Float16(HalfConstant),
    /// A `bf16` constant, a GCC extension (GCC manual, "Half-Precision
    /// Floating Point").
    BFloat16(HalfConstant),
    /// GNU imaginary interchange and extended constants (`1.0f16i`,
    /// `1.0if32x`), of the complex type of their real component's, which
    /// keeps that component's value; an `f128` one is
    /// [`Self::ImaginaryFloat128`].
    /// GNU extension: GCC manual, "Complex Numbers"; C23: §H.5.2
    /// paragraph 2, p. 560; PDF p. 573.
    ImaginaryFloat16(HalfConstant),
    ImaginaryFloat32(f32),
    ImaginaryFloat64(Packed<f64>),
    ImaginaryFloat32x(Packed<f64>),
    ImaginaryFloat64x(LongDouble),
    /// `df`, `dd` and `dl` constants (or `DF`, `DD`, `DL`): the BID
    /// encodings of `_Decimal32`, `_Decimal64` and `_Decimal128` values,
    /// whose coefficient is the digits as written when the type holds them.
    /// C23: §6.4.4.3 paragraphs 5-7, pp. 61-62; PDF pp. 74-75.
    Decimal32(u32),
    Decimal64(Packed<u64>),
    Decimal128(Packed<u128>),
}

/// A `_Float16` or `__bf16` constant: its 16-bit encoding, and its value
/// rounded once to binary32. GCC evaluates these constants and operations
/// to the range and precision of `float` (C99 §5.2.4.2.2 paragraph 7, p. 24;
/// PDF p. 36, `FLT_EVAL_METHOD`) and reads the second; Clang reads the
/// first.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) struct HalfConstant {
    pub(crate) bits:   u16,
    pub(crate) single: f32,
}

/// A `character-constant` and its value.
///
/// C99: §6.4.4.4 paragraphs 1-2, pp. 59-60; PDF pp. 71-72, with values from
/// paragraphs 10-11, p. 61; PDF p. 73.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum CharacterTokenType {
    /// A narrow constant of one byte, held as that byte.
    Char(char),
    WideChar(u32),
    EncodedChar(u32, LiteralEncoding),
    /// Packed integer value of an ordinary multi-character constant.
    ///
    /// The value is implementation-defined (§6.4.4.4 paragraph 10): each
    /// byte is shifted in after the ones before it, as GCC does.
    MultiChar(i32),
}

/// A character or wide `string-literal`, decoded into literal units.
///
/// C99: §6.4.5 paragraphs 1-2, p. 62; PDF p. 74.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum StringTokenType {
    String(LiteralId),
    WideString(LiteralId),
    /// C11/C23 encoding-prefixed literal, retaining code-point/numeric units.
    EncodedString(LiteralId, LiteralEncoding),
}

impl StringTokenType {
    /// The literal of a string of single bytes: an ordinary one or `u8`.
    pub(crate) const fn narrow(self) -> Option<LiteralId> {
        match self {
            | Self::String(id) | Self::EncodedString(id, LiteralEncoding::Utf8) => Some(id),
            | _ => None,
        }
    }
}

/// Literal values live outside the UTF-8 source-spelling interner.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub(crate) struct LiteralId(pub(crate) u32);

/// Preserve numeric execution codes separately from source characters. This
/// also retains their meaning when phase 6 concatenates narrow/wide literals.
///
/// C99: a unit is one element after phase-5 conversion, §5.1.1.2 paragraph 1
/// item 5, p. 10; PDF p. 22. `Numeric` is the value of an octal or
/// hexadecimal escape, §6.4.4.4 paragraphs 5-6, p. 60; PDF p. 72.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub(crate) enum LiteralUnit {
    Character(char),
    Numeric(u32),
}

/// Literal encodings introduced by C11 §6.4.5p1 and C23 §6.4.4.4p1.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum LiteralEncoding {
    Utf8,
    Utf16,
    Utf32,
}

/// GNU imaginary integer component types (extension to C99 §6.4.4.1).
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub(crate) enum ImaginaryIntegerKind {
    Int,
    Long,
    LongLong,
    UnsignedInt,
    UnsignedLong,
    UnsignedLongLong,
}

/// A signed type an integer-constant widening warning names.
///
/// C99: §6.4.4.1 paragraph 5, pp. 55-56; PDF pp. 67-68.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub(crate) enum SignedIntegerLiteralType {
    Int,
    Long,
}

/// An unsigned type an integer constant can have.
///
/// C99: §6.4.4.1 paragraph 5, pp. 55-56; PDF pp. 67-68.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
#[expect(
    clippy::enum_variant_names,
    reason = "We are repeating the word 'unsigned' a lot here, but I think it's clearer this way."
)]
pub(crate) enum UnsignedIntegerLiteralType {
    UnsignedInt,
    UnsignedLong,
    UnsignedLongLong,
}

/// An `integer-suffix`; `u` and `l` may come in either order and case,
/// but `ll` and `LL` may not mix cases.
///
/// C99: §6.4.4.1 paragraph 1, p. 55; PDF p. 67.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Copy)]
pub(crate) enum IntegerSuffix {
    Unsigned,
    Long,
    LongLong,
    UnsignedLong,
    UnsignedLongLong,
}

/// Classification retains spelling origin independently of the parser kind.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeywordClassification {
    /// Reserved __asm can introduce either GNU or MSVC assembly.
    /// GNU/MSVC extensions to C99 §6.8p1, p. 131; PDF p. 143.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Alternate-Keywords.html>
    /// <https://learn.microsoft.com/en-us/cpp/assembler/inline/asm>
    pub(crate) ambiguous_asm: bool,
    pub(crate) spelling:      &'static str,
    pub(crate) kind:          KeywordTokenType,
    pub(crate) origin:        Option<FeatureOrigin>,
}

impl Token {
    /// Takes written assembly role from shared keyword metadata.
    /// GNU/MSVC extensions to C99 §6.8p1, p. 131; PDF p. 143.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Alternate-Keywords.html>
    /// <https://learn.microsoft.com/en-us/cpp/assembler/inline/asm>
    pub(crate) fn uses_ambiguous_asm(self, configuration: CompilerConfiguration) -> bool {
        KeywordTokenType::classify(self.contents, configuration)
            .is_some_and(|keyword| keyword.ambiguous_asm)
    }
}

impl ImaginaryIntegerKind {
    pub(crate) fn type_name(self) -> &'static str {
        match self {
            | Self::Int => "int _Complex",
            | Self::Long => "long _Complex",
            | Self::LongLong => "long long _Complex",
            | Self::UnsignedInt => "unsigned int _Complex",
            | Self::UnsignedLong => "unsigned long _Complex",
            | Self::UnsignedLongLong => "unsigned long long _Complex",
        }
    }
}

impl FloatTokenType {
    /// The C type named by this constant's suffix.
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            | Self::Float(_) => "float",
            | Self::Double(_) => "double",
            | Self::LongDouble(_) | Self::LongDouble128(_) => "long double",
            | Self::Float128(_) => "__float128",
            | Self::ImaginaryFloat128(_) => "__float128 _Complex",
            | Self::ImaginaryFloat(_) => "float _Complex",
            | Self::ImaginaryDouble(_) => "double _Complex",
            | Self::ImaginaryLongDouble(_) | Self::ImaginaryLongDouble128(_) =>
                "long double _Complex",
            | Self::Float32(_) => "_Float32",
            | Self::Float64(_) => "_Float64",
            | Self::Float32x(_) => "_Float32x",
            | Self::Float64x(_) => "_Float64x",
            | Self::Float16(_) => "_Float16",
            | Self::BFloat16(_) => "__bf16",
            | Self::ImaginaryFloat16(_) => "_Float16 _Complex",
            | Self::ImaginaryFloat32(_) => "_Float32 _Complex",
            | Self::ImaginaryFloat64(_) => "_Float64 _Complex",
            | Self::ImaginaryFloat32x(_) => "_Float32x _Complex",
            | Self::ImaginaryFloat64x(_) => "_Float64x _Complex",
            | Self::Decimal32(_) => "_Decimal32",
            | Self::Decimal64(_) => "_Decimal64",
            | Self::Decimal128(_) => "_Decimal128",
        }
    }

    /// A decimal floating constant of `value`'s format.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "A decimal32 or decimal64 encoding is in the low bits."
    )]
    pub(crate) fn decimal(value: Decimal) -> Self {
        match value.format {
            | DecimalFormat::Decimal32 => Self::Decimal32(value.bits as u32),
            | DecimalFormat::Decimal64 => Self::Decimal64(Packed::new(value.bits as u64)),
            | DecimalFormat::Decimal128 => Self::Decimal128(Packed::new(value.bits)),
        }
    }

    /// The value of a decimal floating constant.
    pub(crate) fn decimal_value(self) -> Option<Decimal> {
        Some(match self {
            | Self::Decimal32(bits) =>
                Decimal::from_bits(u128::from(bits), DecimalFormat::Decimal32),
            | Self::Decimal64(bits) =>
                Decimal::from_bits(u128::from(bits.get()), DecimalFormat::Decimal64),
            | Self::Decimal128(bits) => Decimal::from_bits(bits.get(), DecimalFormat::Decimal128),
            | _ => return None,
        })
    }
}

impl LiteralEncoding {
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            | Self::Utf8 => "u8",
            | Self::Utf16 => "u",
            | Self::Utf32 => "U",
        }
    }

    pub(crate) fn type_name(self) -> &'static str {
        match self {
            | Self::Utf8 => "char8_t",
            | Self::Utf16 => "char16_t",
            | Self::Utf32 => "char32_t",
        }
    }
}

impl CharacterTokenType {
    /// The value of the constant under `target`: a wide code unit in the
    /// representation of `wchar_t`, and a one-byte narrow constant as a
    /// plain `char` converted to `int`, so negative where `char` is signed
    /// (`'\xff'` is -1), in `#if` (§6.10.1p4) as in phase 7. Other
    /// constants keep their stored value.
    /// C99: §6.4.4.4p10-11, p. 61; PDF p. 73; §6.10.1p4, p. 148; PDF p. 160.
    pub(crate) fn target_value(self, target: &crate::target::TargetLayout) -> i64 {
        let Self::WideChar(unit) = self else {
            let value = self.into();
            return if matches!(self, Self::Char(_))
                && target.char_signed
                && (128..=255).contains(&value)
            {
                value - 256
            } else {
                value
            };
        };
        let (bits, signed) = target.integer(target.wchar_t).unwrap();
        let value = i64::from(unit & (u32::MAX >> (32 - bits)));
        if signed && value >= 1_i64 << (bits - 1) {
            value - (1_i64 << bits)
        } else {
            value
        }
    }
}

/// When an alternate keyword spelling is a keyword.
#[derive(Debug, Clone, Copy)]
enum AliasGate {
    /// A reserved spelling, a keyword in every mode.
    Always,
    /// An ordinary identifier unless GNU extensions are enabled.
    GnuExtensions,
    /// A keyword where the configuration accepts the feature.
    Feature(Feature),
}

/// An alternate spelling of a keyword: the keyword it spells, when it is
/// one, and the origin its extension diagnostics name.
#[derive(Debug, Clone, Copy)]
struct KeywordAlias {
    spelling: &'static str,
    kind:     KeywordTokenType,
    gate:     AliasGate,
    origin:   Option<FeatureOrigin>,
}

const fn alias(
    spelling: &'static str,
    kind: KeywordTokenType,
    gate: AliasGate,
    origin: Option<FeatureOrigin>,
) -> KeywordAlias {
    KeywordAlias {
        spelling,
        kind,
        gate,
        origin,
    }
}

/// A C23 keyword spelled differently from an earlier keyword with the same
/// meaning, gated by C23 keywords. C23: §6.4.1 paragraph 3, p. 53; PDF
/// p. 66.
const fn c23_alias(spelling: &'static str, kind: KeywordTokenType) -> KeywordAlias {
    alias(
        spelling,
        kind,
        AliasGate::Feature(Feature::C23Keywords),
        Some(FeatureOrigin::Standard(CStandard::C23)),
    )
}

/// A GNU spelling reserved to the implementation, so a keyword in every
/// mode. Neither GCC nor Clang reports one under `-pedantic`, even for a
/// keyword the revision lacks (`__inline__` in C89, `__thread` before C11),
/// so it has no diagnostic origin; only the complex-type spellings are
/// reported before C99, as `_Complex` is.
/// C99: §7.1.3 paragraph 1, p. 166; PDF p. 178.
const fn gnu_alias(spelling: &'static str, kind: KeywordTokenType) -> KeywordAlias {
    let origin = match kind {
        | KeywordTokenType::Complex => Some(FeatureOrigin::Standard(CStandard::C99)),
        | _ => None,
    };
    alias(spelling, kind, AliasGate::Always, origin)
}

/// Alternate keyword spellings, in the order their IDs follow
/// [`KeywordTokenType::ALL`] in the reserved interner prefix.
const KEYWORD_ALIASES: [KeywordAlias; 29] = {
    use KeywordTokenType as K;
    [
        c23_alias("bool", K::Bool),
        c23_alias("alignas", K::Alignas),
        c23_alias("alignof", K::Alignof),
        c23_alias("static_assert", K::StaticAssert),
        c23_alias("thread_local", K::ThreadLocal),
        gnu_alias("__inline", K::Inline),
        gnu_alias("__inline__", K::Inline),
        gnu_alias("__restrict", K::Restrict),
        gnu_alias("__restrict__", K::Restrict),
        gnu_alias("__const", K::Const),
        gnu_alias("__const__", K::Const),
        gnu_alias("__volatile", K::Volatile),
        gnu_alias("__volatile__", K::Volatile),
        gnu_alias("__signed", K::Signed),
        gnu_alias("__signed__", K::Signed),
        gnu_alias("__alignof", K::Alignof),
        gnu_alias("__alignof__", K::Alignof),
        gnu_alias("__complex", K::Complex),
        gnu_alias("__complex__", K::Complex),
        gnu_alias("__real", K::Real),
        gnu_alias("__imag", K::Imag),
        gnu_alias("__typeof", K::Typeof),
        gnu_alias("__typeof__", K::Typeof),
        gnu_alias("__typeof_unqual", K::TypeofUnqual),
        gnu_alias("__typeof_unqual__", K::TypeofUnqual),
        gnu_alias("__attribute", K::Attribute),
        // GNU thread-local storage: GCC manual, "Thread-Local Storage".
        // <https://gcc.gnu.org/onlinedocs/gcc/Thread-Local.html>
        gnu_alias("__thread", K::ThreadLocal),
        // Not reserved, so an identifier in strict modes.
        alias(
            "asm",
            K::Asm,
            AliasGate::GnuExtensions,
            Some(FeatureOrigin::Gnu),
        ),
        alias(
            "_asm",
            K::MsAsm,
            AliasGate::Feature(Feature::MsAsm),
            Some(Feature::MsAsm.origin()),
        ),
    ]
};

const fn alias_spellings() -> [&'static str; KEYWORD_ALIASES.len()] {
    let mut spellings = [""; KEYWORD_ALIASES.len()];
    let mut index = 0;
    while index < spellings.len() {
        spellings[index] = KEYWORD_ALIASES[index].spelling;
        index += 1;
    }
    spellings
}

impl KeywordTokenType {
    /// Alias spellings occupy the rest of the reserved interner prefix, in
    /// the order of [`KEYWORD_ALIASES`].
    pub(crate) const ALIASES: &'static [&'static str] = &alias_spellings();
    /// Contexts reserve this contiguous prefix before interning source text.
    /// Keep this in discriminant order; the constructor and regression test
    /// verify that each spelling has its well-known ID.
    pub(crate) const ALL: &[Self] = &[
        Self::Auto,
        Self::Break,
        Self::Case,
        Self::Char,
        Self::Const,
        Self::Continue,
        Self::Default,
        Self::Do,
        Self::Double,
        Self::Else,
        Self::Enum,
        Self::Extern,
        Self::Float,
        Self::For,
        Self::Goto,
        Self::If,
        Self::Inline,
        Self::Int,
        Self::Long,
        Self::Register,
        Self::Restrict,
        Self::Return,
        Self::Short,
        Self::Signed,
        Self::Sizeof,
        Self::Static,
        Self::Struct,
        Self::Switch,
        Self::Typedef,
        Self::Union,
        Self::Unsigned,
        Self::Void,
        Self::Volatile,
        Self::While,
        Self::Bool,
        Self::Complex,
        Self::Imaginary,
        Self::Alignas,
        Self::Alignof,
        Self::Atomic,
        Self::Generic,
        Self::Noreturn,
        Self::StaticAssert,
        Self::ThreadLocal,
        Self::BitInt,
        Self::Decimal32,
        Self::Decimal64,
        Self::Decimal128,
        Self::Constexpr,
        Self::True,
        Self::False,
        Self::Nullptr,
        Self::Typeof,
        Self::TypeofUnqual,
        Self::Countof,
        Self::Attribute,
        Self::Asm,
        Self::Extension,
        Self::BuiltinVaArg,
        Self::BuiltinVaStart,
        Self::BuiltinVaEnd,
        Self::BuiltinVaCopy,
        Self::BuiltinOffsetof,
        Self::BuiltinTypesCompatible,
        Self::BuiltinChooseExpr,
        Self::LocalLabel,
        Self::Int128,
        Self::AutoType,
        Self::Real,
        Self::Imag,
        Self::Declspec,
        Self::Int8,
        Self::Int16,
        Self::Int32,
        Self::Int64,
        Self::Cdecl,
        Self::Stdcall,
        Self::Fastcall,
        Self::Vectorcall,
        Self::Thiscall,
        Self::Pascal,
        Self::Regcall,
        Self::Ptr32,
        Self::Ptr64,
        Self::Unaligned,
        Self::W64,
        Self::Sptr,
        Self::Uptr,
        Self::Forceinline,
        Self::Try,
        Self::Except,
        Self::Finally,
        Self::Leave,
        Self::MsAsm,
        Self::Pragma,
        Self::Float128,
        Self::BuiltinConvertVector,
        Self::BuiltinBitCast,
        Self::Float32,
        Self::Float64,
        Self::InterchangeFloat128,
        Self::Float32x,
        Self::Float64x,
        Self::Float16,
        Self::BFloat16,
        Self::Fp16,
    ];

    /// Classifies an identifier after preprocessing has finished. It is an
    /// integer-index lookup and cheap configuration tests: no cache access
    /// or string comparison is needed for ordinary identifiers.
    /// C99: a token that could be a keyword or an identifier is a keyword,
    /// §6.4.2.1p4, p. 51; PDF p. 63. Later/non-ISO keywords are
    /// extensions; reserved aliases retain their own diagnostic origin.
    pub(crate) fn classify(
        id: StringCacheId,
        configuration: CompilerConfiguration,
    ) -> Option<KeywordClassification> {
        let index = id.to_u32().checked_sub(1)? as usize;
        if let Some(&kind) = Self::ALL.get(index) {
            // These take only expression operands and may name user bindings.
            // C99: §6.2.1p4, pp. 29-30; PDF pp. 41-42. `va_arg` keeps
            // its reserved type-operand grammar, as in GCC and Clang.
            if matches!(
                kind,
                Self::BuiltinVaStart | Self::BuiltinVaEnd | Self::BuiltinVaCopy
            ) {
                return None;
            }
            // The reserved GNU alias overlaps MSVC's statement introducer.
            // With MS assembly enabled, its grammar owner selects the origin;
            // as a reserved GNU spelling it is reported under neither.
            if kind == Self::MsAsm {
                let msvc = configuration.accepts(Feature::MsAsm);
                return Some(KeywordClassification {
                    kind:          if msvc { Self::MsAsm } else { Self::Asm },
                    origin:        None,
                    spelling:      kind.spelling(),
                    ambiguous_asm: true,
                });
            }
            let clang = matches!(
                configuration.compiler_identity(),
                crate::configuration::CompilerIdentity::Clang
                    | crate::configuration::CompilerIdentity::ClangCl
            );
            let (enabled, origin) = match kind {
                | Self::Inline => (
                    configuration.accepts(Feature::Inline),
                    configuration.reported_origin(Feature::Inline),
                ),
                | Self::Restrict => (
                    configuration.accepts(Feature::Restrict),
                    Some(Feature::Restrict.origin()),
                ),
                | Self::Bool => (true, Some(Feature::Bool.origin())),
                | Self::Complex => (true, Some(Feature::Complex.origin())),
                | Self::Imaginary => (true, Some(Feature::Imaginary.origin())),
                | Self::Alignas => (
                    configuration.accepts(Feature::Alignas),
                    Some(Feature::Alignas.origin()),
                ),
                | Self::Alignof => (
                    configuration.accepts(Feature::Alignof),
                    Some(Feature::Alignof.origin()),
                ),
                | Self::Atomic => (
                    configuration.accepts(Feature::Atomic),
                    Some(Feature::Atomic.origin()),
                ),
                | Self::Generic => (
                    configuration.accepts(Feature::Generic),
                    Some(Feature::Generic.origin()),
                ),
                | Self::Noreturn => (
                    configuration.accepts(Feature::Noreturn),
                    Some(Feature::Noreturn.origin()),
                ),
                | Self::StaticAssert => (
                    configuration.accepts(Feature::StaticAssert),
                    Some(Feature::StaticAssert.origin()),
                ),
                | Self::ThreadLocal => (
                    configuration.accepts(Feature::ThreadLocal),
                    Some(Feature::ThreadLocal.origin()),
                ),
                // Under GCC's rules semantic analysis reports `_BitInt` with
                // a valid width (`Analyzer::bit_int_width`).
                | Self::BitInt => (
                    configuration.accepts(Feature::BitInt),
                    (configuration.bit_int_rules() == crate::configuration::RuleSet::Clang)
                        .then(|| Feature::BitInt.origin()),
                ),
                | Self::Decimal32 | Self::Decimal64 | Self::Decimal128 => (
                    configuration.accepts(Feature::DecimalTypes),
                    Some(Feature::DecimalTypes.origin()),
                ),

                | Self::Constexpr
                | Self::True
                | Self::False
                | Self::Nullptr
                | Self::TypeofUnqual => (
                    configuration.accepts(Feature::C23Keywords),
                    Some(Feature::C23Keywords.origin()),
                ),

                // Before C23, GNU modes accept GCC's own `typeof`.
                | Self::Typeof if configuration.accepts(Feature::C23Keywords) =>
                    (true, Some(Feature::C23Keywords.origin())),
                | Self::Typeof => (
                    configuration.gnu_extensions(),
                    configuration.reported_origin(Feature::GnuTypeof),
                ),

                | Self::Countof => (
                    configuration.accepts(Feature::Countof),
                    Some(Feature::Countof.origin()),
                ),
                // `__attribute__`, `__asm__`, `__real__`, `__imag__` and
                // the type-operand builtins are reserved spellings, which
                // neither GCC nor Clang reports under `-pedantic`.
                | Self::Attribute => (configuration.accepts(Feature::GnuAttribute), None),
                | Self::Asm => (configuration.accepts(Feature::GnuAsm), None),
                | Self::Extension => (
                    configuration.accepts(Feature::ExtensionMarker),
                    Some(Feature::ExtensionMarker.origin()),
                ),
                | Self::BuiltinTypesCompatible =>
                    (configuration.accepts(Feature::BuiltinTypesCompatible), None),
                | Self::BuiltinConvertVector | Self::BuiltinBitCast =>
                    (configuration.accepts(Feature::VectorBuiltins), None),
                | Self::BuiltinChooseExpr =>
                    (configuration.accepts(Feature::BuiltinChooseExpr), None),
                // GCC reports `__label__` and `__int128` under `-pedantic`
                // and Clang does not; Clang reports `__auto_type` and GCC
                // does not.
                | Self::LocalLabel => (
                    configuration.accepts(Feature::LocalLabels),
                    (!clang).then(|| Feature::LocalLabels.origin()),
                ),
                | Self::Float128 => (
                    configuration.accepts(Feature::Float128),
                    configuration.reported_origin(Feature::Float128),
                ),
                // Reserved identifiers that glibc declares as typedefs for
                // compilers it does not know to provide them, as for the
                // Clang identity.
                | Self::Float32
                | Self::Float64
                | Self::InterchangeFloat128
                | Self::Float32x
                | Self::Float64x => (
                    configuration.accepts(Feature::InterchangeFloatTypes),
                    Some(Feature::InterchangeFloatTypes.origin()),
                ),
                // GCC reports the type before C23 under `-pedantic`; Clang
                // does not.
                | Self::Float16 => (
                    configuration.accepts(Feature::Float16),
                    matches!(
                        configuration.compiler_identity(),
                        crate::configuration::CompilerIdentity::Gcc
                    )
                    .then(|| Feature::Float16.origin()),
                ),
                // Reserved identifiers: neither compiler reports them.
                | Self::BFloat16 => (configuration.accepts(Feature::BFloat16), None),
                | Self::Fp16 => (configuration.accepts(Feature::Fp16), None),
                | Self::Int128 => (
                    configuration.accepts(Feature::Int128),
                    (!clang).then(|| Feature::Int128.origin()),
                ),
                | Self::AutoType => (
                    configuration.accepts(Feature::AutoType),
                    clang.then(|| Feature::AutoType.origin()),
                ),
                | Self::Real | Self::Imag => (configuration.accepts(Feature::RealImag), None),

                | Self::Declspec => (
                    configuration.accepts(Feature::MsDeclspec),
                    Some(Feature::MsDeclspec.origin()),
                ),
                | Self::Int8 | Self::Int16 | Self::Int32 | Self::Int64 => (
                    configuration.accepts(Feature::MsIntTypes),
                    Some(Feature::MsIntTypes.origin()),
                ),

                | Self::Cdecl
                | Self::Stdcall
                | Self::Fastcall
                | Self::Vectorcall
                | Self::Thiscall
                | Self::Pascal
                | Self::Regcall => (
                    configuration.accepts(Feature::MsCallingConventions),
                    Some(Feature::MsCallingConventions.origin()),
                ),

                | Self::Ptr32
                | Self::Ptr64
                | Self::Unaligned
                | Self::W64
                | Self::Sptr
                | Self::Uptr => (
                    configuration.accepts(Feature::MsTypeQualifiers),
                    Some(Feature::MsTypeQualifiers.origin()),
                ),

                | Self::Forceinline => (
                    configuration.accepts(Feature::MsInline),
                    Some(Feature::MsInline.origin()),
                ),
                | Self::Try | Self::Except | Self::Finally | Self::Leave => (
                    configuration.accepts(Feature::MsSeh),
                    Some(Feature::MsSeh.origin()),
                ),

                | Self::MsAsm => (
                    configuration.accepts(Feature::MsAsm),
                    Some(Feature::MsAsm.origin()),
                ),
                | Self::Pragma => (
                    configuration.accepts(Feature::MsPragma),
                    Some(Feature::MsPragma.origin()),
                ),
                | _ => (true, None),
            };
            return enabled.then_some(KeywordClassification {
                kind,
                origin,
                spelling: kind.spelling(),
                ambiguous_asm: false,
            });
        }
        let alias = KEYWORD_ALIASES.get(index.checked_sub(Self::ALL.len())?)?;
        let enabled = match alias.gate {
            | AliasGate::Always => true,
            | AliasGate::GnuExtensions => configuration.gnu_extensions(),
            | AliasGate::Feature(feature) => configuration.accepts(feature),
        };
        enabled.then_some(KeywordClassification {
            kind:          alias.kind,
            origin:        alias.origin,
            spelling:      alias.spelling,
            ambiguous_asm: false,
        })
    }

    pub(crate) const fn cache_id(self) -> StringCacheId {
        StringCacheId::from_u32(self as u32 + 1)
    }

    /// The keyword whose interned spelling is `id`, the inverse of
    /// [`Self::cache_id`].
    #[cfg(test)]
    pub(crate) fn from_cache_id(id: StringCacheId) -> Option<Self> {
        Self::ALL.get((id.to_u32() - 1) as usize).copied()
    }

    /// The keyword as written in C source.
    pub(crate) fn spelling(self) -> &'static str {
        match self {
            | Self::Auto => "auto",
            | Self::Break => "break",
            | Self::Case => "case",
            | Self::Char => "char",
            | Self::Const => "const",
            | Self::Continue => "continue",
            | Self::Default => "default",
            | Self::Do => "do",
            | Self::Double => "double",
            | Self::Else => "else",
            | Self::Enum => "enum",
            | Self::Extern => "extern",
            | Self::Float => "float",
            | Self::For => "for",
            | Self::Goto => "goto",
            | Self::If => "if",
            | Self::Inline => "inline",
            | Self::Int => "int",
            | Self::Long => "long",
            | Self::Register => "register",
            | Self::Restrict => "restrict",
            | Self::Return => "return",
            | Self::Short => "short",
            | Self::Signed => "signed",
            | Self::Sizeof => "sizeof",
            | Self::Static => "static",
            | Self::Struct => "struct",
            | Self::Switch => "switch",
            | Self::Typedef => "typedef",
            | Self::Union => "union",
            | Self::Unsigned => "unsigned",
            | Self::Void => "void",
            | Self::Volatile => "volatile",
            | Self::While => "while",
            | Self::Bool => "_Bool",
            | Self::Complex => "_Complex",
            | Self::Imaginary => "_Imaginary",
            | Self::Alignas => "_Alignas",
            | Self::Alignof => "_Alignof",
            | Self::Atomic => "_Atomic",
            | Self::Generic => "_Generic",
            | Self::Noreturn => "_Noreturn",
            | Self::StaticAssert => "_Static_assert",
            | Self::ThreadLocal => "_Thread_local",
            | Self::BitInt => "_BitInt",
            | Self::Decimal32 => "_Decimal32",
            | Self::Decimal64 => "_Decimal64",
            | Self::Decimal128 => "_Decimal128",
            | Self::Constexpr => "constexpr",
            | Self::True => "true",
            | Self::False => "false",
            | Self::Nullptr => "nullptr",
            | Self::Typeof => "typeof",
            | Self::TypeofUnqual => "typeof_unqual",
            | Self::Countof => "_Countof",
            | Self::Attribute => "__attribute__",
            | Self::Asm => "__asm__",
            | Self::Extension => "__extension__",
            | Self::BuiltinVaArg => "__builtin_va_arg",
            | Self::BuiltinVaStart => "__builtin_va_start",
            | Self::BuiltinVaEnd => "__builtin_va_end",
            | Self::BuiltinVaCopy => "__builtin_va_copy",
            | Self::BuiltinOffsetof => "__builtin_offsetof",
            | Self::BuiltinTypesCompatible => "__builtin_types_compatible_p",
            | Self::BuiltinChooseExpr => "__builtin_choose_expr",
            | Self::BuiltinConvertVector => "__builtin_convertvector",
            | Self::BuiltinBitCast => "__builtin_bit_cast",
            | Self::LocalLabel => "__label__",
            | Self::Int128 => "__int128",
            | Self::Float128 => "__float128",
            | Self::AutoType => "__auto_type",
            | Self::Real => "__real__",
            | Self::Imag => "__imag__",
            | Self::Declspec => "__declspec",
            | Self::Int8 => "__int8",
            | Self::Int16 => "__int16",
            | Self::Int32 => "__int32",
            | Self::Int64 => "__int64",
            | Self::Cdecl => "__cdecl",
            | Self::Stdcall => "__stdcall",
            | Self::Fastcall => "__fastcall",
            | Self::Vectorcall => "__vectorcall",
            | Self::Thiscall => "__thiscall",
            | Self::Pascal => "__pascal",
            | Self::Regcall => "__regcall",
            | Self::Ptr32 => "__ptr32",
            | Self::Ptr64 => "__ptr64",
            | Self::Unaligned => "__unaligned",
            | Self::W64 => "__w64",
            | Self::Sptr => "__sptr",
            | Self::Uptr => "__uptr",
            | Self::Forceinline => "__forceinline",
            | Self::Try => "__try",
            | Self::Except => "__except",
            | Self::Finally => "__finally",
            | Self::Leave => "__leave",
            | Self::MsAsm => "__asm",
            | Self::Pragma => "__pragma",
            | Self::Float32 => "_Float32",
            | Self::Float64 => "_Float64",
            | Self::InterchangeFloat128 => "_Float128",
            | Self::Float32x => "_Float32x",
            | Self::Float64x => "_Float64x",
            | Self::Float16 => "_Float16",
            | Self::BFloat16 => "__bf16",
            | Self::Fp16 => "__fp16",
        }
    }
}

impl OperatorTokenType {
    /// The punctuator as written in C source (never a digraph).
    pub(crate) fn spelling(self) -> &'static str {
        match self {
            | Self::Plus => "+",
            | Self::Minus => "-",
            | Self::Asterisk => "*",
            | Self::ForwardSlash => "/",
            | Self::Percent => "%",
            | Self::LessThanLessThan => "<<",
            | Self::GreaterThanGreaterThan => ">>",
            | Self::LessThan => "<",
            | Self::LessThanEquals => "<=",
            | Self::GreaterThan => ">",
            | Self::GreaterThanEquals => ">=",
            | Self::EqualsEquals => "==",
            | Self::ExclamationMarkEquals => "!=",
            | Self::Ampersand => "&",
            | Self::Caret => "^",
            | Self::Pipe => "|",
            | Self::AmpersandAmpersand => "&&",
            | Self::PipePipe => "||",
            | Self::QuestionMark => "?",
            | Self::Colon => ":",
            | Self::Semicolon => ";",
            | Self::OpeningParenthesis => "(",
            | Self::ClosingParenthesis => ")",
            | Self::OpeningSquareBracket => "[",
            | Self::ClosingSquareBracket => "]",
            | Self::OpeningCurlyBrace => "{",
            | Self::ClosingCurlyBrace => "}",
            | Self::Period => ".",
            | Self::Arrow => "->",
            | Self::PlusPlus => "++",
            | Self::MinusMinus => "--",
            | Self::Comma => ",",
            | Self::Tilde => "~",
            | Self::ExclamationMark => "!",
            | Self::Equals => "=",
            | Self::PlusEquals => "+=",
            | Self::MinusEquals => "-=",
            | Self::AsteriskEquals => "*=",
            | Self::ForwardSlashEquals => "/=",
            | Self::PercentEquals => "%=",
            | Self::LessThanLessThanEquals => "<<=",
            | Self::GreaterThanGreaterThanEquals => ">>=",
            | Self::AmpersandEquals => "&=",
            | Self::CaretEquals => "^=",
            | Self::PipeEquals => "|=",
            | Self::Ellipsis => "...",
        }
    }
}

impl TokenType {
    /// Describes a found token for a message, such as "keyword `int`",
    /// "`;`", or "identifier `count`". `spelling` is the token's source text
    /// when known.
    pub(crate) fn found(self, spelling: Option<&str>) -> impl Display {
        std::fmt::from_fn(move |f| {
            let kind = match self {
                | Self::Keyword(keyword) =>
                    return write!(
                        f,
                        "keyword `{}`",
                        spelling
                            .filter(|text| !text.is_empty())
                            .unwrap_or_else(|| keyword.spelling())
                    ),
                | Self::Operator(operator) => return write!(f, "`{}`", operator.spelling()),
                | Self::Identifier => "identifier",
                | Self::Integer(_) => "integer constant",
                | Self::Float(_) => "floating constant",
                | Self::Character(_) => "character constant",
                | Self::String(_) => "string literal",
            };
            match spelling.filter(|spelling| !spelling.is_empty()) {
                | Some(spelling) => write!(f, "{kind} {}", quote_spelling(spelling)),
                | None => f.write_str(kind),
            }
        })
    }
}

impl SignedIntegerLiteralType {
    pub(super) fn spelling(self) -> &'static str {
        match self {
            | Self::Int => "int",
            | Self::Long => "long",
        }
    }
}

impl UnsignedIntegerLiteralType {
    pub(super) fn spelling(self) -> &'static str {
        match self {
            | Self::UnsignedInt => "unsigned int",
            | Self::UnsignedLong => "unsigned long",
            | Self::UnsignedLongLong => "unsigned long long",
        }
    }
}

// Syntax and diagnostic structures compare complete tokens; parser dispatch
// compares the scalar kind directly instead of invoking this full comparison.
impl PartialEq for Token {
    fn eq(&self, other: &Self) -> bool {
        let same_kind = match (self.kind, other.kind) {
            | (TokenType::Integer(left), TokenType::Integer(right)) => left == right,
            | (TokenType::Float(left), TokenType::Float(right)) => left == right,
            | (TokenType::Identifier, TokenType::Identifier) => true,
            | (TokenType::Keyword(left), TokenType::Keyword(right)) => left == right,
            | (TokenType::Operator(left), TokenType::Operator(right)) => left == right,
            | (TokenType::String(left), TokenType::String(right)) => left == right,
            | (TokenType::Character(left), TokenType::Character(right)) => left == right,
            | _ => false,
        };
        same_kind && self.source_vectors == other.source_vectors && self.contents == other.contents
    }
}

impl GetPosition for Token {
    #[inline(always)]
    fn position(&self, context: &Context<'_>) -> SourcePosition {
        self.source_vectors.position(context)
    }
}

impl GetSourceVectors for Token {
    #[inline(always)]
    fn source_vectors(&self, _context: &mut Context<'_>) -> SourceVectors {
        self.source_vectors
    }
}

impl From<IntegerTokenType> for i128 {
    fn from(v: IntegerTokenType) -> Self {
        match v {
            | IntegerTokenType::UnsignedLong(v)
            | IntegerTokenType::UnsignedLongLong(v)
            | IntegerTokenType::BitInt(v, _, _)
            | IntegerTokenType::Imaginary(v, _) => i128::from(v.get()),
            | IntegerTokenType::Long(v) | IntegerTokenType::LongLong(v) => i128::from(v.get()),
            | IntegerTokenType::UnsignedInt(v) => i128::from(v),
            | IntegerTokenType::Int(v) => i128::from(v),
            // Above every 64-bit value, which is all a reader of the token
            // alone may need; the exact value is the spelling's.
            | IntegerTokenType::WideBitInt(..) => i128::MAX,
        }
    }
}

impl Display for FloatTokenType {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            | Self::Float(v) | Self::Float32(v) => write!(f, "{v}"),
            | Self::ImaginaryFloat(v) | Self::ImaginaryFloat32(v) => write!(f, "{v}i"),
            | Self::Double(v) | Self::Float64(v) | Self::Float32x(v) => write!(f, "{v}"),
            | Self::ImaginaryDouble(v) | Self::ImaginaryFloat64(v) | Self::ImaginaryFloat32x(v) =>
                write!(f, "{v}i"),
            | Self::LongDouble(v) | Self::Float64x(v) => write!(f, "{v}"),
            | Self::ImaginaryLongDouble(v) | Self::ImaginaryFloat64x(v) => write!(f, "{v}i"),
            | Self::ImaginaryFloat16(v) => write!(
                f,
                "{}i",
                crate::half_precision::HalfFormat::Binary16.widen(v.bits)
            ),
            | Self::Float128(v) | Self::LongDouble128(v) => write!(f, "{v}"),
            | Self::ImaginaryFloat128(v) | Self::ImaginaryLongDouble128(v) => write!(f, "{v}i"),
            | Self::Float16(v) => write!(
                f,
                "{}",
                crate::half_precision::HalfFormat::Binary16.widen(v.bits)
            ),
            | Self::BFloat16(v) => write!(
                f,
                "{}",
                crate::half_precision::HalfFormat::BFloat16.widen(v.bits)
            ),
            | Self::Decimal32(_) | Self::Decimal64(_) | Self::Decimal128(_) =>
                match self.decimal_value() {
                    | Some(value) => write!(f, "{value}"),
                    | None => Ok(()),
                },
        }
    }
}

/// The stored value before target-wide signedness is applied: a one-byte
/// narrow constant is never negative here.
/// [`CharacterTokenType::target_value`] applies whether plain `char` is
/// signed (§6.2.5 paragraph 15, p. 35; PDF p. 47).
impl From<CharacterTokenType> for i64 {
    fn from(v: CharacterTokenType) -> Self {
        match v {
            | CharacterTokenType::Char(c) => i64::from(u32::from(c)),
            | CharacterTokenType::WideChar(c) | CharacterTokenType::EncodedChar(c, _) =>
                i64::from(c),
            | CharacterTokenType::MultiChar(value) => i64::from(value),
        }
    }
}
