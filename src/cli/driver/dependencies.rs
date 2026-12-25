//! Writes make dependency rules for a translation unit (`-M`, `-MM`,
//! `-MD`, `-MMD`), as GCC writes them: the target, a colon, the source and
//! each header it read, wrapped with backslash-newlines, and with `-MP` an
//! empty rule for each header. Under TCC's identity they take TCC's form
//! (`gen_makedeps` in `tcctools.c`): every file on a line of its own, and
//! a link's one rule names every file its inputs read.
//!
//! The rules describe the source files a translation unit was read from,
//! C99: §5.1.1.1 paragraph 1, p. 9; PDF p. 21; source file inclusion,
//! §6.10.2, pp. 149-150; PDF pp. 161-162. Their form is a GCC convention.

#[expect(
    clippy::disallowed_types,
    reason = "Dependency files and targets are startup paths beside clap's."
)]
use std::path::PathBuf;
use std::{
    cell::RefCell,
    fmt::Write as _,
    io::{
        self,
        Write as _,
    },
    path::Path,
};

use super::{
    super::{
        Cli,
        MainError,
        diagnostic_stream::DiagnosticStream,
    },
    Source,
    options::DependencyFiles,
    output_or_stem,
};
use crate::{
    configuration::{
        CompilerIdentity,
        RuleSet,
    },
    headers::HeaderSearch,
    translation_phases::Context,
    util::bump::{
        ArenaString,
        ArenaVec,
        Bump,
    },
};

/// Where and how one translation unit's rules are written.
#[expect(
    clippy::disallowed_types,
    reason = "Dependency files and targets are startup paths beside clap's."
)]
pub(super) struct DependencyRequest {
    files:          DependencyFiles,
    /// The file, or `None` for stdout.
    destination:    Option<PathBuf>,
    /// The target without `-MT` or `-MQ`.
    default_target: PathBuf,
    /// For a TCC link, the escaped files every input read so far, one per
    /// line, which [`DependencyRequest::finish`] writes as one rule.
    #[expect(
        clippy::disallowed_types,
        reason = "The driver gathers one link's file names across its jobs."
    )]
    gathered:       Option<RefCell<String>>,
}

/// The outputs a job's rules are named after, as GCC derives them from
/// the stage and `-o`.
#[derive(Clone, Copy, Default)]
pub(super) struct DependencyNames<'a> {
    /// The path whose name, with `.d`, names the `-MD` file; `None` names
    /// it after the source in the working directory.
    pub(super) file:   Option<&'a Path>,
    /// The rule's target without `-MT` or `-MQ`; `None` is the source's
    /// name with `.o`.
    pub(super) target: Option<&'a Path>,
}

/// The rules `source` writes: for `-M` and `-MM` (`only`), to the `-MF`
/// file, the `-o` path or stdout; for `-MD` and `-MMD`, to the `-MF` file or
/// the `.d` file `names` gives. `-MF -` and `-o -` write to stdout, and a
/// `-` in `names` is not a name, so `-S -o -` names the file after the
/// source (GCC would write a file named `-.d`).
pub(super) fn request(
    args: &Cli,
    source: Source<'_>,
    only: bool,
    names: DependencyNames<'_>,
) -> Result<Option<DependencyRequest>, MainError> {
    let path = (!matches!(source, Source::Text(_))).then(|| source.path());
    request_at(args, path, only, names)
}

/// [`request`] for the input file `path`, or for text from stdin (`None`):
/// also for an assembly input, whose rules the bundled clang writes from
/// [`DependencyRequest::clang_arguments`].
pub(super) fn request_at(
    args: &Cli,
    path: Option<&Path>,
    only: bool,
    names: DependencyNames<'_>,
) -> Result<Option<DependencyRequest>, MainError> {
    let driver = &args.driver;
    let files = if only {
        driver.dependencies
    } else {
        driver.write_dependencies
    };
    let Some(files) = files else {
        return Ok(None);
    };
    let default_target = match (named(names.target), path) {
        | (Some(target), _) => target.into(),
        | (None, None) => "input.o".into(),
        | (None, Some(path)) => output_or_stem(None, path, "o")?,
    };
    let destination = match (&driver.dependency_file, only) {
        | (Some(file), _) => named(Some(file.as_path())).map(Into::into),
        | (None, true) => named(args.code_generation.output_path.as_deref()).map(Into::into),
        | (None, false) => Some(match (named(names.file), path) {
            | (Some(file), _) => file.with_extension("d"),
            | (None, None) => "input.d".into(),
            | (None, Some(path)) => output_or_stem(None, path, "d")?,
        }),
    };
    Ok(Some(DependencyRequest {
        files,
        destination,
        default_target,
        gathered: None,
    }))
}

