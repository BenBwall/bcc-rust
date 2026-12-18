//! How the command line's warning options classify an extension diagnostic:
//! Clang's mapping, which its options set diagnostic by diagnostic in argv
//! order, and GCC's classification of `-Wpedantic`.
//!
//! C99: §4 paragraph 6, p. 7; PDF p. 19 permits extensions; §5.1.1.3
//! paragraph 1, p. 11; PDF p. 23 leaves the form and severity of their
//! diagnostics to the implementation.

use super::CompilerConfiguration;
use crate::translation_phases::ErrorSeverity;

impl CompilerConfiguration {
    /// The severity Clang gives an extension diagnostic of `class` under the
    /// command line's options, `None` where it reports nothing, as
    /// `DiagnosticIDs::getDiagnosticSeverity` computes it: the diagnostic's
    /// mapping (its default unless an option set it), raised to `-pedantic`'s
    /// or `-pedantic-errors`' level unless an option turned it off, and only
    /// to a warning after `-Wno-error=` named it; then `-w` silences it,
    /// as it silences every diagnostic that is not an error by default, and
    /// `-Werror` makes a warning an error unless `-Wno-error=` named it.
    /// Clang 23, `DiagnosticIDs.cpp`, `Warnings.cpp` and `Diagnostic.cpp`
    /// (`setDiagnosticGroupWarningAsError`).
    pub(crate) fn clang_extension_severity(self, class: ExtensionClass) -> Option<ErrorSeverity> {
        let mapping = self.extension_mappings.mapping(class);
        let no_werror = self.extension_mappings.no_werror(class);
        let mut level = match mapping {
            | Some(level) => level,
            | None if class.by_default() || self.everything => Level::Warning,
            | None => Level::Ignored,
        };
        // `-pedantic` raises extensions, not compatibility warnings.
        if mapping != Some(Level::Ignored) && class != ExtensionClass::PreC2yCompat {
            // A configuration whose policy no option set, as the explorer and
            // the library's callers build one, reads it as `-pedantic` or
            // `-pedantic-errors`; on the command line it says no more than
            // they and the options mapping the class do.
            let policy = match (mapping, self.extension_policy) {
                | (None, super::ExtensionPolicy::Deny) => Level::Error,
                | (None, super::ExtensionPolicy::Warn) => Level::Warning,
                | _ => Level::Ignored,
            };
            let behavior = if self.pedantic_errors {
                Level::Error
            } else if self.pedantic_flag {
                Level::Warning
            } else {
                Level::Ignored
            }
            .max(policy);
            level = level.max(if no_werror {
                behavior.min(Level::Warning)
            } else {
                behavior
            });
        }
        match level {
            | Level::Ignored => None,
            | _ if self.suppress_warnings => None,
            | Level::Warning if self.warnings_as_errors && !no_werror => Some(ErrorSeverity::Error),
            | Level::Warning => Some(ErrorSeverity::Warning),
            | Level::Error => Some(ErrorSeverity::Error),
        }
    }

    /// GCC's severity for one of its pedantic warnings (a `pedwarn`), filed
    /// as `filing` says under `group`, where `enabled` says whether the
    /// extension policy enables it: `-w` silences it before anything else
    /// can make it an error; `-pedantic-errors` makes it an error, as
    /// `-Werror` does; and under `-Wpedantic` the last of
    /// `-pedantic-errors`, `-Werror=pedantic` and `-Wno-error=pedantic`
    /// classifies it in the end, the first two as an error and the last as
    /// a warning, which outranks both. `-Werror=pedantic` also enables it.
    /// One filed under an option of its own is that option's
    /// ([`Self::gcc_own_option_severity`]); one filed under no option takes
    /// neither classification.
    /// GCC 14, `diagnostic.cc` (`diagnostic_report_diagnostic`), `opts.cc`
    /// (`OPT_pedantic_errors`) and `c-errors.cc` (`pedwarn_c90`).
    pub(crate) fn gcc_pedantic_severity(
        self,
        enabled: bool,
        filing: GccFiling,
        group: ExtensionGroup,
    ) -> Option<ErrorSeverity> {
        let pedantic = enabled || self.werror_pedantic().is_some();
        if self.suppress_warnings {
            return None;
        }
        if group != ExtensionGroup::Pedantic {
            return self.gcc_own_option_severity(pedantic, filing, group, (false, None));
        }
        if !pedantic {
            return None;
        }
        // A policy no option set reads as `-pedantic-errors`, as for Clang.
        let promoted = self.pedantic_errors
            || self.extension_policy == super::ExtensionPolicy::Deny
            || self.warnings_as_errors;
        let error = match (filing, self.extension_mappings.gcc_pedantic) {
            | (GccFiling::Pedantic, Some(level)) => level == Level::Error,
            | _ => promoted,
        };
        Some(if error {
            ErrorSeverity::Error
        } else {
            ErrorSeverity::Warning
        })
    }

