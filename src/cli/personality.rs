//! Driver personalities make bcc's command line mimic another compiler's:
//! `--gcc-mode`, `--clang-mode`, `--msvc-mode` (`cl.exe`),
//! `--clang-cl-mode`, `--tcc-mode`, `--zig-cc-mode`, `--icx-mode` and
//! `--icx-cl-mode`, or an executable name such as `gcc`, `cc`, `clang`,
//! `cl`, `tcc`, `zig-cc` or `icx` (also with a prefix, `bcc-gcc` or
//! `x86_64-w64-mingw32-gcc`, and a version suffix, `gcc-14`), or `zig cc`.
//! A personality
//! reads the rest of the command line with that compiler's conventions and
//! translates it into bcc's own options, which the ordinary driver then
//! runs, so every personality shares one implementation of each option.
//!
//! The translation also selects what makes bcc behave as that compiler: its
//! default target, language mode and system header directories, the
//! compiler identity its predefined macros claim, its diagnostic format, its
//! default output names, and its version banners. The compiler's options
//! that bcc does not implement are accepted and ignored where they cannot
//! change the program's meaning, and rejected where they would; unknown
//! options are diagnosed as that compiler diagnoses them.
//!
//! For `gcc -O2 -Wshadow a.c b.c`, the GCC personality keeps `-O2`, drops
//! `-Wshadow` (a warning GCC knows and bcc lacks), and adds `-o a.out`,
//! GCC's identity and diagnostic format, and the host's system headers.
//!
//! Read [`select`] and [`run`], then [`gnu::plan`], [`msvc::plan`],
//! [`tcc::plan`], [`zig::plan`] and [`icx::plan`].
//! `docs/design/driver-modes.md` records the design and every deviation from
//! the compilers mimicked.
//!
//! Files by role:
//! - Personalities: `personality/gnu.rs` (GCC and Clang), `personality/msvc.rs`
//!   (`cl.exe`, clang-cl and icx-cl), `personality/tcc.rs`,
//!   `personality/zig.rs` (`zig cc`, which translates zig's own options and
//!   hands the rest to Clang's), and `personality/icx.rs` (Intel's `icx`, which
//!   does the same with Intel's options, and the identity and defaults `icx`
//!   and `icx-cl` share).
//! - Version banners and queries: `personality/version.rs`.
//! - The option names each compiler knows: `personality/known.rs`, over the
//!   lists in `personality/options/`; which of those bcc ignores, warns about
//!   or refuses: `personality/unimplemented.rs`.
//! - How Clang's driver reads its inlining options, which the Clang and
//!   clang-cl personalities share: `personality/inlining.rs`.
//!
//! Driver conventions are host CLI policy; the translated options select
//! the language modes of C99 §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Personalities rewrite argv before any compilation starts: the OS hands it over as \
              owned strings, and bcc's parser takes it back as owned strings."
)]

// Personalities
mod gnu;
mod icx;
mod msvc;
mod tcc;
mod zig;

// Shared tables and text
mod inlining;
mod known;
mod unimplemented;
mod unwind_tables;
mod version;

use std::{
    ffi::OsString,
    path::{
        Path,
        PathBuf,
    },
    process::Command,
};

use super::MainError;
use crate::target::Target;

