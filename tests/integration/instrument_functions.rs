//! `-finstrument-functions`: the entry and exit calls on both back ends and
//! in the interpreter, the IR lowering writes for them, and the functions
//! and targets refused by name.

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
        process::{
            Command,
            Output,
        },
        sync::atomic::{
            AtomicU32,
            Ordering,
        },
    };

    use crate::native::run_native;

    const TARGET: &str = "--target=x86_64-unknown-linux-gnu";

    /// The fixture logs every call of the two routines and checks the log:
    /// a call's entry and exit with its address and call site, an early
    /// `return`, a structure result, the closing brace, a cleanup that runs
    /// before the exit, and a `no_instrument_function` caller. It exits 0,
    /// or the number of the check that failed, in the interpreter under
    /// both identities, with and without bcc's optimizer.
    #[test]
    fn the_interpreter_runs_the_calls() {
        let source = fixture();
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for opt in ["--opt=none", "--opt=bcc"] {
                let run = bcc(&[
                    TARGET,
                    "-nostdlibinc",
                    identity,
                    opt,
                    "-finstrument-functions",
                    "--interpret",
                    source.as_str(),
                ]);
                assert_eq!(
                    run.status.code(),
                    Some(0),
                    "{identity} {opt}: {}",
                    text(&run.stderr)
                );
            }
        }
    }

    /// The same fixture compiled by each back end, with and without bcc's
    /// optimizer, runs on an x86-64 GNU/Linux host.
    #[test]
    fn programs_call_the_routines_on_both_back_ends() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            eprintln!("skipping: the programs run on x86-64 GNU/Linux");
            return;
        }
        let source = fixture();
        for backend in ["--backend=llvm", "--backend=native"] {
            for opt in [&["--opt=none"][..], &["--opt=bcc", "-O2"]] {
                let executable = temporary("instrumented.exe");
                let built = bcc(&[
                    &[
                        TARGET,
                        backend,
                        "-finstrument-functions",
                        source.as_str(),
                        "-o",
                        executable.to_str().unwrap(),
                    ][..],
                    opt,
                ]
                .concat());
                assert!(
                    built.status.success(),
                    "{backend} {opt:?}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{backend} {opt:?}");
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// Each instrumented function computes its address and call site once
    /// at entry, and each return passes them to the exit routine;
    /// `no_instrument_function` leaves a function as it is without the
    /// option, `-fno-instrument-functions` after the option turns it off,
    /// and the Windows targets get the calls too.
    #[test]
    fn lowering_writes_the_calls() {
        let source = "__attribute__((no_instrument_function)) int g(int x) { return x; }\nint \
                      f(int x) { if (x) return g(x); return 1; }\n";
        let ir = |extra: &[&str]| {
            let output = bcc(&[
                &[TARGET, "-nostdlibinc", "--emit=ir", "--input", source][..],
                extra,
            ]
            .concat());
            assert!(output.status.success(), "{}", text(&output.stderr));
            text(&output.stdout)
        };
        let instrumented = ir(&["-finstrument-functions"]);
        let function = |name: &str| {
            let start = instrumented
                .find(&format!("@{name}("))
                .unwrap_or_else(|| panic!("{instrumented}"));
            let end = instrumented[start..]
                .find("\n}")
                .map_or(instrumented.len(), |end| start + end);
            instrumented[start..end].to_owned()
        };
        let f = function("f");
        assert_eq!(f.matches("__cyg_profile_func_enter").count(), 1, "{f}");
        assert_eq!(f.matches("__cyg_profile_func_exit").count(), 2, "{f}");
        assert_eq!(f.matches("return_address").count(), 1, "{f}");
        assert!(f.contains("func_addr @f"), "{f}");
        assert!(!function("g").contains("__cyg_profile"), "{instrumented}");
        let plain = ir(&[]);
        assert!(!plain.contains("__cyg_profile"), "{plain}");
        assert_eq!(
            ir(&["-finstrument-functions", "-fno-instrument-functions"]),
            plain
        );
        // Not only Linux: lowering writes the calls for every target whose
        // code has return addresses.
        for target in [
            "--target=x86_64-pc-windows-msvc",
            "--target=x86_64-w64-windows-gnu",
        ] {
            let output = bcc(&[
                target,
                "-nostdlibinc",
                "-finstrument-functions",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            assert_eq!(
                text(&output.stdout)
                    .matches("call @__cyg_profile_func_exit(")
                    .count(),
                2,
                "{target}"
            );
        }
    }

    /// An inline definition that supplies no external definition (GNU
    /// `extern inline`, a C99 inline definition) gets no calls, as in GCC
    /// and Clang, and its private body names no external symbol, so a unit
    /// that links without the option links with it; the function that
    /// expands it is instrumented as usual.
    #[test]
    fn inline_only_definitions_get_no_calls() {
        let source = "extern inline __attribute__((gnu_inline, always_inline)) int g(int x) { \
                      return x + 1; }\ninline __attribute__((always_inline)) int h(int x) { \
                      return x + 2; }\nint f(int x) { return g(x) + h(x); }\n";
        for opt in ["--opt=none", "--opt=bcc"] {
            let output = bcc(&[
                TARGET,
                "-nostdlibinc",
                "-finstrument-functions",
                opt,
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let ir = text(&output.stdout);
            assert_eq!(
                ir.matches("call @__cyg_profile_func_enter(").count(),
                1,
                "{opt}: {ir}"
            );
            assert!(!ir.contains("func_addr @g"), "{opt}: {ir}");
            assert!(!ir.contains("func_addr @h"), "{opt}: {ir}");
        }
    }

    /// A weak inline definition is emitted as a weak definition. Under
    /// GCC's rules it gets no calls when it is GNU `extern inline` or
    /// `always_inline`, as GCC 13.3 and 14.2 leave it; under Clang's it is
    /// instrumented, as Clang does.
    #[test]
    fn weak_inline_definitions_follow_each_identity() {
        let source = "extern inline __attribute__((gnu_inline, weak, always_inline)) int f(void) \
                      { return 7; }\nint g(void) { return f(); }\n";
        for (identity, enters) in [
            ("--compiler-identity=gcc", 1),
            ("--compiler-identity=clang", 2),
        ] {
            let output = bcc(&[
                TARGET,
                "-nostdlibinc",
                identity,
                "-finstrument-functions",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let ir = text(&output.stdout);
            assert_eq!(
                ir.matches("call @__cyg_profile_func_enter(").count(),
                enters,
                "{identity}: {ir}"
            );
        }
    }

    /// The `always_inline` functions of bcc's intrinsic headers get no calls
    /// under GCC's rules, as GCC's own headers' GNU `extern inline` ones get
    /// none from GCC 13.3, and calls under Clang's, as Clang 23 gives its
    /// headers' `static` ones; a user's `static` `always_inline` function
    /// gets them under both, as in both compilers.
    #[test]
    fn intrinsic_header_functions_follow_each_identity() {
        let source = "#include <xmmintrin.h>\nstatic inline __attribute__((always_inline)) int \
                      g(int x) { return x + 1; }\nint f(float *p) { _mm_storeu_ps(p, \
                      _mm_add_ps(_mm_loadu_ps(p), _mm_set1_ps(1.0f))); return g(1); }\n";
        for (identity, intrinsics) in [
            ("--compiler-identity=gcc", false),
            ("--compiler-identity=clang", true),
        ] {
            // Freestanding: `<mm_malloc.h>` needs a C library otherwise.
            let output = bcc(&[
                TARGET,
                "-ffreestanding",
                "-nostdlibinc",
                identity,
                "-finstrument-functions",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let ir = text(&output.stdout);
            assert!(ir.contains("func_addr @f"), "{identity}: {ir}");
            assert!(ir.contains("func_addr @g"), "{identity}: {ir}");
            assert_eq!(
                ir.contains("func_addr @_mm_add_ps"),
                intrinsics,
                "{identity}: {ir}"
            );
        }
    }

    /// A user's file whose path only looks like one of bcc's embedded
    /// headers (`<built-in>/local.c`, relative to the working directory)
    /// keeps its `always_inline` functions' calls under GCC's rules, as GCC
    /// 13.3 gives them: the exemption is for the headers header search
    /// embeds. Windows paths cannot spell `<` or `>`.
    #[test]
    fn user_files_named_like_embedded_headers_keep_their_calls() {
        if cfg!(windows) {
            eprintln!("skipping: Windows paths cannot hold `<` and `>`");
            return;
        }
        let directory = temporary("built-in-dir");
        let nested = directory.join("<built-in>");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(
            nested.join("local.c"),
            "static inline __attribute__((always_inline)) int g(int x) { return x + 1; }\nint \
             f(int x) { return g(x); }\n",
        )
        .unwrap();
        let output = run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([
                    TARGET,
                    "-nostdlibinc",
                    "--compiler-identity=gcc",
                    "-finstrument-functions",
                    "--emit=ir",
                    "<built-in>/local.c",
                ])
                .current_dir(&directory)
                .env("NO_COLOR", "1"),
        )
        .unwrap();
        drop(std::fs::remove_dir_all(&directory));
        assert!(output.status.success(), "{}", text(&output.stderr));
        let ir = text(&output.stdout);
        assert!(ir.contains("func_addr @g"), "{ir}");
    }

    /// The variants of the option bcc does not implement are refused by
    /// name, not as an unknown `-f`.
    #[test]
    fn unimplemented_variants_are_refused_by_name() {
        for option in [
            "-finstrument-functions-exclude-function-list=main",
            "-finstrument-functions-exclude-file-list=x.c",
            "-finstrument-functions-once",
            "-finstrument-functions-after-inlining",
            "-finstrument-function-entry-bare",
        ] {
            let output = bcc(&[
                TARGET,
                "-nostdlibinc",
                "--emit=ir",
                "--input",
                "int f(void) { return 0; }\n",
                option,
            ]);
            assert_eq!(output.status.code(), Some(1), "{option}");
            let stderr = text(&output.stderr);
            assert!(
                stderr.contains(&format!("'{option}' is not supported")),
                "{option}: {stderr}"
            );
        }
    }

    /// An interrupt handler enters without a return address, and
    /// WebAssembly code has none: both are refused by name.
    #[test]
    fn handlers_and_webassembly_are_refused() {
        let handler = "struct frame;\n__attribute__((interrupt)) void h(struct frame *f) {}\n";
        let refused = bcc(&[
            TARGET,
            "-nostdlibinc",
            "-finstrument-functions",
            "--emit=ir",
            "--input",
            handler,
        ]);
        assert!(!refused.status.success());
        assert!(
            text(&refused.stderr).contains("an interrupt handler under -finstrument-functions"),
            "{}",
            text(&refused.stderr)
        );
        let refused = bcc(&[
            "--target=wasm32-wasip1",
            "-nostdlibinc",
            "-finstrument-functions",
            "--emit=ir",
            "--input",
            "int f(void) { return 0; }\n",
        ]);
        assert!(!refused.status.success());
        assert!(
            text(&refused.stderr).contains("-finstrument-functions on this target"),
            "{}",
            text(&refused.stderr)
        );
    }

    fn fixture() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/instrument_functions.c")
            .to_str()
            .unwrap()
            .to_owned()
    }

    fn bcc(args: &[&str]) -> Output {
        run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(args)
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE")
                .env_remove("CPATH")
                .env_remove("C_INCLUDE_PATH"),
        )
        .unwrap()
    }

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-instrument-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
