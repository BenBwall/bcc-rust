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
