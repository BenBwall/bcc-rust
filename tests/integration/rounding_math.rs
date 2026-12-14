//! Dynamic rounding modes (`middle-end.md`, "Dynamic rounding modes"):
//! where `#pragma STDC FENV_ACCESS ON` is in effect, or under
//! `-frounding-math`, a floating constant expression in a function that is
//! inexact or raises an exception is evaluated at run time, in the mode the
//! program set; static initializers and constant contexts still fold in
//! the default mode. The pragma holds at file scope until changed and in a
//! compound statement until its end. bcc's optimizer keeps every floating
//! operation, and the LLVM back end makes its constrained operations round
//! dynamically. GCC's `torture/fp-double-convert-float-1`,
//! `fp-uint64-convert-double-1` and `-2` test this.
//!
//! The compile-only checks read no header, so they run on every host; the
//! programs that set the mode through `<fenv.h>` run on Linux x86-64 only.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "CLI tests own process arguments, output and temporary files."
)]
mod tests {
    use std::process::{
        Command,
        Output,
    };

    fn bcc(flags: &[&str], source: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(["--target=x86_64-unknown-linux-gnu", "-w"])
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .output()
            .unwrap()
    }

    /// What `bcc` printed for a compilation that must succeed.
    fn stdout(flags: &[&str], source: &str) -> String {
        let output = bcc(flags, source);
        assert!(
            output.status.success(),
            "{flags:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    /// The body of function `name` in printed IR, from its header to its
    /// closing brace.
    fn function<'t>(text: &'t str, name: &str) -> &'t str {
        let start = text
            .find(&format!("function @{name}("))
            .unwrap_or_else(|| panic!("no {name} in {text}"));
        let rest = &text[start..];
        &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
    }

    const CONSTANTS: &str = "
double third(void) { return 1.0 / 3.0; }
double six(void) { return 2.0 * 3.0; }
float narrowed(void) { return (float) 0.1; }
float sum(void) { return 0.1f + 0.2f; }
double big(void) { return 0x7fffffffffffffffLL; }
double small(void) { return 0x7fffffffLL; }
int compared(void) { return 1.0 / 3.0 > 0.333; }
static double folded = 1.0 / 3.0;
double read(void) { static double local = 1.0 / 3.0; return local + folded; }
int array(void) { int a[(int) (1.0 / 3.0 * 9.0)]; return sizeof a; }
";

    /// Which of [`CONSTANTS`]' functions compute at run time: the inexact
    /// operations and conversions do; the exact product, the exact
    /// conversion, the static initializers and the array bound fold.
    fn assert_dynamic(text: &str, what: &str) {
        for (name, operation) in [
            ("third", "fdiv.f64"),
            ("narrowed", "fptrunc.f32"),
            ("sum", "fadd.f32"),
            ("big", "sitofp.f64"),
            ("compared", "fdiv.f64"),
        ] {
            assert!(
                function(text, name).contains(operation),
                "{what}: {name}: {text}"
            );
        }
        for name in ["six", "small", "array"] {
            let body = function(text, name);
            assert!(
                !body.contains("fdiv") && !body.contains("fmul") && !body.contains("itofp"),
                "{what}: {name}: {text}"
            );
        }
        assert!(!function(text, "read").contains("fdiv"), "{what}: {text}");
        assert!(
            text.contains("= bytes \"555555555555d53f\""),
            "{what}: {text}"
        );
    }

    /// Without the pragma or `-frounding-math` everything folds. Where a
    /// pragma turned access on anywhere in the unit, lowering's own folds
    /// of conversions follow the unit (`Module::dynamic_rounding`), so only
    /// the constants semantic analysis folds are checked there.
    fn assert_folded(text: &str, what: &str, names: &[&str]) {
        for &name in names {
            let body = function(text, name);
            assert!(
                !body.contains("fdiv") && !body.contains("fptrunc") && !body.contains("itofp"),
                "{what}: {name}: {text}"
            );
        }
    }

