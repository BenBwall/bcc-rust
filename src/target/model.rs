//! Scalar types and target layouts describe C representations independently
//! of the host Rust data model.

use crate::half_precision::HalfFormat;

/// Scalar layout and implementation-defined ABI choices. The System V base
/// is shared by the Linux targets. C99: representations §6.2.5, pp. 33-37; PDF
/// pp. 45-49.
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each is an independent layout choice of the target or the command line."
)]
pub(crate) struct TargetLayout {
    pub(crate) fixed_enum_type:    Option<Scalar>,
    pub(crate) va_list_is_pointer: bool,
    pub(crate) ms_bitfields:       bool,
    pub(crate) intmax_t:           Scalar,
    pub(crate) uintmax_t:          Scalar,
    pub(crate) char_bit:           u32,
    pub(crate) mb_len_max:         u32,
    pub(crate) wint_t:             Scalar,
    pub(crate) va_list:            Layout,
    pub(crate) scalars:            [Option<Layout>; 27],
    pub(crate) pointer:            Layout,
    pub(crate) char_signed:        bool,
    pub(crate) size_t:             Scalar,
    pub(crate) ptrdiff_t:          Scalar,
    pub(crate) wchar_t:            Scalar,
    /// Whether `long double` is IEEE binary128 rather than what its layout
    /// implies; see [`TargetLayout::long_double_is_binary128`].
    pub(crate) long_double_format: LongDoubleFormat,
    /// What lowering records about a structure or union for the calling
    /// convention.
    pub(crate) record_passing:     RecordPassing,
    /// `-fshort-enums`: every enumeration without a fixed underlying type
    /// takes the smallest integer type its range fits, as GNU `packed`
    /// makes one enumeration do.
    pub(crate) short_enums:        bool,
}

impl TargetLayout {
    /// C99: §6.2.5p2-9, pp. 33-34; PDF pp. 45-46.
    pub(crate) fn integer(self, scalar: Scalar) -> Option<(u32, bool)> {
        if !scalar.integer() {
            return None;
        }
        let signed = match scalar {
            | Scalar::Char => self.char_signed,
            | Scalar::Bool
            | Scalar::UnsignedChar
            | Scalar::UnsignedShort
            | Scalar::UnsignedInt
            | Scalar::UnsignedLong
            | Scalar::UnsignedLongLong
            | Scalar::UnsignedInt128 => false,
            | _ => true,
        };
        Some((
            u32::try_from(self.scalar(scalar)?.size * u64::from(self.char_bit)).ok()?,
            signed,
        ))
    }

    /// A complex integer type is laid out as an array of two of its real
    /// type. GNU extension: GCC manual, "Complex Numbers".
    pub(crate) fn scalar(self, scalar: Scalar) -> Option<Layout> {
        if scalar.complex_integer() {
            return self.scalar(scalar.real_type()).map(|real| Layout {
                size:  2 * real.size,
                align: real.align,
            });
        }
        self.scalars[scalar.representation() as usize]
    }

    /// C99: implementation-defined wide encoding §6.4.5p5, pp. 62-63;
    /// PDF pp. 74-75. The Windows targets use UTF-16 code units.
    pub(crate) fn wide_utf16(self) -> bool {
        self.wchar_t == Scalar::UnsignedShort
    }

    /// C99: implementation-defined floating representations §6.2.5p10,
    /// p. 34; PDF p. 46. MSVC uses binary64 for both distinct types.
    pub(crate) fn long_double_is_double(self) -> bool {
        self.scalar(Scalar::LongDouble) == self.scalar(Scalar::Double)
    }

    /// C99: implementation-defined floating representations §6.2.5p10,
    /// p. 34; PDF p. 46. The WebAssembly targets use IEEE binary128 for
    /// `long double`, as Clang does there.
    pub(crate) fn long_double_is_binary128(self) -> bool {
        self.long_double_format == LongDoubleFormat::Binary128
    }

    /// The class of `long double`'s set of values in
    /// [`Scalar::floating_rank`]: 2 for binary64, 3 for the x87 format and 4
    /// for binary128.
    /// C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57.
    pub(crate) fn long_double_class(self) -> u8 {
        if self.long_double_is_double() {
            2
        } else if self.long_double_is_binary128() {
            4
        } else {
            3
        }
    }

    /// Whether `long double` is the x87 80-bit extended format: neither
    /// binary64 (MSVC) nor binary128 (WebAssembly).
    /// C99: §6.2.5p10, p. 34; PDF p. 46.
    pub(crate) fn long_double_is_x87(self) -> bool {
        !self.long_double_is_double() && !self.long_double_is_binary128()
    }
}

