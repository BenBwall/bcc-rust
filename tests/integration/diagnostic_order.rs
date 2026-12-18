//! bcc runs its phases one after the other, but reports their diagnostics in
//! the order Clang and GCC do, which read a unit once with all phases
//! together: by the place in the unit, as read, where each arose
//! (`docs/design/diagnostic-order.md`). The error limit and a fatal error
//! stop that merged output, so they keep the diagnostics the imitated
//! compiler keeps.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own command inputs, temporary files and captured output."
)]

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        fmt::Write as _,
        fs,
        path::{
            Path,
            PathBuf,
        },
        process::Command,
    };

    fn directory(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "bcc-diagnostic-order-{name}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// bcc's standard error for `file` in `directory`, for the target and
    /// without the host's headers, so the result is the same on every host.
    fn run(directory: &Path, arguments: &[&str], file: &str) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "-nostdlibinc",
                "-fsyntax-only",
            ])
            .args(arguments)
            .arg(file)
            .current_dir(directory)
            .env("NO_COLOR", "1")
            .env("RUST_BACKTRACE", "0")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
    }

    /// `file:line:severity` of each diagnostic in Clang's or GCC's format,
    /// in order, as `scripts/generate_diagnostic_order_corpus.py` records
    /// them; notes are left out.
    fn sequence(stderr: &str) -> Vec<String> {
        stderr
            .lines()
            .filter(|line| !line.starts_with(' '))
            .filter_map(|line| {
                let mut fields = line.splitn(4, ':');
                let file = fields
                    .next()?
                    .trim_start_matches("./")
                    .trim_start_matches(".\\");
                let number: u32 = fields.next()?.parse().ok()?;
                let _column: u32 = fields.next()?.parse().ok()?;
                let rest = fields.next()?.trim_start();
                let severity = ["fatal error", "error", "warning"]
                    .into_iter()
                    .find(|severity| rest.starts_with(&format!("{severity}:")))?;
                Some(format!("{file}:{number}:{}", severity.replace(' ', "-")))
            })
            .collect()
    }

    fn decode(text: &str) -> String {
        let mut decoded = String::new();
        let mut characters = text.chars();
        while let Some(character) = characters.next() {
            decoded.push(match (character, character == '\\') {
                | (_, true) => match characters.next() {
                    | Some('n') => '\n',
                    | Some('p') => '|',
                    | _ => '\\',
                },
                | (other, false) => other,
            });
        }
        decoded
    }

    /// The elements of `left` that `right` also holds, as many times as it
    /// holds them, in `left`'s order.
    fn shared(left: &[String], right: &[String]) -> Vec<String> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for key in right {
            *counts.entry(key).or_default() += 1;
        }
        left.iter()
            .filter(|key| {
                counts.get_mut(key.as_str()).is_some_and(|count| {
                    *count > 0 && {
                        *count -= 1;
                        true
                    }
                })
            })
            .cloned()
            .collect()
    }

    /// Units mixing preprocessor diagnostics (`#warning`, `#error`, a macro
    /// redefined, an invalid `##` paste, a missing header), lexical ones,
    /// parser errors and semantic errors and warnings, some in headers and
    /// through macros, against what Clang 23 and GCC 14 reported for them
    /// (`scripts/generate_diagnostic_order_corpus.py`). Under the Clang
    /// identity bcc reports the same diagnostics in the same order, but in
    /// the cases `phase_order.known` pins with the reason: those differ in
    /// which diagnostics are reported, not in their order. GCC recovers from
    /// syntax errors its own way and so reports other errors than bcc after
    /// some; the diagnostics both report come in the same order.
    #[test]
    fn phase_order_matches_the_recorded_compilers() {
        let corpus = include_str!("../fixtures/diagnostics/phase_order.corpus");
        let known = include_str!("../fixtures/diagnostics/phase_order.known");
        let pinned: HashMap<&str, &str> = known
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty())
            .map(|line| {
                let mut fields = line.splitn(3, '|');
                let index = fields.next().unwrap();
                _ = fields.next().unwrap();
                (index, fields.next().unwrap())
            })
            .collect();
        let root = directory("corpus");
        let mut failures = Vec::new();
        let mut cases = 0;
        for line in corpus.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('|').collect();
            let [index, main, header, clang, gcc] = fields[..] else {
                panic!("malformed case {line}");
            };
            let number: usize = index.parse().unwrap();
            let file = format!("order-{number:03}.c");
            fs::write(root.join(&file), decode(main)).unwrap();
            if header != "-" {
                fs::write(root.join(format!("order-{number:03}.h")), decode(header)).unwrap();
            }
            let words = |text: &str| -> Vec<String> {
                text.split_whitespace()
                    .filter(|key| *key != "-")
                    .map(str::to_owned)
                    .collect()
            };
            let common = ["-std=c17", "-Wall"];
            let found = sequence(&run(
                &root,
                &[&common[..], &["--clang-mode", "-ferror-limit=0"]].concat(),
                &file,
            ));
            let wanted = words(pinned.get(index).copied().unwrap_or(clang));
            let recorded = words(clang);
            // A pinned case still reports what both report in Clang's order.
            if found != wanted || shared(&found, &recorded) != shared(&recorded, &found) {
                failures.push(format!(
                    "case {index} (Clang): expected\n  {}\nbcc\n  {}",
                    wanted.join(" "),
                    found.join(" ")
                ));
            }
            let found = sequence(&run(&root, &[&common[..], &["--gcc-mode"]].concat(), &file));
            let wanted = words(gcc);
            if shared(&found, &wanted) != shared(&wanted, &found) {
                failures.push(format!(
                    "case {index} (GCC): expected\n  {}\nbcc\n  {}",
                    wanted.join(" "),
                    found.join(" ")
                ));
            }
            cases += 1;
        }
        drop(fs::remove_dir_all(&root));
        assert!(cases >= 100, "only {cases} cases");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// A fatal error ends the output where it is in the unit: the parser's
    /// and semantic analysis's diagnostics before a missing header, in the
    /// main file and in a header read earlier, are reported, and nothing
    /// after it is, under both identities. Every format orders them so.
    #[test]
    fn a_fatal_error_ends_the_output_at_its_place() {
        let root = directory("fatal");
        fs::write(root.join("first.h"), "int in_header = ;\n#warning header\n").unwrap();
        fs::write(
            root.join("input.c"),
            "int before = ;\n#include \"first.h\"\nint m = missing;\n#warning late\n#include \
             \"absent.h\"\nint after = ;\n#warning after\n",
        )
        .unwrap();
        for (identity, format) in [
            ("--compiler-identity=clang", "clang"),
            ("--compiler-identity=clang", "bcc"),
            ("--compiler-identity=gcc", "gcc"),
        ] {
            let stderr = run(
                &root,
                &[identity, &format!("--diagnostic-format={format}")],
                "input.c",
            );
            // Each diagnostic's `file:line`: Clang's and GCC's formats lead
            // with it, bcc's names it on the `-->` line after the message.
            let order: Vec<String> = stderr
                .lines()
                .filter(|line| !line.starts_with(' ') || line.trim_start().starts_with("--> "))
                .filter_map(|line| {
                    let line = line.trim_start().trim_start_matches("--> ");
                    let mut fields = line.split(':');
                    let file = fields
                        .next()?
                        .trim_start_matches("./")
                        .trim_start_matches(".\\");
                    let number: u32 = fields.next()?.parse().ok()?;
                    let column = fields.next()?;
                    // A note's place, as a header's `In file included from`
                    // line, has no column.
                    let _column: u32 = column.trim().parse().ok()?;
                    let place = format!("{file}:{number}");
                    let rest = fields.collect::<Vec<_>>().join(":");
                    (rest.is_empty() || !rest.trim_start().starts_with("note")).then_some(place)
                })
                .collect();
            let mut wanted = vec![
                "input.c:1",
                "first.h:1",
                "first.h:2",
                "input.c:3",
                "input.c:4",
                "input.c:5",
            ];
            // bcc's own format reports a missing header as an ordinary
            // error, after which it goes on.
            if format == "bcc" {
                wanted.extend(["input.c:6", "input.c:7"]);
            }
            assert_eq!(order, wanted, "{format}:\n{stderr}");
        }
        drop(fs::remove_dir_all(&root));
    }

    /// The error limit keeps the first errors of the unit as read: Clang's
    /// 19 syntax errors before a late `#error`, which the preprocessor
    /// reports before the parser runs, and GCC's `-fmax-errors=` likewise.
    #[test]
    fn the_limit_keeps_the_earliest_errors_of_every_phase() {
        let root = directory("limit");
        let mut source = String::new();
        for index in 0..30 {
            writeln!(source, "int x{index} = ;").unwrap();
        }
        source.push_str("#error late\n");
        fs::write(root.join("input.c"), &source).unwrap();
        let clang = sequence(&run(&root, &["--clang-mode"], "input.c"));
        assert_eq!(clang.len(), 19, "{clang:?}");
        assert!(
            clang
                .iter()
                .enumerate()
                .all(|(index, key)| *key == format!("input.c:{}:error", index + 1)),
            "{clang:?}"
        );
        let gcc = sequence(&run(&root, &["--gcc-mode", "-fmax-errors=3"], "input.c"));
        assert_eq!(
            gcc,
            ["input.c:1:error", "input.c:2:error", "input.c:3:error"],
            "{gcc:?}"
        );
        // An early `#error` among them keeps its place.
        source.insert_str(0, "#error early\n");
        fs::write(root.join("input.c"), &source).unwrap();
        let clang = sequence(&run(&root, &["--clang-mode"], "input.c"));
        assert_eq!(clang.first().map(String::as_str), Some("input.c:1:error"));
        assert_eq!(clang.get(1).map(String::as_str), Some("input.c:2:error"));
        assert_eq!(clang.len(), 19, "{clang:?}");
        drop(fs::remove_dir_all(&root));
    }
}
