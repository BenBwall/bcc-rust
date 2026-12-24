//! The command-line interface parses options, loads the input, and builds a
//! translation context with the selected language mode and target. [`run`]
//! chooses token output, parsing and semantic analysis, or code generation,
//! then prints the requested view and diagnostics and returns the exit
//! status.
//!
//! For `bcc-rust --input "int x;" --syntax-tree`, arguments select an inline
//! source and syntax output. The driver preprocesses and parses that source,
//! reports diagnostics, and prints the declaration tree.
//!
//! Read [`run`], then [`Cli`], [`driver::run`], [`Cli::configuration`], and
//! [`output::print_parser_output`]. The driver runs one job per input up to
//! the stage `-E`, `-S`, `-c` or `-o` selects, then links. Token output
//! starts at [`output::print_preprocessor_output`], preprocessed text at
//! [`preprocessed::print_preprocessed`], and code generation (`--emit`,
//! `--interpret`, `-o`) at [`code_generation::generate_code`].
//!
//! Files by role:
//! - Invocation: `arguments.rs`, `search.rs`, `errors.rs`.
//! - Jobs and linking: `driver.rs`.
//! - Driver personalities (`--gcc-mode`, `--msvc-mode`, ...): `personality.rs`.
//! - Output: `output.rs`, `preprocessed.rs`, `output_file.rs`,
//!   `diagnostic_stream.rs`; the token view and the diagnostic reporter it
//!   shares with the explorer live in `pipeline/views.rs` and
//!   `diagnostics/reporter.rs`.
//! - Code generation: `code_generation.rs`.
//! - Measurement entry points: `measured.rs`; `--memory-report`:
//!   `memory_report.rs`.
//! - CLI fixtures: `tests.rs`.
//!
//! C99: translation phases 1-7, §5.1.1.2 paragraph 1, pp. 9-10;
//! PDF pp. 21-22. Required diagnostics: §5.1.1.3 paragraph 1, p. 11;
//! PDF p. 23.

// Arguments and input
mod arguments;
mod errors;
mod search;
mod warning_options;

// Jobs and driver personalities
mod driver;
mod personality;

// Output and diagnostic reporting
mod code_generation;
mod diagnostic_stream;
mod output;
mod output_file;
mod preprocessed;

// Measurements
mod measured;
mod memory_report;

use arguments::{
    CliInput,
    SourceDateEpoch,
    SourceDateEpochParser,
    StandardParser,
    TargetParser,
    TlsModelParser,
    normalize_language_arguments,
    preprocessing_option,
};
use clap::{
    ColorChoice,
    CommandFactory as _,
    FromArgMatches as _,
    Parser,
};
use code_generation::{
    CodeGeneration,
    print_default_passes,
};
use driver::DriverOptions;
pub use errors::MainError;
pub use measured::{
    CompileStep,
    compile_file_measured,
    compile_file_with_arguments_measured,
};
pub use memory_report::print as print_memory_report;
use output::CliOutput;
use search::CliHeaderSearch;

use crate::configuration::LanguageMode;

/// Runs the compiler on the command line's arguments and returns the
/// process's exit status. The inspection views exit with zero after
/// printing their diagnostics; code generation exits nonzero after errors,
/// and `--interpret` with the program's status.
#[doc(hidden)]
pub fn run() -> Result<i32, MainError> {
    crate::with_compilation_stack(COMPILATION_STACK_BYTES, run_on_current_thread)
        .map_err(MainError::CompilationStack)?
}

/// Address space reserved for the compilation worker's stack. Pages are
/// committed only as recursion touches them, so the size costs no memory.
pub(crate) const COMPILATION_STACK_BYTES: usize = 100 * 1024 * 1024 * 1024;

/// Keeps all compilation arenas, phases and output on the same thread. A
/// driver personality (`--gcc-mode`, or an executable named `gcc`)
/// translates the command line into bcc's before it runs.
#[expect(
    clippy::disallowed_types,
    reason = "The OS hands argv over as owned strings."
)]
fn run_on_current_thread() -> Result<i32, MainError> {
    let mut arguments: Vec<std::ffi::OsString> = std::env::args_os().collect();
    match personality::select(&mut arguments) {
        | Some(personality) => personality::run(personality, arguments, run_arguments, step_files),
        | None => run_arguments(arguments),
    }
}

