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
//! error before any job) and writes as it exits. Processes that write one
//! report file at once each append their line in one `write` (on Unix), so
//! the file holds one complete line from each process that writes after the
//! last one to open it, and never a partial or interleaved line. Without a
//! file the line goes to stderr, the last thing bcc itself writes there; a
//! program bcc ran (`--interpret`, TCC's `-run`) may have left a line
//! unfinished, so after one the report starts with a newline of its own,
//! written with the line in the same `write`. The last request
//! wins, and a file that is stderr itself goes to stderr as without one. A
//! file that is stdout itself (`/dev/stdout`, or the file stdout is
//! redirected to) is not truncated either: the line follows everything else
//! bcc writes there, unless bcc writes binary output there (an object, an
//! executable or bitcode to `-o -`, `--emit=llvm-bc`), which a line would
//! corrupt, and the option is then a driver error before any job. So is a
//! file the command line reads or writes, named or derived (an input, the
//! output, the dependency file, the object `-c` names after its input),
//! which the report would overwrite or be overwritten by ([`request`]). A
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
/// stdout, unless `binary_stdout` says bcc writes binary output there.
///
/// The file may be none of `files`, the files the command line reads or
/// writes, which [`open_report`] decides before it creates or truncates
/// anything.
///
/// # Errors
/// The file is one of `files` or stdout with binary output, or cannot be
/// opened.
pub(super) fn request<'a>(
    file: Option<&Path>,
    files: &[(Role, &'a Path)],
    binary_stdout: bool,
) -> Result<(), Refusal<'a>> {
    // Stderr redirected to a file the command line writes or reads
    // (`-o x.o 2> x.o`) would take the line into that file, for the bare
    // option and for a file that is stderr itself alike.
    let to_stderr = file.is_none_or(|path| is_stream(path, Stream::Stderr));
    if to_stderr
        && let Some(&(role, file)) = files
            .iter()
            .find(|&&(_, file)| is_stream(file, Stream::Stderr))
    {
        return Err(Refusal::Conflict(Conflict::File(role, file)));
    }
    let sink = match file {
        | Some(path) if is_stream(path, Stream::Stderr) => None,
        | Some(path) if is_stream(path, Stream::Stdout) => {
            if binary_stdout {
                return Err(Refusal::Conflict(Conflict::BinaryStdout));
            }
            // Stdout redirected to a file the command line writes or reads
            // (`-o x.o > x.o`) would take the line into that file.
            if let Some(&(role, file)) = files
                .iter()
                .find(|&&(_, file)| is_stream(file, Stream::Stdout))
            {
                return Err(Refusal::Conflict(Conflict::File(role, file)));
            }
            Some(Sink::Stdout)
        },
        | Some(path) => Some(Sink::File(open_report(path, files)?)),
        | None => None,
    };
    *SINK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = sink;
    REQUESTED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Opens the report file `path` for [`request`], having decided first,
/// without creating or truncating anything, that it is none of `files`.
///
/// A file that exists (through any symbolic link) is compared with each of
/// `files` by identity, so a link or another spelling counts, and opened
/// without creating or truncating it; only a regular file is then
/// truncated, so `/dev/null`, a FIFO or a terminal take the line as an
/// `open` for writing gives it. A file that does not exist yet is compared
/// by where it would be created: the canonical directory of its path, or of
/// the target of a symbolic link that dangles, and its final name, in the
/// file system's case rule, against each of `files` placed the same way,
/// and then created exclusively (`O_EXCL`). Whatever appeared at the name
/// since (another bcc writing the same report, or a link) is opened as an
/// existing file, so a link to one of `files` is refused and a regular file
/// is truncated. Once created it is compared again by identity, before any
/// job runs, and refused without removing it: nothing has been written to
/// it, and the name is the one the command line gave the report. No path
/// removes it.
fn open_report<'a>(path: &Path, files: &[(Role, &'a Path)]) -> Result<File, Refusal<'a>> {
    use super::output_file::is_opened_file;
    let conflict = |role, file| Refusal::Conflict(Conflict::File(role, file));
    if std::fs::metadata(path).is_ok() {
        return open_existing(path, files);
    }
    let report = location(path);
    if let Some(report) = &report
        && let Some(&(role, file)) = files
            .iter()
            .find(|&&(_, file)| report.same(location(file).as_ref()))
    {
        return Err(conflict(role, file));
    }
    // Created exclusively, at the end of any dangling link (into a
    // directory that is missing too, whose `open` then fails as such).
    let resolved = resolve_links(path);
    let target = resolved.as_deref().unwrap_or(path);
    let opened = match report_options().create_new(true).open(target) {
        | Ok(opened) => opened,
        // Whatever appeared at the name since the checks is taken as an
        // existing file: compared with the plan's files before it is
        // truncated, so a link to an input is refused and another bcc
        // writing the same report (a parallel build) wins or loses the
        // race as `open` decides, as before.
        | Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists =>
            return open_existing(target, files),
        | Err(error) => return Err(Refusal::Io(error)),
    };
    if let Some(&(role, file)) = files
        .iter()
        .find(|&&(_, file)| is_opened_file(&opened, file))
    {
        return Err(conflict(role, file));
    }
    Ok(opened)
}