    /// GCC's severity for a warning filed under an option of its own,
    /// `group`, where `pedantic` says whether `-Wpedantic` is in force. The
    /// option's `-W`, `-Wno-` and `-Werror=` forms enable it or turn it
    /// off, the last of them winning, and only `-Wpedantic`'s own state
    /// decides when none appeared: `-Wpedantic` enables an option it holds
    /// ([`ExtensionGroup::gcc_enabled_by_pedantic`]), and `-pedantic`
    /// reports what GCC files under the others before C99 (`pedwarn_c90`),
    /// the only place bcc reports them. The option's preprocessor warnings
    /// also need `-Wpedantic` (`CPP_PEDANTIC`). A pedantic warning is an
    /// error under `-pedantic-errors`, which makes nothing else one;
    /// `-Werror` makes a warning an error; and then the last of the
    /// option's `-Werror=` and `-Wno-error=` forms classifies it, with a
    /// `-Werror=pedantic` or `-pedantic-errors` that came before any of its
    /// `-W`, `-Wno-` and `-Werror=` forms classifying an option `-Wpedantic`
    /// holds as an error ([`ExtensionMappings::with_option`]).
    ///
    /// `pragmas` is what `#pragma GCC diagnostic` made of the option before
    /// the diagnostic: whether a `warning` or `error` turned it on, which
    /// lasts, and the class the latest one in force gave it, which outranks
    /// the command line's. Once its pragmas are popped, an option the
    /// command line turned off is silent again, though its variable stays
    /// on (`diagnostic_classify_diagnostic` records the command line's
    /// state for the `pop`).
    /// GCC 14, `c-errors.cc` (`pedwarn_c90`), `opts-common.cc`
    /// (`control_warning_option`), the `LangEnabledBy` entries of `c.opt`,
    /// `libcpp/macro.cc` (`_cpp_save_parameter` and its callers) and
    /// `diagnostic.cc` (`diagnostic_context::diagnostic_enabled`).
    pub(crate) fn gcc_own_option_severity(
        self,
        pedantic: bool,
        filing: GccFiling,
        group: ExtensionGroup,
        pragmas: (bool, Option<super::PragmaClass>),
    ) -> Option<ErrorSeverity> {
        use super::PragmaClass;
        let option = self.extension_mappings.gcc_option(group);
        let (raised, pragma) = pragmas;
        let enabled = match (raised, pragma, option.enabled) {
            | (true, None, Some(false)) => Some(false),
            | (true, ..) => Some(true),
            | (false, _, enabled) => enabled,
        };
        if self.suppress_warnings
            || !enabled.unwrap_or(pedantic)
            || (group == ExtensionGroup::VariadicMacros && !pedantic)
        {
            return None;
        }
        // `pedwarn_c90` issues a plain warning for an option a `-W` form
        // enabled without `-Wpedantic`.
        let pedwarn = pedantic || filing != GccFiling::Unclassified;
        let pedantic_errors =
            self.pedantic_errors || self.extension_policy == super::ExtensionPolicy::Deny;
        let class = match pragma {
            | Some(PragmaClass::Ignored) => return None,
            | Some(PragmaClass::Warning) => Some(Level::Warning),
            | Some(PragmaClass::Error) => Some(Level::Error),
            | None => option.class,
        };
        let error = match class {
            | Some(level) => level == Level::Error,
            | None => (pedwarn && pedantic_errors) || self.warnings_as_errors,
        };
        Some(if error {
            ErrorSeverity::Error
        } else {
            ErrorSeverity::Warning
        })
    }

    /// `-pedantic` itself, as Clang reads it apart from `-Wpedantic`: it
    /// raises every extension diagnostic no option has turned off to a
    /// warning, wherever it appears (`ProcessWarningOptions`). It does not
    /// change [`Self::extension_policy`], which `-Wpedantic` sets too.
    pub(crate) const fn with_pedantic_flag(mut self) -> Self {
        self.pedantic_flag = true;
        self
    }

    /// Records a warning option at its argv position in Clang's mapping of
    /// the extension diagnostics it reaches; see [`ExtensionMappings`].
    pub(crate) const fn with_extension_option(
        mut self,
        option: ExtensionOptionName,
        setting: super::WarningOption,
    ) -> Self {
        self.extension_mappings = self.extension_mappings.with_option(option, setting);
        self
    }
}

/// Where GCC files a pedantic warning, which decides the options that reach
/// it ([`CompilerConfiguration::gcc_pedantic_severity`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GccFiling {
    /// Under `-Wpedantic`, as its C front end files most of them.
    Pedantic,
    /// Under an option of its own that `-Wpedantic` enables and classifies,
    /// such as `-Wpointer-arith` ([`super::Feature::gcc_filing`]).
    Enabled,
    /// Under no option, or one that `-Wpedantic` does not classify, such as
    /// `-Wlong-long`, `-Wdeclaration-after-statement` and `-Wvla`, which
    /// `-pedantic` enables before C99 (`pedwarn_c90` in `c-errors.cc`)
    /// ([`super::Feature::gcc_filing`]).
    Unclassified,
    /// By its preprocessor, which files its pedantic warnings under options
    /// of their own or none, which bcc does not model one by one: what bcc's
    /// preprocessor reports, before the parser starts, keeps the extension
    /// policy's severity.
    Preprocessor,
}

