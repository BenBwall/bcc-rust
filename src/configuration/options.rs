//! Constructs configurations, applies independent options, and recomputes
//! accepted and native feature sets after language choices change.

use super::{
    CStandard,
    CompilerConfiguration,
    ErrorStop,
    ExtensionPolicy,
    Feature,
    FeatureOrigin,
    INLINE_LIBRARY,
    INLINE_NONE,
    MsvcFeature,
    features::MSVC_COMPATIBILITY,
};

impl CompilerConfiguration {
    const fn derive_features(mut self) -> Self {
        self.accepted = 0;
        self.native = 0;
        let mut index = 0;
        while index < Feature::ALL.len() {
            let feature = Feature::ALL[index];
            let native = match feature {
                | Feature::Trigraphs => (self.standard as u8) <= CStandard::C17 as u8,
                | _ => self.origin_is_native(feature.origin()),
            };
            if native {
                self.native |= feature.bit();
            }
            let accepted = match feature {
                | Feature::VoidExpressionReturn
                | Feature::CaseRanges
                | Feature::BinaryConstants
                | Feature::VaOpt
                | Feature::HasInclude
                | Feature::HasCAttribute => native || self.gnu || self.compiler_extensions,
                | Feature::LineComments | Feature::Embed | Feature::HasEmbed =>
                    native
                        || self.gnu
                        || (self.compiler_extensions
                            && matches!(
                                self.identity,
                                super::CompilerIdentity::Clang | super::CompilerIdentity::ClangCl
                            )),
                | Feature::OldStyleFunctionDeclarators
                | Feature::Digraphs
                | Feature::Utf8CharacterConstants
                | Feature::DigitSeparators
                | Feature::OctalPrefix
                | Feature::DelimitedEscapes
                | Feature::Restrict
                | Feature::C23Keywords
                | Feature::MsDeclspec
                | Feature::MsIntTypes
                | Feature::MsCallingConventions
                | Feature::MsTypeQualifiers
                | Feature::MsInline
                | Feature::MsSeh
                | Feature::MsAsm
                | Feature::MsPragma
                | Feature::MsAnonymousStructs
                | Feature::MsVaArgs => native,
                | Feature::Elifdef =>
                    native
                        || self.gnu
                        || (self.compiler_extensions
                            && matches!(
                                self.identity,
                                super::CompilerIdentity::Clang | super::CompilerIdentity::ClangCl
                            )),
                // GCC and Clang read `#warning` in every mode, which C99
                // leaves a non-directive (§6.10p1).
                | Feature::WarningDirective =>
                    native
                        || self.gnu
                        || (self.compiler_extensions
                            && matches!(
                                self.identity,
                                super::CompilerIdentity::Gcc
                                    | super::CompilerIdentity::Clang
                                    | super::CompilerIdentity::ClangCl
                            )),
                | Feature::Inline => native || self.gnu,
                | Feature::Trigraphs => match self.trigraphs {
                    | Some(enabled) => enabled,
                    | None => !self.gnu && (self.standard as u8) <= CStandard::C17 as u8,
                },
                | Feature::DollarIdentifiers => self.dollar_identifiers,
                | Feature::InterchangeFloatTypes => self.interchange_float_types(),
                | Feature::Float16 | Feature::BFloat16 => self.half_precision_types(),
                | Feature::Fp16 => self.storage_half_type(),
                | Feature::GccOnlyBuiltins => matches!(self.identity, super::CompilerIdentity::Gcc),
                // GCC's GNU modes from gnu99 on take C11's `u`, `U` and
                // `u8` string prefixes too (its `uliterals` language
                // flag); Clang's take them from C11 only.
                | Feature::UnicodeLiteralPrefixes =>
                    native
                        || (self.gnu
                            && (self.standard as u8) >= CStandard::C99 as u8
                            && matches!(self.identity, super::CompilerIdentity::Gcc)),
                | _ => true,
            };
            if accepted {
                self.accepted |= feature.bit();
            }
            index += 1;
        }
        // GNU89 includes the C95 digraph extension.
        if self.gnu {
            self.accepted |= Feature::Digraphs.bit();
        }
        self
    }

    pub(crate) const fn origin_is_native(self, origin: FeatureOrigin) -> bool {
        match origin {
            | FeatureOrigin::Standard(standard) => self.standard as u8 >= standard as u8,
            | FeatureOrigin::Removed { since, removed } =>
                self.standard as u8 >= since as u8 && (self.standard as u8) < removed as u8,
            | FeatureOrigin::Gnu => self.gnu,
            | FeatureOrigin::Msvc(feature) => self.msvc_feature(feature),
        }
    }

    pub(crate) const fn with_msvc_feature(mut self, feature: MsvcFeature, enabled: bool) -> Self {
        let bit = 1 << feature as u8;
        if enabled {
            self.msvc |= bit;
        } else {
            self.msvc &= !bit;
        }
        self.derive_features()
    }

    /// Enables or disables every MSVC group, as `-fms-extensions` and
    /// `-fno-ms-extensions` do; the umbrella also decides
    /// [`Self::msvc_compatibility`].
    pub(crate) const fn with_msvc_extensions(mut self, enabled: bool) -> Self {
        self.msvc = if enabled {
            ((1 << MsvcFeature::ALL.len()) - 1) | MSVC_COMPATIBILITY
        } else {
            0
        };
        self.derive_features()
    }

    pub(crate) const fn with_target(mut self, target: crate::target::Target) -> Self {
        self.target = target;
        self
    }

    /// Selects the relocation and thread-local storage models, which
    /// `__PIC__` and `__PIE__` and the back ends follow.
    pub(crate) const fn with_code_options(mut self, options: crate::target::CodeOptions) -> Self {
        self.code_options = options;
        self
    }

    pub(crate) const fn code_options(self) -> crate::target::CodeOptions {
        self.code_options
    }

    pub(crate) const fn with_gnu_extensions(mut self, enabled: bool) -> Self {
        self.gnu = enabled;
        self.derive_features()
    }

    /// Sets the extension policy outright; the command line goes through
    /// [`Self::with_pedantic`] and its siblings instead.
    #[cfg(test)]
    pub(crate) const fn with_extension_policy(mut self, policy: ExtensionPolicy) -> Self {
        self.extension_policy = policy;
        self
    }

    /// Records `-pedantic-errors`, which also denies extensions.
    pub(crate) const fn with_pedantic_errors(mut self) -> Self {
        self.pedantic_errors = true;
        self.with_pedantic_as_error(true)
    }

    /// `-pedantic` or `-Wpedantic` (true), or `-Wno-pedantic` (false):
    /// whether pedantic diagnostics are reported. Enabling them keeps
    /// whether they are errors, as GCC and Clang do after
    /// `-pedantic-errors -Wpedantic`.
    pub(crate) const fn with_pedantic(mut self, enabled: bool) -> Self {
        self.pedantic_disabled = !enabled;
        self.extension_policy = if !enabled {
            ExtensionPolicy::Allow
        } else if self.pedantic_as_error {
            ExtensionPolicy::Deny
        } else {
            ExtensionPolicy::Warn
        };
        self
    }

    /// `-pedantic-errors` (true), or `-Wno-error=pedantic` (false), which
    /// keeps pedantic diagnostics warnings, including a `-Werror=pedantic`
    /// one.
    pub(crate) const fn with_pedantic_as_error(mut self, error: bool) -> Self {
        self.pedantic_as_error = error;
        if error {
            self.extension_policy = ExtensionPolicy::Deny;
        } else {
            if matches!(self.extension_policy, ExtensionPolicy::Deny) {
                self.extension_policy = ExtensionPolicy::Warn;
            }
            if matches!(self.werror_pedantic, Some(true)) {
                self.werror_pedantic = Some(false);
            }
        }
        self
    }

    /// `-Werror=pedantic`: enables GCC's `-Wpedantic` diagnostics as errors,
    /// which `-w` still silences, unlike `-pedantic-errors`.
    pub(crate) const fn with_werror_pedantic(mut self) -> Self {
        self.werror_pedantic = Some(true);
        self.pedantic_disabled = false;
        self
    }

    /// What `-Werror=pedantic` asks of a `-Wpedantic` diagnostic: an error
    /// (`Some(true)`), a warning (`Some(false)`), or nothing, also while a
    /// later `-Wno-pedantic` stops the diagnostics.
    pub(crate) const fn werror_pedantic(self) -> Option<bool> {
        if self.pedantic_disabled {
            None
        } else {
            self.werror_pedantic
        }
    }

