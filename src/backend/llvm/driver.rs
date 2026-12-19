//! Emits objects in-process through LLVM-C, then invokes bundled clang/LLD
//! only to link. MinGW discovery matches the native build helper.

use std::{
    borrow::Cow,
    ffi::OsStr,
    fmt,
    io::{
        self,
        Write,
    },
    path::{
        Path,
        PathBuf,
    },
    process::{
        Command,
        Output,
    },
    sync::atomic::{
        AtomicBool,
        AtomicU8,
        AtomicU64,
        Ordering,
    },
};

use crate::target::{
    CodeOptions,
    Target,
};

/// Builds a verified post-ABI module with LLVM-C and links only when requested.
pub(crate) fn compile_module(
    module: &crate::ir::Module<'_>,
    out_path: &Path,
    options: LlvmOptions,
) -> io::Result<()> {
    compile_module_checked(module, out_path, options, 0, |_| true).map(|_| ())
}

/// Checks surviving annotated calls after LLVM's actual IR pass pipeline and
/// before object emission. Rejected diagnostics leave the output untouched.
pub(crate) fn compile_module_checked(
    module: &crate::ir::Module<'_>,
    out_path: &Path,
    options: LlvmOptions,
    diagnostic_count: usize,
    check: impl FnOnce(&[usize]) -> bool,
) -> io::Result<bool> {
    let arena = crate::util::bump::Bump::new();
    // An executable's object goes to a temporary file beside it for the
    // link; an object goes to the output itself.
    let temporary = if options.kind == OutputKind::Object {
        None
    } else {
        let (object, file) = TemporaryObject::create(out_path, "o", &arena)?;
        drop(file);
        Some(object)
    };
    let object_path = temporary
        .as_ref()
        .map_or(out_path, |object| object.0.as_path());
    let stream = streamed_path(object_path, &arena);
    let buffer = super::api::Session::with_code(&arena, options.target, options.code, |api| {
        super::build_module(module, options.target, api, &arena)
            .map_err(|error| io::Error::other(error.to_string()))?;
        #[cfg(feature = "memory-trace")]
        crate::util::trace::checkpoint("llvm module built");
        let Some(machine) = api
            .prepare_checked(
                options.target,
                options.opt,
                options.disable_llvm_passes,
                |api| check(api.call_diagnostic_counts(diagnostic_count, &arena)),
            )
            .map_err(|error| io::Error::other(error.to_string()))?
        else {
            return Ok(None);
        };
        #[cfg(feature = "memory-trace")]
        crate::util::trace::checkpoint("llvm passes run");
        match stream {
            | Some(name) => {
                // Create or truncate the file as `std::fs::write` would, with
                // its errors, before LLVM opens it.
                drop(std::fs::File::create(object_path)?);
                api.emit_object_file(&machine, name).map_err(|error| {
                    drop(std::fs::remove_file(object_path));
                    io::Error::other(error.to_string())
                })?;
                Ok(Some(None))
            },
            | None => api
                .emit_to_memory(&machine, false)
                .map(|buffer| Some(Some(buffer)))
                .map_err(|error| io::Error::other(error.to_string())),
        }
    })?;
    #[cfg(feature = "memory-trace")]
    crate::util::trace::checkpoint("llvm object emitted");
    let Some(buffer) = buffer else {
        return Ok(false);
    };
    if let Some(buffer) = &buffer {
        crate::backend::write_object(object_path, buffer.bytes())?;
    }
    let Some(object) = temporary else {
        return Ok(true);
    };
    let toolchain = Toolchain::bundled(options.target)?;
    let atomic = needs_atomic_runtime(module);
    let stack = module.uses_trampolines();
    if !atomic && !stack {
        return toolchain
            .link_object(&object.0, out_path, options)
            .map(|()| true);
    }
    let mut command = toolchain.command(&object.0, out_path, options);
    if atomic {
        _ = command.arg("-latomic");
    }
    // LLD will not infer the executable stack trampolines need.
    if stack {
        _ = command.arg(EXECUTABLE_STACK);
    }
    finish(run_link(&mut command)?, out_path).map(|()| true)
}

/// Finishes a clang job that wrote `out_path`: its diagnostics are the error
/// when it failed. For `-`, clang wrote the object, or LLD the executable, to
/// the stdout that `run` captured, which goes to bcc's own, as Clang writes
/// `-o -`. Otherwise what the job printed there goes to bcc's stdout, as
/// GCC's and Clang's drivers leave the linker's: Meson names the linker from
/// what `-Wl,--version` prints, and `CMake` from `-Wl,-v`.
fn finish(output: Output, out_path: &Path) -> io::Result<()> {
    if !output.status.success() {
        return Err(io::Error::other(ClangError(output)));
    }
    if out_path == Path::new("-") {
        return crate::backend::write_object(out_path, &output.stdout);
    }
    if !output.stdout.is_empty() {
        let mut stdout = io::stdout().lock();
        stdout.write_all(&output.stdout)?;
        stdout.flush()?;
    }
    Ok(())
}

