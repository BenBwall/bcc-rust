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
        sequence_with(stderr, false)
    }

    /// [`sequence`] with the class of each message ([`message_class`]) when
    /// `classes`.
    fn sequence_with(stderr: &str, classes: bool) -> Vec<String> {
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
                let key = format!("{file}:{number}:{}", severity.replace(' ', "-"));
                Some(if classes {
                    let message = rest[severity.len() + 1..].trim_start_matches(' ');
                    format!("{key}:{}", message_class(message))
                } else {
                    key
                })
            })
            .collect()
    }

    /// A diagnostic's words without its option tag, each quoted span and
    /// number replaced, as the generator classes them: GCC's words and bcc's
    /// under GCC's identity compare.
    fn message_class(message: &str) -> String {
        let mut message = message.trim_end();
        if message.ends_with(']')
            && let Some(at) = message.rfind(" [")
        {
            message = &message[..at];
        }
        let characters: Vec<char> = message.chars().collect();
        let mut out = String::new();
        let mut index = 0;
        while index < characters.len() {
            let character = characters[index];
            let closing = match character {
                | '\'' | '"' | '`' => Some(character),
                | '\u{2018}' => Some('\u{2019}'),
                | _ => None,
            };
            if let Some(closing) = closing
                && let Some(end) = characters[index + 1..]
                    .iter()
                    .position(|&other| other == closing)
            {
                out.push('Q');
                index += end + 2;
                continue;
            }
            if character.is_ascii_digit() {
                while index < characters.len() && characters[index].is_ascii_digit() {
                    index += 1;
                }
                out.push('N');
                continue;
            }
            out.push(if character == ' ' { '_' } else { character });
            index += 1;
        }
        out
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
    /// some: under its identity bcc's whole sequence, with the class of each
    /// message, is pinned as recorded, so that what only bcc reports keeps
    /// its place, and the diagnostics both report, by line and class, come
    /// in GCC's order.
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
            let [index, main, header, clang, gcc, bcc_as_gcc] = fields[..] else {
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
            // Under GCC's identity bcc's whole sequence is pinned, which
            // fixes the order of what only bcc reports, and what both report
            // comes in GCC's order, by line and class of message.
            let found = sequence_with(
                &run(&root, &[&common[..], &["--gcc-mode"]].concat(), &file),
                true,
            );
            let wanted = words(gcc);
            let pinned_gcc = words(bcc_as_gcc);
            if found != pinned_gcc || shared(&found, &wanted) != shared(&wanted, &found) {
                failures.push(format!(
                    "case {index} (GCC): GCC\n  {}\nrecorded bcc\n  {}\nbcc\n  {}",
                    wanted.join(" "),
                    pinned_gcc.join(" "),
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

    /// `line[:column]:severity` of each diagnostic of `input.c` in Clang's
    /// or GCC's format, in order, with the column when `columns`.
    fn places(stderr: &str, columns: bool) -> Vec<String> {
        stderr
            .lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("input.c:")?;
                let mut fields = rest.splitn(3, ':');
                let number: u32 = fields.next()?.parse().ok()?;
                let column: u32 = fields.next()?.parse().ok()?;
                let rest = fields.next()?.trim_start();
                let severity = ["fatal error", "error", "warning"]
                    .into_iter()
                    .find(|severity| rest.starts_with(&format!("{severity}:")))?;
                let severity = severity.replace(' ', "-");
                Some(if columns {
                    format!("{number}:{column}:{severity}")
                } else {
                    format!("{number}:{severity}")
                })
            })
            .collect()
    }

    /// Where the error limit or a fatal error meets the merged order, each
    /// unit reports what Clang 23 or GCC 14 reports for it, in that order
    /// (`line:severity`, or `line:column:severity` where the order within a
    /// line matters; recorded from the pinned compilers).
    ///
    /// - The error limit's early stop changes nothing shown: an undeclared name
    ///   in a function still comes before the 40 `#error` lines inside it,
    ///   under Clang's default limit and GCC's `-fmax-errors=19`.
    /// - A report Clang makes on leaving a scope is delayed alone: the
    ///   deprecation before it is reported before a later directive, and before
    ///   a missing header.
    /// - Clang's `-Wreturn-type` comes once it has read the token after the
    ///   brace, before a later `#error`, and says nothing when that token's
    ///   macro invocation holds one.
    /// - What is found at the end of a file or of the unit comes there: an
    ///   unclosed `#if` after a later `#error`, a tentative definition never
    ///   completed after a later `#warning`, and an unused label not before a
    ///   missing header that follows its function.
    /// - Two diagnostics of one directive keep their order: the missing `>`
    ///   before the failed search.
    /// - What analysis finds before or after reading the unit comes at its
    ///   report point: a `#pragma pack`'s warning at the pragma, one never
    ///   popped at the main file's end, labels and jumps into a variable length
    ///   array's scope where their function ends (GCC's undefined label at the
    ///   closing brace), and Clang's failed `_Static_assert` after the token
    ///   following its `;`.
    /// - Clang's `-Wuninitialized` is left out only after an error read by its
    ///   function's end, not after a later function's.
    /// - GCC names `-Wfatal-errors` when it ends the compilation.
    /// - A literal's fault comes before the conversion it causes.
    #[test]
    fn the_limit_and_fatal_errors_stop_where_the_compilers_do() {
        let errors: String = (0..40).map(|_| "#error stop\n").collect();
        let cut = format!("void f(void) {{\n  (void)missing;\n{errors}}}\n");
        let cut_wanted: Vec<String> = std::iter::once("2:error".to_owned())
            .chain((3..=20).map(|line| format!("{line}:error")))
            .collect();
        let cut_wanted: Vec<&str> = cut_wanted.iter().map(String::as_str).collect();
        let scope = "__attribute__((deprecated)) int old;\nvoid f(void) {\n    int unused;\n    \
                     (void)old;\n}\n";
        let scope_fatal = format!("{scope}#include \"missing-inner.h\"\nint next;\n");
        let scope_warning = format!("{scope}#warning after function\nint next;\n");
        let tentative = "struct S;\nstruct S tentative;\n#warning read-before-end-of-unit\n";
        let label = "void f(void) { unused_label: ; }\n#include \"missing-inner.h\"\n";
        // Clang reads a token a macro wrote after the brace with the whole
        // invocation, `#error` inside it included, before it decides about
        // `-Wreturn-type`.
        // A label's warning comes where its function ends, before the
        // later functions' errors, whether or not the limit cuts them.
        let inv_min = format!(
            "int x = ;\nvoid lab0(void) {{ l0: ; }}\n{}int a = missing;\n",
            (1..=6)
                .map(|n| format!("int y{n} = ;\n"))
                .collect::<String>()
        );
        let return_macro =
            "#define DECL(...) int next;\nint f(void) {}\nDECL(\n#error inside invocation\n)\n";
        let cases: [(&str, &[&str], bool, &[&str]); 30] = [
            (&cut, &["--clang-mode"], false, &cut_wanted),
            (&cut, &["--gcc-mode", "-fmax-errors=19"], false, &cut_wanted),
            (
                &scope_fatal,
                &["--clang-mode", "-Wall"],
                false,
                &["4:warning", "6:fatal-error"],
            ),
            (
                &scope_warning,
                &["--clang-mode", "-Wall"],
                false,
                &["4:warning", "6:warning", "3:warning"],
            ),
            (
                "#if 1\n#error stop\n",
                &["--clang-mode", "-Wfatal-errors"],
                false,
                &["2:fatal-error"],
            ),
            (
                "#if 1\n#error stop\n",
                &["--gcc-mode", "-Wfatal-errors"],
                false,
                &["2:error"],
            ),
            (
                tentative,
                &["--clang-mode"],
                false,
                &["3:warning", "2:error"],
            ),
            (
                tentative,
                &["--clang-mode", "-Wfatal-errors"],
                false,
                &["3:warning", "2:fatal-error"],
            ),
            (tentative, &["--gcc-mode"], false, &["3:warning", "2:error"]),
            (label, &["--clang-mode", "-Wall"], false, &["2:fatal-error"]),
            (return_macro, &["--clang-mode"], false, &["4:error"]),
            (
                "int f(void) {}\nint x;\n#error late\n",
                &["--clang-mode"],
                false,
                &["1:warning", "3:error"],
            ),
            (
                "#include <absent-never.h\n",
                &["--gcc-mode"],
                true,
                &["1:25:error", "1:10:fatal-error"],
            ),
            // Clang searches no further; bcc's search follows the fault.
            (
                "#include <absent-never.h\n",
                &["--clang-mode"],
                true,
                &["1:25:error", "1:10:fatal-error"],
            ),
            (
                "int x = ;\n#include \"absent-gcc.h\"\n",
                &["--gcc-mode", "-Wfatal-errors"],
                false,
                &["1:error"],
            ),
            // Clang reports only the fault; bcc's conversion follows it.
            (
                "char *a = u\"a\" U\"b\";\n",
                &["--clang-mode", "-std=c23"],
                true,
                &["1:16:error", "1:7:error"],
            ),
            (
                "int a = missing;\n#warning mid\n#pragma pack(pop)\nint b = missing2;\n",
                &["--clang-mode"],
                false,
                &["1:error", "2:warning", "3:warning", "4:error"],
            ),
            (
                "int a = missing;\n#warning mid\n#pragma pack(pop)\nint b = missing2;\n",
                &["--gcc-mode"],
                false,
                &["1:error", "2:warning", "3:warning", "4:error"],
            ),
            (
                "int a = missing;\n#warning mid\n#pragma pack(push, 1)\nint b;\n",
                &["--clang-mode"],
                false,
                &["1:error", "2:warning", "3:warning"],
            ),
            (
                "void k(void) { goto nowhere; }\nint a = missing;\nvoid g(void) { l2: ; }\n",
                &["--clang-mode", "-Wall"],
                false,
                &["1:error", "2:error", "3:warning"],
            ),
            (
                "void k(void) { goto nowhere; }\nint a = missing;\nvoid g(void) { l2: ; }\n",
                &["--gcc-mode", "-fmax-errors=1"],
                false,
                &["1:error"],
            ),
            (
                "void vla(int n) { goto skip; int v[n]; skip: ; (void)v; }\nint a = missing;\n",
                &["--clang-mode"],
                false,
                &["1:error", "2:error"],
            ),
            (
                "void vla(int n) { goto skip; int v[n]; skip: ; (void)v; }\nint a = missing;\n",
                &["--gcc-mode"],
                false,
                &["1:error", "2:error"],
            ),
            (
                "_Static_assert(0, \"s\");\n#warning w\n",
                &["--clang-mode"],
                false,
                &["2:warning", "1:error"],
            ),
            (
                "_Static_assert(0, \"s\");\n#warning w\n",
                &["--gcc-mode"],
                false,
                &["1:error", "2:warning"],
            ),
            (
                "void k(void) { goto nowhere;\n#warning follow\n }\n",
                &["--gcc-mode"],
                false,
                &["2:warning", "1:error"],
            ),
            (
                "void k(void) { goto nowhere;\n#include \"no-such-follow.h\"\n }\n",
                &["--gcc-mode"],
                false,
                &["2:fatal-error"],
            ),
            (
                &inv_min,
                &["--clang-mode", "-Wall", "-ferror-limit=1"],
                false,
                &["1:error", "2:warning"],
            ),
            (
                &inv_min,
                &["--clang-mode", "-Wall", "-ferror-limit=0"],
                false,
                &[
                    "1:error",
                    "2:warning",
                    "3:error",
                    "4:error",
                    "5:error",
                    "6:error",
                    "7:error",
                    "8:error",
                    "9:error",
                ],
            ),
            (
                "int k(void) { int x; return x; }\nvoid next(void) {\n#error follow\n}\n",
                &["--clang-mode", "-Wall"],
                false,
                &["1:warning", "3:error"],
            ),
        ];
        let root = directory("review");
        let mut failures = Vec::new();
        for (source, arguments, columns, wanted) in cases {
            fs::write(root.join("input.c"), source).unwrap();
            let stderr = run(&root, arguments, "input.c");
            if places(&stderr, columns) != wanted {
                failures.push(format!("{arguments:?} {source:?}:\n{stderr}"));
            }
            if arguments.contains(&"-Wfatal-errors") && arguments.contains(&"--gcc-mode") {
                let last = stderr.lines().last().unwrap_or_default();
                if last != "compilation terminated due to -Wfatal-errors." {
                    failures.push(format!("{arguments:?} {source:?} ends with {last:?}"));
                }
            }
        }
        drop(fs::remove_dir_all(&root));
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
