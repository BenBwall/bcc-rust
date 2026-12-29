//! Normalizes GCC-style options before clap parses them, then builds the
//! compiler configuration and startup preprocessing operations.

#[expect(
    clippy::disallowed_types,
    reason = "clap parses path arguments into `PathBuf`s; the compiler borrows them as `&Path`."
)]
use std::path::PathBuf;
use std::{
    ffi::OsStr,
    ops::RangeInclusive,
};

use chrono::{
    DateTime,
    Utc,
};
use clap::{
    Arg,
    Args,
    Command,
    builder::{
        RangedI64ValueParser,
        TypedValueParser,
    },
    parser::ValueSource,
};

use super::{
    Cli,
    code_generation::BackEnd,
    warning_options,
};
use crate::{
    configuration::{
        ClWarningState,
        ClWarnings,
        CompilerConfiguration,
        CompilerIdentity,
        Coverage,
        DiagnosticColor,
        DiagnosticFormat,
        DiagnosticGroup,
        DiagnosticPresentation,
        ExtensionOptionName,
        ExtensionPolicy,
        FloatingPointGroup,
        LanguageMode,
        MsvcFeature,
        RelaxedFloatingPoint,
        RuleSet,
        WarningOption,
        floating_options_set,
    },
    target::{
        CodeOptions,
        Hardening,
        Relocation,
        StackProtector,
        Target,
        TlsModel,
        sanitizers::{
            SanitizerOption,
            UndefinedSanitizer,
        },
    },
    translation_phases::{
        Context,
        ErrorSeverity,
    },
};

/// Normalize GCC's single-dash long options before clap. Values and tokens
/// after `--` are opaque, including an input string that looks like a flag;
/// a value that starts with `-` is joined to its option (`-I-x`,
/// `--language=-x`), which clap would otherwise read as an option itself.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Startup argv normalization owns OS strings beside clap; never a compilation buffer."
)]
pub(super) fn normalize_language_arguments(
    arguments: impl IntoIterator<Item = std::ffi::OsString>,
) -> Result<Vec<std::ffi::OsString>, clap::Error> {
    let mut normalized: Vec<std::ffi::OsString> = Vec::new();
    let mut opaque_value = true; // argv[0]
    let mut positional = false;
    let mut arguments = arguments.into_iter();
    let mut debug = DebugFlags::default();
    while let Some(argument) = arguments.next() {
        if opaque_value && !positional && !normalized.is_empty() {
            opaque_value = false;
            match normalized.pop() {
                | Some(mut option) if argument.as_encoded_bytes().starts_with(b"-") => {
                    if option.as_encoded_bytes().starts_with(b"--") {
                        option.push("=");
                    }
                    option.push(argument);
                    normalized.push(option);
                },
                | option => normalized.extend(option.into_iter().chain([argument])),
            }
            continue;
        }
        if opaque_value || positional {
            opaque_value = false;
            normalized.push(argument);
            continue;
        }
        let Some(text) = argument.to_str() else {
            normalized.push(argument);
            continue;
        };
        if text == "--" {
            positional = true;
        }
        if matches!(text, "-D" | "-U" | "-include") {
            let operation = match text {
                | "-D" => "D",
                | "-U" => "U",
                | _ => "I",
            };
            if let Some(value) = arguments.next() {
                let mut value_with_operation = std::ffi::OsString::from(operation);
                value_with_operation.push(value);
                normalized.push("--preprocessing-option".into());
                normalized.push(value_with_operation);
            } else {
                // Let clap diagnose the missing operand.
                normalized.push("--preprocessing-option".into());
            }
        } else if text.starts_with("-D") || text.starts_with("-U") {
            normalized.push(format!("--preprocessing-option={}", &text[1..]).into());
        } else if let Some(option) = dependency_option(text, &mut arguments) {
            normalized.push(option);
        } else if let Some(format) = text.strip_prefix("-fdiagnostics-format=") {
            normalized.push(format!("--diagnostic-format={format}").into());
        } else if text == "-fsyntax-only" {
            normalized.push("--syntax-only".into());
        } else if text == "-dM" {
            normalized.push("--dump-macros".into());
        } else if text == "-x" {
            normalized.push("--language".into());
            opaque_value = true;
        } else if let Some(language) = text.strip_prefix("-x") {
            normalized.push(format!("--language={language}").into());
        } else if text.starts_with("-Wa,") {
            normalized.push(format!("--assembler-option={text}").into());
        } else if text == "-fintegrated-as" {
            normalized.push("--assembler=integrated".into());
        } else if text == "-fno-integrated-as" {
            normalized.push("--assembler=system".into());
        } else if text == "-Xassembler" {
            normalized.push("--assembler-option=-Xassembler".into());
            if let Some(operand) = arguments.next() {
                let mut option = std::ffi::OsString::from("--assembler-option=");
                option.push(operand);
                normalized.push(option);
            }
        } else if matches!(text, "-l" | "-L" | "-Xlinker") {
            // The operand is the next argument, which keeps its place
            // among the inputs.
            let operand = arguments.next();
            if text == "-Xlinker" {
                normalized.push("--link-option=-Xlinker".into());
                if let Some(operand) = operand {
                    let mut option = std::ffi::OsString::from("--link-option=");
                    option.push(operand);
                    normalized.push(option);
                }
            } else {
                let mut option = std::ffi::OsString::from(format!("--link-option={text}"));
                if let Some(operand) = operand {
                    option.push(operand);
                }
                normalized.push(option);
            }
        } else if text == "-pthread" {
            // GCC and Clang link the thread library and define `_REENTRANT`.
            normalized.push("--link-option=-pthread".into());
            normalized.push("--preprocessing-option=D_REENTRANT".into());
        } else if text.starts_with("-l")
            || text.starts_with("-L")
            || text.starts_with("-Wl,")
            || SINGLE_DASH_LINKER_OPTIONS.contains(&text)
        {
            normalized.push(format!("--link-option={text}").into());
        } else if debug.read(text, &mut normalized) {
            // Read in order: `-g0` undoes an earlier `-g`.
        } else if text == "-O" {
            normalized.push("--optimization=O1".into());
        } else if let Some(value) = text.strip_prefix("-O") {
            normalized.push(format!("--optimization=O{}", optimization_level(value)?).into());
        } else if let Some(value) = text.strip_prefix("-ftls-model=") {
            normalized.push(format!("--tls-model={value}").into());
        } else if let Some(flag) = SINGLE_DASH_LINK_FLAGS
            .iter()
            .find(|flag| text.strip_prefix('-') == Some(**flag))
        {
            normalized.push(format!("--{flag}").into());
        } else if let Some(value) = text.strip_prefix("-std=") {
            normalized.push(format!("--std={value}").into());
        } else if text == "-std" {
            normalized.push("--std".into());
            opaque_value = true;
        } else if let Some(flag) = SINGLE_DASH_SEARCH_FLAGS
            .iter()
            .find(|flag| text.strip_prefix('-') == Some(**flag))
        {
            normalized.push(format!("--{flag}").into());
            opaque_value = !flag.starts_with("no");
        } else if let Some((flag, value)) = SINGLE_DASH_SEARCH_FLAGS[..3]
            .iter()
            .find_map(|flag| Some((flag, text.strip_prefix('-')?.strip_prefix(flag)?)))
        {
            normalized.push(format!("--{flag}={value}").into());
        } else if LanguageFlag::parse(text).is_some() {
            normalized.push(format!("--language-option={text}").into());
        } else if text.len() > 2 && (text.starts_with("-f") || text.starts_with("-m")) {
            // No option of clap's is spelled so: name it rather than let
            // clap read `-f` as a short option it does not have.
            normalized.push(format!("--unknown-driver-option={text}").into());
        } else {
            opaque_value = matches!(
                text,
                "--std"
                    | "--target"
                    | "--input"
                    | "-i"
                    | "--iquote"
                    | "-q"
                    | "-I"
                    | "--include-directory"
                    | "--isystem"
                    | "-s"
                    | "--idirafter"
                    | "--sysroot"
                    | "--source-date-epoch"
                    | "--max-nesting-depth"
                    | "--tls-model"
                    | "--opt"
                    | "--llvm-opt"
                    | "--optimization"
                    | "--passes"
                    | "--opt-bisect-limit"
                    | "--interpret-step-limit"
                    | "--language-option"
                    | "--preprocessing-option"
                    | "--language"
                    | "--link-option"
                    | "--assembler-option"
                    | "--dependency-file"
                    | "--dependency-target"
                    | "--compiler-identity"
                    | "--diagnostic-format"
                    | "-o"
                    | "--output"
                    | "-B"
            );
            normalized.push(argument);
        }
    }
    Ok(normalized)
}

/// GCC's dependency options as the driver's: `-M`, `-MM`, `-MD`, `-MMD`,
/// `-MP`, `-MG`, and `-MF`, `-MT` and `-MQ` with their operand joined or
/// next.
/// `-MQ` quotes its target for make as GCC does.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Startup argv normalization owns OS strings beside clap."
)]
fn dependency_option(
    text: &str,
    arguments: &mut impl Iterator<Item = std::ffi::OsString>,
) -> Option<std::ffi::OsString> {
    let fixed = match text {
        | "-M" => Some("--dependencies=all"),
        | "-MM" => Some("--dependencies=user"),
        | "-MD" => Some("--write-dependencies=all"),
        | "-MMD" => Some("--write-dependencies=user"),
        | "-MP" => Some("--phony-dependencies"),
        | "-MG" => Some("--generated-dependencies"),
        | _ => None,
    };
    if let Some(fixed) = fixed {
        return Some(fixed.into());
    }
    let (flag, joined) = ["-MF", "-MT", "-MQ"]
        .into_iter()
        .find_map(|flag| Some((flag, text.strip_prefix(flag)?)))?;
    let operand = if joined.is_empty() {
        arguments.next()?.to_string_lossy().into_owned()
    } else {
        joined.into()
    };
    Some(
        match flag {
            | "-MF" => format!("--dependency-file={operand}"),
            | "-MT" => format!("--dependency-target={operand}"),
            | _ => format!("--dependency-target={}", quote_for_make(&operand)),
        }
        .into(),
    )
}

/// `target` with the characters make treats specially escaped, as GCC's
/// `-MQ` writes it: `$` doubled, `#` and blanks backslashed, and the
/// backslashes before a blank doubled.
#[expect(
    clippy::disallowed_types,
    reason = "Startup argv normalization owns its strings beside clap."
)]
fn quote_for_make(target: &str) -> String {
    let mut quoted = String::with_capacity(target.len());
    let mut backslashes = 0;
    for character in target.chars() {
        match character {
            | '\\' => backslashes += 1,
            | ' ' | '\t' => {
                for _ in 0..=backslashes {
                    quoted.push('\\');
                }
                backslashes = 0;
            },
            | '$' => {
                quoted.push('$');
                backslashes = 0;
            },
            | '#' => {
                quoted.push('\\');
                backslashes = 0;
            },
            | _ => backslashes = 0,
        }
        quoted.push(character);
    }
    quoted
}

/// Whether [`optimization_level`] keeps its warnings to itself, while a
/// driver personality reads a step's command line ahead of running it
/// ([`quietly`]), which then warns once.
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Runs `read` with the warnings of argument normalization silenced, for a
/// command line that is read again when it runs.
pub(super) fn quietly<T>(read: impl FnOnce() -> T) -> T {
    use std::sync::atomic::Ordering;
    QUIET.store(true, Ordering::Relaxed);
    let result = read();
    QUIET.store(false, Ordering::Relaxed);
    result
}

