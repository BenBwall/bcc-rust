//! [`CompilerConfiguration`] records the target, C revision, extension
//! policy, and independent Microsoft feature flags. Configuration changes
//! recompute which features are accepted and which belong to the selected
//! language mode. Phases query these sets instead of repeating dialect checks.
//!
//! For strict C99, `inline` is native. Most GNU syntax, such as statement
//! expressions, is accepted in every mode; enabling GNU extensions makes it
//! native too, so [`CompilerConfiguration::is_native`] separates a GNU mode
//! from a strict one. [`Feature::origin`] still marks the syntax as non-ISO.
//!
//! Read [`CompilerConfiguration::accepts`] and
//! [`CompilerConfiguration::is_native`], then [`CompilerConfiguration`],
//! [`Feature::origin`], and [`CompilerConfiguration::new`].
//!
//! Files by role:
//! - Language choices: `language.rs`; which modelled compiler's rules each
//!   compiler identity follows: `identity.rs`.
//! - Feature vocabulary and origin: `features.rs`.
//! - Warning groups and severity overrides: `diagnostics.rs`; how the command
//!   line classifies an extension diagnostic: `extension_mapping.rs`.
//! - Construction, option changes, and accessors: `options.rs`.
//! - Feature-policy fixtures: `tests.rs`.
//!
//! C99: translation phases 1-7, §5.1.1.2 paragraph 1, pp. 9-10;
//! PDF pp. 21-22. Extensions: §4 paragraph 6, p. 7; PDF p. 19.
//! Feature availability describes the target contract; implementation status
//! is recorded in language-standards.md.

// Language choices
mod identity;
mod language;

// Feature policy
mod diagnostics;
mod extension_mapping;
mod features;
mod warning_names;

// Construction and accessors
mod options;

// GCC's per-function optimization options
mod optimize;

pub(crate) use diagnostics::{
    DiagnosticColor,
    DiagnosticFormat,
    DiagnosticGroup,
    DiagnosticPresentation,
    GroupMask,
    PragmaClass,
    PragmaExtensionReach,
    WarningOption,
    gcc_integral_argument,
};
pub(crate) use extension_mapping::{
    ClangGroups,
    Coverage,
    ExtensionClass,
    ExtensionGroup,
    ExtensionOptionName,
    GccFiling,
    clang_extension_groups,
};
pub(crate) use features::{
    Feature,
    FeatureOrigin,
};
pub(crate) use identity::RuleSet;
pub(crate) use language::{
    CStandard,
    CompilerIdentity,
    DefaultVisibility,
    ExtensionPolicy,
    FastMathFlags,
    FloatingPointGroup,
    LanguageMode,
    LibraryBuiltins,
    MsvcFeature,
    PreprocessingOption,
    RelaxedFloatingPoint,
};
pub(crate) use optimize::{
    GccIgnored,
    GccOptions,
    floating_options_set,
    gcc_ignored_option,
    read_optimize_list,
};
pub(crate) use warning_names::{
    CL_CODED_WARNINGS,
    ClWarningState,
    ClWarnings,
    clang_has_warning_group,
    clang_knows_warning,
    clang_warning_groups,
    gcc_knows_flag,
    gcc_knows_warning,
};

impl CompilerConfiguration {
    /// One precomputed bit test on hot paths; does not imply implemented
    /// grammar.
    pub(crate) const fn accepts(self, feature: Feature) -> bool {
        self.accepted & feature.bit() != 0
    }

    pub(crate) const fn is_native(self, feature: Feature) -> bool {
        self.native & feature.bit() != 0
    }
}

