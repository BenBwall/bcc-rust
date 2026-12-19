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
    /// refused by name where the back end cannot: never an ordinary call,
    /// except where Clang does not know the attribute (WebAssembly without
    /// `-mtail-call`).
    #[test]
    fn musttail_is_honored_or_refused_by_name() {
        let source = "int g (int); int f (int x) { [[clang::musttail]] return g (x); }";
        let llvm = compiled(&[LINUX, "--emit=llvm", "--input", source]);
        assert!(llvm.contains("musttail call"), "{llvm}");
        let native = compiled(&[LINUX, "--backend=native", "--emit=asm", "--input", source]);
        assert!(native.contains("\tjmp\tg@PLT\n"), "{native}");
        // WebAssembly makes the call with the tail-call proposal, which
        // `-mtail-call` enables; without it Clang knows no `musttail`
        // there, and neither does bcc: the attribute is ignored with a
        // warning and the call is an ordinary one.
        let program = "int g (int x) { return x; } int f (int x) { [[clang::musttail]] return g \
                       (x); } int main (void) { return f (0); }";
        let wasm = compiled(&[
            "--target=wasm32-unknown-wasi",
            "-mtail-call",
            "--emit=wat",
            "--input",
            program,
        ]);
        assert!(wasm.contains("return_call $g"), "{wasm}");
        let ignored = bcc(&[
            "--target=wasm32-unknown-wasi",
            "--emit=wat",
            "--input",
            program,
        ]);
        assert!(ignored.status.success(), "{}", text(&ignored.stderr));
        assert!(
            text(&ignored.stderr).contains("unknown attribute ignored: `clang::musttail`"),
            "{}",
            text(&ignored.stderr)
        );
        assert!(!text(&ignored.stdout).contains("return_call"));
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
        // GCC 14 takes GNU attributes that open a block item for a
        // declaration's, and so refuses the `return` after them, in its
        // words; Clang's rules apply them to the statement. A secondary
        // statement is no block item.
        for (identity, source, refused) in [
            (
                "gcc",
                "int g (int); int f (int x) { __attribute__((musttail)) return g (x); }",
                true,
            ),
            (
                "gcc",
                "int g (int); int f (int x) { __attribute__((unused)) return g (x); }",
                true,
            ),
            (
                "clang",
                "int g (int); int f (int x) { __attribute__((musttail)) return g (x); }",
                false,
            ),
            (
                "gcc",
                "int g (int); int f (int x) { __attribute__((fallthrough)); return g (x); }",
                false,
            ),
        ] {
            let output = bcc(&[
                LINUX,
                &format!("--compiler-identity={identity}"),
                "-fsyntax-only",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert_eq!(
                !output.status.success(),
                refused,
                "{identity} {source}: {stderr}"
            );
            assert_eq!(
                stderr.contains("expected identifier or '(' before 'return'"),
                refused,
                "{stderr}"
            );
        }
    }

    /// GCC 14 knows no `musttail` (GCC 15 added it), so under its identity
    /// the standard spellings are unknown attributes: GCC 14 warns of each
    /// under `-Wattributes`, a statement's by the attribute's name
    /// (`c_warn_unused_attributes`), and calls as it would without them.
    #[test]
    fn musttail_is_an_unknown_attribute_to_gcc_14() {
        let source = "int g (int);\nint f (int x) { [[clang::musttail]] return g (x); }\nint h \
                      (int x) { [[gnu::musttail]] return g (x); }\nint k (int x) { \
                      [[clang::musttail]]; return g (x); }\n[[clang::musttail]] int m (int);\n";
        let output = bcc(&[
            LINUX,
            "--compiler-identity=gcc",
            "--diagnostic-format=gcc",
            "--std=c23",
            "--emit=ir",
            "--input",
            source,
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let ir = text(&output.stdout);
        assert!(!ir.contains("musttail"), "{ir}");
        assert_eq!(ir.matches("= call @g(").count(), 3, "{ir}");
        let warnings = text(&output.stderr);
        assert_eq!(
            warnings
                .matches("warning: 'musttail' attribute ignored [-Wattributes]")
                .count(),
            3,
            "{warnings}"
        );
        assert!(
            warnings.contains(
                "warning: 'clang::musttail' scoped attribute directive ignored [-Wattributes]"
            ),
            "{warnings}"
        );
        // GCC 14 knows no `clang::` attribute: each is ignored as GCC
        // ignores it.
        let others = bcc(&[
            LINUX,
            "--compiler-identity=gcc",
            "--diagnostic-format=gcc",
            "--std=c23",
            "-fsyntax-only",
            "--input",
            "[[clang::nodiscard]] int d (void);\nint s (int x) { switch (x) { case 0: x++; \
             [[clang::fallthrough]]; case 1: [[clang::likely]] return x; } return 0; }\n",
        ]);
        let warnings = text(&others.stderr);
        for expected in [
            "'clang::nodiscard' scoped attribute directive ignored [-Wattributes]",
            "'fallthrough' attribute ignored [-Wattributes]",
            "'likely' attribute ignored [-Wattributes]",
        ] {
            assert!(warnings.contains(expected), "{expected}: {warnings}");
        }
    }

    /// Under Clang's identity an unknown statement attribute stays in
    /// `-Wunknown-attributes` in every diagnostic format, as it is on main:
    /// the identity, not the format, decides GCC's statement wording.
    #[test]
    fn unknown_statement_attributes_keep_clang_groups_in_every_format() {
        let source = "void f (void) { [[clang::unrecognized_example]]; }\n";
        for format in ["--diagnostic-format=gcc", "--diagnostic-format=clang"] {
            let promoted = bcc(&[
                LINUX,
                "--compiler-identity=clang",
                format,
                "--std=c23",
                "-Werror=unknown-attributes",
                "-fsyntax-only",
                "--input",
                source,
            ]);
            assert!(
                !promoted.status.success(),
                "{format}: {}",
                text(&promoted.stderr)
            );
            let other = bcc(&[
                LINUX,
                "--compiler-identity=clang",
                format,
                "--std=c23",
                "-Werror=ignored-attributes",
                "-fsyntax-only",
                "--input",
                source,
            ]);
            assert!(other.status.success(), "{format}: {}", text(&other.stderr));
        }
    }

    /// A structure or union call that a `return` returns as it is fills
    /// the caller's own result object, as GCC and Clang pass it on, so
    /// the call is in tail position and a sibling call where the optimizer
    /// marks it: register-class, mixed and memory-class results (`sret` on
    /// System V, larger than eight bytes on Win64), through parentheses, a
    /// typedef of the result type or a function pointer. The object is
    /// handed on with the optimizer off too, without a marker. A caller of
    /// another structure type, here one of the same members copied from
    /// the call's result, keeps its temporary.
    #[test]
    fn returned_structure_calls_take_the_callers_result_object() {
        let source = "struct reg { long a, b; }; struct mixed { double d; int i; };\nstruct mem { \
                      long a, b, c; }; typedef struct mem mem_t;\nstruct reg gr (long); struct \
                      mixed gx (long); struct mem gm (long);\nstruct mem (*volatile gp) (long) = \
                      gm;\nstruct reg fr (long x) { return gr (x + 1); }\nstruct mixed fx (long \
                      x) { return (gx (x)); }\nmem_t fm (long x) { return gm (x * 2); }\nstruct \
                      mem fp (long x) { return gp (x); }\nstruct twin { long a, b, c; };\nstruct \
                      twin fc (long x) { struct mem m = gm (x); struct twin t;\n__builtin_memcpy \
                      (&t, &m, sizeof t); return t; }\n";
        for target in [LINUX, "--target=x86_64-pc-windows-msvc"] {
            let ir = compiled(&[target, "--opt=bcc", "--emit=ir", "--input", source]);
            for (function, call) in [
                ("fr", "tail call @gr(v0, "),
                ("fx", "tail call @gx(v0, "),
                ("fm", "tail call @gm(v0, "),
                ("fp", "tail call_indirect "),
            ] {
                let body = ir
                    .split(&format!("function @{function}("))
                    .nth(1)
                    .and_then(|rest| rest.split("\n}").next())
                    .unwrap();
                assert!(body.contains(call), "{target} {function}:\n{body}");
                assert!(!body.contains("copy"), "{target} {function}:\n{body}");
            }
            let converted = ir
                .split("function @fc(")
                .nth(1)
                .and_then(|rest| rest.split("\n}").next())
                .unwrap();
            assert!(!converted.contains("(v0, "), "{target}:\n{converted}");
            let plain = compiled(&[
                target,
                "--opt=bcc",
                "-fno-optimize-sibling-calls",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(plain.contains("    call @gm(v0, "), "{target}:\n{plain}");
            assert!(!plain.contains("tail call"), "{target}:\n{plain}");
            let assembly = compiled(&[
                target,
                "--opt=bcc",
                "--backend=native",
                "--emit=asm",
                "--input",
                source,
            ]);
            for callee in ["gr", "gx", "gm"] {
                assert!(
                    assembly.contains(&format!("\tjmp\t{callee}"))
                        || assembly.contains(&format!("jmpq\t*__imp_{callee}")),
                    "{target} {callee}:\n{assembly}"
                );
            }
        }
    }

    /// Self-recursive callers that return a structure call, register-class
    /// and memory-class, recurse ten million deep in one frame with the
    /// native back end; the LLVM back end makes the register-class one a
    /// jump too, while LLVM's x86 code generator keeps an `sret` call that
    /// follows a lowered `ret` of the same function. Without sibling calls
    /// the program prints the same at a depth the stack holds.
    #[test]
    fn structure_results_recurse_as_sibling_calls() {
        if !host() {
            return;
        }
        let source = fixture("sibling_struct_results.c");
        let expected = "5000001 5000002 3333336 3333334 3333336\n";
        for arm in [
            &["--backend=native", "--opt=bcc"][..],
            &["--backend=native", "-foptimize-sibling-calls"],
        ] {
            let output = run(&[&["-DDEPTH=10000000", &source][..], arm].concat());
            assert_eq!(output, expected, "{arm:?}");
        }
        let assembly = compiled(&[
            LINUX,
            "--opt=bcc",
            "--llvm-opt=O2",
            "--llvm-codegen-only",
            "-DDEPTH=1",
            "--emit=asm",
            &source,
        ]);
        assert!(assembly.contains("\tjmp\tpair_down"), "{assembly}");
        for arm in arms() {
            let output = run(&[
                &["-DDEPTH=1000", "-fno-optimize-sibling-calls", &source][..],
                arm,
            ]
            .concat());
            assert_eq!(output, "501 502 336 334 336\n", "{arm:?}");
        }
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