/// Clang's numeric aliases are driver policy, before clap sees the internal
/// optimization option. Invalid values retain the spelling the user supplied.
#[expect(
    clippy::disallowed_macros,
    reason = "Startup option diagnostics format owned clap errors and warnings."
)]
fn optimization_level(value: &str) -> Result<&str, clap::Error> {
    if matches!(value, "s" | "z" | "g") {
        return Ok(value);
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    let level = (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| value.parse::<i32>().ok())
        .flatten()
        .ok_or_else(|| {
            clap::Error::raw(
                clap::error::ErrorKind::InvalidValue,
                format!("invalid integral value '{value}' in '-O{value}'"),
            )
        })?;
    Ok(match level {
        | 0 => "0",
        | 1 => "1",
        | 2 => "2",
        | 3 => "3",
        | 4 if value == "4" => {
            if !QUIET.load(std::sync::atomic::Ordering::Relaxed) {
                eprintln!("warning: -O4 is equivalent to -O3 [-Wdeprecated]");
            }
            "3"
        },
        | _ => {
            if !QUIET.load(std::sync::atomic::Ordering::Relaxed) {
                eprintln!(
                    "warning: optimization level '-O{value}' is not supported; using '-O3' instead"
                );
            }
            "3"
        },
    })
}

impl Cli {
    /// The files bcc reads or writes for this command line: its input
    /// files, its output (`-o`), the dependency file (`-MF`), and the files
    /// it names itself: each input's object or assembly in the working
    /// directory for `-c` or `-S` without `-o` (`a.o`, `a.s`, `a.ll`,
    /// `a.bc`), and the dependency files the jobs name
    /// ([`super::driver::dependency_files`]). `-` is stdin or stdout, which
    /// [`Self::binary_stdout`] covers.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_methods,
        reason = "The paths are startup paths beside clap's, checked once before any job."
    )]
    pub(super) fn named_files(&self) -> Vec<(super::memory_report::Role, PathBuf)> {
        use std::path::Path;

        use super::memory_report::Role;
        let generation = &self.code_generation;
        let output = generation.output_path.as_deref();
        let mut files: Vec<(Role, PathBuf)> = self
            .input
            .input_files
            .iter()
            .map(|path| (Role::Input, path.clone()))
            .collect();
        files.extend(output.map(|path| (Role::Output, path.to_path_buf())));
        // The dependency files, as each job names them.
        files.extend(
            super::driver::dependency_files(self)
                .into_iter()
                .map(|path| (Role::Dependencies, path)),
        );
        // The outputs bcc names after each input, as GCC does.
        let extension = match (generation.object, generation.assembly, generation.emit_llvm) {
            | _ if self.driver.preprocess || self.driver.dependencies.is_some() => None,
            | (_, true, false) => Some("s"),
            | (_, true, true) => Some("ll"),
            | (true, _, false) => Some("o"),
            | (true, _, true) => Some("bc"),
            | _ => None,
        };
        if output.is_none()
            && let Some(extension) = extension
        {
            files.extend(self.input.input_files.iter().map(|input| {
                let name = Path::new(input.file_name().unwrap_or(input.as_os_str()));
                (Role::Output, name.with_extension(extension))
            }));
        }
        // A link for Windows' MSVC target also writes the import library of
        // a DLL and, with debug information, the program database beside
        // the output.
        let links = output.is_some()
            && !generation.object
            && !generation.assembly
            && !self.driver.preprocess
            && self.driver.dependencies.is_none()
            && generation.emit.is_none();
        if links && self.target == Target::WindowsMsvc {
            files.extend(output.into_iter().flat_map(|output| {
                ["lib", "pdb"].map(|extension| (Role::Output, output.with_extension(extension)))
            }));
        }
        files.retain(|(_, path)| path != Path::new("-"));
        files
    }

    /// Whether bcc writes binary output to stdout: bitcode or a WebAssembly
    /// module from `--emit` without a file, or an object, an executable or
    /// bitcode to `-o -`; preprocessed text, dependency rules, assembly and
    /// IR are text.
    pub(super) fn binary_stdout(&self) -> bool {
        use super::code_generation::Emit;
        let generation = &self.code_generation;
        let to_stdout = generation
            .output_path
            .as_deref()
            .is_none_or(|path| path == std::path::Path::new("-"));
        match generation.emit {
            | Some(Emit::LlvmBc | Emit::Wasm) => to_stdout,
            | Some(_) => false,
            | None =>
                generation.output_path.as_deref() == Some(std::path::Path::new("-"))
                    && !self.driver.preprocess
                    && self.driver.dependencies.is_none()
                    && !generation.assembly,
        }
    }

    pub(super) fn configuration(&self) -> CompilerConfiguration {
        let configuration =
            CompilerConfiguration::new(self.standard.standard, ExtensionPolicy::Allow)
                .with_gnu_extensions(self.standard.gnu);
        // Warning options read the identity: Clang's `-Wno-X` forgets an
        // earlier `-Werror=X`, GCC's keeps it.
        let configuration = configuration
            .with_target(self.target)
            .with_compiler_identity(self.compiler_identity.into());
        // Clang reads `-pedantic` and `-pedantic-errors` before every `-W`
        // option, so `-Wno-pedantic` and `-Wno-error=pedantic` outrank them
        // wherever they appear; GCC reads all of them in order.
        let clang = configuration.compiler_identity().rules() == RuleSet::Clang;
        let first = |option: &str| clang && matches!(option, "-pedantic" | "-pedantic-errors");
        let options = self.language_option.iter().map(std::ops::Deref::deref);
        let (format, presentation) = self.diagnostic_style();
        options
            .clone()
            .filter(|option| first(option))
            .chain(options.filter(|option| !first(option)))
            .filter_map(LanguageFlag::parse)
            .fold(configuration, |configuration, flag| {
                // GCC sets a floating-point option again after an
                // `optimize` list's level (`configuration/optimize.rs`).
                let explicit = if flag.sets_floating_point() {
                    floating_options_set(|configuration| flag.apply(configuration), configuration)
                } else {
                    0
                };
                flag.apply(configuration).with_explicit_floating(explicit)
            })
            .with_code_options(self.code_options())
            .with_optimization(self.code_generation.optimization_macros())
            // icx sets the flush in `main` only above `-O0`.
            .with_denormals_flushed_in_main(
                self.code_generation.flush_denormals_in_main
                    && self.code_generation.optimization_macros().0,
            )
            .with_debug_info(self.code_generation.debug_options(self.target))
            .with_stack_locals(self.stack_locals())
            .with_cf_check(self.cf_check())
            .with_source_date_epoch(self.source_date_epoch.and_then(|epoch| epoch.0))
            .with_literal_one_date_macros(self.literal_one_date_macros)
            // `-M` and `-MM` imply `-w` in GCC and Clang alike, which list
            // the dependencies without a warning (GCC manual, "Preprocessor
            // Options").
            .with_suppress_warnings(self.suppress_warnings || self.driver.dependencies.is_some())
            .with_syntax_only(self.driver.syntax_only)
            .with_compiler_identity(self.compiler_identity.into())
            .with_compiler_extensions(self.compiler_extensions)
            .with_default_math_errno()
            .with_diagnostic_format(format)
            .with_diagnostic_presentation(presentation)
            .with_max_nesting_depth(self.max_nesting_depth)
            .with_cl_warnings(self.cl_warnings())
            .with_non_call_exceptions(self.non_call_exceptions())
            .with_error_limit(self.error_limit())
            .without_inline_cfi(
                self.last_of("-fno-dwarf2-cfi-asm", "-fdwarf2-cfi-asm")
                    || self.code_generation.direct_object_writer(),
            )
    }

    /// The error limit: the last `-ferror-limit=N` or `-fmax-errors=N`
    /// whose value its compiler reads, or else the default of the
    /// identity's compiler. Clang's driver passes `-ferror-limit 19`, and
    /// clang-cl's too; GCC 14 has no limit, and neither has bcc under the
    /// `cl` identity, whose error C1003 it does not model, or TCC's, which
    /// stops at its first error. Both spellings set the limit on bcc's own
    /// command line; the Clang personality leaves `-fmax-errors=` unused,
    /// as Clang does.
    fn error_limit(&self) -> u32 {
        self.language_option
            .iter()
            .rev()
            .find_map(|option| error_limit_value(option))
            .and_then(Result::ok)
            .unwrap_or(match self.compiler_identity {
                | Identity::Clang | Identity::ClangCl => CLANG_ERROR_LIMIT,
                | Identity::Gcc | Identity::Msvc | Identity::Tcc => 0,
            })
    }

    /// Refuses, in the words of the identity's compiler, the options bcc's
    /// own command line does not know (`unknown argument: '-fbogus'`), the
    /// values of `-ferror-limit=`, `-fmax-errors=` and `-ffp-contract=` its
    /// compiler would refuse, and the `-m` options that take away an x86-64
    /// instruction set bcc's code uses. Returns whether any was refused.
    pub(super) fn report_option_values(&self) -> bool {
        use super::driver::{
            Severity,
            report,
        };
        let gcc = self.compiler_identity == Identity::Gcc;
        let mut failed = false;
        // A feature's `-mno-` option the identity's compiler lacks
        // (`-mno-egpr`) is as unknown as any other.
        let not_taken = self
            .language_option
            .iter()
            .filter(|option| !super::personality::takes_feature_option(!gcc, option));
        for option in self.unknown_driver_option.iter().chain(not_taken) {
            failed = true;
            if gcc {
                report(
                    self,
                    Severity::Error,
                    format_args!("unrecognized command-line option '{option}'"),
                );
            } else {
                report(
                    self,
                    Severity::Error,
                    format_args!("unknown argument: '{option}'"),
                );
            }
        }
        // Clang's driver passes its compiler only the last `-ferror-limit=`;
        // GCC reads every `-fmax-errors=`.
        let last_clang_limit = self
            .language_option
            .iter()
            .rposition(|option| option.starts_with("-ferror-limit="));
        for (index, option) in self.language_option.iter().enumerate() {
            let option = option.as_str();
            if let Some(Err(fault)) = error_limit_value(option)
                && (!matches!(fault, ErrorLimitFault::Clang(_)) || Some(index) == last_clang_limit)
            {
                failed = true;
                report(self, Severity::Error, format_args!("{fault}"));
            }
            match LanguageFlag::parse(option) {
                | Some(LanguageFlag::FpContract(contraction)) => {
                    let value = &option["-ffp-contract=".len()..];
                    if gcc && !matches!(value, "off" | "on" | "fast") {
                        // GCC 14, `common.opt`'s `fp_contract_mode` enum.
                        failed = true;
                        report(
                            self,
                            Severity::Error,
                            format_args!("unknown floating point contraction style '{value}'"),
                        );
                        report(
                            self,
                            Severity::Note,
                            format_args!("valid arguments to '-ffp-contract=' are: fast off on"),
                        );
                    } else if contraction.is_none() {
                        failed = true;
                        report(
                            self,
                            Severity::Error,
                            format_args!(
                                "unsupported argument '{value}' to option '-ffp-contract='"
                            ),
                        );
                    }
                },
                | Some(LanguageFlag::BaselineOff) if !self.target.is_wasm() => {
                    failed = true;
                    let why = if option == "-m32" {
                        "bcc's x86 targets are 64-bit"
                    } else {
                        "bcc's x86-64 code uses the baseline instruction set"
                    };
                    report(
                        self,
                        Severity::Error,
                        format_args!("'{option}' is not supported: {why}"),
                    );
                },
                | _ => {},
            }
        }
        failed
    }

    /// Whether `-fnon-call-exceptions` is in effect: the last of it and its
    /// `-fno-` form asks, and the code is not for LLVM under Clang's
    /// identity, where it is ignored as Clang's driver ignores it
    /// (`clang-ignored.list`; Clang 23 accepts it silently and passes it no
    /// further). The native back end and the interpreter honour it under
    /// both identities, and LLVM under GCC's while its IR optimizer is off
    /// ([`Self::non_call_exceptions_conflict`]).
    fn non_call_exceptions(&self) -> bool {
        self.last_of("-fnon-call-exceptions", "-fno-non-call-exceptions")
            && !(self.code_generation.backend == BackEnd::Llvm
                && !self.code_generation.interpret
                && CompilerIdentity::from(self.compiler_identity) != CompilerIdentity::Gcc)
    }

    /// `cl`'s warning level and numbered warnings, as the `cl` personality
    /// passes them.
    fn cl_warnings(&self) -> ClWarnings {
        let level = self
            .cl_warning_level
            .filter(|&level| level <= 4)
            .unwrap_or(1);
        let mut warnings = ClWarnings::DEFAULT.with_level(level);
        for setting in &self.cl_warning {
            let Some((code, value)) = setting.split_once(':') else {
                continue;
            };
            let Ok(code) = code.parse() else {
                continue;
            };
            if ClWarnings::default_level(code).is_none() {
                continue;
            }
            warnings = match value {
                | "d" => warnings.with_state(code, ClWarningState::Disabled),
                | "e" => warnings.with_state(code, ClWarningState::Error),
                | "o" => warnings.with_default(code, true),
                | level => match level.parse() {
                    | Ok(level @ 1..=4) => warnings.with_state(code, ClWarningState::Level(level)),
                    | _ => continue,
                },
            };
        }
        warnings
    }

    /// Gives `context` what the compiler says about the warning options
    /// with each unit it compiles: Clang's front end warns about each
    /// option it does not take, at the severity `-Wunknown-warning-option`
    /// has. The Clang and clang-cl personalities pass those options apart
    /// (`--unknown-warning-option`), as Clang reads them; bcc's own command
    /// line warns in Clang's words about an option bcc does not implement,
    /// and under any identity but GCC's about one of GCC's groups, which it
    /// applies all the same; and in its own words about an option whose
    /// group it models only in part, which it applies to that part
    /// ([`Coverage::Part`]). The GCC personality passes the `-Wno-` options
    /// GCC ignores, which GCC notes.
    pub(super) fn report_warning_options(&self, context: &mut Context<'_>) {
        let tu = context.tu_arena();
        context.command_line.unrecognized = tu.alloc_slice_fill_iter(
            self.unrecognized_warning_option
                .iter()
                .map(|option| &*tu.alloc_str(option)),
        );
        let Some(severity) = context
            .configuration
            .diagnostic_severity(DiagnosticGroup::UnknownWarningOption)
        else {
            return;
        };
        let gcc = CompilerIdentity::from(self.compiler_identity) == CompilerIdentity::Gcc;
        // The personalities pass the options their compiler takes, under
        // their own identity or with `--compiler-extensions`.
        let own = !self.compiler_extensions
            && matches!(self.compiler_identity, Identity::Clang | Identity::Gcc);
        // An empty `-Wno-` names the unnamed group Clang's table begins
        // with. Each complaint says whether bcc applies the option in part.
        let unknown = self.language_option.iter().filter_map(|option| {
            if option == "-Wno-" {
                return None;
            }
            match LanguageFlag::parse(option)? {
                | LanguageFlag::UnknownWarning => Some((option, false)),
                | LanguageFlag::WarningGroup(group, _) if group.gcc_only() && !gcc =>
                    Some((option, false)),
                | LanguageFlag::ImplicitFallthroughLevel(..) if !gcc => Some((option, false)),
                | LanguageFlag::ExtensionOption(name, _, whole) if own =>
                    match name.coverage(whole, !gcc) {
                        | Coverage::Whole => None,
                        | Coverage::Part => Some((option, true)),
                        | Coverage::Nothing => Some((option, false)),
                    },
                | _ => None,
            }
        });
        let suffix = match severity {
            | ErrorSeverity::Error => "-Werror,-Wunknown-warning-option",
            | ErrorSeverity::Warning => "-Wunknown-warning-option",
        };
        let mut complaints = crate::util::bump::ArenaVec::new_in(tu);
        let unrecognized = self
            .unknown_warning_option
            .iter()
            .map(|option| (option, false));
        for (option, part) in unrecognized.chain(unknown) {
            let complaint = if part {
                crate::diagnostics::format_in!(
                    tu,
                    "warning option '{option}' is only partly implemented"
                )
            } else {
                warning_options::clang_complaint(option, tu).unwrap_or_else(|| {
                    crate::diagnostics::format_in!(tu, "unknown warning option '{option}'")
                })
            };
            complaints.push((
                severity,
                crate::diagnostics::format_in!(tu, "{complaint} [{suffix}]"),
            ));
        }
        if severity == ErrorSeverity::Error {
            context.command_line.errors = complaints.len();
        }
        context.command_line.leading.set(complaints.leak());
    }

    /// The relocation model of the last `-fpic`-family flag, the TLS model,
    /// the last of `-f[no-]strict-volatile-bitfields`,
    /// `-f[no-]function-sections`, `-f[no-]data-sections`,
    /// `-f[no-]jump-tables` and `-f[no-]optimize-sibling-calls`, and whether
    /// the unwind tables are left out.
    fn code_options(&self) -> CodeOptions {
        // WebAssembly has no such features: `report_x86_options_on_wasm`
        // refuses them.
        let identity = CompilerIdentity::from(self.compiler_identity);
        let x86_features = if self.target.is_wasm() {
            crate::target::X86Features::NONE
        } else {
            let features = crate::target::X86Features::from_options(
                &self.language_option.iter().map(std::ops::Deref::deref),
                identity != CompilerIdentity::Gcc,
            );
            // `cl` takes the intrinsics of SSE3 to SSE4.2 in any function,
            // and TCC has no `target` attribute to ask for them with.
            if matches!(identity, CompilerIdentity::Msvc | CompilerIdentity::Tcc) {
                features.lending_all()
            } else {
                features
            }
        };
        CodeOptions {
            x86_features,
            hardening: self.hardening(),
            relocation: self
                .language_option
                .iter()
                .filter_map(|option| Relocation::parse(option))
                .next_back(),
            tls_model: self.tls_model.unwrap_or_default(),
            debug_info: self.code_generation.debug_options(self.target).is_some(),
            strict_volatile_bit_fields: self.last_of(
                "-fstrict-volatile-bitfields",
                "-fno-strict-volatile-bitfields",
            ),
            intel_syntax: self.last_of("-masm=intel", "-masm=att"),
            function_sections: self.last_of("-ffunction-sections", "-fno-function-sections"),
            data_sections: self.last_of("-fdata-sections", "-fno-data-sections"),
            no_jump_tables: self.last_of("-fno-jump-tables", "-fjump-tables"),
            sibling_calls: self
                .language_option
                .iter()
                .rfind(|option| {
                    *option == "-foptimize-sibling-calls"
                        || *option == "-fno-optimize-sibling-calls"
                })
                .map(|option| option == "-foptimize-sibling-calls"),
            shared_library: self.code_generation.shared,
            omit_unwind_tables: self.omits_unwind_tables(),
            // `-mcpu=bleeding-edge` brings the tail-call proposal, which an
            // explicit `-m[no-]tail-call` decides wherever it stands.
            wasm_tail_call: self.target.is_wasm()
                && self
                    .language_option
                    .iter()
                    .rfind(|option| *option == "-mtail-call" || *option == "-mno-tail-call")
                    .map_or_else(
                        || {
                            self.wasm_cpu().is_some_and(|row| {
                                crate::target::WASM_CPUS[usize::from(row)]
                                    .1
                                    .contains(&"__wasm_tail_call__")
                            })
                        },
                        |option| option == "-mtail-call",
                    ),
            wasm_cpu: self.wasm_cpu(),
        }
    }

    /// Whether the options leave the unwind tables out: the last of
    /// `-f[no-]asynchronous-unwind-tables` is the `no-` form and no
    /// `-funwind-tables` is the last of its pair, as both GCC and Clang
    /// read them. Both compilers write asynchronous tables by default on
    /// every x86-64 target, so `-fno-unwind-tables` alone changes nothing,
    /// and `-funwind-tables` keeps tables (synchronous ones, which bcc's
    /// asynchronous tables more than meet). The GCC and Clang personalities
    /// add `-funwind-tables` for `-fexceptions`, under which both keep them,
    /// and bcc's own `-fexceptions` keeps them too: without a table the
    /// unwinder could not run a function's landing pads.
    /// GCC manual, "Code Gen Options"; Clang command line argument
    /// reference.
    fn omits_unwind_tables(&self) -> bool {
        self.last_of(
            "-fno-asynchronous-unwind-tables",
            "-fasynchronous-unwind-tables",
        ) && !self.last_of("-funwind-tables", "-fno-unwind-tables")
            && !self.last_of("-fexceptions", "-fno-exceptions")
            && !self.non_call_exceptions()
    }

    /// Why `-fnon-call-exceptions` cannot be honoured with the selected back
    /// end, if it cannot: LLVM's IR optimizer marks a function whose only
    /// unwinding would be a trapping instruction `nounwind`, and then drops
    /// the landing pads of its callers, as Clang's `-O2` code shows, and
    /// WebAssembly has no unwinding from a trap.
    pub(super) fn non_call_exceptions_conflict(&self) -> Option<&'static str> {
        if !self.non_call_exceptions() {
            return None;
        }
        if self.target.is_wasm() {
            return Some("-fnon-call-exceptions is not supported for WebAssembly targets");
        }
        self.code_generation.llvm_optimizes().then_some(
            "-fnon-call-exceptions needs LLVM's IR optimizer off (--llvm-opt=O0) or \
             --backend=native: LLVM infers nounwind for a function whose only unwinding is a \
             trapping instruction and drops its callers' cleanups",
        )
    }

    /// GCC's `-fcf-protection=check`, on Linux: no later option takes it
    /// back, `=none` included (GCC 14.2).
    pub(super) fn cf_check(&self) -> bool {
        self.compiler_identity == Identity::Gcc
            && matches!(self.target, Target::LinuxGnu | Target::LinuxMusl)
            && self
                .language_option
                .iter()
                .any(|option| option == "-fcf-protection=check")
    }

    /// Whether the locals live in memory: `--stack-locals` or a compiler
    /// personality asks, and no optimizer runs for a back end that
    /// describes variables.
    fn stack_locals(&self) -> bool {
        (self.code_generation.stack_locals || self.driver.driver_name.is_some())
            && self.code_generation.stack_locals_apply(self.target)
    }

    /// The run-time checks the options ask for, each from its last option,
    /// over what an unoptimized or optimized compilation starts with
    /// ([`Hardening::initial`]). Only Linux has them: the personalities warn
    /// about them on Windows. `-finstrument-functions`, whose calls lowering
    /// writes, applies on every target, and lowering refuses it by name
    /// where the code has no return addresses.
    pub(super) fn hardening(&self) -> Hardening {
        let mut hardening =
            Hardening::initial(self.target, self.code_generation.optimization_macros().0);
        hardening.instrument_functions =
            self.last_of("-finstrument-functions", "-fno-instrument-functions");
        if !matches!(self.target, Target::LinuxGnu | Target::LinuxMusl) {
            return hardening;
        }
        let gcc = self.compiler_identity == Identity::Gcc;
        let mut undefined = UndefinedSanitizer::initial(gcc);
        for option in &self.language_option {
            if let Some(sanitizer) = SanitizerOption::parse(option) {
                undefined.apply(
                    sanitizer,
                    &mut hardening.sanitize_address,
                    &mut hardening.sanitize_thread,
                );
                continue;
            }
            match option.as_str() {
                | "-fstack-protector" => hardening.stack_protector = StackProtector::Basic,
                | "-fstack-protector-strong" => hardening.stack_protector = StackProtector::Strong,
                | "-fstack-protector-all" => hardening.stack_protector = StackProtector::All,
                | "-fstack-protector-explicit" =>
                    hardening.stack_protector = StackProtector::Explicit,
                | "-fno-stack-protector" => hardening.stack_protector = StackProtector::Off,
                | "-fcf-protection" | "-fcf-protection=full" => {
                    hardening.branch_protection = true;
                    hardening.return_protection = true;
                },
                // GCC adds to what earlier options asked for, and Clang
                // replaces it.
                | "-fcf-protection=branch" => {
                    hardening.branch_protection = true;
                    hardening.return_protection &= gcc;
                },
                | "-fcf-protection=return" => {
                    hardening.branch_protection &= gcc;
                    hardening.return_protection = true;
                },
                | "-fcf-protection=none" => {
                    hardening.branch_protection = false;
                    hardening.return_protection = false;
                },
                | "-fstack-clash-protection" => hardening.stack_clash = true,
                | "-fno-stack-clash-protection" => hardening.stack_clash = false,
                | "-pg" => hardening.profile = true,
                | "-fsplit-stack" => hardening.split_stack = true,
                | "-fno-split-stack" => hardening.split_stack = false,
                | "-fno-omit-frame-pointer" => hardening.keep_frame_pointer = true,
                | "-fomit-frame-pointer" => hardening.keep_frame_pointer = false,
                | _ => {},
            }
        }
        hardening.undefined = undefined.finish();
        hardening
    }

    /// What GCC's and Clang's diagnostic formats write, from each option in
    /// order. `-fdiagnostics-plain-output` stands for the options it means, so
    /// a later one can take any of them back. GCC manual, "Diagnostic Message
    /// Formatting Options".
    fn diagnostic_presentation(&self) -> DiagnosticPresentation {
        let mut presentation = DiagnosticPresentation::default();
        for option in &self.language_option {
            match option.as_str() {
                | "-fdiagnostics-show-caret" | "-fcaret-diagnostics" => presentation.caret = true,
                | "-fno-diagnostics-show-caret" | "-fno-caret-diagnostics" =>
                    presentation.caret = false,
                | "-fshow-column" => presentation.column = true,
                | "-fno-show-column" => presentation.column = false,
                | "-fdiagnostics-show-line-numbers" => presentation.line_numbers = true,
                | "-fno-diagnostics-show-line-numbers" => presentation.line_numbers = false,
                | "-fdiagnostics-show-option" => presentation.option_names = true,
                | "-fno-diagnostics-show-option" => presentation.option_names = false,
                | "-fdiagnostics-color" | "-fdiagnostics-color=always" | "-fcolor-diagnostics" =>
                    presentation.color = DiagnosticColor::Always,
                | "-fno-diagnostics-color"
                | "-fdiagnostics-color=never"
                | "-fno-color-diagnostics" => presentation.color = DiagnosticColor::Never,
                | "-fdiagnostics-color=auto" => presentation.color = DiagnosticColor::Auto,
                | "-fdiagnostics-fixit-info" => presentation.fix_its = true,
                | "-fno-diagnostics-fixit-info" => presentation.fix_its = false,
                | "-fdiagnostics-parseable-fixits" => presentation.parseable = true,
                | "-fno-diagnostics-parseable-fixits" => presentation.parseable = false,
                | "-fdiagnostics-plain-output" => {
                    presentation.caret = false;
                    presentation.line_numbers = false;
                    presentation.color = DiagnosticColor::Never;
                },
                | _ => {},
            }
        }
        presentation
    }

    /// The diagnostic format and what it writes. clang-cl is Clang with
    /// `cl`'s locations (`-fdiagnostics-format=msvc`), so under its identity
    /// `cl`'s formats are Clang's, where `/diagnostics:column` drops the
    /// snippet and `/diagnostics:classic` the column too, as clang-cl's
    /// driver passes `-fno-caret-diagnostics` and `-fno-show-column` for
    /// them.
    fn diagnostic_style(&self) -> (DiagnosticFormat, DiagnosticPresentation) {
        let mut presentation = self.diagnostic_presentation();
        let format = self.diagnostic_format;
        if self.compiler_identity != Identity::ClangCl
            || !matches!(
                format,
                Format::Msvc | Format::MsvcClassic | Format::MsvcCaret
            )
        {
            return (format.into(), presentation);
        }
        presentation.msvc_locations = true;
        presentation.caret &= format == Format::MsvcCaret;
        presentation.column &= format != Format::MsvcClassic;
        (DiagnosticFormat::Clang, presentation)
    }

    /// Whether `on` came after the last `off`, and at all.
    /// The row in [`crate::target::WASM_CPUS`] of the last `-mcpu=` for a
    /// WebAssembly target that bcc takes ([`Self::report_processor_options`]).
    fn wasm_cpu(&self) -> Option<u8> {
        if !self.target.is_wasm() {
            return None;
        }
        let name = self
            .language_option
            .iter()
            .rev()
            .find_map(|option| option.strip_prefix("-mcpu="))?;
        crate::target::WASM_CPUS
            .iter()
            .position(|&(known, _)| known == name && name != "mvp")
            .and_then(|row| u8::try_from(row).ok())
    }

    fn last_of(&self, on: &str, off: &str) -> bool {
        self.language_option
            .iter()
            .rfind(|option| *option == on || *option == off)
            .is_some_and(|option| option == on)
    }

    /// What code generation may assume about pointers and tentative
    /// definitions, each from the last flag that sets it, as GCC reads
    /// them.
    pub(super) fn code_assumptions(&self) -> crate::target::CodeAssumptions {
        let mut assumptions = crate::target::CodeAssumptions::default();
        for option in &self.language_option {
            match option.as_str() {
                | "-fwrapv-pointer" | "-fno-strict-overflow" => assumptions.wrapv_pointer = true,
                | "-fno-wrapv-pointer" | "-fstrict-overflow" => assumptions.wrapv_pointer = false,
                | "-fno-delete-null-pointer-checks" => assumptions.null_pointer_is_valid = true,
                | "-fdelete-null-pointer-checks" => assumptions.null_pointer_is_valid = false,
                | "-fcommon" => assumptions.common_symbols = true,
                | "-fno-common" => assumptions.common_symbols = false,
                | _ => {},
            }
        }
        assumptions
    }

    /// The last `-fpic`-family flag if it asks for position independence
    /// on the MSVC target, which Clang rejects as unsupported there.
    #[expect(
        clippy::disallowed_types,
        reason = "Clap owns startup arguments as `String`s; the flag is borrowed from them."
    )]
    pub(super) fn unsupported_relocation_flag(&self) -> Option<&str> {
        if self.target != Target::WindowsMsvc {
            return None;
        }
        self.language_option
            .iter()
            .rfind(|option| Relocation::parse(option).is_some())
            .filter(|option| Relocation::parse(option) != Some(Relocation::Static))
            .map(String::as_str)
    }

    /// Reports `-mtail-call` and `-mno-tail-call` for a target other than
    /// WebAssembly, as Clang refuses them ("unsupported option '-mtail-call'
    /// for target ..."); GCC, which has no WebAssembly target, knows neither.
    /// Returns whether any was reported, each an error.
    pub(super) fn report_wasm_options_off_wasm(&self) -> bool {
        use super::driver::{
            Severity,
            report,
        };
        if self.target.is_wasm() {
            return false;
        }
        let gcc = CompilerIdentity::from(self.compiler_identity) == CompilerIdentity::Gcc;
        let triple = self.target.triple();
        let mut failed = false;
        for option in &self.language_option {
            let option = option.as_str();
            if !matches!(option, "-mtail-call" | "-mno-tail-call") {
                continue;
            }
            failed = true;
            if gcc {
                report(
                    self,
                    Severity::Error,
                    format_args!("unrecognized command-line option '{option}'"),
                );
            } else {
                report(
                    self,
                    Severity::Error,
                    format_args!("unsupported option '{option}' for target '{triple}'"),
                );
            }
        }
        failed
    }

    /// Reports the processor options the identity's compiler reports, before
    /// any job: for an x86-64 target, a `-march=` or `-mtune=` name it does
    /// not take, in its words and with the note that lists the valid names,
    /// and `-mcpu=`, which Clang refuses for x86 and GCC takes as a
    /// deprecated `-mtune=` ([`crate::target::processor_option_fault`]); for
    /// a WebAssembly target, a `-mcpu=` name Clang does not take, and
    /// `-mcpu=mvp`, whose code bcc does not generate. Returns whether any
    /// was an error.
    pub(super) fn report_processor_options(&self) -> bool {
        use super::driver::{
            Severity,
            report,
            report_compiler,
        };
        let clang = CompilerIdentity::from(self.compiler_identity) != CompilerIdentity::Gcc;
        let triple = self.target.triple();
        let mut failed = false;
        let mut arch = None;
        let mut tune = None;
        for option in &self.language_option {
            let option = option.as_str();
            if self.target.is_wasm() {
                let Some(name) = option.strip_prefix("-mcpu=") else {
                    continue;
                };
                failed = true;
                if name == "mvp" {
                    report(
                        self,
                        Severity::Error,
                        format_args!(
                            "'-mcpu=mvp' is not supported: bcc's WebAssembly code uses sign \
                             extension, non-trapping float-to-int conversion and bulk memory, \
                             which mvp lacks"
                        ),
                    );
                } else if crate::target::WASM_CPUS
                    .iter()
                    .any(|&(known, _)| known == name)
                {
                    failed = false;
                } else {
                    report_compiler(
                        self,
                        Severity::Error,
                        format_args!("unknown target CPU '{name}'"),
                    );
                    report_compiler(
                        self,
                        Severity::Note,
                        format_args!("valid target CPU values are: {}", crate::target::WASM_VALID),
                    );
                }
                continue;
            }
            // The driver's words come first, in order: Clang's refusal of
            // `-mcpu=` for x86, GCC's deprecation of it and GCC's missing
            // names. The compiler proper then checks the last `-march=` and
            // the last `-mtune=` (GCC's `-mcpu=` among them), in that order,
            // unless the driver failed; Clang checks the tuning only after
            // a processor it takes.
            if let Some(name) = option.strip_prefix("-mcpu=") {
                if clang {
                    // Clang's driver warns of the empty value before it
                    // refuses the option.
                    if name.is_empty() {
                        report(
                            self,
                            Severity::Warning,
                            format_args!(
                                "joined argument expects additional value: '-mcpu=' \
                                 [-Wunused-command-line-argument]"
                            ),
                        );
                    }
                    report(
                        self,
                        Severity::Error,
                        format_args!("unsupported option '-mcpu=' for target '{triple}'"),
                    );
                    failed = true;
                    continue;
                }
                if let Some(fault) = crate::target::processor_option_fault(option, clang) {
                    self.report_processor_fault(&fault);
                }
                if name.is_empty() {
                    let fault = crate::target::ProcessorFault::missing("-mcpu=");
                    self.report_processor_fault(&fault);
                    failed = true;
                } else {
                    tune = Some(("-mtune=", name));
                }
                continue;
            }
            let Some((switch, name)) = ["-march=", "-mtune="]
                .into_iter()
                .find_map(|switch| Some((switch, option.strip_prefix(switch)?)))
            else {
                continue;
            };
            if let Some(fault) =
                crate::target::processor_fault(switch, name, clang).filter(|fault| fault.driver)
            {
                self.report_processor_fault(&fault);
                failed |= fault.error;
            } else if switch == "-march=" {
                arch = Some((switch, name));
            } else {
                tune = Some((switch, name));
            }
        }
        if failed {
            return true;
        }
        for (switch, name) in [arch, tune].into_iter().flatten() {
            let Some(fault) = crate::target::processor_fault(switch, name, clang) else {
                continue;
            };
            self.report_processor_fault(&fault);
            failed |= fault.error;
            if clang && failed {
                break;
            }
        }
        failed
    }

    /// Reports one fault of a processor option: from the driver (`gcc:`) or
    /// the compiler proper (GCC's `cc1:`, Clang's front end), with the note
    /// that lists the valid names after an unknown one.
    fn report_processor_fault(&self, fault: &crate::target::ProcessorFault<'_>) {
        use super::driver::{
            Severity,
            report,
            report_compiler,
        };
        let severity = if fault.error {
            Severity::Error
        } else {
            Severity::Warning
        };
        if fault.driver {
            report(self, severity, format_args!("{fault}"));
        } else {
            report_compiler(self, severity, format_args!("{fault}"));
        }
        if let Some(note) = fault.note() {
            report_compiler(self, Severity::Note, format_args!("{note}"));
        }
    }

    /// Reports the x86 feature options a WebAssembly target has no use for,
    /// which leave no macros behind ([`Self::code_options`]). Clang refuses
    /// each in its own words, but for `-msse4.2` and `-msse4`, which it leaves
    /// unused, and reads `-mno-sse4` as `-mno-sse4.1`. GCC has no WebAssembly
    /// target; a GCC for a processor without these options says what it says of
    /// any option it doesn't know, and of a processor it doesn't know.
    /// Returns whether any was an error.
    pub(super) fn report_x86_options_on_wasm(&self) -> bool {
        use super::driver::{
            Severity,
            report,
        };
        if !self.target.is_wasm() {
            return false;
        }
        let gcc = CompilerIdentity::from(self.compiler_identity) == CompilerIdentity::Gcc;
        let triple = self.target.triple();
        let mut failed = false;
        for option in &self.language_option {
            let option = option.as_str();
            if !crate::target::is_feature_option(option)
                && !matches!(
                    LanguageFlag::parse(option),
                    Some(LanguageFlag::Baseline | LanguageFlag::BaselineOff)
                )
            {
                continue;
            }
            // `-mcpu=` names a WebAssembly processor
            // ([`Self::report_processor_options`]).
            if option.starts_with("-mcpu=") {
                continue;
            }
            if !gcc && (matches!(option, "-msse4.2" | "-msse4") || option.starts_with("-mtune=")) {
                report(
                    self,
                    Severity::Warning,
                    format_args!(
                        "argument unused during compilation: '{option}' \
                         [-Wunused-command-line-argument]"
                    ),
                );
                continue;
            }
            failed = true;
            match (gcc, option.strip_prefix("-march=")) {
                | (true, Some(architecture)) => report(
                    self,
                    Severity::Error,
                    format_args!("bad value '{architecture}' for '-march=' switch"),
                ),
                | (true, None) => report(
                    self,
                    Severity::Error,
                    format_args!("unrecognized command-line option '{option}'"),
                ),
                | (false, architecture) => {
                    let option = match option {
                        | _ if architecture.is_some() => "-march=",
                        | "-mno-sse4" => "-mno-sse4.1",
                        | other => other,
                    };
                    report(
                        self,
                        Severity::Error,
                        format_args!("unsupported option '{option}' for target '{triple}'"),
                    );
                },
            }
        }
        failed
    }

    /// Reports the bit-field signedness options under any identity but
    /// GCC's, which alone applies them
    /// ([`crate::configuration::CompilerConfiguration::unsigned_bit_fields`]),
    /// as Clang's driver does: Clang warns that it does not support
    /// `-funsigned-bitfields`, takes `-fsigned-bitfields`, its own
    /// behaviour, silently, and knows neither `-fno-` form. Under the TCC
    /// and MSVC identities, whose compilers have no such option, the
    /// warning says that plain bit-fields stay signed. Returns whether any
    /// was an error.
    pub(super) fn report_bit_field_signedness_options(&self) -> bool {
        use super::driver::{
            Severity,
            report,
        };
        let clang = match self.compiler_identity {
            | Identity::Gcc => return false,
            | Identity::Clang | Identity::ClangCl => true,
            | Identity::Msvc | Identity::Tcc => false,
        };
        let mut failed = false;
        for option in &self.language_option {
            match option.as_str() {
                | "-funsigned-bitfields" if clang => report(
                    self,
                    Severity::Warning,
                    format_args!("the clang compiler does not support '{option}'"),
                ),
                | "-funsigned-bitfields" => report(
                    self,
                    Severity::Warning,
                    format_args!(
                        "'{option}' is ignored: plain bit-fields are signed under this compiler \
                         identity; only GCC's makes them unsigned"
                    ),
                ),
                | "-fno-signed-bitfields" | "-fno-unsigned-bitfields" => {
                    failed = true;
                    report(
                        self,
                        Severity::Error,
                        format_args!("unknown argument: '{option}'"),
                    );
                },
                | _ => {},
            }
        }
        failed
    }

    /// Refuses, by name, each protection option whose protection the back
    /// end that writes the code would not give: bcc guards frames, probes
    /// large frames and marks control-flow targets only on its Linux
    /// targets, and its native back end writes neither the page probes of
    /// `-fstack-clash-protection` nor the `endbr64` and shadow-stack note of
    /// `-fcf-protection`. The program would otherwise build unprotected
    /// though the command line asked for the protection. A later
    /// `-fno-stack-protector`, `-fno-stack-clash-protection` or
    /// `-fcf-protection=none` takes the request back. Inspection views,
    /// `--emit=ir` and the interpreter, which stops an out-of-bounds access
    /// or a jump to a non-function itself, write no machine code and take
    /// them on any target. GCC manual, "Instrumentation Options" and "Code
    /// Gen Options". Without a C input (`c_input`) only the target decides:
    /// an assembly input goes to the assembler whatever the back end.
    /// Returns whether it refused any.
    pub(super) fn report_unprotected_code(&self, c_input: bool) -> bool {
        use super::{
            code_generation::{
                BackEnd,
                Emit,
            },
            driver::{
                Severity,
                report,
            },
        };
        // GCC's `-fcf-protection=check` is no value Clang knows.
        if CompilerIdentity::from(self.compiler_identity) != CompilerIdentity::Gcc
            && self
                .language_option
                .iter()
                .any(|option| option == "-fcf-protection=check")
        {
            report(
                self,
                Severity::Error,
                format_args!("invalid value 'check' in '-fcf-protection=check'"),
            );
            return true;
        }
        let generation = &self.code_generation;
        if !generation.requested()
            || generation.interpret
            || matches!(generation.emit, Some(Emit::Ir | Emit::IrAbi))
        {
            return false;
        }
        let back_end = if self.target.is_wasm() {
            BackEnd::Wasm
        } else {
            generation.backend
        };
        let linux = matches!(self.target, Target::LinuxGnu | Target::LinuxMusl);
        let gcc = CompilerIdentity::from(self.compiler_identity) == CompilerIdentity::Gcc;
        let mut stack_protector = None;
        let mut stack_clash = None;
        let (mut branch, mut shadow_stack) = (None, None);
        for option in &self.language_option {
            let option = option.as_str();
            match option {
                | "-fstack-protector"
                | "-fstack-protector-strong"
                | "-fstack-protector-all"
                | "-fstack-protector-explicit" => stack_protector = Some(option),
                | "-fno-stack-protector" => stack_protector = None,
                | "-fstack-clash-protection" => stack_clash = Some(option),
                | "-fno-stack-clash-protection" => stack_clash = None,
                | "-fcf-protection" | "-fcf-protection=full" => {
                    branch = Some(option);
                    shadow_stack = Some(option);
                },
                // As `hardening` reads them: GCC adds to what earlier
                // options asked for, and Clang replaces it.
                | "-fcf-protection=branch" => {
                    branch = Some(option);
                    shadow_stack = shadow_stack.filter(|_| gcc);
                },
                | "-fcf-protection=return" => {
                    branch = branch.filter(|_| gcc);
                    shadow_stack = Some(option);
                },
                | "-fcf-protection=none" => (branch, shadow_stack) = (None, None),
                | _ => {},
            }
        }
        let control_flow = match (branch, shadow_stack) {
            | (Some(first), Some(second)) => {
                let last = self
                    .language_option
                    .iter()
                    .rposition(|option| option == first || option == second);
                last.map(|index| self.language_option[index].as_str())
            },
            | (one, other) => one.or(other),
        };
        let native = back_end == BackEnd::Native && c_input;
        let refused = [
            (
                stack_protector,
                !linux,
                "bcc guards stack frames only on Linux targets",
            ),
            (
                stack_clash,
                !linux || native,
                "bcc probes large stack allocations only on Linux targets, with the LLVM back end",
            ),
            (
                control_flow,
                !linux || native,
                "bcc emits control-flow protection only on Linux targets, with the LLVM back end",
            ),
        ];
        let back_end = match back_end {
            | BackEnd::Llvm => "LLVM",
            | BackEnd::Native => "native",
            | BackEnd::Wasm => "WebAssembly",
        };
        let triple = self.target.triple();
        let mut failed = false;
        for (option, unprotected, reason) in refused {
            let Some(option) = option.filter(|_| unprotected) else {
                continue;
            };
            failed = true;
            report(
                self,
                Severity::Error,
                format_args!(
                    "'{option}' has no effect for target '{triple}' with the {back_end} back end: \
                     {reason}, so the program would not be protected"
                ),
            );
        }
        failed
    }

    /// Refuses by name the variants of `-finstrument-functions` bcc does not
    /// implement ([`is_unimplemented_instrumentation`]), which its command
    /// line reads so that the refusal can name them. Returns whether it
    /// refused any.
    pub(super) fn report_unimplemented_instrumentation(&self) -> bool {
        use super::driver::{
            Severity,
            report,
        };
        let mut failed = false;
        for option in &self.language_option {
            if is_unimplemented_instrumentation(option) {
                failed = true;
                report(
                    self,
                    Severity::Error,
                    format_args!(
                        "'{option}' is not supported: bcc's -finstrument-functions instruments \
                         every function without no_instrument_function, before inlining, at entry \
                         and exit"
                    ),
                );
            }
        }
        failed
    }

    /// Refuses `-fsplit-stack` by name where the code would not grow its
    /// stack: split stacks need the stack limit glibc reserves for them in
    /// the thread's control block (`%fs:0x70`, `tcbhead_t`'s
    /// `__private_ss`) and libgcc's `__morestack`, which bcc has only on
    /// `x86_64-unknown-linux-gnu`. Inspection views and `--emit=ir` write no
    /// code, and the interpreter keeps each call's frame in memory of its
    /// own rather than on a machine stack, so a program runs there whatever
    /// its stack needs, as split stacks promise, up to the interpreter's
    /// frame limit, which is the same with and without the option. With the
    /// LLVM back end it refuses `-fcf-protection`'s branch tracking beside
    /// it: LLVM 23 writes no `endbr64` where `__morestack` calls back into
    /// the function (GCC does), so indirect branch tracking would stop the
    /// program, and LLD cannot find a check behind an `endbr64` to adjust
    /// for a call into code without split stacks. (The native back end
    /// refuses `-fcf-protection` itself.) Returns whether it refused it.
    /// GNU extension: GCC manual, "Code Gen Options", `-fsplit-stack`; glibc
    /// `sysdeps/x86_64/nptl/tls.h`; libgcc `config/i386/morestack.S`.
    pub(super) fn report_split_stack(&self) -> bool {
        use super::{
            code_generation::Emit,
            driver::{
                Severity,
                report,
            },
        };
        let generation = &self.code_generation;
        if !generation.requested()
            || generation.interpret
            || matches!(generation.emit, Some(Emit::Ir | Emit::IrAbi))
            || !self.last_of("-fsplit-stack", "-fno-split-stack")
        {
            return false;
        }
        if self.target == Target::LinuxGnu {
            if generation.backend != BackEnd::Llvm || !self.hardening().branch_protection {
                return false;
            }
            report(
                self,
                Severity::Error,
                format_args!(
                    "'-fcf-protection' cannot be combined with '-fsplit-stack' with the LLVM back \
                     end: LLVM 23 places no endbr64 where __morestack calls back into each \
                     function, so indirect branch tracking would stop the program"
                ),
            );
            return true;
        }
        let triple = self.target.triple();
        report(
            self,
            Severity::Error,
            format_args!(
                "'-fsplit-stack' is not supported for target '{triple}': bcc's split stacks need \
                 glibc's stack limit in the thread control block and libgcc's __morestack, which \
                 only x86_64-unknown-linux-gnu has"
            ),
        );
        true
    }

    /// The library functions code generation may treat as builtins, from
    /// `-fbuiltin`, `-fno-builtin` and `-fno-builtin-NAME` in order, as
    /// GCC reads them. `-ffreestanding` allows none, which lowering applies.
    pub(super) fn library_builtins<'tu>(
        &self,
        arena: &'tu crate::util::bump::Bump,
    ) -> crate::configuration::LibraryBuiltins<'tu> {
        use crate::configuration::LibraryBuiltins;
        let mut none = false;
        let mut excluded = crate::util::bump::ArenaVec::new_in(arena);
        for option in &self.language_option {
            match option.as_str() {
                // As in GCC, `-fbuiltin` undoes `-fno-builtin` but keeps
                // the functions `-fno-builtin-NAME` named.
                | "-fbuiltin" => none = false,
                | "-fno-builtin" => none = true,
                | _ =>
                    if let Some(name) = option.strip_prefix("-fno-builtin-") {
                        excluded.push(&*arena.alloc_str(name));
                    },
            }
        }
        if none {
            LibraryBuiltins::None
        } else if excluded.is_empty() {
            LibraryBuiltins::All
        } else {
            LibraryBuiltins::Except(excluded.leak())
        }
    }

    /// The header GCC reads before the main file on a glibc target,
    /// `<stdc-predef.h>`, as its `TARGET_C_PREINCLUDE` names it: under the
    /// GCC identity, hosted, without `-nostdinc`, and only when the search
    /// finds it, since GCC ignores a missing one. Clang reads none.
    /// GCC internals: "Target Macros", `TARGET_C_PREINCLUDE`.
    /// <https://gcc.gnu.org/onlinedocs/gccint/Misc.html>
    #[expect(
        clippy::disallowed_methods,
        reason = "Startup probes the header directories once, joining a path."
    )]
    pub(super) fn preinclude(
        &self,
        search: &crate::headers::HeaderSearch<'_>,
    ) -> Option<&'static str> {
        const HEADER: &str = "stdc-predef.h";
        let configuration = self.configuration();
        (configuration.compiler_identity() == CompilerIdentity::Gcc
            && configuration.target() == Target::LinuxGnu
            && configuration.hosted()
            && self.search.standard_includes()
            && search
                .angled
                .iter()
                .chain(search.system)
                .chain(search.after)
                .any(|directory| directory.join(HEADER).is_file()))
        .then_some(HEADER)
    }

    pub(super) fn configure_preprocessing(&self, context: &mut Context<'_>) {
        let tu = context.tu_arena();
        context.preprocessing_options =
            tu.alloc_slice_fill_iter(self.preprocessing_option.iter().map(|option| {
                use crate::configuration::PreprocessingOption;
                let value = tu.alloc_str(&option[1..]);
                match option.as_bytes()[0] {
                    | b'D' => PreprocessingOption::Define(value),
                    | b'U' => PreprocessingOption::Undefine(value),
                    | _ => PreprocessingOption::Include(value),
                }
            }));
    }
}