    /// Whether the command line sets GCC's `pedantic` flag, the variable of
    /// its `-Wpedantic`: the last of `-pedantic`, `-Wpedantic`,
    /// `-pedantic-errors` and `-Werror=pedantic`, which set it, and
    /// `-Wno-pedantic`, which clears it. GCC's front end asks the flag
    /// itself where it decides what a construct means: `digest_init` in
    /// `c-typeck.cc` takes a comma that heads a static initializer only
    /// while it is set, and `complete_array_type` in `c-common.cc` refuses
    /// `int a[] = {};` only then.
    pub(crate) const fn gcc_pedantic_flag(self) -> bool {
        !matches!(self.extension_policy, ExtensionPolicy::Allow) || self.werror_pedantic().is_some()
    }

    /// Whether the command line classified GCC's `-Wpedantic` reports as
    /// errors, by `-pedantic-errors` or `-Werror=pedantic` with no
    /// `-Wno-error=pedantic` after it. A later `-Wno-pedantic` clears the
    /// flag and leaves the class, which holds again once a pragma has set
    /// the flag (`control_warning_option` in GCC 14's `opts-common.cc`).
    pub(crate) const fn gcc_pedantic_error_class(self) -> bool {
        self.pedantic_as_error || matches!(self.werror_pedantic, Some(true))
    }

    /// Whether `-pedantic-errors` appeared on the command line.
    pub(crate) const fn pedantic_errors(self) -> bool {
        self.pedantic_errors
    }

    pub(crate) const fn with_optimization(mut self, optimization: (bool, bool)) -> Self {
        self.optimization = optimization.0 as u8 | (optimization.1 as u8) << 1;
        self
    }

    pub(crate) const fn optimization(self) -> (bool, bool) {
        (self.optimization & 1 != 0, self.optimization & 2 != 0)
    }

    /// `-fno-inline` (true) or `-finline`: the last one decides.
    pub(crate) const fn with_no_inline(mut self, no_inline: bool) -> Self {
        self.inlining = if no_inline {
            self.inlining | INLINE_NONE
        } else {
            self.inlining & !INLINE_NONE
        };
        self
    }

    /// Whether `-fno-inline` asks that no function be inlined, as an
    /// unoptimized compilation does too. bcc's inliners do not read it
    /// yet; it decides `__NO_INLINE__`.
    pub(crate) const fn no_inline(self) -> bool {
        self.inlining & INLINE_NONE != 0
    }

    /// Marks the unit as a C library a program links with, as the
    /// WebAssembly back end's bundled runtime is: a program may define any
    /// of its external functions itself, and the library's own calls must
    /// reach that definition, as they do when each function of a C library
    /// archive is a member of its own (wasi-libc, musl). So the optimizer
    /// expands no call to an external function of the unit, which the
    /// linker may replace ([`crate::pipeline`]).
    pub(crate) const fn with_interposable_library(mut self, library: bool) -> Self {
        self.inlining = if library {
            self.inlining | INLINE_LIBRARY
        } else {
            self.inlining & !INLINE_LIBRARY
        };
        self
    }

    /// Whether the unit is such a library
    /// ([`Self::with_interposable_library`]).
    pub(crate) const fn interposable_library(self) -> bool {
        self.inlining & INLINE_LIBRARY != 0
    }

    /// `-fstrict-flex-arrays=N` (`-fstrict-flex-arrays` is level 3 and
    /// `-fno-strict-flex-arrays` level 0): the last one decides.
    pub(crate) const fn with_strict_flex_arrays(mut self, level: u8) -> Self {
        self.strict_flex_arrays = level;
        self
    }

    /// Which trailing arrays of a structure count as flexible array members
    /// for `__builtin_object_size` and `__builtin_dynamic_object_size`: at
    /// level 0 (the default) every one, at 1 those declared `[]`, `[0]` or
    /// `[1]`, at 2 `[]` or `[0]`, and at 3 only C99's `[]`. A member's
    /// `strict_flex_array (N)` attribute overrides it. GNU extension: GCC
    /// manual, `-fstrict-flex-arrays` and "Common Variable Attributes";
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
    pub(crate) const fn strict_flex_arrays(self) -> u8 {
        self.strict_flex_arrays
    }

    pub(crate) const fn with_debug_info(mut self, debug_info: Option<super::DebugOptions>) -> Self {
        self.debug_info = debug_info;
        self
    }

    pub(crate) const fn with_stack_locals(self, stack_locals: bool) -> Self {
        self.with_switch(super::STACK_LOCALS, stack_locals)
    }

    /// Whether every named local object lives in memory.
    pub(crate) const fn stack_locals(self) -> bool {
        self.switches & super::STACK_LOCALS != 0
    }

    pub(crate) const fn with_denormals_flushed_in_main(self, flushes: bool) -> Self {
        self.with_switch(super::FLUSHES_DENORMALS_IN_MAIN, flushes)
    }

    /// Whether a hosted program's `main` makes the processor flush subnormal
    /// results and operands to zero (MXCSR's FTZ and DAZ) when it starts.
    pub(crate) const fn flushes_denormals_in_main(self) -> bool {
        self.switches & super::FLUSHES_DENORMALS_IN_MAIN != 0
    }

    /// GCC's `-fcf-protection=check`.
    pub(crate) const fn with_cf_check(self, check: bool) -> Self {
        self.with_switch(super::CF_CHECK, check)
    }

    /// Whether GCC's `-fcf-protection=check` was given, which adds 8 to
    /// `__CET__` and otherwise asks only link-time optimization, which bcc
    /// does not do, to check that the objects agree (GCC manual,
    /// "Instrumentation Options").
    pub(crate) const fn cf_check(self) -> bool {
        self.switches & super::CF_CHECK != 0
    }

    /// Sets or clears `switch` in the switches byte.
    const fn with_switch(mut self, switch: u8, on: bool) -> Self {
        if on {
            self.switches |= switch;
        } else {
            self.switches &= !switch;
        }
        self
    }

    /// What `-g` asks for, where the selected back end writes it.
    pub(crate) const fn debug_info(self) -> Option<super::DebugOptions> {
        self.debug_info
    }

    pub(crate) const fn with_hosted(mut self, hosted: bool) -> Self {
        self.hosted = hosted;
        self
    }

    /// GCC's and Clang's `-undef`: no target, compiler or extension macro
    /// is predefined, only the standard ones (C99 6.10.8). GCC manual,
    /// "Preprocessor Options"; Clang's `InitPreprocessor.cpp` defines only
    /// those without `UsePredefines`.
    pub(crate) const fn with_standard_macros_only(mut self) -> Self {
        self.predefined_macro_flags |= 2;
        self
    }

    /// Overrides the dialect default, like GCC's `-f[no-]gnu89-inline`.
    /// GNU extension: <https://gcc.gnu.org/onlinedocs/gcc/Inline.html>.
    pub(crate) const fn with_gnu89_inline(mut self, enabled: bool) -> Self {
        self.gnu89_inline = Some(enabled);
        self
    }

    /// GNU89 reverses external inline emission relative to C99.
    /// C99: §6.7.4p6-7, pp. 112-113; PDF pp. 124-125.
    pub(crate) const fn gnu89_inline(self) -> bool {
        match self.gnu89_inline {
            | Some(enabled) => enabled,
            | None => (self.standard as u8) < CStandard::C99 as u8,
        }
    }

    /// Makes plain `char` signed or unsigned, overriding the target, like
    /// GCC's and Clang's `-fsigned-char` and `-funsigned-char`. Plain `char`
    /// stays a type distinct from `signed char` and `unsigned char`.
    /// C99: implementation-defined, §6.2.5 paragraph 15, p. 35; PDF p. 47.
    /// GCC manual, "C Dialect Options",
    /// <https://gcc.gnu.org/onlinedocs/gcc/C-Dialect-Options.html#index-funsigned-char>.
    pub(crate) const fn with_char_signed(mut self, signed: bool) -> Self {
        self.char_signed = Some(signed);
        self
    }

    /// Makes `wchar_t` `unsigned short` (`-fshort-wchar`), whose wide
    /// literals are UTF-16 as on the Windows targets; `false`
    /// (`-fno-short-wchar`) keeps the target's own. Code built so does not
    /// match a C library whose wide functions take the target's `wchar_t`,
    /// as GCC's manual warns.
    /// C99: implementation-defined, §7.17 paragraph 2, p. 254; PDF p. 266.
    /// GCC manual, "Code Gen Options", `-fshort-wchar`.
    pub(crate) const fn with_short_wchar(mut self, enabled: bool) -> Self {
        self.short_wchar = enabled;
        self
    }

