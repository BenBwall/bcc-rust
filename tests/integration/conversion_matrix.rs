//! The implicit conversion warnings (`-Wconversion` and its family) over the
//! generated probe corpus in `tests/fixtures/conversion`: every pair of a
//! cross-section of the arithmetic types in each conversion context, each
//! operand shape into each type, constants in each context, bit-fields,
//! subscripts, shift counts, `case` values and string conditions, in GNU17
//! and C23 (`scripts/conversion_probes.py`, profile `small`). Beside it,
//! `expected.clang` (Clang 23.1.5) and `expected.gcc` (GCC 14.2) record each
//! compiler's warnings of the family under each option set, by line,
//! column, group and text; `missed` marks one bcc does not give. bcc's
//! identities give exactly the others: none the reference does not.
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

    /// The words that name a group of the family, as the generator's
    /// `CONVERSION_GROUPS` filters them.
    const FAMILY: [&str; 9] = [
        "conversion",
        "sign-compare",
        "shorten",
        "overflow",
        "int-in-bool",
        "enum",
        "literal-range",
        "bitfield",
        "bool",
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
                _ = entry.0.insert(line.to_owned());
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
        let mode: &[&str] = if identity == "clang" {
            &["--clang-mode", "--target=x86_64-unknown-linux-gnu"]
        } else {
            &["--gcc-mode", "--target=x86_64-unknown-linux-gnu"]
        };
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(mode)
            .arg(standard)
            .arg("-fsyntax-only")
            .args(options.split_whitespace())
            .arg(source)
            .current_dir(fixture(""))
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .filter_map(|line| {
                let (place, rest) = line.split_once(": warning: ")?;
                let (text, group) = rest.rsplit_once(" [-W")?;
                let group = group.strip_suffix(']')?;
                FAMILY
                    .iter()
                    .any(|word| group.contains(word))
                    .then(|| format!("{place}: [-W{group}] {text}"))
            })
            .collect()
    }

    fn check(identity: &str) {
        let sources: Vec<String> = std::fs::read_dir(fixture(""))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "c"))
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        assert_eq!(sources.len(), 8, "the corpus's files");
        for (options, (wanted, missed)) in recorded(identity) {
            let mut given = BTreeSet::new();
            for source in &sources {
                given.extend(warned(identity, &options, source));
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
