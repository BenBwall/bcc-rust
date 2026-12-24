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
    /// operations and conversions do, the array bound's included; the exact
    /// product, the exact conversion and the static initializers fold.
    fn assert_dynamic(text: &str, what: &str) {
        for (name, operation) in [
            ("third", "fdiv.f64"),
            ("narrowed", "fptrunc.f32"),
            ("sum", "fadd.f32"),
            ("big", "sitofp.f64"),
            ("compared", "fdiv.f64"),
            // A function evaluates an array bound at run time, so the bound
            // with an inexact quotient makes a variable length array.
            ("array", "fdiv.f64"),
        ] {
            assert!(
                function(text, name).contains(operation),
                "{what}: {name}: {text}"
            );
        }
        for name in ["six", "small"] {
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

    /// `nearbyint` and `cbrt` compute in the rounding mode, but LLVM
    /// declares them reading no memory, and would merge two calls of one
    /// operand across `fesetround` or hoist one out of a loop that changes
    /// the mode: where the environment is accessible the LLVM back end
    /// declares them `nobuiltin`, so LLVM knows them by name only.
    #[test]
    fn rounding_dependent_library_calls_stay_in_their_modes() {
        let source = "double nearbyint(double); float cbrtf(float); double rint(double);\ndouble \
                      f(double x) { return nearbyint(x) + cbrtf(x) + rint(x); }\n";
        let declaration = |text: &str, name: &str| {
            let line = text
                .lines()
                .find(|line| line.starts_with("declare") && line.contains(&format!("@{name}(")))
                .unwrap_or_else(|| panic!("no {name} in {text}"));
            let group = line.rsplit(' ').next().unwrap();
            group.starts_with('#').then(|| {
                text.lines()
                    .find(|attributes| attributes.starts_with(&format!("attributes {group} = ")))
                    .unwrap()
                    .to_owned()
            })
        };
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{source}");
        for (flags, source) in [
            (&["-frounding-math"][..], source),
            (&["--compiler-identity=gcc", "-frounding-math"], source),
            (&[], pragma.as_str()),
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--emit=llvm");
            let text = stdout(&arguments, source);
            for name in ["nearbyint", "cbrtf"] {
                let attributes = declaration(&text, name).unwrap_or_default();
                assert!(attributes.contains("nobuiltin"), "{flags:?} {name}: {text}");
            }
            let rint = declaration(&text, "rint").unwrap_or_default();
            assert!(!rint.contains("nobuiltin"), "{flags:?}: {text}");
        }
        let text = stdout(&["--emit=llvm"], source);
        assert!(!text.contains("nobuiltin"), "{text}");
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let program = r#"#include <fenv.h>
#include <math.h>
#include <stdio.h>
#pragma STDC FENV_ACCESS ON
int main(void) {
    static const int modes[] = { FE_TONEAREST, FE_UPWARD, FE_DOWNWARD, FE_TOWARDZERO };
    for (int i = 0; i < 4; i++) {
        fesetround(modes[i]);
        printf("%g %g ", nearbyint(0.5), nearbyintf(-1.5f));
    }
    fesetround(FE_UPWARD);
    double up = nearbyint(2.5);
    fesetround(FE_TONEAREST);
    printf("%g %g\n", up, nearbyint(2.5));
    return 0;
}
"#;
        for (what, printed) in run_arms(&[], program) {
            assert_eq!(printed, "0 -2 1 -1 0 -2 0 -1 3 2\n", "{what}");
        }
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
        // Tests with the same flags run in parallel: each program gets a
        // name of its own.
        static PROGRAMS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let mut printed = Vec::new();
        for arm in ARMS {
            let index = PROGRAMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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

    /// The types the interpreter computes in software round in the
    /// program's mode, as libgcc's routines read it from MXCSR: `__float128`
    /// arithmetic, its conversions, `sqrtf128` and `rintf128`, `_Float16`
    /// conversions, and the `long double` functions whose result no mode
    /// changes (`floorl`, `fmodl`). The values are GCC 13's and every arm's.
    const SOFTWARE: &str = r#"#include <fenv.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#pragma STDC FENV_ACCESS ON
__float128 sqrtf128(__float128);
__float128 rintf128(__float128);
static volatile __float128 one = 1, three = 3, big = 0x1p16000Q;
static volatile double tenth = 0.1;
static volatile long long most = 0x7fffffffffffffffLL;
static volatile long double wide = -2.5L;
static void quad(__float128 x) {
    unsigned char b[16];
    memcpy(b, &x, 16);
    for (int i = 15; i >= 0; i--) printf("%02x", b[i]);
    printf(" ");
}
int main(void) {
    static const int modes[] = { FE_TONEAREST, FE_UPWARD, FE_DOWNWARD, FE_TOWARDZERO };
    for (int m = 0; m < 4; m++) {
        fesetround(modes[m]);
        quad(one / three);
        quad(one - three / three);
        quad(big * big);
        quad((__float128) most * 3);
        quad(sqrtf128(three));
        quad(rintf128(three / 2 + 1));
        _Float16 h = (_Float16) (one / three), g = (_Float16) tenth, k = (_Float16) most;
        printf("%a %a %La %a %a %a %La %La\n", (double) (one / three), (double) (float) (one / three),
               (long double) (one / three), (double) h, (double) g, (double) k, floorl(wide),
               fmodl(wide, 2));
    }
    fesetround(FE_TONEAREST);
    return 0;
}
"#;

    #[test]
    fn software_types_compute_in_the_programs_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let expected = "\
3ffd5555555555555555555555555555 00000000000000000000000000000000 7fff0000000000000000000000000000 \
                        403f7ffffffffffffffd000000000000 3fffbb67ae8584caa73b25742d7078b8 \
                        40000000000000000000000000000000 0x1.5555555555555p-2 0x1.555556p-2 \
                        0xa.aaaaaaaaaaaaaabp-5 0x1.554p-2 0x1.998p-4 inf -0xcp-2 -0x8p-4
3ffd5555555555555555555555555556 00000000000000000000000000000000 7fff0000000000000000000000000000 \
                        403f7ffffffffffffffd000000000000 3fffbb67ae8584caa73b25742d7078b9 \
                        40008000000000000000000000000000 0x1.5555555555556p-2 0x1.555556p-2 \
                        0xa.aaaaaaaaaaaaaabp-5 0x1.558p-2 0x1.99cp-4 inf -0xcp-2 -0x8p-4
3ffd5555555555555555555555555555 80000000000000000000000000000000 7ffeffffffffffffffffffffffffffff \
                        403f7ffffffffffffffd000000000000 3fffbb67ae8584caa73b25742d7078b8 \
                        40000000000000000000000000000000 0x1.5555555555555p-2 0x1.555554p-2 \
                        0xa.aaaaaaaaaaaaaaap-5 0x1.554p-2 0x1.998p-4 0x1.ffcp+15 -0xcp-2 -0x8p-4
3ffd5555555555555555555555555555 00000000000000000000000000000000 7ffeffffffffffffffffffffffffffff \
                        403f7ffffffffffffffd000000000000 3fffbb67ae8584caa73b25742d7078b8 \
                        40000000000000000000000000000000 0x1.5555555555555p-2 0x1.555554p-2 \
                        0xa.aaaaaaaaaaaaaaap-5 0x1.554p-2 0x1.998p-4 0x1.ffcp+15 -0xcp-2 -0x8p-4
";
        assert_every_arm(&[], SOFTWARE, expected);
        // `__bf16`, which the LLVM back end refuses in strict code, in the
        // interpreter and the native back end alike.
        let source = "#include <fenv.h>\n#include <stdio.h>\n#pragma STDC FENV_ACCESS ON\nstatic \
                      volatile double tenth = 0.1;\nint main(void) {\n  fesetround(FE_UPWARD);\n  \
                      printf(\"%a \", (double) (__bf16) tenth);\n  fesetround(FE_DOWNWARD);\n  \
                      printf(\"%a\\n\", (double) (__bf16) tenth);\n  return 0;\n}\n";
        for (index, arm) in ARMS.iter().enumerate() {
            if arm.contains(&"llvm") {
                continue;
            }
            let path = std::env::temp_dir()
                .join(format!("rounding-math-bf16-{}-{index}", std::process::id()));
            let mut arguments = arm.to_vec();
            let interpret = arm.contains(&"--interpret");
            if !interpret {
                arguments.extend(["-o", path.to_str().unwrap(), "-lm"]);
            }
            let output = bcc(&arguments, source);
            assert!(
                output.status.success(),
                "{arguments:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let printed = if interpret {
                output.stdout
            } else {
                let run = Command::new(&path).output().unwrap();
                std::fs::remove_file(&path).unwrap();
                run.stdout
            };
            assert_eq!(
                String::from_utf8(printed).unwrap(),
                "0x1.9ap-4 0x1.98p-4\n",
                "{arguments:?}"
            );
        }
    }

    /// GCC's identity rounds a `_Float16` product's `float` excess as it
    /// lowers it; where the mode may change, an inexact one rounds at run
    /// time, in the program's mode, and only an exact one folds.
    #[test]
    fn an_inexact_half_rounding_waits_for_the_programs_mode() {
        let source = "_Float16 tiny(void) { _Float16 r = ((_Float16) -0x1p-19f) * ((_Float16) \
                      -0x1.8p-11f); return r; }\n_Float16 exact(void) { _Float16 r = ((_Float16) \
                      0x1p-2f) * ((_Float16) 0x1p-3f); return r; }\n";
        for flags in [
            &["--compiler-identity=gcc", "-frounding-math"][..],
            &["--compiler-identity=gcc"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--emit=ir");
            let text = stdout(&arguments, source);
            let rounding = flags.contains(&"-frounding-math");
            assert_eq!(
                function(&text, "tiny").contains("fptrunc.f16"),
                rounding,
                "{flags:?}: {text}"
            );
            assert!(
                function(&text, "exact").contains("fconst.f16 0x2800"),
                "{flags:?}: {text}"
            );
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
                "fesetround(FE_DOWNWARD); volatile __float128 q = 1; q = q / 3; return \
                 fetestexcept(FE_INEXACT);",
                "the floating exception flags after __float128 arithmetic",
            ),
            (
                "int strfromf128(char *, unsigned long, const char *, __float128); \
                 fesetround(FE_DOWNWARD); volatile __float128 q = 1; char text[64]; \
                 strfromf128(text, sizeof text, \"%a\", q);",
                "a __float128 library function in a rounding mode other than to nearest",
            ),
            (
                "feenableexcept(FE_INVALID);",
                "a floating exception that traps (feenableexcept)",
            ),
        ] {
            let source = format!(
                "#define _GNU_SOURCE\n#include <fenv.h>\n#include <math.h>\n#include \
                 <stdlib.h>\nint main(void) {{ {body} feclearexcept(FE_ALL_EXCEPT); return \
                 fetestexcept(FE_ALL_EXCEPT); }}\n"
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

    /// Whether every arm printed `expected`, the interpreter included.
    fn assert_every_arm(flags: &[&str], source: &str, expected: &str) {
        for (what, printed) in run_arms(flags, source) {
            assert_eq!(printed, expected, "{what}");
        }
    }

    /// An array bound in a function is evaluated at execution time: where
    /// the environment is accessible an inexact operation in it keeps no
    /// folded value, so the array has variable length and the bound rounds
    /// in the mode the program set and raises "inexact", as in GCC and
    /// Clang. A run-time bound with a volatile operand, one that would be
    /// a constant to nearest, a `sizeof` of such a type, a pointer to one,
    /// and the other run-time contexts: subscripts, returns, aggregate
    /// initializers, compound literals, arguments, conditions, `switch`,
    /// bit-field stores and statement expressions.
    const CONTEXTS: &str = r#"#include <fenv.h>
#include <stdio.h>
#include <string.h>
#pragma STDC FENV_ACCESS ON
static volatile int n = 1;
#define T (1.0 - 0x1p-54)
static int below(double x) { return x < 1.0; }
static double third(void) { return 1.0 / 3.0; }
static void parameter(int m, int a[m + (int) T][2]) {
    printf("parameter %zu ", sizeof a[0] / sizeof a[0][0]);
}
struct field { unsigned b : 3; };
#define FLAGS() (printf("%x\n", fetestexcept(FE_ALL_EXCEPT)), feclearexcept(FE_ALL_EXCEPT))
static unsigned long long bits(double d) { unsigned long long u; memcpy(&u, &d, 8); return u; }
int main(void) {
    fesetround(FE_DOWNWARD);
    feclearexcept(FE_ALL_EXCEPT);
    { int a[n + (int) T]; printf("vla %zu ", sizeof a / sizeof *a); FLAGS(); }
    { int a[(int) T + 1]; printf("bound %zu ", sizeof a / sizeof *a); FLAGS(); }
    { printf("sizeof %zu ", sizeof (int[n + (int) T])); FLAGS(); }
    { int (*p)[n + (int) T] = 0; printf("pointer %zu ", sizeof *p / sizeof **p); FLAGS(); }
    { int b[4][2]; parameter(1, b); FLAGS(); }
    { int a[3] = { 10, 20, 30 }; printf("subscript %d ", a[(int) (2.0 * T)]); FLAGS(); }
    { printf("return %llx ", bits(third())); FLAGS(); }
    { double a[2] = { 1.0 / 3.0, T }; printf("aggregate %llx ", bits(a[0])); FLAGS(); }
    { double *c = (double[]) { 1.0 / 3.0 }; printf("literal %llx ", bits(*c)); FLAGS(); }
    { printf("argument %d ", below(T)); FLAGS(); }
    { printf("conditional %d ", T < 1.0 ? 1 : 0); FLAGS(); }
    { int k = 0; if (1.0 / 3.0 > 0.33) k = 1; printf("if %d ", k); FLAGS(); }
    { int k = 0; while (T < 1.0 && k < 1) k++; printf("while %d ", k); FLAGS(); }
    { int k; switch ((int) (3.0 * T)) { case 2: k = 2; break; default: k = 9; } printf("switch %d ", k); FLAGS(); }
    { struct field f; f.b = (int) (4.0 * T); printf("bit-field %u ", f.b); FLAGS(); }
    { double e = ({ 1.0 / 3.0; }); printf("statement %llx ", bits(e)); FLAGS(); }
    { printf("generic %d ", _Generic(1.0 / 3.0, double: 1, default: 0)); FLAGS(); }
    return 0;
}
"#;

    #[test]
    fn run_time_contexts_compute_in_the_programs_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let expected = "vla 1 20\nbound 1 20\nsizeof 4 20\npointer 1 20\nparameter 2 \
                        20\nsubscript 20 20\nreturn 3fd5555555555555 20\naggregate \
                        3fd5555555555555 20\nliteral 3fd5555555555555 20\nargument 1 \
                        20\nconditional 1 20\nif 1 20\nwhile 1 20\nswitch 2 20\nbit-field 3 \
                        20\nstatement 3fd5555555555555 20\ngeneric 1 0\n";
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            assert_every_arm(&[identity], CONTEXTS, expected);
        }
        // A static object may not have a variable length type.
        let output = bcc(
            &["--emit=ir"],
            "#pragma STDC FENV_ACCESS ON\nint f(void) { static int s[(int) (1.0 - 0x1p-54) + 1]; \
             return sizeof s; }\n",
        );
        assert!(!output.status.success());
    }

    /// A signal handler starts in the initial environment and its return
    /// gives the interrupted code its own back, as Linux saves the FPU
    /// state in the signal frame; a `longjmp` out of a handler keeps the
    /// handler's environment.
    const SIGNALS: &str = r#"#include <fenv.h>
#include <setjmp.h>
#include <signal.h>
#include <stdio.h>
#pragma STDC FENV_ACCESS ON
static volatile sig_atomic_t mode, flags;
static jmp_buf out;
static void handle(int signal) {
    (void) signal;
    mode = fegetround();
    flags = fetestexcept(FE_ALL_EXCEPT);
    fesetround(FE_DOWNWARD);
    feraiseexcept(FE_INVALID);
}
static void leave(int signal) {
    (void) signal;
    fesetround(FE_TOWARDZERO);
    longjmp(out, 1);
}
int main(void) {
    signal(SIGINT, handle);
    fesetround(FE_UPWARD);
    feclearexcept(FE_ALL_EXCEPT);
    feraiseexcept(FE_DIVBYZERO);
    raise(SIGINT);
    printf("%x %x %x %x\n", mode, flags, fegetround(), fetestexcept(FE_ALL_EXCEPT));
    signal(SIGTERM, leave);
    if (!setjmp(out))
        raise(SIGTERM);
    printf("%x\n", fegetround());
    return 0;
}
"#;

    #[test]
    fn a_signal_handler_has_its_own_environment() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        assert_every_arm(&[], SIGNALS, "0 0 800 4\nc00\n");
    }

    /// `FLT_ROUNDS` follows the mode under the Clang identity, through
    /// `__builtin_flt_rounds`; GCC's is the constant 1.
    const ROUNDS: &str = r#"#include <fenv.h>
#include <float.h>
#include <stdio.h>
#pragma STDC FENV_ACCESS ON
int main(void) {
    static const int modes[] = { FE_TONEAREST, FE_UPWARD, FE_DOWNWARD, FE_TOWARDZERO };
    for (int i = 0; i < 4; i++) {
        fesetround(modes[i]);
        printf("%d ", FLT_ROUNDS);
    }
    fesetround(FE_TONEAREST);
    puts("");
    return 0;
}
"#;

    #[test]
    fn flt_rounds_follows_the_mode_as_each_compiler_defines_it() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        assert_every_arm(&["--compiler-identity=clang"], ROUNDS, "1 2 3 0 \n");
        assert_every_arm(&["--compiler-identity=gcc"], ROUNDS, "1 1 1 1 \n");
        // GCC has no `__builtin_flt_rounds`.
        let output = bcc(
            &["--compiler-identity=gcc", "--emit=ir"],
            "int f(void) { return __builtin_flt_rounds(); }\n",
        );
        assert!(
            !String::from_utf8_lossy(&output.stdout).contains("get_rounding"),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        // WebAssembly has the default mode only.
        let text = stdout(
            &["--target=wasm32-wasip1", "--emit=asm"],
            "int main(void) { return __builtin_flt_rounds(); }\n",
        );
        let main = &text[text.find("(func $main").unwrap_or_else(|| panic!("{text}"))..];
        assert!(main[..main.find("\n  (func").unwrap_or(main.len())].contains("i32.const 1"));
    }

    /// glibc's `printf` raises "invalid" for a signaling NaN it formats.
    const SIGNALING_PRINT: &str = r#"#include <fenv.h>
#include <stdio.h>
#pragma STDC FENV_ACCESS ON
static volatile union { unsigned long long bits; double d; } s = { .bits = 0x7ff0000000000001ULL };
int main(void) {
    feclearexcept(FE_ALL_EXCEPT);
    printf("%a\n", s.d);
    printf("%x\n", fetestexcept(FE_ALL_EXCEPT));
    return 0;
}
"#;

    #[test]
    fn printing_a_signaling_nan_raises_invalid() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        assert_every_arm(&[], SIGNALING_PRINT, "nan\n1\n");
    }

    /// Every spelling of a `long double` math function, the reentrant and
    /// `_Float64x` ones included, stops the interpreter by name in a mode
    /// other than to nearest, where the compiled arms give glibc's result.
    #[test]
    fn long_double_math_under_any_name_is_refused_in_another_mode() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        for call in [
            "int s; x = lgammal_r(x, &s);",
            "x = lgammal(x);",
            "x = expf64x(x);",
            "x = __builtin_sinl(x);",
        ] {
            let source = format!(
                "#define _GNU_SOURCE\n#include <fenv.h>\n#include <math.h>\n#pragma STDC \
                 FENV_ACCESS ON\nint main(void) {{ volatile long double x = -0.5L; \
                 fesetround(FE_DOWNWARD); {call} return 0; }}\n"
            );
            let output = bcc(&["--interpret"], &source);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(70), "{call}: {stderr}");
            assert!(
                stderr.contains("a long double math function in a rounding mode other than"),
                "{call}: {stderr}"
            );
        }
    }

    /// clang-cl's `/fp:` options: the last model decides, `/fp:fast` gives
    /// an earlier `/fp:strict`'s rounding math up and `/fp:precise` keeps
    /// it, as clang-cl 23 does.
    #[test]
    fn clang_cl_fp_models_take_the_last() {
        let directory =
            std::env::temp_dir().join(format!("rounding-math-cl-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("third.c");
        std::fs::write(&path, "double third(void) { return 1.0 / 3.0; }\n").unwrap();
        for (options, divides) in [
            ("/fp:strict", true),
            ("/fp:strict /fp:fast", false),
            ("/fp:strict /fp:precise", true),
            ("/fp:fast /fp:strict", true),
            ("/fp:strict /fp:except-", true),
            ("/fp:except", false),
        ] {
            let listing = directory.join("third.asm");
            drop(std::fs::remove_file(&listing));
            let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                .arg("--clang-cl-mode")
                .args(options.split(' '))
                .args(["/c", "/FA", "/Fothird.obj"])
                .arg(&path)
                .current_dir(&directory)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{options}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let text = std::fs::read_to_string(&listing).unwrap();
            assert_eq!(text.contains("divsd"), divides, "{options}: {text}");
        }
        drop(std::fs::remove_dir_all(&directory));
    }
}
