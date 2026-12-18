//! `#pragma GCC diagnostic` and `#pragma clang diagnostic` against the command
//! line, each expectation read from GCC 14.2 and Clang 23.1. The fixtures
//! `pragma-diagnostic-*` under `tests/fixtures/diagnostics` hold the words and
//! the phases; this holds the flag combinations and the `-E` round trip.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "The test harness owns subprocess output and temporary artifacts."
)]
mod tests {
    use std::{
        fmt::Write as _,
        fs,
        path::PathBuf,
        process::{
            Command,
            Output,
        },
    };

    const MODES: [&str; 2] = ["--gcc-mode", "--clang-mode"];

    fn directory(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "bcc-diagnostic-pragmas-{}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn run(directory: &PathBuf, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(arguments)
            .arg("-nostdlibinc")
            .current_dir(directory)
            .env("NO_COLOR", "1")
            .env("RUST_BACKTRACE", "0")
            .output()
            .expect("the bcc-rust test binary must run")
    }

    /// Each diagnostic's `line severity`, in order.
    fn lines(output: &Output) -> Vec<String> {
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .filter_map(|line| {
                let mut fields = line.split(':');
                _ = fields.next()?;
                let number: u32 = fields.next()?.parse().ok()?;
                _ = fields.next()?;
                let severity = fields.next()?.trim();
                matches!(severity, "warning" | "error" | "fatal error")
                    .then(|| format!("{number} {severity}"))
            })
            .collect()
    }

    /// [`lines`] for bcc's own command line, which prints a diagnostic's
    /// `severity: message`, then ` --> file:line:column` beneath it.
    fn own_lines(output: &Output) -> Vec<String> {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut severity = None;
        let mut found = Vec::new();
        for line in stderr.lines() {
            if let Some((head, _)) = line.split_once(": ")
                && matches!(head, "warning" | "error" | "fatal error")
            {
                severity = Some(head);
            } else if let Some(location) = line.strip_prefix(" --> ")
                && let Some(severity) = severity.take()
            {
                let number = location.split(':').nth(1).unwrap();
                found.push(format!("{number} {severity}"));
            }
        }
        found
    }

    fn compile(name: &str, mode: &str, flags: &[&str], source: &str) -> Vec<String> {
        compile_bytes(name, mode, flags, source.as_bytes())
    }