/// Whether bcc implements the GCC-style `-W`, `-f`, `-pedantic` or
/// `-Werror` option `text` itself, rather than only accepting it for a
/// driver personality.
pub(super) fn implements_language_option(text: &str) -> bool {
    text.starts_with("-ftls-model=")
        || text.starts_with("-fdiagnostics-format=")
        || LanguageFlag::parse(text).is_some_and(|flag| {
            !matches!(
                flag,
                LanguageFlag::UnknownWarning | LanguageFlag::Baseline | LanguageFlag::BaselineOff
            )
        })
}

/// GCC's `-finstrument-functions-exclude-function-list=`,
/// `-finstrument-functions-exclude-file-list=` and
/// `-finstrument-functions-once`, and Clang's
/// `-finstrument-functions-after-inlining` and
/// `-finstrument-function-entry-bare`: variants of `-finstrument-functions`
/// bcc does not implement, which [`Cli::report_unimplemented_instrumentation`]
/// refuses by name. GCC manual, "Instrumentation Options"; Clang command line
/// reference.
fn is_unimplemented_instrumentation(text: &str) -> bool {
    text.starts_with("-finstrument-functions-exclude-function-list=")
        || text.starts_with("-finstrument-functions-exclude-file-list=")
        || matches!(
            text,
            "-finstrument-functions-once"
                | "-finstrument-functions-after-inlining"
                | "-finstrument-function-entry-bare"
        )
}