/// The extension diagnostics bcc reports under the extension policy, by the
/// warning options that reach them in Clang. `-Wpedantic` holds the
/// extensions Clang reports only on request (`InferPedantic` in
/// `ClangDiagnosticsEmitter.cpp`); a later revision's syntax is also in that
/// revision's group (`-Wc11-extensions`, `-Wc23-extensions`). What Clang
/// warns of by default, such as a label at the end of a block before C23, is
/// in its own group alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ExtensionClass {
    /// In `-Wpedantic` alone, as far as bcc models it: GNU and MSVC syntax,
    /// C99's before C99, and `#warning` before C23.
    Pedantic,
    /// In `-Wpedantic` and `-Wc11-extensions`.
    C11,
    /// In `-Wpedantic` and `-Wc23-extensions`.
    C23,
    /// In `-Wpedantic` and `-Wc2y-extensions`: syntax C2y adds (`_Countof`,
    /// a type operand of `_Generic`, a declaration in an `if` or `switch`,
    /// case ranges, `0o` prefixes) and the GNU syntax Clang 23 files there
    /// as C2y's (imaginary constants, `__COUNTER__`).
    C2y,
    /// An omitted variadic argument before C23 (`ext_c_missing_varargs_arg`):
    /// in `-Wpedantic` and `-Wvariadic-macro-arguments-omitted`, which
    /// `-Wc23-extensions`, `-Wgnu-zero-variadic-macro-arguments` (and so
    /// `-Wgnu`), `-Wpre-c23-compat` and `-Wc++20-extensions` hold.
    OmittedVariadicArguments,
    /// Variadic macros before C99 or named (`ext_variadic_macro` and
    /// `ext_named_variadic_macro`): in `-Wpedantic` and `-Wvariadic-macros`.
    VariadicMacros,
    /// A warning by default, in `-Wvariadic-macros` alone: `__VA_OPT__`
    /// outside a variadic macro (`ext_pp_bad_vaopt_use`, an `ExtWarn`).
    VariadicMacrosByDefault,
    /// A warning by default, in `-Wc23-extensions` alone.
    C23ByDefault,
    /// A warning by default, in `-Wtypedef-redefinition` alone: a typedef
    /// redefinition before C11 (`ext_redefinition_of_typedef`, an `ExtWarn`).
    TypedefRedefinition,
    /// A warning by default, in no group bcc models.
    ByDefault,
    /// Off by default and in `-Wpre-c2y-compat` alone, which `-pedantic`
    /// does not reach: C2y syntax in C2y, which earlier revisions lack
    /// (`warn_c2y_compat_*`, plain warnings rather than extensions).
    PreC2yCompat,
}

impl ExtensionClass {
    const ALL: [Self; 11] = [
        Self::Pedantic,
        Self::C11,
        Self::C23,
        Self::C2y,
        Self::OmittedVariadicArguments,
        Self::VariadicMacros,
        Self::VariadicMacrosByDefault,
        Self::C23ByDefault,
        Self::TypedefRedefinition,
        Self::ByDefault,
        Self::PreC2yCompat,
    ];

    /// Whether Clang warns of the class's diagnostics by default.
    const fn by_default(self) -> bool {
        matches!(
            self,
            Self::VariadicMacrosByDefault
                | Self::C23ByDefault
                | Self::TypedefRedefinition
                | Self::ByDefault
        )
    }

    /// The group Clang's tag names after a diagnostic of the class
    /// (`printDiagnosticOptions` in `TextDiagnosticPrinter.cpp`): its own
    /// group where bcc models it, and otherwise `-Wpedantic`, which names
    /// the extensions in no group.
    pub(crate) const fn clang_group(self) -> ExtensionGroup {
        match self {
            | Self::C11 => ExtensionGroup::C11Extensions,
            | Self::C23 | Self::C23ByDefault => ExtensionGroup::C23Extensions,
            | Self::C2y => ExtensionGroup::C2yExtensions,
            | Self::OmittedVariadicArguments => ExtensionGroup::VariadicMacroArgumentsOmitted,
            | Self::VariadicMacros | Self::VariadicMacrosByDefault =>
                ExtensionGroup::VariadicMacros,
            | Self::TypedefRedefinition => ExtensionGroup::TypedefRedefinition,
            | Self::PreC2yCompat => ExtensionGroup::PreC2yCompat,
            | Self::Pedantic | Self::ByDefault => ExtensionGroup::Pedantic,
        }
    }

