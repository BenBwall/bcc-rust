//! Which array bounds Clang folds in a variably modified type, over the
//! table `scripts/clang_constant_table.py` records in
//! `tests/fixtures/semantic/declarator-shapes/` (a file per context, a row
//! per line) and `declarator-shapes.expected`: every chain of up to four
//! pointer, array and function derivations whose bound reads a `const`
//! object (or an address difference), declared in each storage class at
//! file and block scope, with and without an initializer, as a parameter,
//! a member and in each type name. bcc's Clang identity refuses the rows
//! Clang 23 refuses and gives its "variable length array folded to constant
//! array" warnings on every row (`Sema::tryToFixVariablyModifiedVarType`).
//! C99: §6.7.5.2 paragraphs 2 and 4, pp. 116-117; PDF pp. 128-129.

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

    /// The line of the first row of each context's file, after the
    /// declarations its rows share.
    const FIRST_ROW: usize = 4;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/semantic")
            .join(name)
    }

    /// The table: per context, its rows in file order as (shape, Clang
    /// refuses the line, its folding warnings as `column:text`).
    fn table() -> BTreeMap<String, Vec<(String, bool, String)>> {
        let text = std::fs::read_to_string(fixture("declarator-shapes.expected"))
            .expect("the table is committed");
        let mut contexts: BTreeMap<String, Vec<(String, bool, String)>> = BTreeMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            contexts.entry(fields[0].to_owned()).or_default().push((
                fields[1].to_owned(),
                fields[2] == "clang=error",
                fields[3].to_owned(),
            ));
        }
        contexts
    }

    #[test]
    fn variably_modified_types_fold_as_clang_does() {
        let mut mismatches = Vec::new();
        let mut checked = 0_usize;
        for (name, rows) in table() {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--clang-mode",
                    "--target=x86_64-unknown-linux-gnu",
                    "-std=gnu17",
                    "-fsyntax-only",
                    "-ferror-limit=0",
                ])
                .arg(format!("{name}.c"))
                .current_dir(fixture("declarator-shapes"))
                .env("NO_COLOR", "1")
                .output()
                .expect("bcc runs");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(!stderr.contains("panicked"), "{name}: {stderr}");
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
            for (index, (shape, clang_error, expected)) in rows.iter().enumerate() {
                let (error, warnings) = found.remove(&(FIRST_ROW + index)).unwrap_or_default();
                let warnings = if warnings.is_empty() {
                    "-".to_owned()
                } else {
                    warnings.join(" | ")
                };
                if error != *clang_error || warnings != *expected {
                    mismatches.push(format!(
                        "{name} {shape}: error {error} (Clang {clang_error}), warnings {warnings} \
                         (Clang {expected})"
                    ));
                }
                checked += 1;
            }
        }
        assert!(checked > 4000, "the table has its rows: {checked}");
        assert!(
            mismatches.is_empty(),
            "{} of {checked} rows differ from Clang's:\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }

    /// Tables of function pointers whose bound reads a `const` object, a
    /// shape common in real code deeper than the table's four derivations
    /// (a typedef name's own counted): Clang 23 folds each to a constant
    /// array with a warning, and bcc keeps `main`'s rules there, which
    /// fold it too, so the table is a global of constant size under each
    /// identity. C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129.
    #[test]
    fn function_pointer_tables_keep_a_constant_bound() {
        let sources = [
            (
                "handlers",
                "typedef void (*handler)(int);\nstatic void on(int s) { (void)s; }\nstatic \
                 handler pick(int s) { (void)s; return on; }\nconst int NSIG_ = 4;\nhandler \
                 (*table[NSIG_])(int) = { pick, pick, pick, pick };\nvoid \
                 (*(*raw[NSIG_])(int))(int) = { pick, pick };\n",
                [
                    "@table = global <{ ptr, ptr, ptr, ptr }>",
                    "@raw = global <{ ptr, ptr, [16 x i8] }>",
                ],
            ),
            (
                "getters",
                "const int N = 2;\nstatic char *names[] = { \"a\", \"b\" };\nstatic char \
                 **get(void) { return names; }\nchar **(*getters[N])(void) = { get, get };\nchar \
                 **(*(*more[N]))(void) = { 0 };\n",
                [
                    "@getters = global <{ ptr, ptr }>",
                    "@more = global [16 x i8]",
                ],
            ),
        ];
        let directory =
            std::env::temp_dir().join(format!("bcc-declarator-tables-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("a scratch directory");
        let mut failures = Vec::new();
        for (name, source, globals) in sources {
            let path = directory.join(format!("{name}.c"));
            std::fs::write(&path, source).expect("the source is written");
            for mode in [
                &["--compiler-identity=clang", "--compiler-extensions"][..],
                &["--compiler-identity=gcc", "--compiler-extensions"][..],
                &["--compiler-identity=clang"][..],
            ] {
                let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args(mode)
                    .args(["--target=x86_64-unknown-linux-gnu", "--emit=llvm"])
                    .arg(&path)
                    .env("NO_COLOR", "1")
                    .output()
                    .expect("bcc runs");
                let module = String::from_utf8_lossy(&output.stdout);
                if !output.status.success() || globals.iter().any(|global| !module.contains(global))
                {
                    failures.push(format!(
                        "{name} {mode:?}: {}\n{module}",
                        String::from_utf8_lossy(&output.stderr)
                    ));
                }
            }
        }
        std::fs::remove_dir_all(&directory).expect("the scratch directory is removed");
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Declarators of five to eight derivations, and declarations with
    /// thread storage, lie outside the measured shapes, so bcc analyzes
    /// them by `main`'s rules unchanged: `deep-declarators.expected` is
    /// `main`'s record of their diagnostics
    /// (`clang_constant_table.py --main`), frozen, over each kind of bound
    /// in each storage class, scope and type-name context, and the Clang
    /// identity gives exactly those.
    /// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
    #[test]
    fn deep_declarators_keep_mains_diagnostics() {
        let text = std::fs::read_to_string(fixture("deep-declarators.expected"))
            .expect("main's record is committed");
        let prelude = std::fs::read_to_string(fixture("deep-declarators").join("file.c"))
            .expect("the sources are committed");
        let first_row = prelude
            .lines()
            .position(|line| line.starts_with("typedef int (*fp)"))
            .expect("the prelude ends with its typedefs")
            + 2;
        let modes: [(&str, &[&str]); 3] = [
            ("gnu17", &["-std=gnu17"]),
            ("pedantic", &["-std=gnu17", "-pedantic"]),
            ("c99", &["-std=c99"]),
        ];
        let mut expected: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            expected
                .entry((fields[0].to_owned(), fields[2].to_owned()))
                .or_default()
                .push((fields[1].to_owned(), fields[3].to_owned()));
        }
        let mut mismatches = Vec::new();
        let mut checked = 0_usize;
        for ((context, mode), rows) in &expected {
            let flags = modes
                .iter()
                .find(|(name, _)| name == mode)
                .expect("a recorded mode")
                .1;
            let source = fixture("deep-declarators").join(format!("{context}.c"));
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--compiler-identity=clang",
                    "--compiler-extensions",
                    "--diagnostic-format=clang",
                    "--target=x86_64-unknown-linux-gnu",
                ])
                .args(flags)
                .arg("-fsyntax-only")
                .arg(format!("{context}.c"))
                .current_dir(fixture("deep-declarators"))
                .env("NO_COLOR", "1")
                .output()
                .expect("bcc runs");
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(!stderr.contains("panicked"), "{context} {mode}: {stderr}");
            let mut found: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            for line in stderr.lines() {
                let mut parts = line.splitn(5, ':');
                let (Some(_), Some(row), Some(column), Some(kind), Some(rest)) = (
                    parts.next(),
                    parts.next(),
                    parts.next(),
                    parts.next(),
                    parts.next(),
                ) else {
                    continue;
                };
                let (Ok(row), Ok(_)) = (row.parse::<usize>(), column.parse::<usize>()) else {
                    continue;
                };
                let kind = kind.trim();
                if !matches!(kind, "error" | "warning" | "note") {
                    continue;
                }
                found.entry(row).or_default().push(format!(
                    "{column}:{kind}:{}",
                    rest.strip_prefix(' ').unwrap_or(rest)
                ));
            }
            // A row left out at file scope (its bound needs a function) has
            // a blank line and no record, so the rows are found by name.
            let source_text = std::fs::read_to_string(&source).expect("the source is committed");
            let lines: Vec<&str> = source_text.lines().collect();
            let mut recorded = rows.iter();
            for (index, line) in lines.iter().enumerate().skip(first_row - 1) {
                if line.is_empty() {
                    continue;
                }
                let Some((name, diagnostics)) = recorded.next() else {
                    break;
                };
                let given = found
                    .get(&(index + 1))
                    .map_or_else(|| "-".to_owned(), |list| list.join(" | "));
                if &given != diagnostics {
                    mismatches.push(format!(
                        "{context} {name} {mode}: {given}, main's {diagnostics}"
                    ));
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 1359, "the record has its rows");
        assert!(
            mismatches.is_empty(),
            "{} of {checked} rows differ:\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }
}