/// Whether `text` asks for a run-time check [`Cli::code_options`] gives Linux
/// alone, so that a personality warns about it on Windows.
pub(super) fn is_hardening_option(text: &str) -> bool {
    matches!(
        text,
        "-fstack-protector"
            | "-fstack-protector-strong"
            | "-fstack-protector-all"
            | "-fstack-protector-explicit"
            | "-fno-stack-protector"
            | "-fcf-protection"
            | "-fcf-protection=full"
            | "-fcf-protection=branch"
            | "-fcf-protection=return"
            | "-fcf-protection=none"
            | "-fcf-protection=check"
            | "-fstack-clash-protection"
            | "-fno-stack-clash-protection"
            | "-pg"
    ) || is_sanitizer_option(text)
}

/// Whether `text` asks for, or withdraws, a stack protector, stack-clash
/// probes or control-flow protection, which bcc's own command line refuses
/// where they would have no effect ([`Cli::report_unprotected_code`]).
pub(super) fn is_protection_option(text: &str) -> bool {
    text.starts_with("-fstack-protector")
        || text.starts_with("-fno-stack-protector")
        || text.starts_with("-fcf-protection")
        || matches!(
            text,
            "-fstack-clash-protection" | "-fno-stack-clash-protection"
        )
}

/// Whether `text` is a sanitizer option: `-f[no-]sanitize=`, its recovery
/// and trap lists, and their forms without a list. The personality checks
/// the names in it.
pub(super) fn is_sanitizer_option(text: &str) -> bool {
    SanitizerOption::parse(text).is_some()
}

