//! `--memory-report`: one line on standard error as bcc exits, after
//! everything else it writes there, with the most bytes the arenas and
//! regions of every job on the command line held committed at once and,
//! where `/proc/self/status` gives it, the process's peak resident set:
//!
//! ```text
//! bcc: memory report: peak-committed-bytes=21495808 peak-resident-bytes=20475904
//! ```
//!
//! The committed peak comes from the counts every region keeps
//! (`util::vm::accounting`) on the compilation worker, which runs every job
//! and driver step, so the same command line gives the same number on
//! every run; it leaves out the worker's stack, what libraries allocate
//! outside the arenas (clap's arguments, LLVM's back end), and the
//! assembler, linker or program bcc runs as a process of its own. The
//! resident peak (`VmHWM`) counts everything the process touched, the
//! executable's own pages included, varies a little from run to run, and
//! is left out where `/proc` cannot tell it. A command line that ends in
//! an argument error runs no job and prints no report. Tests read the line
//! to bound how a compilation's memory grows with its input, which a
//! parent's view of the child (`wait4`'s `ru_maxrss`) cannot tell: it
//! includes the parent's image before `exec`.

use std::{
    io::Write as _,
    sync::atomic::{
        AtomicBool,
        AtomicUsize,
        Ordering,
    },
};

/// Whether a step of the command line asked for the report.
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// The worker's committed peak, kept once its work ends.
static COMMITTED: AtomicUsize = AtomicUsize::new(0);

/// Asks for the report; a step of the command line that parsed
/// `--memory-report` calls it.
pub(super) fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

/// Keeps this thread's committed peak for [`print`]; the compilation worker
/// calls it once every step has run, before its counts end with it.
pub(super) fn record() {
    COMMITTED.store(
        crate::util::vm::accounting::peak().committed,
        Ordering::Relaxed,
    );
}

/// Writes the report line, if a step asked for it. `main` calls it last,
/// after any error message of its own.
#[doc(hidden)]
pub fn print() {
    if !REQUESTED.load(Ordering::Relaxed) {
        return;
    }
    let committed = COMMITTED.load(Ordering::Relaxed);
    let mut stderr = std::io::stderr().lock();
    drop(write!(
        stderr,
        "bcc: memory report: peak-committed-bytes={committed}"
    ));
    #[cfg(target_os = "linux")]
    if let Some(resident) = resident_peak() {
        drop(write!(stderr, " peak-resident-bytes={resident}"));
    }
    drop(writeln!(stderr));
}

/// The process's peak resident set in bytes (`VmHWM`), read into a buffer
/// on the stack; `None` if `/proc` cannot tell it.
#[cfg(target_os = "linux")]
fn resident_peak() -> Option<u64> {
    use std::io::Read as _;

    // `VmHWM` is among the first twenty lines, well inside the buffer.
    let mut buffer = [0_u8; 4096];
    let mut file = std::fs::File::open("/proc/self/status").ok()?;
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