/// `path` as LLVM opens it, when LLVM can write an object there as it goes:
/// a regular file or one not yet created, named in UTF-8 (LLVM's encoding
/// on Windows) and not `-`, which LLVM takes for stdout. A pipe or device
/// keeps the in-memory object, since LLVM's object writers seek back to
/// patch headers.
fn streamed_path<'a>(
    path: &Path,
    arena: &'a crate::util::bump::Bump,
) -> Option<&'a std::ffi::CStr> {
    let name = path.to_str().filter(|name| *name != "-")?;
    match std::fs::metadata(path) {
        | Ok(metadata) if metadata.is_file() => {},
        | Err(error) if error.kind() == io::ErrorKind::NotFound => {},
        | _ => return None,
    }
    let bytes = arena.alloc_slice_fill_iter(name.bytes().chain([0]));
    std::ffi::CStr::from_bytes_with_nul(bytes).ok()
}

/// What makes clang's driver link `crtfastmath.o` into an executable
/// (where the GCC installation has one, and not with `-shared`): its
/// `-ffast-math`, which at link time changes nothing else.
const FAST_MATH_RUNTIME: &str = "-ffast-math";

/// The linker option that gives an executable the executable stack its
/// GNU nested functions' trampolines run on, as GCC's objects get one.
pub(crate) const EXECUTABLE_STACK: &str = "-Wl,-z,execstack";

/// The linker [`select_linker`] chose for this run: `None` for the bundled
/// LLD.
#[expect(
    clippy::disallowed_types,
    reason = "The driver sets the command line's linker name once per run, outside compilation."
)]
static LINKER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Makes links run `linker`, named as Clang's `-fuse-ld=` names one (`bfd`,
/// `gold`, a path, or empty for the system's `ld`), in place of the bundled
/// LLD; `None` or `lld` keeps LLD. The bundled clang finds it and refuses a
/// name it cannot find, in Clang's words. The driver allows another linker
/// only for Linux targets.
pub(crate) fn select_linker(linker: Option<&str>) {
    let mut selected = LINKER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *selected = linker
        .filter(|&name| name != "lld" && !is_bundled_lld(name))
        .map(str::to_owned);
}

/// Whether `linker`, a `-fuse-ld=` value, is a path to the bundled LLD,
/// which is the linker `lld` names: it gets LLD's GNU ld defaults as `lld`
/// does.
fn is_bundled_lld(linker: &str) -> bool {
    let bundled = Path::new(BUNDLED_CLANG).with_file_name(if cfg!(windows) {
        "ld.lld.exe"
    } else {
        "ld.lld"
    });
    Path::new(linker).is_absolute()
        && matches!(
            (std::fs::canonicalize(linker), std::fs::canonicalize(bundled)),
            (Ok(chosen), Ok(bundled)) if chosen == bundled
        )
}

/// The options that choose the linker of a link to `kind` for `target`:
/// `-fuse-ld=` for the bundled clang, then the linker options that keep a
/// GNU ld default LLD changed. bcc links with LLD where GCC and the pinned
/// Clang run the system's GNU ld, and since LLD 16 a version script naming
/// a symbol the link does not define is an error
/// (`--no-undefined-version`), which GNU ld ignores: zlib's configure links
/// a one-function library against its whole `zlib.map` to learn whether
/// shared libraries work. They come before the command line's own linker
/// options, so its `-Wl,--no-undefined-version` still wins, and only for
/// LLD: another linker keeps its own defaults.
fn linker_options(
    linker: Option<&str>,
    target: Target,
    kind: OutputKind,
) -> impl Iterator<Item = std::ffi::OsString> + use<> {
    let choice = concat_os("-fuse-ld=", OsStr::new(linker.unwrap_or("lld")));
    let gnu_ld = (linker.is_none()
        && matches!(target, Target::LinuxGnu | Target::LinuxMusl)
        && kind != OutputKind::Object)
        .then(|| "-Wl,--undefined-version".into());
    std::iter::once(choice).chain(gnu_ld)
}

/// [`linker_options`] for the linker [`select_linker`] chose.
fn selected_linker_options(
    target: Target,
    kind: OutputKind,
) -> impl Iterator<Item = std::ffi::OsString> + use<> {
    let selected = LINKER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    linker_options(selected.as_deref(), target, kind)
}

/// How the toolchain prints each command it runs to stderr first, for the
/// driver's `-v`: [`CommandStyle`] as a number, or 0 for not at all.
static PRINT_COMMANDS: AtomicU8 = AtomicU8::new(0);