/// Opens the existing report file `path`: compared with each of `files` by
/// identity, opened without creating or truncating it, compared again, and
/// only then truncated, and only if it is a regular file.
fn open_existing<'a>(path: &Path, files: &[(Role, &'a Path)]) -> Result<File, Refusal<'a>> {
    use super::output_file::is_opened_file;
    let conflict = |role, file| Refusal::Conflict(Conflict::File(role, file));
    let regular = std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file());
    if regular
        && let Some(&(role, file)) = files.iter().find(|&&(_, file)| {
            std::fs::metadata(file).is_ok()
                && super::output_file::is_input(file, path).unwrap_or(false)
        })
    {
        return Err(conflict(role, file));
    }
    let opened = report_options().open(path).map_err(Refusal::Io)?;
    if regular {
        if let Some(&(role, file)) = files
            .iter()
            .find(|&&(_, file)| is_opened_file(&opened, file))
        {
            return Err(conflict(role, file));
        }
        opened.set_len(0).map_err(Refusal::Io)?;
    }
    Ok(opened)
}

/// How the report file is opened: for writing, and on Unix appending
/// (`O_APPEND`), so that each process's line lands after whatever another
/// process writing the same report wrote since this one opened the file,
/// rather than over it at an offset of its own. Windows keeps a plain write:
/// its append access cannot truncate the file.
fn report_options() -> std::fs::OpenOptions {
    let mut options = std::fs::OpenOptions::new();
    _ = options.write(true).append(cfg!(unix));
    options
}

/// Where a file that does not exist yet would be created: the canonical
/// directory and the final name.
#[expect(
    clippy::disallowed_types,
    reason = "Startup paths beside clap's, compared once before any job."
)]
struct Location {
    directory: std::path::PathBuf,
    name:      std::ffi::OsString,
}

impl Location {
    /// Whether `other` is the same place, comparing names as the host's
    /// file systems usually do: without case on Windows and macOS.
    fn same(&self, other: Option<&Self>) -> bool {
        let Some(other) = other else {
            return false;
        };
        if self.directory != other.directory {
            return false;
        }
        if cfg!(any(windows, target_os = "macos")) {
            self.name.eq_ignore_ascii_case(&other.name)
        } else {
            self.name == other.name
        }
    }
}

/// Where `path` names a file: the target of each symbolic link it passes
/// through (one that dangles included, whose target `open` creates), then
/// its directory made canonical and its final name; `None` where the
/// directory cannot be read, so that opening it fails anyway.
#[expect(
    clippy::disallowed_methods,
    reason = "Startup paths beside clap's, compared once before any job."
)]
fn location(path: &Path) -> Option<Location> {
    let path = resolve_links(path)?;
    let name = path.file_name()?.to_owned();
    let directory = std::fs::canonicalize(path.parent()?).ok()?;
    Some(Location { directory, name })
}