    /// The class of an extension diagnostic of syntax from `origin`, of
    /// `feature` where the caller names it, which Clang warns of by default
    /// when `by_default` is set.
    pub(crate) const fn of(
        origin: super::FeatureOrigin,
        feature: Option<super::Feature>,
        by_default: bool,
    ) -> Self {
        use super::{
            CStandard,
            FeatureOrigin,
        };
        match feature {
            // `ext_redefinition_of_typedef`, which Clang warns of by default.
            | Some(super::Feature::TypedefRedefinition) => return Self::TypedefRedefinition,
            | Some(super::Feature::OmittedVariadicArguments) =>
                return Self::OmittedVariadicArguments,
            | Some(super::Feature::VariadicMacros | super::Feature::NamedVariadicMacros)
                if !by_default =>
                return Self::VariadicMacros,
            // `ext_pp_warning_directive`, in no group.
            | Some(super::Feature::WarningDirective) if by_default => return Self::ByDefault,
            | Some(super::Feature::WarningDirective) => return Self::Pedantic,
            // GNU syntax C2y adopted, which Clang 23 files as C2y's
            // (`ext_counter`; an imaginary constant is too, which
            // `Context::report_extension` tells from the complex integer
            // types bcc gates with it).
            | Some(super::Feature::Counter) if !by_default => return Self::C2y,
            | _ => {},
        }
        match origin {
            | FeatureOrigin::Standard(CStandard::C23) if by_default => Self::C23ByDefault,
            | _ if by_default => Self::ByDefault,
            | FeatureOrigin::Standard(CStandard::C23) => Self::C23,
            | FeatureOrigin::Standard(CStandard::C2y) => Self::C2y,
            | FeatureOrigin::Standard(CStandard::C11) => Self::C11,
            | _ => Self::Pedantic,
        }
    }
}

/// The warning option an extension diagnostic's tag names: the group its
/// compiler files it under where bcc models that group
/// ([`ExtensionClass::clang_group`], [`super::Feature::gcc_group`]), and
/// otherwise `-Wpedantic`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ExtensionGroup {
    Pedantic,
    C11Extensions,
    C23Extensions,
    TypedefRedefinition,
    /// GCC's `-Wpointer-arith`.
    PointerArith,
    /// GCC's `-Wlong-long`.
    LongLong,
    /// GCC's `-Wdeclaration-after-statement`.
    DeclarationAfterStatement,
    /// GCC's `-Wvla`.
    Vla,
    /// GCC's and Clang's `-Wvariadic-macros`.
    VariadicMacros,
    /// Clang's `-Wvariadic-macro-arguments-omitted`.
    VariadicMacroArgumentsOmitted,
    /// GCC 15's `-Wc23-c2y-compat`, which bcc files only C2y's named
    /// `break` and `continue` under (`pedwarn_c23` in GCC 15's
    /// `c-errors.cc`); GCC files other C2y syntax there too.
    C23C2yCompat,
    /// Clang's `-Wc2y-extensions`.
    C2yExtensions,
    /// Clang's `-Wpre-c2y-compat`.
    PreC2yCompat,
}

impl ExtensionGroup {
    const ALL: [Self; 13] = [
        Self::Pedantic,
        Self::C11Extensions,
        Self::C23Extensions,
        Self::TypedefRedefinition,
        Self::PointerArith,
        Self::LongLong,
        Self::DeclarationAfterStatement,
        Self::Vla,
        Self::VariadicMacros,
        Self::VariadicMacroArgumentsOmitted,
        Self::C23C2yCompat,
        Self::C2yExtensions,
        Self::PreC2yCompat,
    ];
    const COUNT: usize = Self::ALL.len();

    /// Whether GCC reports the group's diagnostics inside `__extension__`
    /// when the option itself is on: `-Wvla` and
    /// `-Wdeclaration-after-statement`, whose reports `pedwarn_c90` makes
    /// for an option that is on before it asks `pedantic`. `__extension__`
    /// clears `pedantic` and, with it, `-Wpointer-arith`, `-Wlong-long` and
    /// the others `disable_extension_diagnostics` names in `c-parser.cc`,
    /// but neither of these two, so only what `-pedantic` alone asked of
    /// them is silent there.
    /// GNU extension: GCC manual, "Alternate Keywords".
    pub(crate) const fn gcc_outlasts_extension(self) -> bool {
        // `pedwarn_c23` reports under `-Wc23-c2y-compat` in every mode once
        // the option is on by its own name, as `pedwarn_c90` does for these.
        matches!(
            self,
            Self::Vla | Self::DeclarationAfterStatement | Self::C23C2yCompat
        )
    }

    /// Whether GCC's `-Wpedantic` enables and classifies the group, which is
    /// one of GCC's own options (`LangEnabledBy (C ObjC C++ ObjC++,
    /// Wpedantic)` in GCC 14's `c.opt`): `-Wpointer-arith` and
    /// `-Wvariadic-macros`, and none of `-Wlong-long`,
    /// `-Wdeclaration-after-statement` and `-Wvla`.
    pub(crate) const fn gcc_enabled_by_pedantic(self) -> bool {
        matches!(self, Self::PointerArith | Self::VariadicMacros)
    }

