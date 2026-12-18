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
        fmt::Write as _,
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

    /// GCC's `-funsigned-bitfields` (and `-fno-signed-bitfields`) makes a
    /// bit-field of a plain integer type unsigned: one written without
    /// `signed`, directly or through a typedef or `__typeof__`, `char`,
    /// `long long` and `long` among them, but no enumeration, `_Bool` or
    /// explicitly signed type. The layout is the same, and the program
    /// prints what GCC 13 and 14 print with each option. Under Clang's
    /// identity the option warns as Clang's driver does and changes
    /// nothing, and the `-fno-` forms Clang does not know are refused.
    #[test]
    fn unsigned_bitfields_make_plain_bit_fields_unsigned() {
        let fixture = "gcc_dg_unsigned_bitfields.c";
        let unsigned = "01010101000101000\n7 31 127 511 8589934591 -7 4 8 16\n5 3 \
                        4294967295\nfdbfffffffff1f00ffffffff36000000\n";
        let signed = "11111111111111101\n-1 -1 -1 -1 -1 1 4 8 16\n-3 3 \
                      -1\nfdbfffffffff1f00ffffffff37000000\n";
        for (options, expected) in [
            (&["-funsigned-bitfields"][..], unsigned),
            (&["-fno-signed-bitfields"], unsigned),
            (&["-funsigned-bitfields", "-fsigned-bitfields"], signed),
            (&["-funsigned-bitfields", "-fno-unsigned-bitfields"], signed),
            (&[], signed),
        ] {
            run_everywhere(fixture, options, expected);
        }
        // On wasm32 `long j : 7` starts a 32-bit unit of its own (Clang's
        // `-fdump-record-layouts` for `wasm32`), which moves `i`'s padding.
        let wasm32 = unsigned.replace("fdbfffffffff1f00", "fdbfff1fffffff00");
        run_on_wasm32(fixture, &["-funsigned-bitfields"], &wasm32);
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture);
        let source = source.to_str().unwrap();
        let clang = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "-nostdlibinc",
            "-funsigned-bitfields",
            "--interpret",
            source,
        ]);
        assert_eq!(text(&clang.stdout), signed);
        assert!(
            text(&clang.stderr)
                .contains("warning: the clang compiler does not support '-funsigned-bitfields'"),
            "{}",
            text(&clang.stderr)
        );
        for option in ["-fno-signed-bitfields", "-fno-unsigned-bitfields"] {
            let refused = bcc(&[
                "--compiler-identity=clang",
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                option,
                source,
            ]);
            assert!(!refused.status.success(), "{option}");
            assert!(
                text(&refused.stderr).contains(&format!("error: unknown argument: '{option}'")),
                "{}",
                text(&refused.stderr)
            );
        }
        let quiet = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "-fsigned-bitfields",
            source,
        ]);
        assert!(quiet.status.success());
        assert!(
            !text(&quiet.stderr).contains("'-fsigned-bitfields'"),
            "{}",
            text(&quiet.stderr)
        );
    }

    /// C89's implicit `int` in member declarations (`gcc.dg/bitfld-9`): a
    /// member written with qualifiers or attributes only is an `int`, a
    /// bit-field so written is a plain one, and a typedef name after the
    /// qualifiers is the member's type, as GCC 13 prints with each option.
    /// From C99 the members are `-Wimplicit-int`, an error by default as in
    /// GCC 14 and Clang 23.
    #[test]
    fn members_without_type_specifiers_are_implicit_int() {
        let fixture = "gcc_dg_implicit_int_members.c";
        run_everywhere(fixture, &["-std=gnu89"], "7 42 9 3 4 2 8\n111\n");
        run_everywhere(
            fixture,
            &["-std=gnu89", "-funsigned-bitfields"],
            "7 42 9 3 4 2 8\n000\n",
        );
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[
                identity,
                "-std=gnu17",
                "--emit=ir",
                "--input",
                "struct s { const a; volatile *p; } v;",
            ]);
            let stderr = text(&output.stderr);
            assert!(!output.status.success(), "{identity}: {stderr}");
            assert_eq!(
                stderr.matches("[-Wimplicit-int]").count(),
                2,
                "{identity}: {stderr}"
            );
            assert!(!stderr.contains("internal error"), "{stderr}");
        }
    }

    /// C99 inline-only definitions with no external definition
    /// (`gcc.dg/pr48837`, `20031102-1`, `pr27959`): bcc's optimizer
    /// expands their calls from the inline bodies, as GCC and Clang do at
    /// `-O2`, in the interpreter and on both back ends, LLVM's code
    /// generator alone included (the survey's arm A1). Without the
    /// optimizer the calls name the missing external functions, as at GCC's
    /// and Clang's `-O0`.
    #[test]
    fn the_optimizer_expands_calls_of_inline_only_definitions() {
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the fixture runs on an x86-64 Linux host");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/gcc_dg_inline_only_calls.c");
        let source = source.to_str().unwrap();
        let expected = "42 5 1 6\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[identity, "--opt=bcc", "--interpret", source]);
            assert_eq!(
                (output.status.code(), text(&output.stdout).as_str()),
                (Some(0), expected),
                "{identity}: {}",
                text(&output.stderr)
            );
            for arm in [
                &["--opt=bcc", "--llvm-opt=O2", "--llvm-codegen-only"][..],
                &["--opt=bcc", "--backend=native"],
                &["--opt=bcc", "--backend=llvm"],
            ] {
                let executable = temporary("program.exe");
                let built = bcc(&[
                    &[identity, source, "-o", executable.to_str().unwrap()][..],
                    arm,
                ]
                .concat());
                assert!(built.status.success(), "{arm:?}: {}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(
                    (run.status.code(), text(&run.stdout).as_str()),
                    (Some(0), expected),
                    "{identity} {arm:?}"
                );
                std::fs::remove_file(executable).unwrap();
            }
            let output = bcc(&[identity, "--interpret", source]);
            assert!(
                text(&output.stderr).contains("call to @twice, which has no definition"),
                "{}",
                text(&output.stderr)
            );
        }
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

    /// C2y named `break` and `continue` (N3355) jump out of or continue the
    /// loop or switch their label names, through several labels, `case`
    /// labels and attributes under GCC's rules, and release each variable
    /// length array they leave: the program overflows an 8 MiB stack
    /// otherwise.
    #[test]
    fn named_loops_jump_to_the_statement_their_label_names() {
        run_everywhere(
            "gcc_dg_named_loops.c",
            &["-std=c2y", "-Wall", "-Wextra"],
            "10 310 310 1340 1320 1340 \n344 3 16384\n",
        );
        run_on_wasm32(
            "gcc_dg_named_loops.c",
            &["-std=c2y"],
            "10 310 310 1340 1320 1340 \n344 3 16384\n",
        );
    }

    /// A name that names no enclosing statement is an error in the words
    /// of GCC 15 or Clang 23, with GCC's suggestion and note; Clang takes
    /// only the label right before the statement, and refuses the syntax
    /// before C2y, where GCC's rules take it as an extension.
    #[test]
    fn named_loop_constraints_follow_each_compiler() {
        let source = concat!(
            "void f (int x) {\n",
            " label1:\n",
            "  for (int i = 0; i < 4; ++i)\n",
            "    break label2;\n",
            " sw:\n",
            "  switch (x) { case 0: for (;;) continue sw; }\n",
            " head:\n",
            "  for (int j = ({ if (x) break head; 0; }); j < 2; ++j) ;\n",
            " a: b:\n",
            "  for (;;) break a;\n",
            "}\n",
        );
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "--diagnostic-format=gcc",
            "-std=c2y",
            "-fsyntax-only",
            "--input",
            source,
        ]);
        let stderr = text(&gcc.stderr);
        for expected in [
            "4:11: error: 'break' statement operand 'label2' does not refer to a named loop or \
             'switch'; did you mean 'label1'?",
            "6:42: error: 'continue' statement operand 'sw' refers to a named 'switch'",
            "5:2: note: 'switch' name defined here",
            "8:32: error: 'break' statement operand 'head' refers to a loop outside of its body",
            "7:2: note: loop name defined here",
        ] {
            assert!(stderr.contains(expected), "{expected}\n{stderr}");
        }
        assert_eq!(stderr.matches("error:").count(), 3, "{stderr}");
        let clang = bcc(&[
            "--compiler-identity=clang",
            "--diagnostic-format=clang",
            "-std=c2y",
            "-fsyntax-only",
            "--input",
            source,
        ]);
        let stderr = text(&clang.stderr);
        for expected in [
            "4:11: error: 'break' label does not name an enclosing loop or 'switch'",
            "6:42: error: label of 'continue' refers to a switch statement",
            "8:32: error: 'break' label does not name an enclosing loop or 'switch'",
            "10:18: error: 'break' label does not name an enclosing loop or 'switch'",
        ] {
            assert!(stderr.contains(expected), "{expected}\n{stderr}");
        }
        assert_eq!(stderr.matches("error:").count(), 4, "{stderr}");
        let named = "void f (void) { l: for (;;) break l; }";
        for (identity, standard, errors) in [
            ("gcc", "-std=gnu99", 0),
            ("gcc", "-std=c17", 0),
            ("clang", "-std=gnu17", 1),
            ("clang", "-std=gnu2y", 0),
        ] {
            let output = bcc(&[
                &format!("--compiler-identity={identity}"),
                standard,
                "-fsyntax-only",
                "--input",
                named,
            ]);
            let stderr = text(&output.stderr);
            assert_eq!(
                stderr.matches("error:").count(),
                errors,
                "{identity} {standard}: {stderr}"
            );
            assert_eq!(output.status.success(), errors == 0, "{stderr}");
        }
    }

    /// GCC files a named jump under GCC 15's `-Wc23-c2y-compat`, in its own
    /// words: a warning in C2y only when the option is given, a pedantic
    /// diagnostic before C2y, and nothing once `-Wno-c23-c2y-compat` turns
    /// it off, even under `-pedantic-errors`.
    #[test]
    fn named_jumps_follow_gcc_c23_c2y_compat() {
        let source = "void f (void) { outer: while (1) { continue outer; } }";
        let words =
            "ISO C does not support 'continue' statement with an identifier operand before C2Y";
        let compat = format!("warning: {words} [-Wc23-c2y-compat]");
        // Unless the option is named, GCC names `-Wpedantic`.
        let pedantic = format!("error: {words} [-Wpedantic]");
        for (options, expected, success) in [
            (&["-std=c2y"][..], None, true),
            (&["-std=c2y", "-Wc23-c2y-compat"][..], Some(&compat), true),
            (
                &["-std=c23", "-pedantic-errors"][..],
                Some(&pedantic),
                false,
            ),
            (
                &["-std=c23", "-pedantic-errors", "-Wno-c23-c2y-compat"][..],
                None,
                true,
            ),
            (&["-std=gnu99"][..], None, true),
        ] {
            let output = bcc(&[
                &[
                    "--compiler-identity=gcc",
                    "--diagnostic-format=gcc",
                    "-fsyntax-only",
                ][..],
                options,
                &["--input", source],
            ]
            .concat());
            let stderr = text(&output.stderr);
            assert_eq!(output.status.success(), success, "{options:?}: {stderr}");
            match expected {
                | Some(expected) => assert!(stderr.contains(expected), "{options:?}: {stderr}"),
                | None => assert!(
                    !stderr.contains("identifier operand"),
                    "{options:?}: {stderr}"
                ),
            }
            assert!(
                !stderr.contains("unknown warning option"),
                "{options:?}: {stderr}"
            );
        }
    }

    /// Under GCC's identity an attribute GCC spells `gnu::` as well takes
    /// its GNU spelling's meaning: `[[gnu::unavailable]]` makes each use an
    /// error, as `__attribute__((unavailable))` does, and
    /// `__has_c_attribute` answers for what bcc implements.
    #[test]
    fn gcc_scoped_attributes_share_their_gnu_meaning() {
        let source = concat!(
            "#if __has_c_attribute (gnu::unavailable) && !__has_attribute (retain)\n",
            "[[gnu::unavailable (\"blocked\")]]\n",
            "#endif\n",
            "void f (void);\n",
            "void g (void) { f (); }\n",
        );
        let output = bcc(&[
            "--compiler-identity=gcc",
            "-std=c23",
            "-fsyntax-only",
            "--input",
            source,
        ]);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(stderr.contains("blocked"), "{stderr}");
        assert!(!stderr.contains("ignored"), "{stderr}");
    }

    /// GCC's `-Wreturn-type` and `-Wimplicit-fallthrough` follow a named
    /// jump to the statement it names; Clang 23's control-flow graph takes
    /// it for a plain jump of the innermost loop, so under Clang's rules
    /// the end of `r1` is not reached.
    #[test]
    fn named_jumps_in_flow_warnings_follow_each_compiler() {
        let source = concat!(
            "int r1 (void) { a: for (;;) { for (;;) break a; } }\n",
            "int r2 (void) { a: for (;;) { for (;;) continue a; } }\n",
            "void g (int);\n",
            "void f (int x) { switch (x) { case 0: a: for (int i = 0; i < 3; i++) if (i) break a; \
             case 1: g (1); } }\n",
        );
        for (identity, expected) in [
            (
                "gcc",
                &[
                    "1:51: warning: control reaches end of non-void function",
                    "4:42: warning: this statement may fall through",
                ][..],
            ),
            (
                "clang",
                &["4:86: warning: unannotated fall-through between switch labels"][..],
            ),
        ] {
            let output = bcc(&[
                &format!("--compiler-identity={identity}"),
                &format!("--diagnostic-format={identity}"),
                "-std=c2y",
                "-Wall",
                "-Wextra",
                "-Wimplicit-fallthrough",
                "--emit=ir",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert!(output.status.success(), "{identity}: {stderr}");
            for warning in expected {
                assert!(stderr.contains(warning), "{identity}: {warning}\n{stderr}");
            }
            assert_eq!(
                stderr.matches("warning:").count(),
                expected.len(),
                "{identity}: {stderr}"
            );
        }
    }

    /// GCC folds a math builtin of constant arguments in a static
    /// initializer; bcc folds those whose result is exact, for the
    /// standard and the `_FloatN` and `_FloatNx` types, with GCC 14.2's
    /// values, and the `_FloatN` builtins that do not fold call their
    /// library functions (`cbrtf32`) or are sign operations.
    #[test]
    fn exact_math_builtins_fold_in_static_initializers() {
        run_everywhere(
            "gcc_dg_floatn_math_folding.c",
            &[],
            concat!(
                "-0x1p-1 0x1.ap+3 -0x1.8p+0 -0x1p+0 0x0.0000000000001p-1022 -0x1.0c8p+10 ",
                "-0x1.8p+1 -0x1.bp+4 -0x0p+0 \n-2 0 0.125 1 1 1 13244\n0 1 0 1 1 8\n3 2 -3 11\n",
            ),
        );
    }

    /// A math builtin whose result is inexact stays a call, which a static
    /// initializer refuses by name, rather than risk a value GCC's MPFR
    /// folding would round differently; so do `rint` and the functions GCC
    /// 14 does not fold, and every math call under Clang's rules, where
    /// Clang refuses them and has no `_FloatN` math builtins.
    #[test]
    fn inexact_math_builtins_stay_calls() {
        for (identity, source, folds) in [
            ("gcc", "static double d = __builtin_cbrt (27.0);", true),
            ("gcc", "static double d = __builtin_cbrt (2.0);", false),
            ("gcc", "static double d = __builtin_exp (1.0);", false),
            ("gcc", "static double d = __builtin_rint (2.0);", false),
            ("gcc", "static double d = __builtin_lgamma (1.0);", false),
            (
                "gcc",
                "static double d = __builtin_ldexp (1.5, -1074);",
                false,
            ),
            // GCC bounds the exponent, also for zero; an argument converts
            // to `int` first, and one out of its range is not folded.
            (
                "gcc",
                "static double d = __builtin_ldexp (0.0, 4090);",
                false,
            ),
            (
                "gcc",
                "static double d = __builtin_ldexp (0.0, 4089);",
                true,
            ),
            (
                "gcc",
                "static float f = __builtin_ldexpf (1.0f, -3.7);",
                true,
            ),
            (
                "gcc",
                "static float f = __builtin_ldexpf (1.0f, 1e30);",
                false,
            ),
            (
                "gcc",
                "static float f = __builtin_ldexpf (1.0f, __builtin_nan (\"\"));",
                false,
            ),
            (
                "gcc",
                "static _Float32 f = __builtin_hypotf32 (3, 4);",
                true,
            ),
            (
                "gcc",
                "static _Float32 f = __builtin_hypotf32 (1, 1);",
                false,
            ),
            ("clang", "static double d = __builtin_cbrt (27.0);", false),
            ("clang", "static double d = __builtin_fabs (-1.0);", true),
        ] {
            let output = bcc(&[
                &format!("--compiler-identity={identity}"),
                "--emit=ir",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert_eq!(
                output.status.success(),
                folds,
                "{identity}: {source}\n{stderr}"
            );
            if !folds {
                assert!(
                    stderr.contains("static-storage initializer requires a constant expression"),
                    "{identity}: {source}\n{stderr}"
                );
            }
        }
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

    /// C23 tag compatibility also requires the same representation: a
    /// record laid out under `#pragma pack`, with another byte order, or
    /// with a packed or more aligned member is incompatible with the plain
    /// one, as GCC 14 rejects it, while a `#pragma pack` that moves nothing
    /// leaves them compatible. Under GCC's rules a named member's untagged
    /// record type is compatible only with itself; Clang compares it member
    /// by member. Two fixed enumerations of one tag compare by their
    /// underlying types and members.
    #[test]
    fn c23_tag_compatibility_follows_representation_and_identity() {
        let compatible = |identity: &str, prelude: &str, inner: &str, expect: bool| {
            let source = format!(
                "{prelude}\nvoid f(void) {{\n{inner}\n  static_assert({}_Generic((struct S *)0, \
                 Outer *: 1, default: 0), \"\");\n}}\n",
                if expect { "" } else { "!" }
            );
            let output = bcc(&[identity, "-std=c23", "--emit=ir", "--input", &source]);
            assert!(
                output.status.success(),
                "{identity} {source}: {}",
                text(&output.stderr)
            );
        };
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let plain = "typedef struct S { char x; int y; } Outer;";
            compatible(
                identity,
                plain,
                "#pragma pack(push, 1)\nstruct S { char x; int y; };\n#pragma pack(pop)",
                false,
            );
            compatible(
                identity,
                plain,
                "struct S { char x; int y __attribute__((packed)); };",
                false,
            );
            compatible(
                identity,
                plain,
                "struct S { char x; _Alignas(8) int y; };",
                false,
            );
            compatible(identity, plain, "struct S { char x; int y; };", true);
            compatible(
                identity,
                "typedef struct S { char x; } Outer;",
                "#pragma pack(push, 1)\nstruct S { char x; };\n#pragma pack(pop)",
                true,
            );
        }
        // GNU: a member of variable size matches a flexible array member;
        // the record has no constant layout to compare.
        compatible(
            "--compiler-identity=gcc",
            "typedef struct S { int x; int f[]; } Outer;",
            "int n = 3; struct S { int x; int f[n]; };",
            true,
        );
        compatible(
            "--compiler-identity=gcc",
            "typedef struct S { int x; } Outer;",
            "#pragma scalar_storage_order big-endian\nstruct S { int x; };\n#pragma \
             scalar_storage_order default",
            false,
        );
        let named = "typedef struct S { struct { int x; } m; } Outer;";
        let inner = "struct S { struct { int x; } m; };";
        compatible("--compiler-identity=gcc", named, inner, false);
        compatible("--compiler-identity=clang", named, inner, true);
        let pointer = "typedef struct S { struct { int x; } *m; } Outer;";
        let inner = "struct S { struct { int x; } *m; };";
        compatible("--compiler-identity=gcc", pointer, inner, false);
        compatible("--compiler-identity=clang", pointer, inner, true);
        let repeat =
            "struct S { struct { int x; } a[1]; };\nstruct S { struct { int x; } a[1]; };\n";
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "-std=c23",
            "--emit=ir",
            "--input",
            repeat,
        ]);
        assert!(
            text(&gcc.stderr).contains("tag is already defined"),
            "{}",
            text(&gcc.stderr)
        );
        let clang = bcc(&[
            "--compiler-identity=clang",
            "-std=c23",
            "--emit=ir",
            "--input",
            repeat,
        ]);
        assert!(clang.status.success(), "{}", text(&clang.stderr));
        for (inner, expect) in [("unsigned int", false), ("signed int", true)] {
            let source = format!(
                "typedef enum E : signed int {{ A }} Outer;\nvoid f(void) {{\n  enum E : {inner} \
                 {{ A }};\n  static_assert({}_Generic((enum E *)0, Outer *: 1, default: 0), \
                 \"\");\n}}\n",
                if expect { "" } else { "!" }
            );
            let output = bcc(&[
                "--compiler-identity=gcc",
                "-std=c23",
                "--emit=ir",
                "--input",
                &source,
            ]);
            assert!(
                output.status.success(),
                "{source}: {}",
                text(&output.stderr)
            );
        }
    }

    /// C23 tag compatibility compares the alignment each member was placed
    /// at, as GCC 14 compares `DECL_ALIGN`, not the `packed`, `aligned`,
    /// `_Alignas` or `#pragma pack` that gave it: a request that changes
    /// nothing leaves the twins compatible, also for a record with a member
    /// of variable size, while one that moves a member or changes its
    /// alignment does not. A record `aligned` past its members' alignment
    /// changes its size, which bcc refuses where GCC 14 does not compare it.
    #[test]
    fn c23_tag_compatibility_compares_placed_alignments() {
        let cases: &[(&str, &str, bool)] = &[
            ("{ char x; } __attribute__((packed))", "{ char x; }", true),
            (
                "{ char c; char x __attribute__((packed)); }",
                "{ char c; char x; }",
                true,
            ),
            ("{ _Alignas(4) int x; }", "{ int x; }", true),
            ("{ int x __attribute__((aligned(4))); }", "{ int x; }", true),
            ("{ int x __attribute__((aligned(1))); }", "{ int x; }", true),
            ("{ int x; } __attribute__((aligned(4)))", "{ int x; }", true),
            (
                "{ char a:3; char c; } __attribute__((packed))",
                "{ char a:3; char c; }",
                true,
            ),
            ("{ int x; } __attribute__((packed))", "{ int x; }", false),
            ("{ int x __attribute__((packed)); }", "{ int x; }", false),
            (
                "{ int x __attribute__((aligned(1), packed)); }",
                "{ int x; }",
                false,
            ),
            (
                "{ long l; int x __attribute__((aligned(8))); }",
                "{ long l; int x; }",
                false,
            ),
            (
                "{ int x; } __attribute__((aligned(16)))",
                "{ int x; }",
                false,
            ),
            (
                "{ int x; int a[]; }",
                "{ int x; int a[n]; } __attribute__((aligned(16)))",
                false,
            ),
            (
                "{ char x; char a[]; }",
                "{ char x; char a[n]; } __attribute__((packed))",
                true,
            ),
            (
                "{ char x; int a[]; }",
                "{ char x; int a[n]; } __attribute__((packed))",
                false,
            ),
        ];
        let pragma: &[(&str, &str, bool)] = &[
            ("{ char x; int y; }", "{ char x; int y; }", true),
            ("{ char x; long y; }", "{ char x; long y; }", false),
            ("{ int x; int a[]; }", "{ int x; int a[n]; }", true),
            ("{ int x; long a[]; }", "{ int x; long a[n]; }", false),
            (
                "{ int x; int a[1]; int z; }",
                "{ int x; int a[n]; int z; }",
                true,
            ),
            (
                "{ int x; int a[1]; long z; }",
                "{ int x; int a[n]; long z; }",
                false,
            ),
        ];
        let all = cases
            .iter()
            .map(|&(outer, inner, expect)| (outer, inner.to_owned(), expect))
            .chain(pragma.iter().map(|&(outer, inner, expect)| {
                (
                    outer,
                    format!("\n#pragma pack(push, 4)\nstruct S {inner};\n#pragma pack(pop)\n"),
                    expect,
                )
            }));
        for (outer, inner, expect) in all {
            let inner = if inner.starts_with('\n') {
                inner
            } else {
                format!("struct S {inner};")
            };
            let source = format!(
                "typedef struct S {outer} Outer;\nvoid f(int n) {{\n{inner}\n  \
                 static_assert({}__builtin_types_compatible_p(struct S, Outer), \"\");\n}}\n",
                if expect { "" } else { "!" }
            );
            // Clang has no members of variable size.
            let identities: &[&str] = if source.contains("[n]") {
                &["--compiler-identity=gcc"]
            } else {
                &["--compiler-identity=gcc", "--compiler-identity=clang"]
            };
            for identity in identities {
                let output = bcc(&[identity, "-std=gnu23", "-fsyntax-only", "--input", &source]);
                assert!(
                    output.status.success(),
                    "{identity} {source}: {}",
                    text(&output.stderr)
                );
            }
        }
    }

    /// C23 enumerations with a fixed underlying type (N3220 §6.7.3.3) take
    /// its size, conversions and promotions, are complete from the `:` on,
    /// and give their enumerators their own type; a conversion to one over
    /// `bool` tests truth. GCC 14 and Clang 23 diagnose the same shapes:
    /// values outside the underlying type (Clang takes a negative value for
    /// an unsigned type), invalid underlying types (Clang also refuses
    /// `_Atomic`), redeclarations with another underlying type or without
    /// one, and `enum E : T` where it neither defines the enumeration nor is
    /// the whole declaration (Clang only warns of an extra specifier).
    #[test]
    fn c23_fixed_enums_follow_their_underlying_types() {
        run_everywhere(
            "gcc_dg_c23_fixed_enum.c",
            &["-std=gnu23"],
            "1 8 1 2 2\n203 400 1 1\n-128 -200 1099511627776 -128\n6 1 -3\n1 1 1 2\n1 1 8 1\n1 1\n",
        );
        let range = "enumerator value outside the range of the underlying type";
        let invalid = "invalid enumeration underlying type";
        let here = "an enumeration's underlying type cannot be specified here";
        let both = "enumeration declared both with and without a fixed underlying type";
        // Each case: source, standard, GCC's outcome, Clang's (`None` when
        // accepted, else a fragment of the error).
        let cases: &[(&str, &str, Option<&str>, Option<&str>)] =
            &[
                (
                    "enum E : unsigned char { A = 256 };",
                    "c23",
                    Some(range),
                    Some(range),
                ),
                (
                    "enum E : unsigned char { A = 255, B };",
                    "c23",
                    Some("overflow in enumeration values"),
                    Some("overflow in enumeration values"),
                ),
                ("enum E : unsigned { A = -1 };", "c23", Some(range), None),
                (
                    "enum E : _BitInt(8) { A };",
                    "c23",
                    Some(invalid),
                    Some(invalid),
                ),
                ("enum E : float { A };", "c23", Some(invalid), Some(invalid)),
                (
                    "enum F { X }; enum E : enum F;",
                    "c23",
                    Some(invalid),
                    Some(invalid),
                ),
                ("enum E : _Atomic int { A };", "c23", None, Some(invalid)),
                (
                    "enum E : int; enum E : long;",
                    "c23",
                    Some("incompatible underlying type"),
                    Some("incompatible underlying type"),
                ),
                ("enum E : int; enum E { A };", "c23", Some(both), Some(both)),
                ("enum E { A }; enum E : int;", "c23", Some(both), Some(both)),
                ("enum E : int x;", "c23", Some(here), Some(here)),
                ("enum : long;", "c23", Some(here), Some(here)),
                ("extern enum E : int;", "c23", Some(here), None),
                (
                    "enum B : bool { F, T }; struct S { enum B b : 2; };",
                    "c23",
                    Some("bit-field width"),
                    Some("bit-field width"),
                ),
                ("enum E : int { A }; enum E : int { A };", "c23", None, None),
                (
                    "enum E : int { A }; enum E : int { A };",
                    "c17",
                    Some("tag is already defined"),
                    Some("tag is already defined"),
                ),
                (
                    "enum E : int { A }; enum E : int { A = 1 };",
                    "c23",
                    Some("tag is already defined"),
                    Some("tag is already defined"),
                ),
                (
                    "enum E : const short; enum E : short { A = sizeof (enum E) \
                     };\n_Static_assert (A == 2 && sizeof (enum E) == 2, \"\");",
                    "c17",
                    None,
                    None,
                ),
                (
                    "enum E : typeof ((enum E : long { X = sizeof (enum E) })0, \
                     0L);\n_Static_assert (X == 8, \"\");",
                    "c23",
                    None,
                    None,
                ),
                (
                    "enum B : bool { F, T }; int x;\n_Static_assert ((enum B) 5 == 1, \
                     \"\");\n_Static_assert (_Generic (+T, int: 1, default: 0), \"\");",
                    "c23",
                    None,
                    None,
                ),
                (
                    "enum s1 : int { X };\nvoid f (void) { enum s1 : char; _Static_assert (sizeof \
                     (enum s1) == 1, \"\"); }",
                    "c23",
                    None,
                    None,
                ),
                // A tag of another kind keeps its type.
                (
                    "struct S { int x; }; enum S : int y;",
                    "c23",
                    Some("different kind"),
                    Some("different kind"),
                ),
                // 128-bit underlying and expression types over their whole
                // range; an implicit value past the maximum overflows.
                (
                    "enum E : __int128 { A = -1, B = ((__int128) 1 << 100) };\nenum F : unsigned \
                     __int128 { C = (unsigned __int128) 1 << 100 };\nenum G { D = (__int128) \
                     0x100000000 };",
                    "gnu23",
                    None,
                    None,
                ),
                (
                    "enum E : unsigned __int128 { A = ~(unsigned __int128) 0 };",
                    "gnu23",
                    None,
                    None,
                ),
                (
                    "enum E : unsigned __int128 { A = ~(unsigned __int128) 0, B };",
                    "gnu23",
                    Some("overflow in enumeration values"),
                    Some("overflow in enumeration values"),
                ),
                // A definition again references the constants it declares again
                // as the first definition typed them (GCC); Clang finds both.
                (
                    "enum E { A, B = A + 1 };\nenum E { A, B = A + 1 };",
                    "c23",
                    None,
                    Some("reference to an enumeration constant is ambiguous"),
                ),
                (
                    "enum E { A = 0x80000000, B = sizeof (A), C = -0x80000001L };\nenum E { A = \
                     0x80000000, B = sizeof (A), C = -0x80000001L };\n_Static_assert (B == 4, \
                     \"\");",
                    "c23",
                    None,
                    Some("reference to an enumeration constant is ambiguous"),
                ),
                // An opaque fixed enumeration beside a defined one of its tag:
                // incompatible to GCC, compatible to Clang.
                (
                    "enum E : int;\nvoid f (void) {\n  enum E *outer = 0;\n  { enum E : int { A \
                     };\n    _Static_assert (!_Generic (outer, enum E *: 1, default: 0), \"\"); \
                     }\n}",
                    "c23",
                    None,
                    Some("static assertion failed"),
                ),
                // GCC ignores `aligned` on a fixed enumeration; Clang keeps it
                // from the opaque declaration on.
                (
                    "enum __attribute__((aligned(8))) E : int;\nenum E : int { A \
                     };\n_Static_assert (_Alignof (enum E) == 8, \"\");",
                    "gnu23",
                    Some("static assertion failed"),
                    None,
                ),
                // An enumerator that clashes with an object leaves the object's
                // type alone when its enumeration takes the enumerators.
                (
                    "int A;\nenum W { A = 0x100000000 };\n_Static_assert (_Generic (&A, int *: 1, \
                     default: 0), \"\");",
                    "c23",
                    Some("declared more than once"),
                    Some("declared more than once"),
                ),
            ];
        for &(source, standard, gcc, clang) in cases {
            for (identity, expected) in [("gcc", gcc), ("clang", clang)] {
                let output = bcc(&[
                    &format!("--compiler-identity={identity}"),
                    &format!("-std={standard}"),
                    "-fsyntax-only",
                    "--input",
                    source,
                ]);
                let stderr = text(&output.stderr);
                assert!(!stderr.contains("internal error"), "{source}: {stderr}");
                match expected {
                    | None => assert!(output.status.success(), "{identity} {source}: {stderr}"),
                    | Some(fragment) => assert!(
                        !output.status.success() && stderr.contains(fragment),
                        "{identity} {source}: expected `{fragment}`: {stderr}"
                    ),
                }
            }
        }
        // Before C23 the underlying type is an extension of both compilers,
        // reported under `-pedantic`.
        let source = "enum E : short { A };";
        let quiet = bcc(&["-std=c17", "-fsyntax-only", "--input", source]);
        assert!(
            quiet.status.success() && quiet.stderr.is_empty(),
            "{}",
            text(&quiet.stderr)
        );
        let pedantic = bcc(&["-std=c17", "-pedantic", "-fsyntax-only", "--input", source]);
        assert!(
            text(&pedantic.stderr).contains("is a C23 extension"),
            "{}",
            text(&pedantic.stderr)
        );
    }

    /// Enumerator values and types the review of #505 found wrong, each
    /// printed on every back end as GCC 14 prints it: a bit-precise
    /// initializer's value and in-list type, an implicit value past `long
    /// long`, fixed `unsigned __int128` values at and past 2^127 (an
    /// internal error and a refusal before), a 33-bit bit-field of a fixed
    /// enumeration promoting as an integer one, a wide enumeration defined
    /// again, two opaque `enum E : int;` being compatible, GCC ignoring
    /// `aligned` on a fixed enumeration, and two records with a member of
    /// variable size whose bit-field alignment requests differ being
    /// incompatible.
    #[test]
    fn c23_enumerator_values_keep_their_range() {
        run_everywhere(
            "gcc_dg_c23_enum_values.c",
            &["-std=gnu23"],
            "4294967296 1 9223372036854775808 8\n8000000000000000 8000000000000000\n8589934590 \
             8589934590\n4 1 4 1\n",
        );
    }

    /// C23 compares two enumerations of one tag by their members: the same
    /// names with the same values, in any order, and compatible fixed
    /// underlying types or none (N3220 §6.2.7p1). One defined again in its
    /// scope with the same members is the same type and declares its
    /// enumerators again (§6.7.3.3p14, §6.7.3.4p1); another redefinition
    /// stays an error, which GCC also reports at the enumerator whose value
    /// changed. GCC 14 also takes an enumeration without a fixed type for
    /// compatible with one fixed to its compatible type; Clang 23 and bcc
    /// follow the standard.
    #[test]
    fn c23_enumerations_of_one_tag_compare_members() {
        let pairs: &[(&str, &str, bool)] = &[
            ("{ A }", "{ A }", true),
            ("{ A, B = 1 }", "{ B = 1, A = 0 }", true),
            ("{ A }", "{ B }", false),
            ("{ A }", "{ A = 1 }", false),
            ("{ A }", "{ A, B }", false),
            (": int { A }", ": int { A }", true),
            (": int { A }", ": signed { A }", true),
            (": int { A }", ": unsigned { A }", false),
            (": unsigned { A }", "{ A }", false),
            ("{ A } __attribute__((packed))", "{ A }", false),
        ];
        for &(outer, inner, expect) in pairs {
            let source = format!(
                "typedef enum E {outer} Outer;\nvoid f (void) {{\n  enum E {inner};\n  \
                 _Static_assert ({}__builtin_types_compatible_p (enum E, Outer), \"\");\n}}\n",
                if expect { "" } else { "!" }
            );
            for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
                let output = bcc(&[identity, "-std=gnu23", "-fsyntax-only", "--input", &source]);
                assert!(
                    output.status.success(),
                    "{identity} {source}: {}",
                    text(&output.stderr)
                );
            }
        }
        let twice = "enum E { A, B };\nenum E { A, B };\nenum E e = B;\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let c23 = bcc(&[identity, "-std=c23", "-fsyntax-only", "--input", twice]);
            assert!(c23.status.success(), "{}", text(&c23.stderr));
            let c17 = bcc(&[identity, "-std=c17", "-fsyntax-only", "--input", twice]);
            assert!(text(&c17.stderr).contains("tag is already defined"));
        }
        let changed = "enum E { A };\nenum E { A = 1 };\n";
        let gcc = text(
            &bcc(&[
                "--compiler-identity=gcc",
                "-std=c23",
                "-fsyntax-only",
                "--input",
                changed,
            ])
            .stderr,
        );
        assert!(gcc.contains("tag is already defined") && gcc.contains("declared more than once"));
        let clang = text(
            &bcc(&[
                "--compiler-identity=clang",
                "-std=c23",
                "-fsyntax-only",
                "--input",
                changed,
            ])
            .stderr,
        );
        assert!(
            clang.contains("tag is already defined") && !clang.contains("declared more than once"),
            "{clang}"
        );
    }

    /// An enumerator whose value `int` does not hold has its expression's
    /// type while the list is open, or for an implicit value the previous
    /// enumerator's type widened, and the enumeration's type once it is
    /// complete (N3220 §6.7.3.3p12 and p15), as GCC 14 and Clang 23 type
    /// it in every revision.
    #[test]
    fn wide_enumerators_take_their_enumeration_type() {
        let source = concat!(
            "enum W { WA = 0x100000000, WB };\n",
            "_Static_assert (_Generic (WA, enum W: 1, default: 0), \"\");\n",
            "enum X { XA = 0x100000000LL, XB = _Generic (XA, long long: 1, default: 0),\n",
            "  XC = 0xffffffffu, XE, XF = _Generic (XE, unsigned long: 1, default: 0),\n",
            "  XD = _Generic (XC, unsigned: 1, default: 0) };\n",
            "_Static_assert (XB == 1 && XD == 1 && XF == 1, \"\");\n",
            "enum N { NA = 1 };\n",
            "_Static_assert (_Generic (NA, int: 1, default: 0), \"\");\n",
        );
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for standard in ["-std=c17", "-std=c23"] {
                let output = bcc(&[identity, standard, "-fsyntax-only", "--input", source]);
                assert!(
                    output.status.success(),
                    "{identity} {standard}: {}",
                    text(&output.stderr)
                );
            }
        }
    }

    /// A conditional of a pointer to a variable length array and one to an
    /// array of unknown size has the variable length array's composite (C99
    /// §6.2.7p3) in every revision and identity, as GCC 14 and Clang 23
    /// give it; bcc took the unknown size before.
    #[test]
    fn a_variable_length_array_composite_keeps_its_length() {
        for standard in ["-std=c99", "-std=c11", "-std=c17"] {
            run_everywhere("gcc_dg_vla_composite.c", &[standard], "12 6\n");
        }
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/gcc_dg_vla_composite.c");
        for standard in ["-std=c99", "-std=c11", "-std=c17"] {
            let output = bcc(&[
                "--compiler-identity=clang",
                standard,
                "--interpret",
                source.to_str().unwrap(),
            ]);
            assert_eq!(
                text(&output.stdout),
                "12 6\n",
                "{standard}: {}",
                text(&output.stderr)
            );
        }
    }

    /// Comparing two records compares each pair of tags once: 200 records
    /// in a cycle, each with three pointers to the next, compare as fast as
    /// one chain, where repeating shared pairs took time exponential in the
    /// depth (25 records with two edges already took seconds).
    #[test]
    fn c23_tag_comparison_is_linear_in_shared_pairs() {
        let records = |count: usize| {
            let mut text = String::new();
            for i in 0..count {
                let next = (i + 1) % count;
                writeln!(
                    text,
                    "struct S{next}; struct S{i} {{ struct S{next} *a, *b, *c; }};"
                )
                .unwrap();
            }
            text
        };
        let source = format!(
            "typedef struct S0 Outer;\n{}void f(void) {{\n{}  static_assert(_Generic((struct S0 \
             *)0, Outer *: 1, default: 0), \"\");\n}}\n",
            records(200),
            records(200)
        );
        let start = std::time::Instant::now();
        let output = bcc(&["-std=c23", "--emit=ir", "--input", &source]);
        let elapsed = start.elapsed();
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(elapsed.as_secs() < 30, "{elapsed:?}");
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

    /// A bare `weakref` completed by an `alias` on a redeclaration
    /// (`attr-weakref-1`) refers to its target weakly, so the target need
    /// not be defined: GCC accepts it, with the alias before or after.
    /// Clang requires the `alias` on the `weakref`'s own declaration, and so
    /// do bcc's Clang rules.
    #[test]
    fn a_weakref_takes_the_alias_of_a_redeclaration() {
        run_everywhere("gcc_dg_weakref_alias.c", &[], "1 1 7 1\n");
        let source = "typedef int ftype (void);\nextern ftype absent;\nstatic ftype W \
                      __attribute__ ((weakref));\nextern ftype W __attribute__ ((alias \
                      (\"absent\")));\nftype *p (void) { return &W; }\n";
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--input",
            source,
        ]);
        assert!(gcc.status.success(), "{}", text(&gcc.stderr));
        let clang = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--input",
            source,
        ]);
        let stderr = text(&clang.stderr);
        assert!(!clang.status.success(), "{stderr}");
        assert!(
            stderr.contains("weakref declaration must also have an alias attribute: `W`"),
            "{stderr}"
        );
    }

    /// GCC's rules for `weak` and `weakref` on redeclarations, which bcc's
    /// GCC identity follows as GCC 14 accepts or rejects each order: `weak`
    /// or a bare `weakref` on an `extern` redeclaration of a `static`
    /// entity is an error unless that entity is a weakref already; a second
    /// `weakref ("target")` redefines its name; a bare `weakref` without an
    /// alias is ignored with a warning, also on an `extern` declaration,
    /// and its linkage counts only once an alias gives it a target.
    #[test]
    fn weak_redeclarations_follow_gcc() {
        let head = "int g (void);\n";
        let tail = "int main (void) { return f ? f () : 0; }\n";
        for (declarations, error, warning) in [
            (
                "static int f (void) __attribute__ ((alias (\"g\")));\nextern int f (void) \
                 __attribute__ ((weakref));\n",
                Some("weak declaration being applied to an already existing static definition"),
                false,
            ),
            (
                "static int f (void);\nextern int f (void) __attribute__ ((weak));\n",
                Some("weak declaration being applied to an already existing static definition"),
                false,
            ),
            (
                "static int f (void) __attribute__ ((alias (\"g\")));\nstatic int f (void) \
                 __attribute__ ((weakref));\n",
                None,
                false,
            ),
            (
                "static int f (void) __attribute__ ((weakref (\"g\")));\nstatic int f (void) \
                 __attribute__ ((weakref (\"g\")));\n",
                Some("identifier is defined more than once"),
                false,
            ),
            (
                "static int f (void) __attribute__ ((weakref (\"g\")));\nextern int f (void) \
                 __attribute__ ((weak));\n",
                None,
                false,
            ),
            (
                "static int f (void) __attribute__ ((weakref (\"g\")));\nstatic int f (void) \
                 __attribute__ ((weak));\n",
                Some("weak declaration cannot have internal linkage"),
                false,
            ),
            (
                "extern int f (void) __attribute__ ((weakref));\nextern int f (void) \
                 __attribute__ ((weakref));\n",
                None,
                true,
            ),
            (
                "extern int f (void) __attribute__ ((weakref));\nextern int f (void) \
                 __attribute__ ((alias (\"g\")));\n",
                Some("weakref declaration must have internal linkage"),
                false,
            ),
        ] {
            let source = format!("{head}{declarations}{tail}");
            let output = bcc(&[
                "--compiler-identity=gcc",
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                "--input",
                &source,
            ]);
            let stderr = text(&output.stderr);
            match error {
                | Some(message) => {
                    assert!(!output.status.success(), "{declarations}");
                    assert!(stderr.contains(message), "{declarations}{stderr}");
                },
                | None => assert!(output.status.success(), "{declarations}{stderr}"),
            }
            assert_eq!(
                stderr
                    .matches("should be accompanied with an 'alias' attribute")
                    .count(),
                usize::from(warning),
                "{declarations}{stderr}"
            );
        }
    }

    /// Nothing lies beyond an infinity (`ieee/fp-cmp-7`): `x > +Inf` is
    /// false for every `x`, so under `-fno-trapping-math` bcc's optimizer
    /// removes the call it guards, as GCC does. With traps kept, the GCC
    /// identity's signaling comparison stays, since it raises "invalid" for
    /// a NaN; the Clang identity's quiet one folds either way.
    #[test]
    fn comparisons_beyond_an_infinity_fold() {
        for options in [&[][..], &["-fno-trapping-math"]] {
            run_everywhere("gcc_dg_infinity_compares.c", options, "35 35 19 35 12 35\n");
        }
        let source = "extern void link_error (void);\nvoid f (double x) { if (x > __builtin_inf \
                      ()) link_error (); }\nvoid g (float x) { if (-__builtin_inff () > x) \
                      link_error (); }\n";
        let calls = |options: &[&str]| {
            let output = bcc(&[options, &["--opt=bcc", "--emit=ir", "--input", source]].concat());
            assert!(output.status.success(), "{}", text(&output.stderr));
            text(&output.stdout).matches("call @link_error").count()
        };
        assert_eq!(calls(&["--compiler-identity=gcc", "-fno-trapping-math"]), 0);
        assert_eq!(calls(&["--compiler-identity=gcc"]), 2);
        assert_eq!(calls(&["--compiler-identity=clang"]), 0);
    }

    /// `__atomic_is_lock_free` with a size that is not always lock free
    /// calls libatomic's routine of the same name on Linux, as GCC and
    /// Clang do (`atomic-lockfree` defines its own to see the call). As with
    /// GCC and Clang, the program links libatomic itself: without
    /// `-latomic` the link fails, with it the call works on both back ends
    /// whatever the order of the inputs, and a weak reference to the
    /// routine stays null. Sizes always lock free fold to 1; other targets
    /// keep the inline answer.
    #[test]
    fn lock_free_queries_ask_libatomic() {
        run_everywhere("gcc_dg_lock_free_library.c", &["-latomic"], "1 1 0 1 0\n");
        let source = "int a (void) { return __atomic_is_lock_free (8, 0); }\nint b (void) { \
                      return __atomic_is_lock_free (16, 0); }\nint c (unsigned long n, int *p) { \
                      return __atomic_is_lock_free (n, p); }\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[
                identity,
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let ir = text(&output.stdout);
            assert_eq!(ir.matches("call @__atomic_is_lock_free").count(), 2, "{ir}");
            let windows = bcc(&[
                identity,
                "--target=x86_64-pc-windows-msvc",
                "--emit=ir",
                "--input",
                source,
            ]);
            assert!(windows.status.success(), "{}", text(&windows.stderr));
            assert!(!text(&windows.stdout).contains("__atomic_is_lock_free"));
        }
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/programs");
        let query = root.join("gcc_dg_lock_free_library.c");
        let helper = root.join("gcc_dg_lock_free_helper.c");
        let weak = root.join("gcc_dg_lock_free_weak.c");
        let (query, helper, weak) = (query.as_path(), helper.as_path(), weak.as_path());
        let link = |backend: &str, inputs: &[&Path], extra: &[&str]| {
            let executable = temporary("lock-free.exe");
            let mut args = vec!["--compiler-identity=gcc", backend];
            args.extend(inputs.iter().map(|path| path.to_str().unwrap()));
            args.extend_from_slice(extra);
            args.extend_from_slice(&["-o", executable.to_str().unwrap()]);
            let built = bcc(&args);
            let run = built
                .status
                .success()
                .then(|| run_native(&mut Command::new(&executable)).unwrap());
            if executable.exists() {
                std::fs::remove_file(&executable).unwrap();
            }
            (built, run)
        };
        for backend in ["--backend=llvm", "--backend=native"] {
            let (built, _) = link(backend, &[query], &[]);
            assert!(!built.status.success(), "{backend} linked without -latomic");
            assert!(
                text(&built.stderr).contains("undefined symbol: __atomic_is_lock_free"),
                "{}",
                text(&built.stderr)
            );
            for (inputs, extra) in [
                (&[query, helper][..], &["-latomic"][..]),
                (&[query][..], &["-latomic"][..]),
            ] {
                let (built, run) = link(backend, inputs, extra);
                assert!(built.status.success(), "{backend}: {}", text(&built.stderr));
                assert_eq!(text(&run.unwrap().stdout), "1 1 0 1 0\n", "{backend}");
            }
            let (built, run) = link(backend, &[weak], &[]);
            assert!(built.status.success(), "{backend}: {}", text(&built.stderr));
            assert_eq!(text(&run.unwrap().stdout), "0\n", "{backend}");
        }
    }

    /// `-fstack-protector`, `-strong` and `-all` guard the frame on the
    /// native back end as LLVM's `ssp`, `sspstrong` and `sspreq` do
    /// (`ssp-1`, `ssp-2`): a write past a buffer calls `__stack_chk_fail`
    /// at the return, and the checks pass through calls, variadic
    /// arguments, a dynamic allocation and register results. The
    /// interpreter stops the overflow itself, as undefined behaviour.
    #[test]
    fn the_stack_protector_guards_both_back_ends() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/gcc_dg_stack_protector.c");
        let source = source.to_str().unwrap();
        if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            for level in [
                "-fstack-protector",
                "-fstack-protector-strong",
                "-fstack-protector-all",
            ] {
                for backend in ["--backend=llvm", "--backend=native"] {
                    for optimizer in ["--opt=none", "--opt=bcc"] {
                        let executable = temporary("guarded.exe");
                        let built = bcc(&[
                            "--compiler-identity=gcc",
                            level,
                            backend,
                            optimizer,
                            source,
                            "-o",
                            executable.to_str().unwrap(),
                        ]);
                        assert!(built.status.success(), "{}", text(&built.stderr));
                        let run = run_native(&mut Command::new(&executable)).unwrap();
                        assert_eq!(
                            (run.status.code(), text(&run.stdout).as_str()),
                            (Some(0), "5 12345 6.5 1\nsmashed\n"),
                            "{level} {backend} {optimizer}"
                        );
                        std::fs::remove_file(executable).unwrap();
                    }
                }
            }
        }
        // Which functions each level guards, in the native listing, on
        // every host.
        let source = "void use (void *);\nvoid word (void) { int x; use (&x); }\nvoid buffer \
                      (void) { char b[8]; use (b); }\nint none (int x) { return x + 1; \
                      }\n__attribute__ ((no_stack_protector)) void exempt (void) { char b[64]; \
                      use (b); }\n";
        let guarded = |level: &str| {
            let output = bcc(&[
                "--compiler-identity=gcc",
                "--target=x86_64-unknown-linux-gnu",
                "--backend=native",
                level,
                "-S",
                "-o",
                "-",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let listing = text(&output.stdout);
            let mut names = Vec::new();
            for function in ["word", "buffer", "none", "exempt"] {
                let body = listing
                    .split(&format!("\n{function}:\n"))
                    .nth(1)
                    .and_then(|rest| rest.split(".cfi_endproc").next())
                    .unwrap();
                if body.contains("movq\t%fs:40, %r11") {
                    assert!(body.contains("callq\t__stack_chk_fail@PLT"), "{body}");
                    names.push(function);
                }
            }
            names
        };
        assert_eq!(guarded("-fno-stack-protector"), [""; 0]);
        assert_eq!(guarded("-fstack-protector"), ["buffer"]);
        assert_eq!(guarded("-fstack-protector-strong"), ["word", "buffer"]);
        assert_eq!(guarded("-fstack-protector-all"), ["word", "buffer", "none"]);
    }

    /// `-fshort-wchar` makes `wchar_t` `unsigned short`, with UTF-16 wide
    /// literals and the macros GCC and Clang give it (`fshort-wchar`).
    #[test]
    fn short_wchar_makes_wide_characters_16_bits() {
        run_everywhere(
            "gcc_dg_short_wchar.c",
            &["-fshort-wchar"],
            "2 1 65535 1 5\n0061 00e9 d83d de00 0000 \n",
        );
        let probe = "__WCHAR_TYPE__ __WCHAR_MAX__ __WCHAR_MIN__ __SIZEOF_WCHAR_T__ \
                     __WCHAR_WIDTH__ __WCHAR_UNSIGNED__\n";
        for (identity, expected) in [
            (
                "--compiler-identity=gcc",
                "short unsigned int 0xffff 0 2 16 __WCHAR_UNSIGNED__",
            ),
            (
                "--compiler-identity=clang",
                "unsigned short 65535 __WCHAR_MIN__ 2 16 1",
            ),
        ] {
            let output = bcc(&[
                identity,
                "--target=x86_64-unknown-linux-gnu",
                "-fshort-wchar",
                "-E",
                "--input",
                probe,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            assert_eq!(
                text(&output.stdout).trim_end().lines().last(),
                Some(expected)
            );
        }
    }

    /// `-fshort-enums` gives each enumeration the smallest integer type
    /// its range fits, as `packed` gives one (`torture/pr71598-2`): `int`,
    /// `unsigned short`, `unsigned char`, `signed char`, `unsigned int` and
    /// `unsigned long` here, whose objects are accessed as those types.
    /// `-fno-short-enums` after it, and a fixed underlying type, keep the
    /// size of `int`.
    #[test]
    fn short_enums_take_the_smallest_type() {
        run_everywhere(
            "gcc_dg_short_enums.c",
            &["-fshort-enums"],
            "4 2 1 1 4 8 4\n2 2 2 2\n",
        );
        let probe = "enum a { a0 = 1 }; enum b : long { b0 = 1 }; enum c { c0 = -129 \
                     };\n_Static_assert(sizeof(enum a) == SIZE_A, \
                     \"a\");\n_Static_assert(sizeof(enum b) == 8, \
                     \"b\");\n_Static_assert(sizeof(enum c) == SIZE_C, \"c\");\n";
        for (options, sizes) in [
            (&["-fshort-enums"][..], ["-DSIZE_A=1", "-DSIZE_C=2"]),
            (
                &["-fshort-enums", "-fno-short-enums"][..],
                ["-DSIZE_A=4", "-DSIZE_C=4"],
            ),
            (&[][..], ["-DSIZE_A=4", "-DSIZE_C=4"]),
        ] {
            for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
                let output = bcc(&[
                    &[
                        identity,
                        "--target=x86_64-unknown-linux-gnu",
                        "-nostdlibinc",
                        "-std=c23",
                        "-fsyntax-only",
                        "--input",
                        probe,
                    ][..],
                    options,
                    &sizes,
                ]
                .concat());
                assert!(
                    output.status.success(),
                    "{identity} {options:?}: {}",
                    text(&output.stderr)
                );
            }
        }
    }

    /// GNU `mode` on an enumeration definition gives it that width, with
    /// and without `-fshort-enums`, wherever the attribute stands on the
    /// tag, over `packed`; the enumeration is unsigned under GCC's rules
    /// when no value is negative and signed under Clang's, as each compiler
    /// makes it. A mode its values do not fit, or that is no integer mode,
    /// is an error in both; on an enumeration with a C23 fixed type GCC
    /// ignores the mode and Clang applies it, which bcc refuses by name.
    #[test]
    fn enumeration_modes_give_their_width() {
        let probe = "enum __attribute__((mode(QI))) a { a0 = 1 };\nenum __attribute__((mode(HI))) \
                     b { b0 = -1 };\nenum c { c0 = 1 } __attribute__((mode(DI)));\nenum \
                     __attribute__((mode(word))) d { d0 };\nenum __attribute__((packed, \
                     mode(SI))) e { e0 };\n_Static_assert(sizeof(enum a) == 1 && sizeof(enum b) \
                     == 2, \"ab\");\n_Static_assert(sizeof(enum c) == 8 && sizeof(enum d) == 8, \
                     \"cd\");\n_Static_assert(sizeof(enum e) == 4 && _Alignof(enum c) == 8, \
                     \"e\");\n_Static_assert((enum b)-1 < 0, \"b \
                     signed\");\n_Static_assert(((enum a)-1 < 0) == SIGNED, \"a\");\n";
        let run = |identity: &str, options: &[&str], source: &str| {
            bcc(&[
                &[
                    identity,
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdlibinc",
                    "-std=gnu23",
                    "--emit=ir",
                    "--input",
                    source,
                ][..],
                options,
            ]
            .concat())
        };
        for (identity, signed) in [
            ("--compiler-identity=gcc", "-DSIGNED=0"),
            ("--compiler-identity=clang", "-DSIGNED=1"),
        ] {
            for short in [&[][..], &["-fshort-enums"]] {
                let output = run(identity, &[short, &[signed]].concat(), probe);
                assert!(
                    output.status.success(),
                    "{identity} {short:?}: {}",
                    text(&output.stderr)
                );
            }
            for (source, message) in [
                (
                    "enum __attribute__((mode(QI))) e { e0 = -1, e1 = 200 };",
                    "specified mode too small for enumerated values",
                ),
                (
                    "enum __attribute__((mode(SF))) e { e0 };",
                    "invalid mode attribute",
                ),
            ] {
                let output = run(identity, &[], source);
                let stderr = text(&output.stderr);
                assert!(!output.status.success(), "{identity} {source}");
                assert!(stderr.contains(message), "{identity} {source}: {stderr}");
            }
        }
        let fixed = "enum __attribute__((mode(HI))) e : int { e0 };\nint size = sizeof(enum e);\n";
        let output = run("--compiler-identity=gcc", &[], fixed);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let output = run("--compiler-identity=clang", &[], fixed);
        let stderr = text(&output.stderr);
        assert!(
            stderr.contains(
                "not yet supported by lowering: the `mode` attribute on an enumeration with a \
                 fixed underlying type"
            ),
            "{stderr}"
        );
    }

    /// The width of an enumeration's mode reaches its enumerators: on an
    /// MSVC target, whose enumerations are otherwise `int`, a `mode(DI)`
    /// one keeps 64-bit values, and a `mode(TI)` one 128-bit values on every
    /// target, as in Clang (and GCC); a value above the signed 128-bit
    /// range, which only GCC's unsigned `TI` holds, is refused by name.
    /// `word` and `pointer` are the target's pointer width (4 bytes on
    /// wasm32), for enumerations and for other declarations. The argument
    /// must be one mode name (`mode(QI, HI)` is refused, as in both); under
    /// GCC's rules a mode beside a fixed underlying type is ignored with a
    /// warning whatever it names, as GCC 14 ignores it.
    #[test]
    fn enumeration_modes_reach_enumerators_and_targets() {
        let check = |target: &str, identity: &str, source: &str| {
            bcc(&[
                identity,
                target,
                "-nostdlibinc",
                "-std=gnu23",
                "-fsyntax-only",
                "--input",
                source,
            ])
        };
        let wide = "enum __attribute__((mode(DI))) e { a = 1LL << 40, b };\n_Static_assert(a == \
                    1LL << 40 && b == (1LL << 40) + 1, \"a b\");\n_Static_assert(sizeof(enum e) \
                    == 8, \"size\");\n";
        let ti = "enum __attribute__((mode(TI))) t { t0 = (__int128)1 << 80, t1 \
                  };\n_Static_assert(t0 == (__int128)1 << 80 && t1 == t0 + 1, \
                  \"t\");\n_Static_assert(sizeof(enum t) == 16, \"size\");\n";
        let pointer = "enum __attribute__((mode(pointer))) p { p0 };\ntypedef int w \
                       __attribute__((mode(word)));\ntypedef int u \
                       __attribute__((mode(unwind_word)));\n_Static_assert(sizeof(enum p) == \
                       WIDTH && sizeof(w) == WIDTH, \"p\");\n_Static_assert(sizeof(u) == WIDTH, \
                       \"u\");\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for target in [
                "--target=x86_64-pc-windows-msvc",
                "--target=x86_64-unknown-linux-gnu",
            ] {
                for source in [wide, ti] {
                    let output = check(target, identity, source);
                    assert!(
                        output.status.success(),
                        "{identity} {target}: {}",
                        text(&output.stderr)
                    );
                }
            }
            for (target, width) in [
                ("--target=x86_64-unknown-linux-gnu", "8"),
                ("--target=wasm32-unknown-unknown", "4"),
            ] {
                let output = check(target, identity, &pointer.replace("WIDTH", width));
                assert!(
                    output.status.success(),
                    "{identity} {target}: {}",
                    text(&output.stderr)
                );
            }
            for malformed in [
                "enum __attribute__((mode(QI, HI))) e { e0 };",
                "enum __attribute__((mode(QI + 42))) e { e0 };",
            ] {
                let output = check("--target=x86_64-unknown-linux-gnu", identity, malformed);
                assert!(!output.status.success(), "{identity} {malformed}");
                assert!(
                    text(&output.stderr).contains("invalid mode attribute"),
                    "{identity} {malformed}: {}",
                    text(&output.stderr)
                );
            }
        }
        let high = "enum __attribute__((mode(TI))) t { t0 = ((unsigned __int128)1 << 127) + 7 };";
        let output = check(
            "--target=x86_64-unknown-linux-gnu",
            "--compiler-identity=gcc",
            high,
        );
        assert!(
            text(&output.stderr)
                .contains("an enumerator above the signed 128-bit range is not supported"),
            "{}",
            text(&output.stderr)
        );
        let fixed = "enum __attribute__((mode(SF))) e : unsigned long { e0 \
                     };\n_Static_assert(sizeof(enum e) == 8, \"ignored\");\n";
        let output = check(
            "--target=x86_64-unknown-linux-gnu",
            "--compiler-identity=gcc",
            fixed,
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stderr).contains("mode"),
            "{}",
            text(&output.stderr)
        );
    }

    /// GNU `__alignof__` and `_Alignof` of an expression whose type is an
    /// array of unknown size, a flexible array member or `extern T a[];`,
    /// give its element type's alignment, as GCC and Clang do
    /// (`flex-array-counted-by-2`); other such expressions and the type name
    /// follow each identity's compiler.
    #[test]
    fn alignof_an_array_of_unknown_size_is_its_elements() {
        let probe = "struct s { int n; double d[]; } *p;\nstruct t { char c; struct { short x; } \
                     a[]; } *q;\nextern short ar[];\n_Static_assert(__alignof__(p->d) == 8 && \
                     _Alignof(p->d) == 8, \"d\");\n_Static_assert(__alignof__(q->a) == 2 && \
                     __alignof__(ar) == 2, \"a\");\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[
                identity,
                "--target=x86_64-unknown-linux-gnu",
                "-nostdlibinc",
                "-fsyntax-only",
                "--input",
                probe,
            ]);
            assert!(
                output.status.success(),
                "{identity}: {}",
                text(&output.stderr)
            );
        }
        // Another expression of such a type, and the type name itself: GCC
        // refuses both as incomplete; Clang takes the element's alignment
        // (the type name is a C2y change it accepts in every mode).
        for source in [
            "_Static_assert(__alignof__(*(int (*)[])0) == 4, \"deref\");",
            "_Static_assert(_Alignof(int[]) == 4 && __alignof__(short[]) == 2, \"type\");",
        ] {
            let check = |identity: &str| {
                bcc(&[
                    identity,
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdlibinc",
                    "-fsyntax-only",
                    "--input",
                    source,
                ])
            };
            assert!(
                !check("--compiler-identity=gcc").status.success(),
                "gcc {source}"
            );
            let output = check("--compiler-identity=clang");
            assert!(
                output.status.success(),
                "clang {source}: {}",
                text(&output.stderr)
            );
        }
        // Clang's `-pedantic` note on the type name before C2y, under
        // `-Wc2y-extensions`, for the ISO spellings alone and outside
        // `__extension__`.
        let source = "int a = _Alignof(int[]);\nint b = __alignof__(int[]);\nint c = \
                      __extension__ _Alignof(int[]);\n";
        let note = "'alignof' on an incomplete array type is a C2y extension [-Wc2y-extensions]";
        for (flags, reported) in [
            (&["-std=c17", "-pedantic"][..], true),
            (&["-std=c23", "-Wc2y-extensions"], true),
            (&["-std=c17"], false),
            (&["-std=c17", "-pedantic", "-Wno-c2y-extensions"], false),
            (&["-std=c2y", "-pedantic"], false),
        ] {
            let output = bcc(&[
                &[
                    "--compiler-identity=clang",
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdlibinc",
                    "-fsyntax-only",
                    "--input",
                    source,
                ][..],
                flags,
            ]
            .concat());
            let stderr = text(&output.stderr);
            assert!(output.status.success(), "{flags:?}: {stderr}");
            assert_eq!(
                stderr.matches(note).count(),
                usize::from(reported),
                "{flags:?}: {stderr}"
            );
            if reported {
                assert!(
                    stderr.contains("<input>:1:9") || stderr.contains(":1:9"),
                    "{stderr}"
                );
            }
        }
        let errors = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "-nostdlibinc",
            "-fsyntax-only",
            "-std=c17",
            "-pedantic-errors",
            "--input",
            source,
        ]);
        assert!(!errors.status.success());
        // Clang's pragmas naming `-Wc2y-extensions` map it, as those naming
        // `-Wpedantic` and `-Weverything` do.
        for (pragma, flags, wanted) in [
            (
                "error \"-Wc2y-extensions\"",
                &["-std=c17"][..],
                Some("error:"),
            ),
            (
                "warning \"-Wc2y-extensions\"",
                &["-std=c17"],
                Some("warning:"),
            ),
            (
                "ignored \"-Wc2y-extensions\"",
                &["-std=c17", "-pedantic-errors"],
                None,
            ),
            ("error \"-Wpedantic\"", &["-std=c17"], Some("error:")),
            ("ignored \"-Weverything\"", &["-std=c17", "-pedantic"], None),
        ] {
            let source = format!("#pragma clang diagnostic {pragma}\nint a = _Alignof(int[]);\n");
            let output = bcc(&[
                &[
                    "--compiler-identity=clang",
                    "--target=x86_64-unknown-linux-gnu",
                    "-nostdlibinc",
                    "-fsyntax-only",
                    "--input",
                    &source,
                ][..],
                flags,
            ]
            .concat());
            let stderr = text(&output.stderr);
            let reported = stderr
                .lines()
                .find(|line| line.contains("'alignof' on an incomplete array type"));
            assert_eq!(
                reported.map(|line| &line[..=line.find(':').unwrap()]),
                wanted,
                "{pragma} {flags:?}: {stderr}"
            );
        }
    }

    /// A wide character constant of several `wchar_t` units, several
    /// characters or one outside the BMP under `-fshort-wchar`, is GCC's
    /// warning and its last unit: `L'\U0001f600'` is the low surrogate
    /// `0xde00` with a 16-bit `wchar_t`. Clang's rules keep Clang's errors.
    #[test]
    fn wide_constants_of_several_units_keep_the_last_under_gcc() {
        run_everywhere(
            "gcc_dg_wide_constants.c",
            &["-fshort-wchar"],
            "de00 62 de00 61 1\n",
        );
        run_everywhere("gcc_dg_wide_constants.c", &[], "1f600 62 1f600 61 1\n");
        let source = "int a = L'ab';\nint b = L'\\U0001f600';\n";
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "-fshort-wchar",
            "--emit=ir",
            "--input",
            source,
        ]);
        let stderr = text(&gcc.stderr);
        assert!(gcc.status.success(), "{stderr}");
        assert_eq!(
            stderr
                .matches("warning: character constant too long for its type")
                .count(),
            2,
            "{stderr}"
        );
        let clang = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "-fshort-wchar",
            "--emit=ir",
            "--input",
            source,
        ]);
        assert!(!clang.status.success());
    }

    /// A write one past a local `char` array through a volatile index ends
    /// the program with `SIGABRT` from `__stack_chk_fail` at every level
    /// that guards the function, on both back ends, without and with bcc's
    /// optimizer, and not at a level that does not guard it, as GCC 13's
    /// code does for the same source. The guarded frame puts the array right
    /// below the guard and the scalars below the array, whatever order they
    /// are declared in, as GCC and Clang do.
    #[test]
    fn a_write_past_an_array_reaches_the_guard() {
        let source = "void use (void *, void *);\nvoid array_first (void) { char buffer[8]; long \
                      scalar = 0; use (buffer, &scalar); }\nvoid scalar_first (void) { long \
                      scalar = 0; char buffer[8]; use (buffer, &scalar); }\n";
        for backend in ["--backend=native", "--backend=llvm"] {
            let output = bcc(&[
                "--compiler-identity=gcc",
                "--target=x86_64-unknown-linux-gnu",
                "-fstack-protector-all",
                backend,
                "-S",
                "-o",
                "-",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let listing = text(&output.stdout);
            let (array, scalar) = if backend == "--backend=native" {
                ("leaq\t8(%rsp), %rdi", "leaq\t0(%rsp), %rsi")
            } else {
                ("leaq\t-16(%rbp), %rdi", "leaq\t-24(%rbp), %rsi")
            };
            assert_eq!(listing.matches(array).count(), 2, "{backend}\n{listing}");
            assert_eq!(listing.matches(scalar).count(), 2, "{backend}\n{listing}");
        }
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            return;
        }
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/gcc_dg_stack_smash.c");
        for (level, guarded) in [
            ("-fno-stack-protector", false),
            ("-fstack-protector", true),
            ("-fstack-protector-strong", true),
            ("-fstack-protector-all", true),
            ("-fstack-protector-explicit", false),
        ] {
            for backend in ["--backend=llvm", "--backend=native"] {
                for optimizer in ["--opt=none", "--opt=bcc"] {
                    let executable = temporary("smash.exe");
                    let built = bcc(&[
                        "--compiler-identity=gcc",
                        level,
                        backend,
                        optimizer,
                        fixture.to_str().unwrap(),
                        "-o",
                        executable.to_str().unwrap(),
                    ]);
                    assert!(built.status.success(), "{}", text(&built.stderr));
                    let run = run_native(&mut Command::new(&executable)).unwrap();
                    std::fs::remove_file(&executable).unwrap();
                    let signal = {
                        #[cfg(unix)]
                        {
                            std::os::unix::process::ExitStatusExt::signal(&run.status)
                        }
                        #[cfg(not(unix))]
                        {
                            None::<i32>
                        }
                    };
                    if guarded {
                        assert_eq!(signal, Some(6), "{level} {backend} {optimizer}");
                    } else {
                        // Unguarded, the write lands wherever the frame
                        // has it, and the program goes on.
                        assert_eq!(run.status.code(), Some(0), "{level} {backend} {optimizer}");
                    }
                }
            }
        }
    }

    /// Which functions each stack protector level guards follows GCC's
    /// rules on both back ends (`ssp-1`, `ssp-2`), checked against GCC 13
    /// and 14 on 29 functions at each level: `-fstack-protector` guards a
    /// character array of 8 bytes or more (also inside a structure or
    /// union), a dynamic allocation and `stack_protect`; `-strong` any
    /// array and any local whose address is taken; `-all` every function;
    /// `-explicit` `stack_protect` alone; none `no_stack_protector`.
    #[test]
    fn each_level_guards_the_functions_gcc_guards() {
        let source = "void use (void *);\nint c8 (void) { char a[8]; use (a); return 0; }\nint c7 \
                      (void) { char a[7]; use (a); return 0; }\nint i2 (void) { int a[2]; use \
                      (a); return 0; }\nint addr (void) { long x; use (&x); return 0; }\nint ints \
                      (void) { struct { int a, b; } s; use (&s); return 0; }\nint rc8 (void) { \
                      struct { char b[8]; int x; } s; use (&s); return 0; }\nint dyn (int n) { \
                      char a[n]; use (a); return 0; }\nint none (int n) { return n + 1; \
                      }\n__attribute__ ((stack_protect)) int attr (int n) { return n + 1; \
                      }\n__attribute__ ((no_stack_protector)) int exempt (void) { char a[64]; use \
                      (a); return 0; }\n";
        let functions = [
            "c8", "c7", "i2", "addr", "ints", "rc8", "dyn", "none", "attr", "exempt",
        ];
        for (level, expected) in [
            ("-fstack-protector", &["c8", "rc8", "dyn", "attr"][..]),
            (
                "-fstack-protector-strong",
                &["c8", "c7", "i2", "addr", "ints", "rc8", "dyn", "attr"],
            ),
            (
                "-fstack-protector-all",
                &[
                    "c8", "c7", "i2", "addr", "ints", "rc8", "dyn", "none", "attr",
                ],
            ),
            ("-fstack-protector-explicit", &["attr"]),
        ] {
            for backend in [&["--backend=native", "-S", "-o", "-"][..], &["--emit=asm"]] {
                let output = bcc(&[
                    &[
                        "--compiler-identity=gcc",
                        "--target=x86_64-unknown-linux-gnu",
                        level,
                        "--input",
                        source,
                    ][..],
                    backend,
                ]
                .concat());
                assert!(output.status.success(), "{}", text(&output.stderr));
                let listing = text(&output.stdout);
                let guarded: Vec<&str> = functions
                    .iter()
                    .copied()
                    .filter(|function| {
                        listing
                            .split(&format!("\n{function}:"))
                            .nth(1)
                            .and_then(|rest| rest.split(".cfi_endproc").next())
                            .is_some_and(|body| body.contains("%fs:40"))
                    })
                    .collect();
                assert_eq!(guarded, expected, "{level} {backend:?}");
            }
        }
        // Clang does not know `stack_protect`, and warns.
        let clang = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "-fstack-protector",
            "--emit=ir",
            "--input",
            "__attribute__ ((stack_protect)) int f (void) { return 7; }\n",
        ]);
        assert!(clang.status.success());
        assert!(
            text(&clang.stderr).contains("unknown attribute ignored: `stack_protect`"),
            "{}",
            text(&clang.stderr)
        );
        // bcc guards frames on Linux only: elsewhere GCC's identity ignores
        // `stack_protect` with a warning, as the personalities do the options.
        let windows = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-w64-windows-gnu",
            "--emit=ir",
            "--input",
            "__attribute__ ((stack_protect)) int f (void) { return 7; }\n",
        ]);
        assert!(windows.status.success());
        assert!(
            text(&windows.stderr).contains("attribute ignored: `stack_protect`"),
            "{}",
            text(&windows.stderr)
        );
        assert!(!text(&windows.stdout).contains("stack_protect"));
        // The native back end refuses `-fcf-protection` by name.
        let refused = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "-fcf-protection",
            "--backend=native",
            "-S",
            "-o",
            "-",
            "--input",
            "int f (void) { return 7; }\n",
        ]);
        assert!(!refused.status.success());
        assert!(
            text(&refused.stderr).contains("-fcf-protection"),
            "{}",
            text(&refused.stderr)
        );
    }

    /// GCC's closest-subobject answers of `__builtin_object_size` modes 1
    /// and 3 follow a pointer held in a variable once optimized, are
    /// bounded by a smaller allocation (mode 3 never exceeds what the
    /// object holds), and treat a trailing array reached through a pointer
    /// as flexible; without optimization they are GCC 14's `-O0` answers.
    /// GNU extension: GCC manual, "Object Size Checking".
    #[test]
    fn object_size_subobjects_follow_gcc() {
        run_everywhere("gcc_dg_object_size_subobjects.c", &["-w"], "ok\n");
    }

    /// GCC's static object sizes bound runtime offsets and loops (a
    /// pointer stays within its object), follow the C library calls that
    /// return their destination, and size `strdup` and `strndup` copies;
    /// parts of complex objects are subobjects.
    /// GNU extension: GCC manual, "Object Size Checking".
    #[test]
    fn object_size_ranges_follow_gcc() {
        run_optimized("gcc_dg_object_size_ranges.c", &["-w"], "ok\n");
    }

    /// `__builtin_dynamic_object_size` answers for the object a pointer
    /// reaches at run time through conditionals, joins and loops, for a
    /// member too, sizes a `strdup` copy with `strlen`, and bounds a
    /// `strndup` copy by its runtime count.
    /// GNU extension: GCC manual, "Object Size Checking".
    #[test]
    fn dynamic_object_sizes_follow_the_pointer_at_run_time() {
        run_optimized("gcc_dg_object_size_dynamic.c", &["-w"], "ok\n");
    }

    /// Object sizes stay bounds where GCC's do not: a `strndup` copy of
    /// an unterminated source holds the count plus one, a pointer moved
    /// back from a member to its structure (`container_of`) is not empty
    /// in mode 1, and a union member reached through a pointer has at
    /// least its own bytes, not the rest of the object, in mode 3.
    /// GNU extension: GCC manual, "Object Size Checking".
    #[test]
    fn object_sizes_bound_what_the_pointer_reaches() {
        run_everywhere("gcc_dg_object_size_bounds.c", &["-w"], "ok\n");
    }

    /// GNU `alloc_size` sizes the object a call returns, through a
    /// function, a pointer, a typedef or a member, in every mode and at run
    /// time; `calloc` of runtime counts is sized at run time; and an
    /// overflowing product says nothing rather than the number it wraps to.
    /// GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.
    #[test]
    fn alloc_size_sizes_the_object_a_call_returns() {
        run_optimized("gcc_dg_object_size_alloc_size.c", &["-w"], "ok\n");
    }

    /// GNU `alloc_size` wherever it may be written (a function before or
    /// after its declarator, a pointer, a member, a typedef of the function
    /// type or of the pointer, a parameter through such a typedef), on a
    /// function of each return type with parameters of each type, compiles
    /// to valid IR in a unit that asks object sizes, under both identities
    /// and with and without the optimizer: a function that does not return
    /// a pointer, or whose operands name no integer parameter, keeps no
    /// attribute (GCC and Clang warn), so no call of it is an allocation.
    /// Compile-only (`--emit=ir`), for any host.
    /// GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.
    #[test]
    fn alloc_size_on_any_declaration_compiles() {
        let returns = [
            "void *",
            "char *",
            "int",
            "long",
            "double",
            "void",
            "struct big",
            "_Complex double",
            "_Bool",
            "unsigned __int128",
        ];
        let integers = ["unsigned long", "int", "_Bool", "enum e", "_BitInt(70)"];
        let others = ["double", "char *", "struct big"];
        let places = [
            "function",
            "trailing",
            "pointer",
            "member",
            "typedef",
            "typedef_pointer",
            "parameter",
        ];
        for identity in ["gcc", "clang"] {
            // GCC ignores bad operands with a warning, so its unit has them
            // all; Clang refuses them, and a refused unit is never lowered.
            let (parameters, forms): (Vec<&str>, &[&str]) = if identity == "gcc" {
                (
                    integers.iter().chain(&others).copied().collect(),
                    &["1", "2, 1", "0", "3", "k"],
                )
            } else {
                (integers.to_vec(), &["1", "2, 1"])
            };
            let mut source = String::from(
                "struct big { char x[64]; };\nenum e { E0, E1 = 40 };\nint k;\nunsigned long \
                 q(char *p) { return __builtin_object_size(p, 0) + \
                 __builtin_dynamic_object_size(p, 1); }\n",
            );
            let mut index = 0;
            for result in returns {
                for parameter in &parameters {
                    for place in places {
                        for form in forms {
                            index += 1;
                            write_allocator(&mut source, index, result, parameter, place, form);
                        }
                    }
                }
            }
            let path = temporary("alloc-size-matrix.c");
            std::fs::write(&path, &source).unwrap();
            for optimizer in ["--opt=none", "--opt=bcc"] {
                let output = bcc(&[
                    "--target=x86_64-unknown-linux-gnu",
                    &format!("--compiler-identity={identity}"),
                    optimizer,
                    "-w",
                    "--emit=ir",
                    path.to_str().unwrap(),
                ]);
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{identity} {optimizer}: {}",
                    text(&output.stderr)
                );
            }
            std::fs::remove_file(path).unwrap();
        }
    }

    /// One allocator declaration of the matrix above, numbered `index`,
    /// and a function that calls it and asks the size of its result.
    fn write_allocator(
        source: &mut String,
        index: usize,
        result: &str,
        parameter: &str,
        place: &str,
        form: &str,
    ) {
        let attribute = format!("__attribute__((alloc_size({form})))");
        let argument = match parameter {
            | "struct big" => "(struct big){0}".to_owned(),
            | "char *" => "\"x\"".to_owned(),
            | _ => format!("({parameter}) 7"),
        };
        let (declaration, callee) = match place {
            | "function" => (
                format!("{attribute} {result} f{index}({parameter}, {parameter});"),
                format!("f{index}"),
            ),
            | "trailing" => (
                format!("{result} f{index}({parameter}, {parameter}) {attribute};"),
                format!("f{index}"),
            ),
            | "pointer" => (
                format!("{attribute} {result} (*f{index})({parameter}, {parameter});"),
                format!("f{index}"),
            ),
            | "member" => (
                format!(
                    "struct s{index} {{ {attribute} {result} (*g)({parameter}, {parameter}); }} \
                     s{index};"
                ),
                format!("s{index}.g"),
            ),
            | "typedef" => (
                format!(
                    "typedef {attribute} {result} (t{index})({parameter}, {parameter}); t{index} \
                     *f{index};"
                ),
                format!("f{index}"),
            ),
            | "typedef_pointer" => (
                format!(
                    "typedef {attribute} {result} (*t{index})({parameter}, {parameter}); t{index} \
                     f{index};"
                ),
                format!("f{index}"),
            ),
            | _ => (
                format!("typedef {attribute} {result} (t{index})({parameter}, {parameter});"),
                "h".to_owned(),
            ),
        };
        let call = format!("{callee}({argument}, {argument})");
        let body = if result == "void" {
            format!("{call};")
        } else {
            format!("{result} r = {call}; q((char *) &r);")
        };
        let parameters = if place == "parameter" {
            format!("t{index} *h")
        } else {
            "void".to_owned()
        };
        writeln!(
            source,
            "{declaration}\nvoid u{index}({parameters}) {{ {body} }}"
        )
        .unwrap();
    }

    /// `alloc_size` faults in each compiler's words: GCC warns and ignores
    /// the attribute (its operand count is an error), Clang refuses bad
    /// operands and warns of a function that does not return a pointer.
    #[test]
    fn alloc_size_faults_follow_each_compiler() {
        let source = "\
typedef unsigned long size_t;
__attribute__((alloc_size(1))) int f1(size_t n);
__attribute__((alloc_size(2))) void *f2(size_t n);
__attribute__((alloc_size(0))) void *f3(size_t n);
__attribute__((alloc_size(1))) void *f4(double n);
__attribute__((alloc_size(1,2,3))) void *f5(size_t a, size_t b, size_t c);
int k;
__attribute__((alloc_size(k))) void *f6(size_t n);
__attribute__((alloc_size(2,1))) void *f7(size_t n, double m);
struct S { __attribute__((alloc_size(1))) long (*m)(size_t); };
__attribute__((alloc_size(1))) int obj;
";
        let path = temporary("alloc-size-faults.c");
        std::fs::write(&path, source).unwrap();
        for (identity, expected) in [
            (
                "gcc",
                &[
                    "warning: 'alloc_size' attribute ignored on a function returning 'int' \
                     [-Wattributes]",
                    "warning: 'alloc_size' attribute argument value '2' exceeds the number of \
                     function parameters 1 [-Wattributes]",
                    "warning: 'alloc_size' attribute argument value '0' does not refer to a \
                     function parameter [-Wattributes]",
                    "warning: 'alloc_size' attribute argument value '1' refers to parameter type \
                     'double' [-Wattributes]",
                    "error: wrong number of arguments specified for 'alloc_size' attribute",
                    "warning: 'alloc_size' attribute argument value 'k' is not an integer \
                     constant [-Wattributes]",
                    "warning: 'alloc_size' attribute argument 1 value '2' refers to parameter \
                     type 'double' [-Wattributes]",
                    "warning: 'alloc_size' attribute ignored on a function returning 'long int' \
                     [-Wattributes]",
                    "warning: 'alloc_size' attribute only applies to function types [-Wattributes]",
                ][..],
            ),
            (
                "clang",
                &[
                    "warning: 'alloc_size' attribute only applies to return values that are \
                     pointers [-Wignored-attributes]",
                    "error: 'alloc_size' attribute parameter 1 is out of bounds",
                    "error: 'alloc_size' attribute parameter 1 is out of bounds",
                    "error: 'alloc_size' attribute argument may only refer to a function \
                     parameter of integer type",
                    "error: 'alloc_size' attribute takes no more than 2 arguments",
                    "error: 'alloc_size' attribute requires parameter 1 to be an integer constant",
                    "error: 'alloc_size' attribute argument may only refer to a function \
                     parameter of integer type",
                    "warning: 'alloc_size' attribute only applies to return values that are \
                     pointers [-Wignored-attributes]",
                    "warning: 'alloc_size' attribute only applies to non-K&R-style functions \
                     [-Wignored-attributes]",
                ][..],
            ),
        ] {
            let output = bcc(&[
                "--target=x86_64-unknown-linux-gnu",
                &format!("--compiler-identity={identity}"),
                "-fsyntax-only",
                path.to_str().unwrap(),
            ]);
            let stderr = text(&output.stderr);
            let found: Vec<&str> = stderr
                .lines()
                .filter(|line| line.starts_with("warning: ") || line.starts_with("error: "))
                .filter(|line| line.contains("alloc_size"))
                .collect();
            assert_eq!(found, expected, "{identity}:\n{stderr}");
            assert_eq!(output.status.code(), Some(1), "{identity}:\n{stderr}");
        }
        std::fs::remove_file(path).unwrap();
    }

    /// Members of GNU structures with members of variable size lie at
    /// offsets known at run time, a member of variable size has no known
    /// fewest bytes, and a conditional over a variable length array answers
    /// for the object chosen.
    /// GNU extension: GCC manual, "Object Size Checking", "Variable Length".
    #[test]
    fn variable_sizes_bound_what_is_left() {
        run_optimized("gcc_dg_object_size_variable.c", &["-w"], "ok\n");
    }

    /// `-fstrict-flex-arrays=N` (and the bare option, level 3) and a
    /// member's `strict_flex_array (N)` decide which trailing arrays are
    /// flexible for the object-size builtins, as GCC 14 decides.
    #[test]
    fn strict_flex_array_levels_decide_trailing_arrays() {
        for (option, level) in [
            ("-fstrict-flex-arrays=0", "0"),
            ("-fstrict-flex-arrays=1", "1"),
            ("-fstrict-flex-arrays=2", "2"),
            ("-fstrict-flex-arrays=3", "3"),
            ("-fstrict-flex-arrays", "3"),
            ("-fno-strict-flex-arrays", "0"),
        ] {
            let define = format!("-DLEVEL={level}");
            run_optimized("gcc_dg_strict_flex_arrays.c", &[option, &define], "ok\n");
        }
    }

    /// GCC lets a designator lead into the flexible array member of a
    /// static object's own initializer, which extends the member; Clang
    /// refuses it, as do both compilers for an automatic object or a member
    /// of a member, and bcc's rules for each identity follow them.
    #[test]
    fn designators_reach_into_a_static_flexible_array_member() {
        run_everywhere(
            "gcc_dg_flexible_designators.c",
            &[],
            "1: 50 98 99 100 0\n2: 0 0 97\n3: 97 98 99\n4: 7 7 7 7\n5: 113 0\n6: 1 9\n7: 0 4\n",
        );
        let declaration = "struct T { int a; char b[]; };\n";
        // The object holds the member's extent, as GCC sizes the symbol.
        let sized = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "-pedantic",
            "--emit=ir",
            "--input",
            &format!("{declaration}struct T t = {{ 1, .b[5] = 1 }};\n"),
        ]);
        let stderr = text(&sized.stderr);
        assert!(sized.status.success(), "{stderr}");
        assert!(
            stderr.contains("warning: 'flexible array initialization' is a GNU extension"),
            "{stderr}"
        );
        assert!(
            text(&sized.stdout).contains("global @t external size 10,"),
            "{}",
            text(&sized.stdout)
        );
        for (identity, source, message) in [
            (
                "--compiler-identity=clang",
                "struct T t = { 1, .b[2] = 1 };",
                "designator into flexible array member subobject",
            ),
            (
                "--compiler-identity=gcc",
                "void f (void) { struct T t = { 1, .b[2] = 1 }; (void) t; }",
                "designator into flexible array member subobject",
            ),
            (
                "--compiler-identity=gcc",
                "struct U { int x; struct T t; } u = { 1, .t.b[2] = 1 };",
                "designator into flexible array member subobject",
            ),
        ] {
            let output = bcc(&[
                identity,
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                "--input",
                &format!("{declaration}{source}\n"),
            ]);
            let stderr = text(&output.stderr);
            assert!(!output.status.success(), "{identity} {source}: {stderr}");
            assert!(stderr.contains(message), "{identity} {source}: {stderr}");
        }
    }

    /// GCC's `__builtin_ia32_pand128` and the other SSE and SSE2 bitwise
    /// builtins work on their operands' bits under the GCC identity; Clang
    /// has none of them.
    #[test]
    fn gcc_sse_bitwise_builtins_work_on_bits() {
        run_everywhere(
            "gcc_dg_sse_bitwise.c",
            &[],
            concat!(
                "000f000f000f000f 0000000000001234\n",
                "00f000f000f000f0 0000000000000000\n",
                "0fff0fff0fff0fff ffffffffffffffff\n",
                "0ff00ff00ff00ff0 ffffffffffffedcb\n",
                "00000000 ffffffff 80000000\n",
                "3fc00000 c03fffff 00000000\n",
                "7fc00123 803ffedc 00000000\n",
                "00000000 c0000000 c0000000\n",
                "8000000000000000 0000000000000000\n",
                "4008000000000000 3fe0000000000000\n",
                "c008000000000000 bfe0000000000000\n",
                "4008000000000000 bfe0000000000000\n",
            ),
        );
        let source = "int a = __has_builtin (__builtin_ia32_pxor128);\n";
        for (identity, value) in [("gcc", "1"), ("clang", "0")] {
            let output = bcc(&[
                &format!("--compiler-identity={identity}"),
                "--target=x86_64-unknown-linux-gnu",
                "-E",
                "--input",
                source,
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            assert!(
                text(&output.stdout).contains(&format!("int a = {value};")),
                "{identity}: {}",
                text(&output.stdout)
            );
        }
    }

    /// An alias names its target by the target's symbol, which an assembler
    /// label replaces, and an alias with a label is emitted as that label,
    /// as GCC and Clang resolve them; the C name of a labelled target names
    /// nothing.
    #[test]
    fn aliases_resolve_assembler_labels() {
        run_everywhere("gcc_dg_label_aliases.c", &[], "5 5 1 12\n");
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[
                identity,
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                "--input",
                "int x __asm__ (\"y\") = 2;\nextern int z __attribute__ ((alias (\"x\")));\n",
            ]);
            let stderr = text(&output.stderr);
            assert!(!output.status.success(), "{identity}: {stderr}");
            assert!(
                stderr.contains("alias must point to a defined variable or function"),
                "{identity}: {stderr}"
            );
        }
    }

    /// An imaginary integer constant's `i` or `j` may stand anywhere among
    /// its suffix letters, as GCC and Clang read it, but not between the two
    /// `l`s of `ll`.
    #[test]
    fn imaginary_integer_suffixes_stand_anywhere() {
        let output = bcc(&[
            "--compiler-identity=gcc",
            "--interpret",
            "--input",
            "int printf (const char *, ...);\nint main (void) {\n  _Complex long double i = 1ill, \
             j = 4JLL, k = 2uil;\n  _Complex long long l = 3liu;\n  printf (\"%Lg %Lg %Lg %lld \
             %d\\n\", __real__ (i * i), __imag__ j, __imag__ k, __imag__ l, (int) sizeof l);\n  \
             return 0;\n}\n",
        ]);
        assert_eq!(
            (output.status.code(), text(&output.stdout).as_str()),
            (Some(0), "-1 4 2 3 16\n"),
            "{}",
            text(&output.stderr)
        );
        let output = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--input",
            "_Complex long long a = 1lil;\n",
        ]);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(
            stderr.contains("invalid integer constant `1lil`"),
            "{stderr}"
        );
    }

    /// `++` and `--` on a complex operand step its real part only, keeping
    /// the sign of an imaginary zero; before C2y it is GCC's and Clang's
    /// extension, which `-pedantic` reports in each one's words (Clang 23's
    /// under `-Wc2y-extensions`), and C2y takes it.
    #[test]
    fn complex_operands_step_their_real_part() {
        run_everywhere(
            "gcc_dg_complex_steps.c",
            &[],
            "0 1 1 1\n-2 2 -1 2\n2.5 0\n6 0\n-1 4 2 3 16\n",
        );
        run_everywhere(
            "gcc_dg_complex_steps.c",
            &["-std=c2y"],
            "0 1 1 1\n-2 2 -1 2\n2.5 0\n6 0\n-1 4 2 3 16\n",
        );
        let source = "_Complex float a;\nvoid f (void) { a++; }\n";
        for (identity, standard, message) in [
            (
                "gcc",
                "-std=c17",
                Some("ISO C does not support '++' and '--' on complex types"),
            ),
            (
                "clang",
                "-std=c17",
                Some("'++' on an object of complex type is a C2y extension [-Wc2y-extensions]"),
            ),
            ("gcc", "-std=c2y", None),
            ("clang", "-std=c2y", None),
        ] {
            let output = bcc(&[
                &format!("--compiler-identity={identity}"),
                "--target=x86_64-unknown-linux-gnu",
                standard,
                "-pedantic",
                "--emit=ir",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert!(output.status.success(), "{identity} {standard}: {stderr}");
            match message {
                | Some(message) => assert!(stderr.contains(message), "{identity}: {stderr}"),
                | None => assert!(!stderr.contains("warning"), "{identity}: {stderr}"),
            }
        }
    }

    /// A 16-byte value takes a whole SSE register for `x`, as GCC and
    /// Clang move `__int128`, `__float128` and vectors there; GCC also a
    /// structure of 16 bytes, which Clang refuses. The interpreter runs no
    /// assembly, so the program runs on the two compiled back ends.
    #[test]
    fn sixteen_byte_values_take_an_sse_register() {
        let expected = "10 14 10 14 f f\n11 22 33 44 2 1 64 0\n6 8 10\n";
        run_compiled("gcc_dg_sse_quadword_asm.c", &[], expected);
        let source = "struct pair { long lo, hi; };\nvoid f (struct pair *p) { __asm__ (\"\" : \
                      \"+x\" (*p)); }\n";
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--input",
            source,
        ]);
        assert!(gcc.status.success(), "{}", text(&gcc.stderr));
        let clang = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--input",
            source,
        ]);
        let stderr = text(&clang.stderr);
        assert!(!clang.status.success(), "{stderr}");
        assert!(!stderr.contains("internal error"), "{stderr}");
        for value in [
            "__int128",
            "__float128",
            "int __attribute__ ((vector_size (16)))",
        ] {
            let output = bcc(&[
                "--compiler-identity=clang",
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                "--input",
                &format!("void f ({value} *p) {{ __asm__ (\"\" : \"+x\" (*p)); }}\n"),
            ]);
            assert!(output.status.success(), "{value}: {}", text(&output.stderr));
        }
    }

    /// `__builtin_call_with_static_chain` makes its call with the pointer as
    /// the static chain and has the call's value; a function that takes no
    /// chain ignores it, also in the interpreter. GCC and Clang refuse other
    /// operands in their own words, and Clang a call in parentheses.
    #[test]
    fn calls_take_an_explicit_static_chain() {
        run_everywhere("gcc_dg_static_chain_call.c", &[], "5 9 7 -7\n");
        run_compiled("gcc_dg_static_chain_register.c", &[], "1 1\n");
        let source = "int f (void); int v;\nvoid g (char *c) {\n  \
                      __builtin_call_with_static_chain (v, c);\n  \
                      __builtin_call_with_static_chain (f (), 1);\n  \
                      __builtin_call_with_static_chain ((f ()), c);\n  \
                      __builtin_call_with_static_chain (__builtin_abs (1), c);\n}\n";
        for (identity, expected) in [
            (
                "gcc",
                &[
                    "first argument to '__builtin_call_with_static_chain' must be a call \
                     expression",
                    "second argument to '__builtin_call_with_static_chain' must be a pointer type",
                ][..],
            ),
            (
                "clang",
                &[
                    "first argument to __builtin_call_with_static_chain must be a non-member call \
                     expression",
                    "second argument to __builtin_call_with_static_chain must be of pointer type",
                    "first argument to __builtin_call_with_static_chain must not be a builtin call",
                ][..],
            ),
        ] {
            let output = bcc(&[
                &format!("--compiler-identity={identity}"),
                "--target=x86_64-unknown-linux-gnu",
                "-fsyntax-only",
                "--input",
                source,
            ]);
            let stderr = text(&output.stderr);
            assert!(!output.status.success(), "{identity}: {stderr}");
            for message in expected {
                assert!(stderr.contains(message), "{identity}: {stderr}");
            }
            let errors = stderr.matches("error: ").count();
            assert_eq!(errors, if identity == "gcc" { 3 } else { 4 }, "{stderr}");
        }
    }

    /// Each `__builtin_call_with_static_chain` passes its chain to its own
    /// call however the builtins nest, as GCC 14 and Clang 23 do: in an
    /// argument, the chain, the callee, under `?:`, a comma or a statement
    /// expression.
    #[test]
    fn nested_static_chain_calls_keep_their_chains() {
        run_compiled("gcc_dg_static_chain_nesting.c", &[], "1 1 1 1 1 1\n");
    }

    /// The WebAssembly back end refuses a static chain call by name, as
    /// Clang does, rather than emit a `call_indirect` that traps.
    #[test]
    fn webassembly_refuses_static_chain_calls() {
        let output = bcc(&[
            "--compiler-identity=gcc",
            "--target=wasm32-unknown-unknown",
            "--emit=asm",
            "--input",
            "static int marker;\nstatic int callee (int n) { return n + 1; }\nstatic int \
             (*volatile fp) (int) = callee;\nint main (void) { return \
             __builtin_call_with_static_chain (fp (6), &marker) != 7; }\n",
        ]);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert!(
            stderr.contains("an indirect call with a static chain"),
            "{stderr}"
        );
        assert!(!stderr.contains("internal error"), "{stderr}");
    }

    /// A call through a pointer to a GNU nested function, made with an
    /// explicit chain, reaches it with its trampoline's chain, in the
    /// interpreter as on the machine.
    #[test]
    fn a_trampoline_replaces_an_explicit_chain() {
        run_everywhere("gcc_dg_static_chain_trampoline.c", &[], "7 8\n");
    }

    /// An alias names the symbol a definition under an assembler label
    /// takes, whatever declarations of that symbol come before or after.
    #[test]
    fn label_aliases_find_the_definition_of_their_symbol() {
        run_everywhere("gcc_dg_label_alias_collisions.c", &[], "3 3 4 4 5 6\n");
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[
                identity,
                "--target=x86_64-unknown-linux-gnu",
                "--emit=ir",
                "--input",
                "int f (void) __asm__ (\"g\");\nint f (void) { return 3; }\nextern int g \
                 (void);\nextern int a (void) __attribute__ ((alias (\"g\")));\n",
            ]);
            assert!(
                output.status.success(),
                "{identity}: {}",
                text(&output.stderr)
            );
        }
    }

    /// An array or function given to `x` as an input is its address, as an
    /// rvalue is, held in an SSE register as 64 bits under both identities.
    #[test]
    fn decayed_inputs_take_an_sse_register() {
        run_compiled("gcc_dg_sse_pointer_asm.c", &[], "1 1 1 1\n");
        let output = bcc(&[
            "--compiler-identity=clang",
            "--target=x86_64-unknown-linux-gnu",
            "--emit=ir",
            "--input",
            "void f (void) { char a[16]; __asm__ (\"\" :: \"x\" (a)); }\n",
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
    }

    /// Runs `fixture` under the GCC identity on the LLVM and native back
    /// ends, each without and with bcc's optimizer, expecting exit status 0
    /// and `expected` on stdout.
    fn run_compiled(fixture: &str, options: &[&str], expected: &str) {
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the fixture runs on an x86-64 Linux host");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture);
        let common = [
            &["--compiler-identity=gcc", source.to_str().unwrap()][..],
            options,
        ]
        .concat();
        for optimizer in ["--opt=none", "--opt=bcc"] {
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

    /// [`run_everywhere`] with bcc's optimizer only: the answers the
    /// program checks are those GCC gives when optimizing.
    fn run_optimized(fixture: &str, options: &[&str], expected: &str) {
        if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
            eprintln!("skipping: the fixture runs on an x86-64 Linux host");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture);
        let common = [
            &[
                "--compiler-identity=gcc",
                source.to_str().unwrap(),
                "--opt=bcc",
            ][..],
            options,
        ]
        .concat();
        let output = bcc(&[&common[..], &["--interpret"]].concat());
        assert_eq!(
            (output.status.code(), text(&output.stdout).as_str()),
            (Some(0), expected),
            "interpreter {options:?}: {}",
            text(&output.stderr)
        );
        for backend in ["--backend=llvm", "--backend=native"] {
            let executable = temporary("program.exe");
            let built =
                bcc(&[&common[..], &[backend, "-o", executable.to_str().unwrap()]].concat());
            assert!(built.status.success(), "{backend}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(
                (run.status.code(), text(&run.stdout).as_str()),
                (Some(0), expected),
                "{backend} {options:?}"
            );
            std::fs::remove_file(executable).unwrap();
        }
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

    /// [`run_everywhere`] for the `wasm32-wasip1` target, under `node`,
    /// without and with bcc's optimizer; skipped without `node`.
    fn run_on_wasm32(fixture: &str, options: &[&str], expected: &str) {
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let source = root.join("tests/fixtures/programs").join(fixture);
        for optimizer in ["--opt=none", "--opt=bcc"] {
            let module = temporary("program.wasm");
            let built = bcc(&[
                &[
                    "--compiler-identity=gcc",
                    "--target=wasm32-wasip1",
                    optimizer,
                    source.to_str().unwrap(),
                    "-o",
                    module.to_str().unwrap(),
                ][..],
                options,
            ]
            .concat());
            assert!(
                built.status.success(),
                "wasm32 {optimizer}: {}",
                text(&built.stderr)
            );
            let run = run_native(
                Command::new("node")
                    .arg("--no-warnings")
                    .arg(root.join("scripts/wasm/run.mjs"))
                    .arg(&module),
            )
            .unwrap();
            assert_eq!(
                (run.status.code(), text(&run.stdout).as_str()),
                (Some(0), expected),
                "wasm32 {optimizer}: {}",
                text(&run.stderr)
            );
            std::fs::remove_file(module).unwrap();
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
