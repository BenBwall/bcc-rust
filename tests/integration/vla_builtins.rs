//! What function code asks of a variable length array whose bound reads a
//! `const` object, over the table `scripts/clang_constant_table.py` records
//! in `tests/fixtures/semantic/vla-builtins/` (a program per form, a
//! function and a printed line per bound class) and `vla-builtins.expected`:
//! `__builtin_constant_p` of the array's sizes and the object sizes of its
//! elements, as Clang 23's programs print them at `-O0` and `-O2`. Clang's
//! code has such a bound as a constant where it emits the object's value
//! (`tryEmitAsConstant`, an integer member folded whole) and, optimizing,
//! wherever LLVM folds the read, so the array's size is one there too.
//! bcc's Clang identity prints Clang's lines on both back ends, but for the
//! rows marked `bcc-O0=`/`bcc-O2=`, folds of LLVM's optimizer beyond Clang's
//! evaluator, where it prints the marked line.
//! C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129; §6.5.3.4
//! paragraph 2, p. 80; PDF p. 92. GNU extension: GCC manual, "Other
//! Builtins", `__builtin_constant_p`, and "Object Size Checking". The
//! programs are linked and run for x86-64 Linux, so only such a host runs
//! them.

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

    use crate::native::run_native;

    /// A form's rows: each class and its expected line per level.
    type Rows = Vec<(String, BTreeMap<String, String>)>;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic")
            .join(name)
    }

    /// Per form, its rows in file order: the class and its expected line
    /// at each level, bcc's mark where there is one.
    fn table() -> BTreeMap<String, Rows> {
        let text = std::fs::read_to_string(fixture("vla-builtins.expected"))
            .expect("the table is committed");
        let mut forms: BTreeMap<String, Rows> = BTreeMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let columns = fields[2..]
                .iter()
                .map(|field| {
                    let (key, value) = field.split_once('=').expect("a level's line");
                    (key.to_owned(), value.to_owned())
                })
                .collect();
            forms
                .entry(fields[0].to_owned())
                .or_default()
                .push((fields[1].to_owned(), columns));
        }
        forms
    }

    /// Each class's two lines, one per run of its function (with `argc`
    /// and `argc + 1`), as the table joins them.
    fn paired(stdout: &str) -> Vec<String> {
        let lines: Vec<&str> = stdout.lines().collect();
        lines.chunks(2).map(|pair| pair.join(" / ")).collect()
    }

    /// Checks the lines each form's program prints, as `run` gives them for
    /// a level and its compiler options, against the table; returns how
    /// many it checked and what differed.
    fn check(
        run: &mut dyn FnMut(&str, &PathBuf, &str) -> String,
        configurations: &[(&str, &[&str])],
    ) -> (usize, Vec<String>) {
        let mut mismatches = Vec::new();
        let mut checked = 0_usize;
        for (form, rows) in table() {
            let source = fixture("vla-builtins").join(format!("{form}.c"));
            for &(level, options) in configurations {
                let label = format!("{form} {level} {options:?}");
                let lines = paired(&run(level, &source, &label));
                assert_eq!(lines.len(), rows.len(), "{label}");
                for ((class, columns), line) in rows.iter().zip(&lines) {
                    let expected = columns
                        .get(&format!("bcc-{level}"))
                        .or_else(|| columns.get(level))
                        .expect("a level's line");
                    if line != expected {
                        mismatches.push(format!("{label} {class}: {line}, expected {expected}"));
                    }
                    checked += 1;
                }
            }
        }
        (checked, mismatches)
    }

    /// The compiler with the Clang identity and its extensions, for the
    /// table's target at `level`, with `options`.
    fn bcc(level: &str, options: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
        _ = command
            .args([
                "--compiler-identity=clang",
                "--compiler-extensions",
                "--target=x86_64-unknown-linux-gnu",
                "-w",
                &format!("-{level}"),
            ])
            .args(options)
            .env("NO_COLOR", "1");
        command
    }

    /// The table's programs run in the IR interpreter, on every host.
    #[test]
    fn const_bound_arrays_answer_builtins_as_clang_code_does() {
        let configurations: [(&str, &[&str]); 2] = [("O0", &[]), ("O2", &[])];
        let (checked, mismatches) = check(
            &mut |level, source, label| {
                let output = bcc(level, &["--interpret"])
                    .arg(source)
                    .output()
                    .expect("bcc runs");
                assert!(
                    output.status.success(),
                    "{label}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                String::from_utf8_lossy(&output.stdout).into_owned()
            },
            &configurations,
        );
        assert_eq!(checked, 630 * 2, "the table has its rows");
        assert!(
            mismatches.is_empty(),
            "{} of {checked} lines differ:\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }

    /// The table's programs linked by each back end and run.
    #[test]
    #[cfg_attr(
        not(all(target_os = "linux", target_arch = "x86_64")),
        ignore = "the programs are linked and run for x86-64 Linux"
    )]
    fn const_bound_arrays_run_as_clang_code_does() {
        let directory =
            std::env::temp_dir().join(format!("bcc-vla-builtins-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("a scratch directory");
        let configurations: [(&str, &[&str]); 4] = [
            ("O0", &[]),
            ("O2", &[]),
            ("O0", &["--backend=native"]),
            ("O2", &["--backend=native"]),
        ];
        let mut builds = 0_usize;
        let (checked, mismatches) = check(
            &mut |level, source, label| {
                let back_end = usize::from(label.contains("native"));
                builds += 1;
                let program = directory.join(format!("program-{builds}-{level}-{back_end}"));
                let options: &[&str] = if back_end == 1 {
                    &["--backend=native"]
                } else {
                    &[]
                };
                let built = bcc(level, options)
                    .arg(source)
                    .arg("-o")
                    .arg(&program)
                    .output()
                    .expect("bcc runs");
                assert!(
                    built.status.success(),
                    "{label}: {}",
                    String::from_utf8_lossy(&built.stderr)
                );
                let run = run_native(&mut Command::new(&program)).expect("the program runs");
                assert!(run.status.success(), "{label} fails");
                String::from_utf8_lossy(&run.stdout).into_owned()
            },
            &configurations,
        );
        std::fs::remove_dir_all(&directory).expect("the scratch directory is removed");
        assert_eq!(checked, 630 * 4, "the table has its rows");
        assert!(
            mismatches.is_empty(),
            "{} of {checked} lines differ:\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }
}