    /// The group's name, without `-W`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Pedantic => "pedantic",
            | Self::C11Extensions => "c11-extensions",
            | Self::C23Extensions => "c23-extensions",
            | Self::TypedefRedefinition => "typedef-redefinition",
            | Self::PointerArith => "pointer-arith",
            | Self::LongLong => "long-long",
            | Self::DeclarationAfterStatement => "declaration-after-statement",
            | Self::Vla => "vla",
            | Self::VariadicMacros => "variadic-macros",
            | Self::VariadicMacroArgumentsOmitted => "variadic-macro-arguments-omitted",
            | Self::C23C2yCompat => "c23-c2y-compat",
            | Self::C2yExtensions => "c2y-extensions",
            | Self::PreC2yCompat => "pre-c2y-compat",
        }
    }
}

/// The warning options that set Clang's mapping of extension diagnostics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ExtensionOptionName {
    /// `-Wpedantic` and its `-Wno-`, `-Werror=` and `-Wno-error=` forms.
    Pedantic,
    C11Extensions,
    C23Extensions,
    /// Clang's `-Wc2y-extensions`.
    C2yExtensions,
    /// Clang's `-Wpre-c2y-compat`.
    PreC2yCompat,
    TypedefRedefinition,
    /// The groups that hold `-Wvariadic-macro-arguments-omitted` and
    /// nothing else bcc models: itself, `-Wgnu`,
    /// `-Wgnu-zero-variadic-macro-arguments`, `-Wpre-c23-compat` (with its
    /// `-pedantic` form and their `c2x` spellings) and `-Wc++20-extensions`
    /// (`c++2a`). Clang 23, `DiagnosticGroups.td`.
    VariadicMacroArgumentsOmitted,
    /// The option of that name of a group that holds diagnostics under its
    /// own name, which no other option bcc models holds: GCC's
    /// `-Wpointer-arith`, `-Wlong-long`, `-Wdeclaration-after-statement` and
    /// `-Wvla`, which only GCC's rules file diagnostics under
    /// ([`super::Feature::gcc_group`]), and `-Wvariadic-macros`, which both
    /// compilers' rules do.
    Group(ExtensionGroup),
    /// `-Wno-everything`, which turns every diagnostic off.
    Everything,
    /// `-pedantic-errors`, which GCC also reads as `-Werror=pedantic`.
    PedanticErrors,
}

impl ExtensionOptionName {
    /// The option a `-W` group name, without `-W`, sets only the mapping of
    /// extension diagnostics through, for the names bcc has no warning group
    /// for, and whether the name is that of the group bcc models rather
    /// than of one that holds it and more ([`Self::coverage`]).
    pub(crate) fn parse(name: &str) -> Option<(Self, bool)> {
        Some(match name {
            | "typedef-redefinition" => (Self::TypedefRedefinition, true),
            | "c2y-extensions" => (Self::C2yExtensions, false),
            | "pre-c2y-compat" => (Self::PreC2yCompat, false),
            | "variadic-macro-arguments-omitted" => (Self::VariadicMacroArgumentsOmitted, true),
            // Groups that hold diagnostics bcc reports under `-Wpedantic`
            // alone, such as the comma `, ## __VA_ARGS__` pastes.
            | "gnu-zero-variadic-macro-arguments"
            | "gnu"
            | "pre-c23-compat"
            | "pre-c2x-compat"
            | "pre-c23-compat-pedantic"
            | "pre-c2x-compat-pedantic"
            | "c++20-extensions"
            | "c++2a-extensions" => (Self::VariadicMacroArgumentsOmitted, false),
            | "long-long" => (Self::Group(ExtensionGroup::LongLong), true),
            | "declaration-after-statement" =>
                (Self::Group(ExtensionGroup::DeclarationAfterStatement), true),
            | "vla" => (Self::Group(ExtensionGroup::Vla), true),
            | "variadic-macros" => (Self::Group(ExtensionGroup::VariadicMacros), true),
            | "pointer-arith" => (Self::Group(ExtensionGroup::PointerArith), true),
            | "c23-c2y-compat" => (Self::Group(ExtensionGroup::C23C2yCompat), true),
            | _ => return None,
        })
    }

    /// How much of the option's group bcc models under Clang's rules
    /// (`clang`) or GCC's, given what [`Self::parse`] said of its name.
    /// Under Clang's rules GCC's own options model nothing, and a group that
    /// holds more than the one bcc models only part of it. Under GCC's
    /// rules only GCC's own options model anything, and of `-Wlong-long`
    /// and `-Wvla` only part: GCC's `-Wlong-long` also warns of `long long`
    /// in C99 and later, and its `-Wvla` of an array whose bound is a
    /// `const` object or a constant that is no integer constant expression,
    /// which bcc does not.
    pub(crate) const fn coverage(self, whole: bool, clang: bool) -> Coverage {
        match self {
            | Self::Group(ExtensionGroup::VariadicMacros) => Coverage::Whole,
            | Self::Group(_) if clang => Coverage::Nothing,
            | Self::Group(
                ExtensionGroup::PointerArith | ExtensionGroup::DeclarationAfterStatement,
            ) => Coverage::Whole,
            | Self::Group(_) => Coverage::Part,
            | _ if !clang => Coverage::Nothing,
            | _ if whole => Coverage::Whole,
            | _ => Coverage::Part,
        }
    }