/// A TCC link's one rule: like [`request_at`] with the output's names, but
/// every input adds the files it read, and [`DependencyRequest::finish`]
/// writes the rule once the link succeeded, as `tcc` writes `prog.d` with
/// `prog: b.c inc.h a.c` for `tcc -MD b.c a.c -o prog`.
/// TCC: `gen_makedeps` in `tcctools.c`, called after `tcc_output_file`.
#[expect(
    clippy::disallowed_types,
    reason = "The driver gathers one link's file names across its jobs."
)]
pub(super) fn request_link(
    args: &Cli,
    output: &Path,
) -> Result<Option<DependencyRequest>, MainError> {
    let names = DependencyNames {
        file:   Some(output),
        target: Some(output),
    };
    Ok(
        request_at(args, None, false, names)?.map(|request| DependencyRequest {
            gathered: Some(RefCell::new(String::new())),
            ..request
        }),
    )
}

impl DependencyRequest {
    /// The file the rules go to, or `None` for stdout.
    pub(super) fn destination(&self) -> Option<&Path> {
        self.destination.as_deref()
    }

    /// The clang options that write these rules for an input the bundled
    /// clang reads: `-M`/`-MM` for a dependency job (`only`), `-MD`/`-MMD`
    /// beside its output, to the same file and for the same targets as a C
    /// source's rules; the default target is quoted with `-MQ`, as GCC
    /// quotes it. Clang writes them in GCC's form.
    #[expect(
        clippy::disallowed_types,
        reason = "Startup builds the clang command line beside clap's arguments."
    )]
    pub(super) fn clang_arguments(&self, args: &Cli, only: bool) -> Vec<std::ffi::OsString> {
        let mut options: Vec<std::ffi::OsString> = Vec::new();
        options.push(
            match (only, self.files) {
                | (true, DependencyFiles::All) => "-M",
                | (true, DependencyFiles::User) => "-MM",
                | (false, DependencyFiles::All) => "-MD",
                | (false, DependencyFiles::User) => "-MMD",
            }
            .into(),
        );
        if let Some(file) = &self.destination {
            options.push("-MF".into());
            options.push(file.into());
        }
        if args.driver.dependency_target.is_empty() {
            options.push("-MQ".into());
            options.push(self.default_target.as_os_str().into());
        }
        for target in &args.driver.dependency_target {
            options.push("-MT".into());
            options.push(target.into());
        }
        if args.driver.phony_dependencies {
            options.push("-MP".into());
        }
        // `-MG`: a header that cannot be found is one a later step
        // generates, as for a C source; Clang takes it beside `-M`/`-MM`.
        if only && args.driver.generated_dependencies {
            options.push("-MG".into());
        }
        options
    }

    /// Adds an input the bundled clang reads, an assembly file, to a TCC
    /// link's files; TCC lists it as it lists a C source.
    pub(super) fn gather_input(&self, path: &Path) {
        if let Some(gathered) = &self.gathered {
            let mut gathered = gathered.borrow_mut();
            gathered.push_str(&path.to_string_lossy());
            gathered.push('\n');
        }
    }

    /// Writes a TCC link's one rule, from the files its inputs read.
    pub(super) fn finish(&self, args: &Cli) -> Result<(), MainError> {
        let Some(gathered) = &self.gathered else {
            return Ok(());
        };
        let arena = Bump::new();
        let gathered = gathered.borrow();
        let text = tcc_rules(
            &arena,
            args,
            &self.default_target.to_string_lossy(),
            gathered.lines(),
        );
        emit(self, &text)
    }
}

/// `path`, unless it is `-`, which names stdout rather than a file.
fn named(path: Option<&Path>) -> Option<&Path> {
    path.filter(|path| *path != Path::new("-"))
}

