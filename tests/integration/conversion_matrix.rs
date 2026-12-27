//! The implicit conversion warnings (`-Wconversion` and its family) over the
//! generated probe corpus in `tests/fixtures/conversion`: every pair of a
//! cross-section of the arithmetic types in each conversion context, each
//! operand shape into each type, constants in each context, bit-fields,
//! subscripts, shift counts, `case` values and string conditions, in GNU17
//! and C23 (`scripts/conversion_probes.py`, profile `small`), two random
//! files of each language mode and target from the first review's generator
//! (`scripts/conversion_random.py`), one of the second review's real-code
//! shapes for Windows and wasm32 (`scripts/conversion_shapes.py`) and one of
//! the third review's constants for x86-64 Linux and Windows
//! (`scripts/conversion_constants.py`), compared by line and group. Beside it,
//! `expected.clang` (Clang 23.1.5) and `expected.gcc` (GCC 14.2) record each
//! compiler's warnings of the family under each option set, by line,
//! column, group and text; `missed` marks one bcc does not give and `extra`
//! one only bcc gives. bcc's identities give exactly the unmarked lines and
//! the extra ones.
//! `conversion_probes.py record --check` keeps the corpus equal to the
//! generator's and the Clang record equal to the pinned Clang's.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and fixture text."
)]
mod tests {
    use std::{
        collections::{
            BTreeMap,
            BTreeSet,
        },
        path::PathBuf,
        process::Command,
    };