/// How a compiler driver spells the commands it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum CommandStyle {
    /// Clang's `-###`: every word quoted, with `"`, `\` and `$` escaped by
    /// a backslash.
    Clang = 1,
    /// GCC's `-###`: a word with a character other than a letter, digit,
    /// `_`, `/`, `-` or `.` quoted as Clang quotes it, the others bare.
    GccDryRun = 2,
    /// GCC's `-v`: every word bare.
    GccVerbose = 3,
    /// Clang's `-v`: the program quoted as for `-###`, and an argument only
    /// when it holds a space, `"`, `\` or `$` (LLVM's `sys::printArg`
    /// without `Quote`). libtool greps a link's `-v` output for ` -lc ` to
    /// learn whether the compiler links the C library itself.
    ClangVerbose = 4,
}

/// Makes the toolchain print each command it runs, in `style`, before
/// running it, for the driver's `-v`; `None` prints nothing.
pub(crate) fn print_commands(style: Option<CommandStyle>) {
    PRINT_COMMANDS.store(style.map_or(0, |style| style as u8), Ordering::Relaxed);
}

/// Whether a hosted Linux executable links the C library's math functions
/// (`-lm`) without being asked: bcc's own driver does, so that `sqrt`
/// links, while GCC's, Clang's and TCC's drivers link only what `-lm` asks
/// for, which Autoconf's `AC_SEARCH_LIBS([sqrt], [m])` tells apart.
static LINK_MATH_LIBRARY: AtomicBool = AtomicBool::new(true);

/// Makes a hosted Linux link add `-lm` (`true`, the default) or leave it to
/// the command line, as the personalities ask.
pub(crate) fn link_math_library(link: bool) {
    LINK_MATH_LIBRARY.store(link, Ordering::Relaxed);
}

/// The option that links the math library into an executable for `target`,
/// if [`link_math_library`] asks for it there. C99 §7.12 real math is
/// provided by a separate library on Linux.
fn math_library(target: Target) -> Option<&'static str> {
    (matches!(target, Target::LinuxGnu | Target::LinuxMusl)
        && LINK_MATH_LIBRARY.load(Ordering::Relaxed))
    .then_some("-lm")
}

/// The style [`print_commands`] asked for, if any.
fn printed_style() -> Option<CommandStyle> {
    match PRINT_COMMANDS.load(Ordering::Relaxed) {
        | 1 => Some(CommandStyle::Clang),
        | 2 => Some(CommandStyle::GccDryRun),
        | 3 => Some(CommandStyle::GccVerbose),
        | 4 => Some(CommandStyle::ClangVerbose),
        | _ => None,
    }
}

/// Runs `command` to completion, first printing it when
/// [`print_commands`] asked for that.
fn run(command: &mut Command) -> io::Result<Output> {
    if let Some(style) = printed_style() {
        drop(write_command(
            &mut io::stderr().lock(),
            style,
            command.get_program(),
            command.get_args(),
        ));
    }
    command.output()
}

/// Runs `command`, a link by the bundled clang, as [`run`] does, and when
/// [`print_commands`] asked for them also prints the commands clang runs,
/// the linker's among them, as `clang -###` lists them. GCC's and Clang's
/// `-v` show the linker's command, from which `CMake` reads the libraries
/// and directories every link gets (`CMAKE_C_IMPLICIT_LINK_LIBRARIES`) and
/// which linker it is.
fn run_link(command: &mut Command) -> io::Result<Output> {
    if let Some(style) = printed_style() {
        drop(write_command(
            &mut io::stderr().lock(),
            style,
            command.get_program(),
            command.get_args(),
        ));
        let listed = Command::new(command.get_program())
            .arg("-###")
            .args(command.get_args())
            .output()?;
        let mut stderr = io::stderr().lock();
        // A dry run that fails (a linker `-fuse-ld=` names that clang cannot
        // find) lists no command that will run; the link reports the error.
        let listing = if listed.status.success() {
            String::from_utf8_lossy(&listed.stderr)
        } else {
            Cow::Borrowed("")
        };
        for words in clang_listed_commands(&listing) {
            if let Some((program, arguments)) = words.split_first() {
                drop(write_command(
                    &mut stderr,
                    style,
                    program.as_ref(),
                    arguments.iter().map(AsRef::as_ref),
                ));
            }
        }
    }
    command.output()
}

/// The commands `clang -###` lists in `text`, each ` "word" "word"...` with
/// `"`, `\` and `$` escaped by a backslash and ended by an unquoted newline;
/// a quoted word may hold a newline of its own, as an object named
/// `new\nline.o` does. Its other lines (the version, the target, the
/// installed directory) are none.
#[expect(
    clippy::disallowed_types,
    reason = "The words of a startup command line clang printed are owned strings."
)]
fn clang_listed_commands(text: &str) -> Vec<Vec<String>> {
    let mut commands = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some((words, after)) = clang_listed_command(rest) {
            commands.push(words);
            rest = after;
        } else {
            rest = rest.split_once('\n').map_or("", |(_, after)| after);
        }
    }
    commands
}