/// The files a driver personality's step of bcc's reads and writes, for
/// the memory report's checks, or `None` if bcc's parser refuses its
/// command line, `argv[0]` first, which the step then reports as it runs.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Personalities hand each step over as owned OS strings, and the files outlive its \
              parse."
)]
fn step_files(arguments: &[std::ffi::OsString]) -> Option<personality::StepFiles> {
    arguments::quietly(|| {
        let arguments = normalize_language_arguments(arguments.iter().cloned()).ok()?;
        let matches = Cli::command().try_get_matches_from(arguments).ok()?;
        let args = Cli::from_arg_matches(&matches).ok()?;
        Some(personality::StepFiles {
            files:         args
                .named_files()
                .map(|(role, path)| (role, path.to_path_buf()))
                .collect(),
            binary_stdout: args.binary_stdout(),
        })
    })
}

/// Runs bcc's own command line, `argv[0]` first.
#[expect(
    clippy::disallowed_types,
    reason = "The OS hands argv over as owned strings."
)]
fn run_arguments(arguments: Vec<std::ffi::OsString>) -> Result<i32, MainError> {
    let arguments = normalize_language_arguments(arguments)?;
    // Clap would demand an input for this flag, so it is answered before
    // parsing; the declaration below only documents it in `--help`.
    if arguments.len() == 2 && arguments[1] == "--print-default-passes" {
        return Ok(print_default_passes());
    }
    let matches = Cli::command().try_get_matches_from(arguments)?;
    let args = Cli::from_arg_matches(&matches)?;
    if let Some(file) = &args.memory_report {
        let path = file.as_deref().unwrap_or(std::path::Path::new(""));
        let conflict = file.as_deref().and_then(|file| {
            memory_report::conflict(file, args.named_files(), args.binary_stdout())
        });
        let refuse = |reason: &dyn std::fmt::Display| {
            driver::report(
                &args,
                driver::Severity::Error,
                format_args!(
                    "cannot write the memory report to '{}': {reason}",
                    path.display()
                ),
            );
            Ok(1)
        };
        if let Some(conflict) = conflict {
            return refuse(&conflict);
        }
        if let Err(error) = memory_report::request(file.as_deref()) {
            return refuse(&error);
        }
    }
    run_driver(&args, &matches).map_err(|error| driver::report_error(&args, error))
}

/// Runs bcc's driver on the parsed command line.
fn run_driver(args: &Cli, matches: &clap::ArgMatches) -> Result<i32, MainError> {
    if let Some(option) = args.unsupported_relocation_flag() {
        #[expect(
            clippy::disallowed_methods,
            reason = "The error carries the option out of `run`, past every arena."
        )]
        return Err(MainError::UnsupportedOption {
            option: option.to_owned(),
            target: args.target.triple(),
        });
    }
    if args.report_option_values()
        || args.report_x86_options_on_wasm()
        || args.report_wasm_options_off_wasm()
        || args.report_bit_field_signedness_options()
    {
        return Ok(1);
    }
    if let Some(conflict) = args
        .code_generation
        .back_end_conflict()
        .or_else(|| args.non_call_exceptions_conflict())
    {
        driver::report(args, driver::Severity::Error, format_args!("{conflict}"));
        return Ok(1);
    }
    if args.report_unprotected_code(driver::compiles_c(args, matches))
        || args.report_split_stack()
        || args.report_unimplemented_instrumentation()
    {
        return Ok(1);
    }
    driver::run(args, matches)
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each is a separate command-line switch."
)]
#[derive(Parser)]
#[command(group(clap::ArgGroup::new("generation").multiple(true)))]
// A switch or single-valued option given twice takes its last value, as in
// GCC and Clang, whose drivers keep the last of a repeated flag: build
// systems repeat flags such as `-no-pie` (gawk's link line has it three
// times). Options that collect values (`-I`, `-D`, `-l`) still append.
#[command(args_override_self = true)]
#[command(author, version, about, long_about, color = ColorChoice::Always,
    after_help = "Preprocessing: -D NAME[=VALUE] or -DNAME[=VALUE], -U NAME or -UNAME, -include FILE.\nDefinitions default to 1. -D/-U run in order before forced includes.")]