/// The debug information a unit asks for (`-g`, `-gN`, `-gdwarf-N`).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct DebugOptions {
    pub(crate) level:         crate::ir::DebugLevel,
    /// The DWARF version; `None` leaves the default.
    pub(crate) dwarf_version: Option<u8>,
    /// Whether locations hold columns (`-gno-column-info` clears it).
    pub(crate) columns:       bool,
    /// Whether locations hold the physical file and line, as an editor shows
    /// them, rather than what `#line` presumes: for the explorer, whose reader
    /// looks at the file as written. A debugger wants the presumed place, as
    /// GCC's and Clang's tables give it.
    pub(crate) physical:      bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Language, hosted execution and diagnostic switches are independent compiler options."
)]
pub(crate) struct CompilerConfiguration {
    target: crate::target::Target,
    code_options: crate::target::CodeOptions,
    standard: CStandard,
    gnu: bool,
    /// One bit per `MsvcFeature`, plus
    /// [`MSVC_COMPATIBILITY`](features::MSVC_COMPATIBILITY).
    msvc: u16,
    extension_policy: ExtensionPolicy,
    /// `-pedantic-errors` appeared, whatever came after it: Clang makes its
    /// default-on extension warnings errors then, which `-Wno-pedantic`
    /// does not undo.
    pedantic_errors: bool,
    /// Pedantic diagnostics are errors whenever they are enabled: set by
    /// `-pedantic-errors` and `-Werror=pedantic`, cleared by
    /// `-Wno-error=pedantic`, and kept through `-Wno-pedantic`, so a later
    /// `-Wpedantic` turns them back on as errors, as in GCC and Clang.
    pedantic_as_error: bool,
    /// GCC's `-Werror=pedantic`: `Some(true)` while it makes `-Wpedantic`
    /// diagnostics errors, `Some(false)` once a later `-Wno-error=pedantic`
    /// keeps them warnings, `None` without it. Only the diagnostics bcc
    /// files under `-Wpedantic` for GCC read it.
    werror_pedantic: Option<bool>,
    /// Whether the command line made pedantic warnings errors, kept once a
    /// pragma naming `-Wpedantic` has changed `extension_policy`.
    command_line_pedantic_deny: Option<bool>,
    /// Whether the last of `-Wpedantic`, `-Wno-pedantic` and
    /// `-Werror=pedantic` was `-Wno-pedantic`, which stops the diagnostics
    /// but leaves their error state for a later `-Wpedantic`, as in GCC.
    pedantic_disabled: bool,
    /// Clang's `-pedantic`, apart from `-Wpedantic`
    /// ([`Self::with_pedantic_flag`]).
    pedantic_flag: bool,
    /// How the warning options in argv order classify an extension
    /// diagnostic ([`Self::clang_extension_severity`]).
    extension_mappings: extension_mapping::ExtensionMappings,
    accepted: u128,
    native: u128,
    /// `-Wsystem-headers`: warnings are reported in system headers too.
    system_header_warnings: bool,
    /// The level the command line gives GCC's `-Wimplicit-fallthrough=`,
    /// and a bit for an option of its own having set it
    /// ([`Self::implicit_fallthrough_level`]).
    implicit_fallthrough_level: u8,
    repeated_specifier_warnings: bool,
    source_date_epoch: Option<i64>,
    /// Bit 0: `__DATE__`, `__TIME__` and `__TIMESTAMP__` all spell `"1"`,
    /// whatever `source_date_epoch` says, as `cl`'s and clang-cl's `/Brepro`
    /// make them (Clang's `-init-datetime-macros=literalone`). Bit 1:
    /// `-undef`, under which only the standard macros are predefined
    /// ([`CompilerConfiguration::standard_macros_only`]).
    predefined_macro_flags: u8,
    hosted: bool,
    /// The pair [`Self::optimization`] returns, in bits 0 and 1 of one
    /// byte, which keeps the configuration small enough to pass by value.
    optimization: u8,
    /// [`INLINE_NONE`] (`-fno-inline`: no function is to be inlined, which
    /// defines `__NO_INLINE__` at every level) and [`INLINE_LIBRARY`] (the
    /// unit is a C library whose external functions a program may replace,
    /// [`Self::interposable_library`]), in one byte.
    inlining: u8,
    /// `-fstrict-flex-arrays=N` ([`Self::strict_flex_arrays`]).
    strict_flex_arrays: u8,
    /// What `-g` asks for; `None` without it, or where the back end writes
    /// no debug information.
    debug_info: Option<DebugOptions>,
    /// Five switches in one byte, to keep the configuration small:
    /// [`STACK_LOCALS`], [`FLUSHES_DENORMALS_IN_MAIN`], [`FATAL_ERRORS`],
    /// [`NO_INLINE_CFI`] and [`CF_CHECK`].
    switches: u8,
    gnu89_inline: Option<bool>,
    /// Whether plain `char` is signed, overriding the target's choice, as
    /// `-fsigned-char` and `-funsigned-char` do.
    char_signed: Option<bool>,
    /// `-fshort-wchar`: `wchar_t` is `unsigned short` whatever the target's.
    short_wchar: bool,
    /// `-fshort-enums`: enumerations take the smallest type their range
    /// fits.
    short_enums: bool,
    /// `-ffloatn-types` or `-fno-floatn-types`, over the identity's default.
    interchange_float_types: Option<bool>,
    /// `-ftrigraphs` or `-fno-trigraphs`, over the mode's default.
    trigraphs: Option<bool>,
    /// `$` may appear in identifiers (`-f[no-]dollars-in-identifiers`).
    dollar_identifiers: bool,
    /// `-fwrapv` is on: signed integer overflow wraps, unless `-ftrapv`
    /// came after it.
    wrapv: bool,
    /// `-ftrapv` is on: signed integer overflow traps, unless `-fwrapv`
    /// came after it.
    trapv: bool,
    /// `-ftrapv` came after `-fwrapv`, deciding when both are on.
    trapv_last: bool,
    /// Every structure is packed and `#pragma pack` ignored (`-fpack-struct`
    /// without a value).
    pack_structures: bool,
    /// The bit-field layout of records that ask for none (`-mms-bitfields`
    /// true, `-mno-ms-bitfields` false); `None` keeps the target's.
    ms_bitfields: Option<bool>,
    /// GCC's `-fsso-struct=big-endian`: records that name no scalar storage
    /// order are big-endian.
    big_endian_records: bool,
    /// GCC's `-funsigned-bitfields`: bit-fields of a plain integer type are
    /// unsigned ([`CompilerConfiguration::unsigned_bit_fields`]).
    unsigned_bit_fields: bool,
    /// The visibility of definitions that name none (`-fvisibility=`).
    default_visibility: DefaultVisibility,
    /// One bit per [`RelaxedFloatingPoint`] option in effect.
    relaxed_floating_point: u16,
    /// One bit per [`RelaxedFloatingPoint`] option given in either form.
    given_floating_point: u16,
    /// The floating-point aspects the command line's options set, one bit
    /// per aspect `configuration/optimize.rs` reads (`floating_aspects`),
    /// which GCC sets again after an `optimize` list's level resets them.
    explicit_floating: u32,
    /// The last of `-ffast-math` and `-fno-fast-math` (bit 0) or of
    /// `-funsafe-math-optimizations` and its `-fno-` form (bit 1) gives the
    /// semantics up; GCC's driver, which drops an option a later negation
    /// cancels, links `crtfastmath.o` if either does.
    fast_math_given: u8,
    /// The `-ffp-contract=` in effect, if any
    /// ([`CompilerConfiguration::fast_math_flags`]).
    contraction: Option<FpContract>,
    /// `-fexcess-precision=standard` was given last, which keeps GCC from
    /// defining `__FAST_MATH__`; bcc evaluates in each type's own format
    /// either way.
    standard_excess_precision: bool,
    /// What the last `-ffast-math` turned off, kept so that a later
    /// `-fno-fast-math` gives it back: GCC's driver drops a `-ffast-math`
    /// its negation cancels. Bit 0: a save is held; bit 1: signaling NaNs;
    /// bit 2: standard excess precision, each as it would stand without
    /// the `-ffast-math`, so as explicit options after it set it; bit 3:
    /// rounding math.
    fast_math_saved: u8,
    /// Signaling NaNs are to be kept apart from quiet ones
    /// (`-fsignaling-nans`).
    signaling_nans: bool,
    /// The program may run under any rounding mode (`-frounding-math`).
    rounding_math: bool,
    /// Cleanups run while an exception or forced unwind passes through a
    /// frame (`-fexceptions`).
    exceptions: bool,
    /// An instruction that may trap may also unwind
    /// (`-fnon-call-exceptions`), which implies `-fexceptions`.
    non_call_exceptions: bool,
    /// `-mgeneral-regs-only`.
    general_regs_only: bool,
    /// `-muintr`.
    user_interrupts: bool,
    /// The structure packing in effect before any `#pragma pack`, and that
    /// `#pragma pack()` restores (`-fpack-struct=N`, `cl /ZpN`); 0 for
    /// none.
    default_pack: u32,
    suppress_warnings: bool,
    /// Under `-fsyntax-only`, no code will be generated.
    syntax_only: bool,
    /// A language mode keeps the extensions GCC's and Clang's drivers keep in
    /// it, which `-std=c99` does not turn off. See
    /// [`CompilerConfiguration::with_compiler_extensions`].
    compiler_extensions: bool,
    /// The last of `-fpermissive` (GCC's permerrors are warnings) and
    /// `-fno-permissive` (GCC's C89 permerror warnings are errors too), if
    /// either was given ([`CompilerConfiguration::permerror_default`]).
    permissive: Option<bool>,
    warnings_as_errors: bool,
    /// Clang's `-Weverything` is in effect: a warning no option has set is
    /// on.
    everything: bool,
    /// `-ferror-limit=N` or `-fmax-errors=N`: how many errors are reported
    /// before the compilation stops; 0 for no limit, the library's default
    /// ([`CompilerConfiguration::error_stop`]).
    error_limit: u32,
    /// The compiler the identity macros claim.
    identity: CompilerIdentity,
    diagnostic_format: DiagnosticFormat,
    diagnostic_presentation: DiagnosticPresentation,
    /// Most recursive grammar productions active at once; see
    /// [`DEFAULT_MAX_NESTING_DEPTH`].
    max_nesting_depth: u32,
    warning_options: [diagnostics::WarningSettings; DiagnosticGroup::COUNT],
    /// `cl`'s warning level and numbered warnings, which its
    /// `#pragma warning` reads and changes.
    cl_warnings: ClWarnings,
}

