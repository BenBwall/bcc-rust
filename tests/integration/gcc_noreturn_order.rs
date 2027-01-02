//! GCC's `noreturn` beside the attributes it excludes, under GCC's
//! identity, against GCC 14 case by case
//! (`tests/fixtures/semantic/gcc-noreturn-order.list`, which
//! `scripts/gcc_noreturn_order.py` records from GCC 14's assembly and
//! warnings): for each case bcc keeps or drops the code after a call of the
//! function as GCC does, and gives GCC's "ignoring attribute ... because it
//! conflicts with attribute ..." warnings, with their lines, columns and
//! "previous declaration here" notes, in GCC's order. Its `outside.` cases
//! lie outside the closed world bcc measured, where bcc keeps its own rule
//! (the verdict `gcc-noreturn-order.outside` records from a build of main)
//! and must give no conflict warning.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests own command inputs and captured output."
)]
mod tests {
    use std::process::Command;

    /// The table, read when the test runs: at over a megabyte it is too
    /// large to include in the test binary.
    const CASES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/semantic/gcc-noreturn-order.list"
    );
    /// bcc's own verdict on each `outside.` case, recorded with a build of
    /// main (`scripts/gcc_noreturn_order.py --main-verdicts`).
    const OUTSIDE: &str = include_str!("../fixtures/semantic/gcc-noreturn-order.outside");

    #[test]
    fn noreturn_and_its_exclusions_apply_as_in_gcc_14() {
        let cases = std::fs::read_to_string(CASES).unwrap();
        let blocks: Vec<&str> = cases.split("=== ").skip(1).collect();
        let failures: Vec<String> = std::thread::scope(|scope| {
            let workers: Vec<_> = blocks
                .chunks(blocks.len().div_ceil(8))
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .filter_map(|block| case(block))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().unwrap())
                .collect()
        });
        println!(
            "{} cases, {} differ from GCC 14",
            blocks.len(),
            failures.len()
        );
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        // The table covers each verdict and the warnings.
        assert!(blocks.len() > 2500, "{} cases", blocks.len());
        assert!(cases.contains("verdict noreturn") && cases.contains("verdict returns"));
        assert!(cases.contains("\nnote "));
    }

    /// One case: `None` when bcc gives GCC's verdict and conflict warnings.
    fn case(block: &str) -> Option<String> {
        let (name, rest) = block.split_once('\n').unwrap();
        let (source, expected) = rest.split_once("--- gcc\n").unwrap();
        let mut rows = expected.lines();
        let verdict = rows.next().unwrap();
        let expected: Vec<&str> = rows
            .filter(|row| row.starts_with("note ") || row.contains("because it conflicts with"))
            .collect();
        let errors: Vec<&str> = expected
            .iter()
            .copied()
            .filter(|row| row.starts_with("error "))
            .collect();
        // The options a case names in its leading `/* bcc-flags: ... */`.
        let flags = source
            .strip_prefix("/* bcc-flags: ")
            .and_then(|rest| rest.split_once(" */\n"))
            .map_or("", |(flags, _)| flags);
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                "--compiler-identity=gcc",
                "-std=gnu2x",
                "-O2",
                "-S",
                "--backend=native",
                "--diagnostic-format=gcc",
                "-fdiagnostics-plain-output",
            ])
            .args(flags.split_whitespace())
            .args(["-o", "-", "--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Outside bcc's closed world bcc keeps its own rule: main's verdict
        // (or main's refusal), and no conflict diagnostic.
        if name.starts_with("outside.") {
            if stderr.contains("because it conflicts with") {
                return Some(format!(
                    "{name}: bcc warns outside its measured world: {stderr}"
                ));
            }
            let found = if output.status.success() {
                let assembly = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
                let body = assembly
                    .split("\nh:\n")
                    .nth(1)
                    .and_then(|rest| rest.split(".size\th,").next());
                match body {
                    | Some(body) if body.contains("$42") => "returns",
                    | Some(_) => "noreturn",
                    | None => return Some(format!("{name}: no body of `h` in bcc's assembly")),
                }
            } else {
                "rejected"
            };
            let own = OUTSIDE
                .lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '));
            return (own != Some(found)).then(|| {
                format!("{name}: bcc {found} outside its measured world, its own rule {own:?}")
            });
        }
        // A conflict GCC makes an error (`#pragma GCC diagnostic error`):
        // bcc refuses the unit with the same errors.
        if verdict == "verdict rejected" {
            let found: Vec<String> = stderr
                .lines()
                .filter_map(diagnostic)
                .filter_map(|(place, text)| {
                    let text = text.strip_prefix("error: ")?;
                    text.contains("because it conflicts with").then(|| {
                        format!(
                            "error {place} {}",
                            text.trim_end_matches(" [-Werror=attributes]")
                        )
                    })
                })
                .collect();
            return (output.status.success() || found != errors)
                .then(|| format!("{name}: GCC rejects it {errors:?}, bcc {found:?}\n{stderr}"));
        }
        if !output.status.success() {
            return Some(format!("{name}: bcc refuses it: {stderr}"));
        }
        let assembly = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        let Some(body) = assembly
            .split("\nh:\n")
            .nth(1)
            .and_then(|rest| rest.split(".size\th,").next())
        else {
            return Some(format!("{name}: no body of `h` in bcc's assembly"));
        };
        let found = if body.contains("$42") {
            "verdict returns"
        } else {
            "verdict noreturn"
        };
        let mut warnings = Vec::new();
        let mut after_conflict = false;
        for line in stderr.lines() {
            let Some((place, text)) = diagnostic(line) else {
                continue;
            };
            if let Some(text) = text.strip_prefix("warning: ") {
                after_conflict = text.contains("because it conflicts with");
                if after_conflict {
                    warnings.push(format!(
                        "warning {place} {}",
                        text.trim_end_matches(" [-Wattributes]")
                    ));
                }
            } else if let Some(text) = text.strip_prefix("note: ")
                && after_conflict
            {
                warnings.push(format!("note {place} {text}"));
            }
        }
        (found != verdict || warnings != expected).then(|| {
            format!("{name}: GCC {verdict} {expected:?}, bcc {found} {warnings:?}\n{source}")
        })
    }

    /// GCC keeps the place of a function's latest declaration in a system
    /// header for the merged declaration, so a later conflict's note points
    /// there rather than at the latest declaration (GCC 14.2's notes, for a
    /// header with `#pragma GCC system_header` and for one without).
    #[test]
    fn a_note_after_a_system_header_points_into_it() {
        const SYSTEM: &str = "#pragma GCC system_header\n";
        const USE: &str = "int h(int n) { f(n); return 42; }\n";
        let directory =
            std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("gcc-noreturn-order-system");
        std::fs::create_dir_all(&directory).unwrap();
        let cases = [
            (
                format!("{SYSTEM}extern int f(int);\n"),
                "extern int f(int) __attribute__((pure));\nextern int f(int) \
                 __attribute__((const));\n",
                "u.c:3:1",
                "sys.h:2:12",
            ),
            (
                format!("{SYSTEM}extern int f(int);\nextern int f(int);\n"),
                "extern int f(int) __attribute__((pure));\nextern int f(int) \
                 __attribute__((const));\n",
                "u.c:3:1",
                "sys.h:3:12",
            ),
            (
                format!("{SYSTEM}extern int f(int);\n"),
                "extern int f(int) __attribute__((pure));\nextern int f(int);\nextern int f(int) \
                 __attribute__((noreturn));\n",
                "u.c:4:1",
                "sys.h:2:12",
            ),
            (
                "extern int f(int);\n".to_owned(),
                "extern int f(int) __attribute__((pure));\nextern int f(int) \
                 __attribute__((const));\n",
                "u.c:3:1",
                "u.c:2:12",
            ),
        ];
        for (header, declarations, warning, note) in cases {
            std::fs::write(directory.join("sys.h"), &header).unwrap();
            let source = format!("#include \"sys.h\"\n{declarations}{USE}");
            std::fs::write(directory.join("u.c"), &source).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .current_dir(&directory)
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    "--compiler-identity=gcc",
                    "-std=gnu2x",
                    "-O2",
                    "-S",
                    "--backend=native",
                    "--diagnostic-format=gcc",
                    "-fdiagnostics-plain-output",
                    "-I.",
                    "-o",
                    "-",
                    "u.c",
                ])
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            let places: Vec<&str> = stderr
                .lines()
                .filter(|line| {
                    line.contains("conflicts with") || line.contains("previous declaration here")
                })
                .map(|line| line.rsplit_once(": ").map_or(line, |(place, _)| place))
                .collect();
            assert_eq!(
                places,
                [format!("{warning}: warning"), format!("{note}: note")],
                "{header}{source}\n{stderr}"
            );
        }
    }

    /// bcc refuses GCC's `-fopenmp`, `-fopenmp-simd` and `-fopenacc`. Under
    /// them GCC's `#pragma omp declare target` and `#pragma acc routine` change
    /// which attributes conflict, which bcc's world does not measure: if bcc
    /// comes to accept one, a unit with such a pragma must stay outside GCC's
    /// order (`language-standards.md`, "GCC's order for `noreturn`").
    #[test]
    fn openmp_and_openacc_options_stay_refused() {
        for option in ["-fopenmp", "-fopenmp-simd", "-fopenacc"] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    "--compiler-identity=gcc",
                    "-fsyntax-only",
                    option,
                    "--input",
                    "int x;\n",
                ])
                .env("NO_COLOR", "1")
                .output()
                .unwrap();
            assert!(
                !output.status.success(),
                "bcc accepts {option}: keep units with `omp` or `acc` pragmas outside GCC's \
                 noreturn order before accepting it"
            );
        }
    }

    /// The `LINE:COLUMN` and the text of a diagnostic line
    /// (`<input>:LINE:COLUMN: warning: ...`).
    fn diagnostic(line: &str) -> Option<(String, &str)> {
        let mut parts = line.splitn(4, ':');
        let _file = parts.next()?;
        let row: u32 = parts.next()?.parse().ok()?;
        let column: u32 = parts.next()?.parse().ok()?;
        Some((format!("{row}:{column}"), parts.next()?.trim_start()))
    }
}
