//! The error limit (`-ferror-limit=N`, `-fmax-errors=N`) on bcc's own
//! command line and in the GCC and Clang personalities, the option values
//! each compiler refuses, and the other driver options this module pins:
//! `-ffp-contract=`, the baseline `-m` options, unknown options,
//! Clang's `#pragma ms_struct`, `//` in a C89 system header, and when
//! `__GCC_HAVE_DWARF2_CFI_ASM` is defined. Each expectation is what Clang
//! 23.1.5 or GCC 14.2 printed for the same input, recorded on 2026-12-17:
//! Clang's driver passes `-ferror-limit 19` and replaces the twentieth error
//! with a fatal error it counts; GCC has no limit unless asked, and stops after
//! the `N`th error with a note. Every test names its target and searches no
//! host headers.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own command inputs and captured output."
)]

#[cfg(test)]
mod tests {
    use std::{
        fmt::Write as _,
        process::{
            Command,
            Output,
        },
    };

    /// Runs bcc's own command line on `source`, given inline, for Linux.
    fn bcc(arguments: &[&str], source: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--target=x86_64-unknown-linux-gnu", "-nostdlibinc"])
            .args(arguments)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .expect("the bcc-rust test binary must run")
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }

    /// `count` declarations, each with a syntax error: `int xN = ;`.
    fn syntax_errors(count: usize) -> String {
        let mut source = String::new();
        for index in 0..count {
            writeln!(source, "int x{index} = ;").unwrap();
        }
        source
    }

    /// The lines of `text` that hold `pattern`, without the snippets
    /// beneath the diagnostics.
    fn count(text: &str, pattern: &str) -> usize {
        text.lines()
            .filter(|line| line.contains(pattern) && !line.starts_with(' '))
            .count()
    }

