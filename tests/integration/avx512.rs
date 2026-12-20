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

    /// The native back end has no ZMM registers: it refuses a function that
    /// passes a 64-byte vector in one by name, and compiles one whose
    /// intrinsics stay inside it.
    #[test]
    fn native_back_end_refuses_the_zmm_convention_by_name() {
        let output = bcc(&["-mavx512f", "--backend=native", "-S", "-o", "-"], WIDE);
        assert!(!output.status.success());
        assert!(
            stderr(&output).contains(
                "not yet supported by the native back end: a 64-byte vector in a ZMM register, as \
                 a function with AVX512F passes it (in @add)"
            ),
            "{}",
            stderr(&output)
        );
        let inside = bcc(
            &["--backend=native", "-c", "-o", "-"],
            "#include <immintrin.h>\n__attribute__((target(\"avx512f\"))) int sum(const int *p) { \
             return _mm512_reduce_add_epi32(_mm512_loadu_si512(p)); }\n",
        );
        assert!(inside.status.success(), "{}", stderr(&inside));
        // A `static` helper passes them in ZMM registers too, as libsodium's
        // Argon2 `muladd` does, so the native back end refuses it as well.
        let helper = bcc(
            &["-mavx512f", "--backend=native", "-c", "-o", "-"],
            "#include <immintrin.h>\nstatic __m512i muladd(__m512i x, __m512i y) { return \
             _mm512_add_epi64(x, _mm512_mul_epu32(x, y)); }\nvoid fill(__m512i *s) { s[0] = \
             muladd(s[0], s[1]); }\n",
        );
        assert!(
            stderr(&helper).contains("as a function with AVX512F passes it (in @muladd)"),
            "{}",
            stderr(&helper)
        );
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
    /// once.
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

    /// A direct call between functions of other vector features, over the
    /// callee signatures, positions and pairings that
    /// `scripts/measure_call_features.py` measured with the pinned Clang
    /// and GCC 14 (`tests/fixtures/lowering/call-features.matrix`): under
    /// the Clang identity bcc compiles exactly what Clang does; under GCC's,
    /// which compiles every one (with a `-Wpsabi` warning), bcc compiles
    /// each but where the vector would travel in other registers in the
    /// two functions, which it refuses by name (as a mixed-feature call, or
    /// as a vector a `target` attribute moves for another object); and
    /// never an internal error.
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
                    __attribute__((vector_size(64)));\n";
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
                | _ => "V64",
            };
            let target = format!("__attribute__((target(\"{feature}\"))) ");
            let callee = if pairing == "caller" {
                ""
            } else {
                target.as_str()
            };
            let caller = if pairing == "callee" {
                ""
            } else {
                target.as_str()
            };
            let text = if position == "parameter" {
                format!("{head}{callee}void f({ty} x);\n{caller}void g({ty} *p) {{ f(*p); }}\n")
            } else if signature == "void" {
                format!("{head}{callee}void f(int *o);\n{caller}void g(int *p) {{ f(p); }}\n")
            } else {
                format!("{head}{callee}{ty} f(void);\n{caller}void g({ty} *p) {{ *p = f(); }}\n")
            };
            for (identity, expected) in [("clang", clang), ("gcc", gcc)] {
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
                let compiled = if output.status.success() {
                    "ok"
                } else {
                    "refused"
                };
                // Clang compiles a 64-byte result from an AVX2 callee to a
                // caller without AVX with a `-Wpsabi` warning, and its build
                // returns wrong values: the callee returns it in YMM0 and
                // YMM1, the caller reads XMM0 to XMM3 (measured: `1 17748 0`
                // for `1 9 16`). bcc refuses it by name under Clang's rules;
                // GCC's return it in memory, as GCC compiles it.
                let clang_wrong = identity == "clang"
                    && (signature, position, feature, pairing)
                        == ("v64", "result", "avx2", "callee");
                if clang_wrong {
                    assert!(
                        errors.contains("between functions of which only one has AVX (AVX512F)"),
                        "{identity} {line}: {errors}"
                    );
                } else if identity == "clang" || compiled == expected {
                    assert_eq!(compiled, expected, "{identity} {line}: {errors}");
                } else {
                    assert!(
                        errors.contains("between functions of which only one has AVX (AVX512F)")
                            || errors.contains(
                                "a target attribute, or a -march= or -m option that bcc ignores, \
                                 changes how it travels"
                            ),
                        "{identity} {line}: {errors}"
                    );
                }
            }
            rows += 1;
        }
        assert_eq!(rows, 78);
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
