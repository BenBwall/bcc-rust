//! `_Decimal32`, `_Decimal64` and `_Decimal128` programs on every back end,
//! under the GCC identity on x86-64 Linux. `decimal_float.c` prints BID
//! encodings, which must equal `decimal_float.expected`, GCC 13.3's output,
//! and the host GCC's output where it is GCC 13 and builds the program. The
//! halves of `decimal_float_abi.c` built by bcc's back ends and by GCC are
//! linked in every pairing, so decimal arguments, results, members and
//! variadic arguments pass as GCC passes them.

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

    const GCC: &str = "--compiler-identity=gcc";
    /// The target that has the decimal types, whatever the host's default.
    const TARGET: &str = "--target=x86_64-unknown-linux-gnu";

    /// Conversions, folded constants, arithmetic and special values give
    /// GCC's encodings, interpreted before and after optimization and built
    /// through LLVM and the native back end.
    #[test]
    fn decimal_programs_match_gcc() {
        program_matches_gcc("decimal_float");
    }

    /// Every truth test of a decimal value (`!`, `if`, the loops, `?:`,
    /// `&&`, `||`, `_Bool`, `__builtin_expect`) calls libgcc's comparison
    /// with zero: every zero encoding is false, and a NaN true.
    #[test]
    fn decimal_truth_values_match_gcc() {
        program_matches_gcc("decimal_float_truth");
    }

    /// Decimal values meet `_Float16` excess precision, binary and GNU
    /// integer complex types, `__real__`, `__imag__` and GCC's builtins as in
    /// GCC, at run time and in static initializers.
    #[test]
    fn decimal_mixed_conversions_match_gcc() {
        program_matches_gcc("decimal_float_mixed");
    }

    /// A cast between a binary and a decimal floating type converted on
    /// takes GCC's folded value, which skips the cast.
    #[test]
    fn decimal_cast_chains_match_gcc() {
        program_matches_gcc("decimal_float_casts");
    }

    /// GCC's decimal builtins (constructors, `fabs`, classification) and
    /// `__builtin_tgmath` with decimal arguments, folded and at run time.
    #[test]
    fn decimal_builtins_match_gcc() {
        program_matches_gcc("decimal_float_builtins");
    }

    /// The classifications GCC 13 fails on with an internal error take
    /// their C23 values, folded and at run time; the host GCC does not
    /// compile the program, so only the expected output is checked.
    #[test]
    fn decimal_classifications_gcc_fails_on() {
        program_matches_gcc("decimal_float_classify");
    }

    /// Classifying a decimal signaling NaN leaves libgcc's invalid flag
    /// clear (C23 §F.3 paragraph 6): compiled code reads the encoding
    /// rather than calling libgcc's comparisons, and so does the
    /// interpreter, which keeps libgcc's flags.
    #[test]
    fn decimal_classifications_raise_no_exception() {
        program_matches_gcc("decimal_float_flags");
    }

    /// Arithmetic and conversions in each of libgcc's five decimal rounding
    /// modes give libgcc's encodings and raise its exception flags, the
    /// interpreter's copy of its routines included.
    #[test]
    fn decimal_rounding_modes_match_gcc() {
        program_matches_gcc("decimal_float_rounding");
    }

    /// A conversion to an integer type narrower than `int` calls libgcc's
    /// routine of the destination's signedness, as GCC's code does, so the
    /// values and flags of in-range, out-of-range and negative values match
    /// GCC's in every arm.
    #[test]
    fn decimal_narrow_conversions_match_gcc() {
        program_matches_gcc("decimal_float_narrow");
    }

    /// libgcc's flag and mode functions (`__dfp_clear_except`,
    /// `__dfp_test_except`, `__dfp_raise_except`, `__dfp_set_round`,
    /// `__dfp_get_round`) behave as libgcc's in every arm.
    #[test]
    fn decimal_exception_flags_match_gcc() {
        program_matches_gcc("decimal_float_exceptions");
    }

    /// The interpreter stores a decimal rounding mode libgcc does not
    /// define, as libgcc does, but refuses by name an operation that would
    /// round in it, where libgcc reads past its tables; a conversion that
    /// cannot round (`int` to `_Decimal64`, `long` to `_Decimal128`, a
    /// wider decimal format) still runs, since libgcc's takes no mode. The
    /// binary floating environment is a separate one, which the
    /// interpreter keeps beside the decimal one: a program may change
    /// both. C23's `fe_dec_setround`, which glibc lacks, is refused by
    /// name.
    #[test]
    fn interpreter_refuses_environments_it_does_not_model() {
        if !linux_x86_64() {
            return;
        }
        for (body, refusal) in [
            (
                "__dfp_set_round(5); if (__dfp_get_round() != 5) return 1; volatile _Decimal64 a \
                 = 1.DD; a = a / 3.DD;",
                "a decimal floating operation in a rounding mode libgcc does not define",
            ),
            (
                "__dfp_set_round(-1); volatile _Decimal64 a = 1.DD; return a < 2.DD && (int) a == \
                 1 ? 3 : 4;",
                "",
            ),
            (
                "__dfp_set_round(-1); volatile int i = 42; volatile long l = -7; volatile \
                 _Decimal32 f = 2.DF; volatile _Decimal64 d = i; volatile _Decimal128 q = l; q = \
                 f; d = f; q = d; return d == 2.DD && q == 2.DL ? 3 : 4;",
                "",
            ),
            (
                "__dfp_set_round(-1); volatile int i = 42; volatile _Decimal32 f = i;",
                "a decimal floating operation in a rounding mode libgcc does not define",
            ),
            (
                "return fesetround(FE_UPWARD) == 0 && fegetround() == FE_UPWARD ? 3 : 4;",
                "",
            ),
            (
                "volatile double x = 1.0; feclearexcept(FE_ALL_EXCEPT); x = x / 3.0; return \
                 fetestexcept(FE_INEXACT) ? 3 : 4;",
                "",
            ),
            // Both environments at once: libgcc's decimal mode rounds the
            // decimal quotient down, the binary mode the binary one up.
            (
                "__dfp_set_round(3); fesetround(FE_UPWARD); volatile _Decimal64 a = 1.DD; a = a \
                 / 3.DD; volatile double b = 1.0; b = b / 3.0; return __dfp_get_round() == 3 && \
                 fegetround() == FE_UPWARD && a < 0.3333333333333334DD && b > \
                 0x1.5555555555555p-2 ? 3 : 4;",
                "",
            ),
            (
                "return fe_dec_setround(1);",
                "fe_dec_setround, of the floating-point environment",
            ),
        ] {
            let source = temporary("environment.c");
            std::fs::write(
                &source,
                format!(
                    "#include <fenv.h>\nextern void __dfp_set_round(int);\nextern int \
                     __dfp_get_round(void);\nint fe_dec_setround(int);\nint main(void) {{ {body} \
                     return 0; }}\n"
                ),
            )
            .unwrap();
            let output = bcc(&[GCC, TARGET, source.to_str().unwrap(), "--interpret"]);
            std::fs::remove_file(source).unwrap();
            let stderr = text(&output.stderr);
            if refusal.is_empty() {
                // Comparisons and conversions to integers do not round.
                assert_eq!(output.status.code(), Some(3), "{body}: {stderr}");
            } else {
                assert_eq!(output.status.code(), Some(70), "{body}: {stderr}");
                assert!(stderr.contains(refusal), "{body}: {stderr}");
            }
        }
    }

    /// The program `name.c` prints `name.expected`, GCC 13.3's output, in
    /// every arm: the interpreter, LLVM and the native back end, each with
    /// and without bcc's optimizer.
    fn program_matches_gcc(name: &str) {
        if !linux_x86_64() {
            return;
        }
        let source = fixture(&format!("{name}.c"));
        let expected = std::fs::read_to_string(fixture(&format!("{name}.expected"))).unwrap();
        if host_gcc_is_13() && host_gcc_compiles(&source, &[]) {
            assert_eq!(reference(&[&source]), expected, "the host GCC");
        }
        for flags in [
            &["--interpret", "--opt=none"][..],
            &["--interpret", "--opt=bcc"],
        ] {
            let output = bcc(&[&[GCC, TARGET, &source][..], flags].concat());
            assert_eq!(
                output.status.code(),
                Some(0),
                "{flags:?}: {}",
                text(&output.stderr)
            );
            assert_eq!(text(&output.stdout), expected, "{flags:?}");
        }
        for flags in [
            &["-O0"][..],
            &["-O2"],
            &["--backend=llvm", "--opt=bcc"],
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
        ] {
            let executable = temporary("decimal.exe");
            let built = bcc(&[
                &[GCC, TARGET, &source, "-o", executable.to_str().unwrap()][..],
                flags,
            ]
            .concat());
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            assert_eq!(text(&run.stdout), expected, "{flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// Scalars in vector registers and on the stack, structures in SSE
    /// registers and in memory, and variadic arguments pass between halves
    /// built by bcc's LLVM and native back ends and by GCC in both
    /// directions.
    #[test]
    fn decimal_arguments_link_with_gcc() {
        if !linux_x86_64() {
            return;
        }
        let source = fixture("decimal_float_abi.c");
        let expected = std::fs::read_to_string(fixture("decimal_float_abi.expected")).unwrap();
        let gcc = host_gcc_compiles(&source, &[]);
        if gcc {
            assert_eq!(reference(&[&source]), expected, "the host GCC");
        }
        let bcc_binary = env!("CARGO_BIN_EXE_bcc-rust");
        let llvm = [bcc_binary, GCC, "--backend=llvm"];
        let native = [bcc_binary, GCC, "--backend=native"];
        let optimized = [bcc_binary, GCC, "--backend=native", "--opt=bcc"];
        let mut compilers: Vec<&[&str]> = vec![&llvm, &native, &optimized];
        if gcc {
            compilers.push(&["gcc", "-O1"]);
        }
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
        for callee in &compilers {
            let definitions = half(callee, "-DCALLEE_ONLY");
            for caller in &compilers {
                let checks = half(caller, "-DCALLER_ONLY");
                let executable = temporary("abi.exe");
                // The decimal routines are libgcc's.
                let linked = bcc(&[
                    GCC,
                    definitions.to_str().unwrap(),
                    checks.to_str().unwrap(),
                    "-o",
                    executable.to_str().unwrap(),
                ]);
                assert!(linked.status.success(), "{}", text(&linked.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(text(&run.stdout), expected, "{callee:?} {caller:?}");
                std::fs::remove_file(executable).unwrap();
                std::fs::remove_file(checks).unwrap();
            }
            std::fs::remove_file(definitions).unwrap();
        }
        let output = bcc(&[GCC, "--interpret", &source]);
        assert_eq!(text(&output.stdout), expected, "interpreted");
    }

    fn linux_x86_64() -> bool {
        cfg!(all(
            target_arch = "x86_64",
            target_os = "linux",
            target_env = "gnu"
        ))
    }

    fn fixture(name: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/programs")
            .join(name)
            .to_str()
            .unwrap()
            .to_owned()
    }

    /// Whether the host `gcc` is GCC 13, whose output the expected files
    /// hold: another release folds constants and links a libgcc that may
    /// differ from GCC 13's in the cases bcc copies.
    fn host_gcc_is_13() -> bool {
        Command::new("gcc")
            .arg("-dumpversion")
            .output()
            .is_ok_and(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .trim()
                    .split('.')
                    .next()
                    == Some("13")
            })
    }

    /// Whether the host GCC builds `source`: GCC has the decimal types on
    /// x86-64 Linux when it was configured with them, as distributions do.
    fn host_gcc_compiles(source: &str, defines: &[&str]) -> bool {
        let object = temporary("probe.o");
        let built = Command::new("gcc")
            .args(defines)
            .args([source, "-c", "-o", object.to_str().unwrap()])
            .output()
            .is_ok_and(|output| output.status.success());
        if object.exists() {
            std::fs::remove_file(object).unwrap();
        }
        built
    }

    /// The output of `source` built by the host GCC.
    fn reference(source: &[&str]) -> String {
        let executable = temporary("reference.exe");
        let built = Command::new("gcc")
            .args(source)
            .args(["-std=gnu17", "-O0", "-w", "-o"])
            .arg(&executable)
            .output()
            .unwrap();
        assert!(built.status.success(), "gcc: {}", text(&built.stderr));
        let run = run_native(&mut Command::new(&executable)).unwrap();
        assert_eq!(run.status.code(), Some(0), "gcc");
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
            "bcc-decimal-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
