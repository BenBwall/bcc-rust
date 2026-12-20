//! Orders the inputs and linker options as the command line gave them,
//! classifies each input file, and names the outputs `-c` and `-S` write.

#[expect(
    clippy::disallowed_types,
    reason = "Clap owns argv; output names are startup paths outside compilation arenas."
)]
use std::path::PathBuf;
use std::{
    ffi::OsStr,
    path::Path,
};

use clap::ArgMatches;

use super::{
    super::{
        output_file,
        personality::Personality,
    },
    Cli,
    MainError,
};

/// One input, in command-line order.
#[derive(Clone, Copy, Debug)]
pub(super) enum Input<'a> {
    /// A C translation unit's source.
    C(Source<'a>),
    /// Assembly, which the bundled clang assembles.
    Assembly(Assembly<'a>),
    /// An object, archive or library file, or a linker option.
    Link(&'a OsStr),
    /// The operand of a `-Xlinker` option, which goes to the linker as it
    /// is: it is never an input file of its own, even where it names one
    /// or is spelled `-Xlinker`.
    LinkerOperand(&'a OsStr),
}

impl<'a> Input<'a> {
    pub(super) const fn c_source(self) -> Option<Source<'a>> {
        match self {
            | Self::C(source) => Some(source),
            | _ => None,
        }
    }

    /// The file the input names, if it is one: not `--input`, stdin or a
    /// linker option.
    pub(super) fn file(self) -> Option<&'a Path> {
        match self {
            | Self::C(Source::File(path) | Source::Preprocessed(path)) if path != Path::new("-") =>
                Some(path),
            | Self::Assembly(assembly) => Some(assembly.path),
            | Self::Link(name) | Self::LinkerOperand(name)
                if !name.to_string_lossy().starts_with('-') =>
                Some(Path::new(name)),
            | _ => None,
        }
    }
}

/// A C translation unit's source.
#[derive(Clone, Copy, Debug)]
pub(super) enum Source<'a> {
    /// `--input TEXT`, named `<input>`.
    Text(&'a str),
    /// A file, or `-` for stdin.
    File(&'a Path),
    /// Already preprocessed text (`.i`, or `-x cpp-output`), which is not
    /// preprocessed again, as GCC's `-fpreprocessed` reads it.
    Preprocessed(&'a Path),
}

impl<'a> Source<'a> {
    pub(super) fn path(self) -> &'a Path {
        match self {
            | Self::Text(_) => Path::new("<input>"),
            | Self::File(path) | Self::Preprocessed(path) => path,
        }
    }
}

/// An assembly input and the `-x` language it was given under.
#[derive(Clone, Copy, Debug)]
pub(super) struct Assembly<'a> {
    pub(super) path:     &'a Path,
    /// `-x assembler` (false) or `-x assembler-with-cpp` (true), or `None`
    /// to decide by extension.
    pub(super) language: Option<bool>,
}

impl Assembly<'_> {
    /// Whether the C preprocessor runs first: `-x assembler-with-cpp`, or
    /// a `.S` or `.sx` file without `-x`.
    pub(super) fn preprocessed(self) -> bool {
        self.language.unwrap_or_else(|| {
            matches!(
                self.path.extension().and_then(OsStr::to_str),
                Some("S" | "sx")
            )
        })
    }
}

