//! Where a calling convention written at each place of a declaration lands,
//! against Clang 23 and GCC 14: every case of
//! `tests/fixtures/semantic/convention-landing.list`, which
//! `scripts/convention_landing.py` measures (each place a declaration takes
//! a convention, in each spelling, over each kind of specifier and shape of
//! declarator), compiled with bcc under the identity and target it was
//! measured with (and `-fms-extensions` for Clang's cases of the Microsoft
//! keywords), all of one identity and target in a few `-fsyntax-only` runs.
//!
//! Each case asserts that the declared entity's type is not each candidate:
//! its plain type, and that type with the convention on one of its function
//! types. The assertions that fail say where the convention landed; bcc's
//! must be the reference compiler's for every case, as must a refusal.
//! C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127 (the type a declarator
//! derives), extended by the conventions of Clang's Attributes Reference,
//! "Calling Conventions", and GCC's manual, "x86 Function Attributes".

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
        path::PathBuf,
        process::Command,
    };

    /// One measured case: whose verdict, on which target, and its unit's key.
    struct Case {
        identity: String,
        target:   String,
        key:      String,
        expected: String,
    }

    fn triple(target: &str) -> &'static str {
        match target {
            | "linux" => "x86_64-unknown-linux-gnu",
            | "msvc" => "x86_64-pc-windows-msvc",
            | _ => panic!("unknown target {target}"),
        }
    }

    /// The fixture's cases and each case's unit, by key.
    fn read() -> (Vec<Case>, BTreeMap<String, String>) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic/convention-landing.list");
        let text = std::fs::read_to_string(path).unwrap();
        let mut blocks: BTreeMap<String, String> = BTreeMap::new();
        let mut current = None;
        let mut units = BTreeMap::new();
        let mut cases = Vec::new();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            if let Some(rest) = line.strip_prefix("> ") {
                let block = blocks.get_mut(current.as_ref().unwrap()).unwrap();
                block.push_str(rest);
                block.push('\n');
            } else if let Some(name) = line.strip_prefix("prelude ") {
                current = Some(format!("prelude {name}"));
                drop(blocks.insert(format!("prelude {name}"), String::new()));
            } else if let Some(name) = line.strip_prefix("witnesses ") {
                current = Some(format!("witnesses {name}"));
                drop(blocks.insert(format!("witnesses {name}"), String::new()));
            } else if let Some(rest) = line.strip_prefix("declare ") {
                let (key, declaration) = rest.split_once(": ").unwrap();
                let fields: Vec<&str> = key.split(' ').collect();
                let [convention, _, specifier, shape, _] = fields[..] else {
                    panic!("malformed: {line}");
                };
                let unit = format!(
                    "{}{declaration}\n{}",
                    blocks[&format!("prelude {specifier}")],
                    blocks[&format!("witnesses {convention} {specifier} {shape}")]
                );
                drop(units.insert(key.to_owned(), unit));
            } else {
                let fields: Vec<&str> = line.split(' ').collect();
                let [
                    identity,
                    target,
                    convention,
                    spelling,
                    specifier,
                    shape,
                    slot,
                    landing,
                ] = fields[..]
                else {
                    panic!("malformed: {line}");
                };
                cases.push(Case {
                    identity: identity.to_owned(),
                    target:   target.to_owned(),
                    key:      [convention, spelling, specifier, shape, slot].join(" "),
                    expected: landing.to_owned(),
                });
            }
        }
        (cases, units)
    }

    /// Where the witnesses of `lines`, one case's diagnostics, say the
    /// convention landed, as `scripts/convention_landing.py` reads them.
    fn landing(lines: &[String]) -> String {
        if lines
            .iter()
            .any(|line| line.contains("error") && !line.contains("W:"))
        {
            return "refused".to_owned();
        }
        let mut matched: Vec<&str> = lines
            .iter()
            .filter_map(|line| line.split_once("W:"))
            .map(|(_, rest)| {
                let end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(rest.len());
                &rest[..end]
            })
            .collect();
        matched.sort_unstable();
        matched.dedup();
        if matched.is_empty() {
            "other".to_owned()
        } else {
            matched.join(",")
        }
    }

    /// bcc's diagnostics for `cases`, all of one identity, target and
    /// `-fms-extensions`, by case.
    fn diagnostics(cases: &[&Case], units: &BTreeMap<String, String>) -> Vec<Vec<String>> {
        let first = cases[0];
        let microsoft = first.key.contains(" keyword ");
        let directory = std::env::temp_dir().join(format!(
            "bcc-convention-landing-{}-{}-{microsoft}-{}",
            first.identity,
            first.target,
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let mut names = Vec::new();
        for (index, case) in cases.iter().enumerate() {
            let name = format!("c{index}.c");
            std::fs::write(directory.join(&name), &units[&case.key]).unwrap();
            names.push(name);
        }
        let mut stderr = String::new();
        // A few thousand files a run keep the command line within
        // Windows's 32,767 characters.
        for chunk in names.chunks(2000) {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    &format!("--target={}", triple(&first.target)),
                    &format!("--compiler-identity={}", first.identity),
                    &format!("--diagnostic-format={}", first.identity),
                    "-std=gnu23",
                    "-fsyntax-only",
                    "-fno-caret-diagnostics",
                ])
                .args(microsoft.then_some("-fms-extensions"))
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
            let Some(index) = line
                .split_once(':')
                .and_then(|(file, _)| file.strip_prefix('c'))
                .and_then(|file| file.strip_suffix(".c"))
                .and_then(|index| index.parse::<usize>().ok())
            else {
                assert!(!line.contains("panicked"), "bcc panicked: {line}");
                continue;
            };
            found[index].push(line.to_owned());
        }
        found
    }

    #[test]
    fn conventions_land_where_each_compiler_lands_them() {
        let (cases, units) = read();
        assert!(cases.len() > 9_000, "{} cases", cases.len());
        let mut groups: BTreeMap<(String, String, bool), Vec<&Case>> = BTreeMap::new();
        for case in &cases {
            groups
                .entry((
                    case.identity.clone(),
                    case.target.clone(),
                    case.key.contains(" keyword "),
                ))
                .or_default()
                .push(case);
        }
        let mut wrong = Vec::new();
        for group in groups.values() {
            for (case, lines) in group.iter().zip(diagnostics(group, &units)) {
                let found = landing(&lines);
                if found != case.expected {
                    wrong.push(format!(
                        "{} {} {}: the reference {}, bcc {found}",
                        case.identity, case.target, case.key, case.expected
                    ));
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} of {} cases land elsewhere:\n{}",
            wrong.len(),
            cases.len(),
            wrong[..wrong.len().min(40)].join("\n")
        );
    }
}
