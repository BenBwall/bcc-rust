//! `-Wcast-qual` over 1,681 casts: each of 41 pointer and array types, with
//! `const`, `volatile`, `restrict` and `_Atomic` at each level, cast to each
//! (`tests/fixtures/cast_qual/grid.c`, one cast a line, from the review of
//! 18 December 2026). The lines each compiler warns on are recorded beside it
//! (`grid.clang` from Clang 23.1.5, `grid.gcc` from GCC 14.2, the same at
//! `-std=c17` and `-std=c23`), and bcc's identities warn on exactly those.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and fixture text."
)]
mod tests {
    use std::{
        collections::BTreeSet,
        path::PathBuf,
        process::Command,
    };

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/cast_qual")
            .join(name)
    }

    /// The recorded lines a compiler warns on.
    fn recorded(name: &str) -> BTreeSet<u32> {
        std::fs::read_to_string(fixture(name))
            .unwrap()
            .lines()
            .filter(|line| !line.starts_with('#'))
            .flat_map(|line| line.split_whitespace().map(|n| n.parse().unwrap()))
            .collect()
    }

    /// The lines of `grid.c` bcc warns on under `identity` and `standard`.
    fn warned(identity: &str, standard: &str) -> BTreeSet<u32> {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                &format!("--compiler-identity={identity}"),
                &format!("--diagnostic-format={identity}"),
                "--compiler-extensions",
                "--target=x86_64-unknown-linux-gnu",
                "-nostdlibinc",
                &format!("-std={standard}"),
                "-fsyntax-only",
                "-Wcast-qual",
                "grid.c",
            ])
            .current_dir(fixture(""))
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .filter(|line| line.starts_with("grid.c:") && line.ends_with("[-Wcast-qual]"))
            .map(|line| line.split(':').nth(1).unwrap().parse().unwrap())
            .collect()
    }

    #[test]
    fn casts_warn_where_each_compiler_warns() {
        for (identity, reference) in [("clang", "grid.clang"), ("gcc", "grid.gcc")] {
            let expected = recorded(reference);
            for standard in ["c17", "c23"] {
                let found = warned(identity, standard);
                let extra: Vec<_> = found.difference(&expected).collect();
                let missed: Vec<_> = expected.difference(&found).collect();
                assert!(
                    extra.is_empty() && missed.is_empty(),
                    "{identity} -std={standard}: extra lines {extra:?}, missed lines {missed:?}"
                );
            }
        }
    }
}
