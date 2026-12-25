//! The compiler driver: runs one job per input, in command-line order, up to
//! the stage the options select, as GCC and Clang do. `-E` preprocesses each
//! source, `-S` compiles each to assembly, `-c` to an object, and `-o`
//! without them links every object, archive, library and linker option,
//! with each C source compiled to a temporary object first, into one
//! executable or shared library. Without a stage the source is analyzed and
//! the inspection views or `--emit` and `--interpret` run on it.
//!
//! For `bcc-rust a.c b.o -lm -o app`, `a.c` compiles to an object beside
//! `app`, and the bundled clang links that object, `b.o` and `-lm`, in that
//! order, into `app`.
//!
//! Read [`run`], then [`inputs::ordered_inputs`], [`job::compile`] and
//! [`link::link`].
//!
//! Files by role:
//! - Inputs and output names: `driver/inputs.rs`.
//! - One translation unit's job: `driver/job.rs`.
//! - Dependency output (`-M`, `-MD`): `driver/dependencies.rs`.
//! - Linking and assembling: `driver/link.rs`; which assembler runs:
//!   `driver/assembler.rs`.
//! - Options: `driver/options.rs`; the driver's own messages:
//!   `driver/messages.rs`.
//!
//! The driver is a host CLI policy, not a C constraint; each job translates
//! one translation unit, C99: §5.1.1.1 paragraph 1, p. 9; PDF p. 21.

// Inputs and jobs
mod inputs;
pub(super) use inputs::compiles_c;
mod job;

// Outputs
mod assembler;
mod dependencies;
mod link;

// Options and messages
mod messages;
mod options;

use clap::ArgMatches;
use dependencies::DependencyNames;
use inputs::{
    Input,
    Source,
    check_output,
    ordered_inputs,
    output_or_stem,
};
pub(super) use inputs::{
    InputKind,
    kind,
    kind_of_language,
};
use job::{
    Job,
    compile,
};
use link::{
    assemble,
    link,
    preprocess_assembly,
};
pub(super) use messages::{
    Severity,
    report,
    report_compiler,
    report_error,
};
pub(super) use options::DriverOptions;

use super::{
    Cli,
    MainError,
    code_generation::{
        Emit,
        FAILURE_STATUS,
    },
};
use crate::util::bump::Bump;

