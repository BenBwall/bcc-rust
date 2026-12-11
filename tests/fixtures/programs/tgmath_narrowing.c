/* GCC's `__builtin_tgmath` among functions with one real floating result
   type, which round to a narrower type: an argument of a function's type
   selects it; otherwise the first whose type has a format with at least
   the argument type's range and precision, whatever their ranks. An
   integer argument stands for `_Float32x` beside a `_FloatNx` argument,
   else for `double`. */
#include <stdio.h>

static float f32x(_Float32x x) { return 1 + 0 * x; }
static float ld(long double x) { return 2 + 0 * x; }
static float q(_Float128 x) { return 3 + 0 * x; }
static float f64(_Float64 x) { return 4 + 0 * x; }
static float d(double x) { return 5 + 0 * x; }
static float f(float x) { return 6 + 0 * x; }
static float f32(_Float32 x) { return 7 + 0 * x; }
static float f64x(_Float64x x) { return 8 + 0 * x; }
static float p32x(_Float32x x, _Float32x y) { return 10 + 0 * (x + y); }
static float p64(_Float64 x, _Float64 y) { return 20 + 0 * (x + y); }
static float pld(long double x, long double y) { return 30 + 0 * (x + y); }
static double cf(_Complex float x) { return 40 + 0 * __real__ x; }
static double cd(_Complex double x) { return 50 + 0 * __real__ x; }

int main(void) {
  volatile double x = 1;
  volatile _Float32x x32 = 1;
  volatile _Float64 x64 = 1;
  volatile _Float32 y32 = 1;
  volatile int i = 1;
  printf("%.0f %.0f %.0f %.0f\n", __builtin_tgmath(f32x, ld, x),
         __builtin_tgmath(f32x, ld, i), __builtin_tgmath(f32x, ld, 1.0f),
         __builtin_tgmath(f32x, ld, 1.0L));
  printf("%.0f %.0f %.0f\n", __builtin_tgmath(q, ld, x), __builtin_tgmath(q, ld, 1.0L),
         __builtin_tgmath(ld, q, x));
  printf("%.0f %.0f %.0f\n", __builtin_tgmath(f64, d, x), __builtin_tgmath(f64, d, x32),
         __builtin_tgmath(d, f64, x32));
  printf("%.0f %.0f %.0f\n", __builtin_tgmath(f, f32, f64x, y32),
         __builtin_tgmath(f, f32, f64x, x), __builtin_tgmath(f, f32, f64x, i));
  printf("%.0f %.0f %.0f %.0f\n", __builtin_tgmath(p32x, p64, pld, x32, i),
         __builtin_tgmath(p32x, p64, pld, i, x64), __builtin_tgmath(p32x, p64, pld, x, i),
         __builtin_tgmath(p32x, p64, pld, y32, 1.0L));
  volatile _Complex double z = 1;
  volatile _Complex _Float32x z32x = 1;
  printf("%.0f %.0f %.0f\n", __builtin_tgmath(cf, cd, z), __builtin_tgmath(cf, cd, z32x),
         __builtin_tgmath(cf, cd, i));
  return 0;
}
