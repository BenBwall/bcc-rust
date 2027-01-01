//! What each compiler folds where C asks for a constant, over the table
//! `scripts/clang_constant_table.py` records in
//! `tests/fixtures/semantic/constant-folding/` (a file per context, a row
//! per line) and `constant-folding.expected`: every expression class in
//! every constant context, under each language mode with and without
//! `-pedantic`. bcc's Clang identity gives Clang 23's verdict and
//! `-Wgnu-folding-constant` warnings on every row, and for a row Clang
//! accepts under GNU17 the same data for its globals (a folded array's
//! size, an enumerator's value, a folded initializer). bcc's GCC identity
//! gives GCC 14's verdict but on the rows marked `gcc-differs`, where it
//! gives the other one. `clang_constant_table.py --check` keeps the table
//! equal to the pinned Clang's.
//! C99: §6.6 paragraph 10, p. 96; PDF p. 108.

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

    /// The line of the first row of each context's file, after the
    /// declarations its rows share.
    const FIRST_ROW: usize = 38;

    /// The language modes of the table, as its flags.
    const CONFIGS: [(&str, &[&str]); 6] = [
        ("gnu17", &["-std=gnu17"]),
        ("gnu17-pedantic", &["-std=gnu17", "-pedantic"]),
        ("c99-pedantic", &["-std=c99", "-pedantic"]),
        ("c11", &["-std=c11"]),
        ("c23", &["-std=c23"]),
        ("c23-pedantic", &["-std=c23", "-pedantic"]),
    ];

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic")
            .join(name)
    }

    /// One row of one mode: the verdicts and Clang's folding warnings.
    struct Row {
        clang_error: bool,
        gcc_error:   bool,
        warnings:    String,
        gcc_differs: bool,
    }

    /// A context's rows, in file order, with their modes and values.
    #[derive(Default)]
    struct Context {
        rows:   Vec<String>,
        modes:  BTreeMap<(String, String), Row>,
        values: BTreeMap<String, String>,
    }

    fn table() -> BTreeMap<String, Context> {
        let text = std::fs::read_to_string(fixture("constant-folding.expected"))
            .expect("the table is committed");
        let mut contexts: BTreeMap<String, Context> = BTreeMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let context = contexts.entry(fields[0].to_owned()).or_default();
            let row = fields[1].to_owned();
            if context.rows.last() != Some(&row) {
                context.rows.push(row.clone());
            }
            if fields[2] == "values" {
                drop(context.values.insert(row, fields[3].to_owned()));
                continue;
            }
            drop(context.modes.insert(
                (row, fields[2].to_owned()),
                Row {
                    clang_error: fields[3] == "clang=error",
                    gcc_error:   fields[4] == "gcc=error",
                    warnings:    fields[5].to_owned(),
                    gcc_differs: fields.get(6) == Some(&"gcc-differs"),
                },
            ));
        }
        contexts
    }

    /// bcc's answer per row line: whether it errs there, and its folding
    /// warnings there as `column:text`.
    fn answers(mode: &str, flags: &[&str], source: &str) -> BTreeMap<usize, (bool, Vec<String>)> {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .arg(mode)
            .arg("--target=x86_64-unknown-linux-gnu")
            .args(flags)
            .arg("-fsyntax-only")
            .args((mode == "--clang-mode").then_some("-ferror-limit=0"))
            .arg(source)
            .current_dir(fixture("constant-folding"))
            .env("NO_COLOR", "1")
            .output()
            .expect("bcc runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "{source} {flags:?}: {stderr}");
        let mut found: BTreeMap<usize, (bool, Vec<String>)> = BTreeMap::new();
        for line in stderr.lines() {
            let mut parts = line.splitn(4, ':');
            let (Some(_), Some(row), Some(column), Some(rest)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let Ok(row) = row.parse::<usize>() else {
                continue;
            };
            let entry = found.entry(row).or_default();
            if rest.starts_with(" error:") || rest.starts_with(" fatal error:") {
                entry.0 = true;
            } else if let Some(text) = rest
                .strip_prefix(" warning: ")
                .and_then(|text| text.strip_suffix(" [-Wgnu-folding-constant]"))
            {
                entry.1.push(format!("{column}:{text}"));
            }
        }
        found
    }

    /// The data of each global bcc's LLVM module defines, as hexadecimal
    /// bytes, for the globals a row names.
    fn globals(text: &str) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        for line in text.lines() {
            let Some(rest) = line.strip_prefix('@') else {
                continue;
            };
            let Some((name, definition)) = rest.split_once(" = ") else {
                continue;
            };
            let data = if let Some(start) = definition.find("c\"") {
                let body = &definition[start + 2..];
                let body = &body[..body.find('"').expect("a closed string")];
                let mut bytes = Vec::new();
                let mut characters = body.bytes();
                while let Some(byte) = characters.next() {
                    if byte == b'\\' {
                        let high = characters.next().expect("an escape");
                        let low = characters.next().expect("an escape");
                        let digits = [high, low];
                        let digits = std::str::from_utf8(&digits).expect("hexadecimal");
                        bytes.push(u8::from_str_radix(digits, 16).expect("hexadecimal"));
                    } else {
                        bytes.push(byte);
                    }
                }
                bytes
            } else if definition.contains("zeroinitializer")
                && let Some(size) = definition
                    .split_once('[')
                    .and_then(|(_, rest)| rest.split_once(" x i8]"))
                    .and_then(|(size, _)| size.parse::<usize>().ok())
            {
                vec![0; size]
            } else {
                continue;
            };
            let hex = data.iter().fold(String::new(), |mut hex, byte| {
                _ = write!(hex, "{byte:02x}");
                hex
            });
            drop(found.insert(name.to_owned(), hex));
        }
        found
    }

    #[test]
    fn constant_contexts_fold_as_each_compiler_does() {
        let mut mismatches = Vec::new();
        let mut checked = 0_usize;
        for (name, context) in table() {
            let file = format!("{name}.c");
            for (config, flags) in CONFIGS {
                let clang = answers("--clang-mode", flags, &file);
                let gcc = answers("--gcc-mode", flags, &file);
                for (index, row) in context.rows.iter().enumerate() {
                    let line = FIRST_ROW + index;
                    let expected = &context.modes[&(row.clone(), config.to_owned())];
                    let (error, warnings) = clang.get(&line).cloned().unwrap_or_default();
                    let warnings = if warnings.is_empty() {
                        "-".to_owned()
                    } else {
                        warnings.join(" | ")
                    };
                    if error != expected.clang_error || warnings != expected.warnings {
                        mismatches.push(format!(
                            "clang {name} {row} {config}: error {error} warnings {warnings}"
                        ));
                    }
                    let gcc_error = gcc.get(&line).is_some_and(|answer| answer.0);
                    if gcc_error != (expected.gcc_error != expected.gcc_differs) {
                        mismatches.push(format!("gcc {name} {row} {config}: error {gcc_error}"));
                    }
                    checked += 1;
                }
            }
            if context.values.is_empty() {
                continue;
            }
            // The rows Clang accepts under GNU17, the others' lines blank.
            let source = std::fs::read_to_string(fixture("constant-folding").join(&file))
                .expect("the context's file is committed");
            let accepted: String = source
                .lines()
                .enumerate()
                .map(|(index, text)| {
                    let row = index
                        .checked_sub(FIRST_ROW - 1)
                        .and_then(|row| context.rows.get(row));
                    let keep = row.is_none_or(|row| {
                        !context.modes[&(row.clone(), "gnu17".to_owned())].clang_error
                    });
                    if keep {
                        format!("{text}\n")
                    } else {
                        "\n".to_owned()
                    }
                })
                .collect();
            let directory = std::env::temp_dir().join(format!(
                "bcc-constant-folding-{}-{name}",
                std::process::id()
            ));
            std::fs::create_dir_all(&directory).expect("a scratch directory");
            let path = directory.join(&file);
            std::fs::write(&path, accepted).expect("the accepted rows are written");
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--clang-mode",
                    "--target=x86_64-unknown-linux-gnu",
                    "-std=gnu17",
                ])
                .args(["-S", "-emit-llvm", "-o", "-"])
                .arg(&path)
                .env("NO_COLOR", "1")
                .output()
                .expect("bcc runs");
            std::fs::remove_dir_all(&directory).expect("the scratch directory is removed");
            assert!(
                output.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let found = globals(&String::from_utf8_lossy(&output.stdout));
            for (row, values) in &context.values {
                for value in values.split(' ') {
                    let (global, data) = value.split_once('=').expect("a global's data");
                    if found.get(global).map(String::as_str) != Some(data) {
                        mismatches.push(format!(
                            "values {name} {row}: {global} is {:?}, Clang's {data}",
                            found.get(global)
                        ));
                    }
                }
            }
        }
        assert!(checked > 6000, "the table has its rows: {checked}");
        assert!(
            mismatches.is_empty(),
            "{} of {checked} rows differ:\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }

    /// A `static` local's initializer that reads an automatic `const`
    /// object: Clang 23 folds it, and warns of an operation C leaves
    /// undefined (`-Winteger-overflow`, refused under `-Werror`), which bcc
    /// does not give; bcc keeps `main`'s refusal of those and folds the
    /// defined one, so `-Werror` accepts nothing Clang refuses.
    /// C99: §6.5 paragraph 5, p. 67; PDF p. 79.
    #[test]
    fn undefined_folds_of_automatic_reads_stay_refused() {
        let cases = [
            ("m + 1", true),
            ("-(m + 1) - 2", true),
            ("1 << (m - 2147483600)", true),
            ("m - 1", false),
        ];
        let directory = std::env::temp_dir().join(format!(
            "bcc-constant-folding-{}-automatic",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).expect("a scratch directory");
        let mut mismatches = Vec::new();
        for (index, (expression, refused)) in cases.into_iter().enumerate() {
            let path = directory.join(format!("case{index}.c"));
            std::fs::write(
                &path,
                format!(
                    "int f(void) {{\n  const int m = 2147483647;\n  static long long v = \
                     ({expression}) / 1000000000 + 5;\n  return (int)v;\n}}\n"
                ),
            )
            .expect("the case is written");
            for flags in [&[][..], &["-Werror"][..]] {
                let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args(["--clang-mode", "--target=x86_64-unknown-linux-gnu"])
                    .args(flags)
                    .arg("-fsyntax-only")
                    .arg(&path)
                    .env("NO_COLOR", "1")
                    .output()
                    .expect("bcc runs");
                if output.status.success() == refused {
                    mismatches.push(format!(
                        "{expression} {flags:?}: {}",
                        String::from_utf8_lossy(&output.stderr)
                    ));
                }
            }
        }
        std::fs::remove_dir_all(&directory).expect("the scratch directory is removed");
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }

    /// The rows where bcc's GCC identity or plain default mode (the Clang
    /// identity without compiler extensions) leaves `main`'s verdict on
    /// purpose, as (table file, identity, row): a `vector_size` that reads
    /// a `const` (or weak `const`, or `const` enumeration) object, which
    /// GCC 14 and Clang 23 refuse and `main`'s token reducer took.
    /// `language-standards.md` lists them.
    const MAIN_CHANGES: [(&str, &str, &str); 4] = [
        ("constant-folding/vector_size", "gcc", "n"),
        ("constant-folding/vector_size", "gcc", "n_mul"),
        ("constant-folding/vector_size", "gcc", "wk"),
        ("constant-folding/vector_size", "gcc", "ee"),
    ];

    /// bcc's GCC identity and plain default mode refuse each table file's
    /// lines that `main` refused, and no others, but for
    /// [`MAIN_CHANGES`]: `main-verdicts.expected` is `main`'s record
    /// (`clang_constant_table.py --main`), frozen, so a change from `main`
    /// shows whatever GCC does.
    #[test]
    fn gcc_identity_and_plain_mode_keep_mains_verdicts() {
        let record = std::fs::read_to_string(fixture("main-verdicts.expected"))
            .expect("main's record is committed");
        let contexts = table();
        let mut mismatches = Vec::new();
        let mut checked = 0_usize;
        for line in record.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let [file, identity, config, recorded] = fields[..] else {
                panic!("a record line has four fields: {line}");
            };
            let flags = CONFIGS
                .iter()
                .find(|(name, _)| *name == config)
                .expect("a recorded mode is the table's")
                .1;
            let (directory, stem) = file.split_once('/').expect("a table file");
            let mode = if identity == "gcc" {
                "--gcc-mode"
            } else {
                "--compiler-identity=clang"
            };
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([mode, "--target=x86_64-unknown-linux-gnu"])
                .args(flags)
                .arg("-fsyntax-only")
                .arg(format!("{stem}.c"))
                .current_dir(fixture(directory))
                .env("NO_COLOR", "1")
                .output()
                .expect("bcc runs");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(!stderr.contains("panicked"), "{file} {config}: {stderr}");
            let mut refused: Vec<usize> = stderr
                .lines()
                .filter(|line| line.contains(": error: ") || line.contains(": fatal error: "))
                .filter_map(|line| line.split(':').nth(1)?.parse().ok())
                .collect();
            refused.sort_unstable();
            refused.dedup();
            let mut expected: Vec<usize> = if recorded == "-" {
                Vec::new()
            } else {
                recorded
                    .split(',')
                    .map(|line| line.parse().expect("a line number"))
                    .collect()
            };
            // The allowed rows take bcc's verdict, whichever it is.
            for &(changed, changed_identity, row) in &MAIN_CHANGES {
                if changed != file || changed_identity != identity {
                    continue;
                }
                let context = &contexts[stem];
                let index = context
                    .rows
                    .iter()
                    .position(|name| name == row)
                    .expect("an allowed row is the table's");
                let line = FIRST_ROW + index;
                expected.retain(|&recorded| recorded != line);
                if refused.contains(&line) {
                    expected.push(line);
                }
            }
            expected.sort_unstable();
            if refused != expected {
                mismatches.push(format!(
                    "{file} {identity} {config}: refused {refused:?}, main {expected:?}"
                ));
            }
            checked += 1;
        }
        assert_eq!(checked, 696, "the record covers every table file");
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }
}