/// Runs the jobs the arguments ask for and returns the exit status.
pub(super) fn run(args: &Cli, matches: &ArgMatches) -> Result<i32, MainError> {
    super::diagnostic_stream::select(args.driver.diagnostics_to_stdout);
    // GCC's driver prints the commands it runs bare, Clang's with the
    // program quoted.
    crate::backend::llvm::print_commands(args.driver.verbose.then(|| {
        if args.compiler_identity == super::arguments::Identity::Gcc {
            crate::backend::llvm::CommandStyle::GccVerbose
        } else {
            crate::backend::llvm::CommandStyle::ClangVerbose
        }
    }));
    crate::backend::llvm::link_math_library(!args.code_generation.no_default_libm);
    crate::backend::llvm::select_linker(args.code_generation.linker.as_deref());
    let inputs = ordered_inputs(args, matches)?;
    let generation = &args.code_generation;
    let output = generation.output_path.as_deref();
    let sources = inputs
        .iter()
        .filter(|input| !matches!(input, Input::Link(_) | Input::LinkerOperand(_)))
        .count();
    let stage = Stage::of(args);
    // Another linker than the bundled LLD is the system's, which only a
    // Linux target's link through the bundled clang can run soundly.
    if stage == Stage::Link
        && args
            .code_generation
            .linker
            .as_deref()
            .is_some_and(|linker| linker != "lld")
        && !matches!(
            args.target,
            crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
        )
    {
        return Err(MainError::Driver(
            "--linker (-fuse-ld=) chooses a system linker for Linux targets only; the bundled LLD \
             links this target",
        ));
    }
    if let Some(output) = output {
        // clang-cl counts `-Xlinker`'s operand against `/Fo` even with `/c`,
        // and its personality hands a link's compile step the same options,
        // so only GCC's and Clang's compile steps may replace that file.
        let cl = matches!(
            args.compiler_identity,
            super::arguments::Identity::ClangCl | super::arguments::Identity::Msvc
        );
        check_output(&inputs, output, stage == Stage::Link || cl)?;
    }
    if stage == Stage::Compile && args.target.is_wasm() {
        return Err(MainError::Driver(
            "the wasm32 targets write linked modules only: use -o, -S or --emit=wasm instead of -c",
        ));
    }
    if stage != Stage::Link {
        // GCC lets `-M` and `-MM` without `-E`, `-c` or `-S` write each
        // unit's rules to `-o` in turn, every unit replacing the one before.
        let rules_only = args.driver.dependencies.is_some()
            && !args.driver.preprocess
            && !generation.object
            && !generation.assembly;
        if output.is_some() && sources > 1 && !rules_only {
            return Err(MainError::Driver(
                "cannot specify '-o' with '-c', '-S' or '-E' with multiple files",
            ));
        }
    }
    let mut status = 0;
    if stage != Stage::Link {
        // `-Xlinker`'s operand (`Input::LinkerOperand`) is passed to the
        // linker as it is, never read as a file: GCC says nothing about it,
        // Clang only that `-Xlinker` went unused.
        for input in &inputs {
            if let Input::Link(name) = input
                && !name.to_string_lossy().starts_with('-')
            {
                report(
                    args,
                    Severity::Warning,
                    format_args!(
                        "{}: linker input file unused because linking not done",
                        name.to_string_lossy()
                    ),
                );
                // GCC also fails when the unused file does not exist.
                if let Err(error) = std::fs::metadata(name) {
                    let arena = Bump::new();
                    report(
                        args,
                        Severity::Error,
                        format_args!(
                            "{}: linker input file not found: {}",
                            name.to_string_lossy(),
                            job::os_reason(&error, &arena)
                        ),
                    );
                    status = combine(status, FAILURE_STATUS);
                }
            }
        }
    }
    if inputs.iter().any(|input| input.c_source().is_some()) {
        link::warn_unused_assembler_options(args);
    }
    match stage {
        | Stage::Inspect => {
            let views = args.output.tokens || generation.requested();
            if views && sources > 1 {
                return Err(MainError::Driver(
                    "--tokens, --emit and --interpret take one input file",
                ));
            }
            for input in &inputs {
                // Linker inputs were reported unused above.
                let Some(source) = input.c_source() else {
                    continue;
                };
                status = combine(status, compile(args, source, Job::Inspect, None)?.status);
            }
        },
        | Stage::Preprocess =>
            for input in &inputs {
                // The bundled clang preprocesses assembly, and writes its
                // rules: alone for a dependency job, otherwise beside the
                // text for `-MD`.
                if let Input::Assembly(assembly) = *input
                    && assembly.preprocessed()
                {
                    let only = args.driver.dependencies.is_some();
                    let names = if only {
                        DependencyNames::default()
                    } else {
                        DependencyNames {
                            file:   output,
                            target: None,
                        }
                    };
                    let rules = dependencies::request_at(args, Some(assembly.path), only, names)?
                        .map_or_default(|rules| rules.clang_arguments(args, only));
                    let text = if only { None } else { output };
                    status = combine(status, preprocess_assembly(args, assembly, text, &rules));
                    continue;
                }
                match input.c_source() {
                    // GCC skips preprocessed input before its preprocessor;
                    // Clang also warns.
                    | Some(Source::Preprocessed(path)) => report(
                        args,
                        Severity::Warning,
                        format_args!(
                            "{}: previously preprocessed input, not preprocessed again",
                            path.display()
                        ),
                    ),
                    | Some(source) if args.driver.dependencies.is_some() => {
                        let dependencies =
                            dependencies::request(args, source, true, DependencyNames::default())?;
                        let scanned = compile(args, source, Job::Scan, dependencies.as_ref())?;
                        status = combine(status, scanned.status);
                    },
                    | Some(source) => {
                        let names = DependencyNames {
                            file:   output,
                            target: None,
                        };
                        let dependencies = dependencies::request(args, source, false, names)?;
                        let preprocessed =
                            compile(args, source, Job::Preprocess(output), dependencies.as_ref())?;
                        status = combine(status, preprocessed.status);
                    },
                    | None => {},
                }
            },
        | Stage::Assemble | Stage::Compile =>
            for input in &inputs {
                // `--emit-llvm` names what a C input becomes; an assembly
                // input is assembled to an object all the same, as Clang's
                // `-emit-llvm` leaves it.
                let extension = match (stage, generation.emit_llvm) {
                    | (Stage::Assemble, false) => "s",
                    | (Stage::Assemble, true) => "ll",
                    | (_, false) => "o",
                    | (_, true) => "bc",
                };
                match *input {
                    | Input::Link(_) | Input::LinkerOperand(_) => {},
                    | Input::Assembly(assembly) =>
                        if stage == Stage::Compile {
                            let object = output_or_stem(output, assembly.path, "o")?;
                            let names = DependencyNames {
                                file:   Some(&object),
                                target: Some(&object),
                            };
                            let rules =
                                dependencies::request_at(args, Some(assembly.path), false, names)?
                                    .map_or_default(|rules| rules.clang_arguments(args, false));
                            status = combine(status, assemble(args, assembly, &object, &rules));
                        },
                    | Input::C(source) => {
                        let path = output_or_stem(output, source.path(), extension)?;
                        // GCC names an `-S` rule's target after the object
                        // `-c` would write, unless `-o` names the output.
                        let names = DependencyNames {
                            file:   Some(&path),
                            target: if stage == Stage::Compile {
                                Some(&path)
                            } else {
                                output
                            },
                        };
                        let dependencies = dependencies::request(args, source, false, names)?;
                        let mut job = generation.clone();
                        job.output_path = Some(path.clone());
                        if stage == Stage::Assemble || generation.emit_llvm {
                            job.emit = Some(match (stage, generation.emit_llvm) {
                                | (Stage::Assemble, false) => Emit::Asm,
                                | (Stage::Assemble, true) => Emit::LlvmOpt,
                                | _ => Emit::LlvmBc,
                            });
                            job.emit_path = Some(path);
                            job.output_path = None;
                        }
                        let generated =
                            compile(args, source, Job::Generate(&job), dependencies.as_ref())?;
                        status = combine(status, generated.status);
                    },
                }
            },
        | Stage::Link if generation.emit_llvm =>
            return Err(MainError::Driver("--emit-llvm cannot be used when linking")),
        | Stage::Link => status = link(args, &inputs)?,
    }
    Ok(status)
}