/// Whether `text` chooses what GCC's or Clang's format writes. Each compiler
/// knows only some of these, and its personality checks which.
pub(super) fn is_diagnostic_presentation(text: &str) -> bool {
    matches!(
        text,
        "-fdiagnostics-show-caret"
            | "-fno-diagnostics-show-caret"
            | "-fcaret-diagnostics"
            | "-fno-caret-diagnostics"
            | "-fshow-column"
            | "-fno-show-column"
            | "-fdiagnostics-show-line-numbers"
            | "-fno-diagnostics-show-line-numbers"
            | "-fdiagnostics-show-option"
            | "-fno-diagnostics-show-option"
            | "-fdiagnostics-color"
            | "-fno-diagnostics-color"
            | "-fdiagnostics-color=always"
            | "-fdiagnostics-color=never"
            | "-fdiagnostics-color=auto"
            | "-fcolor-diagnostics"
            | "-fno-color-diagnostics"
            | "-fdiagnostics-fixit-info"
            | "-fno-diagnostics-fixit-info"
            | "-fdiagnostics-parseable-fixits"
            | "-fno-diagnostics-parseable-fixits"
            | "-fdiagnostics-plain-output"
    )
}

/// Which of reassociation, reciprocals and approximate functions the
/// floating-point options among `options` leave given up, in that order:
/// the options Clang refuses beside `-ffp-eval-method=`.
pub(super) fn eval_method_conflicts<'a>(options: impl IntoIterator<Item = &'a str>) -> [bool; 3] {
    let configuration = options
        .into_iter()
        .filter_map(LanguageFlag::parse)
        .fold(CompilerConfiguration::default(), |configuration, flag| {
            flag.apply(configuration)
        });
    [
        configuration.associative_math(),
        configuration.relaxes_floating_point(RelaxedFloatingPoint::ReciprocalMath),
        configuration.relaxes_floating_point(RelaxedFloatingPoint::ApproxFunc),
    ]
}

/// `--compiler-identity`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, clap::ValueEnum)]
pub(super) enum Identity {
    Clang,
    Gcc,
    Msvc,
    ClangCl,
    Tcc,
}

impl From<Identity> for CompilerIdentity {
    fn from(identity: Identity) -> Self {
        match identity {
            | Identity::Clang => Self::Clang,
            | Identity::Gcc => Self::Gcc,
            | Identity::Msvc => Self::Msvc,
            | Identity::ClangCl => Self::ClangCl,
            | Identity::Tcc => Self::Tcc,
        }
    }
}

/// `--diagnostic-format`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, clap::ValueEnum)]
pub(super) enum Format {
    Bcc,
    Clang,
    Gcc,
    /// `file(line,col):`, as clang-cl writes and `cl /diagnostics:column`.
    Msvc,
    /// `file(line):`, `cl /diagnostics:classic`.
    MsvcClassic,
    /// `file(line,col):` and the snippet, `cl /diagnostics:caret`.
    MsvcCaret,
    /// `file:line:`, without a snippet.
    Tcc,
}

impl From<Format> for DiagnosticFormat {
    fn from(format: Format) -> Self {
        match format {
            | Format::Bcc => Self::Bcc,
            | Format::Clang => Self::Clang,
            | Format::Gcc => Self::Gcc,
            | Format::Msvc => Self::Msvc {
                column: true,
                caret:  false,
            },
            | Format::MsvcClassic => Self::Msvc {
                column: false,
                caret:  false,
            },
            | Format::MsvcCaret => Self::Msvc {
                column: true,
                caret:  true,
            },
            | Format::Tcc => Self::Tcc,
        }
    }
}

