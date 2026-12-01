//! The linker arguments `zig cc` reads itself: each piece of a `-Wl,` option,
//! each `-Xlinker` operand and each `-z` operand. zig collects them while it
//! reads the command line ([`collect`]) and checks them all after it
//! ([`check`]), whatever the step, so a command line that does not link
//! refuses one zig does not know as one that links does (the linker-argument
//! loop in `src/main.zig`).
//!
//! bcc checks their names and how many words each takes, and the keywords of
//! `-z`; it hands the arguments on to the linker as Clang's driver does, and
//! leaves their values unchecked.

/// Adds `argument`, a piece of `-Wl,` or a `-Xlinker` operand, to the linker
/// arguments zig checks, as its `cc` loop does: `-key=value` splits into its
/// key and value when its third character is not `-`, `--build-id=` and
/// `--sort-common=` are read at once, and the options whose place among the
/// inputs matters (`--as-needed`, `-Bstatic`) are read in place.
pub(super) fn collect(argument: &str, arguments: &mut Vec<String>) {
    let bytes = argument.as_bytes();
    if bytes.len() >= 3
        && bytes[0] == b'-'
        && bytes[2] != b'-'
        && let Some((key, value)) = argument.split_once('=')
    {
        if !matches!(key, "--build-id" | "--sort-common") {
            arguments.extend([key.to_owned(), value.to_owned()]);
        }
        return;
    }
    if !IN_PLACE.contains(&argument) {
        arguments.push(argument.to_owned());
    }
}

/// Whether `argument`, the linker argument after `arguments`, asks for the
/// linker's version: `--version` or `-v` where zig reads an argument of its
/// own, and not as the value of the one before (`-rpath -v`), which zig's
/// loop over the linker arguments takes without looking at it.
pub(super) fn is_version_request(arguments: &[String], argument: &str) -> bool {
    if !matches!(argument, "--version" | "-v") {
        return false;
    }
    let mut arguments = arguments.iter().map(String::as_str);
    let mut awaits_value = false;
    while let Some(argument) = arguments.next() {
        awaits_value = takes_value(argument) && arguments.next().is_none();
    }
    !awaits_value
}

/// Checks the linker arguments as zig reads them after the command line, in
/// order: returns zig's message about the first it refuses. `--version`
/// stops zig there.
pub(super) fn check(arguments: &[String]) -> Result<(), String> {
    let mut arguments = arguments.iter().map(String::as_str);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("expected parameter after {argument}"))
        };
        if argument == "--version" {
            return Ok(());
        }
        if TAKES_VALUE.contains(&argument) {
            _ = value()?;
        } else if let Some(rest) = argument.strip_prefix("-z") {
            let keyword = if rest.is_empty() { value()? } else { rest };
            if !Z_KEYWORDS.contains(&keyword)
                && !Z_PREFIXES.iter().any(|prefix| keyword.starts_with(prefix))
            {
                return Err(format!("unsupported linker extension flag: -z {keyword}"));
            }
        } else if !FLAGS.contains(&argument)
            && !PREFIXES.iter().any(|prefix| argument.starts_with(prefix))
        {
            return Err(format!("unsupported linker arg: {argument}"));
        }
    }
    Ok(())
}

/// Whether zig takes the linker argument after `argument` as its value.
fn takes_value(argument: &str) -> bool {
    argument == "-z" || TAKES_VALUE.contains(&argument)
}

/// The linker arguments zig reads in place among the inputs.
const IN_PLACE: [&str; 15] = [
    "--as-needed",
    "--no-as-needed",
    "--whole-archive",
    "-whole-archive",
    "--no-whole-archive",
    "-no-whole-archive",
    "-Bdynamic",
    "-dy",
    "-call_shared",
    "-Bstatic",
    "-dn",
    "-non_shared",
    "-static",
    "-search_paths_first",
    "-search_dylibs_first",
];

/// The linker arguments zig knows that take the next one as their value.
const TAKES_VALUE: [&str; 55] = [
    "-soname",
    "--soname",
    "-rpath",
    "--rpath",
    "-R",
    "-rpath-link",
    "--rpath-link",
    "--subsystem",
    "-I",
    "--dynamic-linker",
    "-dynamic-linker",
    "-version-script",
    "--version-script",
    "-O",
    "-pagezero_size",
    "-headerpad",
    "-m",
    "--sort-section",
    "--initial-memory",
    "--max-memory",
    "--global-base",
    "--export",
    "-exported_symbols_list",
    "--compress-debug-sections",
    "--major-image-version",
    "--minor-image-version",
    "-e",
    "--entry",
    "-u",
    "--stack",
    "-stack_size",
    "--image-base",
    "-T",
    "--script",
    "--major-os-version",
    "--minor-os-version",
    "--major-subsystem-version",
    "--minor-subsystem-version",
    "-framework",
    "-weak_framework",
    "-needed_framework",
    "-needed_library",
    "-weak_library",
    "-compatibility_version",
    "-current_version",
    "--out-implib",
    "-implib",
    "--dependency-file",
    "-undefined",
    "-install_name",
    "-force_load",
    "-hash-style",
    "--hash-style",
    "-wrap",
    "--wrap",
];

