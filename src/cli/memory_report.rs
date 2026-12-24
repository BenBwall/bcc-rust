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

/// The file the report goes to, if the option named one.
static FILE: Mutex<Option<File>> = Mutex::new(None);

/// Whether bcc ran a program whose output reached its stderr.
static RAN_PROGRAM: AtomicBool = AtomicBool::new(false);

/// Asks for the report, to `file` if given, which is created or truncated
/// now; a step of the command line that parsed `--memory-report` calls it,
/// and a driver personality whose own parser read `-Xbcc
/// --memory-report[=FILE]` calls it before its plan's first step. The last
/// request wins: the file of an earlier one is not written to. A file that
/// is stderr itself (`/dev/stderr`, or the file stderr is redirected to) is
/// not opened, which would truncate stderr's output, and the report goes to
/// stderr as without a file.
///
/// # Errors
/// The file cannot be created.
pub(super) fn request(file: Option<&Path>) -> std::io::Result<()> {
    let created = match file {
        | Some(path) if !is_stderr(path) => Some(File::create(path)?),
        | _ => None,
    };
    *FILE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = created;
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

/// Whether `path` names the file stderr writes to.
#[cfg(unix)]
fn is_stderr(path: &Path) -> bool {
    use std::os::{
        fd::AsFd as _,
        unix::fs::MetadataExt as _,
    };
    let Ok(target) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(stderr) = std::io::stderr().as_fd().try_clone_to_owned() else {
        return false;
    };
    File::from(stderr)
        .metadata()
        .is_ok_and(|stderr| stderr.dev() == target.dev() && stderr.ino() == target.ino())
}

/// Whether `path` names the file stderr writes to; Windows has no name for
/// a process's own stderr, so a file is always a file of its own.
#[cfg(not(unix))]
fn is_stderr(_: &Path) -> bool {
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
    let mut file = FILE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(file) = file.as_mut() {
        drop(write(file));
        return;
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
