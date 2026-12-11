/* GCC's decimal builtins where GCC 13 compiles them: the infinity and NaN
   constructors, `fabs`, the classifications of one fixed decimal type, and
   the type-generic ones GCC 13 expands at run time (`isnan`, `signbit`,
   `issignaling`) and folds in static initializers (`isinf`, `isinf_sign`,
   `isfinite` too); `__builtin_tgmath` with decimal arguments. Each value
   prints as its bytes, most significant first. */
#include <stdio.h>
#include <string.h>

static void bits(const char *name, const void *p, unsigned n) {
  const unsigned char *b = p;
  printf("%s", name);
  for (unsigned i = n; i-- > 0;)
    printf("%02x", b[i]);
  printf("\n");
}
#define P(name, e)                                                          \
  do {                                                                      \
    __typeof__(e) v_;                                                       \
    memset(&v_, 0, sizeof v_);                                              \
    v_ = (e);                                                               \
    bits(name " ", &v_, sizeof v_);                                         \
  } while (0)

/* Constructors, folded wherever they appear. */
static _Decimal32 inf32 = __builtin_infd32();
static _Decimal64 inf64 = __builtin_infd64();
static _Decimal128 inf128 = __builtin_infd128();
static _Decimal32 nan32 = __builtin_nand32("");
static _Decimal64 nan64 = __builtin_nand64("0x12");
static _Decimal128 nan128 = __builtin_nand128("99");
static _Decimal32 snan32 = __builtin_nansd32("5");
static _Decimal64 snan64 = __builtin_nansd64("");
static _Decimal128 snan128 = __builtin_nansd128("");
static _Decimal32 abs32 = __builtin_fabsd32(-2.50df);
static _Decimal64 abs64 = __builtin_fabsd64(-__builtin_nand64(""));
static _Decimal128 abs128 = __builtin_fabsd128(-0.000dl);
static int constant = __builtin_constant_p(__builtin_infd32());
static long expected = __builtin_expect(2.5df != 0, 1);
/* A decimal value converts to `long`. */
static long truncated = __builtin_expect(2.5df, 1);
/* Builtins selected by `__builtin_tgmath` fold and lower as when called. */
#define FABS(x) __builtin_tgmath(__builtin_fabsd32, __builtin_fabsd64, __builtin_fabsd128, x)
#define ISNAN(x) __builtin_tgmath(__builtin_isnand32, __builtin_isnand64, __builtin_isnand128, x)
static _Decimal64 tgabs = FABS(-2.5dd);
static int tgnan = ISNAN(__builtin_nand128(""));
/* GCC takes a builtin's address there for the builtin. */
static _Decimal32 tgaddr = __builtin_tgmath(&__builtin_fabsd32, (&__builtin_fabsd64), -0.5df);