    /// Gives every enumeration without a fixed underlying type the
    /// smallest integer type its range fits (`-fshort-enums`), as GNU
    /// `packed` gives one enumeration; `false` (`-fno-short-enums`) keeps
    /// `int` or `unsigned int` where the range fits them. Code built so
    /// does not match code built without it wherever an enumeration crosses
    /// between them, as GCC's manual warns.
    /// C99: implementation-defined, §6.7.2.2 paragraph 4, p. 105; PDF p. 117.
    /// GCC manual, "Code Gen Options", `-fshort-enums`.
    pub(crate) const fn with_short_enums(mut self, enabled: bool) -> Self {
        self.short_enums = enabled;
        self
    }

    /// Whether `-fshort-wchar` makes `wchar_t` `unsigned short` on a
    /// target whose own `wchar_t` is wider, so the predefined macros that
    /// describe it change too.
    pub(crate) const fn short_wchar(self) -> bool {
        self.short_wchar
            && !matches!(
                self.target.layout().wchar_t,
                crate::target::Scalar::UnsignedShort
            )
    }

    /// The target's scalar layout, with plain `char`'s signedness as
    /// [`Self::with_char_signed`] chose it and `wchar_t` as
    /// [`Self::with_short_wchar`] did, and enumerations as
    /// [`Self::with_short_enums`] did. Semantic analysis, constant folding,
    /// wide literals and lowering read their types from this layout.
    pub(crate) const fn layout(self) -> crate::target::TargetLayout {
        let mut layout = self.target.layout();
        if let Some(signed) = self.char_signed {
            layout.char_signed = signed;
        }
        if self.short_wchar {
            layout.wchar_t = crate::target::Scalar::UnsignedShort;
        }
        layout.short_enums = self.short_enums;
        layout
    }

    /// Makes `_Float32`, `_Float64`, `_Float128`, `_Float32x` and `_Float64x`
    /// keywords naming distinct types, as GCC 7 and later do, and predefines
    /// their `__FLT32_*__`-family characteristics macros, overriding the
    /// identity's default.
    /// C23: §H.5.1 paragraph 1, p. 560; PDF p. 573.
    pub(crate) const fn with_interchange_float_types(mut self, enabled: bool) -> Self {
        self.interchange_float_types = Some(enabled);
        self.derive_features()
    }

    /// Whether the `_FloatN` keywords name distinct types: as
    /// [`Self::with_interchange_float_types`] chose, or else for a GCC
    /// identity alone, since GCC 7 and later provide them in every mode.
    /// glibc declares these names as typedefs for the Clang, MSVC and TCC
    /// identities, none of whose compilers provides them in C, so they stay
    /// identifiers there.
    pub(crate) const fn interchange_float_types(self) -> bool {
        match self.interchange_float_types {
            | Some(enabled) => enabled,
            | None => matches!(self.identity, super::CompilerIdentity::Gcc),
        }
    }

    /// Whether `_Float16` and `__bf16` are types, as GCC 12 (`__bf16`: 13)
    /// and later and Clang provide them on x86-64 with SSE2. MSVC and TCC
    /// have no half-precision type.
    pub(crate) const fn half_precision_types(self) -> bool {
        matches!(
            self.identity,
            super::CompilerIdentity::Gcc
                | super::CompilerIdentity::Clang
                | super::CompilerIdentity::ClangCl
        )
    }

    /// Whether `__fp16` is a type, as Clang provides it on every target:
    /// binary16 storage whose values promote to `float`. GCC provides it
    /// only on ARM.
    pub(crate) const fn storage_half_type(self) -> bool {
        matches!(
            self.identity,
            super::CompilerIdentity::Clang | super::CompilerIdentity::ClangCl
        )
    }

    /// Whether every `_Float16` value is evaluated to the range and
    /// precision of `float` and rounded only by a conversion to `_Float16`,
    /// as GCC evaluates it on x86-64, under GCC's rules (only GCC's identity
    /// among those has `_Float16`); otherwise only chains of arithmetic
    /// operators keep the excess, as Clang evaluates it. Semantic analysis
    /// documents both rules (`Analyzer::half_in_float`).
    /// C99: §5.2.4.2.2 paragraph 7, p. 24; PDF p. 36 (evaluation formats).
    pub(crate) const fn half_in_float(self) -> bool {
        matches!(self.identity.rules(), super::RuleSet::Gcc)
    }

    /// Whether constant expressions read compound literals as Clang's
    /// evaluator does: a scalar literal's value folds into the expressions
    /// around it (`(int){3} + 1` initializes a static object), and a literal
    /// initializing a static object is no extension to report. GCC's folder
    /// reads neither and reports the latter under `-pedantic`. The identity
    /// policy gives the MSVC and TCC identities GCC's stricter rules.
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108 (other constant forms).
    pub(crate) const fn folds_compound_literals(self) -> bool {
        matches!(self.identity.rules(), super::RuleSet::Clang)
    }

    /// GCC's rules (TCC's too) or Clang's (MSVC's and clang-cl's too) for
    /// a cast between a pointer and an integer of another width: GCC warns
    /// for any other width, Clang for a narrower integer only, as MSVC's
    /// C4311 and C4312 do, so MSVC takes the identity policy's
    /// MS-compatible rules.
    /// C99: §6.3.2.3 paragraphs 5-6, p. 47; PDF p. 59.
    pub(crate) const fn pointer_cast_rules(self) -> super::RuleSet {
        self.identity.ms_compatible_rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// checking a `_BitInt` width: the value itself against 65535 bits, or
    /// its low 64 bits zero-extended against 2^23, with literal folding.
    /// Neither TCC nor MSVC 19.33 has `_BitInt`; like every C23 type it is
    /// an extension before C23.
    /// C23: §6.7.3.1 paragraph 4, p. 104; PDF p. 117.
    pub(crate) const fn bit_int_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// the type-generic bit builtins: which operand types each accepts,
    /// whether a bit-field operand counts at its own width, and whether
    /// `__builtin_clzg` or `__builtin_ctzg` of zero with no result for zero
    /// folds to the width. GNU extension: GCC manual, "Bit Operation
    /// Builtins".
    pub(crate) const fn bit_builtin_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// `BITINT_MAXWIDTH`, the widest `_BitInt` the rules of
    /// [`Self::bit_int_rules`] accept: 65535 bits for GCC on x86-64 and
    /// 2^23 for Clang, which takes 128 on WebAssembly, where no GCC exists.
    /// C23: §5.2.5.3.2 paragraph 1, pp. 22-23; PDF pp. 35-36.
    pub(crate) fn bit_int_max_width(self) -> u64 {
        if matches!(
            self.target(),
            crate::target::Target::Wasm32Unknown | crate::target::Target::Wasm32Wasi
        ) {
            128
        } else if self.bit_int_rules() == super::RuleSet::Gcc {
            65535
        } else {
            1 << 23
        }
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// an array initialized by an array compound literal: static storage
    /// and compatible element main variants, also inside braces; or any
    /// storage, the same element type and only the whole object. MSVC 19.33
    /// has no such initializer; under GCC's rules it stays a reported
    /// extension of static objects.
    /// GNU extension: GCC manual, "Compound Literals".
    pub(crate) const fn array_literal_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// How the identity's compiler rejects a function definition in a
    /// block, which only GCC accepts, as a GNU nested function: `None` for
    /// GCC, else that compiler's message (Clang's and clang-cl's, TCC's,
    /// and `cl`'s error C2601).
    /// GNU extension: GCC manual, "Nested Functions".
    pub(crate) const fn nested_function_refusal(self) -> Option<&'static str> {
        match self.identity {
            | super::CompilerIdentity::Gcc => None,
            | super::CompilerIdentity::Clang | super::CompilerIdentity::ClangCl =>
                Some("function definition is not allowed here"),
            | super::CompilerIdentity::Tcc => Some("cannot use local functions"),
            | super::CompilerIdentity::Msvc => Some("local function definitions are illegal"),
        }
    }

    /// Whether GCC 14's `hardbool` type attribute is known: under the GCC
    /// identity only, in every language mode, as GCC reads attributes in
    /// all of them. Clang, clang-cl, TCC and `cl` do not know it, so it
    /// stays an unknown attribute there. A [`super::Feature`] bit would be
    /// the natural gate, but the 128-bit feature sets are full.
    /// GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    pub(crate) const fn hardbool(self) -> bool {
        matches!(self.identity, super::CompilerIdentity::Gcc)
    }

