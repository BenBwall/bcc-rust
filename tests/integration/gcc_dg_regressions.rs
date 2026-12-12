//! Gaps the GCC `gcc.dg` run tests exposed
//! (`docs/research/gcc-dg-failures-2026-12-12.md`), each pinned by a small
//! original program run on every back end: the IR interpreter, LLVM and
//! the native back end, each without and with bcc's optimizer. A fixture
//! under `tests/fixtures/programs/gcc_dg_*.c` exits 0 and prints what GCC
//! prints.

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

    /// C23's empty initializer gives a scalar zero (N3220 §6.7.11p11), in
    /// a static or automatic object, a register-like local or one whose
    /// address is taken, as GCC 14 and Clang do. A bit-field's `{}` stays
    /// refused: its leaf would clear the bit-field's whole storage unit.
    #[test]
    fn empty_initializers_give_scalars_zero() {
        run_everywhere(
            "gcc_dg_empty_scalar_initializer.c",
            &["-std=c23"],
            "0 0 0 0 0 0\n",
        );
        let output = bcc(&[
            "-std=c23",
            "--emit=ir",
            "--input",
            "struct s { int a : 3, b : 3; } v = { 1, {} };",
        ]);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(
            stderr.contains("not yet supported by lowering: this initializer"),
            "{stderr}"
        );
        assert!(!stderr.contains("internal error"), "{stderr}");
    }

    /// GCC zero-initializes an atomic structure, union or complex object
    /// given `{}` (reading an atomic complex value stays refused by name);
    /// Clang's rules refuse an empty initializer for any atomic object in
    /// Clang's words. Neither is an internal error.
    #[test]
    fn empty_initializers_of_atomic_objects_follow_each_compiler() {
        run_everywhere(
            "gcc_dg_empty_atomic_initializer.c",
            &["-std=c23"],
            "0 0 0 0\n",
        );
        let source = concat!(
            "struct S { int x; };\n",
            "_Atomic struct S s = {};\n",
            "_Atomic int i = {};\n",
            "void f (void) { _Atomic union { int x; } u = {}; (void) u; }\n",
            "_Atomic _Complex double c = {};\n",
        );
        let clang = bcc(&[
            "--compiler-identity=clang",
            "-std=c23",
            "--emit=ir",
            "--input",
            source,
        ]);
        let stderr = text(&clang.stderr);
        assert!(!clang.status.success(), "{stderr}");
        assert_eq!(
            stderr.matches("error: illegal initializer type").count(),
            4,
            "{stderr}"
        );
        assert!(
            stderr.contains("illegal initializer type '_Atomic(struct S)'"),
            "{stderr}"
        );
        assert!(!stderr.contains("internal error"), "{stderr}");
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "-std=c23",
            "--emit=ir",
            "--input",
            source,
        ]);
        assert!(gcc.status.success(), "{}", text(&gcc.stderr));
    }

    /// Under GCC's rules a cast to an atomic type and a call of a function
    /// returning one have the plain type (C17 §6.5.4p5, §6.7.6.3p5), and a
    /// sole `typeof` parameter naming `void` is an empty parameter list,
    /// in every revision, `-pedantic-errors` included. Clang's rules keep
    /// the `_Atomic`, as Clang does.
    #[test]
    fn casts_and_calls_drop_atomic_under_gcc_rules() {
        for standard in ["-std=c11", "-std=gnu17", "-std=c23"] {
            run_everywhere(
                "gcc_dg_atomic_rvalues.c",
                &[standard, "-pedantic-errors"],
                "6 12 4 8 3 2\n",
            );
        }
        let output = bcc(&[
            "--compiler-identity=clang",
            "--emit=ir",
            "--input",
            concat!(
                "_Atomic int a; int i; extern __typeof__ ((_Atomic int) a) i;\n",
                "_Atomic int f (void); extern __typeof__ (f ()) i;\n",
            ),
        ]);
        let stderr = text(&output.stderr);
        assert_eq!(
            stderr
                .matches("redeclaration has an incompatible type")
                .count(),
            2,
            "{stderr}"
        );
    }

    /// An atomic structure passed or returned by value is refused by name:
    /// its calling convention is not modeled.
    #[test]
    fn atomic_structures_by_value_are_refused() {
        let output = bcc(&[
            "--compiler-identity=gcc",
            "--emit=ir",
            "--input",
            "struct p { int a; };\n_Atomic struct p make (void) { return (struct p) { 1 }; }",
        ]);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(
            stderr.contains("passing or returning an atomic structure or union by value"),
            "{stderr}"
        );
        assert!(!stderr.contains("internal error"), "{stderr}");
    }

    /// C2y `if` and `switch` declarations (N3356): a header without an
    /// expression tests the declared object, an array's address, and a
    /// switch promotes it; the declaration runs first, also before a
    /// constant condition. An object whose value cannot be the condition
    /// is an error.
    #[test]
    fn selection_headers_declare_and_test_objects() {
        run_everywhere(
            "gcc_dg_selection_declarations.c",
            &["-std=c2y", "-Wall", "-Wextra"],
            "-95 38 4\n1 2 9 255\n",
        );
        let output = bcc(&[
            "-std=c2y",
            "--emit=ir",
            "--input",
            concat!(
                "struct S { int a; };\n",
                "void f (void) {\n",
                "  if (struct S s = { 1 });\n",
                "  switch (double d = 1.0);\n",
                "  switch (int a[2] = { 0 });\n",
                "}\n",
            ),
        ]);
        let stderr = text(&output.stderr);
        assert_eq!(
            stderr
                .matches("error: condition requires scalar type")
                .count(),
            1,
            "{stderr}"
        );
        assert_eq!(
            stderr
                .matches("error: switch controlling expression requires integer type")
                .count(),
            2,
            "{stderr}"
        );
        assert!(!stderr.contains("internal error"), "{stderr}");
    }

    /// A variable length array a C2y `if` or `switch` header declares is
    /// released when the statement is left, also when the statement is a
    /// loop's body without braces: the program overflows an 8 MiB stack
    /// otherwise, and the interpreter's memory grows by 64 MiB a loop.
    #[test]
    fn selection_header_arrays_end_with_their_statement() {
        run_everywhere("gcc_dg_selection_vla_lifetime.c", &["-std=c2y"], "28672\n");
        let output = bcc(&[
            "-std=c2y",
            "--emit=ir",
            "--input",
            "void f(int n, int i) { for (;;) if (volatile char a[n]; i) a[0] = 1; }\n",
        ]);
        let ir = text(&output.stdout);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert_eq!(ir.matches("stack_save").count(), 1, "{ir}");
        assert_eq!(ir.matches("stack_restore").count(), 1, "{ir}");
    }

    /// C23 tag compatibility: a structure or union defined again in its
    /// scope with the same members is that type, one in an inner scope with
    /// corresponding members is compatible, and their composite takes a
    /// variable length over an unknown size. A redefinition whose members
    /// differ, a flexible array member against a fixed array, a variably
    /// modified member and a nested redefinition are errors, as with GCC
    /// 14; before C23 every redefinition is.
    #[test]
    fn c23_tags_with_corresponding_members_are_compatible() {
        run_everywhere(
            "gcc_dg_c23_tag_compatibility.c",
            &["-std=gnu23"],
            "5 9 7 9\n",
        );
        let source = concat!(
            "struct a { int x; };\n",
            "struct a { long x; };\n",
            "struct b { int x; char t[]; };\n",
            "struct b { int x; char t[1]; };\n",
            "void f (int n) {\n",
            "  struct c { int (*p)[n]; };\n",
            "  struct c { int (*p)[n]; };\n",
            "  struct d { struct d *next; };\n",
            "  struct d { struct d { struct d *next; } *next; };\n",
            "}\n",
            "struct e { int x; };\n",
            "struct e { int x; };\n",
        );
        let lines = |standard: &str| {
            let output = bcc(&[
                "--compiler-identity=gcc",
                standard,
                "--emit=ir",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert!(!stderr.contains("internal error"), "{stderr}");
            stderr
                .lines()
                .filter(|line| line.trim_start().starts_with("--> "))
                .map(|line| line.rsplit(':').nth(1).unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(lines("-std=c23"), ["2", "4", "7", "9"]);
        assert_eq!(lines("-std=c17"), ["2", "4", "7", "9", "9", "12"]);
    }

    /// GCC warns of a constant `__builtin_prefetch` read/write or locality
    /// argument out of range and uses zero; Clang's rules refuse it.
    #[test]
    fn gcc_prefetch_arguments_out_of_range_are_warnings() {
        run_everywhere("gcc_dg_prefetch_arguments.c", &[], "5\n");
        // No host header, so the diagnostics are checked on every host.
        let source = concat!(
            "enum { bogus = 4 };\n",
            "void f(int *a) {\n",
            "  __builtin_prefetch (a, 0, 3);\n",
            "  __builtin_prefetch (a, -1, 0);\n",
            "  __builtin_prefetch (a, 2, 1);\n",
            "  __builtin_prefetch (a, 1, bogus);\n",
            "}\n",
        );
        let gcc = text(&bcc(&["--compiler-identity=gcc", "--emit=ir", "--input", source]).stderr);
        assert_eq!(
            gcc.matches("warning: invalid second argument to '__builtin_prefetch'; using zero")
                .count(),
            2,
            "{gcc}"
        );
        assert_eq!(
            gcc.matches("warning: invalid third argument to '__builtin_prefetch'; using zero")
                .count(),
            1,
            "{gcc}"
        );
        let clang = bcc(&["--compiler-identity=clang", "--emit=ir", "--input", source]);
        assert!(!clang.status.success());
        assert_eq!(
            text(&clang.stderr).matches("error:").count(),
            3,
            "{}",
            text(&clang.stderr)
        );
    }

    /// `<float.h>` defines `FLT16_SNAN` after C17, as GCC's does; C17 has
    /// none.
    #[test]
    fn float_h_defines_a_float16_signaling_nan() {
        run_everywhere("gcc_dg_float16_snan.c", &["-std=c23"], "1 1\n");
        let output = bcc(&[
            "--compiler-identity=gcc",
            "-std=c17",
            "--emit=ir",
            "--input",
            "#define __STDC_WANT_IEC_60559_TYPES_EXT__\n#include <float.h>\n#ifdef \
             FLT16_SNAN\n#error defined\n#endif\n",
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
    }

    /// Runs the program `fixture` with `options` under the GCC identity on
    /// every back end, expecting exit status 0 and `expected` on stdout.
    fn run_everywhere(fixture: &str, options: &[&str], expected: &str) {
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the fixture runs on an x86-64 Linux host");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture);
        let source = source.to_str().unwrap();
        let common = [&["--compiler-identity=gcc", source][..], options].concat();
        for optimizer in ["--opt=none", "--opt=bcc"] {
            let output = bcc(&[&common[..], &["--interpret", optimizer]].concat());
            assert_eq!(
                (output.status.code(), text(&output.stdout).as_str()),
                (Some(0), expected),
                "interpreter {optimizer}: {}",
                text(&output.stderr)
            );
            for backend in ["--backend=llvm", "--backend=native"] {
                let executable = temporary("program.exe");
                let built = bcc(&[
                    &common[..],
                    &[backend, optimizer, "-o", executable.to_str().unwrap()],
                ]
                .concat());
                assert!(
                    built.status.success(),
                    "{backend} {optimizer}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(
                    (run.status.code(), text(&run.stdout).as_str()),
                    (Some(0), expected),
                    "{backend} {optimizer}"
                );
                std::fs::remove_file(executable).unwrap();
            }
        }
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
            "bcc-gcc-dg-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