    /// Whether the option reaches the diagnostics of `class`.
    const fn reaches(self, class: ExtensionClass) -> bool {
        match self {
            | Self::Pedantic => matches!(
                class,
                ExtensionClass::Pedantic
                    | ExtensionClass::C11
                    | ExtensionClass::C23
                    | ExtensionClass::C2y
                    | ExtensionClass::OmittedVariadicArguments
                    | ExtensionClass::VariadicMacros
            ),
            | Self::C11Extensions => matches!(class, ExtensionClass::C11),
            | Self::C2yExtensions => matches!(class, ExtensionClass::C2y),
            | Self::PreC2yCompat => matches!(class, ExtensionClass::PreC2yCompat),
            | Self::C23Extensions => matches!(
                class,
                ExtensionClass::C23
                    | ExtensionClass::C23ByDefault
                    | ExtensionClass::OmittedVariadicArguments
            ),
            | Self::TypedefRedefinition => matches!(class, ExtensionClass::TypedefRedefinition),
            | Self::VariadicMacroArgumentsOmitted =>
                matches!(class, ExtensionClass::OmittedVariadicArguments),
            | Self::Group(ExtensionGroup::VariadicMacros) => matches!(
                class,
                ExtensionClass::VariadicMacros | ExtensionClass::VariadicMacrosByDefault
            ),
            | Self::Everything => true,
            | Self::PedanticErrors | Self::Group(_) => false,
        }
    }
}

/// How much of a warning option's group bcc models under one compiler's
/// rules ([`ExtensionOptionName::coverage`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Coverage {
    /// Every diagnostic of the group that bcc can report.
    Whole,
    /// Some of them; the option reaches those alone.
    Part,
    /// None of them: the option does nothing.
    Nothing,
}

/// A diagnostic's level in Clang's mapping, ordered as it compares them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Level {
    Ignored,
    Warning,
    Error,
}

/// Clang's mapping of each [`ExtensionClass`], one byte each: the level an
/// option set (bits 0-1: 0 for none, which leaves the default, then
/// [`Level`] plus one) and whether `-Wno-error=` named it (bit 2), which
/// no later option clears. `-WX` maps X's diagnostics to a warning, `-Wno-X`
/// turns them off, `-Werror=X` maps them to an error, and `-Wno-error=X`
/// takes an error mapping back to a warning (`DiagnosticsEngine::setSeverity`
/// keeps the flag). Also GCC's classification of `-Wpedantic` and the
/// state of each of GCC's own options.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct ExtensionMappings {
    classes:      [u8; ExtensionClass::ALL.len()],
    /// The last of `-pedantic-errors` and `-Werror=pedantic` (an error) and
    /// `-Wno-error=pedantic` (a warning), which classifies GCC's `-Wpedantic`
    /// diagnostics.
    gcc_pedantic: Option<Level>,
    /// GCC's state of each of its own options, by [`ExtensionGroup`], one
    /// byte each: whether the last of its `-W`, `-Wno-` and `-Werror=`
    /// forms enabled it (bits 0-1: 0 for none of them, 1 off, 2 on), and
    /// the level the last classification gave it (bits 2-3: 0 for none,
    /// then [`Level`] plus one, as for Clang's).
    gcc_options:  [u8; ExtensionGroup::COUNT],
}

/// GCC's state of one of its own options ([`ExtensionMappings::gcc_options`]).
#[derive(Clone, Copy)]
struct GccOption {
    /// What the last of its `-W`, `-Wno-` and `-Werror=` forms made of it.
    enabled: Option<bool>,
    /// The level its classification gives its diagnostics.
    class:   Option<Level>,
}

impl ExtensionMappings {
    pub(super) const NONE: Self = Self {
        classes:      [0; ExtensionClass::ALL.len()],
        gcc_pedantic: None,
        gcc_options:  [0; ExtensionGroup::COUNT],
    };
    const NO_WERROR: u8 = 1 << 2;

    const fn mapping(self, class: ExtensionClass) -> Option<Level> {
        match self.classes[class as usize] & 3 {
            | 0 => None,
            | 1 => Some(Level::Ignored),
            | 2 => Some(Level::Warning),
            | _ => Some(Level::Error),
        }
    }

    const fn no_werror(self, class: ExtensionClass) -> bool {
        self.classes[class as usize] & Self::NO_WERROR != 0
    }

