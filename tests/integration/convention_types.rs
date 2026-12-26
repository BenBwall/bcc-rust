//! Calling conventions in function types, against Clang 23 and GCC 14:
//! every case of `tests/fixtures/semantic/convention-types.list`, which
//! `scripts/convention_types.py` measures (each convention, in each
//! spelling, in each place a function type is compared, written or
//! printed), compiled with bcc under the identity and target it was measured
//! with (and `-fms-extensions` for Clang's cases of the Microsoft keywords),
//! all of one identity and target in one `-fsyntax-only` run.
//!
//! Every verdict must be the reference compiler's. Every case's diagnostics
//! must be too, except the cases listed in
//! `tests/fixtures/semantic/convention-types.gaps`: each differs only in
//! wording bcc does not model in general, whatever the convention
//! (`negative-array` is Clang's "'same' declared as an array with a
//! negative size", which the fixture's `typedef char same[...]` probes
//! give), named by the category its differing lines fall into. The list is
//! exact, so a case that comes to match must leave it; `BLESS=1` rewrites
//! it.
//! C99: §6.2.7 paragraph 1, p. 46; PDF p. 58, and §6.7.5.3 paragraph 15,
//! p. 118; PDF p. 130 (compatible function types).

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and fixture text."
)]
mod tests {
    use std::{
        collections::BTreeMap,
        fmt::Write as _,
        path::PathBuf,
        process::Command,
    };