/// Runs the command line as `personality` reads it and returns the exit
/// status: the status of the first step that fails, or of the last. A
/// failing step stops the plan, unless the plan keeps going, when only the
/// link is skipped; `cl` then exits with 2, as it does after any error.
pub(super) fn run(
    personality: Personality,
    arguments: Vec<OsString>,
    run_bcc: impl Fn(Vec<OsString>) -> Result<i32, MainError>,
    step_files: impl Fn(&[OsString]) -> Option<StepFiles>,
) -> Result<i32, MainError> {
    let invocation = Invocation::new(personality, arguments);
    let plan = match personality {
        | Personality::Gcc | Personality::Clang => gnu::plan(&invocation)?,
        | Personality::Msvc | Personality::ClangCl | Personality::IcxCl => msvc::plan(&invocation)?,
        | Personality::Tcc => tcc::plan(&invocation)?,
        | Personality::ZigCc => zig::plan(&invocation)?,
        | Personality::Icx => icx::plan(&invocation)?,
    };
    // The report covers every exit once the plan runs; a plan that only
    // prints answers `--help`, `--version`, `-v` alone or a query and
    // writes none, nor does a command line the parser refused (an unknown
    // option, a missing input), as an argument error of bcc's own writes
    // none.
    let answers = !plan.steps.is_empty()
        && plan
            .steps
            .iter()
            .all(|step| matches!(step, Step::Print { .. }));
    let option = invocation.memory_report.take();
    let file = option
        .as_deref()
        .and_then(super::memory_report::Destination::of)
        .map(|destination| destination.file());
    // An empty name is an argument error, as bcc's own parser makes it.
    if file == Some(Some(Path::new(""))) {
        return Ok(command_line_error(
            &invocation,
            format_args!("the option '--memory-report=' needs a file name"),
        ));
    }
    if !answers
        && let Some(file) = file
        && let Some(status) = request_report(&invocation, &plan, file, &step_files)
    {
        return Ok(status);
    }
    let mut status = 0;
    for step in plan.steps {
        if status != 0 && (!plan.keep_going || matches!(step, Step::Link(_))) {
            break;
        }
        let step_status = match step {
            | Step::Bcc(arguments) | Step::Link(arguments) => run_bcc(arguments)?,
            | Step::Print { text, stderr } => {
                print(&text, stderr);
                0
            },
            | Step::Run {
                program,
                name,
                arguments,
                stdin,
            } => {
                // What the program writes to stderr may end mid-line.
                super::memory_report::note_program_ran();
                let mut command = Command::new(&program);
                _ = command.args(arguments);
                #[cfg(unix)]
                if let Some(name) = name {
                    use std::os::unix::process::CommandExt as _;
                    _ = command.arg0(name);
                }
                #[cfg(not(unix))]
                drop(name);
                let status = match stdin.map(std::fs::File::open).transpose() {
                    | Ok(stdin) => {
                        if let Some(stdin) = stdin {
                            _ = command.stdin(stdin);
                        }
                        command.status()
                    },
                    | Err(error) => Err(error),
                };
                match status {
                    | Ok(status) => exit_status(status),
                    | Err(error) => {
                        invocation
                            .error(format_args!("cannot run '{}': {error}", program.display()));
                        1
                    },
                }
            },
        };
        if status == 0 {
            status = step_status;
        }
    }
    drop(plan.temporary);
    if status != 0 && personality == Personality::Msvc {
        status = msvc::ERROR_STATUS;
    }
    Ok(status)
}

/// The personality the command line selects: the first `--NAME-mode` or
/// `--driver-mode=NAME` argument, which is removed, or else the name the
/// executable was run as.
pub(super) fn select(arguments: &mut Vec<OsString>) -> Option<Personality> {
    let flag = arguments.iter().skip(1).position(|argument| {
        argument
            .to_str()
            .is_some_and(|text| Personality::from_flag(text).is_some())
    });
    if let Some(index) = flag {
        let flag = arguments.remove(index + 1);
        return flag.to_str().and_then(Personality::from_flag);
    }
    let program = arguments.first()?;
    Personality::from_program(Path::new(program)).map(|(personality, _)| personality)
}

/// A compiler whose command line bcc can mimic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Personality {
    /// GCC 14.2.
    Gcc,
    /// The pinned Clang (23.1).
    Clang,
    /// MSVC 19.33's `cl.exe`.
    Msvc,
    /// clang-cl, Clang's `cl.exe`-compatible driver.
    ClangCl,
    /// TCC 0.9.27.
    Tcc,
    /// zig 0.17.1's `zig cc`, Clang 22.1.8's driver behind zig's own
    /// command line.
    ZigCc,
    /// Intel oneAPI DPC++/C++ Compiler 2026.2.0's `icx`, Clang 23.1.1's
    /// driver with Intel's defaults and options.
    Icx,
    /// The same compiler's `icx-cl`, its clang-cl.
    IcxCl,
}

impl Personality {
    fn from_flag(text: &str) -> Option<Self> {
        let name = text
            .strip_prefix("--driver-mode=")
            .or_else(|| text.strip_prefix("--")?.strip_suffix("-mode"))?;
        Some(match name {
            | "gcc" | "gnu" => Self::Gcc,
            | "clang" => Self::Clang,
            | "msvc" | "cl" => Self::Msvc,
            | "clang-cl" => Self::ClangCl,
            | "tcc" => Self::Tcc,
            | "zig-cc" => Self::ZigCc,
            | "icx" => Self::Icx,
            | "icx-cl" => Self::IcxCl,
            | _ => return None,
        })
    }

    /// Whether the personality reads clang-cl's command line.
    const fn is_clang_cl(self) -> bool {
        matches!(self, Self::ClangCl | Self::IcxCl)
    }