/// A GCC language flag, which clap receives as `--language-option`.
#[derive(Clone, Copy)]
enum LanguageFlag {
    WarningsAsErrors(bool),
    WarningGroup(DiagnosticGroup, WarningOption),
    AllWarnings(bool),
    ExtraWarnings(bool),
    /// `-Wformat=0`, `-Wformat=1` or `-Wformat=2`.
    FormatLevel(u8),
    /// GCC's `-Wimplicit-fallthrough=` and its level from 0 to 5, which
    /// Clang does not know, with what a `-Werror=` (true) or `-Wno-error=`
    /// form of it says.
    ImplicitFallthroughLevel(u8, Option<bool>),
    UnknownWarning,
    /// `-Wfatal-errors` or `-Wno-fatal-errors`.
    FatalErrors(bool),
    /// `-Wsystem-headers` or `-Wno-system-headers`.
    SystemHeaders(bool),
    /// Clang's `-Weverything` or `-Wno-everything`.
    Everything(bool),
    /// `-pedantic`, which Clang reads apart from `-Wpedantic`.
    PedanticFlag,
    /// `-Wpedantic` (true) or `-Wno-pedantic` (false).
    Pedantic(bool),
    /// `-pedantic-errors`.
    PedanticErrors,
    /// A form of a warning option that only sets the mapping of the
    /// extension diagnostics it reaches, such as `-Wno-typedef-redefinition`,
    /// and whether its name is that of the group bcc models
    /// ([`ExtensionOptionName::coverage`]).
    ExtensionOption(ExtensionOptionName, WarningOption, bool),
    /// `-Werror=pedantic` (true) or `-Wno-error=pedantic` (false).
    PedanticAsError(bool),
    /// `-fms-extensions` or `-fno-ms-extensions`.
    MsvcExtensions(bool),
    /// `-fms-<feature>` or `-fno-ms-<feature>`.
    MsvcFeature(MsvcFeature, bool),
    /// `-fhosted` (true) or `-ffreestanding` (false).
    Hosted(bool),
    /// `-undef`: no macro but the standard `__STDC` ones is predefined.
    Undefine,
    /// `-fgnu89-inline` or `-fno-gnu89-inline`.
    Gnu89Inline(bool),
    /// `-fno-inline` (true) or `-finline` (false).
    NoInline(bool),
    /// `-fstrict-flex-arrays=N`, `-fstrict-flex-arrays` (3) or
    /// `-fno-strict-flex-arrays` (0).
    StrictFlexArrays(u8),
    /// `-fsigned-char` or `-fno-unsigned-char` (true), `-funsigned-char` or
    /// `-fno-signed-char` (false).
    CharSigned(bool),
    /// `-fshort-wchar` (true) or `-fno-short-wchar`.
    ShortWchar(bool),
    /// `-fshort-enums` (true) or `-fno-short-enums`.
    ShortEnums(bool),
    /// `-ffloatn-types` or `-fno-floatn-types`, bcc's own switch for the
    /// `_FloatN` keywords a GCC identity provides.
    InterchangeFloatTypes(bool),
    /// `-fno-signed-zeros`, `-freciprocal-math` and their relatives (true),
    /// or their opposites, such as `-fsigned-zeros`.
    RelaxedFloatingPoint(RelaxedFloatingPoint, bool),
    /// `-fsignaling-nans` (true) or `-fno-signaling-nans`.
    SignalingNans(bool),
    /// `-frounding-math` (true) or `-fno-rounding-math`.
    RoundingMath(bool),
    /// `-fexceptions` (true) or `-fno-exceptions`.
    Exceptions(bool),
    /// `-fnon-call-exceptions` (true) or `-fno-non-call-exceptions`.
    NonCallExceptions(bool),
    /// `--general-regs-only`, which GCC's `-mgeneral-regs-only` maps to.
    GeneralRegsOnly,
    /// `--user-interrupts`, which `-muintr` maps to.
    UserInterrupts,
    /// `-ffast-math`, `-funsafe-math-optimizations` or
    /// `-ffinite-math-only` (true), or their `-fno-` forms, which give up
    /// or restore the options they imply, in order with the others, as in
    /// GCC 13 and Clang.
    FloatingPointGroup(FloatingPointGroup, bool),
    /// `-fexcess-precision=standard` (true) or `=fast`.
    ExcessPrecisionStandard(bool),
    /// `-trigraphs` or `-ftrigraphs` (true), or `-fno-trigraphs`.
    Trigraphs(bool),
    /// `-fdollars-in-identifiers` (true) or `-fno-dollars-in-identifiers`.
    DollarIdentifiers(bool),
    /// `-fwrapv` (true), or `-fno-wrapv` and `-fstrict-overflow`.
    Wrapv(bool),
    /// `-ftrapv` (true) or `-fno-trapv`.
    Trapv(bool),
    /// `-fpack-struct=N`.
    PackStruct(u32),
    /// `-fpack-struct` (true) or `-fno-pack-struct`, which also clears N.
    PackAll(bool),
    /// `-mms-bitfields` (true) or `-mno-ms-bitfields`.
    MsBitfields(bool),
    /// GCC's `-fsso-struct=big-endian` (true), `little-endian` or `native`.
    StorageOrder(bool),
    /// GCC's `-funsigned-bitfields` or `-fno-signed-bitfields` (true), or
    /// `-fsigned-bitfields` or `-fno-unsigned-bitfields`.
    UnsignedBitFields(bool),
    /// `-fvisibility=default|hidden|protected|internal`.
    Visibility(crate::configuration::DefaultVisibility),
    /// `-fpermissive` (true) or `-fno-permissive`: GCC's C type-safety
    /// errors become warnings.
    Permissive(bool),
    /// `-fbuiltin`, `-fno-builtin` or `-fno-builtin-NAME`, which
    /// [`Cli::library_builtins`] reads in order.
    Builtins,
    /// A `-fpic`-family flag, which [`Cli::code_options`] reads in order.
    Relocation,
    /// `-f[no-]wrapv-pointer`, `-f[no-]delete-null-pointer-checks` or
    /// `-f[no-]common`, which [`Cli::code_assumptions`] reads in order, or
    /// `-f[no-]strict-volatile-bitfields`, `-f[no-]function-sections`,
    /// `-f[no-]data-sections`, `-f[no-]jump-tables`,
    /// `-f[no-]optimize-sibling-calls`, `-f[no-]asynchronous-unwind-tables`
    /// or `-f[no-]unwind-tables`, which [`Cli::code_options`] does, or
    /// `-f[no-]dwarf2-cfi-asm`, which [`Cli::configuration`] does.
    Code,
    /// An option [`Cli::diagnostic_presentation`] reads.
    Presentation,
    /// `-ferror-limit=N` (Clang's) or `-fmax-errors=N` (GCC's), which
    /// [`Cli::error_limit`] reads in order and
    /// [`Cli::report_option_values`] checks.
    ErrorLimit,
    /// `-ffp-contract=off`, `=on`, `=fast` or `=fast-honor-pragmas`
    /// ([`crate::configuration::CompilerConfiguration::with_contraction`]);
    /// `None` for another value, which [`Cli::report_option_values`]
    /// refuses.
    FpContract(Option<crate::configuration::FpContract>),
    /// A `-m` option for an instruction set every x86-64 processor has
    /// (`-msse2`, `-mfxsr`) or for the 64-bit ABI bcc's x86 targets use
    /// (`-m64`): what bcc's code already is. A WebAssembly target refuses
    /// it ([`Cli::report_x86_options_on_wasm`]).
    Baseline,
    /// `-mno-sse2` and the other options that take a baseline x86-64
    /// instruction set away, or `-m32`, which [`Cli::report_option_values`]
    /// refuses: bcc's x86-64 code needs them.
    BaselineOff,
    /// An option whose contract bcc's output meets as it is, so it changes
    /// nothing: `-f[no-]strict-aliasing` (bcc makes no type-based aliasing
    /// assumption and its LLVM IR carries no TBAA metadata, so it never uses
    /// the permission `-fstrict-aliasing` grants), `-fno-ident` (bcc writes
    /// no `.ident` directive).
    NoEffect,
}