/// The inputs and linker options in command-line order, each file
/// classified by the `-x` language in effect, otherwise by its extension:
/// `.c` and `.h` are C, `.i` preprocessed C, `.s`, `.S` and `.sx` assembly,
/// and anything else goes to the linker, as GCC decides.
#[expect(
    clippy::disallowed_types,
    reason = "Startup orders clap's argument values in a `Vec` beside clap's own."
)]
pub(super) fn ordered_inputs<'a>(
    args: &'a Cli,
    matches: &ArgMatches,
) -> Result<Vec<Input<'a>>, MainError> {
    enum Language {
        C,
        Preprocessed,
        Assembly(bool),
    }
    enum Item<'a> {
        File(&'a Path),
        Link(Input<'a>),
        Language(&'a str),
    }
    if let Some(text) = &args.input.input {
        let mut inputs = Vec::from([Input::C(Source::Text(text))]);
        inputs.extend(link_options(args));
        return Ok(inputs);
    }
    let indices = |id: &str| matches.indices_of(id).into_iter().flatten();
    let mut items: Vec<(usize, Item<'a>)> = indices("input_files")
        .zip(&args.input.input_files)
        .map(|(index, path)| (index, Item::File(path)))
        .chain(
            indices("link_option")
                .zip(link_options(args))
                .map(|(index, option)| (index, Item::Link(option))),
        )
        .chain(
            indices("language")
                .zip(&args.driver.language)
                .map(|(index, language)| (index, Item::Language(language))),
        )
        .collect();
    items.sort_by_key(|(index, _)| *index);
    let mut language = None;
    let mut inputs = Vec::with_capacity(items.len());
    for (_, item) in items {
        match item {
            | Item::Language(name) => {
                language = match name {
                    | "none" => None,
                    | "c" | "c-header" => Some(Language::C),
                    | "cpp-output" => Some(Language::Preprocessed),
                    | "assembler" => Some(Language::Assembly(false)),
                    | "assembler-with-cpp" => Some(Language::Assembly(true)),
                    | _ => return Err(MainError::LanguageNotRecognized(name.into())),
                };
            },
            | Item::Link(option) => inputs.push(option),
            | Item::File(path) => inputs.push(match language {
                | Some(Language::C) => Input::C(Source::File(path)),
                | Some(Language::Preprocessed) => Input::C(Source::Preprocessed(path)),
                | Some(Language::Assembly(preprocessed)) => Input::Assembly(Assembly {
                    path,
                    language: Some(preprocessed),
                }),
                | None => by_extension(path),
            }),
        }
    }
    if !args.input.link_only
        && inputs.iter().all(|input| {
            matches!(input, Input::Link(option) | Input::LinkerOperand(option)
            if option.to_string_lossy().starts_with('-'))
        })
    {
        return Err(MainError::Driver("no input files"));
    }
    Ok(inputs)
}

/// The linker options in order, each the command line gave as an option:
/// the word after `-Xlinker` is its operand, so `-Xlinker -Xlinker x`
/// passes `-Xlinker` itself and leaves `x` an input again, as GCC reads it.
/// A file named `-Xlinker` comes from the input files and takes no operand.
///
/// An empty operand, and every operand under `zig cc`, stays a linker input
/// of its own: Intel's drivers drop an empty argument, which changes the
/// word `-Xlinker` takes, and zig refuses an operand outside its linker's
/// vocabulary even in a step that does not link. bcc models neither yet.
fn link_options(args: &Cli) -> impl Iterator<Item = Input<'_>> {
    // The zig personality names the driver after zig itself.
    let zig = args.driver.driver_name.as_deref() == Some(Personality::ZigCc.name());
    let mut operand = false;
    args.driver.link_option.iter().map(move |option| {
        let option: &OsStr = option.as_ref();
        if std::mem::take(&mut operand) && !option.is_empty() && !zig {
            Input::LinkerOperand(option)
        } else {
            operand = option == "-Xlinker";
            Input::Link(option)
        }
    })
}

/// The input `path` is without `-x`: `-` (stdin), `.c` and `.h` are C, `.i`
/// preprocessed C, `.s`, `.S` and `.sx` assembly, and anything else goes to
/// the linker.
fn by_extension(path: &Path) -> Input<'_> {
    match path.extension().and_then(OsStr::to_str) {
        | _ if path == Path::new("-") => Input::C(Source::File(path)),
        | Some("c" | "h") => Input::C(Source::File(path)),
        | Some("i") => Input::C(Source::Preprocessed(path)),
        | Some("s" | "S" | "sx") => Input::Assembly(Assembly {
            path,
            language: None,
        }),
        | _ => Input::Link(path.as_os_str()),
    }
}