impl TargetLayout {
    /// The WebAssembly `wasm32` data model, as Clang's
    /// `WebAssembly32TargetInfo` defines it: ILP32 with 64-bit `long long`,
    /// binary128 `long double` and `__int128` aligned to 16 bytes, a
    /// `char *` `va_list`, signed `char`, and `int` for `wchar_t` and
    /// `wint_t`.
    /// C99: representations §6.2.5, pp. 33-37; PDF pp. 45-49.
    pub(crate) const ILP32_WASM: Self = {
        let mut layout = Self::LP64;
        layout.va_list = Layout { size: 4, align: 4 };
        layout.va_list_is_pointer = true;
        layout.pointer = Layout { size: 4, align: 4 };
        layout.intmax_t = Scalar::LongLong;
        layout.uintmax_t = Scalar::UnsignedLongLong;
        layout.wint_t = Scalar::Int;
        layout.scalars[Scalar::Long as usize] = Some(Layout { size: 4, align: 4 });
        layout.scalars[Scalar::UnsignedLong as usize] = Some(Layout { size: 4, align: 4 });
        layout.long_double_format = LongDoubleFormat::Binary128;
        layout.record_passing = RecordPassing::SingleElement;
        layout
    };
    pub(crate) const LP64: Self = Self {
        fixed_enum_type:    None,
        va_list_is_pointer: false,
        ms_bitfields:       false,
        intmax_t:           Scalar::Long,
        uintmax_t:          Scalar::UnsignedLong,
        char_bit:           8,
        mb_len_max:         4,
        wint_t:             Scalar::UnsignedInt,
        va_list:            Layout {
            size:  24,
            align: 8,
        },
        scalars:            [
            None,
            Some(Layout { size: 1, align: 1 }),
            Some(Layout { size: 1, align: 1 }),
            Some(Layout { size: 1, align: 1 }),
            Some(Layout { size: 1, align: 1 }),
            Some(Layout { size: 2, align: 2 }),
            Some(Layout { size: 2, align: 2 }),
            Some(Layout { size: 4, align: 4 }),
            Some(Layout { size: 4, align: 4 }),
            Some(Layout { size: 8, align: 8 }),
            Some(Layout { size: 8, align: 8 }),
            Some(Layout { size: 8, align: 8 }),
            Some(Layout { size: 8, align: 8 }),
            Some(Layout {
                size:  16,
                align: 16,
            }),
            Some(Layout {
                size:  16,
                align: 16,
            }),
            Some(Layout { size: 4, align: 4 }),
            Some(Layout { size: 8, align: 8 }),
            Some(Layout {
                size:  16,
                align: 16,
            }),
            Some(Layout { size: 8, align: 4 }),
            Some(Layout {
                size:  16,
                align: 8,
            }),
            Some(Layout {
                size:  32,
                align: 16,
            }),
            Some(Layout {
                size:  16,
                align: 16,
            }),
            Some(Layout {
                size:  32,
                align: 16,
            }),
            Some(Layout { size: 2, align: 2 }),
            Some(Layout { size: 2, align: 2 }),
            Some(Layout { size: 4, align: 2 }),
            Some(Layout { size: 2, align: 2 }),
        ],
        pointer:            Layout { size: 8, align: 8 },
        char_signed:        true,
        size_t:             Scalar::UnsignedLong,
        ptrdiff_t:          Scalar::Long,
        wchar_t:            Scalar::Int,
        long_double_format: LongDoubleFormat::Layout,
        record_passing:     RecordPassing::Classified,
        short_enums:        false,
    };
}

/// How `long double` is represented. C99 leaves it to the implementation
/// (§6.2.5 paragraph 10, p. 34; PDF p. 46).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LongDoubleFormat {
    /// As its layout implies: binary64 when it is `double`'s (MSVC), else
    /// the x87 80-bit format in 16 bytes.
    Layout,
    /// IEEE binary128 (WebAssembly).
    Binary128,
}

/// What a calling convention needs to know about a structure or union
/// besides its size, alignment and flattened scalars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordPassing {
    /// The scalars suffice (System V and Microsoft x64 classification).
    Classified,
    /// Also whether it is a single-element record, which the WebAssembly C
    /// ABI passes as its element (`AggregateFlags::SINGLE_ELEMENT`).
    SingleElement,
}

