//! A `case` value that overflows (`1 << 31`, `INT_MAX + 1`) is no integer
//! constant expression, but GCC and Clang take its folded value in every
//! language mode, with at most a pedantic or overflow warning. bcc took it
//! only in the GNU modes; under ISO ones the label kept no value, and lowering
//! stopped with an internal error for a case without its dispatch block.
//! C99: §6.6p4, p. 95; PDF p. 107; §6.8.4.2p3, p. 134; PDF p. 146.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and fixture text."
)]
mod tests {
    use std::process::Command;

    #[test]
    fn overflowing_case_values_lower_in_every_mode() {
        let sources = [
            "int f(int x) { switch (x) { case (1 << 31): return 1; } return 0; }",
            "int f(int x) { switch (x) { case 2147483647 + 1: return 1; } return 0; }",
            "int f(int x) { switch (x) { case 1: case (1 << 31): return 1; default: return 2; } }",
        ];
        let scratch = std::env::temp_dir().join(format!("bcc-case-labels-{}", std::process::id()));
        std::fs::create_dir_all(&scratch).unwrap();
        for (index, source) in sources.iter().enumerate() {
            let path = scratch.join(format!("case{index}.c"));
            std::fs::write(&path, source).unwrap();
            for identity in ["gcc", "clang"] {
                for standard in ["c99", "c17", "c23", "gnu17"] {
                    let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                        .arg(format!("--compiler-identity={identity}"))
                        .args(["--target=x86_64-unknown-linux-gnu", "--emit=ir"])
                        .arg(format!("-std={standard}"))
                        .arg(&path)
                        .env("NO_COLOR", "1")
                        .output()
                        .unwrap();
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    assert!(
                        output.status.success() && !stderr.contains("internal error"),
                        "{identity} -std={standard}: {source}\n{stderr}"
                    );
                    assert!(
                        String::from_utf8_lossy(&output.stdout).contains("2147483648"),
                        "{identity} -std={standard}: the case value is dispatched: {source}"
                    );
                }
            }
        }
        std::fs::remove_dir_all(&scratch).unwrap();
    }
}