    /// Whether a tentative definition with internal linkage and the given
    /// kind of incomplete type is refused: by GCC for an array under
    /// `-pedantic` ("array size missing"), and by `cl`, which bcc has no
    /// evidence accepts it. The others complete it at the end of the unit.
    /// C99: §6.9.2 paragraphs 2-3, p. 143; PDF p. 155.
    pub(crate) const fn refuses_incomplete_internal_tentative(self, array: bool) -> bool {
        match self.identity {
            | super::CompilerIdentity::Msvc => true,
            | super::CompilerIdentity::Gcc =>
                array && !matches!(self.extension_policy, ExtensionPolicy::Allow),
            | _ => false,
        }
    }

    /// Whether `-pedantic` reports such a definition, as Clang's does.
    pub(crate) const fn reports_incomplete_internal_tentative(self) -> bool {
        matches!(self.identity.rules(), super::RuleSet::Clang)
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// bytes of malformed UTF-8 in a literal: GCC keeps them silently in
    /// unprefixed and `u8` literals and rejects the wide ones; Clang warns
    /// in unprefixed literals and rejects every prefixed one.
    pub(crate) const fn source_encoding_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// `__alignof__` of a function type: 1 for GCC and 4 for Clang, on
    /// every target. GNU extension: GCC manual, "Alignment".
    pub(crate) const fn function_alignment_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// an `alloca` block made inside a VLA's scope: GCC keeps it, and the
    /// scope's stack, until the function returns; Clang releases it when
    /// the scope ends. GNU extension: GCC manual, "Other Builtins".
    pub(crate) const fn alloca_scope_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// which trailing arrays reached through a pointer
    /// `__builtin_object_size` takes as possibly flexible, bounding them by
    /// the complete object only: under both, the last member of a
    /// structure or any member of a union; under Clang's also through an
    /// enclosing trailing member and through the last element of each
    /// dimension of a trailing array of structures, which GCC 13's
    /// `-O2` object-size pass bounds by the array. GNU extension: GCC
    /// manual, `-fstrict-flex-arrays`.
    pub(crate) const fn flexible_array_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for a
    /// floating constant converted out of an integer's range: GCC's
    /// bit-field saturation, `-Woverflow` in static initializers and
    /// pedantic overflow report, `__builtin_constant_p` 0 and the bound
    /// the conversion folds to in code; or Clang's `-Wliteral-conversion`
    /// and evaluator, and a conversion at run time.
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
    pub(crate) const fn float_conversion_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// GCC's rules (TCC's and MSVC's too) or Clang's (clang-cl's too) for
    /// complex integers. Division: GCC divides by the larger part of the
    /// divisor first (its `expand_complex_div_wide`) and each part by a
    /// real divisor, Clang computes `(ac + bd) / (cc + dd)` and
    /// `(bc - ad) / (cc + dd)` for any divisor, each in the parts' type.
    /// Common type: of two parts of equal rank and signedness Clang takes
    /// the left operand's, GCC the left's if it is unsigned, else the
    /// right's. GNU extension: GCC manual,
    /// "Complex Numbers".
    pub(crate) const fn complex_integer_rules(self) -> super::RuleSet {
        self.identity.rules()
    }

    /// Selects the compiler the identity macros claim, and with it whether
    /// the `_FloatN` keywords are accepted.
    pub(crate) const fn with_compiler_identity(
        mut self,
        identity: super::CompilerIdentity,
    ) -> Self {
        self.identity = identity;
        self.derive_features()
    }

    pub(crate) const fn compiler_identity(self) -> super::CompilerIdentity {
        self.identity
    }

    /// Overrides whether phase 1 replaces trigraphs, which the mode
    /// otherwise decides (strict C89 through C17), as Clang's
    /// `-f[no-]trigraphs` and GCC's `-trigraphs` do.
    /// C99: §5.2.1.1, p. 18; PDF p. 30.
    pub(crate) const fn with_trigraphs(mut self, enabled: bool) -> Self {
        self.trigraphs = Some(enabled);
        self.derive_features()
    }

    /// Whether `$` may appear in identifiers, as GCC's, Clang's and TCC's
    /// `-f[no-]dollars-in-identifiers` decide; it may by default, as in
    /// all three. Extension: C99 §6.4.2.1 paragraph 3, p. 51; PDF p. 63
    /// permits other implementation-defined characters.
    pub(crate) const fn with_dollar_identifiers(mut self, enabled: bool) -> Self {
        self.dollar_identifiers = enabled;
        self.derive_features()
    }

    /// Makes signed integer overflow wrap in two's complement instead of
    /// being undefined, as GCC's `-fwrapv` does. Extension:
    /// C99 §6.5 paragraph 5, p. 67; PDF p. 79 leaves the overflow undefined.
    /// When `-ftrapv` is on too, the option given last decides under GCC's
    /// rules, where `-fno-wrapv` turns `-fwrapv` off without undoing what
    /// it overrode (`-ftrapv -fwrapv -fno-wrapv` traps), and `-ftrapv`
    /// always does under Clang's.
    pub(crate) const fn with_wrapv(mut self, enabled: bool) -> Self {
        self.wrapv = enabled;
        if enabled {
            self.trapv_last = false;
        }
        self
    }

    /// Makes signed integer `+`, `-` and `*` trap on overflow, as GCC's
    /// `-ftrapv` does, where they would otherwise be undefined; with
    /// `-fwrapv` also on, the option given last decides under GCC's rules
    /// and `-ftrapv` under Clang's. Extension:
    /// C99 §6.5 paragraph 5, p. 67; PDF p. 79 leaves the overflow undefined.
    pub(crate) const fn with_trapv(mut self, enabled: bool) -> Self {
        self.trapv = enabled;
        if enabled {
            self.trapv_last = true;
        }
        self
    }

    /// Whether signed integer overflow wraps (`-fwrapv`).
    pub(crate) const fn wrapv(self) -> bool {
        self.wrapv && !self.trapv()
    }

    /// Whether signed integer `+`, `-` and `*` trap on overflow (`-ftrapv`).
    pub(crate) const fn trapv(self) -> bool {
        let clang = matches!(self.identity.rules(), super::RuleSet::Clang);
        self.trapv && (clang || self.trapv_last || !self.wrapv)
    }

    /// Sets the structure packing in effect before any `#pragma pack`, as
    /// GCC's `-fpack-struct=N` and `cl /ZpN` do; 0 packs nothing.
    /// Implementation-defined: C99 §6.7.2.1 paragraph 12, p. 103; PDF p. 115.
    pub(crate) const fn with_default_pack(mut self, alignment: u32) -> Self {
        self.default_pack = alignment;
        self
    }

    /// Sets the visibility of external definitions that name none, as
    /// GCC's `-fvisibility=` does.
    pub(crate) const fn with_default_visibility(
        mut self,
        visibility: super::DefaultVisibility,
    ) -> Self {
        self.default_visibility = visibility;
        self
    }

    /// The visibility of external definitions that name none.
    pub(crate) const fn default_visibility(self) -> super::DefaultVisibility {
        self.default_visibility
    }

    /// Gives up (or keeps) part of IEC 60559 semantics, as GCC's
    /// `-fno-signed-zeros` and its relatives do, and records the option as
    /// given.
    pub(crate) const fn with_relaxed_floating_point(
        mut self,
        option: super::RelaxedFloatingPoint,
        relaxed: bool,
    ) -> Self {
        self = self.with_implied_floating_point(option, relaxed);
        self.given_floating_point |= option.bit();
        self
    }

    /// Records that a command-line option set the floating-point aspects
    /// `mask` (`configuration/optimize.rs`, `floating_aspects`).
    pub(crate) const fn with_explicit_floating(mut self, mask: u32) -> Self {
        self.explicit_floating |= mask;
        self
    }

    /// The floating-point aspects the command line's options set.
    pub(crate) const fn explicit_floating(self) -> u32 {
        self.explicit_floating
    }

    /// Forgets that the math functions' `errno` was given, so the target's
    /// default for it applies again ([`Self::with_default_math_errno`]), as
    /// Clang's `-fno-fast-math` and `-ffp-model=precise` restore it.
    pub(crate) const fn with_default_math_errno_restored(mut self) -> Self {
        self.given_floating_point &= !super::RelaxedFloatingPoint::NoMathErrno.bit();
        self
    }

    /// Gives up (or keeps) part of IEC 60559 semantics as an option that
    /// implies it does (`-ffast-math`), without recording it as given.
    pub(crate) const fn with_implied_floating_point(
        mut self,
        option: super::RelaxedFloatingPoint,
        relaxed: bool,
    ) -> Self {
        if relaxed {
            self.relaxed_floating_point |= option.bit();
        } else {
            self.relaxed_floating_point &= !option.bit();
        }
        self
    }

    /// Gives up `errno` from the math functions unless an option decided
    /// it, where the identity's compiler does by default
    /// ([`crate::target::Target::clang_math_errno`]).
    pub(crate) const fn with_default_math_errno(self) -> Self {
        let clang = matches!(self.identity.rules(), super::RuleSet::Clang);
        let quiet = !self.target.clang_math_errno();
        if clang && quiet && !self.gives_floating_point(super::RelaxedFloatingPoint::NoMathErrno) {
            self.with_implied_floating_point(super::RelaxedFloatingPoint::NoMathErrno, true)
        } else {
            self
        }
    }

    /// Records `-fexcess-precision=standard` (true) or `=fast`.
    pub(crate) const fn with_standard_excess_precision(mut self, standard: bool) -> Self {
        self.standard_excess_precision = standard;
        self.fast_math_saved = self.saved_also(4, standard);
        self
    }

    /// The saved state with bit `bit` set to `value` while a `-ffast-math`
    /// is held: an explicit option after it would stand were it cancelled.
    const fn saved_also(self, bit: u8, value: bool) -> u8 {
        let saved = self.fast_math_saved;
        if saved & 1 == 0 {
            saved
        } else if value {
            saved | bit
        } else {
            saved & !bit
        }
    }

    /// `-ffast-math`'s side effects in GCC: signaling NaNs off and fast
    /// excess precision, kept for a later `-fno-fast-math` to give back
    /// ([`Self::with_fast_math_cancelled`]).
    pub(crate) const fn with_fast_math_side_effects(mut self) -> Self {
        // A later `-ffast-math` keeps the first one's save: the cancellation
        // drops every one.
        if self.fast_math_saved & 1 == 0 {
            self.fast_math_saved = 1
                | if self.signaling_nans { 2 } else { 0 }
                | if self.standard_excess_precision { 4 } else { 0 }
                | if self.rounding_math { 8 } else { 0 };
        }
        self.signaling_nans = false;
        self.standard_excess_precision = false;
        self.rounding_math = false;
        self
    }

    /// `-fno-fast-math` after a `-ffast-math`: GCC's driver drops every
    /// cancelled `-ffast-math`, so their side effects never happened, and
    /// the explicit options among them stand.
    pub(crate) const fn with_fast_math_cancelled(mut self) -> Self {
        if self.fast_math_saved & 1 != 0 {
            self.signaling_nans = self.fast_math_saved & 2 != 0;
            self.standard_excess_precision = self.fast_math_saved & 4 != 0;
            // Clang's `-fno-fast-math` leaves rounding math off.
            if matches!(self.identity.rules(), super::RuleSet::Gcc) {
                self.rounding_math = self.fast_math_saved & 8 != 0;
            }
        }
        self.fast_math_saved = 0;
        self
    }

    /// Whether `-fexcess-precision=standard` was given last.
    pub(crate) const fn standard_excess_precision(self) -> bool {
        self.standard_excess_precision
    }

    /// Records whether the last `-f[no-]fast-math` (`unsafe_math` false) or
    /// `-f[no-]unsafe-math-optimizations` (`unsafe_math` true) gives the
    /// semantics up.
    pub(crate) const fn with_fast_math_given(mut self, unsafe_math: bool, given: bool) -> Self {
        let bit = if unsafe_math { 2 } else { 1 };
        if given {
            self.fast_math_given |= bit;
        } else {
            self.fast_math_given &= !bit;
        }
        self
    }

    /// Whether the link adds `crtfastmath.o`, whose constructor makes the
    /// processor flush subnormal results and operands to zero, as both
    /// drivers link it for an executable: GCC's when the last
    /// `-f[no-]fast-math` or the last `-f[no-]unsafe-math-optimizations`
    /// (or a final `-Ofast`) gives the semantics up, Clang's when the last
    /// of all four does.
    pub(crate) const fn links_fast_math_runtime(self) -> bool {
        match self.identity.rules() {
            | super::RuleSet::Gcc => self.fast_math_given != 0,
            | super::RuleSet::Clang =>
                self.relaxes_floating_point(super::RelaxedFloatingPoint::UnsafeMath),
        }
    }

    /// Every relaxed floating-point guarantee, one bit per
    /// [`super::RelaxedFloatingPoint`] ([`super::RelaxedFloatingPoint::bit`]).
    pub(crate) const fn relaxed_floating_point_bits(self) -> u16 {
        self.relaxed_floating_point
    }

    pub(crate) const fn relaxes_floating_point(self, option: super::RelaxedFloatingPoint) -> bool {
        self.relaxed_floating_point & option.bit() != 0
    }

    /// Whether NaNs and infinities are given up, as `-ffinite-math-only`
    /// asks, which `__FINITE_MATH_ONLY__` reports.
    pub(crate) const fn finite_math_only(self) -> bool {
        self.relaxes_floating_point(super::RelaxedFloatingPoint::NoNans)
            && self.relaxes_floating_point(super::RelaxedFloatingPoint::NoInfinities)
    }

    /// Whether traps are given up: `-fno-trapping-math`, unless
    /// `-fsignaling-nans` keeps them, as GCC's `finish_options` does.
    pub(crate) const fn no_trapping_math(self) -> bool {
        self.relaxes_floating_point(super::RelaxedFloatingPoint::NoTrappingMath)
            && !self.signaling_nans
    }

    /// Whether reassociation is permitted: `-fassociative-math`, which both
    /// compilers drop unless signed zeros and traps are given up too.
    pub(crate) const fn associative_math(self) -> bool {
        self.relaxes_floating_point(super::RelaxedFloatingPoint::AssociativeMath)
            && self.relaxes_floating_point(super::RelaxedFloatingPoint::NoSignedZeros)
            && self.no_trapping_math()
    }

    /// `-ffp-contract=`, or what Clang's `-ffast-math` and
    /// `-funsafe-math-optimizations` imply. bcc contracts nothing itself:
    /// `off` and `on` leave the LLVM back end no permission to (C permits
    /// leaving contraction undone, so `on` holds), and `fast` gives every
    /// floating operation LLVM's `contract` flag, which it may use where the
    /// processor fuses; `fast-honor-pragmas` does too unless the unit has a
    /// `#pragma STDC FP_CONTRACT` ([`Self::contract_flags`]). The native
    /// back end, the interpreter and WebAssembly never fuse.
    /// C99: §6.5 paragraph 8, p. 68; PDF p. 80 (a floating expression may be
    /// contracted); §7.12.2, p. 215; PDF p. 227 (`FP_CONTRACT`).
    pub(crate) const fn with_contraction(mut self, contraction: Option<super::FpContract>) -> Self {
        self.contraction = contraction;
        self
    }

    /// [`Self::fast_math_flags`] for a unit with the floating-point pragmas
    /// `pragmas`: under `fast-honor-pragmas` a `#pragma STDC FP_CONTRACT`
    /// takes the `contract` flag away from the whole unit, and so does
    /// `#pragma clang fp contract(on|off)` under any options, as
    /// `reassociate(off)` and `reciprocal(off)` take theirs; this may permit
    /// less than asked, never more.
    pub(crate) const fn contract_flags(self, pragmas: super::FpPragmas) -> super::FastMathFlags {
        let mut flags = self.fast_math_flags();
        if pragmas.no_contraction
            || (pragmas.stdc_contract
                && matches!(self.contraction, Some(super::FpContract::FastHonorPragmas)))
        {
            flags.contract = false;
        }
        if pragmas.no_reassociation {
            flags.reassociate = false;
        }
        if pragmas.no_reciprocals {
            flags.reciprocal = false;
        }
        flags
    }

    /// The fast-math flags of every floating operation, as Clang gives
    /// them (see [`super::FastMathFlags`]). `-fsignaling-nans` keeps the
    /// operations exact, since the LLVM back end then emits LLVM's
    /// constrained intrinsics.
    pub(crate) const fn fast_math_flags(self) -> super::FastMathFlags {
        use super::RelaxedFloatingPoint as Relaxed;
        if self.signaling_nans {
            return super::FastMathFlags {
                no_math_errno: self.relaxes_floating_point(Relaxed::NoMathErrno),
                ..super::FastMathFlags::NONE
            };
        }
        super::FastMathFlags {
            no_nans:          self.relaxes_floating_point(Relaxed::NoNans),
            no_infinities:    self.relaxes_floating_point(Relaxed::NoInfinities),
            no_signed_zeros:  self.relaxes_floating_point(Relaxed::NoSignedZeros),
            reciprocal:       self.relaxes_floating_point(Relaxed::ReciprocalMath),
            reassociate:      self.associative_math(),
            contract:         match self.contraction {
                | None => self.relaxes_floating_point(Relaxed::UnsafeMath),
                | Some(super::FpContract::Off | super::FpContract::On) => false,
                | Some(super::FpContract::Fast | super::FpContract::FastHonorPragmas) => true,
            },
            approximate_func: self.relaxes_floating_point(Relaxed::ApproxFunc),
            no_trapping:      self.no_trapping_math(),
            no_math_errno:    self.relaxes_floating_point(Relaxed::NoMathErrno),
        }
    }

    /// Whether `option` was given in either form, rather than left at its
    /// default.
    pub(crate) const fn gives_floating_point(self, option: super::RelaxedFloatingPoint) -> bool {
        self.given_floating_point & option.bit() != 0
    }

    /// Asks that operations on signaling NaNs be kept, as GCC's
    /// `-fsignaling-nans` does: lowering evaluates an operation on a folded
    /// signaling NaN, and the LLVM back end emits floating operations with
    /// strict exception behavior (`Module::signaling_nans`), so each raises
    /// the invalid exception and gives a quiet NaN at run time. The GCC
    /// identity also defines `__SUPPORT_SNAN__` and keeps trapping math.
    /// C99: Annex F, §F.2.1 paragraph 1, p. 445; PDF p. 457 (signaling NaNs
    /// need not be supported); GNU extension: GCC manual, "Optimize
    /// Options".
    pub(crate) const fn with_signaling_nans(mut self, enabled: bool) -> Self {
        self.signaling_nans = enabled;
        self.fast_math_saved = self.saved_also(2, enabled);
        self
    }

    /// Lets the program run under any rounding mode and test the
    /// exception flags anywhere, as `-frounding-math` asks: the floating
    /// environment is accessible in the whole unit, as under `#pragma STDC
    /// FENV_ACCESS ON` at its start, so a floating constant expression in
    /// a function is evaluated at run time in the current mode, and the
    /// optimizer and back ends keep each floating operation where the
    /// program runs it. GCC's `-ffast-math` turns it off, unless a later
    /// `-fno-fast-math` cancels it; Clang's turns it off for good.
    /// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §F.7.4, p. 449; PDF
    /// p. 461. GNU extension: GCC manual, "Optimize Options".
    pub(crate) const fn with_rounding_math(mut self, enabled: bool) -> Self {
        self.rounding_math = enabled;
        self.fast_math_saved = self.saved_also(8, enabled);
        self
    }

    /// Whether `-frounding-math` is in effect.
    pub(crate) const fn rounding_math(self) -> bool {
        self.rounding_math
    }

    /// Makes every call that may unwind in the scope of a variable with a
    /// `cleanup` attribute run its cleanups when an exception or forced
    /// unwind leaves the call, as GCC's and Clang's `-fexceptions` do in C
    /// (`lowering/exceptions.rs`), and predefines `__EXCEPTIONS` on the
    /// targets whose compilers do. Off by default in C.
    /// GNU extension: GCC manual, "Code Gen Options", `-fexceptions`.
    pub(crate) const fn with_exceptions(mut self, enabled: bool) -> Self {
        self.exceptions = enabled;
        self
    }

    /// Whether `-fexceptions` is in effect, or `-fnon-call-exceptions`,
    /// which implies it.
    pub(crate) const fn exceptions(self) -> bool {
        self.exceptions || self.non_call_exceptions
    }

    /// Lets an instruction that may trap (a load or store through a
    /// pointer, an integer division, floating arithmetic) unwind as a call
    /// does, so that a signal handler may unwind from it, as GCC's
    /// `-fnon-call-exceptions` does; it implies `-fexceptions`. bcc refuses
    /// such an instruction in a cleanup's scope (`lowering/exceptions.rs`),
    /// so that the frame needs no landing pad for it, and does not inline
    /// at a call a cleanup guards. GNU extension: GCC manual, "Code Gen
    /// Options", `-fnon-call-exceptions`.
    pub(crate) const fn with_non_call_exceptions(mut self, enabled: bool) -> Self {
        self.non_call_exceptions = enabled;
        self
    }

    /// Whether `-fnon-call-exceptions` is in effect.
    pub(crate) const fn non_call_exceptions(self) -> bool {
        self.non_call_exceptions
    }

    /// Keeps generated code to general registers, as GCC's
    /// `-mgeneral-regs-only` does; floating values are then refused
    /// (`lowering/general_regs.rs`). GNU extension: GCC manual, "x86 Options".
    pub(crate) const fn with_general_regs_only(mut self, enabled: bool) -> Self {
        self.general_regs_only = enabled;
        self
    }

    /// Whether `-mgeneral-regs-only` is in effect.
    pub(crate) const fn general_regs_only(self) -> bool {
        self.general_regs_only
    }

    /// Says the processor has user interrupts, as `-muintr` does: an
    /// interrupt handler returns with `uiret`. GNU extension: GCC manual,
    /// "x86 Options".
    pub(crate) const fn with_user_interrupts(mut self, enabled: bool) -> Self {
        self.user_interrupts = enabled;
        self
    }

    /// Whether `-muintr` is in effect.
    pub(crate) const fn user_interrupts(self) -> bool {
        self.user_interrupts
    }

    /// Whether `-fsignaling-nans` is in effect.
    pub(crate) const fn signaling_nans(self) -> bool {
        self.signaling_nans
    }

    /// Packs every structure and union as the `packed` attribute does and
    /// ignores `#pragma pack`, as GCC's `-fpack-struct` without a value
    /// does. Implementation-defined: C99 §6.7.2.1 paragraph 12, p. 103;
    /// PDF p. 115.
    pub(crate) const fn with_pack_structures(mut self, enabled: bool) -> Self {
        self.pack_structures = enabled;
        self
    }

    /// Whether every structure is packed (`-fpack-struct`).
    pub(crate) const fn pack_structures(self) -> bool {
        self.pack_structures
    }

    /// The structure packing in effect before any `#pragma pack`.
    pub(crate) const fn default_pack(self) -> u32 {
        self.default_pack
    }

    /// Lays out the records that name no layout of their own in Microsoft's
    /// bit-field layout (true) or System V's (false), as GCC's and Clang's
    /// `-mms-bitfields` and `-mno-ms-bitfields` do; `ms_struct` and
    /// `gcc_struct` still decide their own record.
    /// Implementation-defined: C99 §6.7.2.1 paragraph 10, p. 102; PDF p. 114.
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Options.html>
    pub(crate) const fn with_ms_bitfields(mut self, enabled: bool) -> Self {
        self.ms_bitfields = Some(enabled);
        self
    }

    /// The bit-field layout `-mms-bitfields` or `-mno-ms-bitfields` asks
    /// for, if either was given.
    pub(crate) const fn ms_bitfields(self) -> Option<bool> {
        self.ms_bitfields
    }

    /// GCC's `-fsso-struct=big-endian` (true), or `little-endian` or
    /// `native` (false): the scalar storage order of the structures and
    /// unions that name none, by attribute or pragma. Only the GCC identity
    /// reads it; every bcc target is little-endian.
    /// GNU extension: GCC manual, "Options Controlling C Dialect".
    /// <https://gcc.gnu.org/onlinedocs/gcc/C-Dialect-Options.html>
    pub(crate) const fn with_big_endian_records(mut self, enabled: bool) -> Self {
        self.big_endian_records = enabled;
        self
    }

    /// Whether `-fsso-struct=big-endian` is in effect.
    pub(crate) const fn big_endian_records(self) -> bool {
        self.big_endian_records
    }

    /// GCC's `-funsigned-bitfields` (true) or `-fsigned-bitfields`
    /// (false, the default), and their `-fno-` forms.
    pub(crate) const fn with_unsigned_bit_fields(mut self, enabled: bool) -> Self {
        self.unsigned_bit_fields = enabled;
        self
    }

    /// Whether a bit-field declared with a plain integer type, one written
    /// without `signed` or `unsigned`, has that type's unsigned version.
    /// Only GCC's rules read the option: Clang warns that it does not
    /// support it and keeps such bit-fields signed.
    /// Implementation-defined: C99 §6.7.2 paragraph 5, p. 100; PDF p. 112.
    /// GNU extension: GCC manual, "Options Controlling C Dialect".
    pub(crate) fn unsigned_bit_fields(self) -> bool {
        self.unsigned_bit_fields && self.compiler_identity() == super::CompilerIdentity::Gcc
    }

    /// `-Wfatal-errors` or `-Wno-fatal-errors`.
    pub(crate) const fn with_fatal_errors(self, enabled: bool) -> Self {
        self.with_switch(super::FATAL_ERRORS, enabled)
    }

    /// Whether compilation stops at the first error, as GCC's
    /// `-Wfatal-errors` asks; Clang's is [`Self::errors_fatal`].
    pub(crate) fn fatal_errors(self) -> bool {
        self.switches & super::FATAL_ERRORS != 0 && self.identity == super::CompilerIdentity::Gcc
    }

    /// Whether Clang's `-Wfatal-errors` makes every error fatal, which ends
    /// the compilation as its `#pragma clang diagnostic fatal` does
    /// (`DiagnosticsEngine::setErrorsAsFatal`).
    pub(crate) fn errors_fatal(self) -> bool {
        self.switches & super::FATAL_ERRORS != 0 && self.identity.rules() == super::RuleSet::Clang
    }

    /// `-ferror-limit=N` or `-fmax-errors=N`; 0 for no limit.
    pub(crate) const fn with_error_limit(mut self, limit: u32) -> Self {
        self.error_limit = limit;
        self
    }

    /// `-fno-dwarf2-cfi-asm`, or `--native-object`, whose in-process object
    /// writer encodes no inline assembly (true).
    pub(crate) const fn without_inline_cfi(self, without: bool) -> Self {
        self.with_switch(super::NO_INLINE_CFI, without)
    }

    /// Whether inline assembly may write `.cfi_*` directives within the
    /// frames the back end describes, which `__GCC_HAVE_DWARF2_CFI_ASM`
    /// tells it: on ELF targets when functions have unwind tables or debug
    /// information describes their frames, unless `-fno-dwarf2-cfi-asm`
    /// asks GCC and Clang for unwind tables without such directives or the
    /// in-process object writer, which encodes no inline assembly, writes
    /// the object. Both bcc back ends describe frames with the directives
    /// either way; the option only takes away the promise.
    pub(crate) fn inline_cfi_directives(self) -> bool {
        let code = self.code_options;
        self.switches & super::NO_INLINE_CFI == 0
            && matches!(
                self.target,
                crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
            )
            && (!code.omit_unwind_tables || code.debug_info)
    }

    /// How many errors are reported before the compilation stops, and the
    /// one that stops it: under Clang's rules the error after `N` is
    /// replaced by the fatal `too many errors emitted, stopping now`
    /// (`DiagnosticIDs::ProcessDiag`), under GCC's the `N`th is reported
    /// and the compilation ends after it (`check_max_errors` in GCC's
    /// `diagnostic.cc`). `None` without a limit, which is the default: the
    /// library reports every error, and the command line gives each
    /// compiler identity its compiler's default (Clang's driver passes
    /// `-ferror-limit 19`; GCC 14 has none).
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23 asks for at least one
    /// diagnostic, so stopping after some is conforming.
    pub(crate) fn error_stop(self) -> Option<ErrorStop> {
        let limit = usize::try_from(self.error_limit)
            .ok()
            .filter(|&limit| limit != 0)?;
        Some(match self.identity.rules() {
            | super::RuleSet::Gcc => ErrorStop {
                limit,
                stopping_error: limit,
                replaced: false,
            },
            | super::RuleSet::Clang => ErrorStop {
                limit,
                stopping_error: limit.saturating_add(1),
                replaced: true,
            },
        })
    }

    /// Whether `//` starts a comment when `next` follows it. Clang takes it for
    /// one even in C89, but not before `*`: in `a //**/ b`, C89 has a division.
    /// C89 had no such comment; C99 §6.4.9p2, p. 66; PDF p. 78.
    pub(crate) const fn line_comment_before(self, next: Option<u8>) -> bool {
        self.accepts(Feature::LineComments)
            && (self.is_native(Feature::LineComments) || self.gnu || !matches!(next, Some(b'*')))
    }

    /// GCC's and Clang's `-std=c99` selects a language rather than turning off
    /// what that language leaves free, so a conforming program means the same
    /// and these extensions stay: the feature tests, a `void` expression in a
    /// `return`, binary constants, case ranges, `__VA_OPT__` and `#warning`,
    /// and under Clang `//` comments in C89, `#elifdef` and `#embed`. Each is
    /// still an extension under `-pedantic`. Set this after the compiler
    /// identity, which it reads.
    pub(crate) const fn with_compiler_extensions(mut self, enabled: bool) -> Self {
        self.compiler_extensions = enabled;
        self.derive_features()
    }

    /// Whether a compiler's own language rules are asked for, as the GNU
    /// personalities do; see [`Self::with_compiler_extensions`].
    pub(crate) const fn compiler_extensions(self) -> bool {
        self.compiler_extensions
    }

    /// Whether integer constant arithmetic C99 §6.6p4 gives no value folds
    /// as GCC or Clang folds it, with a warning, rather than being refused.
    /// Plain bcc has Clang's identity, so the identity cannot tell.
    /// C99: §6.6 paragraph 4, p. 95; PDF p. 107.
    pub(crate) const fn folds_exceptional_constants(self) -> bool {
        self.compiler_extensions
    }

    /// Whether the compiler being stood in for says nothing of `feature`
    /// under `-pedantic`, where bcc's own policy reports every extension.
    /// GCC treats what a `gnu` mode enables as native to it, and has never
    /// reported some spellings; each entry was measured on GCC 14.2 and Clang
    /// 23.1 at `-std=c89` through `c23`.
    pub(crate) const fn silent_extension(self, feature: Feature) -> bool {
        if !self.compiler_extensions {
            return false;
        }
        let gcc = matches!(self.identity.rules(), super::RuleSet::Gcc);
        let c99 = (self.standard as u8) >= CStandard::C99 as u8;
        match feature {
            | Feature::Float128 => true,
            | Feature::Counter | Feature::EmptyMacroArguments | Feature::GnuVaArgs => gcc,
            | Feature::DollarIdentifiers => gcc && c99,
            | Feature::ForDeclarations => gcc && !c99,
            // Clang reports `__VA_OPT__` in no C mode, even under
            // `-pedantic-errors` (Clang 23.1.5, `-std=c89` to `gnu17`).
            | Feature::VaOpt => !gcc || self.gnu,
            | Feature::GnuTypeof
            | Feature::Elifdef
            | Feature::OmittedVariadicArguments
            | Feature::HexFloats
            | Feature::Inline => gcc && self.gnu,
            | Feature::LineComments => !gcc && self.gnu,
            | _ => false,
        }
    }

    /// Whether GCC's own reports of `#elifdef` and `#elifndef` before C23
    /// apply where [`Self::silent_extension`] silences them in its `gnu`
    /// modes: one met after a group GCC took, and one it takes in a skipped
    /// group, at the end of its line. The other identities with GCC's rules
    /// keep the silence and report only an arm they take, at its name.
    /// GCC 14, `libcpp/directives.cc`, `do_elif`.
    pub(crate) const fn reports_elifdef_as_gcc(self) -> bool {
        self.compiler_extensions && matches!(self.identity, super::CompilerIdentity::Gcc)
    }

    /// Whether Clang's `-Wc23-extensions`, a warning by default, reports a
    /// C23 directive written before C23 (`#elifdef`, `#elifndef` and
    /// `#embed`), in place of the extension policy. Clang's `-pedantic`
    /// adds nothing to it; its `#warning` is a `-Wpedantic` extension.
    /// Clang 23, `DiagnosticLexKinds.td`: `ext_c23_pp_directive` and
    /// `ext_pp_embed_directive`.
    pub(crate) const fn reports_c23_directives(self) -> bool {
        self.compiler_extensions
            && matches!(self.identity.rules(), super::RuleSet::Clang)
            && (self.standard as u8) < CStandard::C23 as u8
    }

    /// The origin to report a keyword's `feature` under, unless the compiler
    /// being stood in for says nothing of it ([`Self::silent_extension`]).
    pub(crate) const fn reported_origin(self, feature: Feature) -> Option<FeatureOrigin> {
        if self.silent_extension(feature) {
            None
        } else {
            Some(feature.origin())
        }
    }

    /// Whether `feature` is an operator that tests for features, which GCC
    /// and Clang define in every language mode and neither reports under
    /// `-pedantic`: code uses them to find out what it may use. GCC has no
    /// `__has_embed` until its version 15. GCC manual, "`__has_attribute`" and
    /// "`__has_include`"; Clang Language Extensions, "Feature Checking Macros".
    pub(crate) fn always_tests_feature(self, feature: Feature) -> bool {
        self.compiler_extensions
            && match feature {
                | Feature::HasInclude
                | Feature::HasCAttribute
                | Feature::HasAttribute
                | Feature::HasBuiltin => true,
                | Feature::HasEmbed => self.identity.rules() == super::RuleSet::Clang,
                | _ => false,
            }
    }

    pub(crate) const fn with_suppress_warnings(mut self, enabled: bool) -> Self {
        self.suppress_warnings = enabled;
        self
    }

    pub(crate) const fn suppress_warnings(self) -> bool {
        self.suppress_warnings
    }

    /// `-fsyntax-only`: no code will be generated, so what each compiler
    /// checks only then goes unreported.
    pub(crate) const fn with_syntax_only(mut self, enabled: bool) -> Self {
        self.syntax_only = enabled;
        self
    }

    pub(crate) const fn syntax_only(self) -> bool {
        self.syntax_only
    }

    /// GCC's `-fpermissive`, which makes its C type-safety errors
    /// warnings again, or `-fno-permissive`, which makes those it only
    /// warns about in C89 errors too; other identities' compilers ignore
    /// both in C.
    pub(crate) const fn with_permissive(mut self, enabled: bool) -> Self {
        self.permissive = Some(enabled);
        self
    }

    /// The most recursive grammar productions the parser keeps active at
    /// once before it stops with a resource diagnostic.
    pub(crate) const fn max_nesting_depth(self) -> u32 {
        self.max_nesting_depth
    }

    pub(crate) const fn with_max_nesting_depth(mut self, depth: u32) -> Self {
        self.max_nesting_depth = depth;
        self
    }

    pub(crate) const fn standard(self) -> CStandard {
        self.standard
    }

    /// `__STDC_VERSION__`, NUL-terminated, or `None` in C89. GCC 14, which
    /// the GCC identity claims, still spells C23 as the draft's `202000L`
    /// (GCC 15 has C23's `202311L`), so headers test C23 as
    /// `__STDC_VERSION__ > 201710L`.
    /// C99: §6.10.8p1, p. 160; PDF p. 172. C23: §6.10.10.2p1, p. 199;
    /// PDF p. 212.
    pub(crate) const fn version_macro(self) -> Option<&'static str> {
        match (self.standard, self.identity) {
            | (CStandard::C23, super::CompilerIdentity::Gcc) => Some("202000L\0"),
            | (standard, _) => standard.version_macro(),
        }
    }