/// Whether the command line compiles any C input, whose code a back end
/// writes; an assembly input goes to the assembler whatever the back end.
pub(in crate::cli) fn compiles_c(args: &Cli, matches: &ArgMatches) -> bool {
    ordered_inputs(args, matches).map_or(true, |inputs| {
        inputs.iter().any(|input| matches!(input, Input::C(_)))
    })
}

/// What the driver does with an input, for the personalities.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::cli) enum InputKind {
    /// Compile it as C, preprocessed or not.
    C,
    /// Assemble it, after preprocessing it (`.S`, `.sx`) or not (`.s`).
    Assembly { preprocessed: bool },
    /// Pass it to the linker.
    Link,
}

/// What the driver does with `path` without `-x`.
pub(in crate::cli) fn kind(path: &Path) -> InputKind {
    match by_extension(path) {
        | Input::C(_) => InputKind::C,
        | Input::Assembly(assembly) => InputKind::Assembly {
            preprocessed: assembly.preprocessed(),
        },
        | Input::Link(_) | Input::LinkerOperand(_) => InputKind::Link,
    }
}

/// What the driver does with an input under the `-x` language `name`, or
/// `None` when the name does not decide it (`none`, or one bcc refuses).
pub(in crate::cli) fn kind_of_language(name: &str) -> Option<InputKind> {
    Some(match name {
        | "c" | "c-header" | "cpp-output" => InputKind::C,
        | "assembler" => InputKind::Assembly {
            preprocessed: false,
        },
        | "assembler-with-cpp" => InputKind::Assembly { preprocessed: true },
        | _ => return None,
    })
}

/// The `-o` path, or the input's file name with `extension` in the working
/// directory, as GCC names a `-c` or `-S` output.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Output paths are startup paths beside clap's."
)]
pub(super) fn output_or_stem(
    output: Option<&Path>,
    input: &Path,
    extension: &str,
) -> Result<PathBuf, MainError> {
    if let Some(output) = output {
        return Ok(output.to_path_buf());
    }
    if input == Path::new("<input>") {
        return Err(MainError::Driver(
            "-c and -S name their output after the input file; give -o for --input",
        ));
    }
    // Stdin's output is `-.o` or `-.s`, as GCC and Clang name it.
    let name = input.file_name().map_or(input.as_os_str(), |name| name);
    Ok(Path::new(name).with_extension(extension))
}

/// Refuses a final output that is one of the input files, before any job
/// runs: compilation writes temporary objects, so only this check stops the
/// link from replacing a source, as GCC refuses `gcc a.c b.c -o a.c`. The
/// comparison is by file identity (device and inode on Unix), so a symbolic
/// or hard link to an input is refused too. An input that cannot be read is
/// left for its job to report. `links` says whether `-Xlinker`'s operand
/// counts as an input: in a link, and under clang-cl, which checks it even
/// in a step that does not link.
pub(super) fn check_output(
    inputs: &[Input<'_>],
    output: &Path,
    links: bool,
) -> Result<(), MainError> {
    if output == Path::new("-") {
        return Ok(());
    }
    // `-Xlinker`'s operand is no input of a step that does not link, so
    // `-c a.c -o a.o -Xlinker a.o` may rewrite `a.o`, as with GCC and
    // Clang; a link keeps the guard for the files its linker reads.
    let inputs = inputs
        .iter()
        .filter(|input| links || !matches!(input, Input::LinkerOperand(_)));
    for path in inputs.filter_map(|input| input.file()) {
        if std::fs::metadata(path).is_err() {
            continue;
        }
        let same_file = output_file::is_input(path, output).map_err(|source| {
            MainError::InspectOutputFileError {
                path: output.into(),
                source,
            }
        })?;
        if same_file {
            return Err(MainError::OutputIsInput {
                input:  path.into(),
                output: output.into(),
            });
        }
    }
    Ok(())
}
