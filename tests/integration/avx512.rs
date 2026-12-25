//! AVX-512 through the command line (`docs/design/avx512.md`): the features'
//! macros in each identity, the lazily loaded headers, the intrinsics' feature
//! checks, the ZMM convention on the LLVM back end and the native back end's
//! refusal of it. Each only compiles, for an explicit target and freestanding,
//! so it holds on every host; `x86_intrinsics.rs` runs the intrinsics.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        fs,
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

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn source(text: &str) -> PathBuf {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("bcc-avx512-{}-{number}.c", std::process::id()));
        fs::write(&path, text).unwrap();
        path
    }

    /// bcc on `text`, for Linux, freestanding, with `args`.
    fn bcc(args: &[&str], text: &str) -> Output {
        let path = source(text);
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--target=x86_64-unknown-linux-gnu", "-ffreestanding"])
            .args(args)
            .arg(&path)
            .env("NO_COLOR", "1")
            .output()
            .expect("the bcc-rust test binary must run");
        fs::remove_file(path).unwrap();
        output
    }

    fn stdout(output: &Output) -> String {
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
    }

    fn stderr(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
    }

    /// The feature macros `args` define, `#define` lines of `-E -dM`.
    fn macros(args: &[&str]) -> Vec<String> {
        let output = bcc(&[args, &["-E", "-dM"]].concat(), "");
        assert!(output.status.success(), "{}", stderr(&output));
        stdout(&output)
            .lines()
            .filter_map(|line| line.strip_prefix("#define "))
            .map(|line| line.split(' ').next().unwrap().to_owned())
            .collect()
    }

    /// Clang's AVX512F brings F16C and FMA; GCC's brings neither, but
    /// defines `__FP_FAST_FMA`, `__EVEX512__`, and with AVX512VL
    /// `__EVEX256__`. `-march=x86-64-v4` has AVX512F, VL, BW, DQ and CD in
    /// both. Measured with `gcc-14 -E -dM` and the pinned `clang -E -dM`.
    #[test]
    fn feature_options_define_each_compilers_macros() {
        let clang = macros(&["--compiler-identity=clang", "-mavx512f"]);
        for name in ["__AVX512F__", "__AVX2__", "__FMA__", "__F16C__"] {
            assert!(clang.iter().any(|m| m == name), "{name} in {clang:?}");
        }
        assert!(!clang.iter().any(|m| m.starts_with("__EVEX")));
        let gcc = macros(&["--compiler-identity=gcc", "-mavx512vl"]);
        for name in [
            "__AVX512F__",
            "__AVX512VL__",
            "__EVEX256__",
            "__EVEX512__",
            "__FP_FAST_FMA",
        ] {
            assert!(gcc.iter().any(|m| m == name), "{name} in {gcc:?}");
        }
        assert!(!gcc.iter().any(|m| m == "__FMA__"));
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let v4 = macros(&[identity, "-march=x86-64-v4"]);
            for name in [
                "__AVX512F__",
                "__AVX512VL__",
                "__AVX512BW__",
                "__AVX512DQ__",
                "__AVX512CD__",
            ] {
                assert!(v4.iter().any(|m| m == name), "{identity} {name}");
            }
            let all = macros(&[
                identity,
                "-mavx512vnni",
                "-mavx512vpopcntdq",
                "-mvpclmulqdq",
                "-mvaes",
                "-mgfni",
                "-mavxvnni",
            ]);
            for name in [
                "__AVX512VNNI__",
                "__AVX512VPOPCNTDQ__",
                "__VPCLMULQDQ__",
                "__VAES__",
                "__GFNI__",
                "__AVXVNNI__",
            ] {
                assert!(all.iter().any(|m| m == name), "{identity} {name}");
            }
        }
    }

    /// GCC 14's `-mno-evex512`, AVX-512 of 256 bits only, is refused by
    /// name; Clang 23 has no such option.
    #[test]
    fn avx512_without_512_bit_vectors_is_refused() {
        let output = bcc(
            &["--gcc-mode", "-mavx512f", "-mno-evex512", "-fsyntax-only"],
            "int x;\n",
        );
        assert!(!output.status.success());
        assert!(
            stderr(&output).contains("-mno-evex512"),
            "{}",
            stderr(&output)
        );
        let output = bcc(
            &["--compiler-identity=gcc", "-c", "-o", "-"],
            "__attribute__((target(\"avx512f,no-evex512\"))) int f(int x) { return x; }\n",
        );
        assert!(!output.status.success());
        assert!(
            stderr(&output).contains("no-evex512"),
            "{}",
            stderr(&output)
        );
    }

    /// `<immintrin.h>` leaves the AVX-512 headers out of a unit that names
    /// nothing they declare: its text is what it was without them.
    #[test]
    fn headers_load_only_for_units_that_use_them() {
        let plain = bcc(&["-E"], "#include <immintrin.h>\nint x;\n");
        assert!(plain.status.success(), "{}", stderr(&plain));
        assert!(!stdout(&plain).contains("__m512i"));
        assert!(!stdout(&plain).contains("__bcc_avx512.h"));
        for text in [
            "#include <immintrin.h>\n__attribute__((target(\"avx512f\"))) int f(void) { return \
             _mm512_reduce_add_epi32(_mm512_set1_epi32(2)); }\n",
            // A type, and a macro intrinsic that expands to the headers'
            // names.
            "#include <immintrin.h>\n__m512i v;\n",
            "#include <immintrin.h>\n__attribute__((target(\"avx512f\"))) void f(__m512i *a) { *a \
             = _mm512_shuffle_epi32(*a, 0x1b); }\n",
            // `defined` and `#ifdef` of a macro they define.
            "#include <immintrin.h>\n#ifdef _mm512_cmpeq_epi32_mask\nint present;\n#endif\n",
            "#include <immintrin.h>\n#if defined(_kshiftli_mask16)\nint present;\n#endif\n",
        ] {
            let output = bcc(&["-E"], text);
            assert!(output.status.success(), "{text}: {}", stderr(&output));
            assert!(stdout(&output).contains("_mm512_add_epi32("), "{text}");
            let compiled = bcc(&["-c", "-o", "-"], text);
            assert!(compiled.status.success(), "{text}: {}", stderr(&compiled));
        }
        let defined = bcc(
            &["-E"],
            "#include <immintrin.h>\n#ifdef _mm512_cmpeq_epi32_mask\nint present;\n#endif\n",
        );
        assert!(stdout(&defined).contains("int present;"));
    }

    /// An intrinsic in a function without its feature is each compiler's
    /// error, naming the intrinsic and the feature, once code is generated
    /// (`-fsyntax-only` accepts it, as in Clang).
    #[test]
    fn intrinsics_need_their_feature() {
        let text = "#include <immintrin.h>\nvoid f(__m512i *a, __m512i *b) { *a = \
                    _mm512_add_epi32(*a, *b); }\n";
        let clang = bcc(&["--compiler-identity=clang", "-S", "-o", "-"], text);
        assert!(!clang.status.success());
        assert!(
            stderr(&clang).contains(
                "always_inline function '_mm512_add_epi32' requires target feature 'avx512f', but \
                 would be inlined into function 'f' that is compiled without support for 'avx512f'"
            ),
            "{}",
            stderr(&clang)
        );
        let gcc = bcc(&["--compiler-identity=gcc", "-S", "-o", "-"], text);
        assert!(!gcc.status.success());
        assert!(
            stderr(&gcc).contains("inlining failed in call to 'always_inline' '_mm512_add_epi32'"),
            "{}",
            stderr(&gcc)
        );
        let fine = bcc(&["-mavx512f", "-S", "-o", "-"], text);
        assert!(fine.status.success(), "{}", stderr(&fine));
    }

    const WIDE: &str = "typedef long long v8di __attribute__((vector_size(64)));\nstruct s { v8di \
                        v; };\nv8di add(v8di a, v8di b) { return a + b; }\nstruct s pass(struct s \
                        x) { return x; }\n";

    /// With AVX512F a 64-byte vector, and a record wrapping one, travel
    /// whole: LLVM gets them as `<8 x i64>`, which it gives a ZMM register.
    #[test]
    fn zmm_convention_reaches_llvm() {
        let output = bcc(&["-mavx512f", "--emit=llvm"], WIDE);
        assert!(output.status.success(), "{}", stderr(&output));
        let ir = stdout(&output);
        assert!(
            ir.contains("define <8 x i64> @add(<8 x i64> %0, <8 x i64> %1)"),
            "{ir}"
        );
        assert!(ir.contains("define <8 x i64> @pass(<8 x i64> %0)"), "{ir}");
        let assembly = bcc(&["-mavx512f", "-O2", "-S", "-o", "-"], WIDE);
        assert!(assembly.status.success(), "{}", stderr(&assembly));
        assert!(
            stdout(&assembly).contains("vpaddq\t%zmm0, %zmm1, %zmm0"),
            "{}",
            stdout(&assembly)
        );
        // Without it, they travel in memory as before.
        let output = bcc(&["-mavx2", "--emit=llvm"], WIDE);
        assert!(!stdout(&output).contains("define <8 x i64> @add(<8 x i64>"));
    }

    /// The native back end passes a 64-byte vector, and a record wrapping
    /// one, whole in ZMM registers and returns it in `%zmm0`, as Clang and
    /// GCC do with AVX512F: the callee stores each incoming ZMM argument to
    /// its copy and the caller loads it from its copy, with EVEX's
    /// `vmovups`, and a `vzeroupper` follows; a `static` helper does the
    /// same, as libsodium's Argon2 `muladd` passes them.
    #[test]
    fn native_back_end_passes_64_byte_vectors_in_zmm_registers() {
        let output = bcc(&["-mavx512f", "--backend=native", "-S", "-o", "-"], WIDE);
        assert!(output.status.success(), "{}", stderr(&output));
        let assembly = stdout(&output);
        for operand in ["vmovups\t%zmm0, ", "vmovups\t%zmm1, ", "), %zmm0\n"] {
            assert!(assembly.contains(operand), "{operand}\n{assembly}");
        }
        assert!(assembly.contains("vzeroupper"), "{assembly}");
        let helper = bcc(
            &["-mavx512f", "--backend=native", "-c", "-o", "-"],
            "#include <immintrin.h>\nstatic __m512i muladd(__m512i x, __m512i y) { return \
             _mm512_add_epi64(x, _mm512_mul_epu32(x, y)); }\nvoid fill(__m512i *s) { s[0] = \
             muladd(s[0], s[1]); }\n",
        );
        assert!(helper.status.success(), "{}", stderr(&helper));
    }

    /// Without AVX the native back end returns Clang's whole 64-byte vector
    /// in XMM0 to XMM3, as LLVM legalizes it, and refuses by name a Win64
    /// vector argument of 32 or 64 bytes, which Clang passes as a reference
    /// to each register's worth.
    #[test]
    fn native_back_end_splits_whole_results_over_xmm_registers() {
        let source = "typedef int W __attribute__((vector_size(64)));\nW g(W *p) { return *p; \
                      }\nint h(W x) { return x[1]; }\n";
        let output = bcc(
            &[
                "--compiler-identity=clang",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
            source,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        let assembly = stdout(&output);
        for register in ["%xmm0", "%xmm1", "%xmm2", "%xmm3"] {
            assert!(assembly.contains(register), "{register}\n{assembly}");
        }
        assert!(!assembly.contains("%ymm"), "{assembly}");
        for options in [&[][..], &["-mavx2"]] {
            let output = bcc(
                &[
                    &[
                        "--target=x86_64-pc-windows-msvc",
                        "--backend=native",
                        "-c",
                        "-o",
                        "-",
                    ][..],
                    options,
                ]
                .concat(),
                source,
            );
            assert!(!output.status.success(), "{options:?}");
            assert!(
                stderr(&output).contains("a 64-byte vector argument on Windows x64"),
                "{options:?}: {}",
                stderr(&output)
            );
        }
        // One YMM register's worth is one reference, as before.
        let output = bcc(
            &[
                "--target=x86_64-pc-windows-msvc",
                "--backend=native",
                "-mavx2",
                "-c",
                "-o",
                "-",
            ],
            "typedef int V __attribute__((vector_size(32)));\nint h(V x) { return x[1]; }\n",
        );
        assert!(output.status.success(), "{}", stderr(&output));
    }

    /// A 64-byte vector's convention in LLVM IR: whole (`<16 x i32>`) or
    /// through memory (`ptr`), for function `name` of `--emit=llvm` output.
    fn definition<'a>(ir: &'a str, name: &str) -> &'a str {
        ir.lines()
            .find(|line| line.starts_with("define") && line.contains(&format!("@{name}(")))
            .unwrap_or_else(|| panic!("no @{name} in\n{ir}"))
    }

    /// Every function passes its 64-byte vectors whole under AVX512F, as
    /// the psABI says, whichever way another object or the assembler may
    /// reach it: the review's 47 escape routes
    /// (`tests/fixtures/programs/avx512_escapes/`: tables, returned and
    /// cast addresses, callbacks, aliases, assembler names and labels,
    /// earlier and later declarations, block-scope `extern`s and more), and
    /// a helper nothing but this unit's calls reaches, which keeps no
    /// private convention. None defines a function taking or returning a
    /// vector through memory.
    #[test]
    fn every_function_passes_64_byte_vectors_in_zmm() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs/avx512_escapes");
        let mut cases: Vec<PathBuf> = fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        cases.sort();
        assert_eq!(cases.len(), 47, "{cases:?}");
        for case in cases {
            let text = fs::read_to_string(&case).unwrap();
            let output = bcc(&["-mavx512f", "-w", "--emit=llvm"], &text);
            assert!(
                output.status.success(),
                "{}: {}",
                case.display(),
                stderr(&output)
            );
            let ir = stdout(&output);
            for line in ir.lines().filter(|line| line.starts_with("define")) {
                assert!(
                    !line.contains("sret([64 x i8])") && !line.contains("byval([64 x i8])"),
                    "{}: {line}",
                    case.display()
                );
            }
        }
    }

    /// LLVM gives a vector the registers its function's own features say,
    /// so a direct call between functions of which only one has AVX512F
    /// (AVX, for 32 bytes) and that pass or return such a vector is refused,
    /// in both directions, whether the callee is declared or defined, and
    /// for a `target_clones` declaration, as Clang refuses it; under GCC's
    /// rules, which only warn, where the vector travels in registers. A
    /// call through a pointer is not checked, as in both compilers, and a
    /// call between functions of the same features compiles.
    #[test]
    fn calls_between_functions_of_other_features_are_refused() {
        let head = "typedef int V __attribute__((vector_size(64)));
typedef int W __attribute__((vector_size(32)));
";
        let refusal = "between functions of which only one has AVX (AVX512F)";
        for (text, clang, gcc) in [
            // avx2 caller, avx512f callee, declared or defined.
            (
                "V f(V) __attribute__((target(\"avx512f\")));\n__attribute__((target(\"avx2\"))) \
                 V g(V a) { return f(a); }",
                false,
                false,
            ),
            (
                "__attribute__((target(\"avx512f\"))) V f(V a) { return a + 2; \
                 }\n__attribute__((target(\"avx2\"))) V g(V a) { return f(a); }",
                false,
                false,
            ),
            // The reverse.
            (
                "__attribute__((target(\"avx2\"))) V f(V);\n__attribute__((target(\"avx512f\"))) \
                 V g(V a) { return f(a); }",
                false,
                false,
            ),
            // The command line's caller, a result alone.
            (
                "V f(V *) __attribute__((target(\"avx512f\")));\nvoid g(V *p) { *p = f(p); }",
                false,
                false,
            ),
            // 32 bytes, AVX.
            (
                "__attribute__((target(\"avx2\"))) W f(W);\n__attribute__((target(\"sse4.2\"))) \
                 void g(W *p) { *p = f(*p); }",
                false,
                false,
            ),
            // A static callee, whose vectors bcc passes in memory: Clang's
            // rule refuses it by the type, GCC's lets it be.
            (
                "__attribute__((target(\"avx512f\"))) static V f(V a) { return a; }\nV *g(V *p) { \
                 *p = f(*p); return p; }",
                false,
                true,
            ),
            // target_clones: declared, refused under Clang's rule (bcc passes
            // the vector in memory, which GCC's lets be); defined, bcc makes
            // no versions of it (a warning), so its one version has the
            // caller's features.
            (
                "__attribute__((target_clones(\"avx512f\", \"default\"))) V f(V);\nvoid g(V *p) { \
                 *p = f(*p); }",
                false,
                true,
            ),
            (
                "__attribute__((target_clones(\"avx512f\", \"default\"))) V f(V a) { return a; \
                 }\nvoid g(V *p) { *p = f(*p); }",
                true,
                true,
            ),
            // Between the same features, where wider code elsewhere in the
            // unit makes the callee name its result registers.
            (
                "__attribute__((target(\"avx\"), noinline)) static V f(V a) { return a + a; \
                 }\nvoid *volatile p = (void *)f;\n__attribute__((target(\"avx\"))) V g(V a) { \
                 return f(a); }\n__attribute__((target(\"avx512f\"))) int k(void) { return 0; }",
                true,
                true,
            ),
            // Through a pointer, and between the same features.
            (
                "__attribute__((target(\"avx512f\"))) V f(V a) { return a; }\nV (*p)(V) = \
                 f;\n__attribute__((target(\"avx2\"))) void g(V *q) { *q = p(*q); }",
                true,
                true,
            ),
            (
                "__attribute__((target(\"avx512f\"))) V \
                 f(V);\n__attribute__((target(\"avx512f\"))) V g(V a) { return f(a); }",
                true,
                true,
            ),
        ] {
            for (identity, accepted) in [("clang", clang), ("gcc", gcc)] {
                let output = bcc(
                    &[
                        &format!("--compiler-identity={identity}"),
                        "-w",
                        "-c",
                        "-o",
                        "-",
                    ],
                    &format!("{head}{text}\n"),
                );
                assert_eq!(
                    output.status.success(),
                    accepted,
                    "{identity}: {text}: {}",
                    stderr(&output)
                );
                if !accepted {
                    assert!(
                        stderr(&output).contains(refusal),
                        "{identity}: {}",
                        stderr(&output)
                    );
                }
            }
        }
    }

    /// A `target` attribute that turns AVX512F on where the command line has
    /// AVX moves only 64-byte vectors, so a 32-byte one keeps its YMM
    /// convention; one that turns it on at the baseline passes 64-byte
    /// vectors as each compiler does: GCC by the function's own features,
    /// whole, Clang the arguments by the unit's, in memory, and the result
    /// whole. A variadic function's named 64-byte vector, which GCC passes
    /// in ZMM0, is refused in words that say so.
    #[test]
    fn target_attributes_move_only_the_vectors_they_change() {
        let narrow = "typedef int V \
                      __attribute__((vector_size(32)));\n__attribute__((target(\"avx512f\"))) V \
                      f(V x) { return x; }\n";
        let wide = "typedef int V \
                    __attribute__((vector_size(64)));\n__attribute__((target(\"avx512f\"))) V f(V \
                    x) { return x; }\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[identity, "-mavx2", "--emit=llvm"], narrow);
            assert!(output.status.success(), "{identity}: {}", stderr(&output));
            let line = definition(&stdout(&output), "f").to_owned();
            assert!(line.contains("> @f(<"), "{identity}: {line}");
            let output = bcc(&[identity, "--emit=llvm"], wide);
            assert!(output.status.success(), "{identity}: {}", stderr(&output));
            let line = definition(&stdout(&output), "f").to_owned();
            if identity.ends_with("gcc") {
                assert!(line.contains("> @f(<"), "{line}");
            } else {
                assert!(
                    line.starts_with("define <") && line.contains("@f(ptr"),
                    "{line}"
                );
            }
        }
        let variadic = bcc(
            &["--compiler-identity=gcc", "-mavx512f", "-c", "-o", "-"],
            "typedef int V __attribute__((vector_size(64)));\nint f(V x, ...) { return x[0]; }\n",
        );
        assert!(
            stderr(&variadic).contains(
                "a named vector parameter of 32 or 64 bytes of a variadic function other objects \
                 can call, which GCC passes in a YMM or ZMM register"
            ),
            "{}",
            stderr(&variadic)
        );
    }

    /// Each macro intrinsic checks its immediates as the builtin its
    /// compiler's header passes them to: Clang's range and scale, GCC's
    /// limits and words, which differ by intrinsic and form, as
    /// `scripts/probe_avx512_immediates.py` measured; a masked form says so
    /// once. In an operand never evaluated around the intrinsic (`sizeof`,
    /// `typeof`), GCC checks nothing, and Clang only the scale and the
    /// rounding operand, its range check being a warning it gives only
    /// where the code runs; whether a `sizeof` or `typeof` operand runs
    /// follows from its type.
    #[test]
    fn immediates_are_checked_as_each_compiler_checks_them() {
        let head = "#include <immintrin.h>\n";
        for (identity, call, error) in [
            (
                "clang",
                "__m128i f(__m512i v) { return _mm512_extracti32x4_epi32(v, 4); }",
                Some("argument value 4 is outside the valid range [0, 3]"),
            ),
            (
                "gcc",
                "__m128i f(__m512i v) { return _mm512_extracti32x4_epi32(v, 4); }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            (
                "clang",
                "void f(int *p, __m512i i) { _mm512_i32scatter_epi32(p, i, i, 3); }",
                Some("scale argument must be 1, 2, 4, or 8"),
            ),
            (
                "gcc",
                "void f(int *p, __m512i i) { _mm512_i32scatter_epi32(p, i, i, 3); }",
                Some("the last argument must be scale 1, 2, 4, 8"),
            ),
            (
                "clang",
                "__mmask16 f(__mmask16 k) { return _kshiftli_mask16(k, -1); }",
                Some("argument value 4294967295 is outside the valid range [0, 255]"),
            ),
            (
                "gcc",
                "__mmask16 f(__mmask16 k) { return _kshiftli_mask16(k, -1); }",
                None,
            ),
            (
                "clang",
                "__mmask16 f(__m512 a) { return _mm512_cmp_ps_mask(a, a, 32); }",
                Some("argument value 32 is outside the valid range [0, 31]"),
            ),
            (
                "gcc",
                "__m512i f(__m512i a) { return _mm512_shuffle_epi32(a, 256); }",
                Some("the last argument must be an 8-bit immediate"),
            ),
            (
                "clang",
                "__m512i f(__m512i a) { return _mm512_ternarylogic_epi32(a, a, a, 300); }",
                None,
            ),
            (
                "clang",
                "int n = sizeof(_mm512_shuffle_epi32(_mm512_setzero_si512(), 300));",
                None,
            ),
            (
                "gcc",
                "int n = sizeof(_mm512_shuffle_epi32(_mm512_setzero_si512(), 300));",
                None,
            ),
            (
                "clang",
                "int f(__m512i a) { typeof(_mm512_extracti32x4_epi32(a, 4)) v = {0}; return \
                 sizeof v; }",
                None,
            ),
            (
                "clang",
                "int n = sizeof(_mm512_i32gather_ps(_mm512_setzero_si512(), (void *)0, 3));",
                Some("scale argument must be 1, 2, 4, or 8"),
            ),
            (
                "gcc",
                "int n = sizeof(_mm512_i32gather_ps(_mm512_setzero_si512(), (void *)0, 3));",
                None,
            ),
            // A variable-length array's bound is evaluated.
            (
                "gcc",
                "int f(__m512i a, int k) { return sizeof(int[k + (_mm512_extracti32x4_epi32(a, \
                 4))[0]]); }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            (
                "clang",
                "int f(__m512i a, int k) { return sizeof(int[k + (_mm512_extracti32x4_epi32(a, \
                 4))[0]]); }",
                None,
            ),
            // Clang evaluates an expression operand of variable-length array
            // type, and of variably modified type under `typeof`, but no
            // type name; GCC evaluates by the operand's type alone.
            (
                "clang",
                "int f(__m512i a, int k, void *p) { return sizeof(*(int (*)[k + \
                 (_mm512_extracti32x4_epi32(a, 4))[0]])p); }",
                Some("argument value 4 is outside the valid range [0, 3]"),
            ),
            (
                "clang",
                "int f(__m512i a, int k, void *p) { typeof(int (*)[k + \
                 (_mm512_extracti32x4_epi32(a, 4))[0]]) q = p; return sizeof *q; }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a, int k, void *p) { typeof(int (*)[k + \
                 (_mm512_extracti32x4_epi32(a, 4))[0]]) q = p; return sizeof *q; }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            (
                "gcc",
                "int f(__m512i a, int k) { return sizeof(int (*)[k + \
                 (_mm512_extracti32x4_epi32(a, 4))[0]]); }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a, int k) { return _Alignof(int[k + (_mm512_extracti32x4_epi32(a, \
                 4))[0]]); }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a, int k) { return \
                 sizeof(int[k][sizeof(_mm512_extracti32x4_epi32(a, 4))]); }",
                None,
            ),
            // Code a constant condition leaves out: Clang's range check, which
            // it gives only where its control-flow graph reaches the code
            // (but in `__builtin_constant_p` and a selection's operands),
            // and GCC's checks, made as GCC expands a builtin.
            (
                "clang",
                "int f(__m512i a) { int n = 0; n = 0 && (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 return n; }",
                None,
            ),
            (
                "clang",
                "int f(__m512i a) { int n = 0; n = 1 ? 0 : (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 return n; }",
                None,
            ),
            (
                "clang",
                "int f(__m512i a) { int n = 0; if (0) { n = (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 } return n; }",
                None,
            ),
            (
                "clang",
                "int f(__m512i a) { int n = 0; n = 1 && (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 return n; }",
                Some("argument value 4 is outside the valid range [0, 3]"),
            ),
            (
                "clang",
                "int f(__m512i a) { int n = 0; n = __builtin_choose_expr(1, 0, \
                 (_mm512_extracti32x4_epi32(a, 4))[0]); return n; }",
                Some("argument value 4 is outside the valid range [0, 3]"),
            ),
            (
                "clang",
                "int f(__m512i a) { int n = 0; n = \
                 __builtin_constant_p((_mm512_extracti32x4_epi32(a, 4))[0]); return n; }",
                Some("argument value 4 is outside the valid range [0, 3]"),
            ),
            (
                "gcc",
                "int f(__m512i a) { int n = 0; n = 0 && (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 return n; }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a) { int n = 0; if (0) { n = (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 } return n; }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a) { int n = 0; return n; n = (_mm512_extracti32x4_epi32(a, \
                 4))[0]; return n; }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a) { int n = 0; n = __builtin_choose_expr(1, 0, \
                 (_mm512_extracti32x4_epi32(a, 4))[0]); return n; }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a) { int n = 0; n = \
                 __builtin_constant_p((_mm512_extracti32x4_epi32(a, 4))[0]); return n; }",
                None,
            ),
            (
                "gcc",
                "int f(__m512i a) { int n = 0; n = 1 && (_mm512_extracti32x4_epi32(a, 4))[0]; \
                 return n; }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            // GCC reads a `const` object's value only when it optimizes:
            // at `-O0` the arm it guards is expanded, and so is code that
            // only an arm ending in a jump would leave out, but not in a
            // function GCC optimizes
            // (`gcc_checks_immediates_in_the_code_its_fold_keeps`).
            (
                "gcc",
                "int f(__m512i a) { const int n = 0; int r = 0; if (n) { r = 1; } else { return \
                 0; } r = (_mm512_extracti32x4_epi32(a, 4))[0]; return r; }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            (
                "gcc",
                "int f(__m512i a) { const int n = 0; int r = 0; if (n) { r = 1; } int g(void) { \
                 return 0; } if (n) { r = (_mm512_extracti32x4_epi32(a, 4))[0]; } return r + g(); \
                 }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            (
                "gcc",
                "__attribute__((optimize(\"O2\"))) int f(__m512i a) { const int n = 0; int r = 0; \
                 if (n) { r = (_mm512_extracti32x4_epi32(a, 4))[0]; } return r; }",
                None,
            ),
            (
                "gcc",
                "__attribute__((optimize(\"O0\"))) int f(__m512i a) { static const int n = 0; int \
                 r = 0; if (n) { r = (_mm512_extracti32x4_epi32(a, 4))[0]; } return r; }",
                Some("the last argument must be a 2-bit immediate"),
            ),
            // Clang queues its range check for its control-flow graph,
            // which holds no type name: in the bound of a variable-length
            // array in a cast, `va_arg` or compound literal type, Clang 23
            // gives no error and evaluates the bound with the immediate's
            // low eight bits, as bcc does (the same results on the LLVM and
            // native back ends at `-O0` and `-O2`, regression sweep of
            // 2026-12-24, F1). GCC checks it as it expands the builtin.
            (
                "clang",
                "void *f(__m512i v, void *p) { return (int (*)[_mm512_shuffle_epi32(v, 300)[0] + \
                 1])p + 1; }",
                None,
            ),
            (
                "clang",
                "void *f(__m512i v, __builtin_va_list ap) { return __builtin_va_arg(ap, int \
                 (*)[_mm512_shuffle_epi32(v, 300)[0] + 1]); }",
                None,
            ),
            (
                "clang",
                "void *f(__m512i v, void *p) { return (int (*)[_mm512_shuffle_epi32(v, 300)[0] + \
                 1]){p}; }",
                None,
            ),
            (
                "gcc",
                "void *f(__m512i v, void *p) { return (int (*)[_mm512_shuffle_epi32(v, 300)[0] + \
                 1])p + 1; }",
                Some("the last argument must be an 8-bit immediate"),
            ),
        ] {
            let output = bcc(
                &[
                    &format!("--compiler-identity={identity}"),
                    "-mavx512f",
                    "-mavx512bw",
                    "-fsyntax-only",
                ],
                &format!("{head}{call}\n"),
            );
            let text = stderr(&output);
            assert_eq!(
                output.status.success(),
                error.is_none(),
                "{identity} {call}: {text}"
            );
            if let Some(error) = error {
                assert_eq!(text.matches(error).count(), 1, "{identity} {call}: {text}");
            }
        }
        let masked = bcc(
            &["-mavx512f", "-fsyntax-only"],
            &format!(
                "{head}__m128i f(__m128i w, __m512i v) {{ return \
                 _mm512_mask_extracti32x4_epi32(w, 1, v, 4); }}\n"
            ),
        );
        assert_eq!(
            stderr(&masked).matches("outside the valid range").count(),
            1,
            "{}",
            stderr(&masked)
        );
    }

    /// Which immediate checks GCC makes, as measured: GCC checks an
    /// immediate when it expands the builtin, after its fold has dropped
    /// code that cannot run, and what that fold knows depends on the level.
    /// Without optimization it reads no object, so a `const` local, a
    /// `static const` object, a string literal's element, a compound
    /// literal or a statement expression keeps the code it guards, which
    /// GCC then checks; from `-O1` it reads them too. Each row is a
    /// condition, then the verdicts, one character per form of `FORMS`
    /// (1 rejected, 0 accepted, - not a valid program): of GCC at `-O0`, at
    /// `-O2`, and at `-O2` under `#pragma GCC optimize ("O0")` (GCC 13.3;
    /// GCC 14.2 for C23's `constexpr`), then of bcc's GCC identity at each.
    /// Without optimization bcc takes a condition as decided only when it
    /// is an integer constant expression, so it refuses some code GCC
    /// drops (an address comparison or a floating constant:
    /// `docs/research/regression-sweep-2026-12-24.md`, O3), never the
    /// reverse.
    #[test]
    fn gcc_checks_immediates_in_the_code_its_fold_keeps() {
        use std::fmt::Write as _;

        const FORMS: [&str; 11] = [
            "if (@) { r = E; }",
            "r = (@) ? E : r;",
            "r = (@) && E;",
            "r = !(@) || E;",
            "do { } while (0); if (@) { r = E; }",
            "while (@) { r = E; break; }",
            "for (; @;) { r = E; break; }",
            "switch (@) { case 1: r = E; }",
            "if (k) { return r; r = E; }",
            "goto L; r = E; L:",
            "if (k) { __builtin_abort(); r = E; }",
        ];
        const E: &str = "(_mm512_shuffle_epi32(a, 300))[0]";
        // (name, condition, GCC: -O0, -O2, -O2 with O0; bcc: the same)
        let table: [(&str, &str, [&str; 3], [&str; 3]); 23] = [
            (
                "lit",
                "0",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "00000000000", "00000000000"],
            ),
            (
                "enum",
                "ZE0",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "00000000000", "00000000000"],
            ),
            (
                "macro",
                "ZERO",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "00000000000", "00000000000"],
            ),
            (
                "sizeof",
                "(sizeof(int) == 3)",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "00000000000", "00000000000"],
            ),
            (
                "cast",
                "(int)0.5",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "00000000000", "00000000000"],
            ),
            (
                "float",
                "0.0",
                ["0000000-000", "0000000-000", "0000000-000"],
                ["1111111-000", "1110111-000", "1111111-000"],
            ),
            (
                "null_addr",
                "(&g == 0)",
                ["00000000000", "00000000000", "00000000000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "addr",
                "(&g == &h)",
                ["00000001000", "00000000000", "00000001000"],
                ["11111111000", "11111111000", "11111111000"],
            ),
            (
                "bcp",
                "__builtin_constant_p(k)",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "11111111000", "00000000000"],
            ),
            (
                "constexpr",
                "c",
                ["00000000000", "00000000000", "00000000000"],
                ["00000000000", "00000000000", "00000000000"],
            ),
            (
                "const_local",
                "n",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "static_const",
                "s",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "strindex",
                "\"\\0\"[0]",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "strderef",
                "*\"\\0\"",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "strindex2",
                "\"ab\"[1] - 98",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "widestr",
                "L\"\\0\"[0]",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "strcast",
                "*(const char *)\"\\0\"",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "complit_chars",
                "(char[]){\"\\0\"}[0]",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "complit_ints",
                "((int[]){0})[0]",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "complit_const_ints",
                "((const int[]){0})[0]",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "complit_struct",
                "((struct S){0}).x",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "complit_const_struct",
                "((const struct S){0}).x",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
            (
                "stmtexpr",
                "({ n; })",
                ["11111111000", "00000000000", "11111111000"],
                ["11111111000", "00000111000", "11111111000"],
            ),
        ];
        for (name, _, gcc, bcc) in table {
            for (gcc, bcc) in gcc.iter().zip(bcc) {
                assert!(
                    gcc.chars()
                        .zip(bcc.chars())
                        .all(|(gcc, bcc)| gcc != '1' || bcc == '1'),
                    "{name}: bcc must refuse whatever GCC refuses"
                );
            }
        }
        for (column, level, pragma) in [(0, "-O0", false), (1, "-O2", false), (2, "-O2", true)] {
            for std in ["-std=gnu17", "-std=gnu23"] {
                let mut text = String::new();
                if pragma {
                    text += "#pragma GCC optimize (\"O0\")\n";
                }
                text += "#include <immintrin.h>\n#define ZERO 0\nenum { ZE0 };\nint g, h;\nstatic \
                         const int s = 0;\nstruct S { int x; };\n";
                let mut expected = Vec::new();
                for (name, condition, _, bcc) in table {
                    if (name == "constexpr") != (std == "-std=gnu23") {
                        continue;
                    }
                    for (index, (form, verdict)) in
                        FORMS.iter().zip(bcc[column].chars()).enumerate()
                    {
                        if verdict == '-' {
                            continue;
                        }
                        let line = text.lines().count() + 1;
                        let constexpr = if name == "constexpr" {
                            "constexpr int c = 0; "
                        } else {
                            ""
                        };
                        _ = writeln!(
                            text,
                            "int f_{name}_{index}(__m512i a, int k) {{ const int n = 0; \
                             {constexpr}int r = 0; {} return r; }}",
                            form.replace('E', E).replace('@', condition),
                        );
                        if verdict == '1' {
                            expected.push(line);
                        }
                    }
                }
                // A function's own `optimize` attribute decides for its code.
                if std == "-std=gnu17" && !pragma {
                    let (own, verdict) = if level == "-O0" {
                        ("O2", '0')
                    } else {
                        ("O0", '1')
                    };
                    let line = text.lines().count() + 1;
                    _ = writeln!(
                        text,
                        "__attribute__((optimize(\"{own}\"))) int f_own(__m512i a) {{ const int n \
                         = 0; int r = 0; if (n) {{ r = {E}; }} return r; }}"
                    );
                    if verdict == '1' {
                        expected.push(line);
                    }
                }
                let output = bcc(
                    &[
                        "--compiler-identity=gcc",
                        std,
                        level,
                        "-mavx512f",
                        "-fmax-errors=0",
                        "-fsyntax-only",
                    ],
                    &text,
                );
                let errors = stderr(&output);
                let mut rejected: Vec<usize> = errors
                    .lines()
                    .filter_map(|line| {
                        let place = line.trim_start().strip_prefix("--> ")?;
                        let mut parts = place.rsplitn(3, ':');
                        _ = parts.next();
                        parts.next()?.parse().ok()
                    })
                    .collect();
                rejected.sort_unstable();
                rejected.dedup();
                assert_eq!(
                    rejected, expected,
                    "{level} {pragma} {std}:\n{text}\n{errors}"
                );
                assert_eq!(
                    output.status.success(),
                    expected.is_empty(),
                    "{level} {std}"
                );
            }
        }
    }

    /// GCC's VAES does not bring AES, and its VAES intrinsics need only
    /// VAES; Clang's brings it.
    #[test]
    fn vaes_needs_only_vaes() {
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(
                &[identity, "-mvaes", "-mavx2", "-c", "-o", "-"],
                "#include <immintrin.h>\n__m256i f(__m256i a, __m256i k) { return \
                 _mm256_aesenc_epi128(a, k); }\n",
            );
            assert!(output.status.success(), "{identity}: {}", stderr(&output));
        }
    }

    /// A `-Wpsabi` warning that `-Werror`, `-Werror=psabi` or a pragma
    /// makes an error fails the compilation with status 1 before it writes
    /// any output, as both compilers do; Clang's identity warns once per
    /// definition, for the result and the first parameter that needs the
    /// feature, and the warnings sit among the other warnings in reading
    /// order. Measured with the pinned Clang 23.1.5 and GCC 14.
    #[test]
    fn psabi_errors_fail_the_compilation() {
        let source = "typedef int V __attribute__((vector_size(32)));\nint two(V a, V b) { return \
                      a[0] + b[1]; }\nint unused(void) { int x; return 0; }\n";
        for identity in ["clang", "gcc"] {
            for options in [
                &["-Werror"][..],
                &["-Werror=psabi"],
                &["-Wall", "-Werror=psabi"],
            ] {
                let object = std::env::temp_dir().join(format!(
                    "bcc-psabi-{}-{identity}-{}.o",
                    std::process::id(),
                    options.len()
                ));
                let output = bcc(
                    &[
                        &[
                            &format!("--compiler-identity={identity}")[..],
                            "-c",
                            "-o",
                            object.to_str().unwrap(),
                        ][..],
                        options,
                    ]
                    .concat(),
                    source,
                );
                assert_eq!(
                    output.status.code(),
                    Some(1),
                    "{identity} {options:?}: {}",
                    stderr(&output)
                );
                assert!(stderr(&output).contains("psabi"), "{}", stderr(&output));
                assert!(!object.exists(), "{identity} {options:?}");
            }
            let pragma = format!("#pragma GCC diagnostic error \"-Wpsabi\"\n{source}");
            let output = bcc(
                &[
                    &format!("--compiler-identity={identity}")[..],
                    "-c",
                    "-o",
                    "-",
                ],
                &pragma,
            );
            assert_eq!(output.status.code(), Some(1), "{identity} pragma");
        }
        let output = bcc(
            &[
                "--compiler-identity=clang",
                "--diagnostic-format=clang",
                "-Wall",
                "-c",
                "-o",
                "-",
            ],
            source,
        );
        assert!(output.status.success(), "{}", stderr(&output));
        let warnings: Vec<String> = stderr(&output)
            .lines()
            .filter(|line| line.contains("warning:"))
            .map(|line| {
                line.split_once(".c:")
                    .map_or(line, |(_, rest)| rest)
                    .to_owned()
            })
            .collect();
        assert_eq!(warnings.len(), 2, "{warnings:#?}");
        assert!(
            warnings[0].starts_with("2:11: warning: AVX vector argument"),
            "{warnings:#?}"
        );
        assert!(warnings[1].contains("-Wunused-variable"), "{warnings:#?}");
    }

    /// No shape of wide vector reaches an internal error: vectors of 32 and
    /// 64 bytes, of integer, `float` and `double` lanes, and the records and
    /// unions wrapping one, as named parameters, results, unnamed arguments
    /// and ten arguments, defined and called in one unit, with no vector
    /// features, AVX2 or AVX512F, for System V and Windows x64, through LLVM
    /// and the native back end, under both identities. Each compiles or is
    /// refused by name.
    #[test]
    fn wide_vector_shapes_never_reach_an_internal_error() {
        use std::fmt::Write as _;
        let head = "typedef int V32 __attribute__((vector_size(32)));\ntypedef int V64 \
                    __attribute__((vector_size(64)));\ntypedef float F64 \
                    __attribute__((vector_size(64)));\ntypedef double D32 \
                    __attribute__((vector_size(32)));\nstruct S32 { V32 v; };\nstruct S64 { V64 \
                    v; };\nunion U32 { V32 v; int i; };\nunion U64 { V64 v; int i; };\nstruct P32 \
                    { V32 v; int tail; };\n";
        let shapes = [
            "V32",
            "V64",
            "F64",
            "D32",
            "struct S32",
            "struct S64",
            "union U32",
            "union U64",
            "struct P32",
        ];
        let mut text = String::from(head);
        for (index, ty) in shapes.iter().enumerate() {
            let ten = (0..10)
                .map(|n| format!("{ty} a{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            let args = (0..10).map(|_| "*p").collect::<Vec<_>>().join(", ");
            _ = write!(
                text,
                "{ty} r{index}({ty} *p) {{ return *p; }}\nint n{index}(int k, {ty} a, double d, \
                 {ty} b) {{ return k + (int)d + (int)sizeof a + (int)sizeof b; }}\nint \
                 v{index}(int n, ...) {{ __builtin_va_list ap; __builtin_va_start(ap, n); {ty} x \
                 = __builtin_va_arg(ap, {ty}); __builtin_va_end(ap); return n + (int)sizeof x; \
                 }}\nint t{index}(int k, {ten}) {{ return k + (int)sizeof a9; }}\nint \
                 c{index}({ty} *p) {{ {ty} x = r{index}(p); return n{index}(1, x, 2.0, *p) + \
                 v{index}(1, *p) + t{index}(3, {args}); }}\n"
            );
        }
        for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"] {
            for options in [&[][..], &["-mavx2"], &["-mavx512f"]] {
                for back_end in [&[][..], &["--backend=native"]] {
                    for identity in ["clang", "gcc"] {
                        let output = bcc(
                            &[
                                &[
                                    &format!("--compiler-identity={identity}")[..],
                                    &format!("--target={target}"),
                                    "-w",
                                    "-c",
                                    "-o",
                                    "-",
                                ][..],
                                options,
                                back_end,
                            ]
                            .concat(),
                            &text,
                        );
                        let errors = stderr(&output);
                        let context = format!("{identity} {target} {options:?} {back_end:?}");
                        assert!(!errors.contains("internal error"), "{context}: {errors}");
                        assert!(
                            output.status.success() || errors.contains("not yet supported"),
                            "{context}: {errors}"
                        );
                    }
                }
            }
        }
    }

    /// `-Wpsabi` as each compiler gives it, by default and only where code
    /// is generated: under Clang's identity at each definition other objects
    /// can call (the result at its type, each parameter at its name) and
    /// once at each direct call of one, for the first vector that needs the
    /// feature; under GCC's once per unit for each of its four messages, at
    /// the first definition or call that needs it, `static` functions too.
    /// Measured with the pinned Clang 23.1.5 and GCC 14 (`-c`), which name
    /// the typedef where bcc spells the vector type as Clang spells it
    /// without one. `-Wno-psabi` and `-w` silence it, and Windows x64 has
    /// none.
    #[test]
    fn psabi_warnings_follow_each_compiler() {
        let source = "typedef int V32 __attribute__((vector_size(32)));\ntypedef float V64 \
                      __attribute__((vector_size(64)));\nV32 r32(V32 *p) { return *p; }\nint \
                      a64(int k, V64 x) { return (int)x[k]; }\nstatic int s32(V32 x) { return \
                      x[1]; }\nV32 e32(V32 x);\nint use(V32 *p, V64 *q) { return e32(*p)[0] + \
                      s32(*p) + a64(1, *q); }\nint vf(int, ...);\nint many(V64 *q) { return vf(1, \
                      *q); }\n";
        let int8 = "of type '__attribute__((__vector_size__(8 * sizeof(int)))) int' (vector of 8 \
                    'int' values) without 'avx'";
        let float16 = "of type '__attribute__((__vector_size__(16 * sizeof(float)))) float' \
                       (vector of 16 'float' values) without 'avx512f'";
        let clang = |options: &[&str]| -> Vec<String> {
            let mut lines = vec![];
            if options.is_empty() {
                lines.push(format!("3:1: warning: AVX vector return {int8}"));
            }
            lines.push(format!("4:20: warning: AVX vector argument {float16}"));
            if options.is_empty() {
                lines.push(format!("7:34: warning: AVX vector argument {int8}"));
            }
            lines.push(format!("7:57: warning: AVX vector argument {float16}"));
            lines.push(format!("9:27: warning: AVX vector argument {float16}"));
            lines
                .into_iter()
                .map(|line| format!("{line} enabled changes the ABI [-Wpsabi]"))
                .collect()
        };
        let gcc = |options: &[&str]| -> Vec<String> {
            let mut lines = vec![];
            if options.is_empty() {
                lines.push("3:1: warning: AVX vector return without AVX enabled changes the ABI");
            }
            lines.push(
                "4:5: warning: AVX512F vector argument without AVX512F enabled changes the ABI",
            );
            if options.is_empty() {
                lines
                    .push("5:12: warning: AVX vector argument without AVX enabled changes the ABI");
            }
            lines
                .into_iter()
                .map(|line| format!("{line} [-Wpsabi]"))
                .collect()
        };
        for options in [&[][..], &["-mavx2"], &["-mavx512f"]] {
            for (identity, format, expected) in [
                ("clang", "clang", clang(options)),
                ("gcc", "gcc", gcc(options)),
            ] {
                let output = bcc(
                    &[
                        &[
                            &format!("--compiler-identity={identity}")[..],
                            &format!("--diagnostic-format={format}"),
                            "-c",
                            "-o",
                            "-",
                        ][..],
                        options,
                    ]
                    .concat(),
                    source,
                );
                assert!(
                    output.status.success(),
                    "{identity} {options:?}: {}",
                    stderr(&output)
                );
                let warnings: Vec<String> = stderr(&output)
                    .lines()
                    .filter(|line| line.contains("warning:"))
                    .map(|line| {
                        line.split_once(".c:")
                            .map_or(line, |(_, rest)| rest)
                            .to_owned()
                    })
                    .collect();
                if options == ["-mavx512f"] {
                    assert!(warnings.is_empty(), "{identity}: {warnings:#?}");
                } else {
                    assert_eq!(warnings, expected, "{identity} {options:?}");
                }
                for silence in ["-Wno-psabi", "-w"] {
                    let output = bcc(
                        &[
                            &format!("--compiler-identity={identity}")[..],
                            silence,
                            "-c",
                            "-o",
                            "-",
                        ],
                        source,
                    );
                    assert!(!stderr(&output).contains("psabi"), "{identity} {silence}");
                }
                let output = bcc(
                    &[
                        &format!("--compiler-identity={identity}")[..],
                        "--target=x86_64-pc-windows-msvc",
                        "-c",
                        "-o",
                        "-",
                    ],
                    source,
                );
                assert!(!stderr(&output).contains("psabi"), "{identity} Windows");
                let output = bcc(&[&format!("--compiler-identity={identity}")[..]], source);
                assert!(
                    !stderr(&output).contains("psabi"),
                    "{identity} without code"
                );
            }
        }
    }

    /// A direct call between functions of other vector features, over the
    /// signatures, positions and pairings that
    /// `scripts/measure_call_features.py` built, linked and ran with the
    /// pinned Clang and GCC 14
    /// (`tests/fixtures/lowering/call-features.matrix`): under each identity
    /// bcc compiles the call exactly where that compiler's own build is right,
    /// refuses by name where the compiler refuses it or its build returns wrong
    /// values (a mixed-feature call, or a vector a `target` attribute moves for
    /// another object), and never reaches an internal error, also where GCC
    /// crashes on the callee.
    #[test]
    fn calls_between_features_match_the_compilers() {
        let matrix = fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/lowering/call-features.matrix"),
        )
        .unwrap();
        let head = "struct S { int a, b; };\ntypedef int V16 \
                    __attribute__((vector_size(16)));\ntypedef int V32 \
                    __attribute__((vector_size(32)));\ntypedef int V64 \
                    __attribute__((vector_size(64)));\nstruct S32 { V32 v; };\nstruct S64 { V64 \
                    v; };\nunion U32 { V32 v; int i; };\nunion U64 { V64 v; int i; };\n";
        let mut rows = 0;
        for line in matrix.lines().filter(|line| !line.starts_with('#')) {
            let [signature, position, feature, pairing, clang, gcc] =
                line.split(' ').collect::<Vec<_>>()[..]
            else {
                panic!("{line}");
            };
            let ty = match signature {
                | "void" => "void",
                | "int" => "int",
                | "pointer" => "int *",
                | "struct" => "struct S",
                | "v16" => "V16",
                | "v32" => "V32",
                | "v64" => "V64",
                | "s32" => "struct S32",
                | "s64" => "struct S64",
                | "u32" => "union U32",
                | _ => "union U64",
            };
            let target = format!("__attribute__((target(\"{feature}\"))) ");
            let of_f = if pairing == "caller" {
                ""
            } else {
                target.as_str()
            };
            let of_g = if pairing == "callee" {
                ""
            } else {
                target.as_str()
            };
            let text = match position {
                | "parameter" => format!(
                    "{head}{ty} G;\n{of_f}unsigned f({ty} x);\n{of_g}unsigned g(void) {{ return \
                     f(G); }}\n"
                ),
                | "variadic" => format!(
                    "{head}{ty} G;\n{of_f}unsigned f(int n, ...);\n{of_g}unsigned g(void) {{ \
                     return f(1, G); }}\n"
                ),
                | _ if signature == "void" =>
                    format!("{head}{of_f}void f(int *o);\n{of_g}void g(int *p) {{ f(p); }}\n"),
                | _ =>
                    format!("{head}{of_f}{ty} f(int s);\n{of_g}void g({ty} *p) {{ *p = f(3); }}\n"),
            };
            for (identity, measured) in [("clang", clang), ("gcc", gcc)] {
                let output = bcc(
                    &[
                        &format!("--compiler-identity={identity}"),
                        "-w",
                        "-c",
                        "-o",
                        "-",
                    ],
                    &text,
                );
                let errors = stderr(&output);
                assert!(
                    !errors.contains("internal error"),
                    "{identity} {line}: {errors}"
                );
                if measured == "ok" {
                    assert!(output.status.success(), "{identity} {line}: {errors}");
                } else if measured != "crashes" {
                    assert!(
                        !output.status.success()
                            && (errors.contains("between functions of which only one has AVX")
                                || errors.contains(
                                    "a target attribute, or a -march= or -m option that bcc \
                                     ignores, changes how it travels"
                                )),
                        "{identity} {line} ({measured}): {errors}"
                    );
                }
            }
            rows += 1;
        }
        assert_eq!(rows, 186);
        // The review's shapes: a baseline dispatcher calling `void` kernels
        // with AVX, AVX2 and AVX512F, which the GCC identity stopped on.
        for feature in ["avx", "avx2", "avx512f"] {
            for identity in ["clang", "gcc"] {
                let output = bcc(
                    &[&format!("--compiler-identity={identity}"), "-c", "-o", "-"],
                    &format!(
                        "__attribute__((target(\"{feature}\"))) void callee(int *o) {{ *o = 1; \
                         }}\nvoid run(void) {{ int x; callee(&x); }}\n"
                    ),
                );
                assert!(
                    output.status.success(),
                    "{identity} {feature}: {}",
                    stderr(&output)
                );
            }
        }
        for name in ["avx512_void_kernel_bw.c", "avx512_void_kernel_2.c"] {
            let text = fs::read_to_string(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/programs")
                    .join(name),
            )
            .unwrap();
            for identity in ["clang", "gcc"] {
                let output = bcc(
                    &[
                        &format!("--compiler-identity={identity}"),
                        "-w",
                        "-c",
                        "-o",
                        "-",
                    ],
                    &text,
                );
                assert!(
                    output.status.success(),
                    "{identity} {name}: {}",
                    stderr(&output)
                );
            }
        }
    }
}