    /// The personality an executable named like `program` has, and the
    /// target its prefix names, if it names one: `gcc`, `cc`, `c89` and
    /// `c99` are GCC, `clang` Clang, `cl` MSVC, `clang-cl` clang-cl, `tcc`
    /// TCC, `zig-cc`, `zigcc` and `zig` (whose first argument must then
    /// be `cc`) zig cc, `icx-cc` icx and `icx-cl` icx-cl, and `icx` either,
    /// as the host's own `icx` reads Clang's options on Linux and `cl`'s on
    /// Windows, after an optional `PREFIX-` (`bcc-` or a target triple) and
    /// before an optional version (`-14`, `-18.1`) and `.exe`. `icc`, the
    /// classic compiler `icx` replaced, is not `icx`: Intel ships no `icc`
    /// that runs it.
    fn from_program(program: &Path) -> Option<(Self, Option<Target>)> {
        let name = program.file_stem()?.to_str()?;
        let name = name.to_ascii_lowercase();
        let mut name = name.as_str();
        // `gcc-14`, `clang-18.1`.
        if let Some((stem, version)) = name.rsplit_once('-')
            && !version.is_empty()
            && version
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            name = stem;
        }
        let (prefix, tool) = if let Some(prefix) = name.strip_suffix("clang-cl") {
            (prefix, "clang-cl")
        } else if let Some(prefix) = name.strip_suffix("zig-cc") {
            (prefix, "zig-cc")
        } else if let Some(prefix) = name
            .strip_suffix("icx-cl")
            .filter(|prefix| prefix.is_empty() || prefix.ends_with('-'))
        {
            (prefix, "icx-cl")
        } else if let Some(prefix) = name
            .strip_suffix("icx-cc")
            .filter(|prefix| prefix.is_empty() || prefix.ends_with('-'))
        {
            (prefix, "icx-cc")
        } else {
            name.rsplit_once('-')
                .map_or(("", name), |(prefix, tool)| (prefix, tool))
        };
        let personality = match tool {
            | "gcc" | "cc" | "c89" | "c99" => Self::Gcc,
            | "clang" => Self::Clang,
            | "cl" => Self::Msvc,
            | "clang-cl" => Self::ClangCl,
            | "tcc" => Self::Tcc,
            | "zig-cc" | "zigcc" | "zig" => Self::ZigCc,
            | "icx" if cfg!(windows) => Self::IcxCl,
            | "icx" | "icx-cc" => Self::Icx,
            | "icx-cl" => Self::IcxCl,
            | _ => return None,
        };
        let target = target_named(prefix.trim_end_matches('-'));
        Some((personality, target))
    }

    /// What diagnostics call the driver, and what the personality names
    /// bcc's driver with `--driver-name`.
    pub(super) const fn name(self) -> &'static str {
        match self {
            | Self::Gcc => "gcc",
            | Self::Clang => "clang",
            | Self::Msvc => "cl",
            | Self::ClangCl => "clang-cl",
            | Self::Tcc => "tcc",
            // zig runs Clang's driver in its own process, which names it
            // after the executable: `zig: error: no input files`.
            | Self::ZigCc => "zig",
            // Intel's `icx` runs its driver as `icx` whatever it was called:
            // `icx-cc` and `icx-2026` say `icx: error:` too.
            | Self::Icx => "icx",
            | Self::IcxCl => "icx-cl",
        }
    }
}

/// The bcc target a triple prefix names, in bcc's spelling or in the GCC
/// and Debian spellings of the same targets.
fn target_named(triple: &str) -> Option<Target> {
    Target::parse(triple).or(match triple {
        | "x86_64-linux-gnu" | "x86_64-pc-linux-gnu" => Some(Target::LinuxGnu),
        | "x86_64-linux-musl" | "x86_64-pc-linux-musl" => Some(Target::LinuxMusl),
        | _ => None,
    })
}

/// A command line a personality reads.
pub(super) struct Invocation {
    personality:   Personality,
    /// `argv[0]`, which bcc's own options follow in each step.
    program:       OsString,
    /// What diagnostics call the driver: the name it was run as, or the
    /// personality's.
    name:          String,
    /// The target the executable's prefix names.
    target:        Option<Target>,
    /// The arguments after `argv[0]`.
    arguments:     Vec<OsString>,
    /// The last `--memory-report[=FILE]` the personality's parser read as
    /// `-Xbcc`'s operand.
    memory_report: std::cell::RefCell<Option<OsString>>,
}

