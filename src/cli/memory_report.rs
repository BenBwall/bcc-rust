//! `--memory-report`: one line on standard error, as the command line's
//! work ends, with the most bytes the compilation's arenas and regions held
//! committed at once and, on Linux, the process's peak resident set:
//!
//! ```text
//! bcc: memory report: peak-committed-bytes=21495808 peak-resident-bytes=20475904
//! ```
//!
//! The committed peak comes from the counts every region keeps
//! (`util::vm::accounting`), so the same input gives the same number on
//! every run; it leaves out the worker's stack and what libraries allocate
//! outside the arenas (clap's arguments, LLVM's back end). The resident
//! peak (`VmHWM` in `/proc/self/status`) counts everything the process
//! touched, the executable's own pages included, and varies a little from
//! run to run. Tests read the line to bound how a compilation's memory
//! grows with its input, which a parent's view of the child (`wait4`'s
//! `ru_maxrss`) cannot tell: it includes the parent's image before `exec`.

use std::io::Write as _;

/// Writes the report line for the work this thread has done.
pub(super) fn print() {
    let committed = crate::util::vm::accounting::peak().committed;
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
