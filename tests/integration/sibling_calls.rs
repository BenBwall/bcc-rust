//! Sibling calls (`middle-end.md`, "Sibling calls"): `-foptimize-sibling-calls`
//! and Clang's `musttail` on every back end. The compile-only checks name
//! their target and hold on any host; the programs run on an x86-64 Linux
//! host.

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

    const LINUX: &str = "--target=x86_64-unknown-linux-gnu";

    const TAIL: &str = "int g (int); int f (int x) { return g (x + 1); }";

    /// The option asks for sibling calls at every level, and the optimizer
    /// makes them by default; `-fno-optimize-sibling-calls` keeps the call.
    #[test]
    fn the_option_and_the_optimizer_mark_calls_in_tail_position() {
        for (options, marked) in [
            (&["-foptimize-sibling-calls"][..], true),
            (&["--opt=bcc"][..], true),
            (&["-O2"][..], true),
            (&[][..], false),
            (&["--opt=bcc", "-fno-optimize-sibling-calls"][..], false),
            (
                &["-fno-optimize-sibling-calls", "-foptimize-sibling-calls"][..],
                true,
            ),
        ] {
            let ir = compiled(&[&[LINUX, "--emit=ir", "--input", TAIL][..], options].concat());
            assert_eq!(ir.contains("= tail call @g("), marked, "{options:?}:\n{ir}");
            let assembly = compiled(
                &[
                    &[LINUX, "--backend=native", "--emit=asm", "--input", TAIL][..],
                    options,
                ]
                .concat(),
            );
            assert_eq!(
                assembly.contains("\tjmp\tg@PLT\n"),
                marked,
                "{options:?}:\n{assembly}"
            );
            let llvm = compiled(&[&[LINUX, "--emit=llvm", "--input", TAIL][..], options].concat());
            assert_eq!(llvm.contains("tail call"), marked, "{options:?}:\n{llvm}");
        }
    }

    /// A `musttail` call is one on every back end that can make it, and
    /// refused by name where the back end cannot: never an ordinary call.
    #[test]
    fn musttail_is_honored_or_refused_by_name() {
        let source = "int g (int); int f (int x) { [[clang::musttail]] return g (x); }";
        let llvm = compiled(&[LINUX, "--emit=llvm", "--input", source]);
        assert!(llvm.contains("musttail call"), "{llvm}");
        let native = compiled(&[LINUX, "--backend=native", "--emit=asm", "--input", source]);
        assert!(native.contains("\tjmp\tg@PLT\n"), "{native}");
        // WebAssembly has no tail calls in its features.
        let program = "int g (int x) { return x; } int f (int x) { [[clang::musttail]] return g \
                       (x); } int main (void) { return f (0); }";
        let wasm = bcc(&[
            "--target=wasm32-unknown-wasi",
            "--emit=wat",
            "--input",
            program,
        ]);
        assert!(!wasm.status.success());
        assert!(
            text(&wasm.stderr).contains("does not support a 'musttail' call"),
            "{}",
            text(&wasm.stderr)
        );
        // Stack arguments go where the caller received its own.
        let stack = "long g (long, long, long, long, long, long, long, long);\nlong f (long a, \
                     long b, long c, long d, long e, long h, long i, long j) { \
                     [[clang::musttail]] return g (j, i, h, e, d, c, b, a); }";
        let fits = compiled(&[LINUX, "--backend=native", "--emit=asm", "--input", stack]);
        assert!(fits.contains("\tjmp\tg@PLT\n"), "{fits}");
        // A Win64 `__int128` comes back through memory the caller copies.
        let wide = "__int128 g (int); __int128 f (int x) { [[clang::musttail]] return g (x); }";
        let refused = bcc(&[
            "--target=x86_64-w64-windows-gnu",
            "--emit=ir-abi",
            "--input",
            wide,
        ]);
        assert!(!refused.status.success());
        assert!(
            text(&refused.stderr).contains("cannot perform the tail call that 'musttail' requires"),
            "{}",
            text(&refused.stderr)
        );
        // Win64 passes a larger structure as the address of a copy in the
        // caller's frame.
        let copied = "struct big { long long a, b, c; }; int g (struct big); int f (struct big s) \
                      { [[clang::musttail]] return g (s); }";
        let refused = bcc(&[
            "--target=x86_64-w64-windows-gnu",
            "--emit=ir-abi",
            "--input",
            copied,
        ]);
        assert!(!refused.status.success());
        assert!(
            text(&refused.stderr).contains("passes an argument as the address of a copy"),
            "{}",
            text(&refused.stderr)
        );
        // GCC 14 has no `musttail`: an ordinary call.
        let gcc = compiled(&[
            LINUX,
            "--compiler-identity=gcc",
            "--emit=ir",
            "--input",
            "int g (int); int f (int x) { [[gnu::musttail]] return g (x); }",
        ]);
        assert!(gcc.contains("= call @g("), "{gcc}");
    }

    /// A recursion of calls in tail position runs in one frame and returns
    /// where its first caller called, as GCC's `sibcall` tests check, on
    /// the LLVM and native back ends with and without the optimizer.
    #[test]
    fn sibling_calls_reuse_the_frame() {
        if !host() {
            return;
        }
        let source = fixture("sibling_calls_frame.c");
        for arm in arms() {
            let output = run(&[
                &[
                    "--compiler-identity=gcc",
                    "-foptimize-sibling-calls",
                    &source,
                ][..],
                arm,
            ]
            .concat());
            assert_eq!(output, "42\n", "{arm:?}");
        }
        let plain = run(&[
            "--compiler-identity=gcc",
            "-fno-optimize-sibling-calls",
            "--backend=native",
            &source,
        ]);
        assert_eq!(
            plain, "frame moved at depth 6\nreturns elsewhere\n42\n",
            "the fixture tells calls from sibling calls"
        );
    }

    /// Ten million mutually recursive `musttail` calls with stack arguments
    /// run in constant stack on every back end, and in constant frames in
    /// the interpreter, whose depth limit is a million.
    #[test]
    fn musttail_recursion_runs_in_constant_space() {
        if !host() {
            return;
        }
        let source = fixture("musttail_depth.c");
        for arm in arms() {
            let output = run(&[&["-DDEPTH=10000000", &source][..], arm].concat());
            assert_eq!(output, "-5000004\n", "{arm:?}");
        }
        let interpreted = bcc(&["-DDEPTH=1200000", &source, "--interpret"]);
        assert_eq!(
            (
                interpreted.status.code(),
                text(&interpreted.stdout).as_str()
            ),
            (Some(0), "-600004\n"),
            "{}",
            text(&interpreted.stderr)
        );
    }

    /// A callee that reaches its caller's structure parameter or variable
    /// arguments, which a sibling call would hand over, gets an ordinary
    /// call on every arm, the interpreter included.
    #[test]
    fn the_callers_frame_memory_keeps_its_calls() {
        const EXPECTED: &str = "1234 1234\n285 285 285\n";
        if host() {
            let source = fixture("sibling_calls_caller_memory.c");
            for arm in arms() {
                let output = run(&[&["-foptimize-sibling-calls", &source][..], arm].concat());
                assert_eq!(output, EXPECTED, "{arm:?}");
            }
            for options in [&["--opt=bcc"][..], &["-foptimize-sibling-calls"][..]] {
                let interpreted = bcc(&[&[source.as_str(), "--interpret"][..], options].concat());
                assert_eq!(
                    (
                        interpreted.status.code(),
                        text(&interpreted.stdout).as_str()
                    ),
                    (Some(0), EXPECTED),
                    "{options:?}: {}",
                    text(&interpreted.stderr)
                );
            }
        }
        // Win64: the va_list addresses the home area the callee owns after a
        // jump; Clang keeps the call too.
        let source = fixture("sibling_calls_windows_va.c");
        for target in [
            "--target=x86_64-pc-windows-msvc",
            "--target=x86_64-w64-windows-gnu",
        ] {
            let native = compiled(&[
                target,
                "--backend=native",
                "--opt=bcc",
                "--emit=asm",
                &source,
            ]);
            assert!(!native.contains("jmp\tvfoo"), "{target}:\n{native}");
            assert!(native.contains("callq\tvfoo"), "{target}:\n{native}");
            let llvm = compiled(&[target, "--opt=bcc", "--emit=llvm", &source]);
            assert!(!llvm.contains("tail call"), "{target}:\n{llvm}");
        }
    }

    /// A `musttail` call passing the address of the caller's local: the
    /// LLVM back end jumps, as Clang does; the native back end refuses it
    /// when compiling and the interpreter when it runs, by name, rather
    /// than make an ordinary call.
    #[test]
    fn musttail_with_a_frame_address_jumps_or_is_refused() {
        let source = fixture("musttail_frame_argument.c");
        let native = bcc(&[LINUX, "--backend=native", "--emit=asm", &source]);
        assert!(!native.status.success());
        assert!(
            text(&native.stderr).contains("an argument addresses the calling function's frame"),
            "{}",
            text(&native.stderr)
        );
        let interpreted = bcc(&[&source, "--interpret"]);
        assert_eq!(interpreted.status.code(), Some(70));
        assert!(
            text(&interpreted.stderr).contains(
                "a 'musttail' call whose argument addresses the calling function's frame"
            ),
            "{}",
            text(&interpreted.stderr)
        );
        if host() {
            for arm in [&["--llvm-opt=O0"][..], &["--opt=bcc", "--llvm-opt=O2"][..]] {
                assert_eq!(
                    run(&[&[source.as_str()][..], arm].concat()),
                    "7\n",
                    "{arm:?}"
                );
            }
        }
    }

    /// The arms of `middle-end.md`, "Command line": A0, A1, B0 and B1.
    fn arms() -> [&'static [&'static str]; 4] {
        [
            &["--llvm-opt=O0"],
            &["--opt=bcc", "--llvm-opt=O2", "--llvm-codegen-only"],
            &["--backend=native"],
            &["--opt=bcc", "--backend=native"],
        ]
    }

    /// The programs run on an x86-64 Linux host.
    fn host() -> bool {
        let runs = cfg!(all(target_arch = "x86_64", target_os = "linux"));
        if !runs {
            eprintln!("skipping: the programs run on an x86-64 Linux host");
        }
        runs
    }

    fn fixture(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned()
    }

    /// Builds and runs a program, returning what it printed; it must exit 0.
    fn run(args: &[&str]) -> String {
        let executable = temporary("program.exe");
        let built = bcc(&[args, &["-o", executable.to_str().unwrap()]].concat());
        assert!(built.status.success(), "{args:?}: {}", text(&built.stderr));
        let output = run_native(&mut Command::new(&executable)).unwrap();
        std::fs::remove_file(executable).unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        text(&output.stdout)
    }

    /// The standard output of a compilation that must succeed.
    fn compiled(args: &[&str]) -> String {
        let output = bcc(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            text(&output.stderr)
        );
        text(&output.stdout)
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
            "bcc-sibling-calls-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