#[expect(
    clippy::disallowed_types,
    reason = "clap's derived parser owns the repeated include directories as `Vec<PathBuf>`."
)]
struct Cli {
    /// Select the C target ABI (independent of the compiler host).
    #[arg(long, default_value = "x86_64-unknown-linux-gnu", value_parser = TargetParser)]
    target: crate::target::Target,
    /// Print the default bcc pass list, such as `inline,promote,fold,...`, for
    /// `--passes` ablation scripts, and exit.
    #[arg(long = "print-default-passes", exclusive = true)]
    _print_default_passes: bool,
    #[command(flatten)]
    input: CliInput,
    /// Select ISO C or a GNU dialect (also accepts GCC -std=VALUE).
    #[arg(long = "std", default_value = "gnu17", value_parser = StandardParser, action = clap::ArgAction::Set,
        overrides_with = "standard")]
    standard: LanguageMode,
    /// GCC language flags: -pedantic, -Wpedantic, -pedantic-errors,
    /// -ffreestanding, -fhosted, -f[no-]gnu89-inline, -fms-extensions, and
    /// -f[no-]ms-{declspec,int-types,calling-conventions,type-qualifiers,
    /// inline,seh,asm,pragma,anonymous-structs,va-args}; and the relocation
    /// models -fpic, -fPIC, -fpie, -fPIE and -fno-{pic,PIC,pie,PIE}.
    #[arg(long, hide = true)]
    language_option: Vec<String>,
    /// A `-Wno-` option the GCC personality did not recognize, which GCC
    /// notes after the diagnostics of each unit that has any.
    #[arg(long, hide = true)]
    unrecognized_warning_option: Vec<String>,
    /// A `-f` or `-m` option bcc's own command line does not know, which
    /// it refuses by name in the words of the identity's compiler
    /// (`Cli::report_option_values`).
    #[arg(long, hide = true)]
    unknown_driver_option: Vec<String>,
    /// A warning option Clang's front end does not take, which the Clang
    /// and clang-cl personalities pass for bcc to warn about as Clang does,
    /// without effect.
    #[arg(long, hide = true)]
    unknown_warning_option: Vec<String>,
    /// Select the ELF thread-local storage model (also accepts GCC
    /// -ftls-model=MODEL): global-dynamic (the default), local-dynamic,
    /// initial-exec or local-exec. The compiler may still choose a more
    /// specific model, as Clang does.
    #[arg(long, value_name = "MODEL", value_parser = TlsModelParser,
        action = clap::ArgAction::Set, overrides_with = "tls_model")]
    tls_model: Option<crate::target::TlsModel>,
    /// Keep, in every language mode, the extensions GCC's and Clang's drivers
    /// keep there.
    #[arg(long, hide = true)]
    compiler_extensions: bool,
    /// `cl`'s warning level, which its `#pragma warning(push, n)` and
    /// `default` read; the `cl` personality passes it.
    #[arg(long, hide = true, value_name = "LEVEL")]
    cl_warning_level: Option<u8>,
    /// `cl`'s `/wd`, `/we`, `/wo` or `/wL` of one numbered warning:
    /// `CODE:d`, `CODE:e`, `CODE:o` or `CODE:L`, with `L` from 1 to 4.
    #[arg(long, hide = true, value_name = "CODE:SETTING")]
    cl_warning: Vec<String>,
    /// GCC startup preprocessing options, normalized with their operation.
    #[arg(long, hide = true, allow_hyphen_values = true, value_parser = preprocessing_option)]
    preprocessing_option: Vec<String>,
    #[command(flatten)]
    search: CliHeaderSearch,
    #[command(flatten)]
    output: CliOutput,
    #[command(flatten)]
    code_generation: CodeGeneration,
    #[command(flatten)]
    driver: DriverOptions,
    /// Suppress the `repeated-specifiers` quality warning group.
    #[clap(long)]
    no_repeated_specifier_warnings: bool,
    /// Claim this compiler in the predefined identity macros: the pinned
    /// Clang (the default), GCC 14.2, MSVC 19.33, clang-cl, or TCC 0.9.27.
    /// The driver personalities select their own.
    #[arg(long, value_enum, value_name = "COMPILER", default_value = "clang")]
    compiler_identity: arguments::Identity,
    /// Print diagnostics as bcc's annotated snippets (the default), in
    /// Clang's or GCC's `file:line:col:` form, or in MSVC's `file(line,col):`
    /// form (also accepts Clang -fdiagnostics-format=FORMAT).
    #[arg(long, value_enum, value_name = "FORMAT", default_value = "bcc")]
    diagnostic_format: arguments::Format,
    /// Suppress all warning diagnostics (GCC -w). Repeating it is harmless,
    /// as in GCC and Clang.
    #[arg(short = 'w', long, overrides_with = "suppress_warnings")]
    suppress_warnings: bool,
    /// Stop parsing with a diagnostic once this many recursive grammar
    /// productions are active at once. Each nested expression operand,
    /// statement, block, declarator and initializer brace counts one level.
    /// Raise it for machine-generated input that nests deeper.
    #[arg(long, value_name = "N",
        default_value_t = crate::configuration::DEFAULT_MAX_NESTING_DEPTH,
        value_parser = clap::value_parser!(u32).range(1..))]
    max_nesting_depth: u32,
    /// Spell `__DATE__` and `__TIME__` from seconds since the Unix epoch, in
    /// UTC, and `__TIMESTAMP__` too under the Clang identities.
    ///
    /// The flag overrides `SOURCE_DATE_EPOCH`. Without either, `__DATE__` and
    /// `__TIME__` spell the local time of translation. A malformed
    /// `SOURCE_DATE_EPOCH` is ignored; a malformed flag value is an error.
    #[arg(
        long,
        env = "SOURCE_DATE_EPOCH",
        value_name = "SECONDS",
        allow_negative_numbers = true,
        value_parser = SourceDateEpochParser
    )]
    source_date_epoch: Option<SourceDateEpoch>,
    /// Spell `__DATE__`, `__TIME__` and `__TIMESTAMP__` `"1"`, over
    /// `--source-date-epoch`, as `cl`'s and clang-cl's `/Brepro` do; their
    /// personalities pass it.
    #[arg(long, hide = true)]
    literal_one_date_macros: bool,
    /// Write one line as bcc exits, to FILE (created or truncated before
    /// any job; one bcc cannot create is an error) or else to stderr after
    /// everything else bcc writes there: `bcc: memory report:
    /// peak-committed-bytes=N peak-resident-bytes=N`. The first is the most
    /// bytes the arenas of every thread held committed at once over the
    /// whole process; the second, where `/proc` gives it, the process's peak
    /// resident set. Neither counts the assembler, linker or program bcc
    /// runs; after a program bcc ran wrote to stderr, the stderr form starts
    /// with a newline. A FILE that is stderr itself goes to stderr as without
    /// one; one that is stdout itself follows bcc's output there, and is an
    /// error where that output is binary (-o - with -c). So is a FILE that is
    /// an input, the -o output or the -MF file. The last option given wins. A
    /// process killed by a signal leaves FILE empty. An argument error,
    /// --help and --version write nothing.
    #[arg(long, value_name = "FILE", num_args = 0..=1, require_equals = true)]
    #[expect(
        clippy::option_option,
        reason = "Clap's form of an option whose value is optional: absent, bare, or with a file."
    )]
    memory_report: Option<Option<std::path::PathBuf>>,
}

// Tests
#[cfg(test)]
mod tests;