/// Default ceiling on the recursive grammar productions active at once:
/// every nested expression operand, statement, block, declarator, initializer
/// brace and specifier body counts one level, so one source nesting level
/// costs one to three. 2^18 levels accept nesting far deeper than GCC or
/// Clang compile on their default stacks. The archived stack measurements
/// (`docs/research/parser-reserved-stack.md`) are below 1 KiB per level in
/// release and 8 KiB in debug, so the limit is reached long before the
/// reserved 100 GiB compilation stack is exhausted: deep input gets a
/// diagnostic instead of a stack overflow.
///
/// C99: §5.2.4.1, pp. 20-21; PDF pp. 32-33 requires at least 63 nesting
/// levels of parenthesized expressions, 127 of blocks, and 12 declarator
/// derivations; footnote 13 asks implementations to avoid fixed limits, so
/// the limit is configurable (`--max-nesting-depth`).
pub(crate) const DEFAULT_MAX_NESTING_DEPTH: u32 = 1 << 18;

/// Every named local object lives in memory, as GCC and Clang keep them at
/// `-O0`, so a debugger reads and sets its current value; in
/// [`CompilerConfiguration`]'s switches byte, as are the next four.
const STACK_LOCALS: u8 = 1;
/// `main` makes the processor flush subnormal results and operands to zero
/// when it starts, as Intel's icx makes an optimized `main` do under its
/// `fast` models.
const FLUSHES_DENORMALS_IN_MAIN: u8 = 2;
/// `-Wfatal-errors`: GCC stops at the first error it reports.
const FATAL_ERRORS: u8 = 4;
/// Inline assembly cannot write `.cfi_*` directives: `-fno-dwarf2-cfi-asm` or
/// the in-process object writer
/// ([`CompilerConfiguration::inline_cfi_directives`]).
const NO_INLINE_CFI: u8 = 8;
/// GCC's `-fcf-protection=check`, which only `__CET__` shows outside
/// link-time optimization ([`CompilerConfiguration::cf_check`]).
const CF_CHECK: u8 = 16;

