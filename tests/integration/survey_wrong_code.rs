//! Wrong code the GCC 15.2 testsuite survey under `--gcc-mode` found, each
//! checked on every back end: the IR interpreter, LLVM at `-O0` and `-O2`,
//! and the native back end. Each program aborts on a wrong value, so it
//! checks itself; the ones that print print what GCC and Clang print.
//!
//! - Bytes of malformed UTF-8 in literals stay bytes, as GCC and Clang keep
//!   them (gcc.c-torture/execute/20000227-1.c); the source files are written at
//!   run time so the repository holds no malformed UTF-8.
//! - A union whose first member is an x87 `long double` initialized with `{0}`
//!   is zeroed whole, and one initialized with another constant is copied from
//!   a constant image (gcc.dg/torture/pr58416.c).
//! - `__alignof__` of a function reads its `aligned` attribute
//!   (gcc.c-torture/execute/align-3.c).
//! - `va_arg` evaluates the size expressions of its type name
//!   (gcc.dg/vla-14.c), and under GCC's rules an `alloca` block outlives the
//!   VLA scope it was made in (gcc.dg/vla-24.c).
//! - Under C90 a selection or iteration statement forms no block, so a tag or
//!   enumeration constant declared in its controlling expression stays visible
//!   after it (gcc.dg/c90-scope-1.c).
//! - Under GCC's rules a floating constant converted out of an integer's range
//!   folds to the bound GCC saturates it to
//!   (gcc.c-torture/execute/20031003-1.c).
//! - Under GCC's rules the arms of a floating `?:` converted to an integer
//!   saturate one by one, to a bit-field's width when stored into one (review
//!   of #231).
//! - A trailing array reached through a pointer has no subobject size of its
//!   own for `__builtin_object_size` mode 1 (`gcc.dg/pr101836_5.c`).
//! - Under GCC's rules the size-specific atomic routines such as
//!   `__atomic_store_16` have libatomic's prototypes, so their operands keep
//!   their width (gcc.dg/atomic-store-6.c).
//! - The conversions between floating types and `_BitInt` wider than 128 bits
//!   round as the rounding mode asks, raise "invalid" and saturate out of
//!   range, and raise "inexact" for a discarded fraction (gcc.dg/bitint-28.c,
//!   bitint-29.c, bitint-31.c).
//!
//! The LLVM test-suite survey under `--clang-mode` found more:
//!
//! - A GNU `x ?: y` whose tested value is complex passes both parts to its
//!   result (UnitTests/conditional-gnu-ext.c), where lowering stopped with an
//!   internal error.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        path::PathBuf,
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

    const IDENTITIES: [&str; 2] = ["--compiler-identity=clang", "--compiler-identity=gcc"];

    #[test]
    fn malformed_utf8_bytes_stay_bytes_in_narrow_and_utf8_literals() {
        let source = b"#include <stdio.h>\n\
            static const unsigned char f[] = \"\\0\\377\";\n\
            static const unsigned char g[] = \"\\0\xff\";\n\
            int main(void) {\n\
            const char *h = \"a\xe2\x82z\";\n\
            int c = '\xff', m = '\xe2\x82';\n\
            if (sizeof f != 3 || sizeof g != 3 || f[1] != g[1]) return 1;\n\
            if (h[1] != '\\342' || h[2] != '\\202' || h[3] != 'z') return 2;\n\
            if (c != (char)0xff || m != 0xe282) return 3;\n\
            puts(\"ok\");\n\
            return 0;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &["-w"], "ok\n");
        }
        let utf8 = b"int main(void) {\n\
            const char *s = (const char *)u8\"\xff\";\n\
            return !(sizeof u8\"\xff\" == 2 && (unsigned char)s[0] == 0xff);\n\
            }\n";
        prints_on_every_back_end("--compiler-identity=gcc", utf8, &["-std=gnu23"], "");
    }

    /// A `#line` name keeps its bytes, so `__FILE__` spells them, as in GCC
    /// and Clang.
    #[test]
    fn line_names_keep_malformed_utf8_bytes() {
        let source = b"#include <stdio.h>\n#line 7 \"f\xff.c\"\n\
            int main(void) {\n\
            for (const char *p = __FILE__; *p; p++) printf(\"%02x \", (unsigned char)*p);\n\
            printf(\"%d\\n\", __LINE__);\n\
            return 0;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &["-w"], "66 ff 2e 63 9\n");
        }
    }

    /// A quoted header name holding bytes of malformed UTF-8 opens the file
    /// whose name holds those bytes, and `__FILE__` keeps them.
    #[cfg(unix)]
    #[test]
    fn include_names_keep_malformed_utf8_bytes() {
        use std::{
            fmt::Write as _,
            os::unix::ffi::OsStrExt as _,
        };
        let name = [
            format!("bcc-survey-{}-h", std::process::id()).as_bytes(),
            b"\xff.h",
        ]
        .concat();
        let header = std::env::temp_dir().join(std::ffi::OsStr::from_bytes(&name));
        std::fs::write(&header, b"static const char *header_file = __FILE__;\n").unwrap();
        let source = [
            &b"#include <stdio.h>\n#include <string.h>\n#include \""[..],
            &name,
            b"\"\n\
            int main(void) {\n\
            for (const char *p = strrchr(header_file, '/') + 1; *p; p++)\n\
            printf(\"%02x \", (unsigned char)*p);\n\
            return 0;\n\
            }\n",
        ]
        .concat();
        let expected = name.iter().fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x} ").unwrap();
            text
        });
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, &source, &["-w"], &expected);
        }
        std::fs::remove_file(header).unwrap();
    }

    /// Clang warns once per unprefixed literal and rejects prefixed ones;
    /// GCC is silent but cannot convert them to the wide encodings.
    #[test]
    fn malformed_utf8_literals_are_diagnosed_as_each_identity() {
        let narrow = b"const char *s = \"a\xffb\";\nint c = '\xff';\n";
        let output = check("--compiler-identity=clang", narrow, &[]);
        let stderr = text(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert_eq!(
            stderr
                .matches(
                    "warning: illegal character encoding in string literal \
                     [-Winvalid-source-encoding]"
                )
                .count(),
            1,
            "{stderr}"
        );
        assert!(
            stderr.contains(
                "warning: illegal character encoding in character literal \
                 [-Winvalid-source-encoding]"
            ),
            "{stderr}"
        );
        assert!(stderr.contains("\"a<FF>b\""), "{stderr}");
        let output = check(
            "--compiler-identity=clang",
            narrow,
            &["-Wno-invalid-source-encoding"],
        );
        assert_eq!(text(&output.stderr), "", "the group silences it");
        let output = check("--compiler-identity=clang", narrow, &["-pedantic-errors"]);
        let stderr = text(&output.stderr);
        assert!(!output.status.success(), "{stderr}");
        assert_eq!(
            stderr
                .matches("error: illegal character encoding in ")
                .count(),
            2,
            "-pedantic-errors promotes it: {stderr}"
        );
        let output = check(
            "--compiler-identity=clang",
            narrow,
            &["-pedantic-errors", "-Wno-invalid-source-encoding"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let output = check("--compiler-identity=gcc", narrow, &["-pedantic-errors"]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let output = check("--compiler-identity=gcc", narrow, &[]);
        assert!(output.status.success());
        assert_eq!(text(&output.stderr), "");
        for prefix in ["u8", "u", "U", "L"] {
            let source = [
                format!("const void *s = {prefix}\"a").as_bytes(),
                b"\xff\";\n",
            ]
            .concat();
            let clang = check("--compiler-identity=clang", &source, &["-std=gnu23"]);
            assert!(!clang.status.success(), "{prefix}");
            assert!(
                text(&clang.stderr)
                    .contains("error: illegal character encoding in string literal\n"),
                "{prefix}: {}",
                text(&clang.stderr)
            );
            let gcc = check("--compiler-identity=gcc", &source, &["-std=gnu23"]);
            assert_eq!(gcc.status.success(), prefix == "u8", "{prefix}");
            if prefix != "u8" {
                assert!(
                    text(&gcc.stderr).contains(
                        "error: converting to execution character set: Invalid or incomplete \
                         multibyte or wide character"
                    ),
                    "{prefix}: {}",
                    text(&gcc.stderr)
                );
            }
        }
        let stray = check("--compiler-identity=gcc", b"int x;\n\xff\n", &[]);
        assert!(
            text(&stray.stderr).contains("error: stray byte <FF> in source"),
            "{}",
            text(&stray.stderr)
        );
    }

    /// An unprefixed literal joined to a prefixed one takes its prefix:
    /// Clang's warning becomes the prefixed literal's error, and GCC
    /// cannot convert the bytes to a wide encoding but keeps them in `u8`.
    #[test]
    fn malformed_utf8_joined_to_prefixed_literals_is_diagnosed() {
        for (prefix, gcc_error) in [("L", true), ("u", true), ("u8", false)] {
            let source = [
                format!("const void *s = {prefix}\"a\" \"b").as_bytes(),
                b"\xff\" ",
                format!("{prefix}\"w\";\nconst char *n = \"c").as_bytes(),
                b"\xff\" \"d\";\n",
            ]
            .concat();
            let clang = check("--compiler-identity=clang", &source, &["-std=gnu23"]);
            let stderr = text(&clang.stderr);
            assert!(!clang.status.success(), "{prefix}: {stderr}");
            assert_eq!(
                stderr
                    .matches("error: illegal character encoding in string literal\n")
                    .count(),
                1,
                "{prefix}: {stderr}"
            );
            assert_eq!(
                stderr
                    .matches(
                        "warning: illegal character encoding in string literal \
                         [-Winvalid-source-encoding]"
                    )
                    .count(),
                1,
                "{prefix}: only the unprefixed join warns: {stderr}"
            );
            let clang = check(
                "--compiler-identity=clang",
                &source,
                &["-std=gnu23", "-Wno-invalid-source-encoding"],
            );
            assert!(
                !clang.status.success(),
                "{prefix}: the group leaves the error"
            );
            let gcc = check("--compiler-identity=gcc", &source, &["-std=gnu23"]);
            let stderr = text(&gcc.stderr);
            assert_eq!(gcc.status.success(), !gcc_error, "{prefix}: {stderr}");
            assert_eq!(
                stderr.contains("error: converting to execution character set"),
                gcc_error,
                "{prefix}: {stderr}"
            );
        }
    }

    /// `-E` copies the bytes of a string literal that is not UTF-8, as GCC
    /// does.
    #[test]
    fn preprocessing_keeps_malformed_utf8_bytes() {
        let input = temporary("raw.c");
        std::fs::write(&input, b"#define S(x) #x\nconst char *t = S(\xffz);\n").unwrap();
        let output = bcc(&["--gcc-mode", "-E", "-P", input.to_str().unwrap()]);
        std::fs::remove_file(&input).unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert_eq!(output.stdout, b"const char *t = \"\xffz\";\n");
    }

    /// An initializer that a later one overrides entirely is not evaluated,
    /// as GCC and Clang leave it (C11 §6.7.9p19, footnote 151; GCC's
    /// gcc.dg/cpp/embed-12.c): `f` runs only for the values that reach the
    /// object.
    #[test]
    fn overridden_initializers_are_not_evaluated() {
        let source = b"#include <stdio.h>\n\
            int n;\n\
            int f(int x) { n++; return x; }\n\
            struct p { int a, b; };\n\
            int main(void) {\n\
            int a[3] = { [1] = f(1), [1] = 5, [2] = f(2) };\n\
            struct p s = { .a = f(3), .b = 1, .a = 4 };\n\
            struct p t[2] = { [0] = { f(5), f(6) }, [0].a = 9, [1] = { f(7) }, [1] = { 4, 5 } };\n\
            printf(\"%d %d %d %d %d %d %d\\n\", a[1], a[2], s.a, t[0].a, t[0].b, t[1].a, n);\n\
            return 0;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &["-w"], "5 2 4 9 6 4 2\n");
        }
    }

    /// GCC computes with a bit-field wider than `int` in the field's own
    /// width (gcc.c-torture bitfld-3, bitfld-5, pr34971, pr32244-1); Clang
    /// promotes it to the declared type.
    #[test]
    fn wide_bit_fields_compute_in_their_width_as_each_compiler_does() {
        let source = b"#include <stdio.h>\n\
            struct s { unsigned long long u40:40; long long s40:40; \
            unsigned long long u20:20; } x = { 0xFFFFFFFFFFull, -1, 0xFFFFF };\n\
            int main(void) {\n\
            printf(\"%llx %llx %llx %lld %x %llx\\n\", (unsigned long long)(x.u40 + 1), \
            (unsigned long long)(x.u40 + 1ull), (unsigned long long)(x.u40 << 8), \
            (long long)(x.s40 + 1), (unsigned)(x.u20 + 1), (unsigned long long)(~x.u40));\n\
            return 0;\n\
            }\n";
        prints_on_every_back_end(
            "--compiler-identity=gcc",
            source,
            &["-w"],
            "0 10000000000 ffffffff00 0 100000 0\n",
        );
        prints_on_every_back_end(
            "--compiler-identity=clang",
            source,
            &["-w"],
            "10000000000 10000000000 ffffffffff00 0 100000 ffffff0000000000\n",
        );
    }

    /// GCC also keeps a bit-field's own type in the value a postfix
    /// operator or a statement expression yields, narrow fields included
    /// (promoted to `int`); Clang and TCC keep the declared type there and
    /// in arithmetic. Only the GCC identity follows GCC (the TCC and MSVC
    /// identities use GCC's rule set elsewhere).
    #[test]
    fn bit_field_values_keep_their_type_through_postfix_and_statement_expressions() {
        let source = b"#include <stdio.h>\n\
            struct s { unsigned x3:3; unsigned long long u40:40; } \
            x = {1, 0xFFFFFFFFFFull}, y = {1, 0xFFFFFFFFFFull};\n\
            int main(void) {\n\
            int a = (x.x3++) - 5 < 0;\n\
            int b = ({ y.x3; }) - 5 < 0;\n\
            unsigned long long c = (x.u40++) + 1;\n\
            unsigned long long d = ({ y.u40; }) + 1;\n\
            unsigned long long e = y.u40 + 1;\n\
            printf(\"%d %d %llx %llx %llx\\n\", a, b, c, d, e);\n\
            return 0;\n\
            }\n";
        prints_on_every_back_end("--compiler-identity=gcc", source, &["-w"], "1 1 0 0 0\n");
        prints_on_every_back_end(
            "--compiler-identity=clang",
            source,
            &["-w"],
            "0 0 10000000000 10000000000 10000000000\n",
        );
        // TCC itself prints `0 1 …`: it promotes a narrow field read
        // through a statement expression, which bcc does not follow.
        let tcc = b"#include <stdio.h>\n\
            struct s { unsigned long long u40:40; } x = {0xFFFFFFFFFFull}, y = {0xFFFFFFFFFFull};\n\
            int main(void) {\n\
            printf(\"%llx %llx %llx %llx\\n\", (unsigned long long)((x.u40++) + 1), \
            (unsigned long long)(({ y.u40; }) + 1), (unsigned long long)(y.u40 << 8), \
            (unsigned long long)~y.u40);\n\
            return 0;\n\
            }\n";
        prints_on_every_back_end(
            "--compiler-identity=tcc",
            tcc,
            &["-w"],
            "10000000000 10000000000 ffffffffff00 ffffff0000000000\n",
        );
    }

    #[test]
    fn long_double_union_zero_initializer_clears_every_byte() {
        let source = b"struct s { char s[sizeof(long double)]; };\n\
            union u { long double d; struct s s; };\n\
            struct t { long double d; int k; };\n\
            __attribute__((noinline)) static int zero(const void *p, unsigned n) {\n\
            const unsigned char *b = p;\n\
            for (unsigned i = 0; i < n; i++) if (b[i]) return 0;\n\
            return 1;\n\
            }\n\
            int main(void) {\n\
            union u x = {0};\n\
            if (!zero(&x, sizeof x)) return 1;\n\
            x.s = (struct s){\"xxxxxxxxxxxxxxxx\"};\n\
            union u y = x;\n\
            for (unsigned char *p = (unsigned char *)&y + sizeof y; p-- > (unsigned char *)&y;)\n\
            if (*p != 'x') return 2;\n\
            struct t z = {0.0L, 0};\n\
            if (!zero(&z, sizeof z)) return 3;\n\
            long double w[3] = {0};\n\
            if (!zero(w, sizeof w)) return 4;\n\
            return 0;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &[], "");
        }
    }

    /// A constant initializer that stores a non-zero `long double` is copied
    /// from a constant image, so a later copy of the union keeps the bytes
    /// another member wrote over it. Reading the `long double` member of the
    /// same union first breaks Clang's copy too, so other objects check the
    /// values.
    #[test]
    fn long_double_union_constant_initializer_keeps_later_bytes() {
        let source = b"union u { long double d; char s[sizeof(long double)]; };\n\
            union c { _Complex long double d; char s[sizeof(_Complex long double)]; };\n\
            struct t { int k; long double d; };\n\
            struct w { int k; union u u[2]; };\n\
            int main(void) {\n\
            union u v = {1.0L}, x = {1.0L};\n\
            if (v.d != 1.0L) return 1;\n\
            for (unsigned i = 0; i < sizeof x.s; i++) x.s[i] = 'x';\n\
            union u y = x;\n\
            for (unsigned i = 0; i < sizeof y.s; i++) if (y.s[i] != 'x') return 2;\n\
            union u o = {-0.0L}, n = {-0.0L};\n\
            if (o.d != 0.0L || !__builtin_signbit(o.d)) return 3;\n\
            for (unsigned i = 0; i < sizeof n.s; i++) n.s[i] = 'x';\n\
            union u m = n;\n\
            for (unsigned i = 0; i < sizeof m.s; i++) if (m.s[i] != 'x') return 4;\n\
            union c a = {1.0L}, z = {1.0L};\n\
            if (__real__ a.d != 1.0L || __imag__ a.d != 0.0L) return 5;\n\
            for (unsigned i = 0; i < sizeof z.s; i++) z.s[i] = 'x';\n\
            union c w = z;\n\
            for (unsigned i = 0; i < sizeof w.s; i++) if (w.s[i] != 'x') return 6;\n\
            struct t r = {7, 2.5L};\n\
            if (r.k != 7 || r.d != 2.5L) return 7;\n\
            struct w e = {1, {{2.0L}, {.d = 3.0L}}}, b = {1, {{2.0L}, {.d = 3.0L}}};\n\
            if (e.k != 1 || e.u[0].d != 2.0L || e.u[1].d != 3.0L) return 8;\n\
            for (unsigned i = 0; i < sizeof b.u[1].s; i++) b.u[1].s[i] = 'x';\n\
            struct w g = b;\n\
            for (unsigned i = 0; i < sizeof g.u[1].s; i++) if (g.u[1].s[i] != 'x') return 9;\n\
            return 0;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &[], "");
        }
    }

    /// As in Clang, only an object of at most 32 bytes, or one needing more
    /// than six stores besides its zeroes, is copied from a constant image;
    /// a large, mostly zero one is filled with zeroes and stores its `long
    /// double` as integers, with no image of its size.
    #[test]
    fn long_double_initializers_copy_an_image_only_when_small() {
        let large = check(
            "--emit=ir",
            b"long double use(long double *);\n\
              long double f(void) { long double a[1 << 22] = {1.0L}; return use(a); }\n",
            &[],
        );
        let ir = text(&large.stdout);
        assert!(large.status.success(), "{}", text(&large.stderr));
        assert!(!ir.contains("global "), "{ir}");
        assert!(ir.contains("fill "), "{ir}");
        assert!(ir.contains("store.i16 "), "{ir}");
        assert!(!ir.contains("store.f80 "), "{ir}");
        assert!(ir.len() < 4096, "{} bytes of IR", ir.len());
        let small = check(
            "--emit=ir",
            b"union u { long double d; char s[16]; };\n\
              void use(union u *);\n\
              void f(void) { union u x = {1.0L}; use(&x); }\n",
            &[],
        );
        let ir = text(&small.stdout);
        assert!(small.status.success(), "{}", text(&small.stderr));
        assert!(
            ir.contains("global @.initializer internal constant size 16"),
            "{ir}"
        );
    }

    /// GCC gives a function type the alignment 1, Clang 4; an `aligned`
    /// attribute replaces it in both.
    #[test]
    fn function_alignof_reads_the_aligned_attribute() {
        let source = b"#include <stdio.h>\n\
            void f(void) __attribute__((aligned(256)));\n\
            void f(void) {}\n\
            void h(void) __attribute__((aligned(2)));\n\
            void g(void);\n\
            int main(void) {\n\
            printf(\"%zu %zu %zu %zu\\n\", __alignof__(f), __alignof__(h), __alignof__(g),\n\
            __alignof__(void(void)));\n\
            return (unsigned long)&f % 256 != 0;\n\
            }\n\
            void h(void) {}\n";
        prints_on_every_back_end(IDENTITIES[0], source, &[], "256 2 4 4\n");
        prints_on_every_back_end(IDENTITIES[1], source, &[], "256 2 1 1\n");
    }

    #[test]
    fn va_arg_evaluates_its_type_names_bounds() {
        let source = b"#include <stdarg.h>\n\
            int a[10];\n\
            int i = 9;\n\
            static int f(int n, ...) {\n\
            va_list ap;\n\
            va_start(ap, n);\n\
            void *p = va_arg(ap, __typeof__(int (*)[++i]));\n\
            va_end(ap);\n\
            return p == a && i == n;\n\
            }\n\
            int main(void) { return !f(10, &a); }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &["-std=gnu99"], "");
        }
    }

    /// GCC keeps an `alloca` block, and the VLA scope it was made in, until
    /// the function returns; Clang releases both with the scope.
    #[test]
    fn alloca_outlives_its_vla_scope_under_gcc() {
        let source = b"__attribute__((noinline)) static int kept(int n) {\n\
            char *p, *q;\n\
            if (1) {\n\
            char vla[n];\n\
            vla[0] = 0;\n\
            p = __builtin_alloca(8);\n\
            p[0] = 1;\n\
            }\n\
            q = __builtin_alloca(64);\n\
            __builtin_memset(q, 0, 64);\n\
            return p[0];\n\
            }\n\
            int main(void) { return !kept(48); }\n";
        prints_on_every_back_end("--compiler-identity=gcc", source, &["-std=gnu99"], "");
    }

    /// C90, and C95 with it, has no blocks for selection and iteration
    /// statements: a tag or enumeration constant, which may hide a typedef
    /// name, declared in a controlling expression belongs to the enclosing
    /// block, as in GCC and Clang, under every spelling of those modes, and
    /// so does a `for` declaration. A compound substatement is still a
    /// block of its own.
    #[test]
    fn c90_selection_and_iteration_statements_form_no_blocks() {
        let source = b"struct foo { char a; };\n\
            typedef int T;\n\
            int sfoo(void) {\n\
            if (sizeof (struct foo { int a; double b; }))\n\
            (void) 0;\n\
            return sizeof (struct foo);\n\
            }\n\
            int counted(void) {\n\
            int n = 0;\n\
            while (sizeof (enum { E = 3 }) && n < E)\n\
            n++;\n\
            return E + n;\n\
            }\n\
            int shadowed(void) {\n\
            if (sizeof (enum { T = 2 }))\n\
            ;\n\
            return T;\n\
            }\n\
            int compound(void) {\n\
            if (1) {\n\
            struct foo { int w[4]; };\n\
            }\n\
            return sizeof (struct foo);\n\
            }\n\
            int main(void) {\n\
            return sfoo() != 16 || counted() != 6 || shadowed() != 2 || compound() != 1;\n\
            }\n";
        for identity in IDENTITIES {
            for standard in [
                "-std=c89",
                "-std=c90",
                "-std=iso9899:1990",
                "-std=iso9899:199409",
                "-std=gnu89",
                "-std=gnu90",
            ] {
                prints_on_every_back_end(identity, source, &[standard, "-pedantic-errors"], "");
            }
        }
        let c99 = b"struct foo { char a; };\n\
            int main(void) {\n\
            if (sizeof (struct foo { int a; double b; }))\n\
            (void) 0;\n\
            for (int i = 0; i < (int)sizeof (struct foo { int w[4]; }); i++)\n\
            ;\n\
            return sizeof (struct foo) != 1;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, c99, &["-std=c99"], "");
        }
        // A `for` declaration, a C99 feature Clang accepts under gnu89 (GCC
        // rejects it), belongs to the enclosing block too.
        let declaration = b"int main(void) {\n\
            for (int i = 0; i < 3; i++)\n\
            ;\n\
            return i - 3;\n\
            }\n";
        prints_on_every_back_end(IDENTITIES[0], declaration, &["-std=gnu89", "-w"], "");
    }

    /// GCC folds a floating constant converted out of an integer type's
    /// range to the bound it saturates to (0 for a NaN) in code, as in a
    /// static initializer; the conversion is undefined, and Clang converts
    /// at run time.
    #[test]
    fn out_of_range_float_constants_fold_to_gccs_bound() {
        let source = b"__attribute__((noinline)) int f1(void) { return (int)2147483648.0f; }\n\
            __attribute__((noinline)) int f2(void) { return (int)(float)2147483647; }\n\
            __attribute__((noinline)) unsigned f3(void) { return (unsigned)-1.0; }\n\
            __attribute__((noinline)) int f4(void) { return (int)__builtin_nan(\"\"); }\n\
            __attribute__((noinline)) int f5(void) { return (int)-1e10 == -2147483647 - 1; }\n\
            int main(void) {\n\
            return f1() != 2147483647 || f2() != 2147483647 || f3() != 0 || f4() != 0 || !f5();\n\
            }\n";
        prints_on_every_back_end("--compiler-identity=gcc", source, &["-w"], "");
        // The implicit conversions of such constants fold too: assignment,
        // initialization, argument, return, and a bit-field store, which
        // GCC saturates to the field's width.
        let implicit = b"#include <stdio.h>\n\
            struct B { int b : 5; unsigned u : 5; } bs;\n\
            __attribute__((noinline)) int id(int x) { return x; }\n\
            __attribute__((noinline)) int ret(void) { return 3e9; }\n\
            __attribute__((noinline)) unsigned char retc(void) { return 300.0; }\n\
            int main(void) {\n\
            int x; x = 3e9; printf(\"%d\", x);\n\
            int y = -3e9; printf(\" %d\", y);\n\
            printf(\" %d %d %d\", id(3e9), ret(), retc());\n\
            unsigned u; u = -1.0; printf(\" %u\", u);\n\
            struct B l = { 1e10, 1e10 }; printf(\" %d %u\", l.b, l.u);\n\
            bs.b = 1e10; bs.u = -1e10; printf(\" %d %u\", bs.b, bs.u);\n\
            printf(\" %d\\n\", bs.b = -1e10);\n\
            return 0;\n\
            }\n";
        prints_on_every_back_end(
            "--compiler-identity=gcc",
            implicit,
            &["-w"],
            "2147483647 -2147483648 2147483647 2147483647 255 0 15 31 15 0 -16\n",
        );
        // Only a store whose operand is the floating constant saturates to
        // the field: an integer converted from one earlier, or by a cast,
        // keeps its low bits, and a constant in the declared type's range
        // still saturates to the field's.
        let fields = b"#include <stdio.h>\n\
            struct B { int s : 5; unsigned u : 5; };\n\
            int main(void) {\n\
            struct B a = { 100.0, 100.0 };\n\
            struct B b; b.s = 100.0; b.u = 100.0;\n\
            struct B c; c.s = (int)1e10; c.u = (unsigned)1e10;\n\
            struct B d; d.s = (int)100.0; d.u = (unsigned)100.0;\n\
            struct B e; int x = 1e10; unsigned y = 1e10; e.s = x; e.u = y;\n\
            struct B f; f.s = 7.9; f.u = -0.5;\n\
            printf(\"%d %u / %d %u / %d %u / %d %u / %d %u / %d %u\\n\", a.s, a.u, b.s, b.u, c.s,\n\
            c.u, d.s, d.u, e.s, e.u, f.s, f.u);\n\
            return 0;\n\
            }\n";
        prints_on_every_back_end(
            "--compiler-identity=gcc",
            fields,
            &["-w"],
            "15 31 / 15 31 / -1 31 / 4 4 / -1 31 / 7 0\n",
        );
    }

    /// GCC folds the conversion of a floating `?:` to an integer into its
    /// arms: each constant arm saturates on its own, to a bit-field's width
    /// when the `?:` is stored into one, also through nested `?:`,
    /// parentheses, casts to floating types and arms converted to the
    /// `?:`'s type, while a run-time arm converts as it would alone and a
    /// cast to an integer type ends the saturation. Clang converts the
    /// merged value at run time.
    #[test]
    fn conditional_floating_constants_saturate_arm_by_arm() {
        let source = b"#include <stdio.h>\n\
            struct B { int s : 5; unsigned u : 5; };\n\
            volatile double e = 7.0;\n\
            __attribute__((noinline)) void f(int c, int k) {\n\
            struct B b;\n\
            b.s = c ? 100.0 : 200.0; b.u = c ? 100.0 : 200.0; printf(\"a %d %u\\n\", b.s, b.u);\n\
            b.s = c ? 100.0 : 100.0; b.u = c ? -1e10 : 1e10; printf(\"b %d %u\\n\", b.s, b.u);\n\
            b.s = c ? (k ? 100.0 : 3.0) : -100.0; b.u = c ? (k ? 100.0 : 3.0) : 2.0;\n\
            printf(\"c %d %u\\n\", b.s, b.u);\n\
            b.s = c ? 100.0 : e; b.u = c ? 100.0 : e; printf(\"d %d %u\\n\", b.s, b.u);\n\
            b.s = (double)(c ? 100.0 : 200.0); b.u = (float)(c ? 100.0 : 200.0);\n\
            printf(\"e %d %u\\n\", b.s, b.u);\n\
            b.s = (int)(c ? 100.0 : 200.0); b.u = (unsigned)(c ? 100.0 : 200.0);\n\
            printf(\"f %d %u\\n\", b.s, b.u);\n\
            b.s = c ? 100 : 200.0; printf(\"g %d\\n\", b.s);\n\
            b.s = c ? 100.0f : 200.0; printf(\"i %d\\n\", b.s);\n\
            int x = c ? 1e10 : 2e10; b.s = x; printf(\"j %d %d\\n\", x, b.s);\n\
            }\n\
            int main(void) { f(0, 0); f(1, 0); f(1, 1); return 0; }\n";
        let expected = [
            "a 15 31\nb 15 31\nc -16 2\nd 7 7\ne 15 31\nf 8 8\ng 15\ni 15\nj 2147483647 -1\n",
            "a 15 31\nb 15 0\nc 3 3\nd 15 31\ne 15 31\nf 4 4\ng 15\ni 15\nj 2147483647 -1\n",
            "a 15 31\nb 15 0\nc 15 31\nd 15 31\ne 15 31\nf 4 4\ng 15\ni 15\nj 2147483647 -1\n",
        ]
        .concat();
        prints_on_every_back_end("--compiler-identity=gcc", source, &["-w"], &expected);
        // Initializers, arguments and returns, of `int` and wider types.
        let contexts = b"#include <stdio.h>\n\
            struct B { int s : 5; unsigned u : 5; };\n\
            __attribute__((noinline)) int id(int x) { return x; }\n\
            __attribute__((noinline)) int ret(int c) { return c ? 1e10 : -1e10; }\n\
            __attribute__((noinline)) unsigned char retc(int c) { return c ? 300.0 : -5.0; }\n\
            __attribute__((noinline)) void f(int c) {\n\
            struct B a = { c ? 100.0 : 200.0, (c ? 100.0 : 200.0) };\n\
            struct B l[1] = { { c ? -100.0 : 1.0, c ? 3.0 : 40.0 } };\n\
            printf(\"%d %u %d %u %d %d %d\", a.s, a.u, l[0].s, l[0].u, id(c ? 1e10 : 2.0), ret(c),\n\
            retc(c));\n\
            unsigned u = c ? -1.0 : 5e9; long long w = c ? 1e30 : -1e30;\n\
            printf(\" %u %lld\\n\", u, w);\n\
            }\n\
            int main(void) { f(0); f(1); return 0; }\n";
        prints_on_every_back_end(
            "--compiler-identity=gcc",
            contexts,
            &["-w"],
            "15 31 1 31 2 -2147483648 0 4294967295 -9223372036854775808\n15 31 -16 3 2147483647 \
             2147483647 255 0 9223372036854775807\n",
        );
        let stored = b"#include <stdio.h>\n\
            struct B { int s : 5; unsigned u : 5; };\n\
            __attribute__((noinline)) void f(int c) {\n\
            struct B b;\n\
            b.s = c ? 100.0 : 200.0;\n\
            b.u = c ? 100.0 : 200.0;\n\
            printf(\"%d %u\\n\", b.s, b.u);\n\
            }\n\
            int main(void) { f(0); f(1); return 0; }\n";
        prints_on_every_back_end("--compiler-identity=gcc", stored, &["-w"], "15 31\n15 31\n");
        prints_on_every_back_end("--compiler-identity=clang", stored, &["-w"], "8 8\n4 4\n");
    }

    /// GCC folds a floating constant of any format, through casts to any
    /// floating type and as an arm of a `?:`, exactly before its conversion
    /// to an integer, so an infinity saturates to the field's or type's
    /// bound and a NaN to 0, and a `long double` or `__float128` arm or one
    /// rounded to `float` saturates as a `double` one does.
    #[test]
    fn wide_and_nonfinite_floating_constants_saturate() {
        let source = b"#include <stdio.h>\n\
            struct S { int s : 5; unsigned u : 5; };\n\
            __attribute__((noinline)) void f(int c) {\n\
              struct S b; int i; unsigned u; long long l; unsigned char uc;\n\
              b.s = c ? __builtin_inff() : 0.0; b.u = c ? __builtin_inff() : 0.0; printf(\"a %d %u\\n\", b.s, b.u);\n\
              b.s = c ? -__builtin_inf() : 0.0; b.u = c ? -__builtin_inf() : 0.0; printf(\"b %d %u\\n\", b.s, b.u);\n\
              b.s = c ? __builtin_nan(\"\") : 1.0; b.u = c ? __builtin_nanf(\"\") : 1.0; printf(\"c %d %u\\n\", b.s, b.u);\n\
              b.s = c ? -__builtin_nan(\"\") : 1.0; b.u = c ? -__builtin_nan(\"\") : 1.0; printf(\"d %d %u\\n\", b.s, b.u);\n\
              b.s = __builtin_inf(); b.u = -__builtin_inf(); printf(\"e %d %u\\n\", b.s, b.u);\n\
              b.s = __builtin_nan(\"\"); b.u = __builtin_nanl(\"\"); printf(\"f %d %u\\n\", b.s, b.u);\n\
              b.s = (float)(c ? 1e300 : 0.0); b.u = (float)(c ? -1e300 : 0.0); printf(\"g %d %u\\n\", b.s, b.u);\n\
              i = c ? __builtin_inf() : 0.0; u = c ? -__builtin_inf() : 0.0; l = c ? __builtin_nan(\"\") : 0.0; uc = c ? __builtin_infl() : 0.0;\n\
              printf(\"h %d %u %lld %u\\n\", i, u, l, uc);\n\
              i = __builtin_inf(); u = __builtin_inf(); l = -__builtin_inf(); uc = __builtin_nan(\"\");\n\
              printf(\"i %d %u %lld %u\\n\", i, u, l, uc);\n\
              b.s = (double)(c ? 100.0L : 200.0L); b.u = (float)(c ? 100.0L : 200.0L); printf(\"j %d %u\\n\", b.s, b.u);\n\
              b.s = (double)(c ? 100.0Q : 200.0Q); b.u = (long double)(c ? 100.0f : (c ? 1e10 : 2.0L)); printf(\"k %d %u\\n\", b.s, b.u);\n\
              b.s = (float)(c ? 1e39L : 2.0L); b.u = (double)(c ? 1e5000L : 2.0L); printf(\"l %d %u\\n\", b.s, b.u);\n\
            }\n\
            int main(void) { f(0); f(1); return 0; }\n";
        let expected = [
            "a 0 0\n",
            "b 0 0\n",
            "c 1 1\n",
            "d 1 1\n",
            "e 15 0\n",
            "f 0 0\n",
            "g 0 0\n",
            "h 0 0 0 0\n",
            "i 2147483647 4294967295 -9223372036854775808 0\n",
            "j 15 31\n",
            "k 15 2\n",
            "l 2 2\n",
            "a 15 31\n",
            "b -16 0\n",
            "c 0 0\n",
            "d 0 0\n",
            "e 15 0\n",
            "f 0 0\n",
            "g 15 0\n",
            "h 2147483647 0 0 255\n",
            "i 2147483647 4294967295 -9223372036854775808 0\n",
            "j 15 31\n",
            "k 15 31\n",
            "l 15 31\n",
        ]
        .concat();
        prints_on_every_back_end("--compiler-identity=gcc", source, &["-w"], &expected);
    }

    /// Under `-fsignaling-nans` a signaling NaN constant is converted to
    /// another floating type at run time, raising "invalid", as GCC does at
    /// `-O0`, whether it is an arm of a `?:`, nested in one, cast (the last
    /// one unconditionally) or an initializer: the fold that saturates
    /// floating constants for GCC leaves it alone. Built only: the
    /// interpreter has no floating-point environment.
    #[test]
    fn signaling_nan_conversions_keep_their_exception() {
        let source = b"#include <stdio.h>\n\
            #include <fenv.h>\n\
            struct S { int x : 5; };\n\
            __attribute__((noinline)) void f(int c) {\n\
              feclearexcept(FE_ALL_EXCEPT); volatile double a = c ? __builtin_nansf(\"\") : 1.0; int ea = !!fetestexcept(FE_INVALID);\n\
              feclearexcept(FE_ALL_EXCEPT); volatile float b = (float)(c ? __builtin_nans(\"\") : 1.0); int eb = !!fetestexcept(FE_INVALID);\n\
              feclearexcept(FE_ALL_EXCEPT); volatile long double d = c ? (c ? __builtin_nans(\"\") : 2.0) : 1.0L; int ed = !!fetestexcept(FE_INVALID);\n\
              feclearexcept(FE_ALL_EXCEPT); volatile double e[1] = { c ? __builtin_nansf(\"\") : 1.0 }; int ee = !!fetestexcept(FE_INVALID);\n\
              feclearexcept(FE_ALL_EXCEPT); volatile double g = (double)__builtin_nansf(\"\"); int eg = !!fetestexcept(FE_INVALID);\n\
              printf(\"%d %d %d %d %d\\n\", ea, eb, ed, ee, eg);\n\
            }\n\
            int main(void) { f(0); f(1); return 0; }\n";
        builds_on_every_back_end(
            "--compiler-identity=gcc",
            source,
            &["-w", "-fsignaling-nans", "-lm"],
            "0 0 0 0 1\n1 1 1 1 1\n",
        );
    }

    /// A trailing array member reached through a pointer may extend past
    /// its bound, as a flexible array member does, so GCC and Clang answer
    /// `__builtin_object_size` mode 1 for it from the complete object:
    /// unknown through a parameter, the remaining size once the object is
    /// known (a local, an allocation), so that mode 1 never exceeds mode 0
    /// and a fortified copy into it does not trap. Mode 3 keeps its declared
    /// size under Clang's identity, as in Clang, and is 0 under GCC's, as
    /// in GCC 13 and 14; an array that is no trailing one and the array of
    /// a declared object keep theirs. Clang also takes a trailing structure
    /// member's trailing array, and the last element of each dimension of a
    /// trailing array of structures, as unbounded; GCC at `-O2` bounds both
    /// by their declared size (and at `-O0` answers every query through a
    /// pointer unknown).
    #[test]
    fn trailing_arrays_through_pointers_have_no_subobject_bound() {
        let source = b"#include <stdio.h>\n\
            #include <stdlib.h>\n\
            struct a { int x; int c[4]; };\n\
            struct b { int c[4]; int x; };\n\
            struct n { int y; struct a in; };\n\
            union u { int c[2]; char d; };\n\
            struct f { int n; char c[4]; };\n\
            struct e { int n; struct f a[2]; };\n\
            struct m { int n; struct f a[2][2]; };\n\
            __attribute__((noinline)) void f(struct a *p, struct b *q, struct n *r, union u *v,\n\
            struct e *w, struct m *x) {\n\
            struct a s;\n\
            printf(\"%zd %zd %zd %zd %zd %zd %zd %zd\\n\", __builtin_object_size(p->c, 1),\n\
            __builtin_object_size(p->c, 3), __builtin_object_size((*p).c, 1),\n\
            __builtin_object_size(q->c, 1), __builtin_object_size(r->in.c, 1),\n\
            __builtin_object_size(v->c, 1), __builtin_object_size(s.c, 1),\n\
            __builtin_object_size(&p->c[1], 1));\n\
            printf(\"%zd %zd %zd\\n\", __builtin_object_size(p[0].c, 1),\n\
            __builtin_object_size(w->a[1].c, 1), __builtin_object_size(w->a[0].c, 1));\n\
            printf(\"%zd %zd %zd\\n\", __builtin_object_size(x->a[1][1].c, 1),\n\
            __builtin_object_size(x->a[1][0].c, 1), __builtin_object_size(x->a[0][1].c, 1));\n\
            }\n\
            __attribute__((noinline)) void fill(struct f *p, const char *s, size_t n) {\n\
            __builtin___memcpy_chk(p[0].c, s, n, __builtin_object_size(p[0].c, 1));\n\
            }\n\
            int main(void) {\n\
            static char buf[64];\n\
            f((void *)buf, (void *)buf, (void *)buf, (void *)buf, (void *)buf, (void *)buf);\n\
            struct f local, *lp = &local;\n\
            struct f *hp = malloc(sizeof (struct f) + 10);\n\
            printf(\"%zd %zd %zd %zd\\n\", __builtin_object_size(lp->c, 1),\n\
            __builtin_object_size(lp->c, 0), __builtin_object_size(hp->c, 1),\n\
            __builtin_object_size(hp->c + 2, 1));\n\
            struct f *big = malloc(sizeof *big + 16);\n\
            fill(big, \"0123456789\", 10);\n\
            printf(\"%.10s\\n\", big->c);\n\
            return 0;\n\
            }\n";
        prints_on_every_back_end(
            IDENTITIES[0],
            source,
            &[],
            "-1 16 -1 16 -1 -1 16 -1\n-1 -1 4\n-1 4 4\n4 4 14 12\n0123456789\n",
        );
        // GCC 13's and 14's answers at -O2: mode 3 of a trailing array
        // through a pointer is 0, and `(*p).c` and `p[0].c` are flexible as
        // `p->c` is. Without optimization GCC answers nothing reached
        // through a pointer; bcc answers those as when optimized, except
        // that pointer arithmetic on an address (`hp->c + 2`) leaves mode 1
        // unknown, as in GCC.
        prints_by_optimization(
            IDENTITIES[1],
            source,
            "-1 0 -1 16 16 -1 16 -1\n-1 4 4\n4 4 4\n4 4 14 -1\n0123456789\n",
            "-1 0 -1 16 16 -1 16 -1\n-1 4 4\n4 4 4\n4 4 14 12\n0123456789\n",
        );
    }

    /// [`prints_on_every_back_end`] for a program whose output differs
    /// with optimization: `unoptimized` without bcc's optimizer
    /// (`--opt=none`, `-O0`, the native back end's default) and
    /// `optimized` with it (`--opt=bcc`, `-O2`).
    fn prints_by_optimization(identity: &str, source: &[u8], unoptimized: &str, optimized: &str) {
        if !cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            target_env = "gnu"
        )) {
            eprintln!("skipping: the programs run on an x86-64 GNU/Linux host only");
            return;
        }
        let input = temporary("program.c");
        std::fs::write(&input, source).unwrap();
        let path = input.to_str().unwrap();
        for (mode, expected) in [
            (&["--interpret", "--opt=none"][..], unoptimized),
            (&["--interpret", "--opt=bcc"], optimized),
        ] {
            let output = bcc(&[&[identity, path][..], mode].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{identity} {mode:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout), expected, "{identity} {mode:?}");
        }
        for (mode, expected) in [
            (&["-O0"][..], unoptimized),
            (&["-O2"], optimized),
            (&["--backend=native"], unoptimized),
        ] {
            let executable = temporary("program.exe");
            let built = bcc(&[
                &[identity, path, "-o", executable.to_str().unwrap()][..],
                mode,
            ]
            .concat());
            assert!(
                built.status.success(),
                "{identity} {mode:?}: {}",
                text(&built.stderr)
            );
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{identity} {mode:?}");
            assert_eq!(text(&run.stdout), expected, "{identity} {mode:?}");
            std::fs::remove_file(executable).unwrap();
        }
        std::fs::remove_file(input).unwrap();
    }

    /// Conversions between floating types and a `_BitInt` wider than 128
    /// bits follow Annex F as GCC's libgcc does: the rounding mode decides
    /// the direction for a negative value too, a value out of range or a
    /// NaN raises "invalid" and gives the nearest bound (the maximum for a
    /// NaN), and a discarded fraction raises "inexact". The operands are
    /// volatile, as no `FENV_ACCESS` keeps LLVM from reusing a conversion
    /// across `fesetround`. Built only: the interpreter has no
    /// floating-point environment.
    #[test]
    fn wide_bit_int_floating_conversions_follow_the_floating_environment() {
        let source = b"#include <fenv.h>\n\
            #include <stdio.h>\n\
            __attribute__((noinline)) _BitInt(135) from_d(double d) { return d; }\n\
            __attribute__((noinline)) unsigned _BitInt(135) from_du(double d) { return d; }\n\
            __attribute__((noinline)) _BitInt(135) from_l(long double d) { return d; }\n\
            __attribute__((noinline)) float to_f(_BitInt(192) b) { return b; }\n\
            __attribute__((noinline)) double to_d(_BitInt(192) b) { return b; }\n\
            static volatile _BitInt(192) negative = -10141203895131470501001744613377wb,\n\
            positive = 10141203895131470501001744613377wb,\n\
            wide = -(((_BitInt(192))0x20000000000001 << 80) | 1);\n\
            static int flags(void) {\n\
            int raised = (fetestexcept(FE_INVALID) ? 1 : 0) | (fetestexcept(FE_INEXACT) ? 2 : 0);\n\
            feclearexcept(FE_ALL_EXCEPT);\n\
            return raised;\n\
            }\n\
            int main(void) {\n\
            const _BitInt(135) max = 21778071482940061661655974875633165533183wb;\n\
            feclearexcept(FE_ALL_EXCEPT);\n\
            printf(\"%d\", from_d(__builtin_inf()) == max); printf(\" %d\", flags());\n\
            printf(\" %d\", from_d(-__builtin_inf()) == -max - 1); printf(\" %d\", flags());\n\
            printf(\" %d\", from_d(__builtin_nan(\"\")) == max); printf(\" %d\", flags());\n\
            printf(\" %d\", from_d(0x1p140) == max); printf(\" %d\", flags());\n\
            printf(\" %d\", from_d(-0x1p134) == -max - 1); printf(\" %d\", flags());\n\
            printf(\" %d\", from_l(-0x1p134L) == -max - 1); printf(\" %d\", flags());\n\
            printf(\" %d\", from_du(-1.0) == 0); printf(\" %d\", flags());\n\
            printf(\" %d\", from_du(-0.5) == 0); printf(\" %d\", flags());\n\
            printf(\" %d\", from_d(-2.5) == -2); printf(\" %d\", flags());\n\
            printf(\" %d\", from_d(0x1p100) == (_BitInt(135))1 << 100); printf(\" %d\\n\", flags());\n\
            static const int modes[] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};\n\
            for (int i = 0; i < 4; i++) {\n\
            fesetround(modes[i]);\n\
            float n = to_f(negative);\n\
            double m = to_d(wide);\n\
            float p = to_f(positive);\n\
            fesetround(FE_TONEAREST);\n\
            printf(\"%a %a %a\\n\", n, m, p);\n\
            }\n\
            return 0;\n\
            }\n";
        let expected = [
            "1 1 1 1 1 1 1 1 1 0 1 0 1 1 1 2 1 2 1 0\n",
            "-0x1.fffffep+102 -0x1.0000000000001p+133 0x1.fffffep+102\n",
            "-0x1.fffffep+102 -0x1.0000000000001p+133 0x1.fffffcp+102\n",
            "-0x1.fffffcp+102 -0x1p+133 0x1.fffffep+102\n",
            "-0x1.fffffcp+102 -0x1p+133 0x1.fffffcp+102\n",
        ]
        .concat();
        for identity in IDENTITIES {
            builds_on_every_back_end(identity, source, &["-std=c23", "-lm"], &expected);
        }
    }

    #[test]
    fn omitted_conditionals_keep_complex_values() {
        let source = b"#include <stdio.h>\n\
            static int calls;\n\
            static _Complex int once(_Complex int z) { ++calls; return z; }\n\
            static _Complex double pick(_Complex double a, _Complex double b) { return a ?: b; }\n\
            int main(void) {\n\
            _Complex int i = once(1 + 2i) ?: 7;\n\
            _Complex int j = once(0) ?: 3 + 4i;\n\
            _Complex float f = (_Complex float)0 ?: 5.0f;\n\
            _Complex long double l = (_Complex long double)1.5i ?: 2;\n\
            _Complex double d = pick(0, 6.5i);\n\
            if (__imag__ pick(1i, 9) != 1) return 1;\n\
            printf(\"%d %d %d %d %d %g %g %Lg %Lg %g %g\\n\", calls, __real__ i, __imag__ i,\n\
            __real__ j, __imag__ j, __real__ f, __imag__ f, __real__ l, __imag__ l,\n\
            __real__ d, __imag__ d);\n\
            return 0;\n\
            }\n";
        for identity in IDENTITIES {
            prints_on_every_back_end(identity, source, &[], "2 1 2 3 4 5 0 0 1.5 0 6.5\n");
        }
    }

    /// `source` exits 0 and prints `expected` interpreted (unoptimized and
    /// with bcc's optimizer) and built by LLVM at `-O0` and `-O2` and by
    /// the native back end. Only on an x86-64 GNU/Linux host: bcc's default
    /// target is Linux on every host, and the programs need its C library.
    fn prints_on_every_back_end(identity: &str, source: &[u8], flags: &[&str], expected: &str) {
        if !cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            target_env = "gnu"
        )) {
            eprintln!("skipping: the programs run on an x86-64 GNU/Linux host only");
            return;
        }
        let input = temporary("program.c");
        std::fs::write(&input, source).unwrap();
        let path = input.to_str().unwrap();
        for mode in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[identity, path][..], flags, mode].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{identity} {mode:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout), expected, "{identity} {mode:?}");
        }
        for mode in [&["-O0"][..], &["-O2"], &["--backend=native"]] {
            let executable = temporary("program.exe");
            let built = bcc(&[
                &[identity, path, "-o", executable.to_str().unwrap()][..],
                flags,
                mode,
            ]
            .concat());
            assert!(
                built.status.success(),
                "{identity} {mode:?}: {}",
                text(&built.stderr)
            );
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{identity} {mode:?}");
            assert_eq!(text(&run.stdout), expected, "{identity} {mode:?}");
            std::fs::remove_file(executable).unwrap();
        }
        std::fs::remove_file(input).unwrap();
    }

    /// GCC declares the size-specific atomic routines, libatomic's entry
    /// points, with their operand types, so a 16-byte store passes all 128
    /// bits rather than an implicitly declared `int`. Built only: the
    /// interpreter has no libatomic. bcc calls libatomic for every size,
    /// where GCC inlines those up to 8 bytes; it needed `-latomic` for them
    /// before as well.
    #[test]
    fn sized_atomic_routines_have_gccs_prototypes() {
        let source = b"__int128 i;\n\
            unsigned long long l;\n\
            short s;\n\
            int main(void) {\n\
            __atomic_store_16(&i, -1, 0);\n\
            if (i != -1) return 1;\n\
            if (__atomic_load_16(&i, 5) != (unsigned __int128)-1) return 2;\n\
            __atomic_store_8(&l, 0x123456789abcdefULL, 5);\n\
            if (__atomic_fetch_add_8(&l, 1, 5) != 0x123456789abcdefULL || l != 0x123456789abcdf0ULL)\n\
            return 3;\n\
            short e = 0;\n\
            if (!__atomic_compare_exchange_2(&s, &e, 7, 0, 5, 5) || s != 7) return 4;\n\
            if (__atomic_compare_exchange_2(&s, &e, 9, 0, 5, 5) || e != 7) return 5;\n\
            if (__atomic_exchange_16(&i, 5, 5) != (unsigned __int128)-1 || i != 5) return 6;\n\
            return 0;\n\
            }\n";
        builds_on_every_back_end("--compiler-identity=gcc", source, &["-latomic"], "");
        // Their pointers are GCC's `volatile void *`, and `const volatile
        // void *` for a load, so qualified operands draw no warning.
        let qualified = b"const int ci = 3;\n\
            volatile int vi;\n\
            int main(void) {\n\
            __atomic_store_4(&vi, __atomic_load_4(&ci, 5), 5);\n\
            int e = 3;\n\
            return !__atomic_compare_exchange_4(&vi, &e, 9, 0, 5, 5);\n\
            }\n";
        let output = check(
            "--compiler-identity=gcc",
            qualified,
            &["-Wall", "-fsyntax-only"],
        );
        let stderr = text(&output.stderr);
        assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    }

    /// [`prints_on_every_back_end`] for the compiled back ends alone.
    fn builds_on_every_back_end(identity: &str, source: &[u8], flags: &[&str], expected: &str) {
        if !cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            target_env = "gnu"
        )) {
            eprintln!("skipping: the programs run on an x86-64 GNU/Linux host only");
            return;
        }
        let input = temporary("program.c");
        std::fs::write(&input, source).unwrap();
        let path = input.to_str().unwrap();
        for mode in [&["-O0"][..], &["-O2"], &["--backend=native"]] {
            let executable = temporary("program.exe");
            let built = bcc(&[
                &[identity, path, "-o", executable.to_str().unwrap()][..],
                flags,
                mode,
            ]
            .concat());
            assert!(
                built.status.success(),
                "{identity} {mode:?}: {}",
                text(&built.stderr)
            );
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{identity} {mode:?}");
            assert_eq!(text(&run.stdout), expected, "{identity} {mode:?}");
            std::fs::remove_file(executable).unwrap();
        }
        std::fs::remove_file(input).unwrap();
    }

    /// Semantic analysis of `source` alone, with its diagnostics.
    fn check(identity: &str, source: &[u8], flags: &[&str]) -> Output {
        let input = temporary("check.c");
        std::fs::write(&input, source).unwrap();
        let output = bcc(&[&[identity, input.to_str().unwrap()][..], flags].concat());
        std::fs::remove_file(input).unwrap();
        output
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

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-survey-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
