#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Test harnesses own process output and file paths outside compilation."
)]
mod tests {
    use std::{
        env,
        fs,
        path::PathBuf,
        process::Command,
    };

    #[test]
    fn semantic_inspection_matches_snapshot() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/semantic");
        for (input, snapshot) in [
            ("types.c", "types.stderr"),
            ("expressions.c", "expressions.stderr"),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(["-std=c99", "--semantic-types", input])
                .current_dir(&directory)
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .env_remove("CPATH")
                .env_remove("C_INCLUDE_PATH")
                .output()
                .unwrap();
            assert!(output.status.success(), "semantic inspector process");
            assert!(
                output.stdout.is_empty(),
                "inspection uses existing stderr channel"
            );
            let expected = directory.join(snapshot);
            if env::var_os("BLESS").is_some_and(|v| v == "1") {
                fs::write(&expected, &output.stderr).unwrap();
            }
            assert_eq!(output.stderr, fs::read(expected).unwrap());
            assert!(
                !String::from_utf8_lossy(&output.stderr).contains("error:"),
                "positive declarations and expressions"
            );
        }
    }

    #[test]
    fn semantic_default_and_syntax_only_modes_keep_separate_boundaries() {
        for (flags, diagnosed) in [
            (&[][..], true),
            (&["--syntax-tree"][..], false),
            (&["--raw-syntax"][..], false),
            (&["--tokens"][..], false),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(flags)
                .args(["--input", "int x; double x;\n"])
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .output()
                .unwrap();
            // Only the semantic analysis reports the error, which fails the
            // command; the syntax and token views do not analyze.
            assert_eq!(
                output.status.code(),
                Some(i32::from(diagnosed)),
                "inspection process"
            );
            assert_eq!(
                String::from_utf8_lossy(&output.stderr)
                    .contains("redeclaration has an incompatible type"),
                diagnosed
            );
        }
    }

    /// GCC's identity refuses `__builtin_has_attribute` by name, once a
    /// call whatever its operands, and goes on after it; `__has_builtin`
    /// says it is missing. The Clang identity reports the name as Clang 23
    /// reports an unknown builtin.
    #[test]
    fn has_attribute_is_refused_by_name() {
        let source = "void f(void) __attribute__((noreturn));\nint a = __builtin_has_attribute(f, \
                      noreturn);\nint b = __builtin_has_attribute(int, const) + 1;\nint g(void) { \
                      if (__builtin_has_attribute(f, aligned(8))) return 1; return \
                      __builtin_has_attribute(f, section(\"x\")); }\n#if \
                      __has_builtin(__builtin_has_attribute)\n#error advertised\n#endif\nint \
                      after = undeclared;\n";
        let run = |identity: &str| {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    identity,
                    "-fsyntax-only",
                    "--input",
                    source,
                ])
                .env("NO_COLOR", "1")
                .env_remove("CPATH")
                .env_remove("C_INCLUDE_PATH")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1));
            String::from_utf8_lossy(&output.stderr).into_owned()
        };
        let gcc = run("--compiler-identity=gcc");
        let refusals = gcc
            .matches("error: `__builtin_has_attribute` is not supported")
            .count();
        assert_eq!(refusals, 4, "{gcc}");
        assert!(!gcc.contains("advertised"), "{gcc}");
        // The one other error is the undeclared name after the calls.
        assert_eq!(gcc.matches("error:").count(), 5, "{gcc}");
        assert!(gcc.contains("`undeclared`"), "{gcc}");
        let clang = run("--compiler-identity=clang");
        assert!(
            clang.contains("identifier has no visible declaration: `__builtin_has_attribute`"),
            "{clang}"
        );
        assert!(!clang.contains("advertised"), "{clang}");
        assert!(!clang.contains("not supported"), "{clang}");
    }
}