impl Invocation {
    fn new(personality: Personality, mut arguments: Vec<OsString>) -> Self {
        let program = if arguments.is_empty() {
            OsString::from("bcc")
        } else {
            arguments.remove(0)
        };
        let from_program = Personality::from_program(Path::new(&program));
        let target = from_program
            .filter(|(named, _)| *named == personality)
            .and_then(|(_, target)| target);
        let name = match from_program {
            | _ if matches!(
                personality,
                Personality::ZigCc | Personality::Icx | Personality::IcxCl
            ) =>
                personality.name().to_owned(),
            | Some((named, _)) if named == personality =>
                Path::new(&program).file_stem().map_or_else(
                    || personality.name().to_owned(),
                    |stem| stem.to_string_lossy().into_owned(),
                ),
            | _ => personality.name().to_owned(),
        };
        Self {
            personality,
            program,
            name,
            target,
            arguments,
            memory_report: std::cell::RefCell::new(None),
        }
    }

    /// Notes `option`, which the personality's parser read as `-Xbcc`'s
    /// operand, for `--memory-report`: the report is the process's, so it
    /// is asked for before the plan's first step, where an archive, a link
    /// or an assembler-only plan runs no step of bcc's that would. Only the
    /// parser knows which arguments are options (not a program's arguments
    /// after TCC's `-run FILE`, a linker's after `cl`'s `/link`, or inputs
    /// after `--`), so it alone says where the option was given.
    fn forwarded(&self, option: &std::ffi::OsStr) {
        if super::memory_report::Destination::of(option).is_some() {
            *self.memory_report.borrow_mut() = Some(option.to_owned());
        }
    }

    /// Prints `NAME: error: MESSAGE` to stderr, as GCC and Clang word driver
    /// errors.
    fn error(&self, message: std::fmt::Arguments<'_>) {
        print(
            &format_args!("{}: error: {message}\n", self.name).to_string(),
            true,
        );
    }

    /// Prints `NAME: fatal error: MESSAGE` and `compilation terminated.` to
    /// stderr, as GCC's driver words the errors that stop it.
    fn fatal(&self, message: std::fmt::Arguments<'_>) {
        print(
            &format_args!(
                "{}: fatal error: {message}\ncompilation terminated.\n",
                self.name
            )
            .to_string(),
            true,
        );
    }

    /// Prints `NAME: warning: MESSAGE` to stderr.
    fn warning(&self, message: std::fmt::Arguments<'_>) {
        print(
            &format_args!("{}: warning: {message}\n", self.name).to_string(),
            true,
        );
    }
}

/// What a step of bcc's reads and writes, for the memory report's checks.
pub(super) struct StepFiles {
    /// The files its command line names.
    pub(super) files:         Vec<(super::memory_report::Role, PathBuf)>,
    /// Whether it writes binary output to stdout.
    pub(super) binary_stdout: bool,
}

/// Asks for the memory report, to `file` if given, before the plan's first
/// step, and returns the status to exit with if that fails. The steps of
/// bcc's are read first: if bcc's parser refuses one, that step reports
/// the error when it runs and the plan reports nothing, as bcc's own
/// argument errors do, so no file is created. A file that a step reads or
/// writes, or stdout where one writes binary output, is refused by name.
fn request_report(
    invocation: &Invocation,
    plan: &Plan,
    file: Option<&Path>,
    step_files: &impl Fn(&[OsString]) -> Option<StepFiles>,
) -> Option<i32> {
    let mut steps = Vec::new();
    for step in &plan.steps {
        if let Step::Bcc(arguments) | Step::Link(arguments) = step {
            steps.push(step_files(arguments)?);
        }
    }
    if let Some(file) = file {
        let files = steps.iter().flat_map(|step| {
            step.files
                .iter()
                .map(|(role, path)| (*role, path.as_path()))
        });
        let binary_stdout = steps.iter().any(|step| step.binary_stdout);
        if let Some(conflict) = super::memory_report::conflict(file, files, binary_stdout) {
            return Some(command_line_error(
                invocation,
                format_args!(
                    "cannot write the memory report to '{}': {conflict}",
                    file.display()
                ),
            ));
        }
    }
    let error = super::memory_report::request(file).err()?;
    Some(command_line_error(
        invocation,
        format_args!(
            "cannot write the memory report to '{}': {error}",
            file.unwrap_or(Path::new("")).display()
        ),
    ))
}