impl LanguageFlag {
    fn parse(text: &str) -> Option<Self> {
        match text {
            | "-pedantic" => return Some(Self::PedanticFlag),
            | "-Wpedantic" => return Some(Self::Pedantic(true)),
            | "-pedantic-errors" => return Some(Self::PedanticErrors),
            | "-Werror=pedantic" => return Some(Self::PedanticAsError(true)),
            | "-Wno-error=pedantic" => return Some(Self::PedanticAsError(false)),
            // Clang reads an empty `-Werror=` specifier as `-Werror` itself
            // (`ProcessWarningOptions` in `Warnings.cpp`).
            | "-Werror" | "-Werror=" => return Some(Self::WarningsAsErrors(true)),
            | "-Wno-error" | "-Wno-error=" => return Some(Self::WarningsAsErrors(false)),
            | "-Wall" => return Some(Self::AllWarnings(true)),
            | "-Wno-all" => return Some(Self::AllWarnings(false)),
            | "-Wextra" | "-W" => return Some(Self::ExtraWarnings(true)),
            | "-Wno-extra" => return Some(Self::ExtraWarnings(false)),
            | "-Wno-pedantic" => return Some(Self::Pedantic(false)),
            | "-Wfatal-errors" => return Some(Self::FatalErrors(true)),
            | "-Wno-fatal-errors" => return Some(Self::FatalErrors(false)),
            | "-Wsystem-headers" => return Some(Self::SystemHeaders(true)),
            | "-Wno-system-headers" => return Some(Self::SystemHeaders(false)),
            | "-Weverything" => return Some(Self::Everything(true)),
            | "-Wno-everything" => return Some(Self::Everything(false)),
            // GCC's deprecated spelling, which Clang takes too.
            | "-Werror-implicit-function-declaration" =>
                return Some(Self::WarningGroup(
                    DiagnosticGroup::ImplicitFunctionDeclaration,
                    WarningOption::Error(true),
                )),
            | "-undef" => return Some(Self::Undefine),
            | "-fhosted" => return Some(Self::Hosted(true)),
            | "-ffreestanding" => return Some(Self::Hosted(false)),
            | "-fgnu89-inline" => return Some(Self::Gnu89Inline(true)),
            | "-fno-gnu89-inline" => return Some(Self::Gnu89Inline(false)),
            | "-fno-inline" => return Some(Self::NoInline(true)),
            | "-finline" => return Some(Self::NoInline(false)),
            | "-fstrict-flex-arrays" => return Some(Self::StrictFlexArrays(3)),
            | "-fno-strict-flex-arrays" => return Some(Self::StrictFlexArrays(0)),
            | "-fsigned-char" | "-fno-unsigned-char" => return Some(Self::CharSigned(true)),
            | "-funsigned-char" | "-fno-signed-char" => return Some(Self::CharSigned(false)),
            | "-fshort-wchar" => return Some(Self::ShortWchar(true)),
            | "-fno-short-wchar" => return Some(Self::ShortWchar(false)),
            | "-fshort-enums" => return Some(Self::ShortEnums(true)),
            | "-fno-short-enums" => return Some(Self::ShortEnums(false)),
            | "-ffloatn-types" => return Some(Self::InterchangeFloatTypes(true)),
            | "-fno-signed-zeros" | "-fsigned-zeros" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::NoSignedZeros,
                    text == "-fno-signed-zeros",
                )),
            | "-freciprocal-math" | "-fno-reciprocal-math" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::ReciprocalMath,
                    text == "-freciprocal-math",
                )),
            | "-fno-trapping-math" | "-ftrapping-math" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::NoTrappingMath,
                    text == "-fno-trapping-math",
                )),
            | "-fno-math-errno" | "-fmath-errno" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::NoMathErrno,
                    text == "-fno-math-errno",
                )),
            | "-fassociative-math" | "-fno-associative-math" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::AssociativeMath,
                    text == "-fassociative-math",
                )),
            | "-fcx-limited-range" | "-fno-cx-limited-range" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::CxLimitedRange,
                    text == "-fcx-limited-range",
                )),
            | "-fcx-fortran-rules" | "-fno-cx-fortran-rules" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::CxFortranRules,
                    text == "-fcx-fortran-rules",
                )),
            | "-fsignaling-nans" => return Some(Self::SignalingNans(true)),
            | "-fno-signaling-nans" => return Some(Self::SignalingNans(false)),
            | "-frounding-math" => return Some(Self::RoundingMath(true)),
            | "-fno-rounding-math" => return Some(Self::RoundingMath(false)),
            | "-fexceptions" => return Some(Self::Exceptions(true)),
            | "-fno-exceptions" => return Some(Self::Exceptions(false)),
            | "-fnon-call-exceptions" => return Some(Self::NonCallExceptions(true)),
            | "-fno-non-call-exceptions" => return Some(Self::NonCallExceptions(false)),
            | "--general-regs-only" => return Some(Self::GeneralRegsOnly),
            | "--user-interrupts" => return Some(Self::UserInterrupts),
            | "-fno-honor-nans" | "-fhonor-nans" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::NoNans,
                    text == "-fno-honor-nans",
                )),
            | "-fno-honor-infinities" | "-fhonor-infinities" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::NoInfinities,
                    text == "-fno-honor-infinities",
                )),
            | "-fapprox-func" | "-fno-approx-func" =>
                return Some(Self::RelaxedFloatingPoint(
                    RelaxedFloatingPoint::ApproxFunc,
                    text == "-fapprox-func",
                )),
            | "-fexcess-precision=standard" | "-fexcess-precision=fast" =>
                return Some(Self::ExcessPrecisionStandard(
                    text == "-fexcess-precision=standard",
                )),
            | "-ffast-math" | "-fno-fast-math" =>
                return Some(Self::FloatingPointGroup(
                    FloatingPointGroup::Fast,
                    text == "-ffast-math",
                )),
            | "-funsafe-math-optimizations" | "-fno-unsafe-math-optimizations" =>
                return Some(Self::FloatingPointGroup(
                    FloatingPointGroup::Unsafe,
                    text == "-funsafe-math-optimizations",
                )),
            | "-ffinite-math-only" | "-fno-finite-math-only" =>
                return Some(Self::FloatingPointGroup(
                    FloatingPointGroup::Finite,
                    text == "-ffinite-math-only",
                )),
            | "-fno-floatn-types" => return Some(Self::InterchangeFloatTypes(false)),
            | "-trigraphs" | "-ftrigraphs" => return Some(Self::Trigraphs(true)),
            | "-fno-trigraphs" => return Some(Self::Trigraphs(false)),
            | "-fdollars-in-identifiers" => return Some(Self::DollarIdentifiers(true)),
            | "-fno-dollars-in-identifiers" => return Some(Self::DollarIdentifiers(false)),
            // `-f[no-]strict-overflow` also sets the pointer option, which
            // `Cli::code_assumptions` reads.
            | "-fwrapv" | "-fno-strict-overflow" => return Some(Self::Wrapv(true)),
            | "-fno-wrapv" | "-fstrict-overflow" => return Some(Self::Wrapv(false)),
            | "-ftrapv" => return Some(Self::Trapv(true)),
            | "-fno-trapv" => return Some(Self::Trapv(false)),
            | "-fwrapv-pointer"
            | "-fno-wrapv-pointer"
            | "-fdelete-null-pointer-checks"
            | "-fno-delete-null-pointer-checks"
            | "-fcommon"
            | "-fno-common"
            | "-fstrict-volatile-bitfields"
            | "-fno-strict-volatile-bitfields"
            | "-ffunction-sections"
            | "-fno-function-sections"
            | "-fdata-sections"
            | "-fno-data-sections"
            | "-fjump-tables"
            | "-fno-jump-tables"
            | "-foptimize-sibling-calls"
            | "-fno-optimize-sibling-calls"
            | "-fasynchronous-unwind-tables"
            | "-fno-asynchronous-unwind-tables"
            | "-funwind-tables"
            | "-fno-unwind-tables"
            | "-masm=intel"
            | "-masm=att"
            | "-mtail-call"
            | "-mno-tail-call"
            | "-fno-omit-frame-pointer"
            | "-fomit-frame-pointer"
            | "-fsplit-stack"
            | "-fno-split-stack"
            | "-finstrument-functions"
            | "-fno-instrument-functions" => return Some(Self::Code),
            | _ if is_unimplemented_instrumentation(text) => return Some(Self::Code),
            | _ if is_hardening_option(text) => return Some(Self::Code),
            | _ if is_diagnostic_presentation(text) => return Some(Self::Presentation),
            | "-fstrict-aliasing" | "-fno-strict-aliasing" | "-fno-ident" =>
                return Some(Self::NoEffect),
            // [`Cli::configuration`] reads the last of the two.
            | "-fdwarf2-cfi-asm" | "-fno-dwarf2-cfi-asm" => return Some(Self::Code),
            | "-mmmx" | "-msse" | "-msse2" | "-mfxsr" | "-m80387" | "-mx87" | "-m64" =>
                return Some(Self::Baseline),
            | "-mno-mmx" | "-mno-sse" | "-mno-sse2" | "-mno-fxsr" | "-mno-80387" | "-mno-x87"
            | "-m32" => return Some(Self::BaselineOff),
            | _ if crate::target::is_feature_option(text)
                || text == crate::target::UNKNOWN_VECTOR_ABI
                || text.starts_with(crate::target::LENT_FEATURES)
                || text.starts_with(crate::target::RESTORED_FEATURE) =>
                return Some(Self::Code),
            | "-fbuiltin" | "-fno-builtin" => return Some(Self::Builtins),
            | "-fpermissive" => return Some(Self::Permissive(true)),
            | "-fno-permissive" => return Some(Self::Permissive(false)),
            | "-fpack-struct" => return Some(Self::PackAll(true)),
            | "-fno-pack-struct" => return Some(Self::PackAll(false)),
            | "-funsigned-bitfields" | "-fno-signed-bitfields" =>
                return Some(Self::UnsignedBitFields(true)),
            | "-fsigned-bitfields" | "-fno-unsigned-bitfields" =>
                return Some(Self::UnsignedBitFields(false)),
            | "-mms-bitfields" => return Some(Self::MsBitfields(true)),
            | "-mno-ms-bitfields" => return Some(Self::MsBitfields(false)),
            | _ => {},
        }
        if text
            .strip_prefix("-fno-builtin-")
            .is_some_and(|name| !name.is_empty())
        {
            return Some(Self::Builtins);
        }
        if let Some(level) = text.strip_prefix("-fstrict-flex-arrays=") {
            return match level {
                | "0" | "1" | "2" | "3" => level.parse().ok().map(Self::StrictFlexArrays),
                | _ => None,
            };
        }
        if text.starts_with("-ferror-limit=") || text.starts_with("-fmax-errors=") {
            return Some(Self::ErrorLimit);
        }
        if let Some(value) = text.strip_prefix("-ffp-contract=") {
            use crate::configuration::FpContract as F;
            return Some(Self::FpContract(match value {
                | "off" => Some(F::Off),
                | "on" => Some(F::On),
                | "fast" => Some(F::Fast),
                | "fast-honor-pragmas" => Some(F::FastHonorPragmas),
                | _ => None,
            }));
        }
        if let Some(value) = text.strip_prefix("-fvisibility=") {
            use crate::configuration::DefaultVisibility as V;
            return match value {
                | "default" => Some(Self::Visibility(V::Default)),
                | "hidden" | "internal" => Some(Self::Visibility(V::Hidden)),
                | "protected" => Some(Self::Visibility(V::Protected)),
                | _ => None,
            };
        }
        if let Some(value) = text.strip_prefix("-fsso-struct=") {
            return match value {
                | "big-endian" => Some(Self::StorageOrder(true)),
                | "little-endian" | "native" => Some(Self::StorageOrder(false)),
                | _ => None,
            };
        }
        if let Some(value) = text.strip_prefix("-fpack-struct=") {
            return match value {
                | "1" | "2" | "4" | "8" | "16" => value.parse().ok().map(Self::PackStruct),
                | _ => None,
            };
        }
        if Relocation::parse(text).is_some() {
            return Some(Self::Relocation);
        }
        if let Some(text) = text.strip_prefix("-W") {
            // GCC's `-Werror=implicit-fallthrough=N` sets the level as it
            // makes the warning an error, and the `-Wno-error=` form names
            // the option by a level it leaves alone. The level is any
            // spelling GCC reads of a number from 0 to 5 (`03`, `0x3`).
            let leveled = |name: &str, error| {
                let level = name.strip_prefix("implicit-fallthrough=")?;
                Some(
                    match crate::configuration::gcc_integral_argument(level)
                        .and_then(|level| u8::try_from(level).ok())
                    {
                        | Some(level @ 0..=5) => Self::ImplicitFallthroughLevel(level, error),
                        | _ => Self::UnknownWarning,
                    },
                )
            };
            let (name, option) = if let Some(name) = text.strip_prefix("error=") {
                if let Some(flag) = leveled(name, Some(true)) {
                    return Some(flag);
                }
                (name, WarningOption::Error(true))
            } else if let Some(name) = text.strip_prefix("no-error=") {
                if let Some(flag) = leveled(name, Some(false)) {
                    return Some(flag);
                }
                (name, WarningOption::Error(false))
            } else if let Some(name) = text.strip_prefix("no-") {
                (name, WarningOption::Enable(false))
            } else if let Some(level) = text.strip_prefix("unused-const-variable=") {
                // GCC's level: 0 is off; level 1, which `-Wunused` gives C, and
                // level 2 differ in headers, which bcc does not report.
                return Some(if matches!(level, "0" | "1" | "2") {
                    Self::WarningGroup(
                        DiagnosticGroup::UnusedConstVariable,
                        WarningOption::Enable(level != "0"),
                    )
                } else {
                    Self::UnknownWarning
                });
            } else if let Some(level) = text.strip_prefix("format=") {
                // The levels of GCC's `-Wformat=` and Clang's groups:
                // `-Wformat=0` is `-Wno-format`, 1 is `-Wformat`, and 2 adds
                // `-Wformat-security` and `-Wformat-nonliteral`.
                return Some(match level {
                    | "0" | "1" | "2" => Self::FormatLevel(level.as_bytes()[0] - b'0'),
                    | _ => Self::UnknownWarning,
                });
            } else if text.starts_with("implicit-fallthrough=") {
                // GCC's level says which comments stand for a `fallthrough`
                // statement; 0 is `-Wno-implicit-fallthrough`.
                return leveled(text, None);
            } else if let Some(level) = text.strip_prefix("normalized=") {
                // GCC's level: `none` turns the check off, and the others
                // all report the one case bcc detects.
                return Some(if matches!(level, "none" | "id" | "nfc" | "nfkc") {
                    Self::WarningGroup(
                        DiagnosticGroup::Normalized,
                        WarningOption::Enable(level != "none"),
                    )
                } else {
                    Self::UnknownWarning
                });
            } else {
                (text, WarningOption::Enable(true))
            };
            // GCC's `-Waddress` and Clang's group around
            // `-Wpointer-bool-conversion`, the part of them bcc reports.
            let group = if name == "address" {
                Some(DiagnosticGroup::PointerBoolConversion)
            } else {
                DiagnosticGroup::parse(name)
            };
            return Some(match group {
                | Some(group) => Self::WarningGroup(group, option),
                | None => ExtensionOptionName::parse(name)
                    .map_or(Self::UnknownWarning, |(name, whole)| {
                        Self::ExtensionOption(name, option, whole)
                    }),
            });
        }
        let (name, enabled) = text
            .strip_prefix("-fms-")
            .map(|name| (name, true))
            .or_else(|| text.strip_prefix("-fno-ms-").map(|name| (name, false)))?;
        if name == "extensions" {
            Some(Self::MsvcExtensions(enabled))
        } else {
            MsvcFeature::parse(name).map(|feature| Self::MsvcFeature(feature, enabled))
        }
    }

    /// Whether the flag sets a floating-point aspect an `optimize` list's
    /// level can reset (`configuration/optimize.rs`).
    const fn sets_floating_point(self) -> bool {
        matches!(
            self,
            Self::RelaxedFloatingPoint(..)
                | Self::SignalingNans(_)
                | Self::RoundingMath(_)
                | Self::FloatingPointGroup(..)
        )
    }

    fn apply(self, configuration: CompilerConfiguration) -> CompilerConfiguration {
        match self {
            | Self::UnknownWarning
            | Self::Relocation
            | Self::Code
            | Self::Presentation
            | Self::NoEffect
            | Self::ErrorLimit
            | Self::FpContract(None)
            | Self::Baseline
            | Self::BaselineOff
            | Self::Builtins => configuration,
            | Self::FpContract(Some(contraction)) =>
                configuration.with_contraction(Some(contraction)),
            // GCC's and Clang's `-Wall` hold `-Wimplicit` and
            // `-Wreturn-mismatch`, each in its own way.
            | Self::AllWarnings(enabled) => configuration.with_all_warnings(enabled),
            | Self::ExtraWarnings(enabled) => configuration
                .with_extra_warnings(enabled)
                .with_fallthrough_comments_under_extra(enabled),
            | Self::WarningsAsErrors(enabled) => configuration.with_warnings_as_errors(enabled),
            // GCC's `-Werror=extra` is also `-Wextra`, and the unnumbered
            // forms of `-Wimplicit-fallthrough` name its level 3 or 0.
            | Self::WarningGroup(group, option) => {
                // Clang's `-Wreturn-local-addr` is an alias of its
                // `-Wreturn-stack-address` (`DiagnosticGroups.td`).
                let group = if group == DiagnosticGroup::ReturnLocalAddr
                    && configuration.compiler_identity() != CompilerIdentity::Gcc
                {
                    DiagnosticGroup::ReturnStackAddress
                } else {
                    group
                };
                let configuration = configuration.with_warning_option(group, option);
                match (group, option) {
                    | (DiagnosticGroup::Extra, WarningOption::Error(true)) =>
                        configuration.with_fallthrough_comments_under_extra(true),
                    | (
                        DiagnosticGroup::ImplicitFallthrough,
                        WarningOption::Enable(true) | WarningOption::Error(true),
                    ) => configuration.with_fallthrough_comment_level(3),
                    | (DiagnosticGroup::ImplicitFallthrough, WarningOption::Enable(false)) =>
                        configuration.with_fallthrough_comment_level(0),
                    | _ => configuration,
                }
            },
            | Self::FormatLevel(level) => configuration.with_format_level(level),
            // Clang does not know the option with a level.
            | Self::ImplicitFallthroughLevel(level, error) =>
                if configuration.compiler_identity() == CompilerIdentity::Gcc {
                    configuration.with_implicit_fallthrough_level(level, error)
                } else {
                    configuration
                },
            | Self::FatalErrors(enabled) => configuration.with_fatal_errors(enabled),
            | Self::SystemHeaders(enabled) => configuration.with_system_header_warnings(enabled),
            | Self::Everything(true) => configuration.with_everything(true),
            | Self::Everything(false) =>
                configuration.with_everything(false).with_extension_option(
                    ExtensionOptionName::Everything,
                    WarningOption::Enable(false),
                ),
            | Self::PedanticFlag => configuration.with_pedantic(true).with_pedantic_flag(),
            | Self::Pedantic(enabled) =>
                configuration.with_pedantic(enabled).with_extension_option(
                    ExtensionOptionName::Pedantic,
                    WarningOption::Enable(enabled),
                ),
            | Self::PedanticErrors => configuration.with_pedantic_errors().with_extension_option(
                ExtensionOptionName::PedanticErrors,
                WarningOption::Error(true),
            ),
            | Self::PedanticAsError(error) => if error {
                configuration.with_werror_pedantic()
            } else {
                configuration.with_pedantic_as_error(false)
            }
            .with_extension_option(ExtensionOptionName::Pedantic, WarningOption::Error(error)),
            | Self::ExtensionOption(name, option, _) =>
                configuration.with_extension_option(name, option),
            | Self::MsvcExtensions(enabled) => configuration.with_msvc_extensions(enabled),
            | Self::MsvcFeature(feature, enabled) =>
                configuration.with_msvc_feature(feature, enabled),
            | Self::Hosted(hosted) => configuration.with_hosted(hosted),
            | Self::Undefine => configuration.with_standard_macros_only(),
            | Self::Gnu89Inline(enabled) => configuration.with_gnu89_inline(enabled),
            | Self::NoInline(enabled) => configuration.with_no_inline(enabled),
            | Self::StrictFlexArrays(level) => configuration.with_strict_flex_arrays(level),
            | Self::CharSigned(signed) => configuration.with_char_signed(signed),
            | Self::ShortWchar(enabled) => configuration.with_short_wchar(enabled),
            | Self::ShortEnums(enabled) => configuration.with_short_enums(enabled),
            | Self::InterchangeFloatTypes(enabled) =>
                configuration.with_interchange_float_types(enabled),
            | Self::RelaxedFloatingPoint(option, relaxed) =>
                configuration.with_relaxed_floating_point(option, relaxed),
            | Self::SignalingNans(enabled) => configuration.with_signaling_nans(enabled),
            | Self::RoundingMath(enabled) => configuration.with_rounding_math(enabled),
            | Self::Exceptions(enabled) => configuration.with_exceptions(enabled),
            | Self::NonCallExceptions(enabled) => configuration.with_non_call_exceptions(enabled),
            | Self::GeneralRegsOnly => configuration.with_general_regs_only(true),
            | Self::UserInterrupts => configuration.with_user_interrupts(true),
            | Self::FloatingPointGroup(group, relaxed) => group.apply(configuration, relaxed),
            | Self::ExcessPrecisionStandard(standard) =>
                configuration.with_standard_excess_precision(standard),
            | Self::Trigraphs(enabled) => configuration.with_trigraphs(enabled),
            | Self::DollarIdentifiers(enabled) => configuration.with_dollar_identifiers(enabled),
            | Self::Wrapv(enabled) => configuration.with_wrapv(enabled),
            | Self::Trapv(enabled) => configuration.with_trapv(enabled),
            | Self::PackStruct(alignment) => configuration.with_default_pack(alignment),
            | Self::PackAll(true) => configuration.with_pack_structures(true),
            | Self::PackAll(false) => configuration
                .with_pack_structures(false)
                .with_default_pack(0),
            | Self::MsBitfields(enabled) => configuration.with_ms_bitfields(enabled),
            | Self::StorageOrder(big_endian) => configuration.with_big_endian_records(big_endian),
            | Self::UnsignedBitFields(enabled) => configuration.with_unsigned_bit_fields(enabled),
            | Self::Visibility(visibility) => configuration.with_default_visibility(visibility),
            | Self::Permissive(enabled) => configuration.with_permissive(enabled),
        }
    }
}