/* Classifications folded in static initializers. */
#define FOLDED(T, s, x)                                                     \
  {__builtin_isnan((T)(x)), __builtin_isinf((T)(x)),                        \
   __builtin_isinf_sign((T)(x)), __builtin_isfinite((T)(x)),                \
   __builtin_signbit((T)(x)), __builtin_issignaling((T)(x)),                \
   __builtin_isnan##s((T)(x)), __builtin_isinf##s((T)(x)),                  \
   __builtin_finite##s((T)(x))}
static int folded32[][9] = {
    FOLDED(_Decimal32, d32, 2.5df),
    FOLDED(_Decimal32, d32, -0.0df),
    FOLDED(_Decimal32, d32, __builtin_infd32()),
    FOLDED(_Decimal32, d32, -__builtin_infd32()),
    FOLDED(_Decimal32, d32, -__builtin_nand32("")),
    FOLDED(_Decimal32, d32, __builtin_nansd32("")),
    FOLDED(_Decimal32, d32, 1E-100df),
};
static int folded64[][9] = {
    FOLDED(_Decimal64, d64, -2.5dd),
    FOLDED(_Decimal64, d64, -__builtin_infd64()),
    FOLDED(_Decimal64, d64, __builtin_nand64("")),
    FOLDED(_Decimal64, d64, -__builtin_nansd64("")),
    FOLDED(_Decimal64, d64, 1E-398dd),
};
static int folded128[][9] = {
    FOLDED(_Decimal128, d128, 0.0dl),
    FOLDED(_Decimal128, d128, __builtin_infd128()),
    FOLDED(_Decimal128, d128, -__builtin_nand128("")),
    FOLDED(_Decimal128, d128, __builtin_nansd128("")),
    FOLDED(_Decimal128, d128, -1E-6176dl),
};

/* Classifications of values only known at run time. */
#define RUN(T, s, name, values)                                             \
  static void name(void) {                                                  \
    volatile T v[] = values;                                                \
    for (unsigned i = 0; i < sizeof v / sizeof v[0]; i++) {                 \
      T x = v[i];                                                           \
      printf(#T "[%u]: %d %d %d %d %d %d %d %d", i, __builtin_isnan(x),     \
             __builtin_signbit(x), __builtin_issignaling(x),                \
             __builtin_isnan##s(x), __builtin_isinf##s(x),                  \
             __builtin_signbit##s(x), !!__builtin_signbit(x),               \
             __builtin_isnan(x) + __builtin_isinf##s(x));                   \
      P("", __builtin_fabs##s(x));                                          \
    }                                                                       \
  }
#define VALUES32                                                            \
  {2.5df, -0.0df, __builtin_infd32(), -__builtin_infd32(),                  \
   __builtin_nand32(""), -__builtin_nand32(""), __builtin_nansd32(""),       \
   -__builtin_nansd32(""), 1E-100df, 9999999E90df}
#define VALUES64                                                            \
  {-2.5dd, 0.0dd, __builtin_infd64(), -__builtin_infd64(),                  \
   -__builtin_nand64(""), __builtin_nansd64(""), 1E-398dd, -1E-383dd}
#define VALUES128                                                           \
  {1.5dl, -0.0dl, -__builtin_infd128(), __builtin_infd128(),                \
   __builtin_nand128(""), -__builtin_nansd128(""), 1E-6176dl, -1E6144dl}
RUN(_Decimal32, d32, run32, VALUES32)
RUN(_Decimal64, d64, run64, VALUES64)
RUN(_Decimal128, d128, run128, VALUES128)

/* `__builtin_tgmath` with decimal arguments, as GCC's
   `builtin-tgmath-dfp.c` calls it. */
static _Decimal32 t32(_Decimal32 x) { return x + 1; }
static _Decimal64 t64(_Decimal64 x) { return x + 2; }
static _Decimal128 t128(_Decimal128 x) { return x + 3; }
static _Decimal32 n64(_Decimal64 x) { return 1 + x; }
static _Decimal32 n128(_Decimal128 x) { return 2 + x; }
static double td(double x) { return x * 10; }
static float tf(float x) { return x * 100; }
#define TG(x) __builtin_tgmath(tf, td, t32, t64, t128, x)

int main(void) {
  P("inf32", inf32);
  P("inf64", inf64);
  P("inf128", inf128);
  P("nan32", nan32);
  P("nan64", nan64);
  P("nan128", nan128);
  P("snan32", snan32);
  P("snan64", snan64);
  P("snan128", snan128);
  P("abs32", abs32);
  P("abs64", abs64);
  P("abs128", abs128);
  P("constant", constant);
  P("expected", expected);
  P("truncated", truncated);
  P("tgabs", tgabs);
  P("tgnan", tgnan);
  P("tgaddr", tgaddr);
  P("infd64()", __builtin_infd64());
  P("nand128()", __builtin_nand128(""));
  for (unsigned i = 0; i < sizeof folded32 / sizeof folded32[0]; i++)
    for (unsigned j = 0; j < 9; j++)
      printf("%d%s", folded32[i][j], j == 8 ? "\n" : " ");
  for (unsigned i = 0; i < sizeof folded64 / sizeof folded64[0]; i++)
    for (unsigned j = 0; j < 9; j++)
      printf("%d%s", folded64[i][j], j == 8 ? "\n" : " ");
  for (unsigned i = 0; i < sizeof folded128 / sizeof folded128[0]; i++)
    for (unsigned j = 0; j < 9; j++)
      printf("%d%s", folded128[i][j], j == 8 ? "\n" : " ");
  run32();
  run64();
  run128();
  volatile _Decimal32 a = 1.5df;
  volatile _Decimal64 b = 2.25dd;
  volatile _Decimal128 c = 3.125dl;
  volatile int i = 4;
  volatile float f = 0.5f;
  P("tg32", TG(a));
  P("tg64", TG(b));
  P("tg128", TG(c));
  P("tgf", TG(f));
  P("tgi", TG(i));
  P("narrow32", __builtin_tgmath(n64, n128, a));
  P("narrow128", __builtin_tgmath(n64, n128, c));
  P("narrowi", __builtin_tgmath(n64, n128, (short)5));
  volatile _Decimal32 m = -1.5df;
  volatile _Decimal128 n = -__builtin_nand128("");
  P("tgabs32", FABS(m));
  P("tgabs64", FABS(-b));
  P("tgnan128", ISNAN(n));
  P("tgnan32", ISNAN(m));
  P("tgaddr32", __builtin_tgmath(&__builtin_fabsd32, (&__builtin_fabsd64), m));
  P("tgaddr64", __builtin_tgmath(&__builtin_fabsd32, (&__builtin_fabsd64), b));
  return 0;
}
