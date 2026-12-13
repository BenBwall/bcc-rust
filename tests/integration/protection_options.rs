//! Stack-protector and control-flow-protection options on bcc's own command
//! line: each either has its effect or is refused by name, with the target
//! and back end, for every target and back end. Each target is named, so
//! every case runs on any host; `-S` writes assembly and links nothing.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Tests own command inputs and captured output."
)]

#[cfg(test)]
mod tests {
    use std::process::{
        Command,
        Output,
    };

    const SOURCE: &str = "void g(char *b) { b[0] = 1; }\nint f(void) { char big[100000]; g(big); \
                          return big[5]; }\nint (*p)(void) = f;\nint main(void) { return p(); }\n";

    const TARGETS: [&str; 6] = [
        "x86_64-unknown-linux-gnu",
        "x86_64-unknown-linux-musl",
        "x86_64-w64-windows-gnu",
        "x86_64-pc-windows-msvc",
        "wasm32-unknown-unknown",
        "wasm32-wasip1",
    ];

    fn bcc(args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(args)
            .args(["--input", SOURCE])
            .env("NO_COLOR", "1")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap()
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    /// The back ends `-S` can select for `target`: the WebAssembly one alone
    /// on the wasm32 targets.
    fn back_ends(target: &str) -> &'static [(&'static str, &'static str)] {
        if target.starts_with("wasm32") {
            &[("", "WebAssembly")]
        } else {
            &[("--backend=llvm", "LLVM"), ("--backend=native", "native")]
        }
    }

    /// Whether bcc gives `option`'s protection to `target` with `back_end`:
    /// on Linux, the stack protector with both x86-64 back ends, and page
    /// probes and control-flow protection with LLVM's.
    fn protects(option: &str, target: &str, back_end: &str) -> bool {
        target.contains("linux") && (option.starts_with("-fstack-protector") || back_end == "LLVM")
    }

    #[test]
    fn each_protection_has_its_effect_or_is_refused_by_name() {
        for option in [
            "-fstack-protector",
            "-fstack-protector-strong",
            "-fstack-protector-all",
            "-fstack-protector-explicit",
            "-fstack-clash-protection",
            "-fcf-protection",
            "-fcf-protection=full",
            "-fcf-protection=branch",
            "-fcf-protection=return",
        ] {
            for target in TARGETS {
                let target_flag = format!("--target={target}");
                for &(back_end_flag, back_end) in back_ends(target) {
                    let mut args = vec![target_flag.as_str(), option, "-S", "-o", "-"];
                    if !back_end_flag.is_empty() {
                        args.push(back_end_flag);
                    }
                    let output = bcc(&args);
                    let text = stderr(&output);
                    let case = format!("{option} {target} {back_end}");
                    if protects(option, target, back_end) {
                        assert!(output.status.success(), "{case}: {text}");
                        assert!(!text.contains("no effect"), "{case}: {text}");
                    } else {
                        assert_eq!(output.status.code(), Some(1), "{case}: {text}");
                        let expected = format!(
                            "'{option}' has no effect for target '{target}' with the {back_end} \
                             back end"
                        );
                        assert!(text.contains(&expected), "{case}: {text}");
                        assert!(
                            text.contains("the program would not be protected"),
                            "{case}: {text}"
                        );
                        assert!(output.stdout.is_empty(), "{case}");
                    }
                }
            }
        }
    }

    /// The protections that are given leave their marks in the assembly.
    #[test]
    fn linux_protections_show_in_the_assembly() {
        for target in ["x86_64-unknown-linux-gnu", "x86_64-unknown-linux-musl"] {
            let target = format!("--target={target}");
            for back_end in ["--backend=llvm", "--backend=native"] {
                let output = bcc(&[&target, back_end, "-fstack-protector-all", "-S", "-o", "-"]);
                let text = String::from_utf8_lossy(&output.stdout);
                assert!(text.contains("%fs:40"), "{back_end}: {text}");
            }
            let output = bcc(&[&target, "-fcf-protection=branch", "-S", "-o", "-"]);
            assert!(String::from_utf8_lossy(&output.stdout).contains("endbr64"));
        }
    }

    /// A later `-fno-` option or `-fcf-protection=none` takes the request
    /// back; the interpreter, `--emit=ir` and the inspection views write no
    /// machine code, so they take the options on any target.
    #[test]
    fn withdrawn_requests_and_views_without_machine_code_are_accepted() {
        for target in TARGETS {
            let target = format!("--target={target}");
            for (on, off) in [
                ("-fstack-protector-strong", "-fno-stack-protector"),
                ("-fstack-clash-protection", "-fno-stack-clash-protection"),
                ("-fcf-protection", "-fcf-protection=none"),
            ] {
                let mut args = vec![target.as_str(), on, off, "-S", "-o", "-"];
                if !target.contains("wasm32") {
                    args.push("--backend=native");
                }
                let withdrawn = bcc(&args);
                assert!(
                    withdrawn.status.success(),
                    "{target} {on}: {}",
                    stderr(&withdrawn)
                );
                for view in [&["--emit=ir"][..], &["-fsyntax-only"][..]] {
                    let mut args = vec![target.as_str(), on];
                    args.extend(view);
                    let output = bcc(&args);
                    assert!(
                        output.status.success(),
                        "{target} {on} {view:?}: {}",
                        stderr(&output)
                    );
                }
            }
        }
        let interpreted = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-pc-windows-msvc",
                "-fstack-protector-all",
                "-fcf-protection",
                "-fstack-clash-protection",
                "--interpret",
                "--input",
                "int main(void) { return 7; }\n",
            ])
            .output()
            .unwrap();
        assert_eq!(
            interpreted.status.code(),
            Some(7),
            "{}",
            stderr(&interpreted)
        );
    }

    /// The refusal names the last option that asked for what remains.
    #[test]
    fn the_refusal_names_the_option_that_asked() {
        let output = bcc(&[
            "--target=x86_64-unknown-linux-gnu",
            "--backend=native",
            "-fcf-protection=full",
            "-fcf-protection=none",
            "-fcf-protection=return",
            "-S",
            "-o",
            "-",
        ]);
        let text = stderr(&output);
        assert!(
            text.contains("'-fcf-protection=return' has no effect"),
            "{text}"
        );
        assert_eq!(text.matches("no effect").count(), 1, "{text}");
        let output = bcc(&[
            "--target=x86_64-pc-windows-msvc",
            "-fstack-protector",
            "-fstack-protector-all",
            "-S",
            "-o",
            "-",
        ]);
        let text = stderr(&output);
        assert!(
            text.contains("'-fstack-protector-all' has no effect"),
            "{text}"
        );
        assert_eq!(text.matches("no effect").count(), 1, "{text}");
    }
}