/// Distinct fundamental types, even when representation is identical.
/// C99: §6.2.5, pp. 33-37; PDF pp. 45-49.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Scalar {
    Void,
    Bool,
    Char,
    SignedChar,
    UnsignedChar,
    Short,
    UnsignedShort,
    Int,
    UnsignedInt,
    Long,
    UnsignedLong,
    LongLong,
    UnsignedLongLong,
    /// GNU integer extension; rank exceeds long long.
    /// C99: §6.3.1.1p1, p. 42; PDF p. 54.
    Int128,
    UnsignedInt128,
    Float,
    Double,
    LongDouble,
    ComplexFloat,
    ComplexDouble,
    ComplexLongDouble,
    /// GCC Additional Floating Types: IEEE binary128, also spelled
    /// `_Float128`.
    Float128,
    ComplexFloat128,
    /// The interchange type `_Float16`, IEEE binary16. GCC and Clang compute
    /// with it in `float` on x86-64.
    /// C23: Annex H, §H.2.2 paragraph 1, p. 553; PDF p. 566. Extension to
    /// C99 §6.2.5 paragraph 10, p. 34; PDF p. 46.
    Float16,
    /// GCC's and Clang's `__bf16`, bfloat16. Both compute with it in `float`
    /// on x86-64, as with `_Float16`, which outranks it.
    /// Extension to C99 §6.2.5 paragraph 10, p. 34; PDF p. 46.
    BFloat16,
    /// `_Complex _Float16`, computed in `float _Complex`.
    /// C23: §H.2.2 paragraph 3, p. 553; PDF p. 566.
    ComplexFloat16,
    /// Clang's `__fp16`, binary16 storage: a value promotes to `float`
    /// before any operation, as an integer promotes to `int`.
    /// Extension to C99 §6.2.5 paragraph 10, p. 34; PDF p. 46.
    Fp16,
    /// The interchange types `_Float32` and `_Float64` and the extended types
    /// `_Float32x` and `_Float64x`, with their complex types. Each is a
    /// distinct type with the representation of the standard type
    /// [`Self::representation`] names.
    /// C23: Annex H, §H.2.2 paragraph 3, p. 553; PDF p. 566; §H.2.4
    /// paragraph 2, p. 554; PDF p. 567. Extension to C99 §6.2.5 paragraph
    /// 10, p. 34; PDF p. 46.
    Float32,
    Float64,
    Float32x,
    Float64x,
    ComplexFloat32,
    ComplexFloat64,
    ComplexFloat32x,
    ComplexFloat64x,
    /// GCC's and Clang's complex integer types, `_Complex` with an integer
    /// type specifier: two values of the corresponding real integer type,
    /// laid out as an array of two. GCC also accepts `_Complex __int128`,
    /// which Clang rejects and bcc does not model; neither accepts
    /// `_Complex _Bool`.
    /// GNU extension: GCC manual, "Complex Numbers".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Complex.html>
    ComplexChar,
    ComplexSignedChar,
    ComplexUnsignedChar,
    ComplexShort,
    ComplexUnsignedShort,
    ComplexInt,
    ComplexUnsignedInt,
    ComplexLong,
    ComplexUnsignedLong,
    ComplexLongLong,
    ComplexUnsignedLongLong,
}