#[derive(Args)]
#[group(required = true, multiple = false)]
#[expect(
    clippy::disallowed_types,
    reason = "clap's derived parser owns the input string and the input file path."
)]
pub(super) struct CliInput {
    /// Input string to be parsed.
    #[clap(
        short,
        long,
        conflicts_with = "input_files",
        allow_hyphen_values = true
    )]
    pub(super) input:       Option<String>,
    /// Input files: C sources, `-` for stdin, assembly, and the objects,
    /// archives and libraries to link.
    #[clap(conflicts_with = "input")]
    pub(super) input_files: Vec<PathBuf>,
    /// Link the linker inputs and options alone (-lLIB, -Wl,ARGS), with no
    /// input file, as GCC and Clang link when the command line names no
    /// other input (`gcc -Wl,--version`); the personalities pass it.
    #[clap(long, hide = true)]
    pub(super) link_only:   bool,
}

/// The seconds since the Unix epoch that `__DATE__` and `__TIME__` spell,
/// or `None` for a malformed `SOURCE_DATE_EPOCH`, which is ignored.
#[derive(Debug, Clone, Copy)]
pub(super) struct SourceDateEpoch(Option<i64>);

/// Exact clang-style explanation, deliberately omitting deprecated aliases.
pub(super) const STANDARD_NOTES: &str =
    "note: use 'c89', 'c90', or 'iso9899:1990' for 'ISO C 1990' standard\nnote: use \
     'iso9899:199409' for 'ISO C 1990 with amendment 1' standard\nnote: use 'gnu89' or 'gnu90' \
     for 'ISO C 1990 with GNU extensions' standard\nnote: use 'c99' or 'iso9899:1999' for 'ISO C \
     1999' standard\nnote: use 'gnu99' for 'ISO C 1999 with GNU extensions' standard\nnote: use \
     'c11' or 'iso9899:2011' for 'ISO C 2011' standard\nnote: use 'gnu11' for 'ISO C 2011 with \
     GNU extensions' standard\nnote: use 'c17', 'iso9899:2017', 'c18', or 'iso9899:2018' for 'ISO \
     C 2017' standard\nnote: use 'gnu17' or 'gnu18' for 'ISO C 2017 with GNU extensions' \
     standard\nnote: use 'c23' or 'iso9899:2024' for 'ISO C 2023' standard\nnote: use 'gnu23' for \
     'ISO C 2023 with GNU extensions' standard\nnote: use 'c2y' for 'Working Draft for ISO C2y' \
     standard\nnote: use 'gnu2y' for 'Working Draft for ISO C2y with GNU extensions' standard\n";

#[derive(Clone)]
pub(super) struct StandardParser;

#[derive(Clone)]
pub(super) struct TargetParser;

/// Parses `-ftls-model=MODEL`, which clap receives as `--tls-model`.
#[derive(Clone)]
pub(super) struct TlsModelParser;

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Clap owns startup arguments outside compilation arenas."
)]
pub(super) fn preprocessing_option(value: &str) -> Result<String, &'static str> {
    if matches!(value.as_bytes().first(), Some(b'D' | b'U' | b'I')) {
        Ok(value.to_owned())
    } else {
        Err("invalid startup preprocessing operation")
    }
}

/// GCC's single-dash header search options, which clap receives with two
/// dashes. The first three take a directory, separately or joined.
const SINGLE_DASH_SEARCH_FLAGS: [&str; 6] = [
    "iquote",
    "isystem",
    "idirafter",
    "nostdinc",
    "nostdlibinc",
    "nobuiltininc",
];

/// GCC's linker options without an operand, which the driver passes to the
/// link in order with the inputs.
const SINGLE_DASH_LINKER_OPTIONS: [&str; 10] = [
    "-r",
    "-static",
    "-static-pie",
    "-nostdlib",
    "-nostartfiles",
    "-nodefaultlibs",
    "-rdynamic",
    "-pthread",
    "-static-libgcc",
    "-shared-libgcc",
];

/// The error limit Clang's driver passes its compiler unless the command
/// line gives one (`Clang::ConstructJob`): 19 errors, then the fatal error
/// that stops the compilation, 20 in all.
const CLANG_ERROR_LIMIT: u32 = 19;

/// The limit `option` sets, if it is `-ferror-limit=N` or `-fmax-errors=N`,
/// or why its compiler refuses the value. Clang reads `N` as LLVM reads an
/// unsigned integer of any radix (`0x1f`, `017`); GCC as
/// [`gcc_integral_argument`] does, up to `INT_MAX`, but takes the
/// saturated value of an overlong number as the largest `unsigned`.
fn error_limit_value(option: &str) -> Option<Result<u32, ErrorLimitFault<'_>>> {
    if let Some(value) = option.strip_prefix("-ferror-limit=") {
        return Some(clang_unsigned(value).ok_or(ErrorLimitFault::Clang(value)));
    }
    let value = option.strip_prefix("-fmax-errors=")?;
    Some(match crate::configuration::gcc_integral_argument(value) {
        | _ if value.is_empty() => Err(ErrorLimitFault::GccMissing),
        | Some(-1) => Ok(u32::MAX),
        | Some(limit) => match u32::try_from(limit) {
            | Ok(limit) if i32::try_from(limit).is_ok() => Ok(limit),
            | Ok(_) => Err(ErrorLimitFault::GccTooBig),
            | Err(_) if limit > 0 => Err(ErrorLimitFault::GccTooBig),
            | Err(_) => Err(ErrorLimitFault::GccNotInteger),
        },
        | None => Err(ErrorLimitFault::GccNotInteger),
    })
}

/// `text` as LLVM's `StringRef::getAsInteger` reads an `unsigned` with
/// radix 0: `0x` or `0X` hexadecimal, `0b` or `0B` binary, `0o` or a
/// leading `0` octal, and decimal otherwise, with no sign or space.
fn clang_unsigned(text: &str) -> Option<u32> {
    let (digits, radix) =
        if let Some(digits) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            (digits, 16)
        } else if let Some(digits) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
            (digits, 2)
        } else if let Some(digits) = text.strip_prefix("0o") {
            (digits, 8)
        } else if text.len() > 1
            && let Some(digits) = text.strip_prefix('0')
        {
            (digits, 8)
        } else {
            (text, 10)
        };
    if digits.is_empty() || !digits.chars().all(|digit| digit.is_digit(radix)) {
        return None;
    }
    u32::from_str_radix(digits, radix).ok()
}

/// Why the compiler of an error-limit option refuses its value, in its
/// words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ErrorLimitFault<'a> {
    /// Clang's `-ferror-limit=` with this value.
    Clang(&'a str),
    /// GCC's `-fmax-errors=` with no value.
    GccMissing,
    /// GCC's `-fmax-errors=` with no non-negative integer.
    GccNotInteger,
    /// GCC's `-fmax-errors=` past `INT_MAX`.
    GccTooBig,
}

impl std::fmt::Display for ErrorLimitFault<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            | Self::Clang(value) => write!(
                f,
                "invalid integral value '{value}' in '-ferror-limit {value}'"
            ),
            | Self::GccMissing => f.write_str("missing argument to '-fmax-errors='"),
            | Self::GccNotInteger =>
                f.write_str("argument to '-fmax-errors=' should be a non-negative integer"),
            | Self::GccTooBig =>
                f.write_str("argument to '-fmax-errors=' is bigger than 2147483647"),
        }
    }
}

/// GCC's single-dash link options, which clap receives with two dashes:
/// `-shared` would otherwise read as `-s hared`.
const SINGLE_DASH_LINK_FLAGS: [&str; 3] = ["shared", "pie", "no-pie"];

/// The seconds since the Unix epoch that a date can represent.
const SOURCE_DATE_EPOCH_RANGE: RangeInclusive<i64> =
    DateTime::<Utc>::MIN_UTC.timestamp()..=DateTime::<Utc>::MAX_UTC.timestamp();

/// Parses a [`SourceDateEpoch`]: a decimal integer with an optional sign and
/// surrounding whitespace, within [`SOURCE_DATE_EPOCH_RANGE`]. The
/// `SOURCE_DATE_EPOCH` variable ignores any other value, as reproducible
/// builds expect and as the preprocessor did when it read the variable
/// itself; the `--source-date-epoch` flag rejects it.
#[derive(Debug, Clone, Copy)]
pub(super) struct SourceDateEpochParser;

impl TypedValueParser for TargetParser {
    type Value = Target;

    fn parse_ref(
        &self,
        _cmd: &Command,
        _arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Self::Value, clap::Error> {
        value.to_str().and_then(Target::parse).ok_or_else(|| {
            clap::Error::raw(
                clap::error::ErrorKind::InvalidValue,
                "unsupported target triple; supported targets: x86_64-unknown-linux-gnu, \
                 x86_64-unknown-linux-musl, x86_64-w64-windows-gnu (aliases: x86_64-w64-mingw32, \
                 x86_64-pc-windows-gnu), x86_64-pc-windows-msvc",
            )
        })
    }
}

impl TypedValueParser for TlsModelParser {
    type Value = TlsModel;

    #[expect(
        clippy::disallowed_macros,
        reason = "Clap argument errors own their startup message."
    )]
    fn parse_ref(
        &self,
        _cmd: &Command,
        _arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<TlsModel, clap::Error> {
        value.to_str().and_then(TlsModel::parse).ok_or_else(|| {
            // Clang's wording, with the accepted models.
            clap::Error::raw(
                clap::error::ErrorKind::InvalidValue,
                format!(
                    "invalid value '{}' in '-ftls-model={}'\nnote: use 'global-dynamic', \
                     'local-dynamic', 'initial-exec', or 'local-exec'\n",
                    value.to_string_lossy(),
                    value.to_string_lossy()
                ),
            )
        })
    }
}

impl TypedValueParser for StandardParser {
    type Value = LanguageMode;

    #[expect(
        clippy::disallowed_macros,
        reason = "Clap argument errors own their startup message."
    )]
    fn parse_ref(
        &self,
        _cmd: &Command,
        _arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<LanguageMode, clap::Error> {
        value.to_str().and_then(LanguageMode::parse).ok_or_else(|| {
            clap::Error::raw(
                clap::error::ErrorKind::InvalidValue,
                format!(
                    "invalid value '{}' in '-std={}'\n{STANDARD_NOTES}",
                    value.to_string_lossy(),
                    value.to_string_lossy()
                ),
            )
        })
    }
}

impl TypedValueParser for SourceDateEpochParser {
    type Value = SourceDateEpoch;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Self::Value, clap::Error> {
        self.parse_ref_(cmd, arg, value, ValueSource::CommandLine)
    }

    fn parse_ref_(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
        source: ValueSource,
    ) -> Result<Self::Value, clap::Error> {
        let seconds = value
            .to_str()
            .and_then(|value| value.trim().parse::<i64>().ok())
            .filter(|seconds| SOURCE_DATE_EPOCH_RANGE.contains(seconds));
        if seconds.is_some() || source == ValueSource::EnvVariable {
            return Ok(SourceDateEpoch(seconds));
        }
        // Clap's own integer parser explains why the value is invalid.
        RangedI64ValueParser::<i64>::new()
            .range(SOURCE_DATE_EPOCH_RANGE)
            .parse_ref(cmd, arg, value)
            .map(|seconds| SourceDateEpoch(Some(seconds)))
    }
}

/// GCC's and Clang's `-g` options as the driver's, read in order as they do:
/// `-g0` turns debug information off and any other level turns it on, a plain
/// `-g`, `-ggdb` or `-gdwarf-N` keeps a level already asked for, and
/// `-gtoggle`, which the compilers apply last, flips the result.
#[derive(Default)]
struct DebugFlags {
    level:   u8,
    toggled: bool,
}

impl DebugFlags {
    /// Translates `text` if it is a debug option the driver acts on.
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "Startup argv normalization owns OS strings beside clap."
    )]
    fn read(&mut self, text: &str, normalized: &mut Vec<std::ffi::OsString>) -> bool {
        match text {
            | "-g" | "-ggdb" => self.keep_or_default(normalized),
            | "-gdwarf" => {
                self.keep_or_default(normalized);
                normalized.push("--dwarf-version=5".into());
            },
            | "-gline-tables-only" | "-gmlt" => self.set(1, normalized),
            | "-gtoggle" => {
                self.toggled = !self.toggled;
                normalized.push("--debug-toggle".into());
            },
            | "-gcolumn-info" => normalized.push("--debug-columns".into()),
            | "-gno-column-info" => normalized.push("--no-debug-columns".into()),
            | _ =>
                if let Some(version) = text.strip_prefix("-gdwarf-") {
                    self.keep_or_default(normalized);
                    normalized.push(format!("--dwarf-version={version}").into());
                } else if let Some(level) = text
                    .strip_prefix("-ggdb")
                    .or_else(|| text.strip_prefix("-g"))
                    .and_then(|level| level.parse().ok())
                {
                    self.set(level, normalized);
                } else {
                    return false;
                },
        }
        true
    }

    #[expect(
        clippy::disallowed_types,
        reason = "Startup argv normalization owns OS strings beside clap."
    )]
    fn keep_or_default(&mut self, normalized: &mut Vec<std::ffi::OsString>) {
        if self.level == 0 {
            self.set(2, normalized);
        }
    }

    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        reason = "Startup argv normalization owns OS strings beside clap."
    )]
    fn set(&mut self, level: u8, normalized: &mut Vec<std::ffi::OsString>) {
        self.level = level;
        normalized.push(format!("--debug-level={level}").into());
    }
}
