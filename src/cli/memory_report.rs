//! `--memory-report[=FILE]`: one line, as bcc exits, with the most bytes the
//! arenas and regions of every thread held committed at once over the whole
//! process and, where `/proc/self/status` gives it, the process's peak
//! resident set:
//!
//! ```text
//! bcc: memory report: peak-committed-bytes=21495808 peak-resident-bytes=20475904
//! ```
//!
//! With a file the line is that file's whole content, which bcc creates or
//! truncates as it reads the option (a file it cannot create is a driver
//! error before any job) and writes as it exits. Without one the line goes
//! to stderr, the last thing bcc itself writes there; a program bcc ran
//! (`--interpret`, TCC's `-run`) may have left a line unfinished, so after
//! one the report starts with a newline of its own. The last request
//! wins, and a file that is stderr itself goes to stderr as without one. A
//! file that is stdout itself (`/dev/stdout`, or the file stdout is
//! redirected to) is not truncated either: the line follows everything else
//! bcc writes there, unless bcc writes binary output there (an object, an
//! executable or bitcode to `-o -`, `--emit=llvm-bc`), which a line would
//! corrupt, and the option is then a driver error before any job. So is a
//! file the command line names as an input, an output or a dependency file
//! (`-MF`), which the report would overwrite or be overwritten by. A
//! process killed by a signal leaves the file empty.
//!
//! The committed peak comes from the counts every region keeps
//! (`util::vm::accounting`), summed over threads as they change, so the
//! same command line gives the same number on every run: it covers every
//! job and driver step of the process (an earlier unit's peak stays in it)
//! and a thread that renders output beside the compilation worker, and
//! leaves out thread stacks, what libraries allocate outside the arenas
//! (clap's arguments, LLVM's back end), and the assembler, linker or
//! program bcc runs as a process of its own. The resident peak (`VmHWM`)
//! counts everything the process touched, the executable's own pages
//! included, varies a little from run to run, and is left out where `/proc`
//! cannot tell it. A thread records a commit just after the OS makes it and
//! a release just before, so the figure never exceeds the true peak and can
//! fall short of it by what other threads were committing at that moment.
//! Every exit after the arguments parse reports, with 0 where no job ran;
//! an argument error, `--help` and `--version` report nothing, and under a
//! driver personality neither does a command line its parser refused or a
//! plan that only answers a query. Tests read the line to bound how a
//! compilation's memory grows with its input, which a parent's view of the
//! child (`wait4`'s `ru_maxrss`) cannot tell: it includes the parent's image
//! before `exec`.

use std::{
    fs::File,
    io::Write as _,
    path::Path,
    sync::{
        Mutex,
        atomic::{
            AtomicBool,
            Ordering,
        },
    },
};

/// Whether a step of the command line asked for the report.
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Where the report goes when not to stderr.
static SINK: Mutex<Option<Sink>> = Mutex::new(None);

/// A destination of the report other than stderr.
enum Sink {
    /// The file the option named.
    File(File),
    /// A file that is stdout itself, which the line follows.
    Stdout,
}

/// Whether bcc ran a program whose output reached its stderr.
static RAN_PROGRAM: AtomicBool = AtomicBool::new(false);

/// Asks for the report, to `file` if given, which is created or truncated
/// now; a step of the command line that parsed `--memory-report` calls it,
/// and a driver personality whose own parser read `-Xbcc
/// --memory-report[=FILE]` calls it before its plan's first step. The last
/// request wins: the file of an earlier one is not written to. A file that
/// is stderr or stdout itself (`/dev/stderr`, or the file stderr is
/// redirected to) is not opened, which would truncate that stream's output:
/// the report goes to stderr as without a file, or follows the output on
/// stdout. The caller checks the file with [`conflict`] first.
///
/// # Errors
/// The file cannot be created.
pub(super) fn request(file: Option<&Path>) -> std::io::Result<()> {
    let sink = match file {
        | Some(path) if is_stream(path, Stream::Stderr) => None,
        | Some(path) if is_stream(path, Stream::Stdout) => Some(Sink::Stdout),
        | Some(path) => Some(Sink::File(File::create(path)?)),
        | None => None,
    };
    *SINK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = sink;
    REQUESTED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Where `--memory-report` sends the report.
pub(super) enum Destination<'a> {
    /// Stderr, for the bare option.
    Stderr,
    /// The file `--memory-report=FILE` names.
    File(&'a Path),
}

impl<'a> Destination<'a> {
    /// The destination `option`, one argument bcc reads, names, or `None` if
    /// it is not `--memory-report`.
    pub(super) fn of(option: &'a std::ffi::OsStr) -> Option<Self> {
        let bytes = option.as_encoded_bytes();
        if bytes == b"--memory-report" {
            return Some(Self::Stderr);
        }
        let path = bytes.strip_prefix(b"--memory-report=")?;
        // SAFETY: the prefix is ASCII, so what follows it starts on a
        // boundary of the platform encoding `as_encoded_bytes` produced.
        let path = unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(path) };
        Some(Self::File(Path::new(path)))
    }

    /// The file, if any.
    pub(super) const fn file(&self) -> Option<&'a Path> {
        match *self {
            | Self::Stderr => None,
            | Self::File(path) => Some(path),
        }
    }
}

