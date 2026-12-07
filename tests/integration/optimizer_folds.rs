//! The folds an optimizing compilation performs where GCC's tests expect
//! them (`gcc.c-torture/execute`: `20020720-1.c`, `20041114-1.c`,
//! `compare-3.c`, `shiftopt-1.c`, `ieee/compare-fp-3.c`, `ieee/fp-cmp-6.c`,
//! `ieee/fp-cmp-9.c`), on C programs: the code the folds remove is gone, and
//! no fold changes a value.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "CLI tests own process arguments and output."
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

    /// Builds `source` with each back end under `flags` and returns what
    /// the programs print, on the host that runs them.
    fn compiled(name: &str, flags: &[&str], source: &str) -> Vec<(String, String)> {
        let mut printed = Vec::new();
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return printed;
        }
        for backend in ["llvm", "native"] {
            let path =
                std::env::temp_dir().join(format!("folds-{}-{name}-{backend}", std::process::id()));
            let mut arguments = flags.to_vec();
            arguments.extend(["--backend", backend, "-o", path.to_str().unwrap()]);
            let output = bcc(&arguments, source);
            assert!(
                output.status.success(),
                "{name} {flags:?} {backend}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let run = Command::new(&path).output().unwrap();
            std::fs::remove_file(&path).unwrap();
            assert_eq!(run.status.code(), Some(0), "{name} {flags:?} {backend}");
            printed.push((
                format!("{flags:?} {backend}"),
                String::from_utf8(run.stdout).unwrap(),
            ));
        }
        printed
    }

    /// Nothing defines `removed`: the optimized module has no call of it,
    /// so it runs in the interpreter and links with both back ends.
    #[test]
    fn optimizing_removes_the_calls_that_decided_conditions_guard() {
        const SOURCE: &str = FOLDS;
        let ir = bcc(&["--opt=bcc", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&ir.stdout);
        assert!(ir.status.success(), "{ir:?}");
        assert!(text.contains("function @removed() external"), "{text}");
        assert!(!text.contains("call @removed"), "{text}");
        let interpreted = bcc(&["--opt=bcc", "--interpret"], SOURCE);
        assert_eq!(interpreted.status.code(), Some(0), "{interpreted:?}");
        drop(compiled("removed", &["--opt=bcc"], SOURCE));
        // Without the optimizer the calls stay: the folds are its work.
        let unoptimized = bcc(&["--opt=none", "--emit=ir"], SOURCE);
        assert!(String::from_utf8_lossy(&unoptimized.stdout).contains("call @removed"));
    }

    /// The module keeps the floating exceptions under `-fsignaling-nans`,
    /// where removing an ordered comparison of a NaN would drop one: the
    /// floating conditions stay, and the integer ones still fold.
    #[test]
    fn floating_folds_stop_where_the_exceptions_are_kept() {
        const SOURCE: &str = "double fabs(double);
void removed_floating(void);
void removed_integer(void);
void f(double x, double y, int a, int b) {
    if (fabs(x) < 0.0) removed_floating();
    if (x < y && x > y) removed_floating();
    if (a < b && a > b) removed_integer();
}
";
        let ir = bcc(&["--opt=bcc", "-fsignaling-nans", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&ir.stdout);
        assert!(ir.status.success(), "{ir:?}");
        assert_eq!(text.matches("call @removed_floating").count(), 2, "{text}");
        assert!(!text.contains("call @removed_integer"), "{text}");
        // A program that supplies its own `fabs` keeps the comparison too.
        let ir = bcc(&["--opt=bcc", "-fno-builtin-fabs", "--emit=ir"], SOURCE);
        let text = String::from_utf8_lossy(&ir.stdout);
        assert_eq!(text.matches("call @removed_floating").count(), 1, "{text}");
    }

    /// The same expressions on operands read from volatile objects: NaNs,
    /// signed zeros, infinities and the ends of the integer ranges give
    /// the values GCC and Clang compute at every level.
    #[test]
    fn folded_comparisons_keep_their_values_for_every_operand() {
        const SOURCE: &str = VALUES;
        for flags in [&["--opt=none"][..], &["--opt=bcc"], &["-O2"]] {
            let mut arguments = flags.to_vec();
            arguments.push("--interpret");
            let interpreted = bcc(&arguments, SOURCE);
            assert_eq!(
                interpreted.status.code(),
                Some(0),
                "{flags:?} {interpreted:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&interpreted.stdout),
                VALUES_EXPECTED,
                "{flags:?}"
            );
            for (what, printed) in compiled("values", flags, SOURCE) {
                assert_eq!(printed, VALUES_EXPECTED, "{what}");
            }
        }
    }

    const FOLDS: &str = r"/* Each call of `removed` is in a branch an optimizing compiler decides
   without knowing the operands; nothing defines the function. */
double fabs(double);
float fabsf(float);
void removed(void);
void absolute(double x, float y) {
    if (fabs(x) < 0.0) removed();
    if (0.0f > fabsf(y)) removed();
    if (!(fabs(x) < -0.0)) ; else removed();
}
void integer_pairs(int x, int y) {
    if ((x == y) && (x != y)) removed();
    if ((x < y) && (x > y)) removed();
    if ((x < y) && (y < x)) removed();
    if ((x == y) || (x != y)) ; else removed();
    if ((x >= y) || (x < y)) ; else removed();
    if ((x <= y) || (y < x)) ; else removed();
}
void unsigned_pairs(unsigned x, unsigned y) {
    if ((x < y) && (x > y)) removed();
    if ((x <= y) || (y < x)) ; else removed();
    if (x < 0u) removed();
}
void floating_pairs(float x, float y) {
    if ((x == y) && (x != y)) removed();
    if ((x < y) && (x > y)) removed();
    if ((x < y) && (y < x)) removed();
    if ((x == y) || (x != y)) ; else removed();
    if (__builtin_isunordered(x, y) || (x >= y) || (x < y)) ; else removed();
    if (__builtin_isunordered(y, x) || (x <= y) || (y < x)) ; else removed();
    if (__builtin_isunordered(x, y) || !__builtin_isunordered(x, y)) ; else removed();
}
void shifts(unsigned x, int s) {
    if (x >> 0 != x) removed();
    if (x << 0 != x) removed();
    if (0 << x != 0) removed();
    if (0 >> x != 0) removed();
    if (-1 >> x != -1) removed();
    if (~0 >> x != ~0) removed();
    if (0 << s != 0) removed();
    if (0 >> s != 0) removed();
}
void guarded(int v) {
    if (!(v <= 0 || ((unsigned long) (unsigned) (v - 1) < 4294967295u))) removed();
}
const double not_a_number = 1.0 / 0.0 - 1.0 / 0.0;
double one = 1.0;
void constant_nan(void) {
    if (not_a_number == not_a_number) removed();
    if (not_a_number != one) one = 1.0; else removed();
    if (not_a_number < one) removed();
    if (not_a_number > one) removed();
    if (not_a_number <= one) removed();
    if (not_a_number >= one) removed();
    if (not_a_number == one) removed();
}
volatile int input = 9;
int main(void) {
    absolute(input, input);
    integer_pairs(input, 2);
    unsigned_pairs(input, 2);
    floating_pairs(input, 2);
    shifts(input, input);
    guarded(input);
    constant_nan();
    return 0;
}
";

    const VALUES: &str = r#"/* The same expressions with operands the compiler cannot know, printed:
   every level must print what the unoptimized program prints. */
int printf(const char *, ...);
double fabs(double);
volatile double doubles[] = {0.0, -0.0, 1.5, -1.5, 1.0 / 0.0, -1.0 / 0.0, 0.0 / 0.0};
volatile int integers[] = {0, 1, -1, 2, -4, 2147483647, -2147483647 - 1, 31, 32, 33};
static int floating(double x, double y) {
    int r = 0;
    r |= (fabs(x) < 0.0) << 0;
    r |= (fabs(x) >= 0.0) << 1;
    r |= (x < y && x > y) << 2;
    r |= (x <= y || x > y) << 3;
    r |= (x == y || x != y) << 4;
    r |= (x == y && x != y) << 5;
    r |= (!(x < y)) << 6;
    r |= (__builtin_isunordered(x, y) || x >= y || x < y) << 7;
    r |= (x < y || x >= y) << 8;
    r |= (x <= y && x != y) << 9;
    r |= (x <= y && y <= x) << 10;
    r |= (x != x) << 11;
    r |= (fabs(x) <= 0.0) << 12;
    r |= (0.0 / 0.0 != x) << 13;
    r |= (x < 0.0 / 0.0) << 14;
    return r;
}
static int integer(int x, int y) {
    unsigned ux = x, uy = y;
    int r = 0;
    r |= (x < y && x > y) << 0;
    r |= (x <= y || y < x) << 1;
    r |= (x <= y && x != y) << 2;
    r |= (ux <= uy && ux != uy) << 3;
    r |= (x <= y && ux >= uy) << 4;
    r |= (x <= 0 || (unsigned long) (unsigned) (x - (x > -2147483647)) < 4294967295u) << 5;
    r |= (ux > 0) << 6;
    r |= (ux >= 4294967295u) << 7;
    r |= ((unsigned long) ux > 4294967295ul) << 8;
    r |= ((long) ux < -1) << 9;
    r |= (x / 2 + 5 == 3) << 10;
    r |= (ux - 7 != 4294967289u) << 11;
    r |= (x != 0 && ux <= 9) << 12;
    r |= ((0 << (ux & 31)) != 0) << 13;
    r |= ((-1 >> (ux & 31)) != -1) << 14;
    r |= (x == y || x < y) << 15;
    return r;
}
int main(void) {
    for (unsigned i = 0; i < sizeof doubles / sizeof doubles[0]; i++) {
        for (unsigned j = 0; j < sizeof doubles / sizeof doubles[0]; j++)
            printf(" %x", floating(doubles[i], doubles[j]));
        printf("\n");
    }
    for (unsigned i = 0; i < sizeof integers / sizeof integers[0]; i++) {
        for (unsigned j = 0; j < sizeof integers / sizeof integers[0]; j++)
            printf(" %x", integer(integers[i], integers[j]));
        printf("\n");
    }
    return 0;
}
"#;

    const VALUES_EXPECTED: &str = r" 35da 35da 339a 31da 339a 31da 30d2
 35da 35da 339a 31da 339a 31da 30d2
 21da 21da 25da 21da 239a 21da 20d2
 239a 239a 239a 25da 239a 21da 20d2
 21da 21da 21da 21da 25da 21da 20d2
 239a 239a 239a 239a 239a 25da 20d2
 28d0 28d0 28d0 28d0 28d0 28d0 28d0
 8032 802e 2a 802e 2a 802e 2a 802e 802e 802e
 1862 9872 186a 986e 186a 986e 186a 986e 986e 986e
 88f6 88f6 88f2 88f6 8e2 88f6 8e2 88f6 88f6 88f6
 1862 1862 186a 9872 186a 986e 186a 986e 986e 986e
 8c76 8c76 8c6e 8c76 8c72 8c76 c62 8c76 8c76 8c76
 862 862 86a 862 86a 8872 86a 862 862 862
 8876 8876 886e 8876 886e 8876 8872 8876 8876 8876
 862 862 86a 862 86a 886e 86a 8872 886e 886e
 862 862 86a 862 86a 886e 86a 862 8872 886e
 862 862 86a 862 86a 886e 86a 862 862 8872
";
}
