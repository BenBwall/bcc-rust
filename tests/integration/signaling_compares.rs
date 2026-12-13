//! Signaling floating comparisons (`middle-end.md`, "Signaling floating
//! comparisons"): under the GCC identity C's relational operators raise
//! the invalid exception for a quiet NaN as GCC's code does, and `==`,
//! `!=` and the comparison macros stay quiet; under the Clang identity
//! every comparison is quiet unless the floating environment is
//! observable. GCC's `torture/inf-compare-*`, `pr52451`, `pr91323` and
//! `pr93133` test this.
//!
//! The compile-only checks read no header, so they run on every host; the
//! programs that read the flags through `<fenv.h>` run on Linux x86-64
//! only.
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

    /// The body of function `name` in printed IR or assembly: from its
    /// header to its closing brace or its first return.
    fn function<'t>(text: &'t str, name: &str) -> &'t str {
        let start = text
            .find(&format!("function @{name}("))
            .or_else(|| text.find(&format!("\n{name}:")))
            .unwrap_or_else(|| panic!("no {name} in {text}"));
        let rest = &text[start..];
        let end = ["\n}\n", "\n\tret"]
            .iter()
            .filter_map(|marker| rest.find(marker))
            .min()
            .unwrap_or(rest.len());
        &rest[..end]
    }

    const OPERATORS: &str = "