    /// One measured case: a unit compiled under an identity on a target.
    struct Case {
        identity: String,
        target:   String,
        unit:     String,
        rejected: bool,
        expected: Vec<String>,
    }

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic")
            .join(name)
    }

    /// The fixture's cases, GCC's for musl as well as Linux, and the units'
    /// lines by name.
    fn cases() -> (Vec<Case>, BTreeMap<String, String>) {
        let text = std::fs::read_to_string(fixture("convention-types.list")).unwrap();
        let mut units: BTreeMap<String, String> = BTreeMap::new();
        let mut cases: Vec<(Vec<String>, Case)> = Vec::new();
        let mut current_unit = None;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("unit ") {
                current_unit = Some(name.to_owned());
                drop(units.insert(name.to_owned(), String::new()));
            } else if let Some(source) = line.strip_prefix("> ") {
                let unit = units.get_mut(current_unit.as_ref().unwrap()).unwrap();
                unit.push_str(source);
                unit.push('\n');
            } else if let Some(case) = line.strip_prefix("case ") {
                current_unit = None;
                let fields: Vec<&str> = case.split(' ').collect();
                let [identity, targets, convention, spelling, context, status] = fields[..] else {
                    panic!("malformed case: {line}");
                };
                let mut targets: Vec<String> = targets.split(',').map(str::to_owned).collect();
                if identity == "gcc" {
                    targets = vec!["linux".to_owned(), "musl".to_owned()];
                }
                cases.push((
                    targets,
                    Case {
                        identity: identity.to_owned(),
                        target:   String::new(),
                        unit:     format!("{convention} {spelling} {context}"),
                        rejected: status != "0",
                        expected: Vec::new(),
                    },
                ));
            } else if let Some(diagnostic) = line.strip_prefix("| ") {
                cases
                    .last_mut()
                    .unwrap()
                    .1
                    .expected
                    .push(diagnostic.to_owned());
            }
        }
        let mut flat = Vec::new();
        for (targets, case) in cases {
            for target in targets {
                flat.push(Case {
                    identity: case.identity.clone(),
                    target,
                    unit: case.unit.clone(),
                    rejected: case.rejected,
                    expected: case.expected.clone(),
                });
            }
        }
        (flat, units)
    }

    fn triple(target: &str) -> &'static str {
        match target {
            | "linux" => "x86_64-unknown-linux-gnu",
            | "musl" => "x86_64-unknown-linux-musl",
            | "mingw" => "x86_64-w64-windows-gnu",
            | "msvc" => "x86_64-pc-windows-msvc",
            | "wasm32" => "wasm32-unknown-unknown",
            | "wasi" => "wasm32-wasip1",
            | _ => panic!("unknown target {target}"),
        }
    }

    /// Whether `case` runs with `-fms-extensions`: Clang's cases of the
    /// Microsoft keywords, which bcc reads with Microsoft's extensions only
    /// (Clang in every mode), were measured with it.
    fn microsoft(case: &Case) -> bool {
        case.identity == "clang" && case.unit.contains(" keyword ")
    }

    /// bcc's diagnostics for `cases`, all of one identity, target and
    /// `-fms-extensions`, each without its file name, as the fixture records
    /// them.
    fn diagnostics(cases: &[&Case], units: &BTreeMap<String, String>) -> Vec<Vec<String>> {
        let first = cases[0];
        let directory = tempfile_directory(&format!(
            "{}-{}-{}",
            first.identity,
            first.target,
            microsoft(first)
        ));
        let mut names = Vec::new();
        for (index, case) in cases.iter().enumerate() {
            let name = format!("c{index}.c");
            std::fs::write(directory.join(&name), &units[&case.unit]).unwrap();
            names.push(name);
        }
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                &format!("--target={}", triple(&first.target)),
                &format!("--compiler-identity={}", first.identity),
                &format!("--diagnostic-format={}", first.identity),
                "-std=gnu17",
                "-fsyntax-only",
                "-fno-caret-diagnostics",
            ])
            .args(microsoft(first).then_some("-fms-extensions"))
            .args(&names)
            .current_dir(&directory)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        std::fs::remove_dir_all(&directory).unwrap();
        let mut found = vec![Vec::new(); cases.len()];
        for line in String::from_utf8_lossy(&output.stderr).lines() {
            let (file, rest) = line
                .split_once(':')
                .unwrap_or_else(|| panic!("unplaced: {line}"));
            let index: usize = file
                .strip_prefix('c')
                .and_then(|file| file.strip_suffix(".c"))
                .and_then(|index| index.parse().ok())
                .unwrap_or_else(|| panic!("unplaced: {line}"));
            found[index].push(format!(":{rest}"));
        }
        found
    }

    fn tempfile_directory(label: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "bcc-convention-types-{label}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// The general wording a differing line belongs to, if any.
    fn category(line: &str) -> Option<&'static str> {
        const CATEGORIES: &[(&str, &[&str])] = &[
            (
                "negative-array",
                &[
                    "declared as an array with a negative size",
                    "' is negative",
                    "array bound requires integer type",
                ],
            ),
            (
                "generic-duplicate",
                &[
                    "in generic association compatible with",
                    "specifies two compatible types",
                    "compatible type is here",
                    "specified here",
                    "generic selection requires unique",
                ],
            ),
            (
                "called-object",
                &["called object", "call requires a function pointer"],
            ),
            (
                "gcc-note",
                &[
                    "note: expected '",
                    "' but argument is of type '",
                    "(near initialization for",
                ],
            ),
            // GCC places it at the `:`, with a note on each arm's type.
            (
                "gcc-conditional",
                &[
                    "pointer type mismatch in conditional expression",
                    "note: first expression has type '",
                    "note: second expression has type '",
                ],
            ),
        ];
        CATEGORIES
            .iter()
            .find(|(_, words)| words.iter().any(|word| line.contains(word)))
            .map(|(name, _)| *name)
    }

    /// Why `found` differs from `expected` in general wording, or `None` if
    /// some difference is no such wording. Clang's typedef names (`'cfn *'
    /// (aka '...')`) and its suggestion for a misspelled attribute are
    /// taken out of `expected` first, as bcc prints neither.
    fn gap(expected: &[String], found: &[String]) -> Option<String> {
        let mut names = std::collections::BTreeSet::new();
        let expected: Vec<String> = expected
            .iter()
            .map(|line| {
                let plain = without_aka(line);
                let plain = match plain.split_once("; did you mean '") {
                    | Some((before, after)) => {
                        _ = names.insert("typo");
                        format!("{before}{}", &after[after.find("'?").unwrap() + 2..])
                    },
                    | None => plain,
                };
                if plain != *line && line.contains("(aka '") {
                    _ = names.insert("typedef-name");
                }
                plain
            })
            .collect();
        if expected == found {
            return Some(names.into_iter().collect::<Vec<_>>().join("+"));
        }
        let mut sorted_expected = expected.clone();
        let mut sorted_found = found.to_vec();
        sorted_expected.sort();
        sorted_found.sort();
        if sorted_expected == sorted_found {
            _ = names.insert("order");
            return Some(names.into_iter().collect::<Vec<_>>().join("+"));
        }
        for line in expected.iter().filter(|line| !found.contains(line)) {
            _ = names.insert(category(line).or_else(|| typedef_name(line, found))?);
        }
        for line in found.iter().filter(|line| !expected.contains(line)) {
            _ = names.insert(category(line).or_else(|| typedef_name(line, &expected))?);
        }
        Some(names.into_iter().collect::<Vec<_>>().join("+"))
    }

    /// `line` without Clang's `(aka '...')` explanations of typedef names.
    fn without_aka(line: &str) -> String {
        let mut plain = String::new();
        let mut rest = line;
        while let Some(start) = rest.find(" (aka '") {
            plain.push_str(&rest[..start]);
            let after = &rest[start + 7..];
            rest = &after[after.find("')").unwrap() + 2..];
        }
        plain.push_str(rest);
        plain
    }

    /// `typedef-name` when `line` and a line of `others` differ only in
    /// the quoted types, where Clang names a typedef and bcc prints the
    /// type it stands for.
    fn typedef_name(line: &str, others: &[String]) -> Option<&'static str> {
        let shape = |line: &str| -> String {
            line.split('\'')
                .enumerate()
                .filter(|(index, _)| index % 2 == 0)
                .map(|(_, part)| part)
                .collect::<Vec<_>>()
                .join("'")
        };
        others
            .iter()
            .any(|other| shape(other) == shape(line))
            .then_some("typedef-name")
    }

    #[test]
    fn conventions_give_each_compilers_verdicts_and_diagnostics() {
        let (cases, units) = cases();
        let mut groups: BTreeMap<(String, String, bool), Vec<&Case>> = BTreeMap::new();
        for case in &cases {
            groups
                .entry((case.identity.clone(), case.target.clone(), microsoft(case)))
                .or_default()
                .push(case);
        }
        let results: Vec<(Vec<&Case>, Vec<Vec<String>>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = groups
                .values()
                .map(|group| scope.spawn(|| (group.clone(), diagnostics(group, &units))))
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect()
        });
        let mut verdicts = Vec::new();
        let mut unexplained = Vec::new();
        let mut gaps = String::new();
        for (group, found) in results {
            for (case, found) in group.iter().zip(found) {
                let key = format!("{} {} {}", case.identity, case.target, case.unit);
                let rejected = found.iter().any(|line| line.contains(": error: "));
                if rejected != case.rejected {
                    verdicts.push(format!(
                        "{key}: reference {}, bcc {}\n  bcc: {found:?}",
                        if case.rejected { "rejects" } else { "accepts" },
                        if rejected { "rejects" } else { "accepts" },
                    ));
                } else if found != case.expected {
                    // GCC knows no Microsoft keyword on Linux: it reads
                    // `__stdcall` as a name, and its syntax errors and
                    // recovery are its own.
                    let keyword = case.identity == "gcc" && case.unit.contains(" keyword ");
                    let gap = if keyword {
                        Some("gcc-syntax".to_owned())
                    } else {
                        gap(&case.expected, &found)
                    };
                    match gap {
                        | Some(category) => writeln!(gaps, "{key} {category}").unwrap(),
                        | None => unexplained.push(format!(
                            "{key}\n  reference: {:?}\n  bcc:       {found:?}",
                            case.expected
                        )),
                    }
                }
            }
        }
        assert!(
            verdicts.is_empty(),
            "{} verdicts differ:\n{}",
            verdicts.len(),
            verdicts.join("\n")
        );
        assert!(
            unexplained.is_empty(),
            "{} cases' diagnostics differ:\n{}",
            unexplained.len(),
            unexplained.join("\n")
        );
        let header = "# The cases whose diagnostics differ from the reference compiler's only in \
                      general\n# wording bcc does not model, with the categories \
                      (tests/integration/convention_types.rs).\n# BLESS=1 rewrites this list.\n";
        let actual = format!("{header}{gaps}");
        let path = fixture("convention-types.gaps");
        if std::env::var_os("BLESS").is_some_and(|value| value == "1") {
            std::fs::write(&path, &actual).unwrap();
            return;
        }
        let recorded = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            recorded == actual,
            "the cases with known wording gaps changed; BLESS=1 rewrites {}",
            path.display()
        );
    }
}