/// The command `clang -###` lists at the start of `text`, and the text after
/// its line; `None` if no command starts there.
#[expect(
    clippy::disallowed_types,
    reason = "The words of a startup command line clang printed are owned strings."
)]
fn clang_listed_command(text: &str) -> Option<(Vec<String>, &str)> {
    let mut rest = text.strip_prefix(' ')?;
    let mut words = Vec::new();
    loop {
        let mut word = String::new();
        let mut characters = rest.strip_prefix('"')?.chars();
        loop {
            match characters.next()? {
                | '"' => break,
                | '\\' => word.push(characters.next()?),
                | character => word.push(character),
            }
        }
        words.push(word);
        rest = characters.as_str();
        if let Some(next) = rest.strip_prefix(' ') {
            rest = next;
            continue;
        }
        let after = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix('\n'))
            .or_else(|| rest.is_empty().then_some(rest))?;
        return Some((words, after));
    }
}

/// Writes a command as a compiler driver's `-v` or `-###` prints one, in
/// `style`: a space before each word, then a newline. GCC's rule is
/// `gcc.cc`'s `execute`.
pub(crate) fn write_command<'a>(
    out: &mut impl Write,
    style: CommandStyle,
    program: &'a OsStr,
    arguments: impl IntoIterator<Item = &'a OsStr>,
) -> io::Result<()> {
    for (index, word) in std::iter::once(program).chain(arguments).enumerate() {
        let bytes = word.as_encoded_bytes();
        let quoted = match style {
            | CommandStyle::Clang => true,
            // GCC quotes an empty word in both forms (`""`).
            | CommandStyle::GccDryRun =>
                bytes.is_empty()
                    || !bytes.iter().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'/' | b'-' | b'.')
                    }),
            | CommandStyle::GccVerbose => bytes.is_empty(),
            | CommandStyle::ClangVerbose =>
                index == 0
                    || bytes
                        .iter()
                        .any(|byte| matches!(byte, b' ' | b'"' | b'\\' | b'$')),
        };
        if !quoted {
            out.write_all(b" ")?;
            out.write_all(bytes)?;
            continue;
        }
        out.write_all(b" \"")?;
        for byte in bytes {
            if matches!(byte, b'"' | b'\\' | b'$') {
                out.write_all(b"\\")?;
            }
            out.write_all(std::slice::from_ref(byte))?;
        }
        out.write_all(b"\"")?;
    }
    out.write_all(b"\n")
}

/// Whether LLVM lowers some atomic operation of `module` to a libatomic
/// call: a generic byte-wise operation, a 128-bit one, or a misaligned one.
/// An executable that contains it links `-latomic`.
pub(crate) fn needs_atomic_runtime(module: &crate::ir::Module<'_>) -> bool {
    module.functions().any(|(_, f)| {
        f.body.as_ref().is_some_and(|body| {
            body.blocks().any(|block| {
                body.block_insts(block).iter().any(|&inst| {
                    matches!(body.inst(inst), crate::ir::InstData::Atomic { op, ty, align, .. }
                        if op.is_bytes() || *ty == crate::ir::Type::I128
                            || !op.is_fence() && align.bytes() < u64::from(ty.bits() / 8))
                })
            })
        })
    })
}

/// A temporary file beside the output (an object, or the native back
/// end's assembly), deleted on success and on failure.
pub(crate) struct TemporaryObject(PathBuf);

impl TemporaryObject {
    /// Exclusively creates a file with `extension` beside the output, or in
    /// the temporary directory when the output's directory takes no new
    /// file (`-o /dev/null`, which configure scripts link to, as musl's
    /// does for each linker option it checks). Only a file this invocation
    /// created acquires a cleanup guard; collisions are retried.
    pub(crate) fn create(
        out_path: &Path,
        extension: &str,
        arena: &crate::util::bump::Bump,
    ) -> io::Result<(Self, std::fs::File)> {
        use std::fmt::Write as _;

        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut suffix = crate::util::bump::ArenaString::new_in(arena);
        let mut base = operand(out_path).into_owned().into_os_string();
        let mut beside = true;
        loop {
            suffix.clear();
            write!(
                suffix,
                ".bcc-{}-{}.{extension}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )
            .map_err(io::Error::other)?;
            let mut name = base.clone();
            name.push(suffix.as_str());
            let path = PathBuf::from(name);
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                | Ok(file) => return Ok((Self(path), file)),
                | Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {},
                | Err(error)
                    if beside
                        && matches!(
                            error.kind(),
                            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                        ) =>
                {
                    beside = false;
                    base = std::env::temp_dir().join("bcc").into_os_string();
                },
                | Err(error) => return Err(error),
            }
        }
    }
}