/// Reports an error in the driver's own words before any step runs, and
/// returns the status it exits with: `cl`'s `cl : Command line error :
/// MESSAGE` and status 2, or `NAME: error: MESSAGE` and status 1 (clang-cl
/// and icx-cl word errors as Clang does).
fn command_line_error(invocation: &Invocation, message: std::fmt::Arguments<'_>) -> i32 {
    if invocation.personality == Personality::Msvc {
        print(
            &format!("{} : Command line error : {message}\n", invocation.name),
            true,
        );
        msvc::ERROR_STATUS
    } else {
        invocation.error(message);
        1
    }
}

/// Prints `error: MESSAGE` to stderr, as Clang's front end words the
/// errors it reports about the options its driver passed on.
fn frontend_error(message: std::fmt::Arguments<'_>) {
    print(&format_args!("error: {message}\n").to_string(), true);
}

/// What a personality runs.
#[derive(Default)]
pub(super) struct Plan {
    steps:      Vec<Step>,
    /// Whether the steps after a failing one still run, except a
    /// [`Step::Link`]: `cl` compiles every source and then skips the link.
    keep_going: bool,
    /// A directory the steps write temporary files to, removed afterwards.
    temporary:  Option<TemporaryDirectory>,
}

impl Plan {
    /// A plan that prints `text` to stdout.
    fn print(text: String) -> Self {
        Self {
            steps: vec![Step::Print {
                text,
                stderr: false,
            }],
            ..Self::default()
        }
    }
}

/// One step of a [`Plan`].
enum Step {
    /// Run bcc's driver on these arguments, `argv[0]` first.
    Bcc(Vec<OsString>),
    /// Run bcc's driver to link what the steps before compiled, which runs
    /// only when every one of them succeeded.
    Link(Vec<OsString>),
    /// Print text.
    Print { text: String, stderr: bool },
    /// Run a program (one bcc built, or a bundled tool) and exit with its
    /// status, with its standard input read from `stdin` if given.
    Run {
        program:   PathBuf,
        /// The program's `argv[0]`, when it is not `program`.
        name:      Option<OsString>,
        arguments: Vec<OsString>,
        stdin:     Option<PathBuf>,
    },
}

/// A directory removed with its contents when dropped.
struct TemporaryDirectory(PathBuf);

impl TemporaryDirectory {
    /// Creates a fresh directory under the system's temporary directory.
    fn create() -> std::io::Result<Self> {
        use std::sync::atomic::{
            AtomicU32,
            Ordering,
        };
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "bcc-run-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                | Ok(()) => return Ok(Self(path)),
                | Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {},
                | Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

/// A bcc step as GCC's and Clang's `-v` and `-###` print a subprocess, in
/// `style`, starting with the path of the running bcc, which runs the step
/// in process.
fn command_line(step: &[OsString], style: crate::backend::llvm::CommandStyle) -> String {
    let program = std::env::current_exe().map_or_else(|_| step[0].clone(), PathBuf::into_os_string);
    let mut line = Vec::new();
    drop(crate::backend::llvm::write_command(
        &mut line,
        style,
        &program,
        step[1..].iter().map(OsString::as_os_str),
    ));
    String::from_utf8_lossy(&line).into_owned()
}

/// The target a personality compiles for by default: the host's, with GCC
/// and TCC preferring MinGW on Windows and Clang following the host's ABI.
fn host_target(personality: Personality) -> Target {
    if cfg!(windows) {
        match personality {
            | Personality::Msvc | Personality::ClangCl | Personality::IcxCl => Target::WindowsMsvc,
            | Personality::Clang | Personality::Icx if cfg!(target_env = "msvc") =>
                Target::WindowsMsvc,
            | _ => Target::WindowsGnu,
        }
    } else if matches!(
        personality,
        Personality::Msvc | Personality::ClangCl | Personality::IcxCl
    ) {
        Target::WindowsMsvc
    } else if cfg!(target_env = "musl") {
        Target::LinuxMusl
    } else {
        Target::LinuxGnu
    }
}

/// The exit status a program's `status` gives the shell.
fn exit_status(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    status.code().unwrap_or(1)
}

/// Writes `text` to stdout or stderr, ignoring a closed stream.
fn print(text: &str, stderr: bool) {
    use std::io::Write as _;
    if stderr {
        drop(std::io::stderr().lock().write_all(text.as_bytes()));
    } else {
        let mut stdout = std::io::stdout().lock();
        drop(
            stdout
                .write_all(text.as_bytes())
                .and_then(|()| stdout.flush()),
        );
    }
}

// Tests
#[cfg(test)]
mod tests;