int lt(double a, double b) { return a < b; }
int le(double a, double b) { return a <= b; }
int gt(double a, double b) { return a > b; }
int ge(double a, double b) { return a >= b; }
int eq(double a, double b) { return a == b; }
int ne(double a, double b) { return a != b; }
int less(double a, double b) { return __builtin_isless(a, b); }
int unordered(double a, double b) { return __builtin_isunordered(a, b); }
";

    /// Lowering flags the relational operators' comparisons under the GCC
    /// identity and nowhere else, unless the floating environment is
    /// observable, where Clang's strict exception behavior signals too.
    #[test]
    fn relational_operators_lower_to_signaling_comparisons_under_gcc() {
        let gcc = stdout(&["--compiler-identity=gcc", "--emit=ir"], OPERATORS);
        for (name, compare) in [
            ("lt", "fcmp.f64 signaling olt"),
            ("le", "fcmp.f64 signaling ole"),
            ("gt", "fcmp.f64 signaling ogt"),
            ("ge", "fcmp.f64 signaling oge"),
            ("eq", "fcmp.f64 oeq"),
            ("ne", "fcmp.f64 une"),
            ("less", "fcmp.f64 olt"),
            ("unordered", "fcmp.f64 uno"),
        ] {
            assert!(function(&gcc, name).contains(compare), "{name}: {gcc}");
        }
        assert_eq!(gcc.matches("signaling").count(), 4, "{gcc}");
        for flags in [
            &["--compiler-identity=clang"][..],
            &["--compiler-identity=tcc"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--emit=ir");
            let text = stdout(&arguments, OPERATORS);
            assert!(!text.contains("signaling"), "{flags:?}: {text}");
        }
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{OPERATORS}");
        let text = stdout(&["--compiler-identity=clang", "--emit=ir"], &pragma);
        assert_eq!(text.matches("signaling").count(), 4, "{text}");
    }

    const SHAPES: &str = "
int guarded(int b, double x) { return b && x < 1.0; }
int disjoint(double x, double y) { return x < y && x > y; }
int apart(double x, double y) { return x < y || x > y; }
int inverse(double x, double y) { return !(x < y); }
int unused(double x, double y) { (void) (x < y); return 0; }
int ranged(double x) { return x < 0.24 || x > 0.26; }
";

    /// The optimizer removes, folds, inverts and merges signaling
    /// comparisons as GCC does under `-ftrapping-math`, but evaluates none
    /// on a path that skipped it, unless `-fno-trapping-math` lets it.
    #[test]
    fn the_optimizer_runs_no_signaling_comparison_the_program_skipped() {
        let text = stdout(
            &["--compiler-identity=gcc", "--opt=bcc", "--emit=ir"],
            SHAPES,
        );
        // `b && x < 1.0` keeps its branch, as GCC's code does.
        let guarded = function(&text, "guarded");
        assert!(guarded.contains("brif"), "{guarded}");
        assert!(!guarded.contains("select"), "{guarded}");
        // The first comparison has already raised the exception for a NaN,
        // so the second may run where it did not: GCC folds the pair too.
        assert!(!function(&text, "disjoint").contains("fcmp"), "{text}");
        assert!(
            function(&text, "apart").contains("fcmp.f64 signaling one"),
            "{text}"
        );
        // A constant number raises nothing, so `x` alone needs the cover.
        assert!(!function(&text, "ranged").contains("brif"), "{text}");
        assert!(
            function(&text, "inverse").contains("fcmp.f64 signaling uge"),
            "{text}"
        );
        assert!(!function(&text, "unused").contains("fcmp"), "{text}");
        // Without traps the guarded comparison runs before the branch.
        let text = stdout(
            &[
                "--compiler-identity=gcc",
                "-fno-trapping-math",
                "--opt=bcc",
                "--emit=ir",
            ],
            SHAPES,
        );
        assert!(function(&text, "guarded").contains("select"), "{text}");
        // The Clang identity's comparisons are quiet and move freely.
        let text = stdout(
            &["--compiler-identity=clang", "--opt=bcc", "--emit=ir"],
            SHAPES,
        );
        assert!(function(&text, "guarded").contains("select"), "{text}");
        assert!(!text.contains("signaling"), "{text}");
    }

    const TYPES: &str = "
#define F(T, N) \\
    int lt_##N(T a, T b) { return a < b; } \\
    int ge_##N(T a, T b) { return a >= b; } \\
    int eq_##N(T a, T b) { return a == b; } \\
    int ne_##N(T a, T b) { return a != b; } \\
    int less_##N(T a, T b) { return __builtin_isless(a, b); }
F(float, f) F(double, d) F(long double, l) F(_Float16, h) F(__float128, q)
int eqsig_q(__float128 a, __float128 b) { return __builtin_iseqsig(a, b); }
";

    /// The native back end selects `comis*` and `fcomip` for a signaling
    /// comparison where a quiet one takes `ucomis*` and `fucomip`, as GCC
    /// does, and `__letf2` for a signaling binary128 equality.
    #[test]
    fn the_native_back_end_selects_signaling_instructions() {
        let asm = stdout(
            &[
                "--compiler-identity=gcc",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
            TYPES,
        );
        for (name, instruction) in [
            ("lt_f", "\tcomiss"),
            ("ge_f", "\tcomiss"),
            ("eq_f", "\tucomiss"),
            ("ne_f", "\tucomiss"),
            ("less_f", "\tucomiss"),
            ("lt_d", "\tcomisd"),
            ("ge_d", "\tcomisd"),
            ("eq_d", "\tucomisd"),
            ("ne_d", "\tucomisd"),
            ("less_d", "\tucomisd"),
            ("lt_l", "\tfcomip"),
            ("ge_l", "\tfcomip"),
            ("eq_l", "\tfucomip"),
            ("ne_l", "\tfucomip"),
            ("less_l", "\tfucomip"),
            ("lt_h", "\tcomiss"),
            ("ge_h", "\tcomiss"),
            ("eq_h", "\tucomiss"),
            ("less_h", "\tucomiss"),
            ("lt_q", "__lttf2"),
            ("ge_q", "__getf2"),
            ("eq_q", "__eqtf2"),
            ("ne_q", "__netf2"),
            ("less_q", "__unordtf2"),
            ("eqsig_q", "__letf2"),
        ] {
            let body = function(&asm, name);
            assert!(body.contains(instruction), "{name}: {body}");
        }
        for (name, quiet) in [
            ("lt_d", "ucomisd"),
            ("lt_l", "fucomip"),
            ("eqsig_q", "__eqtf2"),
        ] {
            assert!(!function(&asm, name).contains(quiet), "{name}: {asm}");
        }
        let clang = stdout(
            &[
                "--compiler-identity=clang",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
            &TYPES
                .replace("int eqsig_q", "int unused_q")
                .replace("__builtin_iseqsig", "0 &&"),
        );
        assert!(
            !clang.contains("\tcomis") && !clang.contains("\tfcomip"),
            "{clang}"
        );
    }

    /// The LLVM back end emits `constrained.fcmps` with `fpexcept.maytrap`
    /// for a signaling comparison, in a function that stays an ordinary,
    /// non-`strictfp` one, and a plain `fcmp` without traps.
    #[test]
    fn the_llvm_back_end_emits_constrained_signaling_comparisons() {
        let llvm = stdout(&["--compiler-identity=gcc", "--emit=llvm"], OPERATORS);
        assert_eq!(
            llvm.matches("call i1 @llvm.experimental.constrained.fcmps.f64(")
                .count(),
            4,
            "{llvm}"
        );
        assert!(llvm.contains("metadata !\"fpexcept.maytrap\""), "{llvm}");
        assert!(
            llvm.contains("fcmp oeq double") && llvm.contains("fcmp une double"),
            "{llvm}"
        );
        let definitions = llvm
            .lines()
            .filter(|line| line.starts_with("attributes #0"));
        for line in definitions {
            assert!(!line.contains("strictfp"), "{line}");
        }
        for flags in [
            &["--compiler-identity=gcc", "-fno-trapping-math"][..],
            &["--compiler-identity=clang"],
        ] {
            let mut arguments = flags.to_vec();
            arguments.push("--emit=llvm");
            let text = stdout(&arguments, OPERATORS);
            assert!(!text.contains("constrained"), "{flags:?}: {text}");
            assert!(text.contains("fcmp olt double"), "{flags:?}: {text}");
        }
    }

    /// For each type, which comparisons of a quiet NaN with 1 raise the
    /// invalid exception: `<`, `<=`, `>`, `>=`, then `==`, `!=`, then
    /// `isless`, `isgreater`, `islessequal`, `isgreaterequal`,
    /// `islessgreater`, `isunordered`, then `!(n < 1)`, then the number of
    /// comparisons that held.
    const FLAGS: &str = r#"#include <fenv.h>
#include <stdio.h>
#define RAISES(e) (feclearexcept(FE_INVALID), held += !!(e), !!fetestexcept(FE_INVALID))
#define ROW(T, name)                                                               \
    {                                                                              \
        volatile T n = __builtin_nan(""), one = 1;                                 \
        int held = 0;                                                              \
        int a = RAISES(n < one), b = RAISES(n <= one);                             \
        int c = RAISES(n > one), d = RAISES(n >= one);                             \
        int e = RAISES(n == one), f = RAISES(n != one);                            \
        int g = RAISES(__builtin_isless(n, one));                                  \
        int h = RAISES(__builtin_isgreater(n, one));                               \
        int i = RAISES(__builtin_islessequal(n, one));                             \
        int j = RAISES(__builtin_isgreaterequal(n, one));                          \
        int k = RAISES(__builtin_islessgreater(n, one));                           \
        int l = RAISES(__builtin_isunordered(n, one));                             \
        int m = RAISES(!(n < one));                                                \
        printf("%s %d%d%d%d %d%d %d%d%d%d%d%d %d %d\n", name, a, b, c, d, e, f, g, \
               h, i, j, k, l, m, held);                                            \
    }
int main(void) {
    ROW(float, "float")
    ROW(double, "double")
    ROW(long double, "long-double")
    ROW(_Float16, "_Float16")
    ROW(__float128, "__float128")
    return 0;
}
"#;

    /// The flags a program reads after each comparison, built with both
    /// back ends, with and without bcc's optimizer. GCC 13.3 prints the GCC
    /// identity's lines at `-O0` (at `-O2` it moves some comparisons past
    /// `fetestexcept`, which it may without `FENV_ACCESS`), and Clang 23 at
    /// `-O0` the Clang identity's for the types other than binary128, whose
    /// relational operators call libgcc's signaling `__lttf2` and its
    /// siblings under both identities. `iseqsig`, GCC's only, raises
    /// "invalid" for a NaN of every type, binary128 included.
    #[test]
    fn programs_read_the_exceptions_gcc_raises() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let gcc = "float 1111 00 000000 1 3
double 1111 00 000000 1 3
long-double 1111 00 000000 1 3
_Float16 1111 00 000000 1 3
__float128 1111 00 000000 1 3
";
        let clang = "float 0000 00 000000 0 3
double 0000 00 000000 0 3
long-double 0000 00 000000 0 3
_Float16 0000 00 000000 0 3
__float128 1111 00 000000 1 3
";
        for (identity, expected) in [
            ("--compiler-identity=gcc", gcc),
            ("--compiler-identity=clang", clang),
        ] {
            for (what, printed) in run_everywhere("flags", &[identity], FLAGS) {
                assert_eq!(printed, expected, "{what}");
            }
        }
        // `iseqsig` of a NaN and 1, of 1 and 1, and of 1 and 2: the results,
        // then whether each raised "invalid".
        let expected = "float 010 100
double 010 100
long-double 010 100
__float128 010 100
";
        for (what, printed) in run_everywhere("eqsig", &["--compiler-identity=gcc"], EQSIG) {
            assert_eq!(printed, expected, "{what}");
        }
    }

    const EQSIG: &str = r#"#include <fenv.h>
#include <stdio.h>
#define ROW(T, name)                                                          \
    {                                                                         \
        volatile T n = __builtin_nan(""), one = 1, same = 1, two = 2;         \
        int r[3], e[3];                                                       \
        feclearexcept(FE_INVALID);                                            \
        r[0] = __builtin_iseqsig(n, one), e[0] = !!fetestexcept(FE_INVALID);  \
        feclearexcept(FE_INVALID);                                            \
        r[1] = __builtin_iseqsig(one, same), e[1] = !!fetestexcept(FE_INVALID); \
        feclearexcept(FE_INVALID);                                            \
        r[2] = __builtin_iseqsig(one, two), e[2] = !!fetestexcept(FE_INVALID); \
        printf("%s %d%d%d %d%d%d\n", name, r[0], r[1], r[2], e[0], e[1], e[2]); \
    }
int main(void) {
    ROW(float, "float")
    ROW(double, "double")
    ROW(long double, "long-double")
    ROW(__float128, "__float128")
    return 0;
}
"#;

    /// What `source` prints, built under `flags` with each back end, with
    /// and without bcc's optimizer.
    fn run_everywhere(name: &str, flags: &[&str], source: &str) -> Vec<(String, String)> {
        let arms: [&[&str]; 4] = [
            &["--backend", "llvm", "--opt=none"],
            &["--backend", "llvm", "--opt=bcc"],
            &["--backend", "native", "--opt=none"],
            &["--backend", "native", "--opt=bcc"],
        ];
        run_arms(name, flags, source, &arms)
    }

    /// What `source` prints, built under `flags` and each of `arms`.
    fn run_arms(
        name: &str,
        flags: &[&str],
        source: &str,
        arms: &[&[&str]],
    ) -> Vec<(String, String)> {
        let mut printed = Vec::new();
        for (index, arm) in arms.iter().enumerate() {
            let path = std::env::temp_dir().join(format!(
                "signaling-{}-{name}-{}-{index}",
                std::process::id(),
                flags.join("").replace(['-', '='], ""),
            ));
            let mut arguments = flags.to_vec();
            arguments.extend_from_slice(arm);
            arguments.extend(["-o", path.to_str().unwrap(), "-lm"]);
            let output = bcc(&arguments, source);
            assert!(
                output.status.success(),
                "{arguments:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let run = Command::new(&path).output().unwrap();
            std::fs::remove_file(&path).unwrap();
            assert_eq!(run.status.code(), Some(0), "{arguments:?}");
            printed.push((
                format!("{arguments:?}"),
                String::from_utf8(run.stdout).unwrap(),
            ));
        }
        printed
    }

    /// Under `#pragma STDC FENV_ACCESS ON` every comparison runs where the
    /// program runs it, on both back ends and at every level, under either
    /// identity: an unused one, one in a loop after the flags are cleared
    /// whose operands do not change, and one whose branch has two empty
    /// arms. bcc's optimizer keeps them, the native back end runs them, and
    /// the LLVM back end makes them strict constrained comparisons in
    /// `strictfp` functions, so LLVM keeps them too. Clang 23 at `-O0` and
    /// `-O2` prints the same line; GCC ignores the pragma, and its front
    /// end drops the comparison of the empty branch even at `-O0`.
    const FENV_KEPT: &str = r#"#include <fenv.h>
#include <stdio.h>
#pragma STDC FENV_ACCESS ON
static volatile double x = __builtin_nan("");
static volatile int count = 1;
int main(void) {
    int r[3];
    feclearexcept(FE_ALL_EXCEPT);
    int unused = x < 1.0;
    r[0] = !!fetestexcept(FE_INVALID);
    double y = x;
    int n = count;
    r[1] = 0;
    for (int i = 0; i < n; i++) {
        feclearexcept(FE_INVALID);
        int invariant = y < 1.0;
        (void) invariant;
        r[1] = !!fetestexcept(FE_INVALID);
    }
    feclearexcept(FE_INVALID);
    if (y > 1.0) {
    }
    r[2] = !!fetestexcept(FE_INVALID);
    printf("%d %d %d\n", r[0], r[1], r[2]);
    return 0;
}
"#;

    #[test]
    fn the_floating_environment_keeps_every_comparison_on_both_back_ends() {
        // The LLVM module, which every host can print.
        let pragma = format!("#pragma STDC FENV_ACCESS ON\n{OPERATORS}");
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            for opt in ["--opt=none", "--opt=bcc"] {
                let llvm = stdout(&[identity, opt, "--emit=llvm"], &pragma);
                assert!(!llvm.contains("maytrap"), "{identity} {opt}: {llvm}");
                assert!(!llvm.contains(" fcmp "), "{identity} {opt}: {llvm}");
                assert!(llvm.contains("fpexcept.strict"), "{identity} {opt}: {llvm}");
                assert!(llvm.contains("strictfp"), "{identity} {opt}: {llvm}");
            }
        }
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        let arms: [&[&str]; 6] = [
            &["--backend", "llvm", "--opt=none", "--llvm-opt=O0"],
            &["--backend", "llvm", "--opt=bcc", "--llvm-opt=O0"],
            &["--backend", "llvm", "--opt=bcc", "--llvm-opt=O2"],
            &["--backend", "llvm", "--opt=none", "--llvm-opt=O2"],
            &["--backend", "native", "--opt=none"],
            &["--backend", "native", "--opt=bcc"],
        ];
        for identity in [
            &["--compiler-identity=gcc"][..],
            &["--compiler-identity=clang"],
            &["--compiler-identity=gcc", "-fno-trapping-math"],
        ] {
            for (what, printed) in run_arms("fenv", identity, FENV_KEPT, &arms) {
                assert_eq!(printed, "1 1 1\n", "{what}");
            }
        }
    }

    /// A guard that already compared `x` covers the speculated `x > 0.0`
    /// only when nothing between them can clear the flags: here
    /// `feclearexcept`, `feholdexcept`, inline assembly that clears MXCSR's
    /// flags, or a call in another block intervenes, so the skipped
    /// comparison must not run after it. GCC 13.3 at `-O0` prints `3 0`
    /// for each (its `-O2` repeats the guard's comparison after the call).
    const BARRIERS: &str = r#"#define _GNU_SOURCE
#include <fenv.h>
#include <stdio.h>
static volatile int observed, again = 1;
static volatile double argument = __builtin_nan("");
__attribute__((noinline)) int cleared(double x) {
    int guard = x < 2.0;
    observed = guard;
    feclearexcept(FE_INVALID);
    return guard ? x > 0.0 : 3;
}
__attribute__((noinline)) int held(double x) {
    fenv_t environment;
    int guard = x < 2.0;
    observed = guard;
    feholdexcept(&environment);
    return guard ? x > 0.0 : 3;
}
__attribute__((noinline)) int assembled(double x) {
    unsigned control = 0;
    int guard = x < 2.0;
    observed = guard;
    __asm__ volatile("stmxcsr %0\n\tandl $-64, %0\n\tldmxcsr %0" : "+m"(control));
    return guard ? x > 0.0 : 3;
}
__attribute__((noinline)) int elsewhere(double x) {
    int guard = x < 2.0;
    observed = guard;
    if (again)
        feclearexcept(FE_INVALID);
    return guard ? x > 0.0 : 3;
}
int main(void) {
    int (*functions[])(double) = {cleared, held, assembled, elsewhere};
    for (int i = 0; i < 4; i++) {
        feclearexcept(FE_ALL_EXCEPT);
        int result = functions[i](argument);
        printf("%d %d\n", result, !!fetestexcept(FE_INVALID));
    }
    return 0;
}
"#;

    #[test]
    fn a_guard_covers_no_comparison_past_a_floating_barrier() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        for (what, printed) in run_everywhere("barriers", &["--compiler-identity=gcc"], BARRIERS) {
            assert_eq!(printed, "3 0\n3 0\n3 0\n3 0\n", "{what}");
        }
    }

    /// The shapes of GCC's `ieee/compare-fp-3.c`, written anew: each
    /// signaling comparison runs only for ordered operands, below the false
    /// edge of `isunordered`, so it cannot raise and folds with the others,
    /// and the call is gone, as with GCC 13.3 and Clang 23 at `-O2`. Under
    /// the GCC identity this needs `known-bits` to make those comparisons
    /// quiet (`middle-end.md`, "Signaling floating comparisons").
    const ORDERED_SHAPES: &str = "
extern void unreachable_call(void);
void ge_or_lt(float x, float y) {
    if (__builtin_isunordered(x, y) || x >= y || x < y) ; else unreachable_call();
}
void le_or_gt(double x, double y) {
    if (__builtin_isunordered(y, x) || x <= y || y < x) ; else unreachable_call();
}
void gt_or_le(long double x, long double y) {
    if (__builtin_isunordered(x, y) || x > y || x <= y) ; else unreachable_call();
}
void neither(double x, double y) {
    if (!__builtin_isunordered(x, y) && !(x < y) && !(x >= y)) unreachable_call();
}
int unordered_or_less(double x, double y) { return __builtin_isunordered(x, y) || x < y; }
int converted(int i, long j) { return (double) i < (double) j; }
int unguarded(double x, double y) { return x < y; }
";

    #[test]
    fn comparisons_of_ordered_operands_fold_as_quiet_ones() {
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let text = stdout(&[identity, "--opt=bcc", "--emit=ir"], ORDERED_SHAPES);
            for name in ["ge_or_lt", "le_or_gt", "gt_or_le", "neither"] {
                let body = function(&text, name);
                assert!(!body.contains("call"), "{identity} {name}: {body}");
                assert!(!body.contains("fcmp"), "{identity} {name}: {body}");
            }
            let body = function(&text, "unordered_or_less");
            assert!(body.contains("fcmp.f64 ult v0, v1"), "{identity}: {body}");
            assert!(!body.contains("brif"), "{identity}: {body}");
            assert!(
                !function(&text, "converted").contains("signaling"),
                "{text}"
            );
        }
        // A comparison with no fact keeps its flag.
        let text = stdout(
            &["--compiler-identity=gcc", "--opt=bcc", "--emit=ir"],
            ORDERED_SHAPES,
        );
        assert!(
            function(&text, "unguarded").contains("fcmp.f64 signaling olt"),
            "{text}"
        );
    }

    /// The folded and quieted forms raise nothing for a NaN, and a
    /// comparison without the fact still raises: GCC 13.3 at `-O0` and
    /// `-O2` prints the same lines.
    const ORDERED_FLAGS: &str = r#"#include <fenv.h>