impl TemporaryObject {
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TemporaryObject {
    fn drop(&mut self) {
        drop(std::fs::remove_file(&self.0));
    }
}

/// LLVM IR passes and target-machine code generation options. The comparison
/// arms of `middle-end.md` are settings of `opt` and `disable_llvm_passes`; the
/// module map of `llvm.rs` lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LlvmOptions {
    /// IR pipeline and machine level; none is equivalent to O0.
    pub(crate) opt:                 Option<OptLevel>,
    /// Runs no LLVM IR pass at all, not even the always-inliner, while the
    /// code generator keeps the selected optimization level.
    pub(crate) disable_llvm_passes: bool,
    pub(crate) target:              Target,
    pub(crate) kind:                OutputKind,
    /// The relocation and thread-local storage models.
    pub(crate) code:                CodeOptions,
    /// An executable links `crtfastmath.o`, as `-ffast-math` makes the
    /// compilers' drivers link it (see
    /// `CompilerConfiguration::links_fast_math_runtime`).
    pub(crate) fast_math_runtime:   bool,
}

/// An LLVM optimization level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OptLevel {
    O0,
    O1,
    O2,
    O3,
    Os,
    Oz,
}

impl OptLevel {
    pub(crate) const fn flag(self) -> &'static str {
        match self {
            | Self::O0 => "-O0",
            | Self::O1 => "-O1",
            | Self::O2 => "-O2",
            | Self::O3 => "-O3",
            | Self::Os => "-Os",
            | Self::Oz => "-Oz",
        }
    }
}

/// What clang produces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OutputKind {
    /// An object file (`-c`).
    Object,
    /// A linked executable, position-independent on Linux as clang links
    /// it by default.
    Executable,
    /// An executable linked at a fixed address (`-no-pie`), which code
    /// compiled with `-fno-pic` needs.
    PositionDependentExecutable,
    /// A shared library (`-shared`), which code compiled with `-fpic` or
    /// `-fPIC` can go into.
    SharedLibrary,
}

impl OutputKind {
    /// The clang driver flag that links this kind, if it needs one.
    pub(crate) const fn link_flag(self) -> Option<&'static str> {
        match self {
            | Self::Object => Some("-c"),
            | Self::Executable => None,
            | Self::PositionDependentExecutable => Some("-no-pie"),
            | Self::SharedLibrary => Some("-shared"),
        }
    }
}

/// Where clang and the target's system root are.
#[derive(Clone, Debug)]
pub(crate) struct Toolchain {
    clang:   PathBuf,
    /// The MinGW installation that links Windows GNU executables.
    sysroot: Option<PathBuf>,
}

/// The pinned clang of the checkout this compiler was built from. The build
/// installs it under `target/llvm`, so the path is fixed at compile time;
/// a compiler copied away from its checkout must be given a [`Toolchain`].
#[cfg(windows)]
const BUNDLED_CLANG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/target/llvm/bin/clang.exe");
#[cfg(not(windows))]
const BUNDLED_CLANG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/target/llvm/bin/clang");