/// The linker arguments zig knows that take no value.
const FLAGS: [&str; 64] = [
    "--build-id",
    "-no-pie",
    "--sort-common",
    "--no-dynamic-linker",
    "-no-dynamic-linker",
    "-E",
    "--export-dynamic",
    "-export-dynamic",
    "--undefined-version",
    "--no-undefined-version",
    "--enable-new-dtags",
    "--disable-new-dtags",
    "-headerpad_max_install_names",
    "-dead_strip",
    "-dead_strip_dylibs",
    "--no-undefined",
    "--gc-sections",
    "--no-gc-sections",
    "--print-gc-sections",
    "--print-icf-sections",
    "--print-map",
    "-n",
    "--nmagic",
    "--fatal-warnings",
    "--no-fatal-warnings",
    "--allow-shlib-undefined",
    "-allow-shlib-undefined",
    "--no-allow-shlib-undefined",
    "-no-allow-shlib-undefined",
    "-Bsymbolic",
    "--import-memory",
    "--export-memory",
    "--import-symbols",
    "--import-table",
    "--export-table",
    "--growable-table",
    "--no-entry",
    "--shared-memory",
    "-w",
    "-x",
    "--discard-all",
    "--enable-auto-image-base",
    "--disable-auto-image-base",
    "--eh-frame-hdr",
    "--no-eh-frame-hdr",
    "--tsaware",
    "--nxcompat",
    "--dynamicbase",
    "--no-dynamicbase",
    "--high-entropy-va",
    "--export-all-symbols",
    "--color-diagnostics",
    "--no-color-diagnostics",
    "-s",
    "--strip-all",
    "-S",
    "--strip-debug",
    "--start-group",
    "--end-group",
    "-Brepro",
    "/Brepro",
    "-V",
    "-v",
    "--version",
];

/// The prefixes of the linker arguments zig knows with their value joined:
/// `-O` also takes any letters (`-O1`, `-ObjC`).
const PREFIXES: [&str; 7] = [
    "-O",
    "-weak-l",
    "--wrap=",
    "/subsystem:",
    "/implib:",
    "/pdb:",
    "/version:",
];

/// The keywords zig knows after `-z`.
const Z_KEYWORDS: [&str; 11] = [
    "nodelete",
    "notext",
    "defs",
    "undefs",
    "origin",
    "nocopyreloc",
    "noexecstack",
    "now",
    "lazy",
    "relro",
    "norelro",
];

/// The `-z` keywords zig knows with a number joined.
const Z_PREFIXES: [&str; 3] = ["stack-size=", "common-page-size=", "max-page-size="];

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(words: &[&str]) -> Result<(), String> {
        let mut arguments = Vec::new();
        for word in words {
            collect(word, &mut arguments);
        }
        check(&arguments)
    }

    /// `--version` and `-v` ask for the version only where zig reads an
    /// argument of its own (zig 0.17.1: `-Xlinker -rpath -Xlinker -v`
    /// records `RUNPATH [-v]`).
    #[test]
    fn version_requests_are_arguments_not_values() {
        let arguments = |words: &[&str]| -> Vec<String> {
            let mut arguments = Vec::new();
            for word in words {
                collect(word, &mut arguments);
            }
            arguments
        };
        let cases: [(&[&str], &str, bool); 8] = [
            (&[], "-v", true),
            (&[], "--version", true),
            (&[], "-V", false),
            (&["-rpath"], "-v", false),
            (&["-rpath"], "--version", false),
            (&["-rpath", "/x"], "-v", true),
            (&["-z"], "-v", false),
            (&["--rpath=/x", "--as-needed"], "--version", true),
        ];
        for (before, argument, expected) in cases {
            assert_eq!(
                is_version_request(&arguments(before), argument),
                expected,
                "{before:?} {argument}"
            );
        }
    }

    /// Each case and what zig 0.17.1 says about it (`zig cc -c a.c` with
    /// each word given by `-Xlinker`).
    #[test]
    fn linker_arguments_are_checked_as_zig_checks_them() {
        let refused = |message: &str| Err(message.to_owned());
        let cases: [(&[&str], Result<(), String>); 16] = [
            (&["--gc-sections"], Ok(())),
            (&["-z", "now"], Ok(())),
            (&["-znow"], Ok(())),
            (&["-soname", "x"], Ok(())),
            (&["--wrap=foo"], Ok(())),
            (&["--as-needed", "-Bstatic"], Ok(())),
            (&["--version", "--bogus"], Ok(())),
            (&["-O2", "-ObjC"], Ok(())),
            (&["missing.o"], refused("unsupported linker arg: missing.o")),
            (&[""], refused("unsupported linker arg: ")),
            (&["-lm"], refused("unsupported linker arg: -lm")),
            (&["-soname"], refused("expected parameter after -soname")),
            (
                &["-z", "bogus"],
                refused("unsupported linker extension flag: -z bogus"),
            ),
            (
                &["-zstack-size=10"],
                refused("unsupported linker extension flag: -z stack-size"),
            ),
            (
                &["--color-diagnostics=always"],
                refused("unsupported linker arg: always"),
            ),
            (
                &["-rpath", "/x", "--bogus"],
                refused("unsupported linker arg: --bogus"),
            ),
        ];
        for (words, expected) in cases {
            assert_eq!(checked(words), expected, "{words:?}");
        }
    }
}