    fn compile_bytes(name: &str, mode: &str, flags: &[&str], source: &[u8]) -> Vec<String> {
        let root = directory(name);
        fs::write(root.join("input.c"), source).unwrap();
        let mut arguments = vec![mode, "-std=gnu17", "-c", "-o", "output.o"];
        arguments.extend_from_slice(flags);
        arguments.push("input.c");
        let output = run(&root, &arguments);
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("panicked"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        lines(&output)
    }

    fn undefined_under(kind: &str) -> String {
        format!("#pragma GCC diagnostic {kind} \"-Wundef\"\n#if UNDEFINED\n#endif\nint x;\n")
    }

    /// A pragma outranks every option but `-w`.
    #[test]
    fn a_pragma_outranks_the_command_line() {
        let flag_sets: [&[&str]; 7] = [
            &[],
            &["-Wundef"],
            &["-Wno-undef"],
            &["-Wundef", "-Werror"],
            &["-Werror=undef"],
            &["-Wundef", "-Wno-error=undef"],
            &["-Wno-undef", "-Wno-error"],
        ];
        for mode in MODES {
            for flags in flag_sets {
                let ignored = compile("outranks", mode, flags, &undefined_under("ignored"));
                assert!(ignored.is_empty(), "{mode} {flags:?}: {ignored:?}");
                assert_eq!(
                    compile("outranks", mode, flags, &undefined_under("warning")),
                    ["2 warning"],
                    "{mode} {flags:?}"
                );
                assert_eq!(
                    compile("outranks", mode, flags, &undefined_under("error")),
                    ["2 error"],
                    "{mode} {flags:?}"
                );
            }
            for flags in [&["-w"][..], &["-Wundef", "-w"], &["-Werror=undef", "-w"]] {
                for kind in ["ignored", "warning", "error"] {
                    let reported = compile("outranks", mode, flags, &undefined_under(kind));
                    assert!(reported.is_empty(), "{mode} {flags:?} {kind}: {reported:?}");
                }
            }
        }
    }

    /// A default error can be silenced or demoted, and `pop` gives it back.
    #[test]
    fn a_pragma_controls_a_default_error() {
        let source = "\
#pragma GCC diagnostic push
#pragma GCC diagnostic warning \"-Wint-conversion\"
char *a = 1;
#pragma GCC diagnostic ignored \"-Wint-conversion\"
char *b = 2;
#pragma GCC diagnostic pop
char *c = 3;
";
        for mode in MODES {
            assert_eq!(
                compile("default-error", mode, &[], source),
                ["3 warning", "7 error"],
                "{mode}"
            );
            assert_eq!(
                compile("default-error", mode, &["-Werror"], source),
                ["3 warning", "7 error"],
                "{mode}"
            );
        }
    }

    /// `pop` without `push`: GCC goes back to the command line and says
    /// nothing; Clang keeps the setting and warns.
    #[test]
    fn an_unmatched_pop_differs_between_the_compilers() {
        let source = "\
#pragma GCC diagnostic ignored \"-Wundef\"
#pragma GCC diagnostic pop
#if UNDEFINED
#endif
int x;
";
        assert_eq!(
            compile("pop", "--gcc-mode", &["-Wundef"], source),
            ["3 warning"]
        );
        assert_eq!(
            compile("pop", "--clang-mode", &["-Wundef"], source),
            ["2 warning"]
        );
    }

    /// `-Wno-pragmas` silences GCC's complaints, and Clang's other than an
    /// unknown group, which has its own option.
    #[test]
    fn the_pragmas_own_warnings_have_options() {
        let bad_kind = "#pragma GCC diagnostic bogus\nint x;\n";
        let unknown = "#pragma GCC diagnostic ignored \"-Wnosuch\"\nint x;\n";
        let cases: [(&str, &[&str], &str, &[&str]); 11] = [
            ("--gcc-mode", &["-Wno-pragmas"], bad_kind, &[]),
            ("--gcc-mode", &["-Wno-pragmas"], unknown, &[]),
            (
                "--gcc-mode",
                &["-Wno-unknown-pragmas"],
                bad_kind,
                &["1 warning"],
            ),
            ("--gcc-mode", &["-Werror=pragmas"], unknown, &["1 error"]),
            ("--gcc-mode", &["-Werror"], bad_kind, &["1 error"]),
            ("--clang-mode", &["-Wno-pragmas"], bad_kind, &[]),
            ("--clang-mode", &["-Wno-pragmas"], unknown, &["1 warning"]),
            ("--clang-mode", &["-Wno-unknown-pragmas"], bad_kind, &[]),
            (
                "--clang-mode",
                &["-Wno-unknown-warning-option"],
                unknown,
                &[],
            ),
            (
                "--clang-mode",
                &["-Werror=unknown-pragmas"],
                bad_kind,
                &["1 error"],
            ),
            ("--clang-mode", &["-Werror"], unknown, &["1 error"]),
        ];
        for (mode, flags, source, expected) in cases {
            assert_eq!(
                compile("own", mode, flags, source),
                expected,
                "{mode} {flags:?} {source}"
            );
        }
        for mode in MODES {
            let reported = compile("own", mode, &["-w"], unknown);
            assert!(reported.is_empty(), "{mode}: {reported:?}");
        }
    }

    /// `-Wpedantic` covers the extension diagnostics, enabled or not.
    #[test]
    fn a_pragma_controls_pedantic_diagnostics() {
        let source = "\
int a[0];
#pragma GCC diagnostic ignored \"-Wpedantic\"
int b[0];
#pragma GCC diagnostic warning \"-Wpedantic\"
int c[0];
#pragma GCC diagnostic error \"-Wpedantic\"
int d[0];
";
        let cases: [(&[&str], &[&str]); 4] = [
            (&[], &["5 warning", "7 error"]),
            (&["-pedantic"], &["1 warning", "5 warning", "7 error"]),
            (&["-pedantic-errors"], &["1 error", "5 warning", "7 error"]),
            (
                &["-pedantic", "-Werror"],
                &["1 error", "5 warning", "7 error"],
            ),
        ];
        for mode in MODES {
            for (flags, expected) in cases {
                assert_eq!(
                    compile("pedantic", mode, flags, source),
                    expected,
                    "{mode} {flags:?}"
                );
            }
        }
    }

    /// A Clang pragma naming `-Wc11-extensions` or `-Wc23-extensions`
    /// (`-Wc2x-extensions`) maps the extension diagnostics of its own group
    /// as the option of that name does, and leaves the other group's to the
    /// command line: Clang warns of a `_Static_assert` without a message by
    /// default, and reports a C11 one in C99 only when something maps it.
    /// gnulib's `static_assert` check makes `-Wc2x-extensions` an error
    /// this way; bcc used to drop both diagnostics under any such pragma.
    /// Each row is Clang 23's output.
    #[test]
    fn clang_pragmas_map_their_own_extension_group() {
        const CODE: &str = "_Static_assert(1, \"x\");\n_Static_assert(1);\n";
        let cases: [(&str, &str, &str, &[&str]); 18] = [
            ("c99", "error", "c11", &["2 error", "3 error", "3 warning"]),
            (
                "c99",
                "warning",
                "c11",
                &["2 warning", "3 warning", "3 warning"],
            ),
            ("c99", "ignored", "c11", &["3 warning"]),
            ("c99", "error", "c23", &["3 error"]),
            ("c99", "warning", "c23", &["3 warning"]),
            ("c99", "ignored", "c23", &[]),
            ("c99", "error", "c2x", &["3 error"]),
            ("c99", "warning", "c2x", &["3 warning"]),
            ("c99", "ignored", "c2x", &[]),
            ("c17", "error", "c11", &["3 warning"]),
            ("c17", "warning", "c11", &["3 warning"]),
            ("c17", "ignored", "c11", &["3 warning"]),
            ("c17", "error", "c23", &["3 error"]),
            ("c17", "warning", "c23", &["3 warning"]),
            ("c17", "ignored", "c23", &[]),
            ("c17", "error", "c2x", &["3 error"]),
            ("c17", "warning", "c2x", &["3 warning"]),
            ("c17", "ignored", "c2x", &[]),
        ];
        for (standard, class, group, expected) in cases {
            let source =
                format!("#pragma clang diagnostic {class} \"-W{group}-extensions\"\n{CODE}");
            let std = format!("-std={standard}");
            let reported = compile("own-extension-group", "--clang-mode", &[&std], &source);
            assert_eq!(reported, expected, "{standard} {class} {group}");
        }
    }

    /// A fixture line's text, as `scripts/generate_extension_pragma_matrix.py`
    /// escapes it: `\\`, `\n` and `\p` for `\`, a newline and `|`.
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

    /// The unit of a matrix case, as the generator's `source`: the pragmas
    /// (`class:group`, joined by `,`) placed around the body as `layout`
    /// says, then one more C23 extension after any `pop`.
    fn matrix_source(body: &str, layout: &str, pragmas: &str) -> String {
        let mut lines = String::new();
        for item in pragmas.split(',') {
            let (class, group) = item.split_once(':').unwrap();
            writeln!(lines, "#pragma clang diagnostic {class} \"-W{group}\"").unwrap();
        }
        let pragmas = lines;
        let push = "#pragma clang diagnostic push\n";
        let pop = "#pragma clang diagnostic pop\n";
        let (head, tail) = match layout {
            | "plain" => (pragmas, ""),
            | "pushed-and-popped" => (format!("{push}{pragmas}{pop}"), ""),
            | "inside-push" => (format!("{push}{pragmas}"), pop),
            | other => panic!("unknown layout {other}"),
        };
        format!("{head}{body}{tail}_Static_assert(2);\n")
    }

    /// The diagnostics of the matrix's table in `stderr`, each `line:severity`,
    /// sorted: those whose tag names `-Wc11-extensions`, `-Wc23-extensions`
    /// or `-Wvariadic-macro-arguments-omitted`.
    fn table_diagnostics(stderr: &str) -> Vec<String> {
        tagged_diagnostics(
            stderr,
            &[
                "-Wc11-extensions",
                "-Wc23-extensions",
                "-Wvariadic-macro-arguments-omitted",
            ],
        )
    }

    /// The diagnostics in `stderr` whose tag names one of `flags`, each
    /// `line:severity`, sorted.
    fn tagged_diagnostics(stderr: &str, flags: &[&str]) -> Vec<String> {
        let mut found: Vec<String> = stderr
            .lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("input.c:")?;
                let mut fields = rest.splitn(4, ':');
                let number = fields.next()?;
                _ = fields.next()?;
                let severity = fields.next()?.trim();
                let tag = line.rsplit_once('[')?.1;
                flags
                    .iter()
                    .any(|flag| {
                        tag.trim_end_matches(']')
                            .split(',')
                            .any(|item| item == *flag)
                    })
                    .then(|| format!("{number}:{}", severity.replace(' ', "-")))
            })
            .collect();
        found.sort();
        found
    }

    /// Runs each case of `cases` (fixture lines) on `workers` threads, each
    /// in a directory of its own, and gathers the failures `check` reports.
    fn run_cases(
        name: &str,
        cases: &[&str],
        check: impl Fn(&PathBuf, &str) -> Option<String> + Sync,
    ) -> Vec<String> {
        let failures = std::sync::Mutex::new(Vec::new());
        let workers = 8;
        std::thread::scope(|scope| {
            for worker in 0..workers {
                let (failures, check) = (&failures, &check);
                drop(scope.spawn(move || {
                    let root = directory(&format!("{name}-{worker}"));
                    for case in cases.iter().skip(worker).step_by(workers) {
                        if let Some(failure) = check(&root, case) {
                            failures.lock().unwrap().push(failure);
                        }
                    }
                }));
            }
        });
        failures.into_inner().unwrap()
    }

    /// Clang's `#pragma clang diagnostic` for the extension diagnostics it
    /// files under `-Wc11-extensions` and `-Wc23-extensions`
    /// (`clang_extension_groups`): in every combination of language mode,
    /// command line (`-pedantic`, `-pedantic-errors`, `-Werror=`, `-Wno-`,
    /// `-Wno-error=`, `-Wfatal-errors`, `-w`), layout with `push` and `pop`,
    /// class (`fatal` included) and group, alone or paired before or after
    /// a pragma naming `-Weverything`, `-Wpedantic`, `-Wgnu`, a variadic
    /// subgroup or the other revision's group, bcc reports each of those
    /// diagnostics in a unit that holds them all on the line and at the
    /// severity Clang 23 does: the latest pragma naming a group that holds
    /// one maps it. `scripts/generate_extension_pragma_matrix.py` records
    /// Clang's output (with `-ferror-limit=0`); the other diagnostics of the
    /// unit are not compared.
    ///
    /// Two differences are stated rather than compared. bcc prints a line's
    /// keyword report (`_Static_assert` in C99) before the parser's reports of
    /// earlier lines, so each case's diagnostics compare as a set. And bcc's
    /// reporter takes the diagnostics of token conversion (a `_BitInt`
    /// literal suffix) before the parser's: where a `fatal` mapping makes a
    /// diagnostic of both phases fatal, bcc stops at the suffix on a later
    /// line, where Clang stops at the earlier `_Static_assert`. Those 80 cases
    /// are pinned to bcc's output in `clang_extension_pragmas.known` until the
    /// reporter orders diagnostics across phases before it stops at a fatal
    /// error (its fatal handling stops as they are queued). Every run passes
    /// `-ferror-limit=0`, as the generator gives Clang.
    #[test]
    fn clang_extension_pragma_matrix() {
        let expected = include_str!("../fixtures/diagnostics/clang_extension_pragmas.matrix");
        let known = include_str!("../fixtures/diagnostics/clang_extension_pragmas.known");
        let mut lines = expected.lines();
        let body = decode(lines.next().unwrap().strip_prefix("#body ").unwrap());
        let cases: Vec<&str> = lines.collect();
        let pinned: std::collections::HashMap<&str, &str> = known
            .lines()
            .map(|line| line.rsplit_once('|').unwrap())
            .collect();
        let failures = run_cases("matrix", &cases, |root, case| {
            let (key, wanted) = case.rsplit_once('|').unwrap();
            let fields: Vec<&str> = key.split('|').collect();
            let [standard, command_line, layout, pragmas] = fields[..] else {
                panic!("malformed case {case}");
            };
            if wanted == "SKIP" {
                return None;
            }
            fs::write(root.join("input.c"), matrix_source(&body, layout, pragmas)).unwrap();
            let std = format!("-std={standard}");
            let mut arguments = vec!["--clang-mode", &std, "-fsyntax-only", "-ferror-limit=0"];
            arguments.extend(command_line.split_whitespace());
            arguments.push("input.c");
            let output = run(root, &arguments);
            let found = table_diagnostics(&String::from_utf8_lossy(&output.stderr));
            let mut wanted: Vec<&str> = pinned
                .get(key)
                .copied()
                .unwrap_or(wanted)
                .split_whitespace()
                .collect();
            wanted.sort_unstable();
            (found != wanted).then(|| {
                format!(
                    "{key}: expected `{}`, bcc `{}`",
                    wanted.join(" "),
                    found.join(" ")
                )
            })
        });
        assert!(
            failures.is_empty(),
            "{} of {} cases differ:\n{}",
            failures.len(),
            cases.len(),
            failures.join("\n")
        );
    }

    /// Clang's `-Wpre-c2y-compat` is a warning, which a system header
    /// withholds as it withholds every warning there, even one
    /// `-Werror=pre-c2y-compat` makes an error; in the main file it reports.
    #[test]
    fn pre_c2y_compat_stays_out_of_system_headers() {
        let root = directory("pre-c2y-system");
        fs::write(
            root.join("system.h"),
            "#pragma GCC system_header\nstatic int value = 0o23;\n",
        )
        .unwrap();
        fs::write(
            root.join("input.c"),
            "#include \"system.h\"\nint f(void) { return value + 0o1; }\n",
        )
        .unwrap();
        let output = run(
            &root,
            &[
                "--clang-mode",
                "-std=c2y",
                "-Werror=pre-c2y-compat",
                "-fsyntax-only",
                "input.c",
            ],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("system.h:"), "{stderr}");
        assert!(
            stderr.contains("input.c:2:30: error: octal integer literals are incompatible"),
            "{stderr}"
        );
    }

    /// Clang's pragmas naming `-Wc2y-extensions`, `-Wpre-c2y-compat`,
    /// `-Wpedantic` or `-Weverything` around C2y's syntax, before C2y
    /// (`-std=gnu23`) and in C2y, under command lines that set the two
    /// groups: each case is what Clang 23 reports
    /// (`scripts/generate_extension_pragma_matrix.py --clang`).
    #[test]
    fn clang_c2y_pragma_matrices() {
        for (name, expected) in [
            (
                "c2y",
                include_str!("../fixtures/diagnostics/clang_c2y_pragmas.matrix"),
            ),
            (
                "pre-c2y",
                include_str!("../fixtures/diagnostics/clang_pre_c2y_pragmas.matrix"),
            ),
        ] {
            let mut lines = expected.lines();
            let body = decode(lines.next().unwrap().strip_prefix("#body ").unwrap());
            let cases: Vec<&str> = lines.collect();
            let failures = run_cases(name, &cases, |root, case| {
                let (key, wanted) = case.rsplit_once('|').unwrap();
                let fields: Vec<&str> = key.split('|').collect();
                let [standard, command_line, layout, pragmas] = fields[..] else {
                    panic!("malformed case {case}");
                };
                fs::write(root.join("input.c"), matrix_source(&body, layout, pragmas)).unwrap();
                let std = format!("-std={standard}");
                let mut arguments = vec!["--clang-mode", &std, "-fsyntax-only", "-ferror-limit=0"];
                arguments.extend(command_line.split_whitespace());
                arguments.push("input.c");
                let output = run(root, &arguments);
                let found = tagged_diagnostics(
                    &String::from_utf8_lossy(&output.stderr),
                    &["-Wc2y-extensions", "-Wpre-c2y-compat"],
                );
                let mut wanted: Vec<&str> = wanted.split_whitespace().collect();
                wanted.sort_unstable();
                (found != wanted).then(|| {
                    format!(
                        "{key}: expected `{}`, bcc `{}`",
                        wanted.join(" "),
                        found.join(" ")
                    )
                })
            });
            assert!(
                failures.is_empty(),
                "{name}: {} of {} cases differ:\n{}",
                failures.len(),
                cases.len(),
                failures.join("\n")
            );
        }
    }

    /// Outside the extension diagnostics Clang files under its revision
    /// groups, and wherever no pragma names `-Wc11-extensions` or
    /// `-Wc23-extensions`, bcc reports exactly what it reported before it
    /// followed those pragmas: `_BitInt`, a variadic function without a named
    /// parameter, `#warning` and storage classes in compound literals under
    /// such a pragma, and the matrix's unit under pragmas naming
    /// `-Wgnu-zero-variadic-macro-arguments`, `-Wvariadic-macro-arguments-
    /// omitted`, `-Wgnu`, `-Wpedantic`, `-Weverything`, `-Wvla`, `-Wformat`
    /// and `-Wc99-extensions`, each under four command lines, print the
    /// standard error and status `main` (a6fb92cbc) printed, byte for byte
    /// (`scripts/generate_extension_pragma_matrix.py --main`).
    #[test]
    fn other_pragmas_match_main() {
        let cases: Vec<&str> =
            include_str!("../fixtures/diagnostics/extension_pragmas_main.matrix")
                .lines()
                .collect();
        let failures = run_cases("main", &cases, |root, case| {
            let fields: Vec<&str> = case.split('|').collect();
            let [name, standard, options, text, status, stderr] = fields[..] else {
                panic!("malformed case {case}");
            };
            fs::write(root.join("input.c"), decode(text)).unwrap();
            let std = format!("-std={standard}");
            let mut arguments = vec!["--clang-mode", &std, "-fsyntax-only", "-ferror-limit=0"];
            arguments.extend(options.split_whitespace());
            arguments.push("input.c");
            let output = run(root, &arguments);
            let found = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
            let same = output.status.code().map(|code| code.to_string()).as_deref() == Some(status)
                && found == decode(stderr);
            (!same).then(|| format!("{name} {standard} [{options}]:\n{found}"))
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// A pragma naming an option that holds no extension diagnostic, a
    /// `push` and `pop` around any, and under GCC a pragma naming one of its
    /// own options such as `-Wlong-long`, leave the command line's
    /// classification of the others standing: `-Werror`, `-Werror=pedantic`
    /// and Clang's `-Werror=c11-extensions` still make them errors, and
    /// `-Wno-error=` keeps them warnings. Each row was checked against GCC
    /// 14 and Clang 23; GCC reports the `__FUNCTION__` line after the
    /// others, which bcc reports in source order.
    #[test]
    fn other_pragmas_leave_extension_diagnostics_to_the_command_line() {
        const CODE: &str =
            "_Static_assert(1, \"x\");\nconst char *n(void) { return __FUNCTION__; }\nint z[0];\n";
        let before = [
            "#pragma GCC diagnostic ignored \"-Wformat\"\n\n\n",
            "#pragma GCC diagnostic push\n#pragma GCC diagnostic pop\n\n",
            "#pragma GCC diagnostic push\n#pragma GCC diagnostic error \"-Wpedantic\"\n#pragma \
             GCC diagnostic pop\n",
        ];
        let long_long = "#pragma GCC diagnostic warning \"-Wlong-long\"\n\n\n";
        let cases: [(&str, &[&str], &[&str]); 10] = [
            (
                "--gcc-mode",
                &["-pedantic", "-Werror"],
                &["4 error", "5 error", "6 error"],
            ),
            (
                "--gcc-mode",
                &["-Werror=pedantic"],
                &["4 error", "5 error", "6 error"],
            ),
            (
                "--gcc-mode",
                &["-pedantic", "-Werror", "-Wno-error=pedantic"],
                &["4 warning", "5 warning", "6 warning"],
            ),
            (
                "--gcc-mode",
                &["-pedantic-errors", "-Wno-error=pedantic"],
                &["4 warning", "5 warning", "6 warning"],
            ),
            (
                "--clang-mode",
                &["-pedantic", "-Werror"],
                &["4 error", "6 error"],
            ),
            (
                "--clang-mode",
                &["-Werror=pedantic"],
                &["4 error", "6 error"],
            ),
            (
                "--clang-mode",
                &["-pedantic", "-Werror", "-Wno-error=pedantic"],
                &["4 warning", "6 warning"],
            ),
            ("--clang-mode", &["-Werror=c11-extensions"], &["4 error"]),
            (
                "--clang-mode",
                &["-pedantic", "-Werror", "-Wno-error=c11-extensions"],
                &["4 warning", "6 error"],
            ),
            (
                "--clang-mode",
                &["-pedantic-errors", "-Wno-error=pedantic"],
                &["4 warning", "6 warning"],
            ),
        ];
        for (mode, flags, expected) in cases {
            let mut flags = flags.to_vec();
            flags.insert(0, "-std=c99");
            let heads = before
                .iter()
                .chain((mode == "--gcc-mode").then_some(&long_long));
            for head in heads {
                let mut reported = compile("other-pragmas", mode, &flags, &format!("{head}{CODE}"));
                reported.sort();
                assert_eq!(reported, expected, "{mode} {flags:?} {head}");
            }
        }
    }

    /// `-Wfatal-errors` stops GCC at the first error a pragma makes; Clang
    /// leaves such an error an error and goes on.
    #[test]
    fn fatal_errors_stops_gcc_alone() {
        let source = "\
#pragma GCC diagnostic error \"-Wundef\"
#if FIRST
#endif
#if SECOND
#endif
int x;
";
        let root = directory("fatal");
        fs::write(root.join("input.c"), source).unwrap();
        let gcc = run(
            &root,
            &[
                "--gcc-mode",
                "-Wfatal-errors",
                "-c",
                "-o",
                "output.o",
                "input.c",
            ],
        );
        assert_eq!(lines(&gcc), ["2 error"]);
        // GCC 14 names the option that stopped it.
        assert!(
            String::from_utf8_lossy(&gcc.stderr)
                .contains("compilation terminated due to -Wfatal-errors.\n")
        );
        assert_eq!(
            compile("fatal", "--clang-mode", &["-Wfatal-errors"], source),
            ["2 error", "4 error"]
        );
    }

    /// Clang's `-Wfatal-errors` makes fatal every error but one a pragma
    /// classified (`makeUserMapping` sets `NoErrorAsFatal` on a pragma's
    /// mapping), and its `fatal` names the option without `-Werror`. GCC 14
    /// ignores Clang's pragma and stops at its first error of every kind.
    /// Each stderr and status is Clang 23.1.5's or GCC 14's, byte for byte.
    #[test]
    fn fatal_errors_spare_what_a_pragma_made_an_error() {
        /// A case's name, flags and source, then Clang's and GCC's exit
        /// status and stderr.
        type Case<'a> = (
            &'a str,
            &'a [&'a str],
            &'a str,
            (i32, String),
            (i32, String),
        );
        const ERROR_PRAGMA: &str = "\
#pragma GCC diagnostic error \"-Wunused-variable\"
int f(void) { int a; return 0; }
int g(void) { int b; return 0; }
";
        const FATAL_PRAGMA: &str = "\
#pragma clang diagnostic fatal \"-Wunused-variable\"
int f(void) { int a; return 0; }
int g(void) { int b; return 0; }
";
        const UNUSED: &str = "\
int f(void) { int a; return 0; }
int g(void) { int b; return 0; }
";
        const UNDECLARED: &str = "\
int f(void) { return y; }
int g(void) { return z; }
";
        const CLANG_UNUSED: &str = "\
input.c:1:19: fatal error: unused variable 'a' [-Wunused-variable]
    1 | int f(void) { int a; return 0; }
      |                   ^
1 error generated.
";
        let gcc_unused = |which: &str| {
            format!(
                "\
input.c: In function 'f':
input.c:1:19: error: unused variable 'a' [-Werror=unused-variable]
    1 | int f(void) {{ int a; return 0; }}
      |                   ^
compilation terminated due to -Wfatal-errors.
cc1: {which} warnings being treated as errors
"
            )
        };
        let cases: [Case<'_>; 5] = [
            (
                "pragma error",
                &["-Wfatal-errors"],
                ERROR_PRAGMA,
                (
                    1,
                    "\
input.c:2:19: error: unused variable 'a' [-Werror,-Wunused-variable]
    2 | int f(void) { int a; return 0; }
      |                   ^
input.c:3:19: error: unused variable 'b' [-Werror,-Wunused-variable]
    3 | int g(void) { int b; return 0; }
      |                   ^
2 errors generated.
"
                    .to_owned(),
                ),
                (
                    1,
                    "\
input.c: In function 'f':
input.c:2:19: error: unused variable 'a' [-Werror=unused-variable]
    2 | int f(void) { int a; return 0; }
      |                   ^
compilation terminated due to -Wfatal-errors.
cc1: some warnings being treated as errors
"
                    .to_owned(),
                ),
            ),
            (
                "pragma fatal",
                &["-Wfatal-errors"],
                FATAL_PRAGMA,
                (
                    1,
                    "\
input.c:2:19: fatal error: unused variable 'a' [-Wunused-variable]
    2 | int f(void) { int a; return 0; }
      |                   ^
1 error generated.
"
                    .to_owned(),
                ),
                (0, String::new()),
            ),
            (
                "-Werror=",
                &["-Werror=unused-variable", "-Wfatal-errors"],
                UNUSED,
                (1, CLANG_UNUSED.to_owned()),
                (1, gcc_unused("some")),
            ),
            (
                "-Werror",
                &["-Wunused-variable", "-Werror", "-Wfatal-errors"],
                UNUSED,
                (1, CLANG_UNUSED.to_owned()),
                (1, gcc_unused("all")),
            ),
            (
                "error",
                &["-Wfatal-errors"],
                UNDECLARED,
                (
                    1,
                    "\
input.c:1:22: fatal error: use of undeclared identifier 'y'
    1 | int f(void) { return y; }
      |                      ^
1 error generated.
"
                    .to_owned(),
                ),
                (
                    1,
                    "\
input.c: In function 'f':
input.c:1:22: error: 'y' undeclared (first use in this function)
    1 | int f(void) { return y; }
      |                      ^
compilation terminated due to -Wfatal-errors.
"
                    .to_owned(),
                ),
            ),
        ];
        let root = directory("fatal-pragma-mapped");
        for (name, flags, source, clang, gcc) in cases {
            fs::write(root.join("input.c"), source).unwrap();
            for (mode, (status, stderr)) in [("--clang-mode", clang), ("--gcc-mode", gcc)] {
                let mut arguments = vec![mode];
                arguments.extend(flags);
                arguments.extend(["-c", "-o", "output.o", "input.c"]);
                let output = run(&root, &arguments);
                assert_eq!(
                    String::from_utf8_lossy(&output.stderr),
                    stderr,
                    "{name} {mode}"
                );
                assert_eq!(output.status.code(), Some(status), "{name} {mode}");
            }
        }
    }

    /// A pragma naming `-Wpedantic`, or Clang's `-Weverything`, maps the
    /// extension diagnostics, which belong to no group of their own, as it
    /// maps a group's: Clang's `-Wfatal-errors` leaves its `error` an error,
    /// though `-pedantic-errors` also made one, while its `fatal`, and
    /// `-pedantic-errors` alone or after a popped pragma, stop at the first.
    /// GCC 14 ignores Clang's pragma and stops at its first error. Each
    /// stderr and status is Clang 23.1.5's or GCC 14's, byte for byte.
    #[test]
    fn fatal_errors_spare_extension_errors_a_pedantic_pragma_made() {
        /// A case's name, flags and source, then Clang's and GCC's exit
        /// status and stderr.
        type Case<'a> = (&'a str, &'a [&'a str], String, (i32, String), (i32, String));
        const WARNINGS: &str = "#warning one\n#warning two\nint x;\n";
        const CLANG_ERRORS: &str = "\
input.c:2:2: error: #warning is a C23 extension [-Werror,-Wpedantic]
    2 | #warning one
      |  ^
