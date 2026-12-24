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
//! one the report starts with a newline of its own.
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
//! cannot tell it. Every exit after the arguments parse reports, with 0
//! where no job ran; an argument error, `--help` and `--version` report
//! nothing. Tests read the line to bound how a compilation's memory grows
//! with its input, which a parent's view of the child (`wait4`'s
//! `ru_maxrss`) cannot tell: it includes the parent's image before `exec`.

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
/// now; a step of the command line that parsed `--memory-report` calls it.
///
/// # Errors
/// The file cannot be created.
pub(super) fn request(file: Option<&Path>) -> std::io::Result<()> {
    if let Some(path) = file {
        let created = File::create(path)?;
        *FILE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(created);
    }
    REQUESTED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Asks for the report as a driver personality's command line does, with
/// `-Xbcc --memory-report[=FILE]`, before its plan runs any step, so that a
/// plan that ends early reports too. A file that cannot be created is left
/// to the step that reads the option, which reports it.
pub(super) fn request_forwarded<S: AsRef<std::ffi::OsStr>>(arguments: &[S]) {
    for pair in arguments.windows(2) {
        if pair[0].as_ref() != "-Xbcc" {
            continue;
        }
        let Some(option) = pair[1].as_ref().to_str() else {
            continue;
        };
        if option == "--memory-report" {
            drop(request(None));
        } else if let Some(path) = option.strip_prefix("--memory-report=") {
            drop(request(Some(Path::new(path))));
        }
    }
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