impl Toolchain {
    /// The checkout's bundled clang, with the MinGW system root when
    /// `target` is Windows GNU. Fails with [`io::ErrorKind::NotFound`] if
    /// either is missing.
    pub(crate) fn bundled(target: Target) -> io::Result<Self> {
        let clang = Path::new(BUNDLED_CLANG);
        if !clang.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                NotFound(
                    "the bundled clang; build the repository first",
                    BUNDLED_CLANG,
                ),
            ));
        }
        let sysroot = match target {
            | Target::WindowsGnu => Some(mingw_root().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    NotFound(
                        "MinGW; set MINGW_ROOT to an installation containing include/windows.h",
                        "",
                    ),
                )
            })?),
            | _ => None,
        };
        Ok(Self {
            clang: PathBuf::from(clang),
            sysroot,
        })
    }

    /// This toolchain with `sysroot`, when given, as the system root it
    /// links and assembles against instead of its own, as `--sysroot`
    /// selects one for the headers.
    #[must_use]
    pub(crate) fn with_sysroot(mut self, sysroot: Option<&Path>) -> Self {
        if let Some(sysroot) = sysroot {
            self.sysroot = Some(sysroot.to_path_buf());
        }
        self
    }

    /// The clang executable.
    #[cfg(test)]
    pub(crate) fn clang(&self) -> &Path {
        &self.clang
    }

    /// Links an object with the bundled toolchain.
    pub(crate) fn link_object(
        &self,
        object: &Path,
        out_path: &Path,
        options: LlvmOptions,
    ) -> io::Result<()> {
        finish(
            run_link(&mut self.command(object, out_path, options))?,
            out_path,
        )
    }

    /// Assembles an assembly file into an object (`OutputKind::Object`) or
    /// an executable linked with LLD, for the native back end.
    pub(crate) fn assemble(
        &self,
        assembly: &Path,
        out_path: &Path,
        target: Target,
        kind: OutputKind,
    ) -> io::Result<()> {
        self.assemble_linking(assembly, out_path, target, kind, &[])
    }

    /// [`Self::assemble`], linking an executable with the extra `libraries`
    /// (`-latomic`) as well.
    pub(crate) fn assemble_linking(
        &self,
        assembly: &Path,
        out_path: &Path,
        target: Target,
        kind: OutputKind,
        libraries: &[&str],
    ) -> io::Result<()> {
        let mut command = Command::new(&self.clang);
        _ = command.arg(concat_os("--target=", target.triple().as_ref()));
        if let Some(sysroot) = &self.sysroot {
            _ = command.arg(concat_os("--sysroot=", sysroot.as_os_str()));
        }
        if kind != OutputKind::Object {
            _ = command.args(selected_linker_options(target, kind));
        }
        _ = command.args(kind.link_flag());
        _ = command
            .arg(operand(assembly).as_os_str())
            .arg("-o")
            .arg(out_path);
        if kind != OutputKind::Object {
            _ = command.args(math_library(target));
            _ = command.args(libraries);
            return finish(run_link(&mut command)?, out_path);
        }
        finish(run(&mut command)?, out_path)
    }

    /// Links `inputs` (objects, archives, libraries and linker options such
    /// as `-lm` or `-Wl,...`, in command-line order) into `out_path`, the
    /// way the driver links several translation units. `atomic_runtime`
    /// adds `-latomic` after them, as one object's link adds it, and
    /// `executable_stack` the executable stack trampolines need.
    pub(crate) fn link_inputs<'a>(
        &self,
        inputs: impl IntoIterator<Item = &'a OsStr>,
        out_path: &Path,
        options: LlvmOptions,
        (atomic_runtime, executable_stack): (bool, bool),
    ) -> io::Result<()> {
        let mut command = Command::new(&self.clang);
        _ = command
            .arg(concat_os("--target=", options.target.triple().as_ref()))
            .args(options.opt.map(OptLevel::flag));
        // Clang passes `-debug` to the MSVC linker for this; elsewhere the
        // linker keeps the sections by itself.
        if options.code.debug_info && options.target == Target::WindowsMsvc {
            _ = command.arg("-g");
        }
        if let Some(sysroot) = &self.sysroot {
            _ = command.arg(concat_os("--sysroot=", sysroot.as_os_str()));
        }
        _ = command
            .args(selected_linker_options(options.target, options.kind))
            .args(options.code.hardening.link_flags())
            .args(options.kind.link_flag())
            .args(inputs)
            .arg("-o")
            .arg(out_path);
        if options.fast_math_runtime {
            _ = command.arg(FAST_MATH_RUNTIME);
        }
        _ = command.args(math_library(options.target));
        if atomic_runtime {
            _ = command.arg("-latomic");
        }
        if executable_stack {
            _ = command.arg(EXECUTABLE_STACK);
        }
        finish(run_link(&mut command)?, out_path)
    }

    /// Assembles or compiles one input the bundled clang understands, such as
    /// an assembly file, into the object `out_path`. `options` come before
    /// the input: its `-x` language and preprocessor options.
    pub(crate) fn compile_foreign<'a>(
        &self,
        input: &Path,
        out_path: &Path,
        target: Target,
        options: impl IntoIterator<Item = &'a OsStr>,
    ) -> io::Result<()> {
        let mut command = self.foreign_command(target, options);
        _ = command
            .arg("-c")
            .arg(operand(input).as_os_str())
            .arg("-o")
            .arg(out_path);
        let output = Self::run_foreign(&mut command)?;
        // Clang wrote the object for `-o -` to the stdout `run` captured.
        if out_path == Path::new("-") {
            return crate::backend::write_object(out_path, &output.stdout);
        }
        // Otherwise what the assembler printed there, as `-Wa,--version`
        // prints its identity.
        let mut stdout = io::stdout().lock();
        stdout.write_all(&output.stdout)?;
        stdout.flush()
    }

    /// Preprocesses one input as [`Self::compile_foreign`] would before
    /// assembling it (`-E`), and writes the text to `out`. `options` come
    /// before the input, as there.
    pub(crate) fn preprocess_foreign<'a>(
        &self,
        input: &Path,
        target: Target,
        options: impl IntoIterator<Item = &'a OsStr>,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        let mut command = self.foreign_command(target, options);
        _ = command.arg("-E").arg(operand(input).as_os_str());
        let output = Self::run_foreign(&mut command)?;
        out.write_all(&output.stdout)?;
        out.flush()
    }

    /// The bundled clang for `target`, in the sysroot, with `options`.
    fn foreign_command<'a>(
        &self,
        target: Target,
        options: impl IntoIterator<Item = &'a OsStr>,
    ) -> Command {
        let mut command = Command::new(&self.clang);
        _ = command.arg(concat_os("--target=", target.triple().as_ref()));
        if let Some(sysroot) = &self.sysroot {
            _ = command.arg(concat_os("--sysroot=", sysroot.as_os_str()));
        }
        _ = command.args(options);
        command
    }

    /// Runs a foreign job, with its diagnostics as the error when it fails.
    /// The warnings of one that succeeds go to stderr, as GCC and Clang
    /// show an assembly input's `#warning`.
    fn run_foreign(command: &mut Command) -> io::Result<Output> {
        let output = run(command)?;
        if output.status.success() {
            drop(io::stderr().write_all(&output.stderr));
            Ok(output)
        } else {
            Err(io::Error::other(ClangError(output)))
        }
    }

    /// The external link command. No IR parsing or compilation takes place.
    pub(crate) fn command(&self, object: &Path, out_path: &Path, options: LlvmOptions) -> Command {
        self.link_command(object, out_path, options, true)
    }

    /// A link whose caller supplies startup and runtime support. Clang's
    /// `-nostdlib` suppresses its default libraries, but not an explicit
    /// `-lm`, so this path also omits our automatic hosted libraries.
    #[cfg(test)]
    pub(crate) fn freestanding_command(
        &self,
        object: &Path,
        out_path: &Path,
        options: LlvmOptions,
    ) -> Command {
        self.link_command(object, out_path, options, false)
    }

    fn link_command(
        &self,
        object: &Path,
        out_path: &Path,
        options: LlvmOptions,
        hosted: bool,
    ) -> Command {
        let mut command = Command::new(&self.clang);
        _ = command
            .arg(concat_os("--target=", options.target.triple().as_ref()))
            .args(options.opt.map(OptLevel::flag));
        if let Some(sysroot) = &self.sysroot {
            _ = command.arg(concat_os("--sysroot=", sysroot.as_os_str()));
        }
        _ = command
            .args(selected_linker_options(options.target, options.kind))
            .args(options.code.hardening.link_flags())
            .args(options.kind.link_flag())
            .arg(operand(object).as_os_str())
            .arg("-o")
            .arg(out_path);
        // The CLI links the hosted C runtime, with its math functions unless
        // `link_math_library` leaves them to the command line.
        if options.kind != OutputKind::Object {
            if options.fast_math_runtime && hosted {
                _ = command.arg(FAST_MATH_RUNTIME);
            }
            if hosted {
                _ = command.args(math_library(options.target));
            } else {
                _ = command.arg("-nostdlib");
            }
        }
        command
    }
}