    pub(crate) const fn target(self) -> crate::target::Target {
        self.target
    }

    pub(crate) const fn gnu_extensions(self) -> bool {
        self.gnu
    }

    pub(crate) const fn strict_ansi(self) -> bool {
        !self.gnu
    }

    pub(crate) const fn extension_policy(self) -> ExtensionPolicy {
        self.extension_policy
    }

    /// Whether the last MSVC umbrella flag was `-fms-extensions`, which on
    /// the MSVC target predefines `_MSC_VER` as Clang does; the individual
    /// groups do not.
    pub(crate) const fn msvc_compatibility(self) -> bool {
        self.msvc & MSVC_COMPATIBILITY != 0
    }

    pub(crate) const fn msvc_feature(self, feature: MsvcFeature) -> bool {
        self.msvc & (1 << feature as u8) != 0
    }

    pub(crate) const fn repeated_specifier_warnings(self) -> bool {
        self.repeated_specifier_warnings
    }

    pub(crate) const fn with_repeated_specifier_warnings(mut self, enabled: bool) -> Self {
        self.repeated_specifier_warnings = enabled;
        self
    }

    pub(crate) const fn source_date_epoch(self) -> Option<i64> {
        self.source_date_epoch
    }

    pub(crate) const fn with_source_date_epoch(mut self, seconds: Option<i64>) -> Self {
        self.source_date_epoch = seconds;
        self
    }