input.c:2:2: warning: one [-W#warnings]
input.c:3:2: error: #warning is a C23 extension [-Werror,-Wpedantic]
    3 | #warning two
      |  ^
input.c:3:2: warning: two [-W#warnings]
2 warnings and 2 errors generated.
";
        const GCC_WARNINGS: &str = "\
input.c:2:2: warning: #warning one [-Wcpp]
    2 | #warning one
      |  ^~~~~~~
input.c:3:2: warning: #warning two [-Wcpp]
    3 | #warning two
      |  ^~~~~~~
";
        let gcc_error = |line: u32| {
            format!(
                "\
input.c:{line}:2: error: #warning before C23 is a GCC extension
    {line} | #warning one
      |  ^~~~~~~
compilation terminated due to -Wfatal-errors.
"
            )
        };
        let clang_fatal = |line: u32| {
            format!(
                "\
input.c:{line}:2: fatal error: #warning is a C23 extension [-Wpedantic]
    {line} | #warning one
      |  ^
1 error generated.
"
            )
        };
        let pragma = |class: &str| format!("#pragma clang diagnostic {class}\n{WARNINGS}");
        let cases: [Case<'_>; 6] = [
            (
                "pragma error",
                &["-Wfatal-errors"],
                pragma("error \"-Wpedantic\""),
                (1, CLANG_ERRORS.to_owned()),
                (0, GCC_WARNINGS.to_owned()),
            ),
            (
                "pragma error over -pedantic-errors",
                &["-pedantic-errors", "-Wfatal-errors"],
                pragma("error \"-Wpedantic\""),
                (1, CLANG_ERRORS.to_owned()),
                (1, gcc_error(2)),
            ),
            (
                "pragma error -Weverything",
                &["-Wfatal-errors"],
                "#pragma clang diagnostic error \"-Weverything\"\n#warning one\n#warning two\nint \
                 main(void) { return 0; }\n"
                    .to_owned(),
                (
                    1,
                    "\
input.c:2:2: error: #warning is a C23 extension [-Werror,-Wpedantic]
    2 | #warning one
      |  ^
input.c:2:2: error: one [-Werror,-W#warnings]
input.c:3:2: error: #warning is a C23 extension [-Werror,-Wpedantic]
    3 | #warning two
      |  ^
input.c:3:2: error: two [-Werror,-W#warnings]
4 errors generated.
"
                    .to_owned(),
                ),
                (0, GCC_WARNINGS.to_owned()),
            ),
            (
                "pragma fatal",
                &[],
                pragma("fatal \"-Wpedantic\""),
                (1, clang_fatal(2)),
                (0, GCC_WARNINGS.to_owned()),
            ),
            (
                "-pedantic-errors",
                &["-pedantic-errors", "-Wfatal-errors"],
                WARNINGS.to_owned(),
                (1, clang_fatal(1)),
                (1, gcc_error(1)),
            ),
            (
                "popped pragma",
                &["-pedantic-errors", "-Wfatal-errors"],
                format!(
                    "#pragma clang diagnostic push\n#pragma clang diagnostic error \
                     \"-Wpedantic\"\n#pragma clang diagnostic pop\n{WARNINGS}"
                ),
                (1, clang_fatal(4)),
                (1, gcc_error(4)),
            ),
        ];
        let root = directory("fatal-pedantic-mapped");
        for (name, flags, source, clang, gcc) in cases {
            fs::write(root.join("input.c"), source).unwrap();
            for (mode, (status, stderr)) in [("--clang-mode", clang), ("--gcc-mode", gcc)] {
                let mut arguments = vec![mode];
                arguments.extend(flags);
                arguments.extend(["-c", "-o", "output.o", "input.c"]);
                let output = run(&root, &arguments);
                assert_eq!(
                    String::from_utf8_lossy(&output.stderr),
                    stderr,
                    "{name} {mode}"
                );
                assert_eq!(output.status.code(), Some(status), "{name} {mode}");
            }
        }
    }

    /// [`fatal_errors_spare_extension_errors_a_pedantic_pragma_made`] along
    /// each path an extension diagnostic takes, which bcc words apart from
    /// Clang: an extension of a declaration (`int a[0]`), a semantic one, the
    /// parser's empty unit and plain `_Complex`, which only Clang's
    /// `-Weverything` reaches, and a label at the end of a block, which Clang
    /// warns of by default, outside `-Wpedantic`, so the pragma leaves the
    /// error `-pedantic-errors` made of it fatal. Each severity in order, the
    /// summary and the status are Clang 23.1.5's and GCC 14's.
    #[test]
    fn fatal_errors_spare_each_kind_of_pedantic_pragma_error() {
        /// A case's name, flags and source, then Clang's and GCC's exit
        /// status, severities and closing line.
        type Case<'a> = (
            &'a str,
            &'a [&'a str],
            &'a str,
            (i32, &'a [&'a str], &'a str),
            (i32, &'a [&'a str], &'a str),
        );
        const ZERO: &str = "\
#pragma clang diagnostic error \"-Wpedantic\"
int a[0];
int b[0];
";
        const TWO: &[&str] = &["error", "error"];
        const ONE: &[&str] = &["error"];
        const FATAL: &[&str] = &["fatal error"];
        const STOPPED: &str = "compilation terminated due to -Wfatal-errors.";
        const NONE: (i32, &[&str], &str) = (0, &[], "");
        let cases: [Case<'_>; 7] = [
            (
                "zero-length array",
                &["-Wfatal-errors"],
                ZERO,
                (1, TWO, "2 errors generated."),
                NONE,
            ),
            (
                "zero-length array, -pedantic-errors",
                &["-pedantic-errors", "-Wfatal-errors"],
                ZERO,
                (1, TWO, "2 errors generated."),
                (1, ONE, STOPPED),
            ),
            (
                "zero-length array, no pragma",
                &["-pedantic-errors", "-Wfatal-errors"],
                "int a[0];\nint b[0];\n",
                (1, FATAL, "1 error generated."),
                (1, ONE, STOPPED),
            ),
            (
                "void return",
                &["-Wfatal-errors"],
                "#pragma clang diagnostic error \"-Wpedantic\"\nvoid g(void);\nvoid f(void) { \
                 return g(); }\nvoid h(void) { return g(); }\n",
                (1, TWO, "2 errors generated."),
                NONE,
            ),
            (
                "empty unit",
                &["-Wfatal-errors"],
                "#pragma clang diagnostic error \"-Wpedantic\"\n",
                (1, ONE, "1 error generated."),
                NONE,
            ),
            (
                "plain _Complex",
                &["-Wfatal-errors"],
                "#pragma clang diagnostic error \"-Weverything\"\nextern _Complex x;\nextern \
                 _Complex y;\n",
                (1, TWO, "2 errors generated."),
                NONE,
            ),
            (
                "label at end",
                &["-pedantic-errors", "-Wfatal-errors"],
                "#pragma clang diagnostic error \"-Wpedantic\"\nvoid f(void) { l: }\nvoid g(void) \
                 { m: }\n",
                (1, FATAL, "1 error generated."),
                (1, ONE, STOPPED),
            ),
        ];
        let root = directory("fatal-pedantic-kinds");
        for (name, flags, source, clang, gcc) in cases {
            fs::write(root.join("input.c"), source).unwrap();
            for (mode, (status, severities, last)) in [("--clang-mode", clang), ("--gcc-mode", gcc)]
            {
                let mut arguments = vec![mode];
                arguments.extend(flags);
                arguments.extend(["-c", "-o", "output.o", "input.c"]);
                let output = run(&root, &arguments);
                let found: Vec<String> = lines(&output)
                    .iter()
                    .map(|line| line.split_once(' ').unwrap().1.to_owned())
                    .collect();
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert_eq!(found, severities, "{name} {mode}: {stderr}");
                assert_eq!(
                    stderr.lines().last().unwrap_or(""),
                    last,
                    "{name} {mode}: {stderr}"
                );
                assert_eq!(output.status.code(), Some(status), "{name} {mode}");
            }
        }
    }

    /// Clang's `-Weverything` holds the C23 extensions Clang warns of by
    /// default, outside `-Wpedantic`: a label at the end of a block and an
    /// unnamed parameter in a definition, which the parser and semantic
    /// analysis report apart. A pragma naming it maps them as it maps a
    /// group, so `-Wfatal-errors` leaves its `error` an error and its `fatal`
    /// stops at the first, and a pragma naming `-Wpedantic`, before it or
    /// after it, changes nothing of that. GCC 14 ignores Clang's pragmas.
    /// Each severity in order, the summary and the status are Clang 23.1.5's
    /// and GCC 14's (`None` where bcc's GCC personality already differs).
    #[test]
    fn everything_pragma_maps_the_c23_extensions_clang_warns_of() {
        /// A case's name, flags, pragmas and body, then Clang's and GCC's
        /// exit status, severities and closing line.
        type Case<'a> = (
            &'a str,
            &'a [&'a str],
            &'a [&'a str],
            &'a str,
            (i32, &'a [&'a str], &'a str),
            Option<(i32, &'a [&'a str], &'a str)>,
        );
        const LABELS: &str = "void f(void);\nvoid g(void);\nvoid f(void) { goto l; l: }\nvoid \
                              g(void) { goto m; m: }\n";
        const UNNAMED: &str = "void f(int);\nvoid g(int);\nvoid f(int) {}\nvoid g(int) {}\n";
        const ERROR: &str = "error \"-Weverything\"";
        const FATAL: &str = "fatal \"-Weverything\"";
        const ERRORS: (i32, &[&str], &str) = (1, &["error", "error"], "2 errors generated.");
        const STOPPED: (i32, &[&str], &str) = (1, &["fatal error"], "1 error generated.");
        const WARNINGS: (i32, &[&str], &str) =
            (0, &["warning", "warning"], "2 warnings generated.");
        const NONE: (i32, &[&str], &str) = (0, &[], "");
        let cases: [Case<'_>; 11] = [
            (
                "error",
                &["-Wfatal-errors"],
                &[ERROR],
                LABELS,
                ERRORS,
                Some(NONE),
            ),
            ("fatal", &[], &[FATAL], LABELS, STOPPED, Some(NONE)),
            (
                "error, then warning -Wpedantic",
                &["-Wfatal-errors"],
                &[ERROR, "warning \"-Wpedantic\""],
                LABELS,
                ERRORS,
                Some(NONE),
            ),
            (
                "warning -Wpedantic, then error",
                &["-Wfatal-errors"],
                &["warning \"-Wpedantic\"", ERROR],
                LABELS,
                ERRORS,
                Some(NONE),
            ),
            (
                "fatal, then ignored -Wpedantic",
                &[],
                &[FATAL, "ignored \"-Wpedantic\""],
                LABELS,
                STOPPED,
                Some(NONE),
            ),
            (
                "warning, then error -Wpedantic",
                &["-pedantic-errors", "-Wfatal-errors"],
                &["warning \"-Weverything\"", "error \"-Wpedantic\""],
                LABELS,
                WARNINGS,
                Some((
                    1,
                    &["error"],
                    "compilation terminated due to -Wfatal-errors.",
                )),
            ),
            (
                "warning -Wpedantic alone",
                &["-pedantic", "-Werror"],
                &["warning \"-Wpedantic\""],
                LABELS,
                ERRORS,
                None,
            ),
            (
                "unnamed: error, then ignored -Wpedantic",
                &["-Wfatal-errors"],
                &[ERROR, "ignored \"-Wpedantic\""],
                UNNAMED,
                ERRORS,
                None,
            ),
            ("unnamed: fatal", &[], &[FATAL], UNNAMED, STOPPED, None),
            (
                "unnamed: ignored",
                &[],
                &["ignored \"-Weverything\""],
                UNNAMED,
                NONE,
                None,
            ),
            ("unnamed: no pragma", &[], &[], UNNAMED, WARNINGS, None),
        ];
        let root = directory("everything-c23");
        for (name, flags, pragmas, body, clang, gcc) in cases {
            let mut source = String::new();
            for pragma in pragmas {
                source.push_str("#pragma clang diagnostic ");
                source.push_str(pragma);
                source.push('\n');
            }
            source.push_str(body);
            fs::write(root.join("input.c"), source).unwrap();
            for (mode, expected) in [("--clang-mode", Some(clang)), ("--gcc-mode", gcc)] {
                let Some((status, severities, last)) = expected else {
                    continue;
                };
                let mut arguments = vec![mode, "-std=c99"];
                arguments.extend(flags);
                arguments.extend(["-c", "-o", "output.o", "input.c"]);
                let output = run(&root, &arguments);
                let found: Vec<String> = lines(&output)
                    .iter()
                    .map(|line| line.split_once(' ').unwrap().1.to_owned())
                    .collect();
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert_eq!(found, severities, "{name} {mode}: {stderr}");
                assert_eq!(
                    stderr.lines().last().unwrap_or(""),
                    last,
                    "{name} {mode}: {stderr}"
                );
                assert_eq!(output.status.code(), Some(status), "{name} {mode}");
            }
        }
    }

    /// Clang's `__extension__` silences only the extension diagnostics Clang
    /// does not report by default (`DiagnosticIDs::getDiagnosticSeverity`),
    /// so the C23 extensions it warns of by default stay reported inside one:
    /// an unnamed parameter, a label before a declaration and at the end of a
    /// block in an `__extension__` definition, and a message-less
    /// `_Static_assert` after `__extension__`. GCC 14's `__extension__`
    /// silences them, as it files them under `-Wpedantic`. Each line and
    /// severity in order, the summary and the status are Clang 23.1.5's,
    /// which bcc's own command line follows too, and GCC 14's (`None` where
    /// GCC rejects the flags, or where bcc's GCC personality already warns of
    /// an unnamed parameter without `-pedantic`).
    #[test]
    fn extension_keyword_leaves_the_c23_extensions_clang_warns_of() {
        /// A case's name, flags and pragmas, then Clang's and GCC's exit
        /// status, `line severity` list and closing line.
        type Case<'a> = (
            &'a str,
            &'a [&'a str],
            &'a [&'a str],
            (i32, &'a [&'a str], &'a str),
            Option<(i32, &'a [&'a str], &'a str)>,
        );
        const BODY: &str = "\
void f(int);
void g(void);
__extension__ void f(int) {}
__extension__ void g(void) { goto l; l: int x; (void)x; goto m; m: }
__extension__ _Static_assert(1);
";
        const SILENT: (i32, &[&str], &str) = (0, &[], "");
        let cases: [Case<'_>; 4] = [
            // The reviewer's reproducer: a `-Wpedantic` pragma after one
            // naming `-Weverything` leaves the four as that one set them.
            (
                "error -Weverything, then ignored -Wpedantic",
                &["-Werror"],
                &["error \"-Weverything\"", "ignored \"-Wpedantic\""],
                (
                    1,
                    &["5 error", "6 error", "6 error", "7 error"],
                    "4 errors generated.",
                ),
                None,
            ),
            (
                "-pedantic",
                &["-pedantic"],
                &[],
                (
                    0,
                    &["3 warning", "4 warning", "4 warning", "5 warning"],
                    "4 warnings generated.",
                ),
                Some(SILENT),
            ),
            (
                "-pedantic-errors",
                &["-pedantic-errors"],
                &[],
                (
                    1,
                    &["3 error", "4 error", "4 error", "5 error"],
                    "4 errors generated.",
                ),
                Some(SILENT),
            ),
            (
                "-Weverything",
                &["-Weverything", "-Wno-unknown-warning-option"],
                &[],
                (
                    0,
                    &["3 warning", "4 warning", "4 warning", "5 warning"],
                    "4 warnings generated.",
                ),
                None,
            ),
        ];
        let root = directory("extension-c23");
        for (name, flags, pragmas, clang, gcc) in cases {
            let mut source = String::new();
            for pragma in pragmas {
                source.push_str("#pragma clang diagnostic ");
                source.push_str(pragma);
                source.push('\n');
            }
            source.push_str(BODY);
            fs::write(root.join("input.c"), source).unwrap();
            for (mode, expected) in [
                (Some("--clang-mode"), Some(clang)),
                (Some("--gcc-mode"), gcc),
                (None, Some(clang)),
            ] {
                let Some((status, severities, last)) = expected else {
                    continue;
                };
                let mut arguments: Vec<&str> = mode.into_iter().collect();
                arguments.push("-std=c99");
                arguments.extend(flags);
                arguments.extend(["-c", "-o", "output.o", "input.c"]);
                let output = run(&root, &arguments);
                let mode = mode.unwrap_or("bcc");
                let found = if mode == "bcc" {
                    own_lines(&output)
                } else {
                    lines(&output)
                };
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert_eq!(found, severities, "{name} {mode}: {stderr}");
                assert!(
                    stderr
                        .lines()
                        .all(|line| !line.contains("parameter requires a name")),
                    "{name} {mode}: {stderr}"
                );
                assert_eq!(
                    stderr.lines().last().unwrap_or(""),
                    last,
                    "{name} {mode}: {stderr}"
                );
                assert_eq!(output.status.code(), Some(status), "{name} {mode}");
            }
        }
    }

    /// Clang's `-Wpedantic` does not hold the four C23 extensions it warns of
    /// by default (`InferPedantic` in `ClangDiagnosticsEmitter.cpp` takes in
    /// only extensions that are off by default), so an `error` or `fatal`
    /// pragma naming it leaves them warnings, inside `__extension__` or not,
    /// and only `-Werror` or `-pedantic-errors` makes them errors. GCC files
    /// them under `-Wpedantic`, which its own pragma makes errors outside
    /// `__extension__`. Each line and severity in order, the closing line and
    /// the status are Clang 23.1.5's, which bcc's own command line follows,
    /// and the severities and status are GCC 14's (which ignores Clang's
    /// pragma, where bcc's GCC personality already warns of an unnamed
    /// parameter without `-pedantic`).
    #[test]
    fn pedantic_error_pragmas_leave_the_c23_extensions_clang_warns_of_warnings() {
        const PLAIN: &str = "\
void f(int);
void g(void);
void f(int) {}
void g(void) { goto l; l: int x; (void)x; goto m; m: }
_Static_assert(1);
";
        const EXTENSION: &str = "\
void f(int);
void g(void);
__extension__ void f(int) {}
__extension__ void g(void) { goto l; l: int x; (void)x; goto m; m: }
__extension__ _Static_assert(1);
";
        const WARNINGS: &[&str] = &["4 warning", "5 warning", "5 warning", "6 warning"];
        const ERRORS: &[&str] = &["4 error", "5 error", "5 error", "6 error"];
        let root = directory("pedantic-error-c23");
        for (body, extension) in [(PLAIN, false), (EXTENSION, true)] {
            for pragma in [
                "clang diagnostic error",
                "clang diagnostic fatal",
                "GCC diagnostic error",
            ] {
                fs::write(
                    root.join("input.c"),
                    format!("#pragma {pragma} \"-Wpedantic\"\n{body}"),
                )
                .unwrap();
                for flags in [&[][..], &["-Werror"], &["-pedantic-errors"]] {
                    let clang = if flags.is_empty() {
                        (0, WARNINGS, "4 warnings generated.")
                    } else {
                        (1, ERRORS, "4 errors generated.")
                    };
                    let gcc = match (pragma.starts_with("GCC"), extension) {
                        | (true, false) => Some((1, ERRORS)),
                        | (true, true) => Some((0, &[][..])),
                        | (false, _) => None,
                    };
                    for mode in [Some("--clang-mode"), None, Some("--gcc-mode")] {
                        let (status, severities, last) = match mode {
                            | Some("--gcc-mode") => {
                                let Some((status, severities)) = gcc else {
                                    continue;
                                };
                                (status, severities, None)
                            },
                            | _ => (clang.0, clang.1, Some(clang.2)),
                        };
                        let mut arguments: Vec<&str> = mode.into_iter().collect();
                        arguments.push("-std=c17");
                        arguments.extend(flags);
                        arguments.extend(["-c", "-o", "output.o", "input.c"]);
                        let output = run(&root, &arguments);
                        let name = format!(
                            "{pragma} {flags:?} {} {}",
                            mode.unwrap_or("bcc"),
                            if extension { "__extension__" } else { "plain" }
                        );
                        let found = if mode.is_none() {
                            own_lines(&output)
                        } else {
                            lines(&output)
                        };
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        assert_eq!(found, severities, "{name}: {stderr}");
                        if let Some(last) = last {
                            assert_eq!(
                                stderr.lines().last().unwrap_or(""),
                                last,
                                "{name}: {stderr}"
                            );
                        }
                        assert_eq!(output.status.code(), Some(status), "{name}");
                    }
                }
            }
        }
    }

    /// `-E` keeps each pragma, `_Pragma` operators as lines, and compiling its
    /// text keeps their effect, around macros expanded in that text.
    #[test]
    fn preprocessed_text_keeps_the_pragmas_and_their_effect() {
        let source = "\
#define QUIET(x) _Pragma(\"GCC diagnostic push\") _Pragma(\"GCC diagnostic ignored \
                      \\\"-Wint-conversion\\\"\") x _Pragma(\"GCC diagnostic pop\")
QUIET(char *a = 1;)
#pragma GCC diagnostic warning \"-Wint-conversion\"
char *b = 2;
#pragma GCC diagnostic ignored \"-Wint-conversion\"
char *c = 3;
";
        for mode in MODES {
            let root = directory(&format!("text{}", &mode[2..]));
            fs::write(root.join("input.c"), source).unwrap();
            let direct = run(&root, &[mode, "-c", "-o", "output.o", "input.c"]);
            let text = run(&root, &[mode, "-E", "-o", "input.i", "input.c"]);
            assert!(text.status.success(), "{mode}");
            let written = fs::read_to_string(root.join("input.i")).unwrap();
            assert!(
                written.contains("#pragma GCC diagnostic ignored \"-Wint-conversion\""),
                "{mode}: {written}"
            );
            assert!(
                written.contains("#pragma GCC diagnostic pop"),
                "{mode}: {written}"
            );
            let round_trip = run(&root, &[mode, "-c", "-o", "output.o", "input.i"]);
            assert_eq!(lines(&direct), lines(&round_trip), "{mode}: {written}");
            assert_eq!(lines(&direct).len(), 1, "{mode}");
        }
    }

    /// A preprocessor warning read before the pragma that follows it keeps
    /// the setting it was reported under, under `-E` as well.
    #[test]
    fn preprocessor_warnings_read_the_setting_where_they_arise() {
        let source = "\
#if BEFORE
#endif
#pragma GCC diagnostic ignored \"-Wundef\"
#if QUIET
#endif
int x;
";
        for mode in MODES {
            assert_eq!(
                compile("arise", mode, &["-Wundef"], source),
                ["1 warning"],
                "{mode}"
            );
            let root = directory(&format!("arise-e{}", &mode[2..]));
            fs::write(root.join("input.c"), source).unwrap();
            let text = run(&root, &[mode, "-E", "-Wundef", "-o", "input.i", "input.c"]);
            assert_eq!(lines(&text), ["1 warning"], "{mode}");
        }
    }

    /// GCC's `-Wall` holds `-Wmain`, which `error` and `warning` reach, while
    /// its `ignored "-Wall"` changes nothing; Clang's does not hold it.
    /// `-Waddress` names what bcc files as `-Wpointer-bool-conversion`, in a
    /// pragma as on the command line. Both references were asked.
    #[test]
    fn a_pragma_naming_address_reaches_the_truth_warning() {
        const USE: &str = "int g;\nint f(void) { return !!&g; }\n";
        for mode in ["--gcc-mode", "--clang-mode"] {
            for (class, flags, expected) in [
                ("ignored", &["-Wall"][..], &[][..]),
                ("ignored", &["-Wall", "-Werror"][..], &[][..]),
                ("warning", &["-Wall", "-Werror"][..], &["3 warning"][..]),
                ("error", &["-Wall"][..], &["3 error"][..]),
            ] {
                let source = format!("#pragma GCC diagnostic {class} \"-Waddress\"\n{USE}");
                assert_eq!(
                    compile("address_pragma", mode, flags, &source),
                    expected,
                    "{mode} {class}"
                );
            }
        }
        // With no option, the pragma alone turns GCC's on.
        let source = format!("#pragma GCC diagnostic warning \"-Waddress\"\n{USE}");
        assert_eq!(
            compile("address_pragma_alone", "--gcc-mode", &[], &source),
            ["3 warning"]
        );
    }

    #[test]
    fn a_pragma_naming_wall_reaches_main_under_gcc() {
        let source = |kind: &str| {
            format!("#pragma GCC diagnostic {kind} \"-Wall\"\nchar main(void) {{ return 0; }}\n")
        };
        let gcc = |flags: &[&str], kind: &str| compile("wall", "--gcc-mode", flags, &source(kind));
        assert_eq!(gcc(&[], "error"), ["2 error"]);
        assert_eq!(gcc(&[], "warning"), ["2 warning"]);
        assert_eq!(gcc(&[], "ignored"), [""; 0]);
        assert_eq!(gcc(&["-Wall"], "ignored"), ["2 warning"]);
        assert_eq!(
            compile("wall", "--clang-mode", &[], &source("error")),
            ["2 warning"]
        );
    }

    /// A warning lowering reports, after the whole unit is analyzed, reads
    /// the settings where the call is.
    #[test]
    fn a_pragma_governs_a_call_warning_from_lowering() {
        let source = "\
__attribute__((warning(\"careful\"))) void careful(void);
void loud(void) { careful(); }
#pragma GCC diagnostic ignored \"-Wattribute-warning\"
void quiet(void) { careful(); }
#pragma GCC diagnostic error \"-Wattribute-warning\"
void promoted(void) { careful(); }
";
        for mode in MODES {
            assert_eq!(
                compile("call", mode, &[], source),
                ["2 warning", "6 error"],
                "{mode}"
            );
        }
    }

    /// What `-E` makes of a `_Pragma` is what it makes of the directive: the
    /// string's operand is a string there too, and the pragma takes effect.
    #[test]
    fn a_pragma_operator_is_read_under_preprocessing() {
        let quoted = "_Pragma(\"GCC diagnostic warning \\\"-Wundef\\\"\")\nint x;\n";
        let in_macro = "#define Q(x) _Pragma(#x)\nQ(GCC diagnostic warning \"-Wundef\")\nint x;\n";
        for mode in MODES {
            for (name, source) in [("quoted", quoted), ("macro", in_macro)] {
                let root = directory(&format!("operator-{name}{}", &mode[2..]));
                fs::write(root.join("input.c"), source).unwrap();
                let text = run(&root, &[mode, "-E", "-Werror", "-o", "input.i", "input.c"]);
                let stderr = String::from_utf8_lossy(&text.stderr);
                assert!(text.status.success(), "{mode} {name}: {stderr}");
                assert_eq!(stderr, "", "{mode} {name}");
                let written = fs::read_to_string(root.join("input.i")).unwrap();
                assert!(
                    written.contains("#pragma GCC diagnostic warning \"-Wundef\""),
                    "{mode} {name}: {written}"
                );
            }
            let root = directory(&format!("operator-applies{}", &mode[2..]));
            let source =
                "_Pragma(\"GCC diagnostic error \\\"-Wundef\\\"\")\n#if X\n#endif\nint x;\n";
            fs::write(root.join("input.c"), source).unwrap();
            let text = run(&root, &[mode, "-E", "-o", "input.i", "input.c"]);
            assert_eq!(lines(&text), ["2 error"], "{mode}");
        }
    }

    /// Flags, the pragma's kind, then what GCC and Clang report.
    type Case<'a> = (&'a [&'a str], &'a str, &'a [&'a str], &'a [&'a str]);

    /// GCC files plain `_Complex` under `-Wpedantic`, so a pragma naming that
    /// option governs it by the settings at its token. Clang's has no group,
    /// so only the command line does.
    #[test]
    fn plain_complex_reads_the_settings_at_its_token() {
        let source =
            |kind: &str| format!("#pragma GCC diagnostic {kind} \"-Wpedantic\"\n_Complex plain;\n");
        let cases: [Case<'_>; 10] = [
            (&["-pedantic"], "ignored", &[], &["2 warning"]),
            (&["-pedantic-errors"], "ignored", &[], &["2 error"]),
            (&["-pedantic", "-Werror"], "ignored", &[], &["2 error"]),
            (&["-Werror=pedantic"], "ignored", &[], &["2 warning"]),
            (&[], "warning", &["2 warning"], &["2 warning"]),
            (
                &["-pedantic-errors"],
                "warning",
                &["2 warning"],
                &["2 error"],
            ),
            (
                &["-pedantic", "-Werror"],
                "warning",
                &["2 warning"],
                &["2 error"],
            ),
            (&[], "error", &["2 error"], &["2 warning"]),
            (&["-pedantic"], "error", &["2 error"], &["2 warning"]),
            (&["-Werror"], "error", &["2 error"], &["2 error"]),
        ];
        for (flags, kind, gcc, clang) in cases {
            let label = format!("{flags:?} {kind}");
            let run = |mode| compile("complex", mode, flags, &source(kind));
            assert_eq!(run("--gcc-mode"), gcc, "gcc {label}");
            assert_eq!(run("--clang-mode"), clang, "clang {label}");
        }
        // Each token has the settings in force where it stands.
        let sequence = "\
_Complex a;
#pragma GCC diagnostic error \"-Wpedantic\"
_Complex b;
#pragma GCC diagnostic ignored \"-Wpedantic\"
_Complex c;
#pragma GCC diagnostic warning \"-Wpedantic\"
_Complex d;
";
        assert_eq!(
            compile("complex-seq", "--gcc-mode", &["-pedantic"], sequence),
            ["1 warning", "3 error", "7 warning"]
        );
    }

    /// The empty-unit diagnostic takes its severity from the settings at the
    /// end of the unit, which `-Werror` does not overrule when it is reported.
    /// Clang puts it on the file's last new-line, and bcc just past that, with
    /// a pragma or without, so this reads the severity alone.
    #[test]
    fn the_empty_unit_diagnostic_reads_the_settings_at_its_end() {
        let severities = |flags: &[&str], kind: &str| -> Vec<String> {
            let source = format!("#pragma clang diagnostic {kind} \"-Wpedantic\"\n");
            compile("empty", "--clang-mode", flags, &source)
                .iter()
                .map(|line| line.split_once(' ').unwrap().1.to_string())
                .collect()
        };
        for flags in [
            &["-pedantic"][..],
            &["-pedantic-errors"],
            &["-pedantic", "-Werror"],
        ] {
            assert_eq!(severities(flags, "ignored"), [""; 0], "{flags:?}");
            assert_eq!(severities(flags, "warning"), ["warning"], "{flags:?}");
            assert_eq!(severities(flags, "error"), ["error"], "{flags:?}");
        }
        assert_eq!(severities(&[], "warning"), ["warning"]);
        assert_eq!(severities(&["-Werror"], "warning"), ["warning"]);
        assert_eq!(severities(&[], "error"), ["error"]);
        // GCC's parser sees its pragma, so that unit is not empty.
        let source = "#pragma GCC diagnostic warning \"-Wpedantic\"\n";
        assert_eq!(
            compile("empty-gcc", "--gcc-mode", &["-pedantic-errors"], source),
            [""; 0]
        );
    }

    /// `__extension__` silences what a pragma made a warning, and the
    /// diagnostics it does not cover stay.
    #[test]
    fn extension_suppresses_classified_diagnostics() {
        let quiet = "#pragma GCC diagnostic warning \"-Wpedantic\"\n__extension__ __int128 x;\n";
        for mode in MODES {
            for flags in [&["-pedantic"][..], &["-pedantic-errors"], &["-Werror"]] {
                assert_eq!(
                    compile("suppress", mode, flags, quiet),
                    [""; 0],
                    "{mode} {flags:?}"
                );
            }
        }
        let statement = "\
#pragma GCC diagnostic warning \"-Wpedantic\"
int f(void) { return __extension__ ({ 1; }); }
int g(void) { return ({ 1; }); }
";
        for mode in MODES {
            assert_eq!(
                compile("suppress-kept", mode, &["-pedantic-errors"], statement),
                ["3 warning"],
                "{mode}"
            );
        }
    }

    /// A `$` in a written `<...>` header name forms no token, so the extension
    /// diagnostic lexing it drew goes, classified or not. C99 §6.4.7p1.
    #[test]
    fn a_header_name_withdraws_classified_extensions() {
        let root = directory("header-name");
        fs::write(root.join("$.h"), "int from_header;\n").unwrap();
        let source = "#pragma GCC diagnostic warning \"-Wpedantic\"\n#include <$.h>\n";
        fs::write(root.join("input.c"), source).unwrap();
        for mode in MODES {
            let output = run(
                &root,
                &[
                    mode,
                    "-pedantic-errors",
                    "-I.",
                    "-c",
                    "-o",
                    "output.o",
                    "input.c",
                ],
            );
            assert_eq!(lines(&output), [""; 0], "{mode}");
        }
    }

    /// A pragma's classification does not hide a lexer diagnostic from the
    /// code that withdraws or replaces it.
    #[test]
    fn lexer_diagnostics_are_found_inside_a_classification() {
        for mode in MODES {
            // A `"..."` header name ending in a backslash is no unclosed
            // string.
            let header = "#include \"a\\\"\nint x;\n";
            let pragma = "#pragma GCC diagnostic warning \"-Wundef\"\n";
            let without = compile("quote", mode, &[], header);
            let with = compile("quote", mode, &[], &format!("{pragma}{header}"));
            assert_eq!(with.len(), without.len(), "{mode}: {with:?} {without:?}");
            // Clang turns a raw byte's warning into the error of the prefixed
            // literal it joins, whatever the pragmas in force.
            let joined = b"const char *a = L\"x\" \"\xff\";\n";
            let without = compile_bytes("joined", mode, &[], joined);
            let with = compile_bytes(
                "joined",
                mode,
                &[],
                &[pragma.as_bytes(), joined.as_slice()].concat(),
            );
            let shifted: Vec<_> = without
                .iter()
                .map(|line| line.replacen('1', "2", 1))
                .collect();
            assert_eq!(with, shifted, "{mode}");
        }
    }

    /// Neither compiler files these under `-Wpedantic`, so a pragma naming it
    /// leaves what `-pedantic-errors` makes of them, and adds nothing.
    #[test]
    fn a_pedantic_pragma_stops_at_what_the_option_holds() {
        let bodies = [
            ("member", "struct s { int a; int; };\n", 2),
            ("redefined", "#define X 1\n#define X 2\nint x;\n", 3),
        ];
        // Clang's `-Wvariadic-macros`, a warning without any option.
        let optional = |kind: &str| {
            format!(
                "#pragma clang diagnostic {kind} \"-Wpedantic\"\n#define M __VA_OPT__\nint x;\n"
            )
        };
        for kind in ["ignored", "warning"] {
            assert_eq!(
                compile(
                    "va-opt",
                    "--clang-mode",
                    &["-pedantic-errors"],
                    &optional(kind)
                ),
                ["2 error"],
                "{kind}"
            );
        }
        assert_eq!(
            compile("va-opt", "--clang-mode", &[], &optional("error")),
            ["2 warning"]
        );
        for mode in MODES {
            for (name, body, line) in bodies {
                let source =
                    |kind: &str| format!("#pragma GCC diagnostic {kind} \"-Wpedantic\"\n{body}");
                let warning = format!("{line} warning");
                let error = format!("{line} error");
                for kind in ["ignored", "warning"] {
                    assert_eq!(
                        compile(name, mode, &["-pedantic-errors"], &source(kind)),
                        [error.as_str()],
                        "{mode} {name} {kind}"
                    );
                }
                assert_eq!(
                    compile(name, mode, &[], &source("error")),
                    [warning.as_str()],
                    "{mode} {name}"
                );
            }
        }
    }

    /// Clang files `#line 0` and a stray `__VA_ARGS__` under `-Wpedantic`, so
    /// a pragma governs them; GCC's can only turn on its preprocessor's check
    /// of `#line`, which stays a warning that `-Werror` promotes.
    #[test]
    fn preprocessor_pedantic_diagnostics_read_the_settings_where_they_arise() {
        let line_zero =
            |kind: &str| format!("#pragma GCC diagnostic {kind} \"-Wpedantic\"\n#line 0\nint x;\n");
        let variadic = |kind: &str| {
            format!("#pragma GCC diagnostic {kind} \"-Wpedantic\"\n#define M __VA_ARGS__\nint x;\n")
        };
        for source in [line_zero, variadic] {
            let clang = |flags: &[&str], kind: &str| {
                compile("clang-pp", "--clang-mode", flags, &source(kind))
            };
            assert_eq!(clang(&["-pedantic"], "ignored"), [""; 0]);
            assert_eq!(clang(&["-pedantic-errors"], "ignored"), [""; 0]);
            assert_eq!(clang(&[], "warning"), ["2 warning"]);
            assert_eq!(clang(&["-pedantic-errors"], "warning"), ["2 warning"]);
            assert_eq!(clang(&["-pedantic", "-Werror"], "warning"), ["2 warning"]);
            assert_eq!(clang(&[], "error"), ["2 error"]);
        }
        let gcc =
            |flags: &[&str], kind: &str| compile("gcc-pp", "--gcc-mode", flags, &line_zero(kind));
        assert_eq!(gcc(&["-pedantic"], "ignored"), ["2 warning"]);
        assert_eq!(gcc(&[], "warning"), ["2 warning"]);
        assert_eq!(gcc(&["-Werror"], "warning"), ["2 error"]);
        assert_eq!(gcc(&[], "error"), ["2 warning"]);
    }

    /// A group inside `-Wpedantic` follows a pragma naming that option, past
    /// `-Werror` too.
    #[test]
    fn a_pedantic_pragma_reaches_the_groups_it_holds() {
        let source = "#pragma clang diagnostic warning \"-Wpedantic\"\nvoid *p;\nint f(void) { \
                      return (char *)0 + 1 == p; }\n";
        assert_eq!(
            compile("child", "--clang-mode", &["-Werror"], source),
            ["3 warning"]
        );
        // And a pragma naming the group, whose diagnostic has no entry of its
        // own in `TranslationError::group`.
        let named = "#pragma clang diagnostic warning \"-Wgnu-null-pointer-arithmetic\"\nvoid \
                     *p;\nint f(void) { return (char *)0 + 1 == p; }\n";
        assert_eq!(
            compile("child-named", "--clang-mode", &["-Werror"], named),
            ["3 warning"]
        );
    }

    /// `cl` applies the warning numbers bcc gives its warnings, and reads no
    /// other compiler's diagnostic pragma.
    /// Clang's `-Weverything` holds `-Wpedantic` and reaches the plain
    /// `_Complex` warning, which has no other group.
    #[test]
    fn everything_reaches_what_no_other_group_does() {
        let severity = |name: &str, class: &str, flags: &[&str], body: &str| {
            let source = format!("#pragma clang diagnostic {class} \"-Weverything\"\n{body}");
            compile(name, "--clang-mode", flags, &source)
        };
        assert_eq!(
            severity(
                "every-ignored",
                "ignored",
                &["-pedantic-errors"],
                "_Complex x;\n"
            ),
            Vec::<String>::new()
        );
        for flags in [&["-pedantic-errors"][..], &["-pedantic", "-Werror"]] {
            let reported = severity("every-warning", "warning", flags, "_Complex x;\n");
            assert_eq!(reported.len(), 1, "{flags:?}: {reported:?}");
            assert!(reported[0].contains("warning"), "{flags:?}: {reported:?}");
        }
        let reported = severity("every-error", "error", &[], "_Complex x;\n");
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].contains("error"), "{reported:?}");
        let reported = severity("every-empty", "warning", &["-pedantic", "-Werror"], "");
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].contains("warning"), "{reported:?}");
    }

    #[test]
    fn cl_applies_warning_numbers() {
        let source = "\
#pragma warning(push, 3)
#pragma warning(error: 4013)
int loud(void) { return promoted(); }
#pragma warning(disable: 4013; error: 4047)
int quiet(void) { return disabled(); }
#pragma warning(pop)
#pragma warning(error: 4013)
int again(void) { return promoted_again(); }
#pragma GCC diagnostic ignored \"-Wimplicit-function-declaration\"
int still(void) { return promoted_still(); }
#pragma warning(bogus)
";
        let root = directory("cl");
        fs::write(root.join("input.c"), source).unwrap();
        let output = run(&root, &["--msvc-mode", "-c", "-Fooutput.obj", "input.c"]);
        let text = String::from_utf8_lossy(&output.stdout);
        let reported: Vec<_> = text
            .lines()
            .chain(String::from_utf8_lossy(&output.stderr).lines())
            .filter(|line| line.contains("error C4013"))
            .map(ToString::to_string)
            .collect();
        assert_eq!(reported.len(), 3, "{reported:?}");
        assert!(reported[0].contains("(3)"), "{reported:?}");
        assert!(reported[1].contains("(8)"), "{reported:?}");
        assert!(reported[2].contains("(10)"), "{reported:?}");
    }

    /// One program under diagnostic pragmas, with what each compiler reports:
    /// each `line severity` read from GCC 14.2 and Clang 23.1.
    struct Reading {
        source: &'static str,
        flags:  &'static [&'static str],
        gcc:    &'static [&'static str],
        clang:  &'static [&'static str],
    }

    fn assert_readings(name: &str, readings: &[Reading]) {
        for reading in readings {
            for (mode, expected) in [("--gcc-mode", reading.gcc), ("--clang-mode", reading.clang)] {
                // The reference compilers report these in another order.
                let mut reported = compile(name, mode, reading.flags, reading.source);
                reported.sort_unstable();
                let mut expected = expected.to_vec();
                expected.sort_unstable();
                assert_eq!(
                    reported, expected,
                    "{mode} {:?}\n{}",
                    reading.flags, reading.source
                );
            }
        }
    }

    /// The unused warnings wait for the end of a scope or of the unit, and each
    /// compiler asks the settings at its own place: Clang at the entity, and
    /// GCC there too except for an unused variable and a label, whose settings
    /// it reads at the end of their scope. Pragmas also turn these warnings on
    /// when the command line leaves them off.
    #[test]
    fn unused_warnings_read_the_settings_each_compiler_reads() {
        assert_readings("unused-readings", UNUSED_READINGS);
    }

    /// `-Wsign-compare` and `-Wmissing-field-initializers` read their settings
    /// at the operator or initializer in both compilers, though Clang waits
    /// for the end of the function to know the comparison can run. GCC rejects
    /// a pragma inside an expression or an initializer.
    #[test]
    fn comparison_and_field_warnings_read_the_settings_each_compiler_reads() {
        assert_readings("extra-readings", COMPARE_READINGS);
    }

    /// Clang reads a comparison's settings at the operator and a missing
    /// field's at the closing brace, which pragmas inside them can tell.
    #[test]
    fn clang_reads_inside_a_comparison_and_an_initializer() {
        let ignored = "#pragma GCC diagnostic ignored \"-Wsign-compare\"\n";
        let flags = ["-Wall", "-Wextra"];
        let header = "int f(int a, unsigned b) {\n  return a";
        let before_operator = format!("{header}\n{ignored}  < b;\n}}\n");
        let after_operator = format!("{header} <\n{ignored}  b;\n}}\n");
        for (source, expected) in [
            (before_operator.as_str(), &[][..]),
            (after_operator.as_str(), &["2 warning"][..]),
        ] {
            let reported = compile("clang-inside", "--clang-mode", &flags, source);
            assert_eq!(reported, expected, "{source}");
        }
        let ignored = "#pragma GCC diagnostic ignored \"-Wmissing-field-initializers\"\n";
        let header = "struct S { int a; int b; };\nstruct S s = {\n  1\n";
        let before_brace = format!("{header}{ignored}}};\n");
        let reported = compile("clang-inside", "--clang-mode", &flags, &before_brace);
        assert!(reported.is_empty(), "{reported:?}");
    }

    const COMPARE_READINGS: &[Reading] = &[
        // A comparison reads at the operator in both, though Clang waits for
        // the end of the function.
        Reading {
            source: "\
int f(int a, unsigned b) {
  return a < b;
#pragma GCC diagnostic ignored \"-Wsign-compare\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
int f(int a, unsigned b) {
  return a < b;
#pragma GCC diagnostic error \"-Wsign-compare\"
}
",
            flags:  &[],
            gcc:    &[],
            clang:  &[],
        },
        Reading {
            source: "\
int f(int a, unsigned b) {
  return a < b;
}
#pragma GCC diagnostic ignored \"-Wsign-compare\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic ignored \"-Wsign-compare\"
  return a < b;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic error \"-Wsign-compare\"
  return a < b;
}
",
            flags:  &[],
            gcc:    &["3 error"],
            clang:  &["3 error"],
        },
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic warning \"-Wsign-compare\"
  return a < b;
}
",
            flags:  &["-Wall", "-Wextra", "-Werror"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic warning \"-Wsign-compare\"
  return a < b;
#pragma GCC diagnostic ignored \"-Wsign-compare\"
}
",
            flags:  &["-Wno-sign-compare"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // Around the statement only.
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wsign-compare\"
  return a < b;
#pragma GCC diagnostic pop
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // A macro around the statement.
        Reading {
            source: "\
#define QUIET(...) _Pragma(\"GCC diagnostic push\") _Pragma(\"GCC diagnostic ignored \
                     \\\"-Wsign-compare\\\"\") __VA_ARGS__ _Pragma(\"GCC diagnostic pop\")
int f(int a, unsigned b) {
  QUIET(return a < b;)
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // A condition is read before its body.
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic warning \"-Wsign-compare\"
  if (a < b)
#pragma GCC diagnostic ignored \"-Wsign-compare\"
    return 1;
  return 0;
}
",
            flags:  &[],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
void f(unsigned b) {
#pragma GCC diagnostic warning \"-Wsign-compare\"
  for (int i = 0; i < b; i++)
#pragma GCC diagnostic ignored \"-Wsign-compare\"
    ;
}
",
            flags:  &[],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // Unreachable: Clang never reports it.
        Reading {
            source: "\
int f(int a, unsigned b) {
  return 0;
#pragma GCC diagnostic error \"-Wsign-compare\"
  return a < b;
}
",
            flags:  &[],
            gcc:    &["4 error"],
            clang:  &[],
        },
        // GCC's `?:` reads at the operand it converts.
        Reading {
            source: "\
unsigned f(int c, int a, unsigned b) {
#pragma GCC diagnostic error \"-Wsign-compare\"
  return c ? a : b;
}
",
            flags:  &[],
            gcc:    &["3 error"],
            clang:  &[],
        },
        Reading {
            source: "\
unsigned f(int c, int a, unsigned b) {
#pragma GCC diagnostic ignored \"-Wsign-compare\"
  return c ? a : b;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        Reading {
            source: "\
unsigned f(int c, int a, unsigned b) {
  return c ? a : b;
#pragma GCC diagnostic ignored \"-Wsign-compare\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &[],
        },
        // `-w` silences what a pragma turned on.
        Reading {
            source: "\
int f(int a, unsigned b) {
#pragma GCC diagnostic error \"-Wsign-compare\"
  return a < b;
}
",
            flags:  &["-w"],
            gcc:    &[],
            clang:  &[],
        },
        // `-Wextra` in a pragma holds it, unlike `-Wall` and `-Wunused`.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wextra\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &[],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wextra\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &[],
            gcc:    &["3 error"],
            clang:  &["3 error"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wextra\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &["-Wall", "-Wextra", "-Werror"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // GCC's `ignored` says nothing about what it holds.
        Reading {
            source: "\
#pragma GCC diagnostic ignored \"-Wextra\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &[],
        },
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wall\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &[],
            gcc:    &[],
            clang:  &[],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wall\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wunused\"
int f(int a, unsigned b) {
  return a < b;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // A missing field reads at the initializer, not at the end of the unit.
        Reading {
            source: "\
struct S { int a; int b; };
struct S s = { 1 };
#pragma GCC diagnostic ignored \"-Wmissing-field-initializers\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic ignored \"-Wmissing-field-initializers\"
struct S s = { 1 };
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic error \"-Wmissing-field-initializers\"
struct S s = { 1 };
",
            flags:  &[],
            gcc:    &["3 error"],
            clang:  &["3 error"],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic warning \"-Wmissing-field-initializers\"
struct S s = { 1 };
",
            flags:  &["-Wall", "-Wextra", "-Werror"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic warning \"-Wmissing-field-initializers\"
struct S s = { 1 };
",
            flags:  &["-Wno-missing-field-initializers"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic warning \"-Wmissing-field-initializers\"
struct S s = { 1 };
#pragma GCC diagnostic ignored \"-Wmissing-field-initializers\"
",
            flags:  &[],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // Around the declaration only.
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wmissing-field-initializers\"
struct S s = { 1 };
#pragma GCC diagnostic pop
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // A macro around the declaration.
        Reading {
            source: "\
struct S { int a; int b; };
#define QUIET(...) _Pragma(\"GCC diagnostic push\") _Pragma(\"GCC diagnostic ignored \
                     \\\"-Wmissing-field-initializers\\\"\") __VA_ARGS__ _Pragma(\"GCC diagnostic \
                     pop\")
QUIET(struct S s = { 1 };)
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // At block scope, the end of the function does not matter.
        Reading {
            source: "\
struct S { int a; int b; };
void f(void) {
  struct S s = { 1 };
  (void)s;
#pragma GCC diagnostic ignored \"-Wmissing-field-initializers\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // `-Wextra` in a pragma holds it too.
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic warning \"-Wextra\"
struct S s = { 1 };
",
            flags:  &[],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic error \"-Wextra\"
struct S s = { 1 };
",
            flags:  &[],
            gcc:    &["3 error"],
            clang:  &["3 error"],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic ignored \"-Wextra\"
struct S s = { 1 };
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &[],
        },
        Reading {
            source: "\
struct S { int a; int b; };
#pragma GCC diagnostic warning \"-Wall\"
struct S s = { 1 };
",
            flags:  &[],
            gcc:    &[],
            clang:  &[],
        },
    ];

    const UNUSED_READINGS: &[Reading] = &[
        // A pragma after the declaration, before the brace: GCC only.
        Reading {
            source: "\
void f(void) {
  int x;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["2 warning"],
        },
        // The same in the other direction.
        Reading {
            source: "\
void f(void) {
  int x;
#pragma GCC diagnostic error \"-Wunused-variable\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 error"],
            clang:  &["2 warning"],
        },
        // Around the declaration, popped before the brace: Clang only.
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-variable\"
  int x;
#pragma GCC diagnostic pop
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["4 warning"],
            clang:  &[],
        },
        // After the brace, neither.
        Reading {
            source: "\
void f(void) {
  int x;
}
#pragma GCC diagnostic ignored \"-Wunused-variable\"
int z;
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        // Turned on only for the rest of the function, then off.
        Reading {
            source: "\
void f(void) {
  int x;
#pragma GCC diagnostic warning \"-Wunused-variable\"
}
#pragma GCC diagnostic ignored \"-Wunused-variable\"

",
            flags:  &[],
            gcc:    &["2 warning"],
            clang:  &[],
        },
        // `warning` keeps it from -Werror where each compiler reads.
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic warning \"-Wunused-variable\"
  int x;
}
",
            flags:  &["-Wall", "-Wextra", "-Werror"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // Each block has its own brace.
        Reading {
            source: "\
void f(void) {
  int a;
  {
    int b;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
  }
#pragma GCC diagnostic warning \"-Wunused-variable\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning", "4 warning"],
        },
        // A `for` declaration ends with the body.
        Reading {
            source: "\
void f(void) {
  for (int i;;)
#pragma GCC diagnostic ignored \"-Wunused-variable\"
    ;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["2 warning"],
        },
        // After the `for` body, too late.
        Reading {
            source: "\
void f(void) {
  for (int i;;)
    ;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
  ;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        // A statement expression has its own brace.
        Reading {
            source: "\
void f(void) {
  (void)({
    int x;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
    0;
  });
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["3 warning"],
        },
        // A static local is read as any other.
        Reading {
            source: "\
void f(void) {
  static int s;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["2 warning"],
        },
        // A macro that wraps the declaration restores before the brace.
        Reading {
            source: "\
#define QUIET(...) _Pragma(\"GCC diagnostic push\") _Pragma(\"GCC diagnostic ignored \
                     \\\"-Wunused-variable\\\"\") __VA_ARGS__ _Pragma(\"GCC diagnostic pop\")
void f(void) {
  QUIET(int x;)
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &[],
        },
        // `_Pragma` on the brace's line, before it.
        Reading {
            source: "\
void f(void) { int x; _Pragma(\"GCC diagnostic ignored \\\"-Wunused-variable\\\"\") }
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["1 warning"],
        },
        // A macro that spells the brace.
        Reading {
            source: "\
#define END _Pragma(\"GCC diagnostic ignored \\\"-Wunused-variable\\\"\") }
void f(void) {
  int x;
END
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["3 warning"],
        },
        // A macro that restores right after the brace.
        Reading {
            source: "\
#define END _Pragma(\"GCC diagnostic push\") _Pragma(\"GCC diagnostic ignored \
                     \\\"-Wunused-variable\\\"\") } _Pragma(\"GCC diagnostic pop\")
void f(void) {
  int x;
END
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["3 warning"],
        },
        // An unused set variable reads at its name in both.
        Reading {
            source: "\
void f(void) {
  int x;
  x = 1;
#pragma GCC diagnostic ignored \"-Wunused-but-set-variable\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        // Around the name only.
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-but-set-variable\"
  int x;
#pragma GCC diagnostic pop
  x = 1;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // A label reads at the end of the function in GCC.
        Reading {
            source: "\
void f(void) {
  l: ;
#pragma GCC diagnostic ignored \"-Wunused-label\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["2 warning"],
        },
        // Around the label only.
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-label\"
  l: ;
#pragma GCC diagnostic pop
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["4 warning"],
            clang:  &[],
        },
        // An inner brace is not its end.
        Reading {
            source: "\
void f(void) {
  {
    l: ;
#pragma GCC diagnostic ignored \"-Wunused-label\"
  }
#pragma GCC diagnostic warning \"-Wunused-label\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // Nor is the last pragma in an inner block.
        Reading {
            source: "\
void f(void) {
  {
    l: ;
  }
#pragma GCC diagnostic ignored \"-Wunused-label\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["3 warning"],
        },
        // A local label ends with its block, and Clang reports its
        // declaration.
        Reading {
            source: "\
void f(void) {
  {
    __label__ l;
    l: ;
#pragma GCC diagnostic ignored \"-Wunused-label\"
  }
  ;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["3 warning"],
        },
        // After a local label's block, too late.
        Reading {
            source: "\
void f(void) {
  {
    __label__ l;
    l: ;
  }
#pragma GCC diagnostic ignored \"-Wunused-label\"
  ;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["4 warning"],
            clang:  &["3 warning"],
        },
        // Clang asks at the local label's declaration, not at the
        // definition.
        Reading {
            source: "\
void f(void) {
  __label__ l;
#pragma GCC diagnostic ignored \"-Wunused-label\"
  l: ;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &["2 warning"],
        },
        // A parameter reads at its name in both.
        Reading {
            source: "\
void f(int x) {
#pragma GCC diagnostic ignored \"-Wunused-parameter\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["1 warning"],
            clang:  &["1 warning"],
        },
        // Around the header only.
        Reading {
            source: "\
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-parameter\"
void f(int x) {
#pragma GCC diagnostic pop
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // An error by pragma before the header.
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wunused-parameter\"
void f(int x) {
}
",
            flags:  &[],
            gcc:    &["2 error"],
            clang:  &["2 error"],
        },
        // A set parameter reads at its name too.
        Reading {
            source: "\
void f(int x) {
#pragma GCC diagnostic ignored \"-Wunused-but-set-parameter\"
  x = 1;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["1 warning"],
            clang:  &["1 warning"],
        },
        // Around the header only.
        Reading {
            source: "\
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-but-set-parameter\"
void f(int x) {
#pragma GCC diagnostic pop
  x = 1;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // A function reads at its name, not at the end of the unit.
        Reading {
            source: "\
static void g(void) {
}
#pragma GCC diagnostic ignored \"-Wunused-function\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["1 warning"],
            clang:  &["1 warning"],
        },
        // On at its name, off by the end.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wunused-function\"
static void g(void) {
}
#pragma GCC diagnostic ignored \"-Wunused-function\"
",
            flags:  &[],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        // Around the definition only.
        Reading {
            source: "\
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-function\"
static void g(void) {
}
#pragma GCC diagnostic pop
int z;
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // The declaration's settings do not matter.
        Reading {
            source: "\
#pragma GCC diagnostic ignored \"-Wunused-function\"
static void g(void);
#pragma GCC diagnostic warning \"-Wunused-function\"
static void g(void) {
}
",
            flags:  &[],
            gcc:    &["4 warning"],
            clang:  &["4 warning"],
        },
        // A file-scope object reads at its name.
        Reading {
            source: "\
static int o;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["1 warning"],
            clang:  &["1 warning"],
        },
        // An error at its name, off by the end.
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wunused-variable\"
static int o;
#pragma GCC diagnostic ignored \"-Wunused-variable\"
",
            flags:  &[],
            gcc:    &["2 error"],
            clang:  &["2 error"],
        },
        // GCC the last declaration, Clang the first.
        Reading {
            source: "\
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-variable\"
static int o;
#pragma GCC diagnostic pop
static int o;
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["5 warning"],
            clang:  &[],
        },
        // The const group reads at its name.
        Reading {
            source: "\
static const int o = 1;
#pragma GCC diagnostic ignored \"-Wunused-const-variable\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["1 warning"],
            clang:  &["1 warning"],
        },
        // `-Wunused-variable` holds the const group, though GCC's
        // `ignored` stops there.
        Reading {
            source: "\
#pragma GCC diagnostic ignored \"-Wunused-variable\"
static const int o = 1;
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &[],
        },
        // `warning` and `error` reach it in both.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wunused-variable\"
static const int o = 1;
",
            flags:  &["-Wall", "-Wextra", "-Werror"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wunused-variable\"
static const int o = 1;
",
            flags:  &[],
            gcc:    &["2 error"],
            clang:  &["2 error"],
        },
        // Clang asks about a global only written if the group is on at
        // the end of the unit.
        Reading {
            source: "\
static int o;
void f(void) { o = 1; }
#pragma GCC diagnostic ignored \"-Wunused-but-set-global\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &[],
        },
        // Then it classifies at the declaration.
        Reading {
            source: "\
static int o;
void f(void) { o = 1; }
#pragma GCC diagnostic error \"-Wunused-but-set-global\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["3 warning"],
            clang:  &["1 warning"],
        },
        // Off at the declaration is off.
        Reading {
            source: "\
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-but-set-global\"
static int o;
#pragma GCC diagnostic pop
void f(void) { o = 1; }
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &[],
        },
        // A value reads at the statement.
        Reading {
            source: "\
void f(void) {
  42;
#pragma GCC diagnostic ignored \"-Wunused-value\"
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic ignored \"-Wunused-value\"
  42;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // Around the statement only.
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored \"-Wunused-value\"
  42;
#pragma GCC diagnostic pop
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &[],
            clang:  &[],
        },
        // Past the end of the function does not matter, though Clang
        // waits for it.
        Reading {
            source: "\
void f(void) {
  42;
}
#pragma GCC diagnostic ignored \"-Wunused-value\"
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
        // On at the statement, command line off.
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic error \"-Wunused-value\"
  42;
}
",
            flags:  &["-Wall", "-Wextra", "-Wno-unused-value"],
            gcc:    &["3 error"],
            clang:  &["3 error"],
        },
        Reading {
            source: "\
void f(void) {
#pragma GCC diagnostic warning \"-Wunused-value\"
  42;
#pragma GCC diagnostic ignored \"-Wunused-value\"
}
",
            flags:  &[],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // Unreachable: Clang never reports it.
        Reading {
            source: "\
int f(void) {
  return 0;
#pragma GCC diagnostic error \"-Wunused-value\"
  42;
}
",
            flags:  &[],
            gcc:    &["4 error"],
            clang:  &[],
        },
        // `-Wno-X` before the pragma that turns it on.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wunused-label\"
void f(void) {
  l: ;
}
",
            flags:  &["-Wall", "-Wextra", "-Wno-unused-label"],
            gcc:    &["3 warning"],
            clang:  &["3 warning"],
        },
        // `-w` silences what a pragma turned on.
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wunused-variable\"
void f(void) {
  int x;
}
",
            flags:  &["-w"],
            gcc:    &[],
            clang:  &[],
        },
        // `-Wall` in a pragma reaches every unused group.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wall\"
void f(int p) {
  int x;
  l: 42;
}
static void g(void) {
}
",
            flags:  &[],
            gcc:    &["3 warning", "4 warning", "4 warning", "6 warning"],
            clang:  &["3 warning", "4 warning", "4 warning", "6 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wall\"
void f(int p) {
  int x;
  l: 42;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 error", "3 error", "4 error", "4 error"],
            clang:  &["2 warning", "3 error", "4 error", "4 error"],
        },
        // GCC's `ignored` of a parent says nothing about what it holds.
        Reading {
            source: "\
#pragma GCC diagnostic ignored \"-Wall\"
void f(int p) {
  int x;
  l: 42;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning", "3 warning", "4 warning", "4 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic ignored \"-Wunused\"
void f(int p) {
  int x;
  l: 42;
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning", "3 warning", "4 warning", "4 warning"],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic ignored \"-Wextra\"
void f(int p) {
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 warning"],
            clang:  &[],
        },
        // `-Wunused` holds a parameter only in GCC, and only with
        // `-Wextra`.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wunused\"
void f(int p) {
}
",
            flags:  &[],
            gcc:    &[],
            clang:  &[],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wunused\"
void f(int p) {
}
",
            flags:  &["-Wall", "-Wextra"],
            gcc:    &["2 error"],
            clang:  &["2 warning"],
        },
        // `-Wextra` holds it in Clang, and in GCC with `-Wunused`.
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wextra\"
void f(int p) {
}
",
            flags:  &[],
            gcc:    &[],
            clang:  &["2 warning"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic error \"-Wextra\"
void f(int p) {
}
",
            flags:  &[],
            gcc:    &[],
            clang:  &["2 error"],
        },
        Reading {
            source: "\
#pragma GCC diagnostic warning \"-Wextra\"
void f(int p) {
}
",
            flags:  &["-Wall", "-Wextra", "-Werror"],
            gcc:    &["2 warning"],
            clang:  &["2 warning"],
        },
    ];
}