/// Folds one job's exit status into the run's: the first job that fails
/// decides it, and later jobs still run, as GCC's driver reports a failure
/// whichever input failed. Statuses are not ordered by severity: an
/// interpreted program's is the `int` it passed to `exit`, which may be
/// negative or a multiple of 256, and `main` hands it to the OS unchanged,
/// so a POSIX shell sees its low byte as for a native build.
///
/// C99: §5.1.2.2.3 paragraph 1, p. 13; PDF p. 25.
const fn combine(status: i32, job: i32) -> i32 {
    if status == 0 { job } else { status }
}

/// The dependency files the run writes, named as each job names them
/// ([`dependencies::request_at`] with the job's own names): `-MF`'s file,
/// the output's or the input's `.d` beside `-E`, `-S` and `-c`, a link's
/// rule after GCC's dump base (`a-f.d`) or the output, and TCC's one rule
/// for a whole link. The memory report may be none of them.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "The names are startup paths beside clap's, checked once before any job."
)]
pub(super) fn dependency_files(args: &Cli) -> Vec<std::path::PathBuf> {
    let driver = &args.driver;
    let only = driver.dependencies.is_some();
    if !only && driver.write_dependencies.is_none() {
        return Vec::new();
    }
    let stage = Stage::of(args);
    let output = args.code_generation.output_path.as_deref();
    let mut files = Vec::new();
    let tcc = crate::configuration::CompilerIdentity::from(args.compiler_identity)
        == crate::configuration::CompilerIdentity::Tcc;
    if stage == Stage::Link
        && tcc
        && let Some(output) = output
    {
        if let Ok(Some(request)) = dependencies::request_link(args, output) {
            files.extend(request.destination().map(std::path::Path::to_path_buf));
        }
        return files;
    }
    for input in &args.input.input_files {
        if input.as_path() == std::path::Path::new("-") || kind(input) == InputKind::Link {
            continue;
        }
        let object;
        let base;
        let names = match stage {
            | Stage::Inspect => continue,
            | Stage::Preprocess if only => DependencyNames::default(),
            | Stage::Preprocess => DependencyNames {
                file:   output,
                target: None,
            },
            | Stage::Assemble | Stage::Compile => {
                let Ok(path) = output_or_stem(output, input, "o") else {
                    continue;
                };
                object = path;
                DependencyNames {
                    file:   Some(&object),
                    target: Some(&object),
                }
            },
            | Stage::Link => {
                let Some(output) = output else {
                    continue;
                };
                base = link::default_output_base(args, input);
                link::rule_names(args, output, base.as_deref())
            },
        };
        if let Ok(Some(request)) = dependencies::request_at(args, Some(input), only, names) {
            files.extend(request.destination().map(std::path::Path::to_path_buf));
        }
    }
    files
}

/// The last stage a run reaches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// Analysis, the inspection views, `--emit` or `--interpret`.
    Inspect,
    /// `-E`.
    Preprocess,
    /// `-S`.
    Assemble,
    /// `-c`.
    Compile,
    /// `-o` alone.
    Link,
}

impl Stage {
    /// The stage `args` asks for.
    fn of(args: &Cli) -> Self {
        let generation = &args.code_generation;
        if args.driver.preprocess || args.driver.dependencies.is_some() {
            Self::Preprocess
        } else if generation.assembly {
            Self::Assemble
        } else if generation.object {
            Self::Compile
        } else if generation.output_path.is_some() && generation.emit.is_none() {
            Self::Link
        } else {
            Self::Inspect
        }
    }
}