    /// Whether `__DATE__`, `__TIME__` and `__TIMESTAMP__` all spell `"1"`, so
    /// that what a unit compiles to depends neither on when it is compiled
    /// nor on when its file was saved.
    pub(crate) const fn literal_one_date_macros(self) -> bool {
        self.predefined_macro_flags & 1 != 0
    }

    pub(crate) const fn with_literal_one_date_macros(mut self, enabled: bool) -> Self {
        self.predefined_macro_flags = if enabled {
            self.predefined_macro_flags | 1
        } else {
            self.predefined_macro_flags & !1
        };
        self
    }

    /// Whether translation targets a hosted execution environment, the
    /// default, rather than a freestanding one. It sets `__STDC_HOSTED__`,
    /// lets the resource headers defer to the C library, and applies the
    /// hosted requirements on `main`.
    ///
    /// C99: §4 paragraph 6, p. 7; PDF p. 19; §5.1.2 paragraph 1 and §5.1.2.1
    /// paragraph 1, p. 11; PDF p. 23; §6.10.8 paragraph 1, p. 160; PDF p. 172.
    pub(crate) const fn hosted(self) -> bool {
        self.hosted
    }

    /// Whether `-undef` leaves only the standard `__STDC` macros
    /// predefined ([`Self::with_standard_macros_only`]).
    pub(crate) const fn standard_macros_only(self) -> bool {
        self.predefined_macro_flags & 2 != 0
    }