    #[test]
    fn clang_identity_stops_at_the_twentieth_error_by_default() {
        let output = bcc(&["--diagnostic-format=clang"], &syntax_errors(30));
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(1), "{text}");
        assert_eq!(count(&text, "error: expected expression"), 19, "{text}");
        assert!(
            text.contains(
                "\nfatal error: too many errors emitted, stopping now [-ferror-limit=]\n"
            ),
            "{text}"
        );
        assert!(text.ends_with("\n20 errors generated.\n"), "{text}");
    }

    #[test]
    fn an_explicit_limit_counts_its_fatal_error_and_zero_lifts_it() {
        for (option, shown, total) in [
            ("-ferror-limit=3", 3, "4 errors generated."),
            ("-ferror-limit=0x3", 3, "4 errors generated."),
            ("-ferror-limit=010", 8, "9 errors generated."),
            ("-ferror-limit=0", 30, "30 errors generated."),
            ("-ferror-limit=30", 30, "30 errors generated."),
            // bcc's own command line takes GCC's spelling too.
            ("-fmax-errors=3", 3, "4 errors generated."),
        ] {
            let output = bcc(&["--diagnostic-format=clang", option], &syntax_errors(30));
            let text = stderr(&output);
            assert_eq!(
                count(&text, "error: expected expression"),
                shown,
                "{option}: {text}"
            );
            assert_eq!(
                text.contains("too many errors emitted"),
                shown < 30,
                "{option}: {text}"
            );
            assert!(text.trim_end().ends_with(total), "{option}: {text}");
            assert_eq!(output.status.code(), Some(1), "{option}");
        }
    }

    #[test]
    fn gcc_identity_has_no_limit_unless_asked_and_then_stops_after_it() {
        let gcc = ["--compiler-identity=gcc", "--diagnostic-format=gcc"];
        let output = bcc(&gcc, &syntax_errors(30));
        let text = stderr(&output);
        assert_eq!(count(&text, "error:"), 30, "{text}");
        assert!(!text.contains("terminated"), "{text}");
        let output = bcc(
            &[&gcc[..], &["-fmax-errors=2"]].concat(),
            &syntax_errors(30),
        );
        let text = stderr(&output);
        assert_eq!(count(&text, "error:"), 2, "{text}");
        assert!(
            text.ends_with("\ncompilation terminated due to -fmax-errors=2.\n"),
            "{text}"
        );
        assert_eq!(output.status.code(), Some(1));
        // GCC reads an overlong limit as the largest it holds, and then
        // prints only the line that ends the compilation.
        let output = bcc(
            &[&gcc[..], &["-fmax-errors=99999999999999999999999999"]].concat(),
            &syntax_errors(3),
        );
        assert_eq!(
            stderr(&output),
            "compilation terminated due to -fmax-errors=4294967295.\n"
        );
        assert_eq!(output.status.code(), Some(1));
        // GCC stops after the limit's error even when no other follows.
        let output = bcc(&[&gcc[..], &["-fmax-errors=2"]].concat(), &syntax_errors(2));
        assert!(
            stderr(&output).ends_with("\ncompilation terminated due to -fmax-errors=2.\n"),
            "{}",
            stderr(&output)
        );
    }

    #[test]
    fn warnings_do_not_count_and_errors_from_warnings_do() {
        let source = "int a = ;\n#warning w\nint b = ;\nint c = ;\n";
        let output = bcc(&["--diagnostic-format=clang", "-ferror-limit=2"], source);
        let text = stderr(&output);
        assert_eq!(count(&text, "warning:"), 1, "{text}");
        assert_eq!(count(&text, "error: expected expression"), 2, "{text}");
        assert!(
            text.ends_with("\n1 warning and 3 errors generated.\n"),
            "{text}"
        );
        let output = bcc(
            &["--diagnostic-format=clang", "-ferror-limit=2", "-Werror"],
            source,
        );
        let text = stderr(&output);
        assert_eq!(count(&text, "error: expected expression"), 1, "{text}");
        assert!(text.contains("error: w [-Werror,-W#warnings]"), "{text}");
        assert!(text.ends_with("\n3 errors generated.\n"), "{text}");
    }

    #[test]
    fn semantic_errors_stop_analysis_at_the_limit() {
        let mut source = String::new();
        for index in 0..40 {
            writeln!(source, "int f{index}(void) {{ return undeclared{index}; }}").unwrap();
        }
        let output = bcc(&["--diagnostic-format=clang", "-ferror-limit=5"], &source);
        let text = stderr(&output);
        assert_eq!(
            count(&text, "error: use of undeclared identifier"),
            5,
            "{text}"
        );
        assert!(text.ends_with("\n6 errors generated.\n"), "{text}");
    }

    #[test]
    fn preprocessed_text_continues_past_the_limit() {
        let mut source = String::new();
        for index in 0..30 {
            writeln!(source, "#error e{index}\nint x{index};").unwrap();
        }
        let output = bcc(&["--diagnostic-format=clang", "-E", "-P"], &source);
        let text = stderr(&output);
        assert_eq!(count(&text, "error: #error e"), 19, "{text}");
        assert!(text.ends_with("\n20 errors generated.\n"), "{text}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.matches("int x").count(), 30, "{stdout}");
    }

    #[test]
    fn malformed_limits_are_refused_in_their_compilers_words() {
        for (arguments, message) in [
            (
                &["-ferror-limit=-1"][..],
                "error: invalid integral value '-1' in '-ferror-limit -1'",
            ),
            (
                &["-ferror-limit=4294967296"],
                "error: invalid integral value '4294967296' in '-ferror-limit 4294967296'",
            ),
            (
                &["-fmax-errors=x"],
                "error: argument to '-fmax-errors=' should be a non-negative integer",
            ),
            (
                &["-fmax-errors="],
                "error: missing argument to '-fmax-errors='",
            ),
            (
                &["-fmax-errors=4294967296"],
                "error: argument to '-fmax-errors=' is bigger than 2147483647",
            ),
        ] {
            let output = bcc(arguments, "int x;\n");
            assert_eq!(output.status.code(), Some(1), "{arguments:?}");
            assert_eq!(stderr(&output).trim_end(), message, "{arguments:?}");
        }
    }

    #[test]
    fn personalities_read_their_own_compilers_limit() {
        let source = syntax_errors(30);
        let run = |arguments: &[&str]| {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(arguments)
                .args([
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdinc",
                    "-fsyntax-only",
                    "-x",
                    "c",
                    "-",
                ])
                .env("NO_COLOR", "1")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut child| {
                    use std::io::Write as _;
                    // A personality that refuses an option stops before it
                    // reads its input, which may close the pipe before this
                    // writes: the assertions below read what it said.
                    let written = child.stdin.take().unwrap().write_all(source.as_bytes());
                    if let Err(error) = written
                        && error.kind() != std::io::ErrorKind::BrokenPipe
                    {
                        return Err(error);
                    }
                    child.wait_with_output()
                })
                .unwrap();
            // Each invocation reports errors and exits with 1; a signal or
            // any other status fails, whatever it printed first.
            assert_eq!(
                output.status.code(),
                Some(1),
                "{arguments:?}: {:?}\n{}",
                output.status,
                stderr(&output)
            );
            stderr(&output)
        };
        // Clang leaves GCC's spelling unused.
        let text = run(&["--clang-mode", "-fmax-errors=2"]);
        assert_eq!(count(&text, "error: expected expression"), 19, "{text}");
        let text = run(&["--clang-mode", "-ferror-limit=2"]);
        assert_eq!(count(&text, "error: expected expression"), 2, "{text}");
        assert!(
            text.contains("fatal error: too many errors emitted"),
            "{text}"
        );
        let text = run(&["--gcc-mode", "-fmax-errors=2"]);
        assert_eq!(count(&text, "error:"), 2, "{text}");
        assert!(
            text.ends_with("compilation terminated due to -fmax-errors=2.\n"),
            "{text}"
        );
        let text = run(&["--gcc-mode", "-ferror-limit=2"]);
        assert!(
            text.contains("error: unrecognized command-line option '-ferror-limit=2'"),
            "{text}"
        );
    }

    #[test]
    fn fp_contract_values_are_checked_and_off_withdraws_fast_math_contraction() {
        for value in ["off", "on", "fast", "fast-honor-pragmas"] {
            let option = format!("-ffp-contract={value}");
            let output = bcc(&[&option], "int x;\n");
            assert!(output.status.success(), "{option}: {}", stderr(&output));
        }
        let output = bcc(&["-ffp-contract=bogus"], "int x;\n");
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            stderr(&output).trim_end(),
            "error: unsupported argument 'bogus' to option '-ffp-contract='"
        );
        let output = bcc(
            &[
                "--compiler-identity=gcc",
                "-ffp-contract=fast-honor-pragmas",
            ],
            "int x;\n",
        );
        assert_eq!(
            stderr(&output).trim_end(),
            "error: unknown floating point contraction style 'fast-honor-pragmas'\nnote: valid \
             arguments to '-ffp-contract=' are: fast off on"
        );
        let source = "double f(double a, double b, double c) { return a * b + c; }\n";
        let pragma = "#pragma STDC FP_CONTRACT OFF\ndouble f(double a, double b, double c) { \
                      return a * b + c; }\n";
        let contracts_in = |source: &str, arguments: &[&str]| {
            let output = bcc(&[arguments, &["--emit=llvm", "-O0"]].concat(), source);
            assert!(output.status.success(), "{}", stderr(&output));
            let ir = String::from_utf8_lossy(&output.stdout).into_owned();
            let multiply = ir
                .lines()
                .find(|line| line.contains("fmul"))
                .unwrap_or_else(|| panic!("{ir}"))
                .to_owned();
            multiply.contains("contract") || multiply.contains(" fast ")
        };
        let contracts = |arguments: &[&str]| contracts_in(source, arguments);
        assert!(contracts(&["-ffast-math"]));
        assert!(!contracts(&["-ffast-math", "-ffp-contract=off"]));
        assert!(!contracts(&["-ffast-math", "-ffp-contract=on"]));
        // Clang's `-ffast-math` implies `-ffp-contract=fast` over an earlier
        // one; GCC's leaves the contraction mode alone.
        assert!(contracts(&["-ffp-contract=off", "-ffast-math"]));
        assert!(!contracts(&[
            "--compiler-identity=gcc",
            "-ffp-contract=off",
            "-ffast-math"
        ]));
        // `fast` permits contraction on its own, as Clang 23 does; `on`
        // asks for none bcc must make; `fast-honor-pragmas` gives the
        // permission up for a unit with `#pragma STDC FP_CONTRACT`.
        assert!(contracts(&["-ffp-contract=fast"]));
        assert!(contracts(&["-ffp-contract=fast-honor-pragmas"]));
        assert!(!contracts(&["-ffp-contract=on"]));
        assert!(!contracts(&[]));
        assert!(contracts_in(pragma, &["-ffp-contract=fast"]));
        assert!(!contracts_in(pragma, &["-ffp-contract=fast-honor-pragmas"]));
        assert!(!contracts_in(
            pragma,
            &["-ffast-math", "-ffp-contract=fast-honor-pragmas"]
        ));
        assert!(!contracts(&["-ffast-math", "-fno-fast-math"]));
        // `#pragma clang fp contract(off)`, and `reassociate(off)` or
        // `reciprocal(off)` with them, withdraw the permissions anywhere in
        // the unit: bcc applies them to the whole unit, so it never fuses
        // where a pragma forbids it.
        let clang_off = format!("#pragma clang fp contract(off)\n{source}");
        for arguments in [
            &["-ffp-contract=fast"][..],
            &["-ffp-contract=fast-honor-pragmas"],
            &["-ffast-math"],
        ] {
            assert!(!contracts_in(&clang_off, arguments), "{arguments:?}");
        }
        assert!(contracts_in(
            "#pragma clang fp contract(fast)\ndouble f(double a, double b, double c) { return a * \
             b + c; }\n",
            &["-ffp-contract=fast"]
        ));
    }

    /// The `#pragma clang fp` settings bcc cannot apply are named, never
    /// dropped silently; the ones it can apply are taken without a word.
    #[test]
    fn clang_fp_pragmas_bcc_cannot_apply_are_named() {
        let output = bcc(
            &["--diagnostic-format=clang", "-fno-caret-diagnostics"],
            "#pragma clang fp exceptions(strict) eval_method(double) reassociate(off)\n#pragma \
             clang fp reciprocal(off) contract(on)\nint x;\n",
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(
            stderr(&output),
            "<input>:1:18: warning: '#pragma clang fp exceptions(strict)' is not applied \
             [-Wignored-pragmas]\n<input>:1:37: warning: '#pragma clang fp eval_method(double)' \
             is not applied [-Wignored-pragmas]\n"
        );
    }

    #[test]
    fn baseline_machine_options_are_what_x86_64_code_is() {
        for option in [
            "-msse2", "-msse", "-mmmx", "-mfxsr", "-m80387", "-mx87", "-m64",
        ] {
            let output = bcc(&[option], "int x;\n");
            assert!(output.status.success(), "{option}: {}", stderr(&output));
        }
        for (option, why) in [
            (
                "-mno-sse2",
                "bcc's x86-64 code uses the baseline instruction set",
            ),
            (
                "-mno-mmx",
                "bcc's x86-64 code uses the baseline instruction set",
            ),
            ("-m32", "bcc's x86 targets are 64-bit"),
        ] {
            let output = bcc(&[option], "int x;\n");
            assert_eq!(output.status.code(), Some(1), "{option}");
            assert_eq!(
                stderr(&output).trim_end(),
                format!("error: '{option}' is not supported: {why}")
            );
        }
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=wasm32-unknown-unknown",
                "-msse2",
                "--input",
                "int x;",
            ])
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert_eq!(
            stderr(&output).trim_end(),
            "error: unsupported option '-msse2' for target 'wasm32-unknown-unknown'"
        );
    }

    /// `-mtail-call` and `-mno-tail-call` select a WebAssembly feature:
    /// another target refuses them as Clang does, and GCC knows neither.
    #[test]
    fn tail_call_options_belong_to_webassembly() {
        for option in ["-mtail-call", "-mno-tail-call"] {
            for (identity, message) in [
                (
                    "--compiler-identity=clang",
                    format!(
                        "error: unsupported option '{option}' for target \
                         'x86_64-unknown-linux-gnu'"
                    ),
                ),
                (
                    "--compiler-identity=gcc",
                    format!("error: unrecognized command-line option '{option}'"),
                ),
            ] {
                let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args([
                        "--target=x86_64-unknown-linux-gnu",
                        identity,
                        option,
                        "--input",
                        "int x;",
                    ])
                    .env("NO_COLOR", "1")
                    .output()
                    .unwrap();
                assert_eq!(output.status.code(), Some(1), "{option} {identity}");
                assert_eq!(stderr(&output).trim_end(), message);
            }
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--target=wasm32-unknown-unknown",
                    "-mtail-call",
                    option,
                    "-E",
                    "--input",
                    "__wasm_tail_call__",
                ])
                .env("NO_COLOR", "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{option}: {}", stderr(&output));
            let expanded = String::from_utf8_lossy(&output.stdout);
            let want = if option == "-mtail-call" {
                "1"
            } else {
                "__wasm_tail_call__"
            };
            assert_eq!(
                expanded.lines().last().map(str::trim),
                Some(want),
                "{option}"
            );
        }
    }

    #[test]
    fn unknown_options_are_named_as_the_identity_names_them() {
        let output = bcc(&["-fbogus"], "int x;\n");
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            stderr(&output).trim_end(),
            "error: unknown argument: '-fbogus'"
        );
        let output = bcc(&["--compiler-identity=gcc", "-mbogus"], "int x;\n");
        assert_eq!(
            stderr(&output).trim_end(),
            "error: unrecognized command-line option '-mbogus'"
        );
    }

    /// Clang 23 lays each record out as these sizes say: `#pragma ms_struct
    /// on` gives the records defined after it Microsoft's bit-field layout,
    /// and `off` or `reset` take it back, as the record's opening brace sees
    /// them; GCC knows no such pragma on Linux.
    #[test]
    fn ms_struct_pragma_sets_the_layout_of_later_definitions() {
        let source = "#pragma ms_struct on\nstruct S { unsigned char a : 4; unsigned int b : 4; \
                      };\n#pragma ms_struct off\nstruct T { unsigned char a : 4; unsigned int b : \
                      4; };\n#pragma ms_struct on\nstruct U;\n#pragma ms_struct off\nstruct U { \
                      unsigned char a : 4; unsigned int b : 4; };\n#pragma ms_struct on\nstruct \
                      __attribute__((gcc_struct)) G { unsigned char a : 4; unsigned int b : 4; \
                      };\n#pragma ms_struct reset\nstruct V { unsigned char a : 4; unsigned int b \
                      : 4; };\n_Static_assert(sizeof(struct S) == 8, \
                      \"S\");\n_Static_assert(sizeof(struct T) == 4, \
                      \"T\");\n_Static_assert(sizeof(struct U) == 4, \
                      \"U\");\n_Static_assert(sizeof(struct G) == 4, \
                      \"G\");\n_Static_assert(sizeof(struct V) == 4, \"V\");\n";
        let output = bcc(&[], source);
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(stderr(&output), "");
        // `off` restores `-mms-bitfields`.
        let flipped = source
            .replace("== 4, \"T\"", "== 8, \"T\"")
            .replace("== 4, \"U\"", "== 8, \"U\"")
            .replace("== 4, \"V\"", "== 8, \"V\"");
        let output = bcc(&["-mms-bitfields"], &flipped);
        assert!(output.status.success(), "{}", stderr(&output));
        let gcc = "#pragma ms_struct on\nstruct S { unsigned char a : 4; unsigned int b : 4; \
                   };\n_Static_assert(sizeof(struct S) == 4, \"S\");\n";
        let output = bcc(&["--compiler-identity=gcc", "-Wunknown-pragmas"], gcc);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("ignoring '#pragma ms_struct on'"),
            "{}",
            stderr(&output)
        );
    }

    /// On MinGW bcc lays records out as MinGW-w64 GCC does, so a
    /// `#pragma ms_struct on` that would change them under
    /// `-mno-ms-bitfields` is named and not applied.
    #[test]
    fn ms_struct_pragma_is_not_applied_on_mingw() {
        let source = "#pragma ms_struct on\nstruct S { unsigned char a : 4; unsigned int b : 4; \
                      };\n_Static_assert(sizeof(struct S) == 4, \"S\");\n";
        let output = bcc(
            &[
                "--target=x86_64-w64-windows-gnu",
                "--diagnostic-format=clang",
                "-fno-caret-diagnostics",
                "-mno-ms-bitfields",
            ],
            source,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(
            stderr(&output),
            "<input>:1:9: warning: '#pragma ms_struct on' is not applied on MinGW targets \
             [-Wignored-pragmas]\n"
        );
        // Where MinGW's records are already Microsoft's, `on` changes nothing.
        let output = bcc(
            &["--target=x86_64-w64-windows-gnu"],
            &source.replace("== 4", "== 8"),
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(stderr(&output), "");
    }

    #[test]
    fn malformed_ms_struct_pragmas_are_ignored_with_clangs_warning() {
        let output = bcc(
            &["--diagnostic-format=clang", "-fno-caret-diagnostics"],
            "#pragma ms_struct\n#pragma ms_struct ON\n#pragma ms_struct on x\n#define OFF \
             off\n#pragma ms_struct OFF\nstruct S { unsigned char a : 4; unsigned int b : 4; \
             };\n_Static_assert(sizeof(struct S) == 4, \"S\");\n",
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(
            stderr(&output),
            "<input>:1:18: warning: incorrect use of '#pragma ms_struct on|off' - ignored \
             [-Wignored-pragmas]\n<input>:2:19: warning: incorrect use of '#pragma ms_struct \
             on|off' - ignored [-Wignored-pragmas]\n<input>:3:22: warning: extra tokens at end of \
             '#pragma ms_struct' - ignored [-Wignored-pragmas]\n"
        );
    }

    /// A header found through `-isystem` may use `//` comments in strict
    /// C89, as GCC 14 and Clang 23 take them there silently: GCC even
    /// before `*` and in a directive, where user code has a division,
    /// Clang by its own rule, which keeps `//*` a division.
    #[test]
    fn line_comments_in_a_c89_system_header_are_comments() {
        let directory =
            std::env::temp_dir().join(format!("bcc-c89-system-header-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let header = directory.join("comments.h");
        std::fs::write(
            &header,
            "// leading\nint before; // trailing\nint dv = 4 //**/ 2\n;\n#define M 6 // in a \
             directive\nint dm = M;\n",
        )
        .unwrap();
        let directory_argument = directory.to_str().unwrap();
        for (identity, divided) in [("gcc", "int dv = 4\n"), ("clang", "int dv = 4 / 2\n")] {
            let output = bcc(
                &[
                    &format!("--compiler-identity={identity}"),
                    "--std=c89",
                    "-pedantic-errors",
                    "-isystem",
                    directory_argument,
                    "-E",
                    "-P",
                ],
                "#include <comments.h>\n",
            );
            assert!(output.status.success(), "{identity}: {}", stderr(&output));
            assert_eq!(stderr(&output), "", "{identity}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!("int before;\n{divided};\nint dm = 6;\n"),
                "{identity}"
            );
        }
        drop(std::fs::remove_file(header));
        drop(std::fs::remove_dir(directory));
    }

    /// GCC 14 and Clang 23 define `__GCC_HAVE_DWARF2_CFI_ASM` on ELF
    /// targets when functions have unwind tables or `-g` describes their
    /// frames, the cases in which they write `.cfi_*` directives.
    #[test]
    fn dwarf2_cfi_asm_follows_the_unwind_tables_and_debug_information() {
        for (target, options, defined) in [
            ("x86_64-unknown-linux-gnu", &[][..], true),
            (
                "x86_64-unknown-linux-gnu",
                &["-fno-asynchronous-unwind-tables"],
                false,
            ),
            (
                "x86_64-unknown-linux-gnu",
                &["-fno-asynchronous-unwind-tables", "-g"],
                true,
            ),
            (
                "x86_64-unknown-linux-gnu",
                &["-fno-asynchronous-unwind-tables", "-funwind-tables"],
                true,
            ),
            (
                "x86_64-unknown-linux-gnu",
                &["-fno-asynchronous-unwind-tables", "-fexceptions"],
                true,
            ),
            (
                "x86_64-unknown-linux-gnu",
                &["-fno-asynchronous-unwind-tables", "-g", "-g0"],
                false,
            ),
            ("x86_64-w64-mingw32", &[], false),
            ("wasm32-unknown-unknown", &[], false),
        ] {
            for identity in ["clang", "gcc"] {
                let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args([
                        &format!("--target={target}"),
                        &format!("--compiler-identity={identity}"),
                        "-nostdlibinc",
                        "-E",
                        "-dM",
                    ])
                    .args(options)
                    .args(["--input", ""])
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{}", stderr(&output));
                assert_eq!(
                    String::from_utf8_lossy(&output.stdout)
                        .contains("#define __GCC_HAVE_DWARF2_CFI_ASM 1\n"),
                    defined,
                    "{target} {identity} {options:?}"
                );
            }
        }
    }

    /// Clang 23 replaces only an error with its limit's fatal error: a
    /// fatal error of its own, such as a missing header, still ends the
    /// unit in its own words, counted, in every view.
    #[test]
    fn a_genuine_fatal_error_is_not_replaced_by_the_limit() {
        let first = "#error first\n#include \"nonexisting.h\"\n";
        let formats: [(&[&str], &str); 3] = [
            (&[], "error: cannot find header `nonexisting.h`"),
            (
                &["--diagnostic-format=clang", "-fno-caret-diagnostics"],
                "fatal error: 'nonexisting.h' file not found",
            ),
            (
                &["--diagnostic-format=gcc", "-fno-caret-diagnostics"],
                "fatal error: nonexisting.h: No such file or directory",
            ),
        ];
        for (format, missing) in formats {
            for view in [
                &[][..],
                &["-E"],
                &["--tokens"],
                &["--syntax-tree"],
                &["--semantic-types"],
            ] {
                let output = bcc(&[format, &["-ferror-limit=1"], view].concat(), first);
                let text = stderr(&output);
                assert!(text.contains(missing), "{format:?} {view:?}: {text}");
                assert!(
                    !text.contains("too many errors"),
                    "{format:?} {view:?}: {text}"
                );
                assert_eq!(output.status.code(), Some(1), "{format:?} {view:?}");
            }
        }
        let output = bcc(
            &[
                "--diagnostic-format=clang",
                "-fno-caret-diagnostics",
                "-ferror-limit=1",
            ],
            "#error a\n#error b\n#include \"nonexisting.h\"\n",
        );
        let text = stderr(&output);
        assert!(text.contains("too many errors emitted"), "{text}");
        assert!(!text.contains("file not found"), "{text}");
    }

    /// Clang reads only the last `-ferror-limit=`; GCC every `-fmax-errors=`.
    #[test]
    fn only_clangs_last_error_limit_is_read() {
        let output = bcc(&["-ferror-limit=-1", "-ferror-limit=2"], "int x;\n");
        assert!(output.status.success(), "{}", stderr(&output));
        let output = bcc(&["-ferror-limit=2", "-ferror-limit=-1"], "int x;\n");
        assert_eq!(output.status.code(), Some(1));
        let output = bcc(&["-fmax-errors=x", "-fmax-errors=2"], "int x;\n");
        assert_eq!(output.status.code(), Some(1));
    }

    /// Clang 23 refuses `#pragma ms_struct` in a record's body and carries
    /// none of it out.
    #[test]
    fn ms_struct_pragma_in_a_record_body_is_an_error() {
        let output = bcc(
            &["--diagnostic-format=clang", "-fno-caret-diagnostics"],
            "struct S { char x;\n#pragma ms_struct on\nchar y; };\nunion W { int a;\n#pragma \
             ms_struct on\n};\nstruct T { unsigned char a : 4; unsigned int b : 4; \
             };\n_Static_assert(sizeof(struct T) == 4, \"T\");\n",
        );
        assert_eq!(
            stderr(&output),
            "<input>:2:9: error: this pragma cannot appear in struct declaration\n<input>:5:9: \
             error: this pragma cannot appear in union declaration\n"
        );
    }

    /// `-fno-dwarf2-cfi-asm` takes `__GCC_HAVE_DWARF2_CFI_ASM` away, as in GCC
    /// and Clang, and so does the in-process object writer, which encodes no
    /// inline assembly, so code the macro guards still compiles there.
    #[test]
    fn dwarf2_cfi_asm_is_withdrawn_where_inline_cfi_cannot_be_written() {
        let defines = |arguments: &[&str]| {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(arguments)
                .args([
                    "-E",
                    "-dM",
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdinc",
                    "-x",
                    "c",
                    "-",
                ])
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", stderr(&output));
            String::from_utf8_lossy(&output.stdout).contains("__GCC_HAVE_DWARF2_CFI_ASM")
        };
        assert!(defines(&[]));
        for personality in [&[][..], &["--gcc-mode"], &["--clang-mode"]] {
            assert!(!defines(&[personality, &["-fno-dwarf2-cfi-asm"]].concat()));
            assert!(!defines(
                &[personality, &["-g", "-fno-dwarf2-cfi-asm"]].concat()
            ));
            assert!(defines(
                &[personality, &["-fno-dwarf2-cfi-asm", "-fdwarf2-cfi-asm"]].concat()
            ));
        }
        let object = std::env::temp_dir().join(format!("bcc-cfi-{}.o", std::process::id()));
        let output = bcc(
            &[
                "--backend=native",
                "--native-object",
                "-c",
                "-o",
                object.to_str().unwrap(),
            ],
            "int f(int x) {\n#ifdef __GCC_HAVE_DWARF2_CFI_ASM\n  __asm__ volatile \
             (\".cfi_remember_state\\n.cfi_restore_state\");\n#endif\n  return x + 1;\n}\n",
        );
        drop(std::fs::remove_file(&object));
        assert!(output.status.success(), "{}", stderr(&output));
    }

    /// Clang takes `-m80387`, an alias of `-mx87` its option list omits.
    #[test]
    fn clang_personality_takes_the_80387_alias() {
        let run = |option: &str| {
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    "--clang-mode",
                    "-fsyntax-only",
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdinc",
                    option,
                    "-x",
                    "c",
                    "-",
                ])
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap()
        };
        assert!(run("-m80387").status.success());
        let refused = run("-mno-80387");
        assert_eq!(refused.status.code(), Some(1));
        assert!(
            stderr(&refused).contains("'-mno-80387' is not supported"),
            "{}",
            stderr(&refused)
        );
    }
}