#include <stdio.h>
__attribute__((noinline)) int either(float x, float y) {
    return __builtin_isunordered(x, y) || x >= y || x < y;
}
__attribute__((noinline)) int unordered_or_less(double x, double y) {
    return __builtin_isunordered(x, y) || x < y;
}
__attribute__((noinline)) int ordered_less(long double x, long double y) {
    return !__builtin_isunordered(x, y) && x < y;
}
__attribute__((noinline)) int converted(int i, long j) { return (double) i < (double) j; }
__attribute__((noinline)) int unguarded(double x, double y) { return x < y; }
static volatile float nan_f = __builtin_nanf("");
static volatile double nan_d = __builtin_nan("");
static volatile long double nan_l = __builtin_nanl("");
static volatile int three = 3;
#define ROW(e)                                                  \
    {                                                           \
        feclearexcept(FE_ALL_EXCEPT);                           \
        int result = (e);                                       \
        printf("%d %d\n", result, !!fetestexcept(FE_INVALID)); \
    }
int main(void) {
    ROW(either(nan_f, 1.0f))
    ROW(unordered_or_less(nan_d, 1.0))
    ROW(ordered_less(nan_l, 1.0L))
    ROW(converted(three, 4))
    ROW(unguarded(nan_d, 1.0))
    return 0;
}
"#;

    /// `combine` decides `x > 10.0` of a constant `x`, whose record stays a
    /// signaling comparison, and `gvn` then finds `x != x`, decided as the
    /// same `false`. The merge must not narrow the comparison's flags as it
    /// does a binary operation's: gcc.dg's `ifelse-2`, `fastmath-1` and
    /// `20001108-1` panicked there under the GCC identity on every arm with
    /// bcc's optimizer.
    #[test]
    fn a_decided_signaling_comparison_merges_with_an_equal_constant() {
        const SOURCE: &str = "\
int main(void) {
    double x = 5.0;
    _Bool a = x > 10.0;
    _Bool b = x != x;
    return a + b;
}
";
        let text = stdout(
            &["--compiler-identity=gcc", "--opt=bcc", "--emit=ir"],
            SOURCE,
        );
        assert!(!text.contains("fcmp"), "{text}");
    }

    #[test]
    fn quieted_comparisons_raise_nothing_for_a_nan() {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return;
        }
        for (what, printed) in
            run_everywhere("ordered", &["--compiler-identity=gcc"], ORDERED_FLAGS)
        {
            assert_eq!(printed, "1 0\n1 0\n0 0\n1 0\n0 1\n", "{what}");
        }
    }
}