    const fn gcc_option(self, group: ExtensionGroup) -> GccOption {
        let bits = self.gcc_options[group as usize];
        GccOption {
            enabled: match bits & 3 {
                | 0 => None,
                | 1 => Some(false),
                | _ => Some(true),
            },
            class:   match bits >> 2 {
                | 0 => None,
                | 1 => Some(Level::Ignored),
                | 2 => Some(Level::Warning),
                | _ => Some(Level::Error),
            },
        }
    }

    /// Records one of GCC's options, `group`, at its argv position: its
    /// `-W` and `-Wno-` forms enable it and turn it off, its `-Werror=` form
    /// enables it and classifies its diagnostics as errors, and its
    /// `-Wno-error=` form only classifies them as warnings
    /// (`control_warning_option` in GCC 14's `opts-common.cc`).
    const fn with_gcc_option(
        mut self,
        group: ExtensionGroup,
        setting: super::WarningOption,
    ) -> Self {
        use super::WarningOption;
        let bits = &mut self.gcc_options[group as usize];
        match setting {
            | WarningOption::Enable(enabled) => *bits = (*bits & !3) | if enabled { 2 } else { 1 },
            | WarningOption::Error(true) => *bits = 2 | ((Level::Error as u8 + 1) << 2),
            | WarningOption::Error(false) =>
                *bits = (*bits & 3) | ((Level::Warning as u8 + 1) << 2),
        }
        self
    }

    const fn with_option(
        mut self,
        option: ExtensionOptionName,
        setting: super::WarningOption,
    ) -> Self {
        use super::WarningOption;
        if let ExtensionOptionName::Group(group) = option {
            self = self.with_gcc_option(group, setting);
        }
        if matches!(
            option,
            ExtensionOptionName::Pedantic | ExtensionOptionName::PedanticErrors
        ) {
            match setting {
                | WarningOption::Error(true) => {
                    self.gcc_pedantic = Some(Level::Error);
                    // It classifies the options `-Wpedantic` enables as
                    // errors too, as `handle_generated_option` enables them,
                    // unless one of their `-W`, `-Wno-` and `-Werror=` forms
                    // came first (`opts_set`).
                    let mut index = 0;
                    while index < ExtensionGroup::COUNT {
                        let group = ExtensionGroup::ALL[index];
                        if group.gcc_enabled_by_pedantic()
                            && self.gcc_option(group).enabled.is_none()
                        {
                            self.gcc_options[index] = (Level::Error as u8 + 1) << 2;
                        }
                        index += 1;
                    }
                },
                | WarningOption::Error(false) => self.gcc_pedantic = Some(Level::Warning),
                | WarningOption::Enable(_) => {},
            }
        }
        let mut index = 0;
        while index < ExtensionClass::ALL.len() {
            if option.reaches(ExtensionClass::ALL[index]) {
                let bits = &mut self.classes[index];
                let level = match setting {
                    // A command-line `-WX` keeps an error mapping
                    // (`DiagnosticsEngine::setSeverity`).
                    | WarningOption::Enable(true) if *bits & 3 == Level::Error as u8 + 1 => None,
                    | WarningOption::Enable(true) => Some(Level::Warning),
                    | WarningOption::Enable(false) => Some(Level::Ignored),
                    | WarningOption::Error(true) => Some(Level::Error),
                    | WarningOption::Error(false) => {
                        *bits |= Self::NO_WERROR;
                        if *bits & 3 == Level::Error as u8 + 1 {
                            Some(Level::Warning)
                        } else {
                            None
                        }
                    },
                };
                if let Some(level) = level {
                    *bits = (*bits & !3) | (level as u8 + 1);
                }
            }
            index += 1;
        }
        self
    }
}

/// The Clang warning groups a pragma can name that hold one of the extension
/// diagnostics of [`clang_extension_groups`], one bit each, as Clang 23 files
/// them: a `-Werror=GROUP` promotes the diagnostic exactly when it is in
/// GROUP, which `scripts/generate_extension_pragma_matrix.py` (its
/// `--membership` table) records. `-Weverything` holds every diagnostic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ClangGroups(u16);

impl ClangGroups {
    pub(crate) const C11: Self = Self(1 << 0);
    /// The bits of `-Wc11-extensions` and `-Wc23-extensions`.
    pub(crate) const C11_INDEX: usize = 0;
    pub(crate) const C23: Self = Self(1 << 1);
    pub(crate) const C23_INDEX: usize = 1;
    /// `-Wc2y-extensions`.
    pub(crate) const C2Y: Self = Self(1 << 7);
    pub(crate) const C2Y_INDEX: usize = 7;
    /// `-Wpre-c2y-compat`, which holds no extension: C2y syntax in C2y
    /// (`Context::report_pre_c2y_compat`).
    pub(crate) const PRE_C2Y_COMPAT: Self = Self(1 << 8);
    pub(crate) const PRE_C2Y_COMPAT_INDEX: usize = 8;
    /// How many groups there are, the bits above.
    pub(crate) const COUNT: usize = 9;
    pub(crate) const EVERYTHING: Self = Self(1 << 6);
    pub(crate) const EVERYTHING_INDEX: usize = 6;
    pub(crate) const GNU: Self = Self(1 << 3);
    pub(crate) const GNU_ZERO_VARIADIC: Self = Self(1 << 4);
    pub(crate) const PEDANTIC: Self = Self(1 << 2);
    pub(crate) const VARIADIC_OMITTED: Self = Self(1 << 5);