impl Scalar {
    pub(crate) fn spelling(self) -> &'static str {
        match self {
            | Self::Void => "void",
            | Self::Bool => "_Bool",
            | Self::Char => "char",
            | Self::SignedChar => "signed char",
            | Self::UnsignedChar => "unsigned char",
            | Self::Short => "short",
            | Self::UnsignedShort => "unsigned short",
            | Self::Int => "int",
            | Self::UnsignedInt => "unsigned int",
            | Self::Long => "long",
            | Self::UnsignedLong => "unsigned long",
            | Self::LongLong => "long long",
            | Self::UnsignedLongLong => "unsigned long long",
            | Self::Int128 => "__int128",
            | Self::UnsignedInt128 => "unsigned __int128",
            | Self::Float => "float",
            | Self::Double => "double",
            | Self::LongDouble => "long double",
            | Self::ComplexFloat => "float _Complex",
            | Self::ComplexDouble => "double _Complex",
            | Self::ComplexLongDouble => "long double _Complex",
            | Self::Float128 => "__float128",
            | Self::ComplexFloat128 => "__float128 _Complex",
            | Self::Float16 => "_Float16",
            | Self::BFloat16 => "__bf16",
            | Self::ComplexFloat16 => "_Float16 _Complex",
            | Self::Fp16 => "__fp16",
            | Self::Float32 => "_Float32",
            | Self::Float64 => "_Float64",
            | Self::Float32x => "_Float32x",
            | Self::Float64x => "_Float64x",
            | Self::ComplexFloat32 => "_Float32 _Complex",
            | Self::ComplexFloat64 => "_Float64 _Complex",
            | Self::ComplexFloat32x => "_Float32x _Complex",
            | Self::ComplexFloat64x => "_Float64x _Complex",
            | Self::ComplexChar => "_Complex char",
            | Self::ComplexSignedChar => "_Complex signed char",
            | Self::ComplexUnsignedChar => "_Complex unsigned char",
            | Self::ComplexShort => "_Complex short",
            | Self::ComplexUnsignedShort => "_Complex unsigned short",
            | Self::ComplexInt => "_Complex int",
            | Self::ComplexUnsignedInt => "_Complex unsigned int",
            | Self::ComplexLong => "_Complex long",
            | Self::ComplexUnsignedLong => "_Complex unsigned long",
            | Self::ComplexLongLong => "_Complex long long",
            | Self::ComplexUnsignedLongLong => "_Complex unsigned long long",
        }
    }

    /// The standard or binary128 type whose representation this type
    /// shares: binary32 for `_Float32`, binary64 for `_Float64` and
    /// `_Float32x`, and `long double` for `_Float64x`, which needs a format
    /// wider than binary64 (the x87 format on the GNU targets). Every other
    /// type is its own representation. Layout, constant folding and
    /// lowering read the representation; type identity, compatibility and
    /// the usual arithmetic conversions read the type itself.
    /// C23: §H.2.2 paragraph 3, p. 553; PDF p. 566; §H.2.4 paragraphs 2
    /// and 4, p. 554; PDF p. 567.
    pub(crate) const fn representation(self) -> Self {
        match self {
            | Self::Float32 => Self::Float,
            | Self::Float64 | Self::Float32x => Self::Double,
            | Self::Float64x => Self::LongDouble,
            | Self::ComplexFloat32 => Self::ComplexFloat,
            | Self::ComplexFloat64 | Self::ComplexFloat32x => Self::ComplexDouble,
            | Self::ComplexFloat64x => Self::ComplexLongDouble,
            | _ => self,
        }
    }

    /// Whether this is a complex type: a complex floating type, or GCC's and
    /// Clang's complex integer types.
    /// C99: §6.2.5 paragraph 11, p. 34; PDF p. 46.
    pub(crate) const fn complex(self) -> bool {
        self.complex_floating() || self.complex_integer()
    }

    /// Whether this is one of the complex integer types.
    /// GNU extension: GCC manual, "Complex Numbers".
    pub(crate) const fn complex_integer(self) -> bool {
        matches!(
            self,
            Self::ComplexChar
                | Self::ComplexSignedChar
                | Self::ComplexUnsignedChar
                | Self::ComplexShort
                | Self::ComplexUnsignedShort
                | Self::ComplexInt
                | Self::ComplexUnsignedInt
                | Self::ComplexLong
                | Self::ComplexUnsignedLong
                | Self::ComplexLongLong
                | Self::ComplexUnsignedLongLong
        )
    }

    /// Whether this is a complex floating type.
    /// C99: §6.2.5 paragraph 11, p. 34; PDF p. 46.
    pub(crate) const fn complex_floating(self) -> bool {
        matches!(
            self,
            Self::ComplexFloat
                | Self::ComplexDouble
                | Self::ComplexLongDouble
                | Self::ComplexFloat128
                | Self::ComplexFloat16
                | Self::ComplexFloat32
                | Self::ComplexFloat64
                | Self::ComplexFloat32x
                | Self::ComplexFloat64x
        )
    }

    /// The corresponding real type of a complex type; any other type is its
    /// own.
    /// C99: §6.2.5 paragraph 11, p. 34; PDF p. 46.
    pub(crate) const fn real_type(self) -> Self {
        match self {
            | Self::ComplexFloat => Self::Float,
            | Self::ComplexDouble => Self::Double,
            | Self::ComplexLongDouble => Self::LongDouble,
            | Self::ComplexFloat128 => Self::Float128,
            | Self::ComplexFloat16 => Self::Float16,
            | Self::ComplexFloat32 => Self::Float32,
            | Self::ComplexFloat64 => Self::Float64,
            | Self::ComplexFloat32x => Self::Float32x,
            | Self::ComplexFloat64x => Self::Float64x,
            | Self::ComplexChar => Self::Char,
            | Self::ComplexSignedChar => Self::SignedChar,
            | Self::ComplexUnsignedChar => Self::UnsignedChar,
            | Self::ComplexShort => Self::Short,
            | Self::ComplexUnsignedShort => Self::UnsignedShort,
            | Self::ComplexInt => Self::Int,
            | Self::ComplexUnsignedInt => Self::UnsignedInt,
            | Self::ComplexLong => Self::Long,
            | Self::ComplexUnsignedLong => Self::UnsignedLong,
            | Self::ComplexLongLong => Self::LongLong,
            | Self::ComplexUnsignedLongLong => Self::UnsignedLongLong,
            | _ => self,
        }
    }

    /// The complex type whose corresponding real type is this real floating
    /// or integer type (`_Bool` and `__int128` have none); any other type is
    /// its own.
    /// C99: §6.2.5 paragraph 11, p. 34; PDF p. 46.
    pub(crate) const fn complex_type(self) -> Self {
        match self {
            | Self::Float => Self::ComplexFloat,
            | Self::Double => Self::ComplexDouble,
            | Self::LongDouble => Self::ComplexLongDouble,
            | Self::Float128 => Self::ComplexFloat128,
            | Self::Float16 => Self::ComplexFloat16,
            | Self::Float32 => Self::ComplexFloat32,
            | Self::Float64 => Self::ComplexFloat64,
            | Self::Float32x => Self::ComplexFloat32x,
            | Self::Float64x => Self::ComplexFloat64x,
            | Self::Char => Self::ComplexChar,
            | Self::SignedChar => Self::ComplexSignedChar,
            | Self::UnsignedChar => Self::ComplexUnsignedChar,
            | Self::Short => Self::ComplexShort,
            | Self::UnsignedShort => Self::ComplexUnsignedShort,
            | Self::Int => Self::ComplexInt,
            | Self::UnsignedInt => Self::ComplexUnsignedInt,
            | Self::Long => Self::ComplexLong,
            | Self::UnsignedLong => Self::ComplexUnsignedLong,
            | Self::LongLong => Self::ComplexLongLong,
            | Self::UnsignedLongLong => Self::ComplexUnsignedLongLong,
            | _ => self,
        }
    }

    /// The 16-bit format of `_Float16`, `__bf16` and `__fp16`.
    pub(crate) const fn half_format(self) -> Option<HalfFormat> {
        match self {
            | Self::Float16 | Self::Fp16 => Some(HalfFormat::Binary16),
            | Self::BFloat16 => Some(HalfFormat::BFloat16),
            | _ => None,
        }
    }

    /// Whether this is a real or complex floating type.
    /// C99: §6.2.5 paragraphs 10-11, p. 34; PDF p. 46.
    pub(crate) const fn floating(self) -> bool {
        self.floating_rank(3) != 0
    }

    /// Orders the floating types for the usual arithmetic conversions; 0 for
    /// every other type. The set of values comes first: the 16-bit formats,
    /// binary32, binary64, the x87 format, then binary128, each class holding
    /// the types with that representation, so `long double` joins the class
    /// `long_double_class` names: binary64 (2) on the MSVC target, x87 (3) on
    /// the other x86-64 targets, binary128 (4) on WebAssembly. Within a class
    /// of equal sets of values an interchange type is chosen, then
    /// `long double`, then `double` or `float`, then an extended type.
    /// C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57. C23: §H.4.3
    /// paragraph 1, pp. 558-559; PDF pp. 571-572.
    pub(crate) const fn floating_rank(self, long_double_class: u8) -> u8 {
        let (class, preference) = match self.real_type() {
            // GCC and Clang convert `__bf16` to `_Float16`; an `__fp16`
            // operand has already promoted to `float`.
            | Self::Float16 => (0, 3),
            | Self::Fp16 => (0, 2),
            | Self::BFloat16 => (0, 1),
            | Self::Float => (1, 1),
            | Self::Float32 => (1, 3),
            | Self::Double => (2, 1),
            | Self::Float64 => (2, 3),
            | Self::Float32x => (2, 0),
            | Self::LongDouble => (long_double_class, 2),
            | Self::Float64x => (3, 0),
            | Self::Float128 => (4, 3),
            | _ => return 0,
        };
        class * 4 + preference
    }

    /// C99: §6.2.5p17, p. 35; PDF p. 47.
    pub(crate) fn integer(self) -> bool {
        matches!(
            self,
            Self::Bool
                | Self::Char
                | Self::SignedChar
                | Self::UnsignedChar
                | Self::Short
                | Self::UnsignedShort
                | Self::Int
                | Self::UnsignedInt
                | Self::Long
                | Self::UnsignedLong
                | Self::LongLong
                | Self::UnsignedLongLong
                | Self::Int128
                | Self::UnsignedInt128
        )
    }
}

/// Size and alignment in target bytes, independent of the host Rust ABI.
/// C99: §6.5.3.4, pp. 80-81; PDF pp. 92-93.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) size:  u64,
    pub(crate) align: u64,
}