/// `path` as a file operand of a command line: a relative path that starts
/// with `-`, such as an object named after `-o -app`, gets `./` before it,
/// so clang does not read it as an option.
pub(crate) fn operand(path: &Path) -> Cow<'_, Path> {
    if path.is_relative() && path.as_os_str().to_string_lossy().starts_with('-') {
        Cow::Owned(Path::new(".").join(path))
    } else {
        Cow::Borrowed(path)
    }
}

/// `prefix` followed by `value`, as one command-line argument.
fn concat_os(prefix: &str, value: &OsStr) -> std::ffi::OsString {
    let mut argument = std::ffi::OsString::from(prefix);
    argument.push(value);
    argument
}

/// The MinGW installation: `MINGW_ROOT` when it holds one, else the parent
/// of a `PATH` directory holding `gcc.exe` whose installation does, else
/// `MINGW_ROOT` as given. An installation has `windows.h` in `include` or
/// `x86_64-w64-mingw32/include`. A `MINGW_ROOT` naming no installation so
/// gives way to one on `PATH` instead of failing later on a missing header
/// or library, and still serves alone where none is needed, as when clang
/// only assembles an object. Otherwise this is the search
/// `build_support/native.rs` makes for the C helper.
pub(crate) fn mingw_root() -> Option<PathBuf> {
    let installation = |root: &Path| {
        root.join("include/windows.h").is_file()
            || root.join("x86_64-w64-mingw32/include/windows.h").is_file()
    };
    let given = std::env::var_os("MINGW_ROOT").map(PathBuf::from);
    if let Some(root) = given.as_deref()
        && installation(root)
    {
        return given;
    }
    let found = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).find_map(|directory| {
            let root = directory.parent()?;
            (directory.join("gcc.exe").is_file() && installation(root)).then(|| root.to_path_buf())
        })
    });
    found.or(given)
}

/// A clang run that failed, with what it printed.
#[derive(Debug)]
pub(crate) struct ClangError(pub(crate) Output);

impl fmt::Display for ClangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "clang failed ({}):\n{}",
            self.0.status,
            String::from_utf8_lossy(&self.0.stderr)
        )
    }
}

impl std::error::Error for ClangError {}

/// A missing tool: what it is, and where it was looked for.
#[derive(Debug)]
struct NotFound(&'static str, &'static str);

impl fmt::Display for NotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot find {}", self.0)?;
        if !self.1.is_empty() {
            write!(f, " at {}", self.1)?;
        }
        Ok(())
    }
}

