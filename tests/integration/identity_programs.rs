//! Programs whose results depend on the claimed compiler, run on every back
//! end under the GCC and Clang identities. Each fixture built by the host
//! GCC is the reference for the GCC identity, and built by the bundled
//! Clang for the Clang identity; a fixture tests `__clang__` for the forms
//! only one compiler accepts.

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

    const CLANG: &str = "target/llvm/bin/clang";

    /// An array initialized by a compound literal of its type: static
    /// objects under both identities, automatic ones under Clang, elements
    /// and members under GCC.
    #[test]
    fn array_compound_literals_match_the_claimed_compiler() {
        matches_the_claimed_compiler("array_compound_literals.c");
    }

    /// Records with atomic members and atomic complex values cross between
    /// halves built by bcc's back ends and by the claimed compiler, which
    /// pass them differently (Clang in memory, GCC in registers).
    #[test]
    fn atomic_member_records_link_with_the_claimed_compiler() {
        links_with_the_claimed_compiler("atomic_member_abi.c");
    }

    /// Records with a flexible array member cross between halves built by
    /// bcc's back ends and by the claimed compiler: Clang passes them in
    /// memory, GCC by their other members.
    #[test]
    fn flexible_member_records_link_with_the_claimed_compiler() {
        links_with_the_claimed_compiler("flexible_member_abi.c");
    }

    /// GNU vectors whose typedef lowers their alignment: a record holding
    /// one off its natural boundary is memory for both compilers, and a
    /// 32-byte result returns in two vector registers from Clang.
    #[test]
    fn reduced_alignment_vectors_link_with_the_claimed_compiler() {
        links_with_the_claimed_compiler("vector_alignment_abi.c");
    }

    /// `aligned` after a vector member's declarator raises the member's
    /// alignment and never lowers it; a typedef may lower it.
    #[test]
    fn aligned_vector_members_match_the_claimed_compiler() {
        matches_the_claimed_compiler("aligned_vector_members.c");
    }

    /// `__builtin_fprintf` and the `v*printf` builtins both compilers
    /// have, and GCC's `__builtin_fputs`, `__builtin_fputc`,
    /// `__builtin_putc`, `__builtin_fwrite`, `__builtin_imaxabs` and
    /// `_unlocked` forms.
    #[test]
    fn stream_builtins_match_the_claimed_compiler() {
        matches_the_claimed_compiler("stream_builtins.c");
    }

    /// A `__builtin_` library alias calls the internal function of its
    /// library spelling that the unit keeps, on every back end.
    #[test]
    fn builtin_aliases_call_retained_internal_functions() {
        matches_the_claimed_compiler("builtin_alias_statics.c");
    }

    /// A library builtin called before its header declares it and an
    /// inline-only body defines it is called with the signature its
    /// external function is declared with, on every back end.
    #[test]
    fn implicit_builtin_calls_reach_inline_only_definitions() {
        matches_the_claimed_compiler_in("implicit_builtin_definitions.c", "-std=gnu89", false);
    }

    /// Floating constants converted out of an integer type's range in
    /// static initializers store each compiler's saturated value.
    #[test]
    fn float_integer_initializers_match_the_claimed_compiler() {
        matches_the_claimed_compiler("float_integer_initializers.c");
    }

    /// GCC's `scalar_storage_order` attribute and pragma: every scalar
    /// kind, bit-fields, arrays, nested records and unions of a record in
    /// big-endian order, static and automatic, on every back end. Clang
    /// ignores both, and so does its identity.
    #[test]
    fn scalar_storage_order_matches_the_claimed_compiler() {
        matches_the_claimed_compiler_in("scalar_storage_order.c", "-std=gnu17", true);
    }

    /// `__builtin_expect` of a value each compiler takes for a constant
    /// folds without evaluating the expected value, in code and in
    /// constant contexts; GCC evaluates it after a comma or a subscript.
    #[test]
    fn expect_folding_matches_the_claimed_compiler() {
        matches_the_claimed_compiler("expect_folding.c");
    }

    /// A `__builtin_expect` of another: GCC keeps the inner call and drops
    /// the outer expected value, Clang evaluates both.
    #[test]
    fn nested_expect_matches_the_claimed_compiler() {
        matches_the_claimed_compiler("expect_nested.c");
    }

    /// GCC's `__builtin_tgmath` selects among functions that round to a
    /// narrower type by format, not rank: `_Float32x` holds a `double`.
    #[test]
    fn tgmath_narrowing_matches_gcc() {
        matches_gcc_with("tgmath_narrowing.c", &[]);
    }

    /// GCC's `-fsso-struct` names the order of the records that name none,
    /// and the one `#pragma scalar_storage_order default` returns to.
    #[test]
    fn default_storage_order_follows_fsso_struct() {
        for option in [
            "-fsso-struct=big-endian",
            "-fsso-struct=little-endian",
            "-fsso-struct=native",
        ] {
            matches_gcc_with("storage_order_option.c", &[option]);
        }
    }

    /// Imaginary interchange constants, with each compiler's excess
    /// precision for `_Float16`.
    #[test]
    fn imaginary_interchange_constants_match_the_claimed_compiler() {
        matches_the_claimed_compiler("imaginary_interchange_constants.c");
    }

    /// The NaN an invalid floating operation folds to in the initializer of
    /// an object with static storage duration: positive under both
    /// identities, where x86-64 computes its default NaN, sign bit set.
    #[test]
    fn folded_nans_match_the_claimed_compiler() {
        matches_the_claimed_compiler("folded_nans.c");
    }

    /// The same NaNs under the options that decide whether GCC and Clang
    /// fold an invalid operation in a function: both still compute a static
    /// initializer at translation time.
    #[test]
    fn folded_nans_under_floating_options_match_the_claimed_compiler() {
        for options in [
            &["-fno-trapping-math"][..],
            &["-fno-trapping-math", "-fcx-limited-range"],
            &["-ftrapping-math"],
            &["-ffast-math"],
        ] {
            matches_the_claimed_compiler_with("folded_nans.c", "-std=gnu17", options, false);
        }
    }

    /// The same NaNs under the floating-point pragmas that make Clang's
    /// code for a function strict, and GCC's `#pragma GCC optimize`: a static
    /// initializer still folds to the positive NaN.
    #[test]
    fn folded_nans_under_floating_pragmas_match_the_claimed_compiler() {
        for options in [&[][..], &["-ftrapping-math"]] {
            matches_the_claimed_compiler_with(
                "folded_nans_pragmas.c",
                "-std=gnu17",
                options,
                false,
            );
        }
        // Under `-fno-trapping-math` the fixture's `#pragma GCC
        // optimize("trapping-math")` turns floating exceptions back on for
        // `main`, which bcc has no per-function mechanism for: Clang, which
        // ignores the pragma, still matches, and GCC's identity refuses it
        // by name.
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/folded_nans_pragmas.c")
            .to_str()
            .unwrap()
            .to_owned();
        matches_compiler(
            "folded_nans_pragmas.c",
            &source,
            ("--compiler-identity=clang", CLANG),
            "-std=gnu17",
            &["-fno-trapping-math"],
            false,
        );
        let output = bcc(&[
            "--compiler-identity=gcc",
            "-std=gnu17",
            "-fno-trapping-math",
            "-fsyntax-only",
            &source,
        ]);
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("bcc does not implement '#pragma GCC optimize' with 'trapping-math'")
        );
    }

    /// A string that initializes the flexible array member of a structure
    /// nested in a static object, which only GCC accepts
    /// (gcc.c-torture/execute/pr28865.c).
    #[test]
    fn nested_flexible_strings_match_the_claimed_compiler() {
        matches_the_claimed_compiler("nested_flexible_strings.c");
    }

    /// The C99 §7.12.14 comparison builtins glibc's `<math.h>` uses, with
    /// `__builtin_issignaling` and `__builtin_roundeven`.
    #[test]
    fn float_comparisons_match_the_claimed_compiler() {
        matches_the_claimed_compiler("float_comparisons.c");
    }

    /// Constant signaling NaNs through casts and conditionals: kept within
    /// one format, quieted by a conversion to another, with each
    /// compiler's payload.
    #[test]
    fn signaling_conversions_match_the_claimed_compiler() {
        matches_the_claimed_compiler("signaling_conversions.c");
    }

    /// Clang's `__builtin_isfpclass`, `__builtin_issubnormal` and
    /// `__builtin_iszero` for every class of every real floating type,
    /// signaling NaNs, subnormals and x87's unsupported encodings included,
    /// and folded for constants; on wasm32 too.
    #[test]
    fn float_classes_match_the_claimed_compiler() {
        matches_the_claimed_compiler_in("float_classes.c", "-std=gnu17", true);
    }

    /// `__builtin_isfpclass` takes its mask as an integer constant
    /// expression from 0 to 1023, with Clang's errors, and only the Clang
    /// identities have it, its siblings and the `__FPCLASS_*` macros.
    #[test]
    fn isfpclass_masks_are_constants_of_the_clang_identities() {
        let source = temporary("mask.c");
        std::fs::write(
            &source,
            "int a(double x) { return __builtin_isfpclass(x, 1024); }\nint b(double x, int m) { \
             return __builtin_isfpclass(x, m); }\nint c(double x) { return __builtin_isfpclass(x, \
             3.0) + __builtin_isfpclass(x, (char)3); }\n",
        )
        .unwrap();
        let output = bcc(&["--clang-mode", "-fsyntax-only", source.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
        let stderr = text(&output.stderr);
        let errors: Vec<&str> = stderr
            .lines()
            .filter(|line| line.contains("error:"))
            .collect();
        let name = source.to_str().unwrap();
        assert_eq!(
            errors,
            [
                format!(
                    "{name}:1:26: error: argument value 1024 is outside the valid range [0, 1023]"
                ),
                format!(
                    "{name}:2:33: error: argument to '__builtin_isfpclass' must be a constant \
                     integer"
                ),
                format!(
                    "{name}:3:26: error: argument to '__builtin_isfpclass' must be a constant \
                     integer"
                ),
            ],
            "{stderr}"
        );
        std::fs::write(
            &source,
            "__has_builtin(__builtin_isfpclass) __has_builtin(__builtin_issubnormal) \
             __has_builtin(__builtin_iszero) __FPCLASS_POSZERO\n",
        )
        .unwrap();
        for (identity, expected) in [
            ("--compiler-identity=clang", "1 1 1 0x0040"),
            ("--compiler-identity=clang-cl", "1 1 1 0x0040"),
            ("--compiler-identity=gcc", "0 0 0 __FPCLASS_POSZERO"),
        ] {
            let output = bcc(&[identity, "-E", "-P", source.to_str().unwrap()]);
            assert!(
                output.status.success(),
                "{identity}: {}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout).trim(), expected, "{identity}");
        }
        std::fs::remove_file(source).unwrap();
    }

    /// GNU complex integer types: arithmetic, the conjugate, conversions,
    /// component lvalues, static initializers and calls; GCC and Clang
    /// divide them differently.
    #[test]
    fn complex_integers_match_the_claimed_compiler() {
        matches_the_claimed_compiler("complex_integers.c");
    }

    /// The addresses of GNU `__real__` and `__imag__` parts of complex
    /// objects and of `__real__` of real ones (the object itself): locals,
    /// parameters, statics, globals, members and array elements.
    #[test]
    fn complex_part_addresses_match_the_claimed_compiler() {
        matches_the_claimed_compiler("complex_part_addresses.c");
    }

    /// GCC's and Clang's library aliases (`__builtin_strcat`,
    /// `__builtin_mempcpy`, `__builtin_bcopy`, ...), carry, aligned
    /// `alloca`, complex-part and `_Float16`/`__float128` sign builtins,
    /// and the NaN and infinity constructors, with GCC's `q`, `bswap128`,
    /// `<ctype.h>` and `assoc_barrier` builtins under its identity.
    #[test]
    fn gnu_builtins_match_the_claimed_compiler() {
        matches_the_claimed_compiler("gnu_builtins.c");
    }

    /// GNU `__auto_type` objects of every kind of type, in the macros that
    /// use it, with Clang keeping an atomic operand's `_Atomic` and GCC's
    /// initializer seeing an outer declaration of the name; on wasm32 too.
    #[test]
    fn auto_type_matches_the_claimed_compiler() {
        matches_the_claimed_compiler_in("auto_type.c", "-std=gnu17", true);
    }

    /// C23 `auto` objects at file and block scope, with storage classes and
    /// qualifiers, and Clang's deduction through pointer and function
    /// declarators; on wasm32 too.
    #[test]
    fn inferred_auto_matches_the_claimed_compiler() {
        matches_the_claimed_compiler_in("inferred_auto.c", "-std=gnu2x", true);
    }

    /// C23 `constexpr` objects as named constants in integer constant
    /// expressions, static initializers and code, at file and block scope,
    /// with GCC's `constexpr` compound literals; on wasm32 too.
    #[test]
    fn constexpr_objects_match_the_claimed_compiler() {
        matches_the_claimed_compiler_in("constexpr_objects.c", "-std=gnu2x", true);
    }

    /// C23 `static`, `thread_local`, `register` and `constexpr` compound
    /// literals in functions; GCC's identity only, as the bundled Clang
    /// parses none; on wasm32 too.
    #[test]
    fn compound_literal_storage_matches_the_claimed_compiler() {
        matches_the_claimed_compiler_in("compound_literal_storage.c", "-std=gnu2x", true);
    }

    /// Signed left shifts that wrap, and `__LINE__` as a macro argument in
    /// a replacement list.
    #[test]
    fn torture_semantics_match_the_claimed_compiler() {
        matches_the_claimed_compiler("torture_semantics.c");
    }

    /// `-fno-builtin` and `-fno-builtin-index` make `index` an ordinary
    /// name, so a GNU89 call before the program's own `int index(int)` is
    /// an implicit declaration, as in GCC and Clang; with library builtins
    /// on, the call gets the library's `char *index(const char *, int)`,
    /// whose two arguments both compilers then require.
    #[test]
    fn no_builtin_leaves_library_names_ordinary() {
        let source = temporary("index.c");
        std::fs::write(
            &source,
            "int main(void) { return index(3) - 4; }\nint index(int x) { return x + 1; }\n",
        )
        .unwrap();
        let source = source.to_str().unwrap();
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for (flag, accepted) in [
                ("-fno-builtin", true),
                ("-fno-builtin-index", true),
                ("-fbuiltin", false),
            ] {
                let output = bcc(&[identity, "-std=gnu89", "-w", flag, "--interpret", source]);
                if accepted {
                    assert_eq!(
                        output.status.code(),
                        Some(0),
                        "{identity} {flag}: {}",
                        text(&output.stderr)
                    );
                } else {
                    assert!(
                        text(&output.stderr).contains("too few arguments"),
                        "{identity} {flag}: {}",
                        text(&output.stderr)
                    );
                }
            }
        }
        std::fs::remove_file(source).unwrap();
    }

    /// GCC 13 folds `__builtin_assoc_barrier` of a constant but does not
    /// make it an integer constant expression: a `case` label,
    /// `_Static_assert`, enumerator, bit-field width and static initializer
    /// take its value, and an array it bounds is variably modified.
    #[test]
    fn assoc_barrier_of_a_constant_folds_but_is_no_integer_constant() {
        let compile = |source_text: &str, flags: &[&str]| {
            let source = temporary("barrier.c");
            std::fs::write(&source, source_text).unwrap();
            let object = temporary("barrier.o");
            let output = bcc(&[
                &[
                    "--compiler-identity=gcc",
                    "-c",
                    source.to_str().unwrap(),
                    "-o",
                    object.to_str().unwrap(),
                ][..],
                flags,
            ]
            .concat());
            drop(std::fs::remove_file(object));
            std::fs::remove_file(source).unwrap();
            (output.status.success(), text(&output.stderr))
        };
        let folds =
            "int f(int x) {\nswitch (x) { case __builtin_assoc_barrier(3): return 1; }\nreturn \
             0;\n}\n_Static_assert(__builtin_assoc_barrier(3) == 3, \"folded\");\nenum { E = \
             __builtin_assoc_barrier(3) };\nstruct s { int b : __builtin_assoc_barrier(3); \
             };\nstatic int i = __builtin_assoc_barrier(3);\nstatic double d = \
             __builtin_assoc_barrier(1.5);\nint a[1 ? 2 : __builtin_assoc_barrier(3)];\nstatic \
             int *p = (int *)__builtin_assoc_barrier(3);\n";
        let (accepted, stderr) = compile(folds, &[]);
        assert!(accepted, "{stderr}");
        assert_eq!(stderr, "", "folding is silent without -pedantic");
        let (accepted, stderr) = compile(folds, &["-pedantic-errors"]);
        assert!(!accepted, "-pedantic-errors refuses the folding: {stderr}");
        for refused in [
            "int a[__builtin_assoc_barrier(3)];\n",
            "void f(void) { int a[__builtin_assoc_barrier(3)] = {0}; (void)a; }\n",
            "void f(void) { goto l; int a[__builtin_assoc_barrier(3)]; (void)a; l:; }\n",
            "void f(void) { static int t[__builtin_assoc_barrier(3)]; (void)t; }\n",
        ] {
            let (accepted, stderr) = compile(refused, &[]);
            assert!(!accepted, "{refused}: {stderr}");
        }
    }

    /// Builtin operand checks as GCC 14 and Clang 23 make them: a carry
    /// pointer to the signed type or to a `const` one draws a warning and
    /// one to another width an error; `__builtin_alloca_with_align` takes a
    /// constant power of two from 8 bits to 2^31 (GCC) or 2^30 (Clang), and
    /// `_and_max` a constant bound; and a refused builtin is named also
    /// under a cast to `void`.
    #[test]
    fn builtin_operands_are_checked_as_gcc_and_clang_check_them() {
        let check = |identity: &str, body: &str| {
            let source = temporary("operands.c");
            std::fs::write(
                &source,
                format!("void *f(unsigned long n) {{\n{body}\nreturn 0;\n}}\n"),
            )
            .unwrap();
            let object = temporary("operands.o");
            let output = bcc(&[
                identity,
                "-c",
                source.to_str().unwrap(),
                "-o",
                object.to_str().unwrap(),
            ]);
            drop(std::fs::remove_file(object));
            std::fs::remove_file(source).unwrap();
            (output.status.success(), text(&output.stderr))
        };
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let (accepted, stderr) = check(
                identity,
                "int s; const unsigned c = 0; __builtin_addc(1u, 1u, 0u, &s); __builtin_subc(1u, \
                 1u, 0u, &c);",
            );
            assert!(accepted, "{identity}: {stderr}");
            assert!(stderr.contains("-Wpointer-sign"), "{identity}: {stderr}");
            assert!(
                stderr.contains("discards qualifiers"),
                "{identity}: {stderr}"
            );
            let (accepted, stderr) =
                check(identity, "unsigned long c; __builtin_addc(1u, 1u, 0u, &c);");
            assert!(!accepted, "{identity}: {stderr}");
            for alignment in ["4", "24", "n", "1ul << 40"] {
                let (accepted, stderr) = check(
                    identity,
                    &format!("__builtin_alloca_with_align(8, {alignment});"),
                );
                assert!(!accepted, "{identity} {alignment}: {stderr}");
            }
            let (accepted, stderr) = check(identity, "__builtin_alloca_with_align(8, 1ul << 29);");
            assert!(accepted, "{identity}: {stderr}");
            let (accepted, _) = check(identity, "__builtin_alloca_with_align(8, 1ul << 31);");
            assert_eq!(accepted, identity.ends_with("gcc"), "{identity}: 2^31 bits");
        }
        let (accepted, stderr) = check(
            "--compiler-identity=gcc",
            "__builtin_alloca_with_align_and_max(8, 64, n);",
        );
        assert!(!accepted, "{stderr}");
        assert!(
            stderr.contains("the third argument must be a constant integer"),
            "{stderr}"
        );
        for bound in ["1.5", "-1", "1 ? 2 : n", "__builtin_assoc_barrier(3)"] {
            let (accepted, stderr) = check(
                "--compiler-identity=gcc",
                &format!("__builtin_alloca_with_align_and_max(8, 64, {bound});"),
            );
            assert!(accepted, "{bound}: {stderr}");
        }
        let (accepted, stderr) = check("--compiler-identity=gcc", "(void) __builtin_stack_save();");
        assert!(!accepted, "{stderr}");
        assert!(stderr.contains("`__builtin_stack_save`"), "{stderr}");
    }

    /// `__builtin_bcopy`, `__builtin_bzero` and `__builtin_mempcpy` lower to
    /// LLVM's memory intrinsics on every target, as Clang lowers them, so
    /// the Microsoft C runtime, which has none of the three, needs no such
    /// symbol.
    #[test]
    fn memory_aliases_lower_to_memory_intrinsics() {
        let source = temporary("memory.c");
        std::fs::write(
            &source,
            "char *f(char *d, const char *s, unsigned long n) {\n__builtin_bcopy(s, d, \
             n);\n__builtin_bzero(d, n);\nreturn __builtin_mempcpy(d, s, n);\n}\n",
        )
        .unwrap();
        for target in [
            "x86_64-unknown-linux-gnu",
            "x86_64-pc-windows-msvc",
            "x86_64-w64-windows-gnu",
        ] {
            let target = format!("--target={target}");
            let output = bcc(&[&target, "--emit=llvm", source.to_str().unwrap()]);
            let ir = text(&output.stdout);
            assert!(
                output.status.success(),
                "{target}: {}",
                text(&output.stderr)
            );
            for intrinsic in ["@llvm.memmove", "@llvm.memset", "@llvm.memcpy"] {
                assert!(ir.contains(intrinsic), "{target} {intrinsic}: {ir}");
            }
            for symbol in ["@bcopy", "@bzero", "@mempcpy"] {
                assert!(!ir.contains(symbol), "{target} {symbol}: {ir}");
            }
        }
        std::fs::remove_file(source).unwrap();
    }

    /// A wasm32 program's own `index`, `bcmp` and `stpcpy` replace the WASI
    /// runtime's weak definitions instead of clashing with them, under
    /// both identities and optimizers; without `node` this is skipped.
    #[test]
    fn wasm32_programs_define_posix_string_names() {
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/posix_string_names.c")
            .to_str()
            .unwrap()
            .to_owned();
        let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/wasm/run.mjs");
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for optimization in ["-O0", "-O2"] {
                let module = temporary("names.wasm");
                let built = bcc(&[
                    identity,
                    optimization,
                    "-w",
                    "--target=wasm32-wasip1",
                    &source,
                    "-o",
                    module.to_str().unwrap(),
                ]);
                assert!(
                    built.status.success(),
                    "{identity} {optimization}: {}",
                    text(&built.stderr)
                );
                let run = run_native(
                    Command::new("node")
                        .arg("--no-warnings")
                        .arg(&runner)
                        .arg(&module),
                )
                .unwrap();
                assert_eq!(
                    text(&run.stdout),
                    "abcd 3 7\nxy\n",
                    "{identity} {optimization}"
                );
                std::fs::remove_file(module).unwrap();
            }
        }
    }

    /// Each identity's value of `fixture` matches its compiler's build,
    /// interpreted before and after optimization and built through LLVM
    /// and the native back end.
    /// Links fixture `name`'s definitions (`-DCALLEE_ONLY`) and calls
    /// (`-DCALLER_ONLY`), each built by the claimed compiler and by bcc's
    /// LLVM and native back ends (assembly and direct objects), in every
    /// pairing under each identity, and compares each run with the
    /// claimed compiler's whole program. Skipped off x86-64 Linux.
    fn links_with_the_claimed_compiler(name: &str) {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned();
        let bcc_binary = env!("CARGO_BIN_EXE_bcc-rust");
        for (identity, compiler) in [
            ("--compiler-identity=clang", CLANG),
            ("--compiler-identity=gcc", "gcc"),
        ] {
            let whole = temporary("whole.exe");
            let built = Command::new(compiler)
                .args([&source, "-w", "-o", whole.to_str().unwrap(), "-latomic"])
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{compiler}: {}",
                text(&built.stderr)
            );
            let expected = text(&run_native(&mut Command::new(&whole)).unwrap().stdout);
            std::fs::remove_file(whole).unwrap();
            let compilers: [&[&str]; 4] = [
                &[compiler, "-O0", "-w"],
                &[bcc_binary, identity, "-O0"],
                &[bcc_binary, identity, "--backend=native", "--opt=bcc"],
                &[bcc_binary, identity, "--backend=native", "--native-object"],
            ];
            let half = |compiler: &[&str], which: &str| {
                let object = temporary(&format!("{which}.o"));
                let built = Command::new(compiler[0])
                    .args(&compiler[1..])
                    .args([&source, which, "-c", "-o", object.to_str().unwrap()])
                    .output()
                    .unwrap();
                assert!(
                    built.status.success(),
                    "{compiler:?}: {}",
                    text(&built.stderr)
                );
                object
            };
            for callee in compilers {
                let definitions = half(callee, "-DCALLEE_ONLY");
                for caller in compilers {
                    let checks = half(caller, "-DCALLER_ONLY");
                    let executable = temporary("halves.exe");
                    let linked = Command::new(compiler)
                        .args([&definitions, &checks])
                        .arg("-o")
                        .arg(&executable)
                        .arg("-latomic")
                        .output()
                        .unwrap();
                    assert!(linked.status.success(), "{}", text(&linked.stderr));
                    let run = run_native(&mut Command::new(&executable)).unwrap();
                    assert_eq!(text(&run.stdout), expected, "{name} {callee:?} {caller:?}");
                    std::fs::remove_file(executable).unwrap();
                    std::fs::remove_file(checks).unwrap();
                }
                std::fs::remove_file(definitions).unwrap();
            }
        }
    }

    fn matches_the_claimed_compiler(fixture: &str) {
        matches_the_claimed_compiler_in(fixture, "-std=gnu17", false);
    }

    /// [`matches_the_claimed_compiler`] in the language mode `standard`;
    /// with `wasm32`, also built for `wasm32-wasip1` and run by `node`
    /// where it is on the path, printing the reference's lines except
    /// those starting `x86:`, which use types wasm32 lacks.
    fn matches_the_claimed_compiler_in(fixture: &str, standard: &str, wasm32: bool) {
        matches_the_claimed_compiler_with(fixture, standard, &[], wasm32);
    }

    /// [`matches_the_claimed_compiler_in`] with `options` given to each
    /// compiler and to bcc too.
    fn matches_the_claimed_compiler_with(
        fixture: &str,
        standard: &str,
        options: &[&str],
        wasm32: bool,
    ) {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture)
            .to_str()
            .unwrap()
            .to_owned();
        let mut references = vec![("--compiler-identity=clang", CLANG)];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        } else {
            eprintln!("skipping the GCC identity: no host GCC");
        }
        for reference in references {
            matches_compiler(fixture, &source, reference, standard, options, wasm32);
        }
    }

    /// [`matches_the_claimed_compiler_with`] under the GCC identity alone,
    /// for options only GCC has; skipped without a host GCC.
    fn matches_gcc_with(fixture: &str, options: &[&str]) {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) || Command::new("gcc").arg("--version").output().is_err()
        {
            eprintln!("skipping the GCC identity: no host GCC");
            return;
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(fixture)
            .to_str()
            .unwrap()
            .to_owned();
        let reference = ("--compiler-identity=gcc", "gcc");
        matches_compiler(fixture, &source, reference, "-std=gnu17", options, false);
    }

    /// `source` under `identity` prints what its build by `compiler` does,
    /// interpreted before and after optimization, built through LLVM and
    /// the native back end and, with `wasm32`, for `wasm32-wasip1`.
    fn matches_compiler(
        fixture: &str,
        source: &str,
        (identity, compiler): (&str, &str),
        standard: &str,
        options: &[&str],
        wasm32: bool,
    ) {
        {
            let expected = reference(compiler, source, standard, options);
            for flags in [
                &["--interpret", "--opt=none"][..],
                &["--interpret", "--opt=bcc"],
            ] {
                let output = bcc(&[&[identity, standard, source][..], options, flags].concat());
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{fixture} {identity} {flags:?}: {}",
                    text(&output.stderr)
                );
                assert_eq!(
                    text(&output.stdout),
                    expected,
                    "{fixture} {identity} {flags:?}"
                );
            }
            for flags in [
                &["-O0"][..],
                &["-O2"],
                &["--backend=native"],
                &["--backend=native", "--opt=bcc"],
            ] {
                let executable = temporary("program.exe");
                let built = bcc(&[
                    &[
                        identity,
                        standard,
                        source,
                        "-o",
                        executable.to_str().unwrap(),
                    ][..],
                    options,
                    flags,
                ]
                .concat());
                assert!(
                    built.status.success(),
                    "{fixture} {identity} {flags:?}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{fixture} {identity} {flags:?}");
                assert_eq!(
                    text(&run.stdout),
                    expected,
                    "{fixture} {identity} {flags:?}"
                );
                std::fs::remove_file(executable).unwrap();
            }
            if wasm32 {
                let expected: String = expected
                    .lines()
                    .filter(|line| !line.starts_with("x86:"))
                    .flat_map(|line| [line, "\n"])
                    .collect();
                matches_on_wasm32(fixture, source, identity, standard, &expected);
            }
        }
    }

    /// `source` built for `wasm32-wasip1` under `identity`, unoptimized and
    /// optimized, prints `expected`; without `node` this is skipped.
    fn matches_on_wasm32(
        fixture: &str,
        source: &str,
        identity: &str,
        standard: &str,
        expected: &str,
    ) {
        if !Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            eprintln!("skipping wasm32: node is not on the path");
            return;
        }
        let runner = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/wasm/run.mjs");
        for optimization in ["-O0", "-O2"] {
            let module = temporary("program.wasm");
            let built = bcc(&[
                identity,
                standard,
                optimization,
                "-w",
                "--target=wasm32-wasip1",
                source,
                "-o",
                module.to_str().unwrap(),
            ]);
            assert!(
                built.status.success(),
                "{fixture} {identity} wasm32 {optimization}: {}",
                text(&built.stderr)
            );
            let run = run_native(
                Command::new("node")
                    .arg("--no-warnings")
                    .arg(&runner)
                    .arg(&module),
            )
            .unwrap();
            assert_eq!(
                run.status.code(),
                Some(0),
                "{fixture} {identity} wasm32 {optimization}"
            );
            assert_eq!(
                text(&run.stdout),
                expected,
                "{fixture} {identity} wasm32 {optimization}"
            );
            std::fs::remove_file(module).unwrap();
        }
    }

    /// The output of `source` built by `compiler` in the language mode
    /// `standard`.
    fn reference(compiler: &str, source: &str, standard: &str, options: &[&str]) -> String {
        let executable = temporary("reference.exe");
        let built = Command::new(compiler)
            .args([source, standard, "-O0", "-w"])
            .args(options)
            .arg("-o")
            .arg(&executable)
            .arg("-lm")
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{compiler}: {}",
            text(&built.stderr)
        );
        let run = run_native(&mut Command::new(&executable)).unwrap();
        assert_eq!(run.status.code(), Some(0), "{compiler}");
        std::fs::remove_file(executable).unwrap();
        text(&run.stdout)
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
            "bcc-identity-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
