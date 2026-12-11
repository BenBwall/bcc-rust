/* Every way a decimal value's truth is tested: zero encodings of every
   quantum and sign are false; NaN, infinity, the smallest subnormal and
   ordinary values are true. */
#include <stdio.h>

static int failed;
#define CHECK(c) ((c) ? (void)0 : (void)(failed = 1))

#define FORMS(T, name)                                                      \
  static unsigned name(volatile T *p, int n) {                                 \
    unsigned bits = 0, k = 0;                                                  \
    for (int i = 0; i < n; i++) {                                           \
      T x = p[i];                                                           \
      int w = 0, f = 0, d = 0;                                              \
      int r[16];                                                            \
      r[0] = !x;                                                            \
      r[1] = !!x;                                                           \
      if (x) r[2] = 1; else r[2] = 0;                                       \
      if (!x) r[3] = 1; else r[3] = 0;                                      \
      while (x && w < 1) w++;                                               \
      r[4] = w;                                                             \
      for (; x && f < 1;) f++;                                              \
      r[5] = f;                                                             \
      do d++; while (x && d < 2);                                           \
      r[6] = d;                                                             \
      r[7] = x ? 7 : 3;                                                     \
      r[8] = x && 1;                                                        \
      r[9] = 0 || x;                                                        \
      r[10] = (_Bool)x;                                                     \
      _Bool b = x;                                                          \
      r[11] = b;                                                            \
      r[12] = __builtin_expect(x != 0, 1);                                  \
      r[13] = __builtin_expect(!!x, 0);                                     \
      r[14] = (x ?: (T)5) == (T)5;                                          \
      r[15] = x || x;                                                       \
      CHECK(x || !x);                                                       \
      for (int j = 0; j < 16; j++) bits = bits * 3 + r[j], k++;              \
      printf("%s[%d]:", #T, i);                                             \
      for (int j = 0; j < 16; j++) printf(" %d", r[j]);                      \
      printf("\n");                                                         \
    }                                                                       \
    return bits + k;                                                        \
  }

FORMS(_Decimal32, forms32)
FORMS(_Decimal64, forms64)
FORMS(_Decimal128, forms128)

/* Static initializers fold the same truth. */
static _Bool s32[] = { 0.0df, -0.0df, 0e90df, 1e-101df, 2.5df };
static _Bool s64[] = { 0.0dd, -0.00dd, 0e300dd, 1e-398dd, 2.5dd };
static _Bool s128[] = { 0.0dl, -0.0dl, 0e6000dl, 1e-6176dl, 2.5dl };
static int n32 = !0.0df, n64 = !-0.0dd, n128 = !1e-6176dl;
static int c64 = -0.0dd ? 1 : 2, a64 = 0.0dd && 1, o64 = 0.0dd || 2.5dd;

int main(void) {
  volatile _Decimal32 zero32 = 0, one32 = 1;
  volatile _Decimal64 zero64 = 0, one64 = 1;
  volatile _Decimal128 zero128 = 0, one128 = 1;
  volatile _Decimal32 v32[] = { 0.0df, -0.0df, 0e90df, -0e-101df, 1e-101df,
                                -2.5df, 1 / zero32, zero32 / zero32,
                                -(zero32 / zero32), one32 };
  volatile _Decimal64 v64[] = { 0.0dd, -0.00dd, 0e300dd, -0e-398dd, 1e-398dd,
                                -2.5dd, 1 / zero64, zero64 / zero64,
                                -(zero64 / zero64), one64 };
  volatile _Decimal128 v128[] = { 0.0dl, -0.0dl, 0e6000dl, -0e-6176dl,
                                  1e-6176dl, -2.5dl, 1 / zero128,
                                  zero128 / zero128, -(zero128 / zero128),
                                  one128 };
  printf("%u\n", forms32(v32, 10));
  printf("%u\n", forms64(v64, 10));
  printf("%u\n", forms128(v128, 10));
  for (int i = 0; i < 5; i++) printf(" %d%d%d", s32[i], s64[i], s128[i]);
  printf("\n%d %d %d %d %d %d %d\n", n32, n64, n128, c64, a64, o64, failed);
  /* Constant operands, which the optimizer may fold. */
  const _Decimal64 z = -0.0dd, nz = 1e-398dd;
  printf("%d %d %d %d %d\n", !z, !nz, z ? 1 : 0, nz && z, (_Bool)nz);
  return 0;
}
