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
}