/// `path` made absolute and followed through each symbolic link it names,
/// one that dangles included, to the file `open` would reach or create.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Startup paths beside clap's, compared once before any job."
)]
fn resolve_links(path: &Path) -> Option<std::path::PathBuf> {
    let mut path = std::path::absolute(path).ok()?;
    // Linux's limit on the links one name may pass through.
    for _ in 0..40 {
        match std::fs::symlink_metadata(&path) {
            | Ok(metadata) if metadata.file_type().is_symlink() => {
                let target = std::fs::read_link(&path).ok()?;
                path = path.parent()?.join(target);
            },
            | _ => break,
        }
    }
    Some(path)
}

/// Why a request for the report failed.
#[derive(Debug)]
pub(super) enum Refusal<'a> {
    /// The file is one bcc reads or writes, or stdout with binary output.
    Conflict(Conflict<'a>),
    /// The file cannot be opened.
    Io(std::io::Error),
}

impl std::fmt::Display for Refusal<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            | Self::Conflict(conflict) => conflict.fmt(f),
            | Self::Io(error) => error.fmt(f),
        }
    }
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

    /// How a diagnostic names the destination of a report to `file`, or to
    /// stderr without one: `'FILE'` or `stderr`.
    pub(super) fn named(file: Option<&'a Path>) -> impl std::fmt::Display + 'a {
        std::fmt::from_fn(move |f| match file {
            | Some(path) => write!(f, "'{}'", path.display()),
            | None => f.write_str("stderr"),
        })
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
/// after any error message of its own. A report file or stdout that cannot
/// take the line (`/dev/full`) is an error on stderr, and `false` tells
/// `main` to fail a run that otherwise succeeded.
#[doc(hidden)]
#[must_use]
pub fn print() -> bool {
    if !REQUESTED.load(Ordering::Relaxed) {
        return true;
    }
    let committed = crate::util::vm::accounting::process_peak();
    #[cfg(target_os = "linux")]
    let resident = resident_peak();
    #[cfg(not(target_os = "linux"))]
    let resident: Option<u64> = None;
    let mut sink = SINK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // On a stream a program bcc ran may have left a line unfinished.
    let newline = !matches!(*sink, Some(Sink::File(_))) && RAN_PROGRAM.load(Ordering::Relaxed);
    // The whole line, with that newline, is formatted on the stack and
    // written with one `write`, so that processes appending to one report
    // file never leave a partial or interleaved line.
    let mut buffer = [0_u8; 128];
    let line = line(&mut buffer, newline, committed, resident);
    let written = match sink.as_mut() {
        | Some(Sink::File(file)) => file.write_all(line),
        | Some(Sink::Stdout) => {
            let mut stdout = std::io::stdout().lock();
            // Whatever bcc printed before goes first, in writes of its own.
            stdout
                .flush()
                .and_then(|()| stdout.write_all(line))
                .and_then(|()| stdout.flush())
        },
        | None => {
            drop(std::io::stderr().lock().write_all(line));
            Ok(())
        },
    };
    if let Err(error) = &written {
        drop(writeln!(
            std::io::stderr().lock(),
            "error: cannot write the memory report: {error}"
        ));
    }
    written.is_ok()
}

/// The report line in `buffer`, after a newline if `newline` says so: at
/// most 1 + 41 + 20 + 21 + 20 + 1 bytes, which the buffer holds.
fn line(buffer: &mut [u8; 128], newline: bool, committed: usize, resident: Option<u64>) -> &[u8] {
    let mut cursor = std::io::Cursor::new(&mut buffer[..]);
    let formatted = (|| {
        if newline {
            writeln!(cursor)?;
        }
        write!(
            cursor,
            "bcc: memory report: peak-committed-bytes={committed}"
        )?;
        if let Some(resident) = resident {
            write!(cursor, " peak-resident-bytes={resident}")?;
        }
        writeln!(cursor)
    })();
    debug_assert!(formatted.is_ok(), "the report line fits its buffer");
    let length = usize::try_from(cursor.position()).unwrap_or(0);
    &buffer[..length]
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
