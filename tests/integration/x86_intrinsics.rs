//! bcc's own x86 intrinsic headers (`src/headers/mmintrin.h` through
//! `smmintrin.h`, plain C over GNU vectors) against the host GCC's, which
//! compile to the instructions. `x86_intrinsics_sse2.c` covers MMX, SSE and
//! SSE2; `x86_intrinsics_sse4.c` SSE3 through SSE4.2 and needs a processor
//! with SSE4.2 to run GCC's build; `x86_intrinsics_programs.c` is typical
//! SSE2 code; `target_attribute.c` calls functions whose `target` attribute
//! turns on AVX2 and BMI2 where the processor has them. Each is built under
//! both identities,
//! interpreted and compiled through LLVM and the native back end, and must
//! print GCC's output. `x86_intrinsics_avx2.c` covers the AVX, AVX2, AES-NI
//! and PCLMULQDQ intrinsics whose builtins lowering expands, against both
//! GCC's and the pinned Clang's builds, `x86_named_instructions.c` the
//! named instructions in their SSE and VEX forms and `_xgetbv`, and
//! `x86_sqrt_conversions.c` the square roots and conversions to integers,
//! with `errno` and the exception flags, in every rounding mode,
//! `x86_lent_inline.c` user `always_inline` wrappers of SSE3–SSE4.2
//! intrinsics under an ignored `-march=haswell`,
//! `x86_sqrt_discarded_lanes.c` the flags of square roots whose lanes go
//! unused,
//! `avx_target_abi_callee.c` with
//! `avx_target_abi_caller.c` the vectors of functions whose `target`
//! attribute turns AVX on, linked with either compiler's half, as
//! `avx_target_variadic.c` does for a variadic one, and `avx_vector_abi.c`
//! the vectors of a unit built with `-mavx2` in every place the psABI
//! gives them, and `avx512_vector_abi.c` those of a unit built with
//! `-mavx512f`. `x86_wide_immediates.c` passes immediates that change value
//! when they convert to their builtin's parameter type. `x86_random.c`
//! draws numbers from RDRAND and RDSEED, `x86_cpu_queries.c` asks which
//! features the processor has in every way a program can, and
//! `x86_intrinsics_avx512.c` runs the AVX-512 family's intrinsics real
//! projects use.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        collections::BTreeMap,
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

    #[test]
    fn sse2_intrinsics_match_gcc() {
        check("x86_intrinsics_sse2.c", &[], &[]);
    }

    #[test]
    fn sse2_programs_match_gcc() {
        check("x86_intrinsics_programs.c", &[], &[]);
    }

    #[test]
    fn sse4_intrinsics_match_gcc() {
        check("x86_intrinsics_sse4.c", &["-msse4.2"], &[]);
    }

    /// Functions whose `target` attribute turns on AVX2 or BMI2, called when
    /// `__builtin_cpu_supports` finds the feature, at -O0 and -O2 and through
    /// the native back end, which writes baseline code for them. The
    /// interpreter, which has no `__builtin_cpu_supports`, takes the fast
    /// paths unasked.
    #[test]
    fn target_attribute_paths_match_gcc() {
        check("target_attribute.c", &[], &["-DALWAYS_FAST"]);
    }

    /// The AVX, AVX2, AES-NI and PCLMULQDQ intrinsics print what GCC's and
    /// the pinned Clang's builds print, through LLVM at -O0 and -O2 and
    /// through the native back end, with and without bcc's optimizer and as
    /// a direct object. The interpreter runs all but the approximate
    /// reciprocals, compared with references built without them. A
    /// processor without AVX2, AES, PCLMULQDQ or SSE4.2 prints "skip" in
    /// every build, and runs no interpreter comparison, whose reference
    /// could not run.
    #[test]
    fn avx2_intrinsics_match_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_intrinsics_avx2.c");
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        for (identity, compiler) in references {
            let expected = build_and_run(compiler, &source, &[]);
            let skipped = expected == "skip\n";
            let interpreted = ["-DALWAYS_FAST", "-DNO_APPROX"];
            for (defines, flags) in arms(&interpreted) {
                let interpreting = flags[0] == "--interpret";
                if interpreting && skipped {
                    continue;
                }
                let expected = if defines.is_empty() {
                    expected.clone()
                } else {
                    build_and_run(compiler, &source, defines)
                };
                let context = format!("{identity} {defines:?} {flags:?}");
                let stdout = run_arm(identity, &source, defines, flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// The AVX-512, VPCLMULQDQ, VAES, VNNI and AVX-VNNI intrinsics real
    /// projects use, with masked forms and masked accesses beside an
    /// unmapped page, print what the pinned Clang's and the host GCC's builds
    /// print, in every arm of [`arms`]; the interpreter's arms call them
    /// unasked and leave the page out. Without a processor feature they
    /// need, which `/proc/cpuinfo` lists, the test says so and checks
    /// nothing (`docs/design/avx512.md`).
    #[test]
    fn avx512_intrinsics_match_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let missing = missing_features(&[
            "avx512f",
            "avx512bw",
            "avx512vl",
            "avx512_vnni",
            "avx512_vpopcntdq",
            "vpclmulqdq",
            "vaes",
            "avx_vnni",
        ]);
        if skips_without_avx512(&missing, "the AVX-512 intrinsics") {
            return;
        }
        let source = fixture("x86_intrinsics_avx512.c");
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        for (identity, compiler) in references {
            let expected = build_and_run(compiler, &source, &[]);
            for (defines, flags) in arms(&["-DALWAYS_FAST", "-DNO_GUARD"]) {
                let expected = if defines.is_empty() {
                    expected.clone()
                } else {
                    build_and_run(compiler, &source, defines)
                };
                let context = format!("{identity} {defines:?} {flags:?}");
                let stdout = run_arm(identity, &source, defines, flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// The arms of [`arms`] this host runs a program with AVX-512 in: every
    /// one with AVX512F, BW and VL, else the interpreter's and the native
    /// back end's, whose code has no AVX-512 instruction.
    fn avx512_arms() -> Vec<&'static [&'static str]> {
        let hardware = !skips_without_avx512(
            &missing_features(&["avx512f", "avx512bw", "avx512vl", "avx512dq"]),
            "the LLVM arms",
        );
        arms(&[])
            .into_iter()
            .map(|(_, flags)| flags)
            .filter(|flags| hardware || flags[0] == "--interpret" || flags[0] == "--backend=native")
            .collect()
    }

    /// Whether an AVX-512 test leaves out `what` on a processor that lacks
    /// the features `missing`, saying so on stderr, which libtest shows only
    /// with `--nocapture`. With `BCC_REQUIRE_AVX512` set, as a run on an
    /// AVX-512 machine sets it to be sure the tests ran, a missing feature
    /// fails the test instead.
    fn skips_without_avx512(missing: &[&str], what: &str) -> bool {
        if missing.is_empty() {
            return false;
        }
        assert!(
            std::env::var_os("BCC_REQUIRE_AVX512").is_none(),
            "BCC_REQUIRE_AVX512 is set, but the processor lacks {missing:?} for {what}"
        );
        eprintln!("note: the processor lacks {missing:?}; skipping {what}");
        true
    }

    /// The flags of every AVX-512 family bcc's headers give.
    const AVX512_FLAGS: &[&str] = &[
        "-mavx512f",
        "-mavx512bw",
        "-mavx512vl",
        "-mavx512dq",
        "-mavx512cd",
        "-mavx512bitalg",
        "-mavx512vbmi",
        "-mavx512vbmi2",
        "-mavx512ifma",
        "-mavx512vnni",
        "-mavxvnni",
        "-mavx512vpopcntdq",
        "-mvpclmulqdq",
        "-mvaes",
        "-maes",
        "-mgfni",
        "-mpclmul",
    ];

    /// Each floating comparison's predicate signals as Intel's table says,
    /// at every width (bit 4 inverts it, `_CMP_FALSE_OS` and `_CMP_TRUE_US`
    /// included), a masked comparison raises nothing for the lanes its mask
    /// leaves out, and a macro intrinsic evaluates each operand once: the
    /// pinned Clang's output, recorded in `x86_avx512_compares.expected`
    /// and checked against Clang where the processor has AVX-512.
    #[test]
    fn avx512_comparisons_signal_and_evaluate_as_clang_does() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_avx512_compares.c");
        let expected = std::fs::read_to_string(fixture("x86_avx512_compares.expected")).unwrap();
        if missing_features(&["avx512f", "avx512vl"]).is_empty() {
            let clang = build_and_run(
                "target/llvm/bin/clang",
                &source,
                &["-mavx512f", "-mavx512vl", "-lm"],
            );
            assert_lines(&clang, &expected, "the pinned Clang");
        }
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for flags in avx512_arms() {
                let context = format!("{identity} {flags:?}");
                let features = ["-mavx512f", "-mavx512vl", "-lm"];
                let stdout = run_arm(identity, &source, &features, flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// A `static` function passing a 64-byte vector that a table its forward
    /// declaration fills calls passes it as its definition takes it, on every
    /// arm that runs AVX-512 code here but the native back end, which refuses
    /// the ZMM convention by name.
    #[test]
    fn avx512_forward_declared_tables_call_their_function() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("avx512_forward_table.c");
        for flags in avx512_arms()
            .into_iter()
            .filter(|flags| flags[0] != "--backend=native")
        {
            let context = format!("{flags:?}");
            let stdout = run_arm(
                "--compiler-identity=clang",
                &source,
                &["-mavx512f"],
                flags,
                &context,
            );
            assert_lines(&stdout, "5 10\n", &context);
        }
    }

    /// Every AVX-512 intrinsic, function or macro, evaluates each operand
    /// once, and every masked one raises no floating exception for the
    /// lanes its mask leaves out: the generated programs of
    /// `scripts/generate_avx512_headers.py`, which call each intrinsic.
    #[test]
    fn avx512_intrinsics_evaluate_once_and_mask_their_exceptions() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        for name in ["avx512_single_evaluation.c", "avx512_masked_flags.c"] {
            let source = fixture(name);
            // The interpreter does not model the flags of a fused
            // multiply-add, and refuses to test them.
            let flagged = name == "avx512_masked_flags.c";
            for flags in avx512_arms()
                .into_iter()
                .filter(|flags| !(flagged && flags[0] == "--interpret"))
            {
                let context = format!("{name} {flags:?}");
                let features = [AVX512_FLAGS, &["-lm"]].concat();
                let stdout = run_arm(
                    "--compiler-identity=clang",
                    &source,
                    &features,
                    flags,
                    &context,
                );
                assert!(
                    stdout.trim_end().ends_with(", 0 failures"),
                    "{context}: {stdout}"
                );
            }
        }
    }

    /// The AVX-512 operations bcc's headers compute in C (VGETEXP,
    /// VGETMANT, VRNDSCALE, VFIXUPIMM, VFPCLASS, the embedded-rounding and
    /// 64-bit conversions, the floating reductions, VFMADDSUB) give the
    /// hardware's values and MXCSR flags in every rounding mode, with
    /// denormals-are-zero and flush-to-zero off and on: the pinned Clang's
    /// output on an AVX-512 host, recorded in `avx512_exact.expected`, with
    /// the VFMADDSUB and VFMSUBADD instructions run as inline assembly. The
    /// native back end's code for them has no AVX-512 instruction, only AVX,
    /// FMA and SSE4.1 ones, so it checks the record on any host with those;
    /// the interpreter, which runs no MXCSR access, checks the values to
    /// nearest (`avx512_exact.values.expected`) everywhere; the LLVM arms
    /// and Clang itself run where the processor has AVX512F, VL and DQ. The
    /// optimizing arms build under `-frounding-math`, where the flags are
    /// observable; the direct object writer, which encodes no inline
    /// assembly, is left out.
    #[test]
    fn avx512_exact_operations_match_the_hardware() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("avx512_exact.c");
        let expected = std::fs::read_to_string(fixture("avx512_exact.expected")).unwrap();
        let values = std::fs::read_to_string(fixture("avx512_exact.values.expected")).unwrap();
        let features = ["-mavx512f", "-mavx512vl", "-mavx512dq"];
        let identities = ["--compiler-identity=clang", "--compiler-identity=gcc"];
        for identity in identities {
            let defines = [&features[..], &["-DVALUES_ONLY"]].concat();
            let flags = ["--interpret", "--opt=none"];
            let context = format!("{identity} {flags:?}");
            let stdout = run_arm(identity, &source, &defines, &flags, &context);
            assert_lines(&stdout, &values, &context);
        }
        let native: [&[&str]; 2] = [
            &["--backend=native"],
            &["--backend=native", "--opt=bcc", "-frounding-math"],
        ];
        let missing = missing_features(&["avx", "fma", "sse4_1"]);
        if missing.is_empty() {
            for identity in identities {
                for flags in native {
                    let context = format!("{identity} {flags:?}");
                    let Some(stdout) =
                        run_arm_without_avx512(identity, &source, &features, flags, &context)
                    else {
                        continue;
                    };
                    assert_lines(&stdout, &expected, &context);
                }
            }
        } else {
            eprintln!(
                "note: the processor lacks {missing:?}; skipping the exact operations' native arms"
            );
        }
        let missing = missing_features(&["avx512f", "avx512vl", "avx512dq"]);
        if skips_without_avx512(&missing, "the exact AVX-512 operations' LLVM arms") {
            return;
        }
        // Clang's build of VFMADDSUB and VFMSUBADD differs from the
        // instructions' with NaN operands; with REFERENCE the fixture runs
        // the instructions themselves.
        let reference = [&features[..], &["-DREFERENCE"]].concat();
        let clang = build_and_run("target/llvm/bin/clang", &source, &reference);
        assert_lines(&clang, &expected, "the pinned Clang");
        let llvm: [&[&str]; 2] = [&["-O0"], &["-O2", "-frounding-math"]];
        for identity in identities {
            for flags in llvm {
                let context = format!("{identity} {flags:?}");
                let stdout = run_arm(identity, &source, &features, flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// Each immediate bcc's AVX-512 headers mark as computing what Clang's
    /// instruction computes for an out-of-range value (the check's code
    /// plus 200, `EXACT_OUT_OF_RANGE` in `scripts/generate_avx512_headers.py`)
    /// gives, at raw values out of its range in a variable-length array
    /// bound of a cast type, where Clang 23 and bcc compile it, the pinned
    /// Clang's results on an AVX-512 host, recorded in
    /// `avx512_out_of_range_immediates.expected`. On every host the
    /// fixture's cases must name exactly the marked immediates, each at
    /// exactly the generated values, so a newly marked one needs its
    /// recorded cases. The arms that run the record sit behind an x86-64
    /// Linux GNU compile-time check: there the interpreter checks it, and
    /// the LLVM and native arms and Clang itself where the processor has
    /// AVX512F, VL and DQ; a skipped arm's note shows only with
    /// `--nocapture`.
    #[test]
    fn exact_out_of_range_immediates_match_clang() {
        let source = fixture("avx512_out_of_range_immediates.c");
        let text = std::fs::read_to_string(&source).unwrap();
        let mut values: BTreeMap<(String, String), Vec<i64>> = BTreeMap::new();
        for line in text.lines() {
            let Some(case) = line.trim_start().strip_prefix("CASE(") else {
                continue;
            };
            let mut arguments = case.split(", ");
            let (Some(name), Some(parameter), Some(value)) =
                (arguments.next(), arguments.next(), arguments.next())
            else {
                continue;
            };
            let value = if value == "(-2147483647 - 1)" {
                i64::from(i32::MIN)
            } else {
                value.parse().unwrap()
            };
            values
                .entry((name.to_owned(), parameter.to_owned()))
                .or_default()
                .push(value);
        }
        assert_eq!(
            values.keys().cloned().collect::<Vec<_>>(),
            exact_header_immediates(),
            "the fixture's cases and the immediates the headers mark exact"
        );
        for ((name, parameter), mut found) in values {
            found.sort_unstable();
            assert_eq!(
                found,
                out_of_range_values(&found),
                "the values of {name}'s {parameter}"
            );
        }
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let expected =
            std::fs::read_to_string(fixture("avx512_out_of_range_immediates.expected")).unwrap();
        let features = ["-mavx512f", "-mavx512vl", "-mavx512dq"];
        let identity = "--compiler-identity=clang";
        let flags = ["--interpret", "--opt=none"];
        let stdout = run_arm(identity, &source, &features, &flags, "the interpreter");
        assert_lines(&stdout, &expected, "the interpreter");
        let missing = missing_features(&["avx512f", "avx512vl", "avx512dq"]);
        if skips_without_avx512(&missing, "the out-of-range immediates' compiled arms") {
            return;
        }
        let clang = build_and_run("target/llvm/bin/clang", &source, &features);
        assert_lines(&clang, &expected, "the pinned Clang");
        let compiled: [&[&str]; 5] = [
            &["-O0"],
            &["-O2"],
            &["-O2", "--opt=bcc"],
            &["--backend=native"],
            &["--backend=native", "-O2"],
        ];
        for flags in compiled {
            let context = format!("{flags:?}");
            let stdout = run_arm(identity, &source, &features, flags, &context);
            assert_lines(&stdout, &expected, &context);
        }
    }

    /// The values the fixture gives an immediate of `w` bits, sorted:
    /// `2^w` to `2^w + 2`, 255 to 257, 300, 511, 1000, -1, `INT_MAX` and
    /// `INT_MIN`. `w` is read from the smallest positive value `found`
    /// holds, which is `2^w` below 8 bits and 255 at 8.
    fn out_of_range_values(found: &[i64]) -> Vec<i64> {
        let smallest = found.iter().copied().filter(|&value| value > 0).min();
        let limit = match smallest {
            | Some(255) => 256,
            | Some(value) if value.count_ones() == 1 && value < 256 => value,
            | _ => panic!("no out-of-range bound in {found:?}"),
        };
        let mut values = vec![
            limit,
            limit + 1,
            limit + 2,
            255,
            256,
            257,
            300,
            511,
            1000,
            -1,
            i64::from(i32::MAX),
            i64::from(i32::MIN),
        ];
        values.sort_unstable();
        values.dedup();
        values
    }

    /// The (macro, parameter) pairs whose immediate check bcc's headers
    /// mark exact: `__bcc_builtin_ia32_immediate((P), C, G)` with `C` of
    /// 200 or more, in the macro `#define` names.
    fn exact_header_immediates() -> Vec<(String, String)> {
        let headers = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/headers");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(headers).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "h") {
                continue;
            }
            let mut name = String::new();
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                if let Some(define) = line.strip_prefix("#define ") {
                    name = define
                        .split(['(', ' '])
                        .next()
                        .unwrap_or_default()
                        .to_owned();
                }
                for check in line.split("__bcc_builtin_ia32_immediate((").skip(1) {
                    let (parameter, rest) = check.split_once("), ").unwrap();
                    let code: u32 = rest.split(',').next().unwrap().trim().parse().unwrap();
                    if code >= 200 {
                        found.push((name.clone(), parameter.to_owned()));
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// Under MXCSR's denormals-are-zero bit a denormal is zero to `getexp`,
    /// `getmant` (whose `_MM_MANT_SIGN_nan` then gives -1, not the NaN),
    /// `roundscale`, `fpclass`, the embedded-rounding conversions and the
    /// max reduction, at plain -O2 too, where no `FENV_ACCESS` keeps the
    /// compiler from folding a constant denormal's arithmetic, or from
    /// turning a bit test into a floating comparison: the hardware's
    /// values, for a denormal read at run time and one known at compile
    /// time. The native back end's code holds no AVX-512 instruction, so
    /// its arms run where the processor has AVX, FMA and SSE4.1; the LLVM
    /// arms need AVX512F and DQ.
    #[test]
    fn avx512_denormals_are_zero_at_every_optimization_level() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let missing = missing_features(&["avx", "fma", "sse4_1"]);
        if !missing.is_empty() {
            eprintln!(
                "note: the processor lacks {missing:?}; skipping the denormals-are-zero test"
            );
            return;
        }
        let source = temporary("avx512_daz.c");
        std::fs::write(
            &source,
            r#"#include <immintrin.h>
#include <stdio.h>
#include <string.h>
static volatile unsigned DEN = 0x00400000u;
static unsigned bits(const __m512 *v) { unsigned u; memcpy(&u, v, 4); return u; }
static void row(int daz, float d) {
  __m512 a = _mm512_set1_ps(d), m = _mm512_set1_ps(-d);
  _mm_setcsr(0x1f80u | (daz ? 0x40u : 0));
  __m512 r[3] = {_mm512_getexp_ps(a), _mm512_getmant_ps(m, 0, _MM_MANT_SIGN_nan),
                 _mm512_roundscale_ps(a, 0x42)};
  unsigned ge = bits(&r[0]), gm = bits(&r[1]), rs = bits(&r[2]);
  unsigned fc = _mm512_fpclass_ps_mask(a, 0x20) & 1;
  __m512i cr = _mm512_cvt_roundps_epi32(m, _MM_FROUND_TO_NEG_INF | _MM_FROUND_NO_EXC);
  int cri; memcpy(&cri, &cr, 4);
  float mx = _mm512_reduce_max_ps(_mm512_mask_blend_ps(1, _mm512_set1_ps(-1.0f), m));
  unsigned mxb; memcpy(&mxb, &mx, 4);
  _mm_setcsr(0x1f80u);
  printf("%d %08x %08x %08x %u %d %08x\n", daz, ge, gm, rs, fc, cri, mxb);
}
int main(void) {
  unsigned t = DEN; float d, c;
  memcpy(&d, &t, 4);
  t = 0x00400000u; memcpy(&c, &t, 4);
  for (int daz = 0; daz < 2; daz++) {
    row(daz, d);
    row(daz, c);
  }
  return 0;
}
"#,
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let expected = "0 c2fe0000 ffc00000 3d800000 1 -1 80400000\n0 c2fe0000 ffc00000 3d800000 \
                        1 -1 80400000\n1 ff800000 bf800000 00000000 0 0 80000000\n1 ff800000 \
                        bf800000 00000000 0 0 80000000\n";
        let features = ["-mavx512f", "-mavx512dq"];
        let mut arms: Vec<&[&str]> =
            vec![&["--backend=native"], &["--backend=native", "--opt=bcc"]];
        let missing = missing_features(&["avx512f", "avx512dq"]);
        if !skips_without_avx512(&missing, "the denormals-are-zero test's LLVM arms") {
            arms.extend([&["-O0"][..], &["-O2"], &["-O2", "--opt=bcc"]]);
        }
        for flags in arms {
            let context = format!("{flags:?}");
            let identity = "--compiler-identity=clang";
            let stdout = if flags[0] == "--backend=native" {
                run_arm_without_avx512(identity, source, &features, flags, &context)
            } else {
                Some(run_arm(identity, source, &features, flags, &context))
            };
            let Some(stdout) = stdout else {
                continue;
            };
            assert_lines(&stdout, expected, &context);
        }
    }

    /// VMAXPS and VMINPS and their `pd` forms raise the invalid exception
    /// for a quiet NaN operand as well as a signaling one, at 256 bits as at
    /// 128 (`__builtin_ia32_maxps256`, which `_mm512_max_ps` uses too). The
    /// 512-bit forms run where the processor has AVX512F.
    #[test]
    fn wide_maxima_and_minima_signal_on_quiet_nans() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let missing = missing_features(&["avx"]);
        if !missing.is_empty() {
            eprintln!("note: the processor lacks {missing:?}; skipping the wide maxima and minima");
            return;
        }
        let source = temporary("wide_max_nan.c");
        std::fs::write(
            &source,
            r#"#include <immintrin.h>
#include <stdio.h>
#include <string.h>
#pragma STDC FENV_ACCESS ON
static volatile unsigned bits = 0x7fc00000u;
#define INVALID(expr) (_mm_setcsr(0x1F80), (void)(expr), _mm_getcsr() & 1)
int main(void) {
  unsigned b = bits;
  float q;
  memcpy(&q, &b, 4);
  volatile __m256 r;
  volatile __m256d s;
  __m256 n = _mm256_set1_ps(q), one = _mm256_set1_ps(1);
  __m256d nd = _mm256_set1_pd(q), oned = _mm256_set1_pd(1);
  printf("%u %u %u %u", INVALID(r = _mm256_max_ps(n, one)), INVALID(r = _mm256_min_ps(one, n)),
         INVALID(s = _mm256_max_pd(nd, oned)), INVALID(s = _mm256_min_pd(oned, nd)));
#ifdef WIDE
  volatile __m512 t;
  printf(" %u %u", INVALID(t = _mm512_max_ps(_mm512_set1_ps(q), _mm512_set1_ps(1))),
         INVALID(t = _mm512_min_ps(_mm512_set1_ps(1), _mm512_set1_ps(q))));
#endif
  printf("\n");
  return 0;
}
"#,
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let wide = !skips_without_avx512(
            &missing_features(&["avx512f"]),
            "the 512-bit maxima and minima",
        );
        let (features, expected): (&[&str], &str) = if wide {
            (&["-mavx512f", "-DWIDE"], "1 1 1 1 1 1\n")
        } else {
            (&["-mavx"], "1 1 1 1\n")
        };
        for flags in [
            &["-O0"][..],
            &["-O2", "-frounding-math"],
            &["--backend=native"],
        ] {
            let context = format!("{flags:?}");
            let stdout = run_arm(
                "--compiler-identity=clang",
                source,
                features,
                flags,
                &context,
            );
            assert_lines(&stdout, expected, &context);
        }
    }

    /// Under `FENV_ACCESS`, an FMA intrinsic of constants whose exact result
    /// is a zero, like `0 * 0.75 - 0`, gives `-0` rounding downward at -O2
    /// too, at every width and in the scalar forms: LLVM's code generation
    /// folded the constrained `fma` to `+0`, the result to nearest. The
    /// 512-bit forms run where the processor has AVX512F.
    #[test]
    fn dynamic_rounding_fmas_of_constants_round_downward() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let missing = missing_features(&["avx", "avx2", "fma"]);
        if !missing.is_empty() {
            eprintln!("note: the processor lacks {missing:?}; skipping the FMA rounding test");
            return;
        }
        let source = temporary("fma_constants.c");
        std::fs::write(
            &source,
            r#"#include <immintrin.h>
#include <stdio.h>
#include <string.h>
#pragma STDC FENV_ACCESS ON
static unsigned long long low(const void *p, unsigned n) {
  unsigned long long u = 0;
  memcpy(&u, p, n);
  return u;
}
int main(void) {
  _mm_setcsr(0x1F80 | 1 << 13);
  __m128 a = _mm_fmsub_ps(_mm_set1_ps(0), _mm_set1_ps(0.75f), _mm_set1_ps(0));
  __m256 b = _mm256_fmaddsub_ps(_mm256_set1_ps(0), _mm256_set1_ps(0.75f), _mm256_set1_ps(0));
  __m128 c = _mm_fmsub_ss(_mm_set1_ps(0), _mm_set1_ps(0.75f), _mm_set1_ps(0));
  __m128d d = _mm_fmsub_sd(_mm_set1_pd(0), _mm_set1_pd(0.75), _mm_set1_pd(0));
#ifdef WIDE
  __m512 e = _mm512_fmaddsub_ps(_mm512_set1_ps(0), _mm512_set1_ps(0.75f), _mm512_set1_ps(0));
  __m512 f = _mm512_fmsub_ps(_mm512_set1_ps(0), _mm512_set1_ps(0.75f), _mm512_set1_ps(0));
#endif
  _mm_setcsr(0x1F80);
  printf("%llx %llx %llx %llx\n", low(&a, 4), low(&b, 4), low(&c, 4), low(&d, 8));
#ifdef WIDE
  printf("%llx %llx\n", low(&e, 4), low(&f, 4));
#endif
  return 0;
}
"#,
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let wide = !skips_without_avx512(
            &missing_features(&["avx512f"]),
            "the 512-bit FMAs of constants",
        );
        let mut expected = String::from("80000000 80000000 80000000 8000000000000000\n");
        let mut features = vec!["-mfma", "-mavx2"];
        if wide {
            expected.push_str("80000000 80000000\n");
            features.extend(["-mavx512f", "-DWIDE"]);
        }
        for flags in [
            &["-O0"][..],
            &["-O2"],
            &["-O2", "-frounding-math", "--opt=bcc"],
        ] {
            let context = format!("{flags:?}");
            let stdout = run_arm(
                "--compiler-identity=clang",
                source,
                &features,
                flags,
                &context,
            );
            assert_lines(&stdout, &expected, &context);
        }
    }

    /// The named instructions in their SSE and VEX forms, and `_xgetbv`,
    /// print what GCC's and the pinned Clang's builds print, in every arm
    /// of [`arms`]. Without a processor feature they need, which
    /// `/proc/cpuinfo` lists, the test says so and checks nothing.
    #[test]
    fn named_instructions_match_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let missing = missing_features(&["aes", "pclmulqdq", "sse4_2", "avx", "xsave"]);
        if !missing.is_empty() {
            eprintln!("note: the processor lacks {missing:?}; skipping the named instructions");
            return;
        }
        let source = fixture("x86_named_instructions.c");
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        for (identity, compiler) in references {
            let expected = build_and_run(compiler, &source, &[]);
            for (defines, flags) in arms(&["-DALWAYS_FAST"]) {
                let context = format!("{identity} {defines:?} {flags:?}");
                let stdout = run_arm(identity, &source, defines, flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// The SSE and SSE2 square roots and conversions to integers over
    /// special inputs in every rounding mode print what GCC's and the
    /// pinned Clang's builds print: the result's bits, `errno`, which stays
    /// 0 for a negative square root, and `FE_INVALID` and `FE_INEXACT`. The
    /// interpreter, which models neither another rounding mode nor the
    /// flags, runs the program with `NO_FENV`, against references built
    /// so.
    #[test]
    fn sqrt_and_conversions_match_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_sqrt_conversions.c");
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        let interpreted = ["-DNO_FENV"];
        for (identity, compiler) in references {
            let expected = build_and_run(compiler, &source, &["-lm"]);
            assert!(
                !expected.contains(" e33 "),
                "{compiler} set errno:\n{expected}"
            );
            for (defines, flags) in arms(&interpreted) {
                let expected = if defines.is_empty() {
                    expected.clone()
                } else {
                    build_and_run(compiler, &source, &[defines, &["-lm"]].concat())
                };
                let flags = if flags[0] == "--interpret" {
                    flags.to_vec()
                } else {
                    [flags, &["-lm"]].concat()
                };
                let context = format!("{identity} {defines:?} {flags:?}");
                let stdout = run_arm(identity, &source, defines, &flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// Each SSE square root raises `FE_INVALID` for a negative lane the
    /// program never reads, on LLVM and the native back end at -O0 and
    /// -O2, under both identities, as the pinned Clang's build does, where
    /// LLVM would delete an `llvm.sqrt` with its unused lanes. Under GCC's
    /// `-fsignaling-nans` a discarded `_mm_cvtps_epi32` and a generic
    /// square root keep the flag too.
    #[test]
    fn discarded_square_root_lanes_raise_their_exceptions() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_sqrt_discarded_lanes.c");
        let expected = "sqrt_ps 2 1\nsqrt_pd 2 1\nsqrt_ss 2 1\nsqrt_sd 2 1\n";
        let clang = build_and_run("target/llvm/bin/clang", &source, &["-lm"]);
        assert_eq!(clang, expected, "the pinned Clang");
        let signaling = format!("{expected}cvtps2dq 0 1\nelementwise 2 1\n");
        let arms: [(&str, &[&str], &str); 3] = [
            ("--compiler-identity=clang", &[], expected),
            ("--compiler-identity=gcc", &[], expected),
            (
                "--compiler-identity=gcc",
                &["-fsignaling-nans", "-DSIGNALING"],
                &signaling,
            ),
        ];
        for (identity, extra, expected) in arms {
            for backend in ["--backend=llvm", "--backend=native"] {
                for level in ["-O0", "-O2"] {
                    let flags = [extra, &[backend, level, "-lm"]].concat();
                    let context = format!("{identity} {flags:?}");
                    let stdout = run_arm(identity, &source, &[], &flags, &context);
                    assert_lines(&stdout, expected, &context);
                }
            }
        }
    }

    /// The native back end emits `_mm_sqrt_ps`, `_mm256_sqrt_ps` (and its
    /// `double` form) and `_mm_cvtps_epi32` as one instruction each, with no
    /// call and no other square root or conversion, and splits a 32-byte
    /// square root in a function without AVX into two `sqrtps`.
    /// Freestanding, so the headers need no C library.
    #[test]
    fn native_square_roots_and_conversions_are_one_instruction() {
        let source = temporary("one-instruction.c");
        std::fs::write(
            &source,
            concat!(
                "#include <immintrin.h>\n",
                "__m128 root(__m128 a) { return _mm_sqrt_ps(a); }\n",
                "__m128i convert(__m128 a) { return _mm_cvtps_epi32(a); }\n",
                "__attribute__((target(\"avx\"))) void wide(__m256 *a) { *a = _mm256_sqrt_ps(*a); \
                 }\n",
                "__attribute__((target(\"avx\"))) void wide_pd(__m256d *a) { *a = \
                 _mm256_sqrt_pd(*a); }\n",
                "typedef float v8 __attribute__((vector_size(32)));\n",
                "void halves(v8 *a) { *a = __builtin_elementwise_sqrt(*a); }\n",
            ),
        )
        .unwrap();
        let source = source.to_str().unwrap();
        for level in ["-O0", "-O2"] {
            let output = bcc(&[
                "-ffreestanding",
                "--backend=native",
                level,
                "-S",
                "-o",
                "-",
                source,
            ]);
            assert!(output.status.success(), "{level}: {}", text(&output.stderr));
            let assembly = text(&output.stdout);
            // -O0 calls the header's intrinsic, whose body holds the
            // instruction; -O2 inlines it (and keeps its definition).
            for (function, intrinsic, instruction) in [
                ("root", "_mm_sqrt_ps", "sqrtps\t%xmm"),
                ("convert", "_mm_cvtps_epi32", "cvtps2dq\t%xmm"),
                ("wide", "_mm256_sqrt_ps", "vsqrtps\t%ymm"),
                ("wide_pd", "_mm256_sqrt_pd", "vsqrtpd\t%ymm"),
            ] {
                let mut lines = function_lines(&assembly, function);
                if calls(&lines) > 0 {
                    assert_eq!(calls(&lines), 1, "{level} {function}:\n{assembly}");
                    assert!(
                        lines
                            .iter()
                            .any(|line| line.ends_with(&format!("\t{intrinsic}"))),
                        "{level} {function}:\n{assembly}"
                    );
                    lines = function_lines(&assembly, intrinsic);
                }
                let mnemonic = instruction.split('\t').next().unwrap();
                assert_eq!(
                    mnemonics(&lines),
                    [mnemonic],
                    "{level} {function}:\n{assembly}"
                );
                assert_eq!(calls(&lines), 0, "{level} {function}:\n{assembly}");
                assert!(
                    lines
                        .iter()
                        .any(|line| line.trim_start().starts_with(instruction)),
                    "{level} {function}:\n{assembly}"
                );
            }
            let halves = function_lines(&assembly, "halves");
            assert_eq!(mnemonics(&halves), ["sqrtps"; 2], "{level}:\n{assembly}");
            assert_eq!(calls(&halves), 0, "{level}:\n{assembly}");
        }
        std::fs::remove_file(source).unwrap();
    }

    /// At -O2 outside `-fsignaling-nans`, LLVM folds an SSE square root whose
    /// rooted lanes are constant, non-negative and not NaN, as it folded
    /// `sqrtf` of such a constant before the headers took the instruction,
    /// and keeps the instruction for a negative or NaN lane, a variable
    /// operand, a constant lane beside a variable one (which GCC roots at
    /// run time too), at -O0 and under `-fsignaling-nans`.
    #[test]
    fn llvm_folds_square_roots_of_nonnegative_constants() {
        let source = temporary("constant-roots.c");
        std::fs::write(
            &source,
            concat!(
                "#include <emmintrin.h>\n",
                "__m128 exact(void) { return _mm_sqrt_ps(_mm_set1_ps(4)); }\n",
                "__m128 inexact(void) { return _mm_sqrt_ps(_mm_set1_ps(2)); }\n",
                "__m128d pd(void) { return _mm_sqrt_pd(_mm_set_pd(-0.0, 1e300)); }\n",
                "__m128 ss(__m128 a) { return _mm_sqrt_ss(_mm_move_ss(a, _mm_set_ss(9))); }\n",
                "__m128d sd(__m128d a) { return _mm_sqrt_sd(a, _mm_set_sd(2)); }\n",
                "__m128 negative(void) { return _mm_sqrt_ps(_mm_set_ps(4, 4, 4, -1)); }\n",
                "__m128 not_a_number(void) { return _mm_sqrt_ps(_mm_set_ps(4, 4, 4, \
                 __builtin_nanf(\"\"))); }\n",
                "__m128 ss_negative(__m128 a) { return _mm_sqrt_ss(_mm_move_ss(a, \
                 _mm_set_ss(-9))); }\n",
                "__m128 variable(__m128 a) { return _mm_sqrt_ps(a); }\n",
                "__m128d mixed(double x) { return _mm_sqrt_pd(_mm_set_pd(x, 2)); }\n",
            ),
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let folded = ["exact", "inexact", "pd", "ss", "sd"];
        let kept = [
            "negative",
            "not_a_number",
            "ss_negative",
            "variable",
            "mixed",
        ];
        for flags in [
            &["-O2"][..],
            &["-O2", "-mavx"],
            &["-O0"],
            &["-O2", "--compiler-identity=gcc", "-fsignaling-nans"],
        ] {
            let mut args = vec!["-ffreestanding", "--backend=llvm", "-S", "-o", "-", source];
            args.extend_from_slice(flags);
            let output = bcc(&args);
            assert!(
                output.status.success(),
                "{flags:?}: {}",
                text(&output.stderr)
            );
            let assembly = text(&output.stdout);
            let folds = flags == ["-O2"] || flags == ["-O2", "-mavx"];
            for function in folded.iter().chain(&kept) {
                let lines = function_lines(&assembly, function);
                let expected = usize::from(!folds || kept.contains(function));
                assert_eq!(
                    mnemonics(&lines).len(),
                    expected,
                    "{flags:?} {function}:\n{assembly}"
                );
                assert_eq!(calls(&lines), 0, "{flags:?} {function}:\n{assembly}");
            }
        }
        std::fs::remove_file(source).unwrap();
    }

    /// A C function may claim the name a square-root helper of the LLVM
    /// back end asks for: it keeps its symbol and its body, with and
    /// without a square root in its unit, at -O0 and -O2, with and without
    /// AVX and under `-fsignaling-nans`, and LLVM names the helper anew.
    #[test]
    fn square_root_helpers_leave_user_symbols_alone() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = temporary("helper-names.c");
        std::fs::write(
            &source,
            concat!(
                "#include <stdio.h>\n",
                "#ifdef ROOT\n",
                "#include <xmmintrin.h>\n",
                "#endif\n",
                "int f(int x) __asm__(\"__bcc_sqrtps\");\n",
                "int f(int x) { return x + 5; }\n",
                "int g(int x) __asm__(\"__bcc_vsqrtps\");\n",
                "int g(int x) { return x * 3; }\n",
                "static int h(int x) __asm__(\".L__bcc_sqrtps\");\n",
                "static int h(int x) { return x - 1; }\n",
                "static int k(int x) __asm__(\".L__bcc_vsqrtps\");\n",
                "static int k(int x) { return x - 2; }\n",
                "int main(void) {\n",
                "#ifdef ROOT\n",
                "    volatile float nine = 9;\n",
                "    printf(\"%g\\n\", _mm_cvtss_f32(_mm_sqrt_ps(_mm_set1_ps(nine))));\n",
                "#endif\n",
                "    printf(\"%d %d %d %d\\n\", f(1), g(2), h(5), k(5));\n",
                "}\n",
            ),
        )
        .unwrap();
        let source = source.to_str().unwrap();
        // `--llvm-codegen-only` keeps the helpers out of line, where a
        // private one would be written `.L__bcc_sqrtps` beside `h`.
        for signaling in [&[][..], &["-fsignaling-nans"], &["--llvm-codegen-only"]] {
            for level in ["-O0", "-O2"] {
                for (define, avx) in [("-UROOT", ""), ("-DROOT", ""), ("-DROOT", "-mavx")] {
                    let mut args = vec!["--backend=llvm", level, define];
                    args.extend_from_slice(signaling);
                    args.extend(Some(avx).filter(|avx| !avx.is_empty()));
                    let context = format!("{args:?}");
                    let assembly = bcc(&[
                        &["--compiler-identity=gcc"][..],
                        &args,
                        &["-S", "-o", "-", source],
                    ]
                    .concat());
                    assert!(
                        assembly.status.success(),
                        "{context}: {}",
                        text(&assembly.stderr)
                    );
                    let assembly = text(&assembly.stdout);
                    for name in ["__bcc_sqrtps", "__bcc_vsqrtps"] {
                        assert!(
                            assembly.contains(&format!(".globl\t{name}\n")),
                            "{context} {name}:\n{assembly}"
                        );
                        let lines = function_lines(&assembly, name);
                        assert!(
                            mnemonics(&lines).is_empty(),
                            "{context} {name}:\n{assembly}"
                        );
                    }
                    if avx.is_empty() {
                        let expected = if define == "-DROOT" {
                            "3\n6 6 4 3\n"
                        } else {
                            "6 6 4 3\n"
                        };
                        let stdout =
                            run_arm("--compiler-identity=gcc", source, &[], &args, &context);
                        assert_lines(&stdout, expected, &context);
                    }
                }
            }
        }
        std::fs::remove_file(source).unwrap();
    }

    /// `__has_builtin` reports GCC's square roots only under the GCC
    /// identity on an x86 target, as GCC 14 and Clang 23 answer, and never
    /// the spellings bcc's headers call them by.
    #[test]
    fn square_root_builtin_queries_answer_as_gcc_and_clang() {
        let source = temporary("sqrt-queries.c");
        std::fs::write(
            &source,
            concat!(
                "__has_builtin(__builtin_ia32_sqrtps) __has_builtin(__builtin_ia32_sqrtpd) ",
                "__has_builtin(__builtin_ia32_sqrtss) __has_builtin(__builtin_ia32_sqrtsd) ",
                "__has_builtin(__bcc_builtin_ia32_sqrtps) \
                 __has_builtin(__bcc_builtin_ia32_sqrtsd)\n",
            ),
        )
        .unwrap();
        let source = source.to_str().unwrap();
        for identity in ["gcc", "clang", "clang-cl", "msvc", "tcc"] {
            for target in [
                "x86_64-unknown-linux-gnu",
                "x86_64-pc-windows-msvc",
                "wasm32-unknown-unknown",
            ] {
                let output = bcc(&[
                    &format!("--compiler-identity={identity}"),
                    &format!("--target={target}"),
                    "-ffreestanding",
                    "-E",
                    "-P",
                    source,
                ]);
                assert!(
                    output.status.success(),
                    "{identity} {target}: {}",
                    text(&output.stderr)
                );
                let gcc = if identity == "gcc" && target.starts_with("x86_64") {
                    "1"
                } else {
                    "0"
                };
                assert_eq!(
                    text(&output.stdout).split_whitespace().collect::<Vec<_>>(),
                    [gcc, gcc, gcc, gcc, "0", "0"],
                    "{identity} {target}"
                );
            }
        }
        std::fs::remove_file(source).unwrap();
    }

    /// The square root and conversion mnemonics among `lines`.
    fn mnemonics<'a>(lines: &[&'a str]) -> Vec<&'a str> {
        lines
            .iter()
            .filter_map(|line| line.split_whitespace().next())
            .filter(|mnemonic| mnemonic.contains("sqrt") || mnemonic.contains("cvt"))
            .collect()
    }

    /// The number of calls among `lines`.
    fn calls(lines: &[&str]) -> usize {
        lines
            .iter()
            .filter(|line| line.trim_start().starts_with("call"))
            .count()
    }

    /// The lines of the function `name` in `assembly`, after its label up
    /// to its `.size` directive.
    fn function_lines<'a>(assembly: &'a str, name: &str) -> Vec<&'a str> {
        let label = format!("{name}:");
        let mut lines = assembly.lines().skip_while(|line| *line != label);
        assert!(lines.next().is_some(), "no function {name}:\n{assembly}");
        lines
            .take_while(|line| !line.trim_start().starts_with(".size"))
            .collect()
    }

    /// The BMI, BMI2 and LZCNT intrinsics, built with `-mbmi -mbmi2
    /// -mlzcnt`, print what GCC's and the pinned Clang's builds print, which
    /// run the instructions, in every arm of [`arms`]: zero operands, BEXTR
    /// fields and BZHI indexes past the operand's width, and any PDEP or
    /// PEXT mask. Without a processor feature they need (`abm` is LZCNT),
    /// the test says so and checks nothing.
    #[test]
    fn bmi_and_lzcnt_intrinsics_match_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let missing = missing_features(&["bmi1", "bmi2", "abm"]);
        if !missing.is_empty() {
            eprintln!("note: the processor lacks {missing:?}; skipping BMI and LZCNT");
            return;
        }
        let source = fixture("x86_bmi_lzcnt.c");
        let features = ["-mbmi", "-mbmi2", "-mlzcnt"];
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        for (identity, compiler) in references {
            let expected = build_and_run(compiler, &source, &features);
            for (_, flags) in arms(&[]) {
                let context = format!("{identity} {flags:?}");
                let stdout = run_arm(identity, &source, &features, flags, &context);
                assert_lines(&stdout, &expected, &context);
            }
        }
    }

    /// Where each identity offers the BMI, BMI2 and LZCNT intrinsics, as
    /// GCC 14 and Clang 23 do: Clang lets any caller count leading and
    /// trailing zeros, and GCC needs each feature for every function, from
    /// `-m` or a `target` attribute; only Clang has `_mm_tzcnt_*`, and only
    /// GCC's <x86gprintrin.h> declares them. The MSVC identities take the
    /// headers, and leave `__lzcnt16` and `__lzcnt64` to the MSVC
    /// intrinsics. Freestanding, as
    /// [`immediates_and_m64_follow_each_identity`] is.
    #[test]
    fn bmi_and_lzcnt_follow_each_identity() {
        // The MSVC target with `-fms-extensions` predefines `_MSC_VER`.
        const MSVC: &str = "--target=x86_64-pc-windows-msvc";
        const EXTENSIONS: &str = "-fms-extensions";
        const MSVC_CALL: &str = "-DCALL=_tzcnt_u64(a) + _lzcnt_u64(a) + __lzcnt32(a)";
        let source = temporary("bmi.c");
        std::fs::write(
            &source,
            r#"#include HEADER
#if defined(__clang__) && !defined(_MSC_VER)
unsigned long long relaxed(unsigned long long a) {
  return _tzcnt_u64(a) + __tzcnt_u16(a) + _tzcnt_u32(a) + _mm_tzcnt_32(a) +
         _mm_tzcnt_64(a) + _lzcnt_u32(a) + __lzcnt32(a) + _lzcnt_u64(a) +
         __lzcnt16(a) + __lzcnt64(a);
}
#endif
#ifdef CALL
unsigned long long f(unsigned long long a, unsigned long long b) {
  unsigned long long high;
  (void)high;
  return CALL;
}
#endif
#if !defined(_MSC_VER) || defined(__clang__)
__attribute__((target("bmi,bmi2,lzcnt"))) unsigned long long
g(unsigned long long a, unsigned long long b) {
  unsigned long long high;
  return _tzcnt_u64(a) + _blsr_u64(a) + _bextr_u64(a, 1, 2) + _bzhi_u64(a, 3) +
         _pdep_u64(a, b) + _pext_u64(a, b) + _mulx_u64(a, b, &high) +
         _lzcnt_u64(a) + __lzcnt32(a);
}
#endif
#if defined(_MSC_VER) && !defined(__clang__)
/* cl declares no `_mm_tzcnt_32`, so a program may define its own. */
static int _mm_tzcnt_32(unsigned x) { return x != 0; }
static long long _mm_tzcnt_64(unsigned long long x) { return x != 0; }
#endif
#if defined(_MSC_VER) && (defined(__lzcnt16) || defined(__lzcnt64))
#error "MSVC's __lzcnt family is not a macro"
#endif
"#,
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let object = temporary("bmi.o");
        let object = object.to_str().unwrap();
        let gcc_refusal = |name: &str| {
            format!(
                "inlining failed in call to 'always_inline' '{name}': target specific option \
                 mismatch"
            )
        };
        let clang_refusal = |name: &str, feature: &str| {
            format!(
                "always_inline function '{name}' requires target feature '{feature}', but would \
                 be inlined into function 'f' that is compiled without support for '{feature}'"
            )
        };
        let cases: [(&str, &str, &[&str], Option<String>); 20] = [
            ("gcc", "immintrin.h", &[], None),
            ("gcc", "x86gprintrin.h", &[], None),
            (
                "gcc",
                "immintrin.h",
                &["-DCALL=_tzcnt_u64(a)"],
                Some(gcc_refusal("_tzcnt_u64")),
            ),
            (
                "gcc",
                "immintrin.h",
                &["-DCALL=__lzcnt16(a)"],
                Some(gcc_refusal("__lzcnt16")),
            ),
            (
                "gcc",
                "immintrin.h",
                &["-DCALL=_pext_u64(a, b)"],
                Some(gcc_refusal("_pext_u64")),
            ),
            (
                "gcc",
                "immintrin.h",
                &["-mbmi", "-DCALL=_tzcnt_u64(a) + __andn_u64(a, b)"],
                None,
            ),
            (
                "gcc",
                "x86gprintrin.h",
                &["-mbmi2", "-DCALL=_mulx_u64(a, b, &high)"],
                None,
            ),
            (
                "gcc",
                "immintrin.h",
                &["-mlzcnt", "-DCALL=__lzcnt16(a) + __lzcnt64(a)"],
                None,
            ),
            (
                "gcc",
                "immintrin.h",
                &["-mbmi", "-DCALL=_mm_tzcnt_64(a)"],
                Some("_mm_tzcnt_64".to_owned()),
            ),
            (
                "clang",
                "immintrin.h",
                &["-DCALL=_tzcnt_u64(a) + _lzcnt_u64(a)"],
                None,
            ),
            (
                "clang",
                "immintrin.h",
                &["-DCALL=_blsr_u64(a)"],
                Some(clang_refusal("__blsr_u64", "bmi")),
            ),
            (
                "clang",
                "immintrin.h",
                &["-DCALL=_bextr2_u32(a, b)"],
                Some(clang_refusal("_bextr2_u32", "bmi")),
            ),
            (
                "clang",
                "immintrin.h",
                &["-DCALL=_pdep_u64(a, b)"],
                Some(clang_refusal("_pdep_u64", "bmi2")),
            ),
            (
                "clang",
                "immintrin.h",
                &["-mbmi", "-DCALL=_blsr_u64(a) + _bextr2_u64(a, b)"],
                None,
            ),
            (
                "clang",
                "x86intrin.h",
                &["-mbmi2", "-DCALL=_bzhi_u32(a, b)"],
                None,
            ),
            (
                "clang",
                "x86gprintrin.h",
                &["-mbmi", "-DCALL=_blsr_u64(a)"],
                Some("_blsr_u64".to_owned()),
            ),
            (
                "clang-cl",
                "immintrin.h",
                &[MSVC, EXTENSIONS, MSVC_CALL],
                None,
            ),
            (
                "clang-cl",
                "immintrin.h",
                &[MSVC, EXTENSIONS, "-DCALL=_blsr_u64(a)"],
                Some(clang_refusal("__blsr_u64", "bmi")),
            ),
            ("msvc", "x86intrin.h", &[MSVC, EXTENSIONS], None),
            ("msvc", "immintrin.h", &[MSVC, EXTENSIONS], None),
        ];
        for (identity, header, flags, expected) in cases {
            let output = bcc(&[
                &[
                    &format!("--compiler-identity={identity}"),
                    &format!("-DHEADER=<{header}>"),
                    "-ffreestanding",
                    "-c",
                    source,
                    "-o",
                    object,
                ][..],
                flags,
            ]
            .concat());
            let context = format!("{identity} <{header}> {flags:?}");
            let stderr = text(&output.stderr);
            assert_eq!(
                output.status.success(),
                expected.is_none(),
                "{context}: {stderr}"
            );
            assert!(
                stderr.contains(expected.as_deref().unwrap_or("")),
                "{context}: {stderr}"
            );
        }
        std::fs::remove_file(source).unwrap();
        if Path::new(object).exists() {
            std::fs::remove_file(object).unwrap();
        }
    }

    /// The `/proc/cpuinfo` flags among `features` that the processor lacks.
    fn missing_features<'a>(features: &[&'a str]) -> Vec<&'a str> {
        let flags = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let flags: Vec<&str> = flags
            .lines()
            .find_map(|line| line.strip_prefix("flags"))
            .map_or_else(Vec::new, |line| line.split_whitespace().collect());
        features
            .iter()
            .copied()
            .filter(|feature| !flags.contains(feature))
            .collect()
    }

    /// The bcc arms of the intrinsic programs, with their extra macros:
    /// LLVM at -O0 and -O2, the interpreter with `interpreted` (with and
    /// without bcc's optimizer), and the native back end, with and without
    /// it and as a direct object.
    fn arms<'a>(interpreted: &'a [&'a str]) -> [(&'a [&'a str], &'static [&'static str]); 7] {
        [
            (&[], &["-O0"]),
            (&[], &["-O2"]),
            (interpreted, &["--interpret", "--opt=none"]),
            (interpreted, &["--interpret", "--opt=bcc"]),
            (&[], &["--backend=native"]),
            (&[], &["--backend=native", "--opt=bcc"]),
            (&[], &["--backend=native", "--native-object"]),
        ]
    }

    /// The output of `source` in one arm of [`arms`].
    fn run_arm(
        identity: &str,
        source: &str,
        defines: &[&str],
        flags: &[&str],
        context: &str,
    ) -> String {
        run_arm_checking(identity, source, defines, flags, context, false)
            .expect("an arm with AVX-512 runs")
    }

    /// The output of `source` in one arm of [`arms`] whose code its test
    /// runs on a processor without AVX-512: the executable must hold no
    /// AVX-512 instruction ([`first_evex_instruction`]), on every host,
    /// though `defines` give the AVX-512 features, so a processor without
    /// them runs it rather than stopping at an instruction it lacks. None,
    /// with a note, where no `objdump` runs to check it.
    fn run_arm_without_avx512(
        identity: &str,
        source: &str,
        defines: &[&str],
        flags: &[&str],
        context: &str,
    ) -> Option<String> {
        run_arm_checking(identity, source, defines, flags, context, true)
    }

    /// [`run_arm`], checking with `without_avx512` that the executable holds
    /// no AVX-512 instruction before it runs, or skipping the arm, with a
    /// note, where no `objdump` runs to check it.
    fn run_arm_checking(
        identity: &str,
        source: &str,
        defines: &[&str],
        flags: &[&str],
        context: &str,
        without_avx512: bool,
    ) -> Option<String> {
        if flags[0] == "--interpret" {
            let output = bcc(&[&[identity, "-w", source][..], defines, flags].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{context}: {}",
                text(&output.stderr)
            );
            return Some(text(&output.stdout));
        }
        let executable = temporary("arm.exe");
        let built = bcc(&[
            &[identity, "-w", source, "-o", executable.to_str().unwrap()][..],
            defines,
            flags,
        ]
        .concat());
        assert!(built.status.success(), "{context}: {}", text(&built.stderr));
        if without_avx512 {
            let Ok(evex) = first_evex_instruction(&executable) else {
                eprintln!("note: no objdump runs to check its code; skipping {context}");
                std::fs::remove_file(&executable).unwrap();
                return None;
            };
            if let Some(instruction) = evex {
                panic!(
                    "{context}: the arm runs without AVX-512, but its code holds an AVX-512 \
                     instruction:\n{instruction}"
                );
            }
        }
        let run = run_native(&mut Command::new(&executable)).unwrap();
        std::fs::remove_file(&executable).unwrap();
        assert_eq!(
            run.status.code(),
            Some(0),
            "{context}: {}",
            exit_report(&run, flags)
        );
        Some(text(&run.stdout))
    }

    /// The first instruction of `executable` that `objdump -d` shows with an
    /// EVEX prefix, the encoding of every AVX-512 instruction: in 64-bit
    /// mode byte 0x62 begins one, after segment and address-size prefixes
    /// only (Intel SDM vol. 2A §2.7.1). An error where no `objdump` runs
    /// (the pinned LLVM toolchain builds no `llvm-objdump`).
    fn first_evex_instruction(executable: &Path) -> std::io::Result<Option<String>> {
        let output = Command::new("objdump")
            .args(["-d", "-w"])
            .arg(executable)
            .output()?;
        assert!(output.status.success(), "{}", text(&output.stderr));
        Ok(text(&output.stdout)
            .lines()
            .find(|line| {
                let mut fields = line.split('\t');
                let (Some(address), Some(bytes), Some(_)) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    return false;
                };
                address.trim_end().ends_with(':')
                    && bytes.split_whitespace().find(|byte| {
                        !matches!(*byte, "26" | "2e" | "36" | "3e" | "64" | "65" | "67")
                    }) == Some("62")
            })
            .map(str::to_owned))
    }

    /// `_xgetbv` under each identity: Clang's macro names the builtin a
    /// caller without XSAVE may not call, and GCC's function fails to be
    /// inlined there; with XSAVE both compile, GCC's returning `long long`
    /// and Clang's `unsigned long long`. GCC declares it in
    /// <x86gprintrin.h> as well. Freestanding, as
    /// [`immediates_and_m64_follow_each_identity`] is, so `<mm_malloc.h>`
    /// needs no C library on a Windows host.
    #[test]
    fn xgetbv_follows_each_identity() {
        let source = temporary("xgetbv.c");
        std::fs::write(
            &source,
            r#"#include <immintrin.h>
#ifdef GATED
unsigned long long f(void) { return _xgetbv(0); }
#endif
__attribute__((target("xsave"))) unsigned long long g(void) { return _xgetbv(0); }
#ifdef __clang__
_Static_assert(__builtin_types_compatible_p(__typeof__(_xgetbv(0)), unsigned long long), "");
#else
_Static_assert(__builtin_types_compatible_p(__typeof__(_xgetbv(0)), long long), "");
#endif
"#,
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let object = temporary("xgetbv.o");
        let object = object.to_str().unwrap();
        for (flags, expected) in [
            (&["--compiler-identity=gcc"][..], None),
            (&["--compiler-identity=clang"], None),
            (&["--compiler-identity=gcc", "-mxsave", "-DGATED"], None),
            (
                &["--compiler-identity=gcc", "-DGATED"],
                Some(
                    "inlining failed in call to 'always_inline' '_xgetbv': target specific option \
                     mismatch",
                ),
            ),
            (
                &["--compiler-identity=clang", "-DGATED"],
                Some("'__builtin_ia32_xgetbv' needs target feature xsave"),
            ),
        ] {
            let output =
                bcc(&[&["-ffreestanding", "-c", source, "-o", object][..], flags].concat());
            let stderr = text(&output.stderr);
            assert_eq!(
                output.status.success(),
                expected.is_none(),
                "{flags:?}: {stderr}"
            );
            assert!(
                stderr.contains(expected.unwrap_or("")),
                "{flags:?}: {stderr}"
            );
        }
        let gpr = temporary("xgetbv-gpr.c");
        std::fs::write(
            &gpr,
            "#include <x86gprintrin.h>\n__attribute__((target(\"xsave\"))) long long h(void) { \
             return _xgetbv(0); }\n",
        )
        .unwrap();
        let gpr = gpr.to_str().unwrap();
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "-ffreestanding",
            "-c",
            gpr,
            "-o",
            object,
        ]);
        assert!(gcc.status.success(), "{}", text(&gcc.stderr));
        std::fs::remove_file(object).unwrap();
        let clang = bcc(&[
            "--compiler-identity=clang",
            "-ffreestanding",
            "-c",
            gpr,
            "-o",
            object,
        ]);
        assert!(
            !clang.status.success() && text(&clang.stderr).contains("_xgetbv"),
            "{}",
            text(&clang.stderr)
        );
        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(gpr).unwrap();
    }

    /// RDRAND and RDSEED give valid, varying numbers on every compiled arm
    /// where the processor has them, as the pinned Clang's build does; the
    /// interpreter's modeled processor has neither, and a step stops the run
    /// by name. `__rdtsc` grows on every arm, the native back end's
    /// included.
    #[test]
    fn random_numbers_run_where_the_processor_has_them() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_random.c");
        let expected = build_and_run("target/llvm/bin/clang", &source, &[]);
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for (defines, flags) in arms(&["-DINTERPRETED"]) {
                let context = format!("{identity} {flags:?}");
                let stdout = run_arm(identity, &source, defines, flags, &context);
                let wanted = if flags[0] == "--interpret" {
                    "rdrand: skip\nrdseed: skip\nrdtsc: grows\n"
                } else {
                    expected.as_str()
                };
                assert_eq!(stdout, wanted, "{context}");
            }
        }
        let stepped = bcc(&[
            "--interpret",
            "--input",
            "#include <immintrin.h>\n__attribute__((target(\"rdrnd\"))) int main(void) { unsigned \
             x; return !_rdrand32_step(&x); }\n",
        ]);
        assert!(
            !stepped.status.success()
                && text(&stepped.stderr).contains("the modeled processor has no random number"),
            "{}",
            text(&stepped.stderr)
        );
    }

    /// GCC 14 converts a floating constant where an immediate is expected to
    /// its `int` parameter, truncating, and checks the result as it checks
    /// an integer (`_mm_cvtps_ph(x, 2.7)` rounds toward zero, 2; -1.0 is
    /// no 8-bit immediate); Clang 23 wants an integer constant.
    #[test]
    fn floating_immediates_follow_each_identity() {
        let source = temporary("floating-immediates.c");
        std::fs::write(
            &source,
            "typedef float v4sf __attribute__((vector_size(16)));\ntypedef short v8hi \
             __attribute__((vector_size(16)));\n__attribute__((target(\"f16c\"))) v8hi a(v4sf x) \
             { return __builtin_ia32_vcvtps2ph(x, 2.7); }\n#ifdef \
             NEGATIVE\n__attribute__((target(\"f16c\"))) v8hi b(v4sf x) { return \
             __builtin_ia32_vcvtps2ph(x, -1.0f); }\n#endif\n",
        )
        .unwrap();
        let path = source.to_str().unwrap();
        let common = ["--target=x86_64-unknown-linux-gnu", "-S", "-o", "-", path];
        let gcc = bcc(&[&["--compiler-identity=gcc"][..], &common].concat());
        assert!(gcc.status.success(), "{}", text(&gcc.stderr));
        assert!(
            text(&gcc.stdout).contains("vcvtps2ph\t$2,"),
            "{}",
            text(&gcc.stdout)
        );
        let negative = bcc(&[&["--compiler-identity=gcc", "-DNEGATIVE"][..], &common].concat());
        assert!(
            text(&negative.stderr).contains("error: the last argument must be an 8-bit immediate"),
            "{}",
            text(&negative.stderr)
        );
        let clang = bcc(&[&["--compiler-identity=clang"][..], &common].concat());
        assert!(!clang.status.success(), "{}", text(&clang.stderr));
        std::fs::remove_file(source).unwrap();
        // NaN folds to 0 and an infinity saturates (`shufps` then takes lane
        // 3 everywhere, which lowering spells as lane moves), with GCC's
        // -Woverflow.
        let source = temporary("nan-immediates.c");
        std::fs::write(
            &source,
            "typedef float V \
             __attribute__((vector_size(16)));\n__attribute__((target(\"sse4.1\"))) V r(V x) { \
             return __builtin_ia32_roundps(x, __builtin_nan(\"\")); }\nV s(V x) { return \
             __builtin_ia32_shufps(x, x, __builtin_inf()); }\n",
        )
        .unwrap();
        let path = source.to_str().unwrap();
        let gcc = bcc(&[
            "--compiler-identity=gcc",
            "--target=x86_64-unknown-linux-gnu",
            "-S",
            "-o",
            "-",
            path,
        ]);
        std::fs::remove_file(&source).unwrap();
        assert!(gcc.status.success(), "{}", text(&gcc.stderr));
        let assembly = text(&gcc.stdout);
        assert!(assembly.contains("roundps\t$0,"), "{assembly}");
        assert_eq!(
            text(&gcc.stderr)
                .matches("warning: overflow in conversion from `double` to `int`")
                .count(),
            2,
            "{}",
            text(&gcc.stderr)
        );
    }

    /// `__builtin_cpu_supports`, `<cpuid.h>` and `_xgetbv` agree on every
    /// arm but the direct object writer, and a program that checks for RDRAND
    /// before it draws takes its fallback where the processor lacks it, as the
    /// pinned Clang's build does. The interpreter answers from its modeled
    /// processor (`backend/interpreter/processor.rs`), and prints those
    /// answers.
    #[test]
    fn processor_queries_agree_on_every_arm() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_cpu_queries.c");
        let expected = build_and_run("target/llvm/bin/clang", &source, &[]);
        assert!(expected.contains("queries agree: yes"), "{expected}");
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for (defines, flags) in arms(&["-DINTERPRETED"]) {
                // `<cpuid.h>` is inline assembly, which the direct object
                // writer refuses by name.
                if flags.contains(&"--native-object") {
                    continue;
                }
                let context = format!("{identity} {flags:?}");
                let stdout = run_arm(identity, &source, defines, flags, &context);
                let wanted = if flags[0] == "--interpret" {
                    INTERPRETED_QUERIES
                } else {
                    expected.as_str()
                };
                assert_eq!(stdout, wanted, "{context}");
            }
        }
    }

    /// Every feature the interpreter's modeled processor reports runs an
    /// instruction of its own there (`x86_modeled_features.c`), so that a
    /// program that dispatches on the answer never stops; the features it
    /// does not report are those whose instructions it cannot run.
    #[test]
    fn interpreter_runs_every_feature_it_reports() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_modeled_features.c");
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let output = bcc(&[identity, "-w", "--interpret", &source]);
            assert_eq!(
                output.status.code(),
                Some(0),
                "{identity}: {}",
                text(&output.stderr)
            );
            let stdout = text(&output.stdout);
            for line in stdout.lines() {
                let (name, state) = line.split_once(": ").unwrap();
                let absent = ["rdrnd", "rdseed", "xsave", "fxsr"];
                let wanted = if absent.contains(&name) {
                    "absent"
                } else {
                    "ran"
                };
                assert_eq!(state, wanted, "{identity}: {name}\n{stdout}");
            }
            let movbe = identity.ends_with("clang");
            assert_eq!(stdout.lines().count(), 25 + usize::from(movbe), "{stdout}");
        }
    }

    /// The interpreter runs CPUID however a program spells it: with a
    /// comment after the mnemonic, an input the instruction does not read,
    /// a block comment, or the AT&T alternative of a dialect group; and
    /// `posix_memalign` answers as POSIX says, with ENOMEM for an alignment
    /// its objects cannot have (glibc's limit is its address space).
    #[test]
    fn interpreter_reads_cpuid_spellings_and_posix_alignments() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let program = r#"#include <stdio.h>
#include <stdlib.h>
static void leaf(unsigned l) {
  unsigned a, b, c, d;
  __asm__ volatile("cpuid # identify" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "0"(l), "2"(0u));
  printf("%x %x %x %x\n", a, b, c, d);
  __asm__ volatile("cpuid" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "0"(l), "2"(0u), "i"(0));
  printf("%x %x %x %x\n", a, b, c, d);
  __asm__ volatile("/* leaf */ {cpuid|cpuid}" : "=a"(a), "=b"(b), "=c"(c), "=d"(d) : "0"(l), "2"(0u));
  printf("%x %x %x %x\n", a, b, c, d);
}
static void align(unsigned long alignment) {
  void *p = (void *)1;
  int status = posix_memalign(&p, alignment, 1);
  printf("%d %d\n", status, p == (void *)1);
  if (!status) free(p);
}
int main(void) {
  leaf(7);
  align(64);
  align(24);
  align(4);
  align(1ul << 32);
  align(1ul << 63);
  return 0;
}
"#;
        let source = temporary("cpuid-spellings.c");
        std::fs::write(&source, program).unwrap();
        let output = bcc(&["--interpret", "-w", source.to_str().unwrap()]);
        std::fs::remove_file(&source).unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let leaf = "0 20080128 0 0\n";
        assert_eq!(
            text(&output.stdout),
            format!("{leaf}{leaf}{leaf}0 0\n22 1\n22 1\n12 1\n12 1\n")
        );
    }

    /// What `x86_cpu_queries.c` prints in the interpreter.
    const INTERPRETED_QUERIES: &str = "\
sse3: 1
pclmul: 1
ssse3: 1
fma: 1
sse4.1: 1
sse4.2: 1
movbe: 1
popcnt: 1
aes: 1
xsave: 0
f16c: 1
rdrnd: 0
cmov: 1
mmx: 1
sse: 1
sse2: 1
bmi: 1
avx2: 1
bmi2: 1
rdseed: 0
adx: 1
avx512f: 0
sha: 1
lzcnt: 1
xcr0: 7
vendor: BccInterpret, max leaf 7
intel: 0, amd: 0, x86-64-v3: 1, x86-64-v4: 0
queries agree: yes
random: ok
_mm_malloc: aligned
";

    /// The instructions' own effects on the processor's state, which the
    /// intrinsics leave to them, through LLVM and the native back end, as
    /// the pinned Clang's build prints them: F16C's narrowing under DAZ and
    /// its precision flag, an alternating FMA's flags, the registers
    /// FXRSTOR replaces (`x86_mxcsr_effects.c`), and a fused multiply-add
    /// of constants rounding in the program's mode under `FENV_ACCESS`
    /// (`x86_fma_rounding.c`). Their assembly keeps them from the
    /// interpreter and the direct object writer.
    #[test]
    fn processor_state_follows_the_instructions() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        for name in ["x86_mxcsr_effects.c", "x86_fma_rounding.c"] {
            let source = fixture(name);
            let expected = build_and_run("target/llvm/bin/clang", &source, &["-lm"]);
            for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
                for flags in [
                    &["-O0"][..],
                    &["-O2"],
                    &["--opt=bcc", "--llvm-opt=O0"],
                    &["--backend=native"],
                    &["--backend=native", "--opt=bcc"],
                ] {
                    let context = format!("{name} {identity} {flags:?}");
                    let stdout = run_arm(identity, &source, &["-lm"], flags, &context);
                    assert_eq!(stdout, expected, "{context}");
                }
            }
        }
    }

    /// Under `FENV_ACCESS` an F16C conversion is an operation on the
    /// floating environment, through LLVM's optimizer too: a narrowing
    /// whose result goes unused still raises its precision flag, a
    /// widening of a signaling NaN its invalid flag, and two narrowings of
    /// one operand on either side of a rounding change stay two
    /// (`x86_f16c_environment.c`). The expected lines are the instructions'
    /// own results; Clang's builtins lose the first three and merge the
    /// pair at `-O2`, and its `-O0` drops the vector forms and the widening's
    /// flag, so no Clang build serves as the reference.
    #[test]
    fn f16c_conversions_stay_under_fenv_access() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("x86_f16c_environment.c");
        let hardware = "narrow: 20\nnarrow 128: 20\nnarrow 256: 20\nwiden: 01\nfesetround: 3c00 \
                        3c01\nsetcsr: 3c00 3c01\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for flags in [
                &["-O0"][..],
                &["-O2"],
                &["--opt=bcc", "--llvm-opt=O2"],
                &["--backend=native"],
                &["--backend=native", "--opt=bcc"],
            ] {
                let context = format!("{identity} {flags:?}");
                let stdout = run_arm(identity, &source, &["-lm"], flags, &context);
                if stdout != "f16c: skip\n" {
                    assert_eq!(stdout, hardware, "{context}");
                }
            }
        }
    }

    /// The interpreter converts exactly but does not model the flags, so a
    /// program that reads them after an F16C conversion stops, naming the
    /// instruction. Freestanding, with C's `fetestexcept` declared rather
    /// than taken from a C library's `<fenv.h>` (0x3d is x86's
    /// `FE_ALL_EXCEPT`), so it needs no hosted headers.
    #[test]
    fn interpreter_names_f16c_conversions_whose_flags_it_refuses() {
        for (conversion, instruction) in [
            ("_cvtss_sh(x, 0)", "vcvtps2ph"),
            ("_cvtsh_ss(0x3c01)", "vcvtph2ps"),
        ] {
            let source = temporary("f16c-flags.c");
            std::fs::write(
                &source,
                format!(
                    "#include <immintrin.h>\nint feclearexcept(int);\nint \
                     fetestexcept(int);\n__attribute__((target(\"f16c\"))) int main(void) \
                     {{\n\x20 volatile float x = 1.0001f;\n\x20 feclearexcept(0x3d);\n\x20 \
                     volatile float r = {conversion};\n\x20 return fetestexcept(0x3d) != 0;\n}}\n"
                ),
            )
            .unwrap();
            let output = bcc(&[
                "--target=x86_64-unknown-linux-gnu",
                "-ffreestanding",
                "--interpret",
                "-w",
                source.to_str().unwrap(),
            ]);
            let stderr = text(&output.stderr);
            assert!(
                stderr.contains(&format!(
                    "the floating exception flags after {instruction}, whose flags"
                )),
                "{stderr}"
            );
        }
    }

    /// Without `FENV_ACCESS` the conversions are LLVM's ordinary target
    /// intrinsics, which its optimizer may drop or merge as Clang's do;
    /// under it narrowing is an assembly statement that reads and writes
    /// the environment and widening a constrained `fpext`.
    #[test]
    fn f16c_conversions_are_environment_operations_only_under_fenv_access() {
        let body = "#include <immintrin.h>\n__attribute__((target(\"f16c\"))) float f(float x) \
                    {\n\x20 return _cvtsh_ss(_cvtss_sh(x, 4));\n}\n";
        for (pragma, strict) in [("", false), ("#pragma STDC FENV_ACCESS ON\n", true)] {
            let source = temporary(if strict {
                "f16c-strict.c"
            } else {
                "f16c-plain.c"
            });
            std::fs::write(&source, format!("{pragma}{body}")).unwrap();
            let output = bcc(&[
                "--target=x86_64-unknown-linux-gnu",
                "-ffreestanding",
                "--emit=llvm",
                source.to_str().unwrap(),
            ]);
            assert!(output.status.success(), "{}", text(&output.stderr));
            let llvm = text(&output.stdout);
            assert_eq!(llvm.contains("@llvm.x86.vcvtps2ph.128"), !strict, "{llvm}");
            assert_eq!(
                llvm.contains("asm sideeffect \"vcvtps2ph $$4, $1, $0\""),
                strict,
                "{llvm}"
            );
            assert_eq!(
                llvm.contains("@llvm.experimental.constrained.fpext"),
                strict,
                "{llvm}"
            );
        }
    }

    /// Only the builtins bcc lowers answer `__has_builtin`: a program that
    /// asks before calling F16C's narrowing, which bcc lowers, takes it,
    /// and one that asks for Clang's SHA-1 rounds or its elementwise
    /// fused multiply-add, which bcc's headers reach under spellings of
    /// their own, takes its fallback and compiles.
    #[test]
    fn has_builtin_answers_only_for_builtins_that_lower() {
        let source = temporary("builtin-probe.c");
        std::fs::write(
            &source,
            r#"typedef float v4sf __attribute__((vector_size(16)));
typedef short v8hi __attribute__((vector_size(16)));
typedef int v4si __attribute__((vector_size(16)));
__attribute__((target("f16c"))) v8hi half(v4sf x) {
#if __has_builtin(__builtin_ia32_vcvtps2ph)
  return __builtin_ia32_vcvtps2ph(x, 0);
#else
#error "F16C's narrowing is a builtin"
#endif
}
long double fused(long double a, long double b, long double c) {
#if __has_builtin(__builtin_elementwise_fma)
  return __builtin_elementwise_fma(a, b, c);
#else
  return a * b + c;
#endif
}
__attribute__((target("sha"))) v4si sha(v4si x) {
#if __has_builtin(__builtin_ia32_sha1rnds4)
  return __builtin_ia32_sha1rnds4(x, x, 0);
#else
  return x;
#endif
}
"#,
        )
        .unwrap();
        let object = temporary("builtin-probe.o");
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for back_end in [&[][..], &["--backend=native"]] {
                let output = bcc(&[
                    &[
                        identity,
                        "--target=x86_64-unknown-linux-gnu",
                        "-ffreestanding",
                        "-c",
                        source.to_str().unwrap(),
                        "-o",
                        object.to_str().unwrap(),
                    ][..],
                    back_end,
                ]
                .concat());
                assert!(
                    output.status.success(),
                    "{identity} {back_end:?}: {}",
                    text(&output.stderr)
                );
            }
        }
        std::fs::remove_file(object).unwrap();
        std::fs::remove_file(source).unwrap();
    }

    /// `_rdrand*_step` and `_rdseed*_step` need RDRND and RDSEED in the
    /// caller, refused in each identity's words; GCC's <x86gprintrin.h>
    /// declares them too, and <rdseedintrin.h> is no header of its own.
    /// Each identity has its compiler's builtins: GCC 14 spells the RDSEED
    /// steps `__builtin_ia32_rdseed_{hi,si,di}_step` and returns `int` from
    /// both families, where Clang 23 has `__builtin_ia32_rdseed{16,32,64}_step`
    /// and `unsigned int`.
    #[test]
    fn random_numbers_follow_each_identity() {
        let source = temporary("random.c");
        std::fs::write(
            &source,
            r#"#include <immintrin.h>
#ifdef __clang__
#define SEED64 __builtin_ia32_rdseed64_step
#define STATUS unsigned int
#if !__has_builtin(__builtin_ia32_rdseed32_step) || __has_builtin(__builtin_ia32_rdseed_si_step)
#error "Clang's RDSEED spellings"
#endif
#else
#define SEED64 __builtin_ia32_rdseed_di_step
#define STATUS int
#if __has_builtin(__builtin_ia32_rdseed32_step) || !__has_builtin(__builtin_ia32_rdseed_si_step)
#error "GCC's RDSEED spellings"
#endif
#endif
#ifdef GATED
int f(unsigned *p) { return _rdrand32_step(p); }
int g(unsigned long long *p) { return SEED64(p); }
#endif
__attribute__((target("rdrnd,rdseed"))) int h(unsigned short *p, unsigned long long *q) {
  return _rdrand16_step(p) + _rdseed64_step(q) + SEED64(q);
}
_Static_assert(__builtin_types_compatible_p(__typeof__(__builtin_ia32_rdrand64_step(0)),
                                            STATUS), "");
_Static_assert(__builtin_types_compatible_p(__typeof__(SEED64(0)), STATUS), "");
"#,
        )
        .unwrap();
        let source = source.to_str().unwrap();
        let object = temporary("random.o");
        let object = object.to_str().unwrap();
        for (flags, expected) in [
            (&["--compiler-identity=gcc"][..], &[][..]),
            (&["--compiler-identity=clang"], &[]),
            (
                &["--compiler-identity=gcc", "-DGATED"],
                &[
                    "inlining failed in call to 'always_inline' '_rdrand32_step': target specific \
                     option mismatch",
                    "'__builtin_ia32_rdseed_di_step' needs isa option -mrdseed",
                ],
            ),
            (
                &["--compiler-identity=clang", "-DGATED"],
                &[
                    "always_inline function '_rdrand32_step' requires target feature 'rdrnd'",
                    "'__builtin_ia32_rdseed64_step' needs target feature rdseed",
                ],
            ),
        ] {
            let output =
                bcc(&[&["-ffreestanding", "-c", source, "-o", object][..], flags].concat());
            let stderr = text(&output.stderr);
            assert_eq!(
                output.status.success(),
                expected.is_empty(),
                "{flags:?}: {stderr}"
            );
            for wanted in expected {
                assert!(stderr.contains(wanted), "{flags:?}: {stderr}");
            }
        }
        let gpr = temporary("random-gpr.c");
        std::fs::write(
            &gpr,
            "#include <x86gprintrin.h>\n__attribute__((target(\"rdrnd,rdseed\"))) int h(unsigned \
             *p) { return _rdrand32_step(p) + _rdseed32_step(p); }\n",
        )
        .unwrap();
        let gpr = gpr.to_str().unwrap();
        for (identity, builds) in [
            ("--compiler-identity=gcc", true),
            ("--compiler-identity=clang", false),
        ] {
            let output = bcc(&[identity, "-ffreestanding", "-c", gpr, "-o", object]);
            assert_eq!(
                output.status.success(),
                builds,
                "{identity}: {}",
                text(&output.stderr)
            );
        }
        let direct = temporary("random-direct.c");
        std::fs::write(&direct, "#include <rdseedintrin.h>\n").unwrap();
        let direct = direct.to_str().unwrap();
        for (identity, wanted) in [
            (
                "--compiler-identity=gcc",
                "include <x86gprintrin.h> instead",
            ),
            ("--compiler-identity=clang", "include <immintrin.h> instead"),
        ] {
            let output = bcc(&[identity, "-ffreestanding", "-c", direct, "-o", object]);
            assert!(
                !output.status.success() && text(&output.stderr).contains(wanted),
                "{identity}: {}",
                text(&output.stderr)
            );
        }
        if Path::new(object).exists() {
            std::fs::remove_file(object).unwrap();
        }
        for path in [source, gpr, direct] {
            std::fs::remove_file(path).unwrap();
        }
    }

    /// External functions whose `target` attribute turns AVX on, in units
    /// built without AVX, link with the claimed compiler's build of the
    /// other half, in both directions, through LLVM and the native back
    /// end: GCC passes their 32-byte vectors in YMM registers, and Clang
    /// their arguments in memory and their result in YMM0, but a record
    /// holding one in memory. One is reached through a pointer.
    #[test]
    fn avx_target_functions_link_with_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let definitions = fixture("avx_target_abi_callee.c");
        let calls = fixture("avx_target_abi_caller.c");
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        for (identity, compiler) in references {
            let expected = build_and_run(compiler, &definitions, &[&calls]);
            for (ours, theirs) in [(&definitions, &calls), (&calls, &definitions)] {
                for flags in COMPILED {
                    let context = format!("{identity} {flags:?} {ours}");
                    let object = temporary("part.o");
                    let built = bcc(&[
                        &[identity, "-w", "-c", ours, "-o", object.to_str().unwrap()][..],
                        flags,
                    ]
                    .concat());
                    assert!(built.status.success(), "{context}: {}", text(&built.stderr));
                    let output = build_and_run(compiler, theirs, &[object.to_str().unwrap()]);
                    std::fs::remove_file(object).unwrap();
                    assert_lines(&output, &expected, &context);
                }
            }
        }
    }

    /// A variadic function whose `target` attribute turns AVX on, with a
    /// named 32-byte vector: Clang's convention passes it in memory, as LLVM
    /// does, so each half bcc builds, through LLVM or the native back end,
    /// links with Clang's build of the other;
    /// GCC's passes it in YMM0, where LLVM cannot, so bcc refuses both the
    /// definition and the call under GCC's identity.
    #[test]
    fn avx_target_variadic_functions_follow_each_convention() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("avx_target_variadic.c");
        let clang = "target/llvm/bin/clang";
        let callee = temporary("variadic-callee.o");
        let built = Command::new(clang)
            .args(["-DCALLEE", "-c", "-O0", "-w", &source, "-o"])
            .arg(&callee)
            .output()
            .unwrap();
        assert!(built.status.success(), "{}", text(&built.stderr));
        let expected = build_and_run(clang, &source, &[callee.to_str().unwrap()]);
        std::fs::remove_file(&callee).unwrap();
        for flags in COMPILED {
            for (ours, theirs) in [(&["-DCALLEE"][..], &[][..]), (&[], &["-DCALLEE"])] {
                let context = format!("{flags:?} {ours:?}");
                let object = temporary("variadic-part.o");
                let object = object.to_str().unwrap();
                let built = bcc(&[
                    &[
                        "--compiler-identity=clang",
                        "-w",
                        "-c",
                        &source,
                        "-o",
                        object,
                    ][..],
                    ours,
                    flags,
                ]
                .concat());
                assert!(built.status.success(), "{context}: {}", text(&built.stderr));
                let output = build_and_run(clang, &source, &[theirs, &[object]].concat());
                std::fs::remove_file(object).unwrap();
                assert_lines(&output, &expected, &context);
                let refused = bcc(&[
                    &["--compiler-identity=gcc", "-w", "-c", &source, "-o", object][..],
                    ours,
                    flags,
                ]
                .concat());
                assert!(
                    !refused.status.success(),
                    "{context}: GCC identity accepted"
                );
                assert!(
                    text(&refused.stderr)
                        .contains("a named vector parameter of 32 or 64 bytes of a variadic"),
                    "{context}: {}",
                    text(&refused.stderr)
                );
            }
        }
    }

    /// A unit built with `-mavx2` passes its 32-byte vectors in YMM
    /// registers and on the stack, returns them in YMM0 (and a 64-byte one
    /// in YMM0 and YMM1 under Clang's convention), and reads unnamed ones
    /// with `va_arg`, as the claimed compiler does: each half bcc builds
    /// through LLVM or the native back end links with that compiler's build
    /// of the other, in both directions, and with bcc's own build of the
    /// other half through the other back end; the interpreter runs both
    /// halves as one unit. A processor without AVX2 prints "skip" in every
    /// build and runs no interpreter comparison.
    #[test]
    fn avx_vectors_link_with_gcc_and_clang() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture("avx_vector_abi.c");
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        let object = |compiler: &str, defines: &[&str]| {
            let object = temporary("vector-part.o");
            let built = Command::new(compiler)
                .args(defines)
                .args(["-mavx2", "-O0", "-w", "-c", &source, "-o"])
                .arg(&object)
                .output()
                .unwrap();
            assert!(
                built.status.success(),
                "{compiler}: {}",
                text(&built.stderr)
            );
            object
        };
        let ours = |identity: &str, defines: &[&str], flags: &[&str], context: &str| {
            let object = temporary("vector-ours.o");
            let built = bcc(&[
                &[identity, "-mavx2", "-w", "-c", &source, "-o"][..],
                &[object.to_str().unwrap()],
                defines,
                flags,
            ]
            .concat());
            assert!(built.status.success(), "{context}: {}", text(&built.stderr));
            object
        };
        for (identity, compiler) in references {
            let callee = object(compiler, &["-DCALLEE"]);
            // The atomic vector record's loads and stores call libatomic.
            let expected = build_and_run(
                compiler,
                &source,
                &["-mavx2", callee.to_str().unwrap(), "-latomic"],
            );
            std::fs::remove_file(&callee).unwrap();
            for flags in COMPILED {
                for (half, other) in [(&["-DCALLEE"][..], &[][..]), (&[], &["-DCALLEE"])] {
                    let context = format!("{identity} {flags:?} {half:?}");
                    let mine = ours(identity, half, flags, &context);
                    let theirs = object(compiler, other);
                    let output = build_and_run(
                        compiler,
                        mine.to_str().unwrap(),
                        &[theirs.to_str().unwrap(), "-latomic"],
                    );
                    std::fs::remove_file(mine).unwrap();
                    std::fs::remove_file(theirs).unwrap();
                    assert_lines(&output, &expected, &context);
                }
            }
            // Both halves bcc's, one through each back end.
            for (callee, caller) in [
                (&["--backend=native"][..], &["-O2"][..]),
                (&["-O2"], &["--backend=native", "--opt=bcc"]),
            ] {
                let context = format!("{identity} callee {callee:?} caller {caller:?}");
                let definitions = ours(identity, &["-DCALLEE"], callee, &context);
                let calls = ours(identity, &[], caller, &context);
                let output = build_and_run(
                    compiler,
                    definitions.to_str().unwrap(),
                    &[calls.to_str().unwrap(), "-latomic"],
                );
                std::fs::remove_file(definitions).unwrap();
                std::fs::remove_file(calls).unwrap();
                assert_lines(&output, &expected, &context);
            }
            if expected == "skip\n" {
                continue;
            }
            for flags in [&["--opt=none"][..], &["--opt=bcc"]] {
                let context = format!("{identity} --interpret {flags:?}");
                let output = bcc(&[
                    &[identity, "-mavx2", "-w", "-DWHOLE", "-DALWAYS_FAST"][..],
                    &["--interpret", &source],
                    flags,
                ]
                .concat());
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{context}: {}",
                    text(&output.stderr)
                );
                assert_lines(&text(&output.stdout), &expected, &context);
            }
        }
    }

    /// A unit built with `-mavx512f` passes its 64-byte vectors in ZMM
    /// registers and on the stack, returns them in ZMM0, and reads unnamed
    /// ones with `va_arg`, as both compilers do: each half bcc builds through
    /// LLVM links with that compiler's build of the other, in both
    /// directions, through LLVM and the native back end, and the
    /// interpreter runs both halves as one unit. A processor without
    /// AVX512F prints "skip" in every build and runs no interpreter
    /// comparison.
    #[test]
    fn avx512_vectors_link_with_gcc_and_clang() {
        link_avx512_halves("avx512_vector_abi.c", true);
    }

    /// GNU vectors of 32 and 64 bytes, and the records and unions wrapping
    /// one, as named arguments, results, unnamed arguments and ten arguments
    /// (`wide_vector_abi.c`), with no vector features, with AVX2 and with
    /// AVX512F: each half bcc builds links with GCC's and Clang's build of
    /// the other under that identity, in both directions, through LLVM and
    /// the native back end; the interpreter runs both halves as one unit.
    /// Without the features Clang returns a vector whole and GCC in memory.
    #[test]
    fn wide_vectors_link_with_gcc_and_clang() {
        for feature in ["-mno-avx", "-mavx2", "-mavx512f"] {
            link_halves("wide_vector_abi.c", feature, &ARMS, true);
        }
    }

    /// A `static` function passing a 64-byte vector that another object
    /// reaches through a table its forward declaration fills, a returned
    /// pointer, a callback, an alias or an assembler name passes it in ZMM
    /// registers, as GCC's and Clang's callers expect: each half of
    /// `avx512_escapes_link.c` links with the other compiler's build of the
    /// other, as [`avx512_vectors_link_with_gcc_and_clang`] links its own.
    #[test]
    fn avx512_escaping_functions_link_with_gcc_and_clang() {
        link_avx512_halves("avx512_escapes_link.c", false);
    }

    /// Links each half of fixture `name` (`-DCALLEE` and not) built by bcc
    /// through each of [`ARMS`] with the other built by GCC or the pinned
    /// Clang, under `-mavx512f`, and runs the whole in bcc's interpreter
    /// where `interpret` says it can (`-DWHOLE -DALWAYS_FAST`).
    fn link_avx512_halves(name: &str, interpret: bool) {
        link_halves(name, "-mavx512f", &ARMS, interpret);
    }

    /// The arms the halves are built through: LLVM at -O0 and -O2, with and
    /// without bcc's optimizer, and the native back end, with and without
    /// it.
    const ARMS: [&[&str]; 5] = [
        &["-O0"],
        &["-O2"],
        &["--opt=bcc", "-O2"],
        &["--backend=native"],
        &["--backend=native", "--opt=bcc"],
    ];

    /// Links each half of fixture `name` (`-DCALLEE` and not) built by bcc
    /// through each of `arms` with the other built by GCC or the pinned
    /// Clang, all with `feature`, and runs the whole in bcc's interpreter
    /// where `interpret` says it can (`-DWHOLE -DALWAYS_FAST`).
    fn link_halves(name: &str, feature: &str, arms: &[&[&str]], interpret: bool) {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture(name);
        let mut references = vec![("--compiler-identity=clang", "target/llvm/bin/clang")];
        if Command::new("gcc").arg("--version").output().is_ok() {
            references.push(("--compiler-identity=gcc", "gcc"));
        }
        let object = |compiler: &str, defines: &[&str], bcc_flags: Option<(&str, &[&str])>| {
            let object = temporary("zmm-part.o");
            let built = match bcc_flags {
                | Some((identity, flags)) => bcc(&[
                    &[identity, feature, "-w", "-c", &source, "-o"][..],
                    &[object.to_str().unwrap()],
                    defines,
                    flags,
                ]
                .concat()),
                | None => Command::new(compiler)
                    .args(defines)
                    .args([feature, "-O0", "-w", "-c", &source, "-o"])
                    .arg(&object)
                    .output()
                    .unwrap(),
            };
            assert!(
                built.status.success(),
                "{compiler} {bcc_flags:?}: {}",
                text(&built.stderr)
            );
            object
        };
        for (identity, compiler) in references {
            let callee = object(compiler, &["-DCALLEE"], None);
            let expected = build_and_run(compiler, &source, &[feature, callee.to_str().unwrap()]);
            std::fs::remove_file(&callee).unwrap();
            for &flags in arms {
                for (half, other) in [(&["-DCALLEE"][..], &[][..]), (&[], &["-DCALLEE"])] {
                    let context = format!("{identity} {feature} {flags:?} {half:?}");
                    let mine = object(compiler, half, Some((identity, flags)));
                    let theirs = object(compiler, other, None);
                    let output = build_and_run(
                        compiler,
                        mine.to_str().unwrap(),
                        &[theirs.to_str().unwrap()],
                    );
                    std::fs::remove_file(mine).unwrap();
                    std::fs::remove_file(theirs).unwrap();
                    assert_lines(&output, &expected, &context);
                }
            }
            if expected == "skip\n" || !interpret {
                continue;
            }
            for flags in [&["--opt=none"][..], &["--opt=bcc"]] {
                let context = format!("{identity} {feature} --interpret {flags:?}");
                let output = bcc(&[
                    &[identity, feature, "-w", "-DWHOLE", "-DALWAYS_FAST"][..],
                    &["--interpret", &source],
                    flags,
                ]
                .concat());
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{context}: {}",
                    text(&output.stderr)
                );
                assert_lines(&text(&output.stdout), &expected, &context);
            }
        }
    }

    /// The compiled bcc arms of the ABI tests: LLVM at -O0 and -O2, and the
    /// native back end with and without bcc's optimizer and as a direct
    /// object.
    const COMPILED: [&[&str]; 5] = [
        &["-O0"],
        &["-O2"],
        &["--backend=native"],
        &["--backend=native", "--opt=bcc"],
        &["--backend=native", "--native-object"],
    ];

    /// The output of `source` built by `compiler` with `extra` arguments
    /// (macros, more sources, objects and libraries) at -O0. The arguments
    /// follow `source`, so a library such as `-lm` resolves its references
    /// under a linker that defaults to `--as-needed`, as Ubuntu's GCC does.
    fn build_and_run(compiler: &str, source: &str, extra: &[&str]) -> String {
        let executable = temporary("reference.exe");
        let built = Command::new(compiler)
            .arg(source)
            .args(extra)
            .args(["-O0", "-w", "-o"])
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{compiler}: {}",
            text(&built.stderr)
        );
        let run = run_native(&mut Command::new(&executable)).unwrap();
        std::fs::remove_file(executable).unwrap();
        assert_eq!(
            run.status.code(),
            Some(0),
            "{compiler} {extra:?}: {}",
            exit_report(&run, extra)
        );
        text(&run.stdout)
    }

    /// An out-of-range immediate is Clang's default-error
    /// `-Wargument-outside-range`, which `-w` silences, while GCC's
    /// `_mm_shuffle_pd` takes any constant; a variable is an error for both.
    /// `__m64` holds two `int`s for GCC and one `long long` for Clang.
    /// Freestanding, so `<mm_malloc.h>` needs no C library: bcc's default
    /// target is Linux on every host, a cross target on Windows.
    #[test]
    fn immediates_and_m64_follow_each_identity() {
        let source = temporary("immediates.c");
        std::fs::write(
            &source,
            "#include <emmintrin.h>\n__m128d f(__m128d a, __m128d b) { return _mm_shuffle_pd(a, \
             b, 0xab); }\n#ifdef VARIABLE\n__m128d g(__m128d a, __m128d b, int i) { return \
             _mm_shuffle_pd(a, b, i); }\n#endif\n#ifdef \
             __clang__\n_Static_assert(sizeof(((__m64){0})[0]) == 8, \
             \"\");\n#else\n_Static_assert(sizeof(((__m64){0})[0]) == 4, \"\");\n__m64_u u; \
             __v2sf w;\n#endif\n",
        )
        .unwrap();
        let source = source.to_str().unwrap();
        for (flags, accepted) in [
            (&["--compiler-identity=gcc"][..], true),
            (&["--compiler-identity=gcc", "-DVARIABLE"], false),
            (&["--compiler-identity=clang"], false),
            (&["--compiler-identity=clang", "-w"], true),
            (
                &["--compiler-identity=clang", "-Wno-argument-outside-range"],
                true,
            ),
            (&["--compiler-identity=clang", "-w", "-DVARIABLE"], false),
            (
                &[
                    "--compiler-identity=clang",
                    "-Werror",
                    "-Wno-error=argument-outside-range",
                ],
                true,
            ),
            // The headers' immediate checks are no extension of the caller.
            (&["--compiler-identity=gcc", "-pedantic-errors"], true),
            (
                &[
                    "--compiler-identity=clang",
                    "-pedantic-errors",
                    "-Wno-argument-outside-range",
                ],
                true,
            ),
        ] {
            let output = bcc(&[&["-ffreestanding", "-fsyntax-only", source][..], flags].concat());
            assert_eq!(
                output.status.success(),
                accepted,
                "{flags:?}: {}",
                text(&output.stderr)
            );
            let expected = match flags {
                | ["--compiler-identity=clang"] =>
                    "error: argument value 171 is outside the valid range [0, 3] \
                     [-Wargument-outside-range]",
                | [_, "-Werror", _] =>
                    "warning: argument value 171 is outside the valid range [0, 3] \
                     [-Wargument-outside-range]",
                | _ => "",
            };
            assert!(
                text(&output.stderr).contains(expected),
                "{flags:?}: {}",
                text(&output.stderr)
            );
            if flags.contains(&"-pedantic-errors") {
                assert!(
                    !text(&output.stderr).contains("extension"),
                    "{flags:?}: {}",
                    text(&output.stderr)
                );
            }
        }
    }

    /// Immediates wider than their builtin's `int` parameter, negative, or
    /// above a byte take the value of their conversion to the parameter,
    /// whose low byte the instruction encodes: `0x8000000000000101ULL`
    /// shuffles as 257. GCC 14 accepts every call in
    /// `x86_wide_immediates.c`, and its builds and the pinned Clang's under
    /// `-w` print `expected` at -O0 and -O2. bcc must print it through LLVM
    /// and the native back end at both levels, and through the interpreter,
    /// under both identities; Clang's refuses the values outside its limits
    /// unless `-w` silences that.
    #[test]
    fn wide_immediates_take_their_converted_value() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let flags: Vec<&str> = cpu
            .lines()
            .find_map(|line| line.strip_prefix("flags"))
            .map_or_else(Vec::new, |line| line.split_whitespace().collect());
        if !["avx2", "pclmulqdq"]
            .iter()
            .all(|feature| flags.contains(feature))
        {
            eprintln!("note: the processor lacks AVX2 or PCLMULQDQ; skipping");
            return;
        }
        let expected = concat!(
            "pshufd-257 2 1 1 1\n",
            "pblendd-17 5 2 3 4\n",
            "pshufd-neg1 4 4 4 4\n",
            "pshufd-neg255 2 1 1 1\n",
            "pshufd-0x31b 4 3 2 1\n",
            "pshuflw-wide 13 12 11 10 14 15 16 17\n",
            "pshufhw-wide 10 11 12 13 17 16 15 14\n",
            "shufps-wide 3 4 5 6\n",
            "shufpd-wide 2 3\n",
            "pblendw-wide 10 11 12 13 114 115 116 117\n",
            "vec-ext-wide 3\n",
            "pclmul-wide 27 0\n",
        );
        let source = fixture("x86_wide_immediates.c");
        for identity in [
            &["--compiler-identity=gcc"][..],
            &["--compiler-identity=clang", "-w"],
        ] {
            let common = [identity, &[source.as_str(), "-mavx2", "-mpclmul"]].concat();
            let interpreted = bcc(&[&common[..], &["--interpret"]].concat());
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{identity:?} --interpret: {}",
                text(&interpreted.stderr)
            );
            assert_lines(
                &text(&interpreted.stdout),
                expected,
                &format!("{identity:?} --interpret"),
            );
            for flags in [
                &["-O0"][..],
                &["-O2"],
                &["--backend=native", "-O0"],
                &["--backend=native", "-O2"],
            ] {
                let context = format!("{identity:?} {flags:?}");
                let executable = temporary("wide.exe");
                let built =
                    bcc(&[&common[..], flags, &["-o", executable.to_str().unwrap()]].concat());
                assert!(built.status.success(), "{context}: {}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                std::fs::remove_file(&executable).unwrap();
                assert_eq!(
                    run.status.code(),
                    Some(0),
                    "{context}: {}",
                    exit_report(&run, flags)
                );
                assert_lines(&text(&run.stdout), expected, &context);
            }
        }
    }

    /// User `always_inline` wrappers of SSE3–SSE4.2 intrinsics under
    /// `-march=haswell`, which bcc ignores but whose features it lends, and
    /// `-march=native`: a `static inline` one, a GNU `extern inline` one with
    /// no out-of-line definition, and nested ones defined after their
    /// callers, expanded into plain functions and into functions whose
    /// `target` attribute names a feature. Every function a wrapper is
    /// expanded into borrows its features, so LLVM can select the wrapped
    /// instructions there and its always-inliner expands the `extern inline`
    /// call at -O0. Each build prints what GCC 14's and Clang 23's do. A
    /// function whose `target` attribute turned a lent feature off is refused
    /// at the call, in each compiler's words.
    #[test]
    fn lent_features_reach_always_inline_callers() {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let flags: Vec<&str> = cpu
            .lines()
            .find_map(|line| line.strip_prefix("flags"))
            .map_or_else(Vec::new, |line| line.split_whitespace().collect());
        if !["ssse3", "sse4_1", "sse4_2"]
            .iter()
            .all(|feature| flags.contains(feature))
        {
            eprintln!("note: the processor lacks SSSE3, SSE4.1 or SSE4.2; skipping");
            return;
        }
        let expected = "2 -2\n2 -3\n-1\n2179309119 3835486074\n";
        let source = fixture("x86_lent_inline.c");
        for personality in ["--gcc-mode", "--clang-mode"] {
            for flags in [
                &["-march=haswell", "-O0"][..],
                &["-march=haswell", "-O2"],
                &["-march=haswell", "-O0", "-Xbcc", "--backend=native"],
                &["-march=haswell", "-O2", "-Xbcc", "--backend=native"],
                &["-march=native", "-O0"],
                &["-march=native", "-O2"],
                &["-march=native", "-O2", "-Xbcc", "--backend=native"],
            ] {
                let context = format!("{personality} {flags:?}");
                let executable = temporary("lent.exe");
                let built = bcc(&[
                    &[
                        personality,
                        source.as_str(),
                        "-o",
                        executable.to_str().unwrap(),
                    ][..],
                    flags,
                ]
                .concat());
                assert!(built.status.success(), "{context}: {}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                std::fs::remove_file(&executable).unwrap();
                assert_eq!(
                    run.status.code(),
                    Some(0),
                    "{context}: {}",
                    exit_report(&run, flags)
                );
                assert_lines(&text(&run.stdout), expected, &context);
            }
        }
        let refused = "#include <smmintrin.h>\nstatic inline __attribute__((always_inline)) \
                       __m128 trunc_lanes(__m128 x)\n{ return _mm_round_ps(x, \
                       _MM_FROUND_TO_ZERO); }\n__attribute__((target(\"no-sse4.1\"))) __m128 \
                       f(__m128 x) { return trunc_lanes(x); }\n";
        let path = temporary("refused.c");
        std::fs::write(&path, refused).unwrap();
        for (personality, message) in [
            (
                "--gcc-mode",
                "error: inlining failed in call to 'always_inline' 'trunc_lanes': target specific \
                 option mismatch",
            ),
            // `-march=haswell` gives the wrapper AVX, the first of the
            // features Clang names that `no-sse4.1` takes from `f`.
            (
                "--clang-mode",
                "error: always_inline function 'trunc_lanes' requires target feature 'avx', but \
                 would be inlined into function 'f' that is compiled without support for 'avx'",
            ),
        ] {
            let object = temporary("refused.o");
            let output = bcc(&[
                personality,
                "-march=haswell",
                "-O2",
                "-c",
                path.to_str().unwrap(),
                "-o",
                object.to_str().unwrap(),
            ]);
            let stderr = text(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{personality}: {stderr}");
            assert!(stderr.contains(message), "{personality}: {stderr}");
        }
        std::fs::remove_file(path).unwrap();
    }

    /// Builds `name` with the host GCC and compares every bcc arm's output
    /// with that build's. `features` enable the instruction sets the program
    /// needs, in both compilers: an intrinsic whose header function has a
    /// `target` attribute needs its feature in the caller. The interpreter's
    /// arms add `interpreted`.
    fn check(name: &str, features: &[&str], interpreted: &[&str]) {
        if !cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        )) {
            return;
        }
        let source = fixture(name);
        let Some(expected) = reference(&source, features) else {
            eprintln!("note: no host GCC build of {name} runs here; skipping");
            return;
        };
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for flags in [
                &["--interpret", "--opt=none"][..],
                &["--interpret", "--opt=bcc"],
            ] {
                let output =
                    bcc(&[&[identity, &source][..], features, flags, interpreted].concat());
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{identity} {flags:?}: {}",
                    text(&output.stderr)
                );
                assert_lines(
                    &text(&output.stdout),
                    &expected,
                    &format!("{identity} {flags:?}"),
                );
            }
            for flags in [
                &["-O0"][..],
                &["-O2"],
                &["--backend=native"],
                &["--backend=native", "--opt=bcc"],
            ] {
                let executable = temporary("intrinsics.exe");
                let built = bcc(&[
                    &[identity, &source, "-o", executable.to_str().unwrap()][..],
                    features,
                    flags,
                ]
                .concat());
                assert!(
                    built.status.success(),
                    "{identity} {flags:?}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(
                    run.status.code(),
                    Some(0),
                    "{identity} {flags:?}: {}",
                    exit_report(&run, &[features, flags].concat())
                );
                assert_lines(
                    &text(&run.stdout),
                    &expected,
                    &format!("{identity} {flags:?}"),
                );
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// The output of the host GCC's build, or `None` if there is no GCC or
    /// the processor cannot run the build.
    fn reference(source: &str, flags: &[&str]) -> Option<String> {
        let executable = temporary("reference.exe");
        let built = Command::new("gcc")
            .args(flags)
            .args([source, "-O0", "-w", "-o"])
            .arg(&executable)
            .arg("-lm")
            .output()
            .ok()?;
        if !built.status.success() {
            return None;
        }
        let run = run_native(&mut Command::new(&executable)).unwrap();
        std::fs::remove_file(executable).unwrap();
        (run.status.code() == Some(0)).then(|| text(&run.stdout))
    }

    /// How a program built with `args` ended, for a failed run's message: its
    /// exit code or terminating signal and its standard error, and, for a
    /// `-march=native` build, the processor the build was for.
    fn exit_report(run: &Output, args: &[&str]) -> String {
        #[cfg(unix)]
        let signal = std::os::unix::process::ExitStatusExt::signal(&run.status);
        #[cfg(not(unix))]
        let signal: Option<i32> = None;
        let mut report = format!(
            "exit code {:?}, signal {signal:?}\nstderr:\n{}",
            run.status.code(),
            text(&run.stderr)
        );
        if args.contains(&"-march=native") {
            report.push_str(&host_report());
        }
        report
    }

    /// The host processor as `/proc/cpuinfo` names it and its flags, and the
    /// processor name and features LLVM's host detection gives
    /// `-march=native`, as the pinned Clang, built from the LLVM bcc links,
    /// passes them to its compiler.
    fn host_report() -> String {
        use std::fmt::Write as _;

        let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let line = |key: &str| {
            cpu.lines()
                .find(|line| {
                    line.split(':')
                        .next()
                        .is_some_and(|name| name.trim() == key)
                })
                .unwrap_or("")
                .to_owned()
        };
        let mut report = format!("\n{}\n{}", line("model name"), line("flags"));
        let clang = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/llvm/bin/clang");
        let probe = temporary("probe.c");
        if std::fs::write(&probe, "int x;\n").is_ok()
            && let Ok(output) = Command::new(&clang)
                .args(["-###", "-march=native", "-c"])
                .arg(&probe)
                .output()
        {
            let words: Vec<String> = text(&output.stderr)
                .split_whitespace()
                .map(|word| word.trim_matches('"').to_owned())
                .collect();
            let after = |flag: &str| {
                words
                    .windows(2)
                    .filter(|pair| pair[0] == flag)
                    .map(|pair| pair[1].as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            _ = write!(
                report,
                "\nLLVM host processor: {}\nLLVM host features: {}",
                after("-target-cpu"),
                after("-target-feature")
            );
        } else {
            _ = write!(report, "\n{} is unavailable", clang.display());
        }
        drop(std::fs::remove_file(probe));
        report
    }

    /// Compares output with expectations line by line, reporting the first
    /// differences.
    fn assert_lines(output: &str, expected: &str, context: &str) {
        if output == expected {
            return;
        }
        let mismatches: Vec<String> = output
            .lines()
            .zip(expected.lines())
            .filter(|(line, want)| line != want)
            .take(20)
            .map(|(line, want)| format!("expected {want}\n     got {line}"))
            .collect();
        panic!(
            "{context}: {} lines against {} expected\n{}",
            output.lines().count(),
            expected.lines().count(),
            mismatches.join("\n")
        );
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
            "bcc-x86-intrinsics-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