    /// The groups of the family, as the generator's `FAMILY` names them.
    const FAMILY: [&str; 32] = [
        "conversion",
        "sign-conversion",
        "shorten-64-to-32",
        "implicit-int-conversion",
        "implicit-int-conversion-on-negation",
        "implicit-float-conversion",
        "implicit-int-float-conversion",
        "implicit-const-int-float-conversion",
        "float-conversion",
        "float-overflow-conversion",
        "float-zero-conversion",
        "sign-compare",
        "bool-conversion",
        "constant-conversion",
        "bitfield-constant-conversion",
        "single-bit-bitfield-constant-conversion",
        "bitfield-enum-conversion",
        "enum-conversion",
        "enum-enum-conversion",
        "enum-float-conversion",
        "enum-compare",
        "enum-compare-conditional",
        "implicit-enum-enum-cast",
        "anon-enum-enum-conversion",
        "string-conversion",
        "null-conversion",
        "literal-conversion",
        "literal-range",
        "int-conversion",
        "arith-conversion",
        "overflow",
        "int-in-bool-context",
    ];

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/conversion")
            .join(name)
    }

    /// A record: for each option set, the lines bcc must give and the
    /// number it is recorded to miss.
    fn recorded(identity: &str) -> BTreeMap<String, (BTreeSet<String>, usize)> {
        let text = std::fs::read_to_string(fixture(&format!("expected.{identity}"))).unwrap();
        let mut sets: BTreeMap<String, (BTreeSet<String>, usize)> = BTreeMap::new();
        let mut options = None;
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            if let Some(set) = line
                .strip_prefix('[')
                .and_then(|line| line.strip_suffix(']'))
            {
                options = Some(set.to_owned());
                _ = sets.entry(set.to_owned()).or_default();
                continue;
            }
            let entry = sets.get_mut(options.as_deref().unwrap()).unwrap();
            if line.starts_with("missed ") {
                entry.1 += 1;
            } else {
                // A recorded `extra` is a warning only bcc gives, kept in
                // view.
                _ = entry.0.insert(line.trim_start_matches("extra ").to_owned());
            }
        }
        sets
    }

    /// bcc's warnings of the family on `source` under `identity` and
    /// `options`, as record lines.
    fn warned(identity: &str, options: &str, source: &str) -> BTreeSet<String> {
        let standard = if source.starts_with("c23") {
            "-std=c23"
        } else {
            "-std=gnu17"
        };
        let mode = if identity == "clang" {
            "--clang-mode"
        } else {
            "--gcc-mode"
        };
        // The random corpus names its target second (`c23-win-p00.c`) and
        // is compiled freestanding, so only the compilers' own headers are
        // read.
        let parts: Vec<_> = source.split('-').collect();
        let random = parts.len() > 2;
        let (target, extra): (&str, &[&str]) = match parts.get(1).filter(|_| random) {
            | Some(&"win") => ("x86_64-pc-windows-msvc", &["-ffreestanding"]),
            | Some(&"wasm") => ("wasm32-unknown-unknown", &["-ffreestanding"]),
            | Some(_) => ("x86_64-unknown-linux-gnu", &["-ffreestanding"]),
            | None => ("x86_64-unknown-linux-gnu", &[]),
        };
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .arg(mode)
            .arg(format!("--target={target}"))
            .args(extra)
            .arg(standard)
            .arg("-fsyntax-only")
            // As the record was made: without an error limit for Clang's.
            .args((identity == "clang").then_some("-ferror-limit=0"))
            .args(options.split_whitespace())
            .arg(source)
            .current_dir(fixture(""))
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        // A random file is compared by line and group, without the lines
        // that have an error (`conversion_probes.py`'s `conversion_warnings`).
        let errors: BTreeSet<&str> = stderr
            .lines()
            .filter_map(|line| line.split_once(": error: "))
            .filter_map(|(place, _)| place.rsplit_once(':').map(|(line, _)| line))
            .collect();
        stderr
            .lines()
            .filter_map(|line| {
                let (place, rest) = line.split_once(": warning: ")?;
                let (text, group) = rest.rsplit_once(" [-W")?;
                let group = group.strip_suffix(']')?;
                if !FAMILY.contains(&group) {
                    return None;
                }
                if !random {
                    return Some(format!("{place}: [-W{group}] {text}"));
                }
                let (line, _) = place.rsplit_once(':')?;
                (!errors.contains(line)).then(|| format!("{line}:0: [-W{group}]"))
            })
            .collect()
    }

    fn check(identity: &str) {
        let sources: Vec<String> = std::fs::read_dir(fixture(""))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "c"))
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            // GCC's record covers the crossed corpus alone.
            .filter(|name| identity == "clang" || name.split('-').count() == 2)
            .collect();
        // The crossed corpus's eight, and for Clang's two random files of
        // each language mode and target, a file of the real-code shapes of
        // each language mode for Windows and wasm32, and one of the
        // constants for x86-64 Linux and Windows.
        assert_eq!(
            sources.len(),
            if identity == "clang" { 28 } else { 8 },
            "the corpus's files"
        );
        for (options, (mut wanted, missed)) in recorded(identity) {
            // A random file's line the reference refuses is recorded as an
            // error, and bcc's warnings there are not compared.
            let failed: BTreeSet<String> = wanted
                .iter()
                .filter_map(|line| line.strip_suffix(":0: error"))
                .map(str::to_owned)
                .collect();
            wanted.retain(|line| !line.ends_with(":0: error"));
            let mut given = BTreeSet::new();
            for source in &sources {
                given.extend(
                    warned(identity, &options, source)
                        .into_iter()
                        .filter(|line| {
                            line.split_once(":0: ")
                                .is_none_or(|(place, _)| !failed.contains(place))
                        }),
                );
            }
            let extra: Vec<_> = given.difference(&wanted).take(10).collect();
            let absent: Vec<_> = wanted.difference(&given).take(10).collect();
            assert!(
                extra.is_empty() && absent.is_empty(),
                "{identity} [{options}]: bcc's warnings beyond the record {extra:#?}, the \
                 record's bcc does not give {absent:#?} ({missed} recorded as missed)"
            );
        }
    }

    #[test]
    fn clang_identity_conversion_warnings_match_the_record() {
        check("clang");
    }

    #[test]
    fn gcc_identity_conversion_warnings_match_the_record() {
        check("gcc");
    }
}
