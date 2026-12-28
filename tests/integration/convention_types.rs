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
        // A few thousand files a run keep the command line within
        // Windows's 32,767 characters.
        let mut stderr = String::new();
        for chunk in names.chunks(2000) {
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
                .args(chunk)
                .current_dir(&directory)
                .env("NO_COLOR", "1")
                .output()
                .unwrap();
            stderr.push_str(&String::from_utf8_lossy(&output.stderr));
        }
        std::fs::remove_dir_all(&directory).unwrap();
        let mut found = vec![Vec::new(); cases.len()];
        for line in stderr.lines() {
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
    /// some difference is no such wording. Each excuse is exact:
    /// - `typedef-name`: Clang's `'cfn *' (aka 'T')`, where bcc prints `'T'`,
    ///   and a simple typedef's name Clang keeps in a type it attributes (`'FP
    ///   __attribute__((vectorcall))'`);
    /// - `old-style-parameters`: GCC's parameter types of an identifier-list
    ///   definition in "conflicting types for 'f'; have 'int(int)'", where bcc
    ///   prints `int()`;
    /// - `typo`: Clang's "; did you mean 'x'?" after an unknown attribute;
    /// - `sugar`: Clang's one space after a `preserve_*` prefix where the
    ///   attribute was written on the pointer, and its canonical forms in an
    ///   `aka` (the suffix for `preserve_*`, `intel_ocl_bicc` for
    ///   `inteloclbicc`, no space before `swiftasynccall`): bcc keeps no such
    ///   sugar;
    /// - `gcc-sorry`: GCC's "sorry, unimplemented:" at the declaration's start
    ///   after its function header (bcc's error is at the name): the messages
    ///   must agree;
    /// - `gcc-ignored-attribute`: GCC prints a `[[gnu::]]` attribute it ignores
    ///   in a type (`[[gnu::regparm(2)]]`, `[[gnu::sysv_abi]]`);
    /// - `per-declarator`: each compiler repeats a warning about an attribute
    ///   among the specifiers for every declarator, bcc gives it once: the
    ///   reference's lines are bcc's, some repeated;
    /// - `order`: the same lines in another order;
    /// - otherwise each differing line must fall into one of [`category`]'s.
    fn gap(expected: &[String], found: &[String], typedefs: &[(String, String)]) -> Option<String> {
        let mut names = std::collections::BTreeSet::new();
        // GCC's "sorry", at the declaration's start and after the function's
        // header, is bcc's error at the name: the messages must agree, and
        // the headers and the sorries are compared no further.
        let sorry = |line: &String| {
            line.contains("sorry, unimplemented:") || line.starts_with(": In function '")
        };
        let message = |line: &String| {
            line.split_once("sorry, unimplemented:")
                .map(|(_, message)| message.to_owned())
        };
        let (expected, found) = if expected
            .iter()
            .any(|line| line.contains(": sorry, unimplemented:"))
        {
            let theirs: Vec<_> = expected.iter().filter_map(message).collect();
            let ours: Vec<_> = found.iter().filter_map(message).collect();
            if theirs != ours {
                return None;
            }
            _ = names.insert("gcc-sorry");
            (
                expected
                    .iter()
                    .filter(|line| !sorry(line))
                    .cloned()
                    .collect::<Vec<_>>(),
                found
                    .iter()
                    .filter(|line| !sorry(line))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        } else {
            (expected.to_vec(), found.to_vec())
        };
        let mut plain_expected = Vec::new();
        for line in &expected {
            // GCC names an identifier-list definition's parameters' types in
            // "conflicting types", where bcc prints `int()`.
            let line = &if line.contains(": error: conflicting types for '")
                && let Some(start) = line.find("; have 'int(")
                && found.iter().any(|line| line.contains("; have 'int()"))
            {
                let end = start + line[start..].find(')').unwrap();
                _ = names.insert("old-style-parameters");
                format!("{}; have 'int(){}", &line[..start], &line[end + 1..])
            } else {
                line.clone()
            };
            if found.contains(line) {
                plain_expected.push(line.clone());
                continue;
            }
            // GCC prints a `[[gnu::]]` attribute it ignores in a type it
            // otherwise leaves alone (an unknown one as a space).
            let line = &if let Some(start) = line.find(" [[gnu::") {
                let end = start + line[start..].find("]]").unwrap() + 2;
                _ = names.insert("gcc-ignored-attribute");
                format!("{}{}", &line[..start], &line[end..])
            } else if line.contains("; have '") && line.contains(") '") {
                _ = names.insert("gcc-ignored-attribute");
                line.replacen(") '", ")'", 1)
            } else {
                line.clone()
            };
            let mut plain = with_aka_types(line);
            // Clang keeps a typedef's name in a type it attributes
            // (`'FP __attribute__((vectorcall))'`), where bcc prints the type.
            for (name, ty) in typedefs {
                plain = plain
                    .replace(&format!("'{name} "), &format!("'{ty} "))
                    .replace(&format!(" {name}'"), &format!(" {ty}'"));
            }
            if plain != *line {
                _ = names.insert("typedef-name");
            }
            plain_expected.push(match plain.split_once("; did you mean '") {
                | Some((before, after)) => {
                    _ = names.insert("typo");
                    format!("{before}{}", &after[after.find("'?").unwrap() + 2..])
                },
                | None => plain,
            });
        }
        let expected = plain_expected;
        let found: Vec<String> = found
            .iter()
            .map(|line| {
                if expected.contains(line) {
                    return line.clone();
                }
                // Clang's `preserve_*` sugar: one space after the prefix
                // where the attribute was written after the `*`, and the
                // canonical suffix form inside an `aka`.
                // Its canonical form, in an `aka`, spells `intel_ocl_bicc` so
                // and writes `swiftasynccall` with no space before it.
                let canonical = line.replace("inteloclbicc", "intel_ocl_bicc").replace(
                    " __attribute__((swiftasynccall))",
                    "__attribute__((swiftasynccall))",
                );
                for candidate in [
                    line.replace("))  ", ")) "),
                    with_prefix_as_suffix(line),
                    canonical,
                ] {
                    if expected.contains(&candidate) {
                        _ = names.insert("sugar");
                        return candidate;
                    }
                }
                line.clone()
            })
            .collect();
        if expected == found {
            return Some(names.into_iter().collect::<Vec<_>>().join("+"));
        }
        let mut sorted_expected = expected.clone();
        let mut sorted_found = found.clone();
        sorted_expected.sort();
        sorted_found.sort();
        if sorted_expected == sorted_found {
            _ = names.insert("order");
            return Some(names.into_iter().collect::<Vec<_>>().join("+"));
        }
        // What one side has more of than the other.
        let surplus = |of: &[String], over: &[String]| -> Vec<String> {
            let mut rest = over.to_vec();
            let mut more = Vec::new();
            for line in of {
                match rest.iter().position(|other| other == line) {
                    | Some(index) => drop(rest.remove(index)),
                    | None => more.push(line.clone()),
                }
            }
            more
        };
        for line in surplus(&expected, &found) {
            let name = if found.contains(&line) {
                Some("per-declarator")
            } else {
                category(&line)
            };
            _ = names.insert(name?);
        }
        for line in surplus(&found, &expected) {
            _ = names.insert(category(&line)?);
        }
        Some(names.into_iter().collect::<Vec<_>>().join("+"))
    }

    /// `line` with each quoted type that opens with a `preserve_*` prefix
    /// written as Clang writes the canonical type, with the attribute after
    /// it: `'__attribute__((preserve_most))  int (*)(int)'` becomes
    /// `'int (*)(int) __attribute__((preserve_most))'`.
    fn with_prefix_as_suffix(line: &str) -> String {
        let mut out = String::new();
        let mut rest = line;
        while let Some(start) = rest.find("'__attribute__((preserve_") {
            out.push_str(&rest[..=start]);
            let after = &rest[start + 1..];
            let close = after.find("))").unwrap() + 2;
            let attribute = &after[..close];
            let body = after[close..].trim_start();
            let end = body.find('\'').unwrap();
            out.push_str(&body[..end]);
            out.push(' ');
            out.push_str(attribute);
            out.push('\'');
            rest = &body[end + 1..];
        }
        out.push_str(rest);
        out
    }

    /// The typedefs of `unit` that name a type simply, by name, each with the
    /// type as bcc prints it: `typedef int F(int);`, `typedef int
    /// (*FP)(int);` and `typedef int I;`.
    fn typedefs(unit: &str) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for line in unit.lines() {
            let Some(rest) = line.strip_prefix("typedef int ") else {
                continue;
            };
            let rest = rest.trim_end_matches(';');
            if let Some(name) = rest.strip_suffix("(int)") {
                if let Some(name) = name
                    .strip_prefix("(*")
                    .and_then(|name| name.strip_suffix(')'))
                {
                    found.push((name.to_owned(), "int (*)(int)".to_owned()));
                } else if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    found.push((name.to_owned(), "int (int)".to_owned()));
                }
            } else if rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                found.push((rest.to_owned(), "int".to_owned()));
            }
        }
        found
    }

    /// `line` with each of Clang's typedef names that it explains
    /// (`'cfn *' (aka 'int (*)(int)')`) replaced by the type it stands for,
    /// as bcc prints it.
    fn with_aka_types(line: &str) -> String {
        let mut plain = String::new();
        let mut rest = line;
        while let Some(start) = rest.find("' (aka '") {
            let name_start = rest[..start].rfind('\'').unwrap();
            plain.push_str(&rest[..name_start]);
            let after = &rest[start + 8..];
            let end = after.find("')").unwrap();
            plain.push('\'');
            plain.push_str(&after[..end]);
            plain.push('\'');
            rest = &after[end + 2..];
        }
        plain.push_str(rest);
        plain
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
                    // `__stdcall` as a name and gives its own syntax error,
                    // which bcc's must match in verdict.
                    let keyword = case.identity == "gcc"
                        && case.unit.contains(" keyword ")
                        && case
                            .expected
                            .iter()
                            .any(|line| line.contains(": error: expected "))
                        && found.iter().any(|line| line.contains(": error: expected "));
                    let gap = if keyword {
                        Some("gcc-syntax".to_owned())
                    } else {
                        gap(&case.expected, &found, &typedefs(&units[&case.unit]))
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
