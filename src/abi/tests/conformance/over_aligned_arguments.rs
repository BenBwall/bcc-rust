//! Stack arguments aligned above the stack's 16 bytes, between the native
//! back end and Clang in both directions. System V passes such a structure
//! in memory at its own alignment (psABI §3.2.3: an argument's address is
//! rounded up to its alignment), so the caller realigns `%rsp` for it and
//! the callee reads it where that puts it; the Microsoft x64 convention
//! passes a pointer to a copy, which the caller aligns as the type asks
//! ("x64 calling convention", "Parameter passing").
use super::*;

/// The types both sides share, and a check of an argument's own address.
const TYPES: &str = "\
typedef struct { _Alignas(32) long long a; long long b; char c; } S32;
typedef struct { _Alignas(64) int a[3]; } S64;
typedef struct { _Alignas(128) double d; int tag; } S128;
#define ALIGNED(p, n) (((unsigned long long)(p) & ((n) - 1)) == 0)
";

/// Callees with over-aligned arguments among register and stack scalars,
/// after the registers are taken, and in a variable argument list. Each
/// adds 1000, 2000 or 4000 for an argument that arrived aligned.
const CALLEES: &str = "\
long long X_take32(int i, S32 s, char c, S32 t) {
  return ALIGNED(&s, 32) * 1000 + ALIGNED(&t, 32) * 2000 + s.a + s.b + s.c + t.a * 3 + t.b + t.c
      + i + c;
}
long long X_take64(S64 s, long long x, S64 t, int y, S128 u) {
  return ALIGNED(&s, 64) * 1000 + ALIGNED(&t, 64) * 2000 + ALIGNED(&u, 128) * 4000 + s.a[0]
      + s.a[2] * 2 + t.a[1] * 3 + x + y + (long long)u.d + u.tag;
}
long long X_many(long long a, long long b, long long c, long long d, long long e, long long f,
                 long long g, S32 s, long long h, S64 t, char i) {
  return ALIGNED(&s, 32) * 1000 + ALIGNED(&t, 64) * 2000 + a + b + c + d + e + f + g * 2 + s.a
      + s.c + h * 3 + t.a[0] + i;
}
long long X_variadic(int n, ...) {
  __builtin_va_list ap;
  __builtin_va_start(ap, n);
  long long sum = 0;
  for (int k = 0; k < n; k++) {
    int i = __builtin_va_arg(ap, int);
    S32 s = __builtin_va_arg(ap, S32);
    S64 t = __builtin_va_arg(ap, S64);
    sum += i + s.a + s.b * 2 + s.c + t.a[1];
  }
  __builtin_va_end(ap);
  return sum;
}
";

/// Calls of the other side's callees, from a frame an odd local leaves
/// with no convenient alignment.
const CALLS: &str = "\
long long Y_take32(int i, S32 s, char c, S32 t);
long long Y_take64(S64 s, long long x, S64 t, int y, S128 u);
long long Y_many(long long a, long long b, long long c, long long d, long long e, long long f,
                 long long g, S32 s, long long h, S64 t, char i);
long long Y_variadic(int n, ...);
int Y_calls(void) {
  S32 s = {11, 22, 3}, t = {-5, 7, 9};
  S64 u = {{1, 2, 3}}, v = {{40, 50, 60}};
  S128 w = {2.5, 77};
  volatile char odd[3];
  odd[0] = 1;
  if (Y_take32(1, s, 2, t) != 3040) return 1;
  if (Y_take64(u, 100, v, -3, w) != 7333) return 2;
  if (Y_many(1, 2, 3, 4, 5, 6, 7, s, 8, v, 9) != 3122) return 3;
  if (Y_variadic(2, 5, s, u, 6, t, v) != 139) return 4;
  return odd[0] - 1;
}
";

fn side(text: &str, own: &str, other: &str) -> String {
    text.replace("X_", own).replace("Y_", other)
}

#[test]
fn over_aligned_stack_arguments_cross_between_native_code_and_clang() {
    let bcc = format!(
        "{TYPES}{}{}",
        side(CALLEES, "b_", "c_"),
        side(CALLS, "b_", "c_")
    );
    let clang = format!(
        "{TYPES}{}{}int c_calls(void);\nint main(void) {{\n  int failed = c_calls();\n  return \
         failed ? failed : b_calls() * 10;\n}}\n",
        side(CALLEES, "c_", "b_"),
        side(CALLS, "c_", "b_")
    );
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        for optimized in [false, true] {
            let tu = Bump::new();
            let arena = Bump::new();
            let mut module = lower_c(&tu, &arena, &bcc, target);
            if optimized {
                _ = optimize(&mut module, &OptimizerOptions::default(), &Bump::new());
            }
            lower_abi(&mut module, target, &Bump::new()).unwrap();
            assert_native_conforms("over-aligned-arguments-native", target, &module, &clang);
        }
    }
}