    pub(crate) const fn new(standard: CStandard, extension_policy: ExtensionPolicy) -> Self {
        Self {
            target: crate::target::Target::LinuxGnu,
            code_options: crate::target::CodeOptions {
                hardening:                  crate::target::Hardening::NONE,
                x86_features:               crate::target::X86Features::NONE,
                relocation:                 None,
                tls_model:                  crate::target::TlsModel::GlobalDynamic,
                debug_info:                 false,
                strict_volatile_bit_fields: false,
                intel_syntax:               false,
                function_sections:          false,
                data_sections:              false,
                no_jump_tables:             false,
                sibling_calls:              None,
                shared_library:             false,
                omit_unwind_tables:         false,
                wasm_tail_call:             false,
                wasm_cpu:                   None,
            },
            standard,
            gnu: false,
            msvc: 0,
            extension_policy,
            pedantic_errors: false,
            pedantic_as_error: false,
            werror_pedantic: None,
            command_line_pedantic_deny: None,
            pedantic_disabled: false,
            pedantic_flag: false,
            extension_mappings: super::extension_mapping::ExtensionMappings::NONE,
            error_limit: 0,
            accepted: 0,
            native: 0,
            system_header_warnings: false,
            implicit_fallthrough_level: 0,
            repeated_specifier_warnings: true,
            source_date_epoch: None,
            predefined_macro_flags: 0,
            hosted: true,
            optimization: 0,
            inlining: 0,
            strict_flex_arrays: 0,
            debug_info: None,
            switches: 0,
            gnu89_inline: None,
            char_signed: None,
            short_wchar: false,
            short_enums: false,
            interchange_float_types: None,
            trigraphs: None,
            dollar_identifiers: true,
            wrapv: false,
            trapv: false,
            trapv_last: false,
            default_pack: 0,
            pack_structures: false,
            ms_bitfields: None,
            big_endian_records: false,
            unsigned_bit_fields: false,
            default_visibility: super::DefaultVisibility::Default,
            relaxed_floating_point: 0,
            given_floating_point: 0,
            explicit_floating: 0,
            fast_math_given: 0,
            standard_excess_precision: false,
            contraction: None,
            fast_math_saved: 0,
            signaling_nans: false,
            rounding_math: false,
            exceptions: false,
            non_call_exceptions: false,
            general_regs_only: false,
            user_interrupts: false,
            suppress_warnings: false,
            everything: false,
            syntax_only: false,
            compiler_extensions: false,
            permissive: None,
            max_nesting_depth: super::DEFAULT_MAX_NESTING_DEPTH,
            cl_warnings: super::ClWarnings::DEFAULT,
            warnings_as_errors: false,
            identity: super::CompilerIdentity::Clang,
            diagnostic_format: super::DiagnosticFormat::Bcc,
            diagnostic_presentation: super::DiagnosticPresentation {
                caret:          true,
                column:         true,
                line_numbers:   true,
                option_names:   true,
                color:          super::DiagnosticColor::Unset,
                msvc_locations: false,
                fix_its:        true,
                parseable:      false,
            },
            warning_options: [super::diagnostics::WarningSettings::DEFAULT;
                super::DiagnosticGroup::COUNT],
        }
        .derive_features()
    }
}

impl Default for CompilerConfiguration {
    fn default() -> Self {
        Self::new(CStandard::C99, ExtensionPolicy::Allow)
    }
}