/// Writes the rules of the translation unit `context` read.
pub(super) fn write(
    context: &Context<'_>,
    args: &Cli,
    request: &DependencyRequest,
    stdin: bool,
) -> Result<(), MainError> {
    let arena = Bump::new();
    let mut text = ArenaString::new_in(&arena);
    let mut column = 0;
    let mut targets = args
        .driver
        .dependency_target
        .iter()
        .map(AsRef::as_ref)
        .peekable();
    let default = request.default_target.to_string_lossy();
    if targets.peek().is_none() {
        add_word(&mut text, &mut column, escape(&arena, &default));
    }
    for target in targets {
        add_word(&mut text, &mut column, target);
    }
    text.push(':');
    column += 1;
    // A header `-MG` took to be generated is listed as written, in the
    // order it was included; GCC's `-MM` leaves out a `<...>` one, which
    // Clang's lists.
    let gcc = context.configuration.compiler_identity().rules() == RuleSet::Gcc;
    let mut files = ArenaVec::new_in(&arena);
    files.extend(context.opened_source_files().filter(|&(index, _)| {
        request.files == DependencyFiles::All || !context.has_system_header_part(index)
    }));
    files.extend(
        context
            .generated_headers
            .iter()
            .filter(|&&(_, angled)| request.files == DependencyFiles::All || !angled || !gcc)
            .map(|&(index, _)| (index, context.get_source_file(index))),
    );
    files.sort_by_key(|&(index, _)| index);
    // TCC names standard input `-`, first, and its rules carry names as
    // they are, which `tcc_rules` escapes.
    let tcc = context.configuration.compiler_identity() == CompilerIdentity::Tcc;
    if tcc || request.gathered.is_some() {
        let raw = stdin.then_some("-").into_iter().chain(
            files
                .iter()
                .map(|(_, path)| &*arena.alloc_str(&path.to_string_lossy())),
        );
        if let Some(gathered) = &request.gathered {
            let mut gathered = gathered.borrow_mut();
            for name in raw {
                gathered.push_str(name);
                gathered.push('\n');
            }
            return Ok(());
        }
        let text = tcc_rules(&arena, args, &default, raw);
        return emit(request, &text);
    }
    let headers = files
        .iter()
        .map(|(_, path)| escape(&arena, &path.to_string_lossy()));
    let mut first = true;
    let mut phony = ArenaString::new_in(&arena);
    for header in headers {
        add_word(&mut text, &mut column, header);
        if !first && args.driver.phony_dependencies {
            _ = write!(phony, "\n{header}:\n");
        }
        first = false;
    }
    text.push('\n');
    text.push_str(&phony);
    emit(request, &text)
}

/// TCC's form of a rule: `target: \`, then `  file \` per file, the last
/// without the backslash; `-MP` adds `file:` for each file after the first,
/// which for a link includes the later inputs, as `tcc` writes them. Each
/// file is listed once, and only white space in its name is escaped
/// (`escape_target_dep` in `tcctools.c`).
fn tcc_rules<'a, 'h>(
    arena: &'a Bump,
    args: &Cli,
    default: &str,
    headers: impl Iterator<Item = &'h str>,
) -> ArenaString<'a> {
    let mut text = ArenaString::new_in(arena);
    let mut targets = args.driver.dependency_target.iter();
    match targets.next() {
        | Some(first) => {
            text.push_str(first);
            for target in targets {
                text.push(' ');
                text.push_str(target);
            }
        },
        | None => text.push_str(default),
    }
    text.push(':');
    let mut phony = ArenaString::new_in(arena);
    let mut seen: ArenaVec<'_, &str> = ArenaVec::new_in(arena);
    for header in headers {
        if seen.contains(&header) {
            continue;
        }
        seen.push(header);
    }
    for (index, &name) in seen.iter().enumerate() {
        let mut header = ArenaString::new_in(arena);
        for character in name.chars() {
            if character.is_ascii_whitespace() {
                header.push('\\');
            }
            header.push(character);
        }
        _ = write!(text, " \\\n  {header}");
        if index != 0 && args.driver.phony_dependencies {
            _ = writeln!(phony, "{header}:");
        }
    }
    text.push('\n');
    text.push_str(&phony);
    text
}

/// Writes the rules `text` where `request` sends them.
fn emit(request: &DependencyRequest, text: &str) -> Result<(), MainError> {
    match &request.destination {
        | Some(path) => std::fs::write(path, text.as_bytes()).map_err(|source| {
            MainError::WriteOutputFileError {
                path: path.clone(),
                source,
            }
        }),
        | None => {
            let mut stdout = io::stdout().lock();
            drop(
                stdout
                    .write_all(text.as_bytes())
                    .and_then(|()| stdout.flush()),
            );
            Ok(())
        },
    }
}

/// How Clang begins the name of a header it reached from a main file in
/// the working directory: that directory, `.`, appended to with the host's
/// separator (`llvm::sys::path::append`), so `.\sub/s.h` on Windows.
const HERE: &str = if cfg!(windows) { ".\\" } else { "./" };