    const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The groups that hold a `-Wpre-c2y-compat` diagnostic: that one and
    /// `-Weverything`.
    pub(crate) const fn pre_c2y_compat() -> Self {
        Self::PRE_C2Y_COMPAT.with(Self::EVERYTHING)
    }

    /// Whether the group of bit `index` is among these.
    pub(crate) const fn holds(self, index: usize) -> bool {
        self.0 & 1 << index != 0
    }

    /// The bit of the group a pragma names by `name` (without `-W`), if it
    /// is one of these: `c2x-extensions` is `c23-extensions`' old name.
    pub(crate) fn index_of(name: &str) -> Option<usize> {
        Some(match name {
            | "c11-extensions" => 0,
            | "c23-extensions" | "c2x-extensions" => 1,
            | "pedantic" => 2,
            | "gnu" => 3,
            | "gnu-zero-variadic-macro-arguments" => 4,
            | "variadic-macro-arguments-omitted" => 5,
            | "everything" => 6,
            | "c2y-extensions" => 7,
            | "pre-c2y-compat" => 8,
            | _ => return None,
        })
    }
}

/// The Clang groups that hold the extension diagnostic bcc reports for
/// `feature` (if it names one) with the words `spelling`, for the
/// diagnostics Clang 23 files under `-Wc11-extensions` or `-Wc23-extensions`
/// (with `-Weverything`), and those of C2y syntax, which it files under
/// `-Wc2y-extensions`; `None` for every other one, whose
/// classification under a pragma stays the extension policy's. Each entry was
/// read from Clang 23 by compiling the construct before the revision that adds
/// it and promoting the warning with `-Werror=GROUP` for each group a pragma
/// can name. Clang files `_BitInt` itself under `-Wbit-int-extension`, a
/// variadic function without a named parameter as an error of no group, and
/// `#warning` under `-Wpedantic` alone, so they are not here.
pub(crate) fn clang_extension_groups(
    feature: Option<super::Feature>,
    spelling: &str,
) -> Option<ClangGroups> {
    use super::Feature as F;
    let c11 = ClangGroups::C11.with(ClangGroups::PEDANTIC);
    let c23 = ClangGroups::C23;
    let c23_pedantic = ClangGroups::C23.with(ClangGroups::PEDANTIC);
    let groups = match (feature, spelling) {
        // `ext_c11_feature`, reported as the keyword is read.
        | (
            None,
            "_Static_assert" | "_Alignas" | "_Alignof" | "_Noreturn" | "_Thread_local" | "_Generic"
            | "_Atomic",
        )
        | (Some(F::AnonymousAggregates), "anonymous struct or union member") => c11,
        | (
            Some(F::C23Keywords),
            "static assertion without message"
            | "label at end of compound statement"
            | "label before declaration",
        )
        | (Some(F::UnnamedDefinitionParameters), "unnamed parameter in function definition")
        | (Some(F::BitIntSuffixes), _) => c23,
        | (Some(F::Attributes), "[[...]]")
        | (Some(F::EmptyInitializers), "empty initializer")
        | (Some(F::EnumUnderlyingType), "fixed enum underlying type")
        | (Some(F::BinaryConstants), "binary integer constant") => c23_pedantic,
        // Clang 23's C2y extensions (`ext_c2y_*`, `ext_c2y_imaginary_constant`,
        // `ext_counter`), under `-Wpedantic` and `-Wc2y-extensions`.
        | (
            Some(
                F::Countof
                | F::GenericTypeOperand
                | F::IfSwitchDeclarations
                | F::CaseRanges
                | F::OctalPrefix
                | F::Counter,
            ),
            _,
        )
        | (None, "_Countof")
        | (Some(F::ImaginaryConstants), "imaginary constant") =>
            ClangGroups::C2Y.with(ClangGroups::PEDANTIC),
        // `ext_pp_missing_variadic_argument`, in the GNU subgroup of
        // `-Wc23-extensions` its tag names.
        // `ext_c2y_alignof_incomplete_array`
        // (`Context::report_alignof_incomplete_array`).
        | (None, "alignof") => ClangGroups::C2Y.with(ClangGroups::PEDANTIC),
        | (Some(F::OmittedVariadicArguments), _) => c23_pedantic
            .with(ClangGroups::GNU)
            .with(ClangGroups::GNU_ZERO_VARIADIC)
            .with(ClangGroups::VARIADIC_OMITTED),
        | _ => return None,
    };
    Some(groups.with(ClangGroups::EVERYTHING))
}