/// What bcc reads or writes at a path of its command line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role {
    /// An input file.
    Input,
    /// The output (`-o`).
    Output,
    /// The dependency file (`-MF`).
    Dependencies,
}

impl Role {
    /// How a diagnostic names a file of this role.
    const fn name(self) -> &'static str {
        match self {
            | Self::Input => "input file",
            | Self::Output => "output file",
            | Self::Dependencies => "dependency file",
        }
    }
}

/// Why the report cannot go to the file a request names.
#[derive(Debug)]
pub(super) enum Conflict<'a> {
    /// The file is stdout, where bcc writes binary output.
    BinaryStdout,
    /// The command line reads or writes the file as `role`.
    File(Role, &'a Path),
}

impl std::fmt::Display for Conflict<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            | Self::BinaryStdout => f.write_str("it is stdout, where bcc writes binary output"),
            | Self::File(role, path) => write!(f, "it is the {} '{}'", role.name(), path.display()),
        }
    }
}

/// Checks that the report file `report` is no file the command line reads
/// or writes (`files`, by identity, so a link counts), and that it is not
/// stdout when `binary_stdout` says bcc writes binary output there: the
/// report would truncate the file or follow binary output, or the job
/// would overwrite the report.
pub(super) fn conflict<'a>(
    report: &Path,
    mut files: impl Iterator<Item = (Role, &'a Path)>,
    binary_stdout: bool,
) -> Option<Conflict<'a>> {
    if binary_stdout && is_stream(report, Stream::Stdout) {
        return Some(Conflict::BinaryStdout);
    }
    files
        .find(|&(_, path)| path != Path::new("-") && super::output_file::same_file(report, path))
        .map(|(role, path)| Conflict::File(role, path))
}

/// A standard stream the report file may name.
#[derive(Clone, Copy)]
enum Stream {
    Stdout,
    Stderr,
}

/// Whether `path` names the file `stream` writes to.
#[cfg(unix)]
fn is_stream(path: &Path, stream: Stream) -> bool {
    use std::os::{
        fd::AsFd as _,
        unix::fs::MetadataExt as _,
    };
    let Ok(target) = std::fs::metadata(path) else {
        return false;
    };
    let descriptor = match stream {
        | Stream::Stdout => std::io::stdout().as_fd().try_clone_to_owned(),
        | Stream::Stderr => std::io::stderr().as_fd().try_clone_to_owned(),
    };
    let Ok(descriptor) = descriptor else {
        return false;
    };
    File::from(descriptor)
        .metadata()
        .is_ok_and(|stream| stream.dev() == target.dev() && stream.ino() == target.ino())
}

/// Whether `path` names the file `stream` writes to; Windows has no name
/// for a process's own streams, so a file is always a file of its own.
#[cfg(not(unix))]
fn is_stream(_: &Path, _: Stream) -> bool {
    false
}

/// Notes that a program bcc ran wrote to its stderr, which may end without a
/// newline.
pub(super) fn note_program_ran() {
    RAN_PROGRAM.store(true, Ordering::Relaxed);
}

/// Writes the report line, if a step asked for it. `main` calls it last,
/// after any error message of its own.
#[doc(hidden)]
pub fn print() {
    if !REQUESTED.load(Ordering::Relaxed) {
        return;
    }
    let committed = crate::util::vm::accounting::process_peak();
    #[cfg(target_os = "linux")]
    let resident = resident_peak();
    #[cfg(not(target_os = "linux"))]
    let resident: Option<u64> = None;
    let write = |out: &mut dyn std::io::Write| {
        write!(out, "bcc: memory report: peak-committed-bytes={committed}")?;
        if let Some(resident) = resident {
            write!(out, " peak-resident-bytes={resident}")?;
        }
        writeln!(out)
    };
    let mut sink = SINK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match sink.as_mut() {
        | Some(Sink::File(file)) => {
            drop(write(file));
            return;
        },
        | Some(Sink::Stdout) => {
            let mut stdout = std::io::stdout().lock();
            if RAN_PROGRAM.load(Ordering::Relaxed) {
                drop(writeln!(stdout));
            }
            drop(write(&mut stdout));
            drop(stdout.flush());
            return;
        },
        | None => {},
    }
    let mut stderr = std::io::stderr().lock();
    if RAN_PROGRAM.load(Ordering::Relaxed) {
        drop(writeln!(stderr));
    }
    drop(write(&mut stderr));
}

/// The process's peak resident set in bytes (`VmHWM`), read into a buffer
/// on the stack; `None` if `/proc` cannot tell it.
#[cfg(target_os = "linux")]
fn resident_peak() -> Option<u64> {
    use std::io::Read as _;

    // `VmHWM` is among the first twenty lines, well inside the buffer.
    let mut buffer = [0_u8; 4096];
    let mut file = File::open("/proc/self/status").ok()?;
    let mut length = 0;
    while length < buffer.len() {
        match file.read(&mut buffer[length..]).ok()? {
            | 0 => break,
            | read => length += read,
        }
    }
    let line = buffer[..length]
        .split(|&byte| byte == b'\n')
        .find_map(|line| line.strip_prefix(b"VmHWM:"))?;
    let kibibytes = std::str::from_utf8(line)
        .ok()?
        .trim()
        .strip_suffix("kB")?
        .trim()
        .parse::<u64>()
        .ok()?;
    kibibytes.checked_mul(1024)
}
