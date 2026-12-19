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
        // A helper only this unit calls keeps its vectors, result included,
        // in memory, as libsodium's Argon2 `muladd` needs.
        let helper = bcc(
            &["-mavx512f", "--backend=native", "-c", "-o", "-"],
            "#include <immintrin.h>\nstatic __m512i muladd(__m512i x, __m512i y) { return \
             _mm512_add_epi64(x, _mm512_mul_epu32(x, y)); }\nvoid fill(__m512i *s) { s[0] = \
             muladd(s[0], s[1]); }\n",
        );
        assert!(helper.status.success(), "{}", stderr(&helper));
    }
}