impl std::error::Error for NotFound {}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bundled LLD links unless a linker was chosen, with GNU ld's
    /// leniency towards version scripts on Linux; a chosen linker keeps its
    /// own defaults.
    #[test]
    fn linker_options_choose_the_linker_and_its_defaults() {
        let options = |linker, target, kind| {
            linker_options(linker, target, kind)
                .map(|option| option.into_string().unwrap())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let lld = "-fuse-ld=lld -Wl,--undefined-version";
        assert_eq!(options(None, Target::LinuxGnu, OutputKind::Executable), lld);
        assert_eq!(
            options(None, Target::LinuxMusl, OutputKind::SharedLibrary),
            lld
        );
        assert_eq!(
            options(None, Target::LinuxGnu, OutputKind::Object),
            "-fuse-ld=lld"
        );
        assert_eq!(
            options(None, Target::WindowsGnu, OutputKind::Executable),
            "-fuse-ld=lld"
        );
        for linker in ["bfd", "gold", "/usr/bin/ld.bfd", ""] {
            let chosen = options(Some(linker), Target::LinuxGnu, OutputKind::SharedLibrary);
            assert_eq!(chosen.strip_prefix("-fuse-ld="), Some(linker), "{chosen}");
        }
    }

    /// Clang's `-v` quotes the program and the words that hold a space,
    /// `"`, `\` or `$`; its `-###` every word; GCC's `-v` none.
    #[test]
    fn each_style_quotes_the_words_its_compiler_quotes() {
        let words = [
            "/usr/bin/ld",
            "-lc",
            "a b",
            "q\"",
            "C:\\x",
            "$HOME",
            "-o",
            "out",
        ];
        let print = |style| {
            let mut line = Vec::new();
            write_command(
                &mut line,
                style,
                OsStr::new(words[0]),
                words[1..].iter().map(OsStr::new),
            )
            .unwrap();
            String::from_utf8(line).unwrap()
        };
        assert_eq!(
            print(CommandStyle::ClangVerbose),
            " \"/usr/bin/ld\" -lc \"a b\" \"q\\\"\" \"C:\\\\x\" \"\\$HOME\" -o out\n"
        );
        assert_eq!(
            print(CommandStyle::Clang),
            " \"/usr/bin/ld\" \"-lc\" \"a b\" \"q\\\"\" \"C:\\\\x\" \"\\$HOME\" \"-o\" \"out\"\n"
        );
        assert_eq!(
            print(CommandStyle::GccVerbose),
            " /usr/bin/ld -lc a b q\" C:\\x $HOME -o out\n"
        );
    }

    /// `clang -###` lists each command with every word quoted, as
    /// [`CommandStyle::Clang`] prints it; the words come back unescaped, a
    /// newline inside a word included, and the lines that name no command
    /// are none.
    #[test]
    fn clang_listed_commands_read_back_their_words() {
        let words = [
            "/usr/bin/ld.lld",
            "-o",
            "a b",
            "say \"hi\"",
            "C:\\x",
            "$HOME",
            "new\nline.o",
            "",
        ];
        let mut listing = b"clang version 23.1.5\nTarget: x86_64-unknown-linux-gnu\n".to_vec();
        for _ in 0..2 {
            write_command(
                &mut listing,
                CommandStyle::Clang,
                OsStr::new(words[0]),
                words[1..].iter().map(OsStr::new),
            )
            .unwrap();
            listing.extend_from_slice(b"InstalledDir: /usr/bin\n \"unterminated\n");
        }
        let listing = String::from_utf8(listing).unwrap();
        let expected = words.map(str::to_owned).to_vec();
        assert_eq!(
            clang_listed_commands(&listing),
            [expected.clone(), expected.clone()]
        );
        assert_eq!(
            clang_listed_commands(&listing.replace('\n', "\r\n")).len(),
            2
        );
        for other in ["", "clang version 23.1.5\n", " \"unterminated", " \"a\"x"] {
            assert!(clang_listed_commands(other).is_empty(), "{other}");
        }
    }

    /// GCC quotes an empty word in `-v` and `-###`; Clang's `-v` leaves it
    /// an empty field and its `-###` quotes it.
    #[test]
    fn empty_words_are_quoted_as_each_compiler_quotes_them() {
        let print = |style| {
            let mut line = Vec::new();
            write_command(&mut line, style, OsStr::new("cc"), [OsStr::new("")]).unwrap();
            String::from_utf8(line).unwrap()
        };
        assert_eq!(print(CommandStyle::GccVerbose), " cc \"\"\n");
        assert_eq!(print(CommandStyle::GccDryRun), " cc \"\"\n");
        assert_eq!(print(CommandStyle::Clang), " \"cc\" \"\"\n");
        assert_eq!(print(CommandStyle::ClangVerbose), " \"cc\" \n");
    }
}