/// `-fno-inline`, in [`CompilerConfiguration`]'s inlining byte.
const INLINE_NONE: u8 = 1;
/// The unit is an interposable C library
/// ([`CompilerConfiguration::with_interposable_library`]).
const INLINE_LIBRARY: u8 = 2;

/// What `-ffp-contract=` permits.
/// C99: §6.5 paragraph 8, p. 68; PDF p. 80 (a floating expression may be
/// contracted); §7.12.2, p. 215; PDF p. 227 (`FP_CONTRACT`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FpContract {
    /// `off`: no contraction.
    Off,
    /// `on`: contraction within an expression, which bcc leaves undone.
    On,
    /// `fast`: contraction anywhere, which the LLVM back end may make.
    Fast,
    /// Clang's `fast-honor-pragmas`: as `fast`, but not where
    /// `#pragma STDC FP_CONTRACT` asks otherwise.
    FastHonorPragmas,
}

/// What a translation unit's floating-point pragmas take away from every
/// floating operation of it, as bcc carries them out unit-wide
/// ([`CompilerConfiguration::contract_flags`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "One flag per pragma setting, each independent."
)]
pub(crate) struct FpPragmas {
    /// `#pragma STDC FP_CONTRACT ON` or `OFF`, which only
    /// `-ffp-contract=fast-honor-pragmas` honours.
    pub(crate) stdc_contract:    bool,
    /// `#pragma clang fp contract(on|off)`, honoured whatever the options.
    pub(crate) no_contraction:   bool,
    /// `#pragma clang fp reassociate(off)`.
    pub(crate) no_reassociation: bool,
    /// `#pragma clang fp reciprocal(off)`.
    pub(crate) no_reciprocals:   bool,
}

impl FpPragmas {
    /// No such pragma.
    pub(crate) const NONE: Self = Self {
        stdc_contract:    false,
        no_contraction:   false,
        no_reassociation: false,
        no_reciprocals:   false,
    };
}

/// Where an error limit ([`CompilerConfiguration::error_stop`]) ends the
/// compilation, counting errors as they are reported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ErrorStop {
    /// The limit as the command line gave it.
    pub(crate) limit:          usize,
    /// The error, counted from 1, at which the compilation stops: nothing
    /// after it is reported.
    pub(crate) stopping_error: usize,
    /// Clang's rule: that error is replaced by the fatal error saying so,
    /// rather than reported (GCC's rule) and followed by a note.
    pub(crate) replaced:       bool,
}

impl ErrorStop {
    /// How many errors the phases may queue before they stop early: twice
    /// the stopping error, so that errors folded into others at one place
    /// ([`crate::diagnostics::DiagnosticReporter`]) still leave the reporter
    /// enough to reach it, and those a parser's lookahead reports a little
    /// out of order still sort before it.
    pub(crate) const fn queued_errors(self) -> usize {
        self.stopping_error.saturating_mul(2)
    }
}

// Tests
#[cfg(test)]
mod tests;
