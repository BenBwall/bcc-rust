//! GCC's `hardbool` types under the GCC identity. `hardbool.c` prints the
//! patterns and values of every kind of operation on them, which must equal
//! `hardbool.expected`, the output of the program GCC 14.2 compiles (the
//! host's older GCC has no `hardbool`), on every back end. A pattern that
//! is neither of a type's two traps wherever it is read, on every back end.
//! The semantic rules hold whatever the host, so they are checked by
//! compiling alone.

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

    const GCC: &str = "--compiler-identity=gcc";

    /// The arms that compile to an executable: LLVM unoptimized and
    /// optimized, also after bcc's optimizer, and the native back end with
    /// and without it.
    const EXECUTABLE_ARMS: [&[&str]; 5] = [
        &["-O0"],
        &["-O2"],
        &["--backend=llvm", "--opt=bcc"],
        &["--backend=native"],
        &["--backend=native", "--opt=bcc"],
    ];

    /// Every type variant and representation, static and automatic objects,
    /// bit-fields, conversions both ways, calls, variadic arguments, unions
    /// and qualified objects print what GCC 14.2's build prints, interpreted
    /// before and after optimization and built through every back end.
    #[test]
    fn hardbool_program_matches_gcc_14() {
        if !linux_x86_64() {
            return;
        }
        let source = fixture("hardbool.c");
        let expected = std::fs::read_to_string(fixture("hardbool.expected")).unwrap();
        for flags in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[GCC, &source][..], flags].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{flags:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout), expected, "{flags:?}");
        }
        for flags in EXECUTABLE_ARMS {
            let executable = temporary("hardbool.exe");
            let built = bcc(&[
                &[GCC, &source, "-o", executable.to_str().unwrap()][..],
                flags,
            ]
            .concat());
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            assert_eq!(text(&run.stdout), expected, "{flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
        if let Some(run) = wasm32_runner() {
            // `long` is 32 bits there.
            let expected = std::fs::read_to_string(fixture("hardbool.wasm32.expected")).unwrap();
            for optimization in ["-O0", "-O2"] {
                let module = temporary("hardbool.wasm");
                let built = bcc(&[
                    GCC,
                    optimization,
                    "--target=wasm32-wasip1",
                    &source,
                    "-o",
                    module.to_str().unwrap(),
                ]);
                assert!(
                    built.status.success(),
                    "wasm32 {optimization}: {}",
                    text(&built.stderr)
                );
                let output = run(&module);
                assert_eq!(output.status.code(), Some(0), "wasm32 {optimization}");
                assert_eq!(text(&output.stdout), expected, "wasm32 {optimization}");
                std::fs::remove_file(module).unwrap();
            }
        }
    }

    /// A pattern that is neither `false`'s nor `true`'s traps where it is
    /// read, as GCC's `__builtin_trap` does: through a union (as the first
    /// operand of GNU `?:` too, plain, `volatile` and `_Atomic`), after
    /// `memcpy`, in a bit-field, discarded, through a `volatile` lvalue and
    /// when only a copy reads it, before and after each optimizer.
    #[test]
    fn invalid_patterns_trap_on_every_back_end() {
        if !linux_x86_64() {
            return;
        }
        let programs = [
            "union u { hb b; unsigned char c; };\nint main(void) { union u x; x.c = 3; return x.b \
             ?: 2; }\n",
            "union u { hb b; unsigned char c; };\nint main(void) { volatile union u x; x.c = 3; \
             return x.b ?: 2; }\n",
            "union u { _Atomic hb b; unsigned char c; };\nint main(void) { union u x; x.c = 3; \
             return x.b ?: 2; }\n",
            "union u { hb b; unsigned char c; };\nint main(void) { union u x; x.c = 3; return x.b \
             ? 1 : 2; }\n",
            "void *memcpy(void *, const void *, unsigned long);\nhb var;\nint main(void) { \
             unsigned char z = 0; memcpy(&var, &z, 1); (void)var; return 0; }\n",
            "struct s { hb f : 3; };\nunion u { struct s s; unsigned char c; };\nint main(void) { \
             union u x; x.c = 3; return x.s.f; }\n",
            "union u { hb b; unsigned char c; };\nint main(void) { volatile union u x; x.c = 7; \
             x.b; return 0; }\n",
            "union u { hb b; unsigned char c; };\nhb copy;\nint main(void) { union u x; x.c = 9; \
             copy = x.b; return 0; }\n",
            "hb get(hb *p) { return *p; }\nint main(void) { unsigned char c = 0; return get((hb \
             *)&c); }\n",
        ];
        for body in programs {
            let source = temporary("trap.c");
            std::fs::write(
                &source,
                format!("typedef unsigned char __attribute__((hardbool(0x5a))) hb;\n{body}"),
            )
            .unwrap();
            let source = source.to_str().unwrap().to_owned();
            for flags in [
                &["--interpret", "--opt=none"][..],
                &["--interpret", "--opt=bcc"],
            ] {
                // The interpreter ends a program at `trap` as at `abort`,
                // as it does for `__builtin_trap`.
                let output = bcc(&[&[GCC, &source][..], flags].concat());
                assert_eq!(
                    output.status.code(),
                    Some(134),
                    "{body} {flags:?}: {}",
                    text(&output.stderr)
                );
            }
            for flags in EXECUTABLE_ARMS {
                let executable = temporary("trap.exe");
                let built = bcc(&[
                    &[GCC, &source, "-o", executable.to_str().unwrap()][..],
                    flags,
                ]
                .concat());
                assert!(
                    built.status.success(),
                    "{body} {flags:?}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_trapped(&run, &format!("{body} {flags:?}"));
                std::fs::remove_file(executable).unwrap();
            }
            if let Some(run) = wasm32_runner() {
                for optimization in ["-O0", "-O2"] {
                    let module = temporary("trap.wasm");
                    let built = bcc(&[
                        GCC,
                        optimization,
                        "--target=wasm32-wasip1",
                        &source,
                        "-o",
                        module.to_str().unwrap(),
                    ]);
                    assert!(
                        built.status.success(),
                        "{body} wasm32: {}",
                        text(&built.stderr)
                    );
                    let output = run(&module);
                    assert!(
                        !output.status.success() && text(&output.stderr).contains("unreachable"),
                        "{body} wasm32 {optimization}: {output:?}"
                    );
                    std::fs::remove_file(module).unwrap();
                }
            }
            std::fs::remove_file(source).unwrap();
        }
    }

    /// An `asm` operand of a hardbool type is given its value, checked, as
    /// an input and its stored pattern, unchecked, as a `+` operand, which
    /// the output then replaces: as GCC 14 compiles them.
    #[test]
    fn asm_operands_take_the_value_or_the_pattern() {
        if !linux_x86_64() {
            return;
        }
        let source = temporary("asm.c");
        std::fs::write(
            &source,
            "int printf(const char *, ...);\ntypedef int __attribute__((hardbool(0x5a))) hb;\nint \
             main(void) {\n    hb b = 1;\n    int in;\n    __asm__(\"movzbl %b1, %0\" : \
             \"=r\"(in) : \"r\"(b));\n    __asm__(\"\" : \"+r\"(b));\n    int raw;\n    \
             __asm__(\"movl %1, %0\" : \"=r\"(raw) : \"r\"(*(int *)&b));\n    printf(\"%d %d \
             %x\\n\", in, b, raw);\n    return 0;\n}\n",
        )
        .unwrap();
        let source = source.to_str().unwrap().to_owned();
        for flags in EXECUTABLE_ARMS {
            let executable = temporary("asm.exe");
            let built = bcc(&[
                &[GCC, &source, "-o", executable.to_str().unwrap()][..],
                flags,
            ]
            .concat());
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}: {run:?}");
            assert_eq!(text(&run.stdout), "1 1 ffffffa5\n", "{flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
        std::fs::remove_file(source).unwrap();
    }

    /// The pattern check survives bcc's optimizer, which may not deduce a
    /// value from a load it has not checked: a function that only reads a
    /// hardbool object keeps its `trap`.
    #[test]
    fn optimized_reads_keep_their_trap() {
        let source = temporary("read.c");
        std::fs::write(
            &source,
            "typedef unsigned char __attribute__((hardbool(0x5a))) hb;\nint get(hb *p) { return \
             *p; }\nvoid touch(volatile hb *p) { (void)*p; }\n",
        )
        .unwrap();
        let output = bcc(&[
            GCC,
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--opt=bcc",
            source.to_str().unwrap(),
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let ir = text(&output.stdout);
        for function in ["@get", "@touch"] {
            let body = ir
                .split("function ")
                .find(|body| body.starts_with(function))
                .unwrap_or_else(|| panic!("{function} in\n{ir}"));
            assert!(body.contains("trap"), "{function} keeps its trap:\n{body}");
        }
        std::fs::remove_file(source).unwrap();
    }

    /// Types, constants and conversions as GCC 14 has them, checked by
    /// static assertions: the type is distinct and compatible with its
    /// operand type, keeps its size and alignment, selects itself in
    /// `_Generic`, and its value is a `_Bool` everywhere else.
    #[test]
    fn hardbool_types_and_constants_follow_gcc() {
        let source = temporary("types.c");
        std::fs::write(
            &source,
            "typedef unsigned char __attribute__((hardbool(0x5a))) hb;\ntypedef unsigned char \
             __attribute__((hardbool(0x5a))) hb2;\ntypedef unsigned long \
             __attribute__((hardbool)) hul;\ntypedef _Atomic short __attribute__((hardbool(1, \
             2))) ahs;\nhb b, c; hul u; int i;\n#define T(e, t) _Static_assert(_Generic((e), t: \
             1, default: 0), #e)\nT(b, hb); T(+b, int); T(+u, int); T(u + 0u, unsigned); T((i, \
             b), _Bool);\nT(i ? b : c, int); T(b = 1, hb); T((hb)1, hb); T(-u, \
             int);\n_Static_assert(sizeof(hul) == 8 && _Alignof(hul) == 8, \
             \"layout\");\n_Static_assert(sizeof(ahs) == 2, \"atomic\");\n_Static_assert((hb)2 == \
             1 && (hb)0 == 0 && (int)(hb)7 == 1, \"constants\");\nenum { E = (hb)5 }; \
             _Static_assert(E == 1, \"enumerator\");\nint array[(hb)3 + 1]; _Static_assert(sizeof \
             array == 2 * sizeof(int), \"bound\");\nunsigned char *compatible = \
             &b;\n__typeof__(b) same; hb *same_type = &same;\nint not_compatible(void) { return \
             _Generic(&b, hb2 *: 0, default: 1); }\nint main(void) { __auto_type a = b; return \
             _Generic(a, _Bool: 0, default: 1); }\n",
        )
        .unwrap();
        let output = bcc(&[
            GCC,
            "--target=x86_64-unknown-linux-gnu",
            "-fsyntax-only",
            source.to_str().unwrap(),
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "", "no diagnostics");
        std::fs::remove_file(source).unwrap();
    }

    /// GCC's narrower bit-field of a hardbool type, and an assignment to
    /// one, have a type of their own width, which only `default` selects in
    /// `_Generic` and `__typeof__` may not name; a hardbool operand is of
    /// GCC's enumeration class; and a pattern may be any value of a 128-bit
    /// type.
    #[test]
    fn narrow_bit_fields_and_wide_patterns_follow_gcc() {
        let source = temporary("narrow.c");
        std::fs::write(
            &source,
            "typedef unsigned char __attribute__((hardbool(0x5a))) hb;\nstruct { hb narrow : 3; \
             hb full : 8; } bf;\n_Static_assert(_Generic(bf.narrow, hb: 0, default: 1), \
             \"narrow\");\n_Static_assert(_Generic(bf.narrow = 1, hb: 0, default: 1), \
             \"assignment\");\n_Static_assert(_Generic(bf.full, hb: 1, default: 0), \
             \"full\");\n_Static_assert(__builtin_classify_type(bf.full) == 1, \
             \"class\");\ntypedef unsigned __int128 __attribute__((hardbool(((unsigned __int128)1 \
             << 127), 0))) top;\n",
        )
        .unwrap();
        let output = bcc(&[
            GCC,
            "--target=x86_64-unknown-linux-gnu",
            "-fsyntax-only",
            source.to_str().unwrap(),
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert_eq!(text(&output.stderr), "", "no diagnostics");
        std::fs::write(
            &source,
            "typedef unsigned char __attribute__((hardbool)) hb;\nstruct { hb b : 3; } \
             s;\n__typeof__(s.b) t;\n",
        )
        .unwrap();
        let output = bcc(&[
            GCC,
            "--target=x86_64-unknown-linux-gnu",
            "-fsyntax-only",
            source.to_str().unwrap(),
        ]);
        assert!(
            text(&output.stderr).contains("`typeof` applied to a bit-field"),
            "{}",
            text(&output.stderr)
        );
        std::fs::remove_file(source).unwrap();
    }

    /// The Clang identities do not know `hardbool`: it is an unknown
    /// attribute there, as in Clang, and the type stays its operand type.
    #[test]
    fn clang_identity_ignores_hardbool() {
        let source = temporary("clang.c");
        std::fs::write(
            &source,
            "typedef unsigned char __attribute__((hardbool(0x5a))) hb;\nhb b = \
             1;\n_Static_assert(_Generic(b, unsigned char: 1, default: 0), \"plain\");\n",
        )
        .unwrap();
        let output = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "-fsyntax-only",
            source.to_str().unwrap(),
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stderr).contains("unknown attribute"),
            "{}",
            text(&output.stderr)
        );
        std::fs::remove_file(source).unwrap();
    }

    /// A native or LLVM executable stopped by its trap instruction.
    fn assert_trapped(run: &Output, context: &str) {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt as _;
            assert_eq!(
                run.status.signal(),
                Some(libc::SIGILL),
                "{context}: {run:?}"
            );
        }
        #[cfg(not(unix))]
        assert!(!run.status.success(), "{context}: {run:?}");
    }

    /// Runs a `wasm32-wasip1` module under `node`, or `None` without it.
    fn wasm32_runner() -> Option<impl Fn(&Path) -> Output> {
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return None;
        }
        let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/wasm/run.mjs");
        Some(move |module: &Path| {
            run_native(
                Command::new("node")
                    .arg("--no-warnings")
                    .arg(&runner)
                    .arg(module),
            )
            .unwrap()
        })
    }

    fn linux_x86_64() -> bool {
        cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        ))
    }

    fn fixture(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned()
    }

    fn bcc(args: &[&str]) -> Output {
        run_native(
            Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args(args)
                .env("NO_COLOR", "1")
                .env_remove("CLICOLOR_FORCE"),
        )
        .unwrap()
    }

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-hardbool-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