/// Prints `Note: including file:` and the header to the diagnostic stream
/// for each `#include` that entered one, as `cl /showIncludes` does, with a
/// space more before the path for each level of nesting; Ninja reads the
/// path after the prefix and the spaces. `cl` names a header found beside
/// its includer by the absolute path of that directory and the name the
/// directive wrote (`C:\src\inc/deep.h`), so a relative path starts from
/// the working directory; bcc does so for every header, though `cl` keeps
/// the path of one found through a relative `/I` directory relative
/// (`inc\deep.h`). clang-cl begins a path as `-H` does.
pub(super) fn show_includes(context: &Context<'_>) {
    let arena = Bump::new();
    let mut text = ArenaString::new_in(&arena);
    let clang = context.configuration.compiler_identity().rules() == RuleSet::Clang;
    let cl = context.configuration.compiler_identity() == CompilerIdentity::Msvc;
    let directory = if cl { working_directory(&arena) } else { "" };
    for entry in context.include_entries.iter().flatten() {
        let file = context.get_source_file(entry.file);
        _ = write!(
            text,
            "Note: including file:{:width$}{}",
            "",
            if clang && entry.here { HERE } else { "" },
            width = entry.depth as usize,
        );
        if file.is_relative() && !directory.is_empty() {
            text.push_str(directory);
            text.push(std::path::MAIN_SEPARATOR);
        }
        _ = writeln!(text, "{}", file.display());
    }
    drop(DiagnosticStream.write_all(text.as_bytes()));
}

/// The working directory, which relative header names start from; empty if
/// it cannot be read.
fn working_directory(arena: &Bump) -> &str {
    std::env::current_dir().map_or("", |path| arena.alloc_str(&path.to_string_lossy()))
}

/// Prints the header each `#include` entered to stderr for `-H`, after a
/// dot per level of nesting, as GCC and Clang do. Clang names a header
/// reached from a main file in the working directory through its
/// includers' directories `./a.h` or `./sub/../b.h` ([`HERE`]), GCC `a.h`.
/// Clang escapes the name as a string literal's contents
/// (`Lexer::Stringify`), so `.\\sub\\t.h` on Windows; GCC prints it as is.
pub(super) fn header_tree(context: &Context<'_>) {
    let arena = Bump::new();
    let mut text = ArenaString::new_in(&arena);
    let clang = context.configuration.compiler_identity().rules() == RuleSet::Clang;
    // `-H` leaves out the headers the command line forces.
    for entry in context
        .include_entries
        .iter()
        .flatten()
        .filter(|entry| !entry.forced)
    {
        for _ in 0..entry.depth {
            text.push('.');
        }
        text.push(' ');
        let mut name = ArenaString::new_in(&arena);
        if clang && entry.here {
            name.push_str(HERE);
        }
        _ = write!(name, "{}", context.get_source_file(entry.file).display());
        if clang {
            for character in name.chars() {
                if matches!(character, '\\' | '"') {
                    text.push('\\');
                }
                text.push(character);
            }
        } else {
            text.push_str(&name);
        }
        text.push('\n');
    }
    drop(io::stderr().lock().write_all(text.as_bytes()));
}

/// Prints the header search directories to stderr for `-v`, as GCC and
/// Clang list them: the `-iquote` directories after `#include "..." search
/// starts here:`, the others, in search order, after `#include <...>
/// search starts here:`, and `End of search list.` Build systems such as
/// `cmake` read the list for the implicit include directories. bcc's embedded
/// resource headers are no directory on disk and are not listed.
pub(super) fn print_search(search: &HeaderSearch<'_>) {
    let arena = Bump::new();
    let mut text = ArenaString::new_in(&arena);
    text.push_str("#include \"...\" search starts here:\n");
    let on_disk = |directory: &&&Path| !directory.to_string_lossy().starts_with('<');
    for directory in search.quote.iter().filter(on_disk) {
        _ = writeln!(text, " {}", directory.display());
    }
    text.push_str("#include <...> search starts here:\n");
    let angled = search
        .angled
        .iter()
        .chain(search.system)
        .chain(search.after);
    for directory in angled.filter(on_disk) {
        _ = writeln!(text, " {}", directory.display());
    }
    text.push_str("End of search list.\n");
    drop(io::stderr().lock().write_all(text.as_bytes()));
}

/// GCC wraps rule lines before this column.
const WRAP_COLUMN: usize = 76;

/// Appends ` word`, first breaking the line with a backslash when it would
/// pass [`WRAP_COLUMN`].
fn add_word(text: &mut ArenaString<'_>, column: &mut usize, word: &str) {
    if *column != 0 {
        if *column + 1 + word.len() > WRAP_COLUMN {
            text.push_str(" \\\n ");
            *column = 1;
        } else {
            text.push(' ');
            *column += 1;
        }
    }
    text.push_str(word);
    *column += word.len();
}

/// A file name as make reads it: blanks and `#` backslashed and `$`
/// doubled, as GCC writes dependencies.
fn escape<'a>(arena: &'a Bump, name: &str) -> &'a str {
    let mut escaped = ArenaString::new_in(arena);
    for character in name.chars() {
        match character {
            | ' ' | '\t' | '#' => escaped.push('\\'),
            | '$' => escaped.push('$'),
            | _ => {},
        }
        escaped.push(character);
    }
    escaped.into_str()
}
