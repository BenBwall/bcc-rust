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
                "-0x1.8p+1 -0x1.bp+4 -0x0p+0 \n-2 0 0.125 1 1 1 13244\n3 2 -3 11\n",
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
    /// underlying types.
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
