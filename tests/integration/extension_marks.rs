//! What `__extension__` silences under each compiler identity.
//! `tests/fixtures/extension_marks/matrix.tsv` records, for each construct
//! plain, inside an `__extension__` operand and in a marked declaration, how
//! many warnings and errors GCC 14 and Clang 23 give under `-pedantic` and
//! `-pedantic-errors`. `--gcc-mode` and `--clang-mode` must give the same
//! counts, and an installed `gcc-14` and the bundled Clang must still agree
//! with the record. The record is that of one target, [`TARGET`], on every
//! host: the counts follow the target (Clang's MSVC targets take a typedef
//! redefinition silently, and `%m` is a conversion of glibc's `printf`
//! alone).
//! GNU extension: GCC manual, "Alternate Keywords". C99: §5.1.1.3 paragraph
//! 1, p. 11; PDF p. 23.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        path::{
            Path,
            PathBuf,
        },
        process::Command,
    };

    const MATRIX: &str = include_str!("../fixtures/extension_marks/matrix.tsv");
    /// The bundled Clang, without the host's executable suffix.
    const CLANG: &str = "target/llvm/bin/clang";
    const OPTIONS: [&str; 2] = ["-pedantic", "-pedantic-errors"];
    /// The target of the record, which bcc and Clang are told and a GCC
    /// must have.
    const TARGET: &str = "x86_64-unknown-linux-gnu";
    const TARGET_OPTION: &str = "--target=x86_64-unknown-linux-gnu";

    /// One source of the matrix, with each compiler's counts where they are
    /// checked.
    struct Row {
        case:     &'static str,
        form:     &'static str,
        standard: String,
        extra:    Vec<&'static str>,
        gcc:      Option<&'static str>,
        clang:    Option<&'static str>,
        source:   &'static str,
    }

    fn rows() -> Vec<Row> {
        MATRIX
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let fields: Vec<&str> = line.splitn(7, '\t').collect();
                let [case, form, standard, extra, gcc, clang, source] = fields[..] else {
                    panic!("malformed matrix row: {line}");
                };
                let counts = |cell: &'static str| (cell != "-").then_some(cell);
                Row {
                    case,
                    form,
                    standard: format!("-std={standard}"),
                    extra: counts(extra).map_or_else(Vec::new, |extra| extra.split(' ').collect()),
                    gcc: counts(gcc),
                    clang: counts(clang),
                    source,
                }
            })
            .collect()
    }

    /// A directory of its own for the sources of one test.
    fn directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("bcc-extension-marks-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&directory));
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// The counts `command` gives `row` under each pedantic option, as the
    /// matrix writes them.
    fn counts(mut command: impl FnMut() -> Command, row: &Row, source: &Path) -> String {
        OPTIONS
            .map(|option| {
                let output = command()
                    .arg("-fsyntax-only")
                    .arg(&row.standard)
                    .arg(option)
                    .args(&row.extra)
                    .arg(source)
                    .env("NO_COLOR", "1")
                    .env("LC_ALL", "C")
                    .env_remove("CLICOLOR_FORCE")
                    .env_remove("CPATH")
                    .env_remove("C_INCLUDE_PATH")
                    .output()
                    .unwrap();
                let text = String::from_utf8_lossy(&output.stderr);
                format!(
                    "{}w{}e",
                    text.matches("warning: ").count(),
                    text.matches("error: ").count()
                )
            })
            .join("/")
    }

    /// Every checked cell of the matrix under the compiler `command` runs,
    /// whose counts `expected` selects; the mismatches, one per line.
    fn mismatches(
        name: &str,
        mut command: impl FnMut() -> Command,
        expected: impl Fn(&Row) -> Option<&'static str>,
    ) -> String {
        let directory = directory(name);
        let mut mismatches = Vec::new();
        for (index, row) in rows().iter().enumerate() {
            let Some(expected) = expected(row) else {
                continue;
            };
            let source = directory.join(format!("{index}.c"));
            std::fs::write(&source, format!("{}\n", row.source)).unwrap();
            let found = counts(&mut command, row, &source);
            if found != expected {
                mismatches.push(format!(
                    "{} {}: expected {expected}, found {found}: {}\n",
                    row.case, row.form, row.source
                ));
            }
        }
        drop(std::fs::remove_dir_all(&directory));
        mismatches.concat()
    }

    /// Each identity reports a construct plain, inside an `__extension__`
    /// operand and in a marked declaration as its compiler does: GCC reads
    /// the operand or the declaration with `pedantic` cleared
    /// (`disable_extension_diagnostics` in `c-parser.cc`), and Clang ignores
    /// there the extension diagnostics that are off by default
    /// (`DiagnosticIDs::getDiagnosticSeverity`).
    #[test]
    fn extension_marks_silence_what_each_compiler_silences() {
        for (mode, name) in [("--gcc-mode", "bcc-gcc"), ("--clang-mode", "bcc-clang")] {
            let found = mismatches(
                name,
                || {
                    let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
                    _ = command.args([mode, TARGET_OPTION]);
                    command
                },
                |row| {
                    if mode == "--gcc-mode" {
                        row.gcc
                    } else {
                        row.clang
                    }
                },
            );
            assert!(found.is_empty(), "{mode}:\n{found}");
        }
    }

    /// GCC reads `__extension__` before any member declaration, a static
    /// assertion included; Clang takes it only before a member's specifiers
    /// and refuses the assertion, so each identity follows its compiler.
    #[test]
    fn a_marked_member_assertion_follows_each_compiler() {
        let directory = directory("member-assertion");
        let source = directory.join("member.c");
        std::fs::write(
            &source,
            "struct s { int x; __extension__ _Static_assert(1, \"m\"); };\n",
        )
        .unwrap();
        for (mode, accepted) in [("--gcc-mode", true), ("--clang-mode", false)] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([mode, TARGET_OPTION, "-fsyntax-only", "-std=gnu11"])
                .arg(&source)
                .output()
                .unwrap();
            assert_eq!(
                output.status.success(),
                accepted,
                "{mode}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        drop(std::fs::remove_dir_all(&directory));
    }

    /// The matrix is what the compilers give for [`TARGET`]: the bundled
    /// Clang, and GCC 14 where a `gcc-14` for that target is installed. The
    /// cells bcc does not match yet are not recorded, so they are not
    /// compared.
    #[test]
    fn the_matrix_records_the_installed_compilers() {
        // Windows names the executable `clang.exe`.
        let clang = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("{CLANG}{}", std::env::consts::EXE_SUFFIX));
        if clang.exists() {
            let found = mismatches(
                "clang",
                || {
                    let mut command = Command::new(&clang);
                    _ = command.arg(TARGET_OPTION);
                    command
                },
                |row| row.clang,
            );
            assert!(found.is_empty(), "{}:\n{found}", clang.display());
        } else {
            eprintln!("skipping Clang: no bundled {CLANG}");
        }
        // GCC has one target, which `-dumpmachine` names in its own
        // spelling of the triple (`x86_64-linux-gnu`).
        let machine = Command::new("gcc-14").arg("-dumpmachine").output();
        let linux = machine.is_ok_and(|output| {
            output.status.success()
                && String::from_utf8_lossy(&output.stdout)
                    .trim()
                    .split('-')
                    .all(|part| TARGET.split('-').any(|expected| expected == part))
        });
        if linux {
            let found = mismatches("gcc", || Command::new("gcc-14"), |row| row.gcc);
            assert!(found.is_empty(), "gcc-14:\n{found}");
        } else {
            eprintln!("skipping GCC: no gcc-14 for {TARGET}");
        }
    }
}
