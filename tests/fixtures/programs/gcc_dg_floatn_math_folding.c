/* GCC folds a math builtin of constant arguments in a static initializer
   when the correctly rounded result is finite; bcc folds the calls whose
   result is exact, for every interchange and extended floating type, and
   the _FloatN builtins that do not fold call their library functions. */
#include <stdio.h>

static double d[] = {
  __builtin_cbrt (-0.125), __builtin_hypot (-5.0, 12.0),
  __builtin_fmod (-7.5, 2.0), __builtin_remainder (7.0, 4.0),
  __builtin_ldexp (1.0, -1074), __builtin_log2 (0x1p-1074),
  __builtin_round (-2.5), __builtin_pow (-3.0, 3.0), __builtin_sin (-0.0),
};
static _Float16 h = __builtin_cbrtf16 (-8.0f16);
static _Float32 f = __builtin_acoshf32 (1.0f32);
static _Float64 g = __builtin_exp2f64 (-3.0f64);
static _Float32x x = __builtin_fmodf32x (1e300f32x, 7.0f32x);
static _Float64x y = __builtin_remainderf64x (-1e4000f64x, 7.0f64x);
static _Float128 q = __builtin_powf128 (3.0f128, 70.0f128);
static long n = __builtin_ilogbf128 (1e4000f128) + __builtin_lroundf64 (-42.5f64);
/* A zero product plus a zero of the other sign is +0 (IEEE 754 §6.3); the
   least subnormals are exact; an argument converts to its parameter type. */
static _Float32 zeros[] = {
  __builtin_fmaf32 (0.0f32, 1.0f32, -0.0f32),
  __builtin_fmaf32 (-0.0f32, 1.0f32, -0.0f32),
  __builtin_fmaf32 (-1.0f32, 0.0f32, 0.0f32),
};
static _Float64x x87_least = __builtin_ldexpf64x (1.0f64x, -16445);
static _Float128 quad_least = __builtin_ldexpf128 (1.0f128, -16494);
static _Float32 converted = __builtin_ldexpf32 (1.0f32, 3.0);

static volatile _Float32 one32 = 1.0f32, neg32 = -2.0f32;
static volatile _Float64x neg64x = -0.0f64x;

int main (void)
{
  for (unsigned i = 0; i < sizeof d / sizeof d[0]; ++i)
    printf ("%a ", d[i]);
  printf ("\n%g %g %g %g %Lg %d %ld\n", (double) h, (double) f, (double) g,
          (double) x, (long double) y,
          q == 2503155504993241601315571986085849.0f128, n);
  printf ("%d %d %d %d %d %g\n", !!__builtin_signbit (zeros[0]),
          !!__builtin_signbit (zeros[1]), !!__builtin_signbit (zeros[2]),
          x87_least == __builtin_ldexpl (1.0L, -16445) && x87_least > 0,
          quad_least > 0 && quad_least / 2 == 0, (double) converted);
  /* Calls that do not fold: library functions, and sign operations. */
  printf ("%g %g %g %d\n", (double) __builtin_cbrtf32 (one32 * 27),
          (double) __builtin_fabsf32 (neg32),
          (double) __builtin_copysignf64x (3.0f64x, neg64x),
          __builtin_ilogbf64 ((_Float64) neg32 * 1024));
  return 0;
}