    #[test]
    fn inexact_constant_expressions_run_where_the_environment_is_accessible() {
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for opt in ["--opt=none", "--opt=bcc"] {
                let pragma = format!("#pragma STDC FENV_ACCESS ON\n{CONSTANTS}");
                assert_dynamic(&stdout(&[identity, opt, "--emit=ir"], &pragma), "pragma");
                assert_dynamic(
                    &stdout(&[identity, opt, "-frounding-math", "--emit=ir"], CONSTANTS),
                    "-frounding-math",
                );
                assert_folded(
                    &stdout(&[identity, opt, "--emit=ir"], CONSTANTS),
                    "default",
                    &["third", "narrowed", "sum", "big", "compared"],
                );
                // `DEFAULT` is `OFF`, and `-ftrapping-math` keeps the
                // flags but not the mode.
                let off = format!(
                    "#pragma STDC FENV_ACCESS ON\n#pragma STDC FENV_ACCESS DEFAULT\n{CONSTANTS}"
                );
                assert_folded(
                    &stdout(&[identity, opt, "--emit=ir"], &off),
                    "DEFAULT",
                    &["third", "narrowed", "sum", "compared"],
                );
            }
        }
    }

    /// The pragma holds at file scope from where it stands, and in a
    /// compound statement to its end.
    #[test]
    fn the_pragma_is_scoped_to_its_block_and_to_the_rest_of_the_file() {
        let source = "
double before(void) { return 1.0 / 3.0; }
double block(void) {
#pragma STDC FENV_ACCESS ON
    return 1.0 / 3.0;
}
double nested(void) {
    double x;
    {
#pragma STDC FENV_ACCESS ON
        x = 1.0 / 3.0;
    }
    return x + 2.0 / 3.0;
}
#pragma STDC FENV_ACCESS ON
double after(void) { return 1.0 / 3.0; }
double off(void) {
#pragma STDC FENV_ACCESS OFF
    return 1.0 / 3.0;
}
#pragma STDC FENV_ACCESS OFF
double last(void) { return 1.0 / 3.0; }
";
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            let text = stdout(&[identity, "--emit=ir"], source);
            for (name, divisions) in [
                ("before", 0),
                ("block", 1),
                ("nested", 1),
                ("after", 1),
                ("off", 0),
                ("last", 0),
            ] {
                assert_eq!(
                    function(&text, name).matches("fdiv").count(),
                    divisions,
                    "{identity}: {name}: {text}"
                );
            }
            // `-frounding-math` covers every function, `OFF` included.
            let text = stdout(&[identity, "-frounding-math", "--emit=ir"], source);
            for name in ["before", "block", "after", "off", "last"] {
                assert!(function(&text, name).contains("fdiv"), "{identity}: {name}");
            }
        }
    }

    /// Clang refuses a pragma after a block's first item or inside a
    /// declaration; GCC ignores the pragma wherever it stands, and bcc
    /// still applies it to the enclosing block.
    #[test]
    fn a_misplaced_pragma_is_refused_as_clang_refuses_it() {
        let source = "
double late(double a) {
    double x = a;
#pragma STDC FENV_ACCESS ON
    return x + 1.0 / 3.0;
}
struct s {
#pragma STDC FENV_ACCESS ON
    int member;
};
";
        let output = bcc(&["--compiler-identity=clang", "--emit=ir"], source);
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stderr
                .matches(
                    "'#pragma STDC FENV_ACCESS' can only appear at file scope or at the start of \
                     a compound statement"
                )
                .count(),
            2,
            "{stderr}"
        );
        let text = stdout(&["--compiler-identity=gcc", "--emit=ir"], source);
        assert!(function(&text, "late").contains("fdiv"), "{text}");
    }

    /// The options: `-frounding-math` and its negation under both
    /// identities, `-ffast-math`, which turns it off (GCC's `-fno-fast-math`
    /// gives it back, Clang's does not), and Clang's `-ffp-model=strict`.
    #[test]
    fn the_options_turn_rounding_math_on_and_off_as_each_compiler_does() {
        let source = "double third(void) { return 1.0 / 3.0; }\n";
        let dynamic = |flags: &[&str]| {
            let mut arguments = flags.to_vec();
            arguments.push("--emit=ir");
            stdout(&arguments, source).contains("fdiv")
        };
        for (flags, expected) in [
            (&["-frounding-math"][..], true),
            (&["-frounding-math", "-fno-rounding-math"], false),
            (&["-frounding-math", "-ffast-math"], false),
            (&["-ffast-math", "-frounding-math"], true),
            (
                &[
                    "--compiler-identity=gcc",
                    "-frounding-math",
                    "-ffast-math",
                    "-fno-fast-math",
                ],
                true,
            ),
            (
                &[
                    "--compiler-identity=clang",
                    "-frounding-math",
                    "-ffast-math",
                    "-fno-fast-math",
                ],
                false,
            ),
            (&["-ftrapping-math"], false),
        ] {
            assert_eq!(dynamic(flags), expected, "{flags:?}");
        }
        let directory = std::env::temp_dir().join(format!("rounding-math-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("third.c");
        std::fs::write(&path, source).unwrap();
        for (mode, model, expected) in [
            ("--clang-mode", "-ffp-model=strict", true),
            ("--clang-mode", "-ffp-model=precise", false),
            ("--gcc-mode", "-frounding-math", true),
            ("--gcc-mode", "-fno-rounding-math", false),
            ("--clang-mode", "-frounding-math", true),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .args([mode, model, "-S", "-o", "-"])
                .arg(&path)
                .current_dir(&directory)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success(),
                "{mode} {model}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(text.contains("divsd"), expected, "{mode} {model}: {text}");
        }
        // `cl`'s `/fp:strict` and `/fp:except` are taken now.
        for model in ["/fp:strict", "/fp:except", "/fp:strict /fp:precise"] {
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .arg("--msvc-mode")
                .args(model.split(' '))
                .args(["/c", "/Fothird.obj"])
                .arg(&path)
                .current_dir(&directory)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{model}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        drop(std::fs::remove_dir_all(&directory));
    }

    /// The LLVM back end rounds its constrained operations dynamically
    /// where the mode may change, and to nearest where only the flags are
    /// kept.
    #[test]
    fn llvm_rounds_dynamically_where_the_mode_may_change() {
        let source = "double scale(double x, long long n) { return x * 3.0 + n; }\n";
        for flags in [
            &["-frounding-math"][..],
            &["--compiler-identity=gcc", "-frounding-math", "--opt=bcc"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--emit=llvm");
            let text = stdout(&arguments, source);
            assert!(text.contains("round.dynamic"), "{flags:?}: {text}");
            assert!(!text.contains("round.tonearest"), "{flags:?}: {text}");
            assert!(text.contains("strictfp"), "{flags:?}: {text}");
        }
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{source}");
        assert!(stdout(&["--emit=llvm"], &pragma).contains("round.dynamic"));
        let text = stdout(&["-ftrapping-math", "--emit=llvm"], source);
        assert!(text.contains("round.tonearest"), "{text}");
        assert!(!text.contains("round.dynamic"), "{text}");
        // A `__bf16` value keeps LLVM's ordinary operations, which would
        // round to nearest: refused by name.
        let output = bcc(
            &["-frounding-math", "--emit=llvm"],
            "__bf16 half(float x) { return x; }\n",
        );
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("__bf16"),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The constants of GCC's `torture/fp-double-convert-float-1` and
    /// `fp-uint64-convert-double-1`, converted in each rounding mode at run
    /// time, on both back ends with and without bcc's optimizer and at
    /// LLVM's `-O2`, under both identities.
    const MODES: &str = r#"#include <fenv.h>
#include <stdio.h>
#include <string.h>
static unsigned bits32(float f) { unsigned u; memcpy(&u, &f, 4); return u; }
static unsigned long long bits64(double d) { unsigned long long u; memcpy(&u, &d, 8); return u; }
int main(void) {
    static const int modes[] = { FE_TONEAREST, FE_UPWARD, FE_DOWNWARD, FE_TOWARDZERO };
    for (int i = 0; i < 4; i++) {
        fesetround(modes[i]);
        feclearexcept(FE_ALL_EXCEPT);
        float f = 1.3;
        unsigned long long x = 0x7fffffffffffffff;
        double d = x;
        double third = 1.0 / 3.0;
        int inexact = !!fetestexcept(FE_INEXACT);
        printf("%08x %016llx %016llx %d\n", bits32(f), bits64(d), bits64(third), inexact);
    }
    return 0;
}
"#;

    #[test]
    fn constants_convert_in_the_mode_the_program_set() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let expected = "3fa66666 43e0000000000000 3fd5555555555555 1\n3fa66667 43e0000000000000 \
                        3fd5555555555556 1\n3fa66666 43dfffffffffffff 3fd5555555555555 \
                        1\n3fa66666 43dfffffffffffff 3fd5555555555555 1\n";
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for (what, printed) in run_arms(&[identity, "-frounding-math"], MODES) {
                assert_eq!(printed, expected, "{what}");
            }
        }
    }

    /// Every arm: the interpreter with and without bcc's optimizer, LLVM
    /// at `-O0` and `-O2` with and without it, and the native back end with
    /// and without it.
    const ARMS: [&[&str]; 7] = [
        &["--interpret"],
        &["--interpret", "--opt=bcc"],
        &["--backend", "llvm", "--opt=none", "--llvm-opt=O0"],
        &["--backend", "llvm", "--opt=bcc", "--llvm-opt=O2"],
        &["--backend", "llvm", "--opt=none", "--llvm-opt=O2"],
        &["--backend", "native", "--opt=none"],
        &["--backend", "native", "--opt=bcc"],
    ];

    /// What `source` prints in each of [`ARMS`] under `flags`, with the arm.
    fn run_arms(flags: &[&str], source: &str) -> Vec<(String, String)> {
        let mut printed = Vec::new();
        for (index, arm) in ARMS.iter().enumerate() {
            let path = std::env::temp_dir().join(format!(
                "rounding-math-{}-{}-{index}",
                std::process::id(),
                flags.join("").replace(['-', '='], ""),
            ));
            let mut arguments = flags.to_vec();
            arguments.extend_from_slice(arm);
            let interpret = arm.contains(&"--interpret");
            if !interpret {
                arguments.extend(["-o", path.to_str().unwrap(), "-lm"]);
            }
            let output = bcc(&arguments, source);
            let stdout = if interpret {
                output.stdout
            } else {
                assert!(
                    output.status.success(),
                    "{arguments:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let run = Command::new(&path).output().unwrap();
                std::fs::remove_file(&path).unwrap();
                run.stdout
            };
            printed.push((
                format!("{arguments:?}: {}", String::from_utf8_lossy(&output.stderr)),
                String::from_utf8(stdout).unwrap(),
            ));
        }
        printed
    }

    /// `<fenv.h>`'s functions over glibc's layouts: the mode, the flags one
    /// by one and saved in a `fexcept_t`, whole environments saved, held,
    /// restored and merged, `FE_DFL_ENV`, and `printf`'s last digit in each
    /// mode, the same in the interpreter as in compiled code.
    const ENVIRONMENT: &str = r#"#include <fenv.h>
#include <math.h>
#include <stdio.h>
static volatile double one = 1.0, three = 3.0, tiny = 0x1p-1060, huge = 0x1p1023, zero = 0.0;
static volatile long double wide = 1.0L;
static volatile float single = 16777217.0f;
int main(void) {
    static const int modes[] = { FE_TONEAREST, FE_UPWARD, FE_DOWNWARD, FE_TOWARDZERO };
    for (int i = 0; i < 4; i++) {
        if (fesetround(modes[i]) != 0 || fegetround() != modes[i])
            return 1;
        feclearexcept(FE_ALL_EXCEPT);
        double third = one / three;
        long double wide_third = wide / 3.0L;
        float narrowed = (float) third;
        long long big = 0x7fffffffffffffffLL;
        double converted = (double) big;
        printf("%a %La %a %a %.3f %.1e %x\n", third, wide_third, narrowed, converted, third,
               -third, fetestexcept(FE_ALL_EXCEPT));
        feclearexcept(FE_ALL_EXCEPT);
        volatile double r = tiny * tiny;
        int underflow = fetestexcept(FE_UNDERFLOW | FE_INEXACT);
        r = huge * huge;
        int overflow = fetestexcept(FE_OVERFLOW);
        r = one / zero;
        int pole = fetestexcept(FE_DIVBYZERO);
        r = zero / zero;
        int invalid = fetestexcept(FE_INVALID);
        printf("%x %x %x %x %a %a %ld\n", underflow, overflow, pole, invalid, sqrt(three),
               rint(2.5), lrint(-2.5));
    }
    fesetround(FE_TONEAREST);
    fexcept_t saved;
    feclearexcept(FE_ALL_EXCEPT);
    feraiseexcept(FE_OVERFLOW | FE_INEXACT);
    fegetexceptflag(&saved, FE_ALL_EXCEPT);
    feclearexcept(FE_ALL_EXCEPT);
    fesetexceptflag(&saved, FE_OVERFLOW);
    printf("%x\n", fetestexcept(FE_ALL_EXCEPT));
    fenv_t environment;
    fesetround(FE_DOWNWARD);
    feholdexcept(&environment);
    volatile double held = one / three;
    printf("%x %x\n", fetestexcept(FE_ALL_EXCEPT), fegetround());
    feupdateenv(&environment);
    printf("%x %x %a\n", fetestexcept(FE_ALL_EXCEPT), fegetround(), held);
    fesetenv(FE_DFL_ENV);
    printf("%x %x %d\n", fetestexcept(FE_ALL_EXCEPT), fegetround(), fesetround(42));
    fegetenv(&environment);
    fesetround(FE_UPWARD);
    feraiseexcept(FE_INVALID);
    fesetenv(&environment);
    printf("%x %x %a\n", fetestexcept(FE_ALL_EXCEPT), fegetround(), (double) single);
    return 0;
}
"#;

    #[test]
    fn every_arm_keeps_the_programs_environment() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        // The pragma under one identity, the option under the other: a
        // program that changes the mode must make its environment
        // accessible, or the compilers fold `rint (2.5)` to nearest.
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{ENVIRONMENT}");
        for (flags, source) in [
            (
                &["--compiler-identity=gcc", "-frounding-math"][..],
                ENVIRONMENT,
            ),
            (&["--compiler-identity=clang"], pragma.as_str()),
        ] {
            let printed = run_arms(flags, source);
            let (reference_arm, reference) = &printed[printed.len() - 2];
            assert_eq!(
                reference.lines().count(),
                13,
                "{reference_arm}: {reference}"
            );
            for (what, output) in &printed {
                assert_eq!(output, reference, "{what} against {reference_arm}");
            }
        }
    }

    /// An exact zero sum of opposite signs is `-0` rounding downward:
    /// semantic analysis does not fold one where the mode may change, and
    /// LLVM, which folds it to `+0` at `-O2`, sees no constant operand.
    const ZEROS: &str = r#"#include <fenv.h>
#include <stdio.h>
#include <string.h>
int main(void) {
    fesetround(FE_DOWNWARD);
    double t = -0.0, r = -0.0;
    r -= t;
    double u = 0.0, v = -0.0;
    u += v;
    long double a = -0.0L, b = -0.0L;
    b -= a;
    double w = 1.5 - 1.5;
    unsigned char c[10];
    memcpy(c, &b, 10);
    printf("%a %a %x %a\n", r, u, c[9], w);
    return 0;
}
"#;

    #[test]
    fn a_zero_sum_takes_the_sign_of_the_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        for (what, printed) in run_arms(&["-frounding-math"], ZEROS) {
            assert_eq!(printed, "-0x0p+0 -0x0p+0 80 -0x0p+0\n", "{what}");
        }
    }

    /// What the interpreter cannot compute in another mode it refuses by
    /// name, and it cannot report the flags after it; a trap is refused
    /// too.
    #[test]
    fn the_interpreter_refuses_what_it_cannot_round_or_flag() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        for (body, refusal) in [
            (
                "fesetround(FE_UPWARD); volatile long double x = 2.0L; x = sinl(x);",
                "a long double math function in a rounding mode other than to nearest",
            ),
            (
                "volatile __float128 q = 1; q = q / 3; return fetestexcept(FE_INEXACT);",
                "the floating exception flags after __float128 arithmetic",
            ),
            (
                "fesetround(FE_DOWNWARD); volatile __float128 q = 1; q = q / 3;",
                "__float128 arithmetic in a rounding mode other than to nearest",
            ),
            (
                "feenableexcept(FE_INVALID);",
                "a floating exception that traps (feenableexcept)",
            ),
        ] {
            let source = format!(
                "#define _GNU_SOURCE\n#include <fenv.h>\n#include <math.h>\nint main(void) {{ \
                 {body} feclearexcept(FE_ALL_EXCEPT); return fetestexcept(FE_ALL_EXCEPT); }}\n"
            );
            let output = bcc(&["--interpret"], &source);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(70), "{body}: {stderr}");
            assert!(stderr.contains(refusal), "{body}: {stderr}");
        }
        // Clearing every flag forgets the operation whose flags are unknown.
        let output = bcc(
            &["--interpret"],
            "#include <fenv.h>\nint main(void) { volatile __float128 q = 1; q = q / 3; \
             feclearexcept(FE_ALL_EXCEPT); return fetestexcept(FE_ALL_EXCEPT); }\n",
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
