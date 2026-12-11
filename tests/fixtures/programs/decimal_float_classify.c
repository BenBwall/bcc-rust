/* The classifications of a decimal value that GCC 13 fails on with an
   internal error ("in build_real, at tree.cc:2390"): `isnormal` and
   `fpclassify` anywhere, and `isinf`, `isinf_sign` and `isfinite` at run
   time; and those it leaves to a library routine that libgcc lacks
   (`finited32`). Their values are C23's (§7.12.3): a value is normal from
   10^emin (1E-95, 1E-383, 1E-6143), and subnormal below that. Each value
   is classified once folded and once at run time, which agree but for
   `isinf` of a negative infinity: folded -1, as GCC folds it, and 1 at run
   time, as libgcc's `isinfd32` gives it; a `!` marks the difference. */
#include <stdio.h>

#define CLASSES(x)                                                          \
  __builtin_isnormal(x), __builtin_fpclassify(10, 11, 12, 13, 14, x),       \
      __builtin_isinf(x), __builtin_isinf_sign(x), __builtin_isfinite(x)

/* Each row is one value, as a row of its folded classes or as the value. */
#define VALUES32                                                            \
  {ROW(_Decimal32, d32, 2.5df), ROW(_Decimal32, d32, -0.0df),               \
   ROW(_Decimal32, d32, __builtin_infd32()),                                \
   ROW(_Decimal32, d32, -__builtin_infd32()),                               \
   ROW(_Decimal32, d32, __builtin_nand32("")),                              \
   ROW(_Decimal32, d32, -__builtin_nansd32("")),                            \
   ROW(_Decimal32, d32, 1E-95df), ROW(_Decimal32, d32, -99E-97df),          \
   ROW(_Decimal32, d32, 1E-101df), ROW(_Decimal32, d32, 9999999E90df),      \
   ROW(_Decimal32, d32, 12345678E-102df)}
#define VALUES64                                                            \
  {ROW(_Decimal64, d64, -2.5dd), ROW(_Decimal64, d64, 0.0dd),               \
   ROW(_Decimal64, d64, __builtin_infd64()),                                \
   ROW(_Decimal64, d64, -__builtin_infd64()),                               \
   ROW(_Decimal64, d64, __builtin_nansd64("")),                             \
   ROW(_Decimal64, d64, 1E-383dd), ROW(_Decimal64, d64, 999E-386dd),        \
   ROW(_Decimal64, d64, 1E-398dd), ROW(_Decimal64, d64, 1E-100dd)}
#define VALUES128                                                           \
  {ROW(_Decimal128, d128, 1.5dl), ROW(_Decimal128, d128, -0.0dl),           \
   ROW(_Decimal128, d128, __builtin_infd128()),                             \
   ROW(_Decimal128, d128, -__builtin_infd128()),                            \
   ROW(_Decimal128, d128, -__builtin_nand128("")),                          \
   ROW(_Decimal128, d128, 1E-6143dl), ROW(_Decimal128, d128, -9E-6144dl),   \
   ROW(_Decimal128, d128, 1E-6176dl), ROW(_Decimal128, d128, 1E-398dl)}

#define ROW(T, s, x) {CLASSES((T)(x)), __builtin_finite##s((T)(x))}
static const int folded32[][6] = VALUES32;
static const int folded64[][6] = VALUES64;
static const int folded128[][6] = VALUES128;
#undef ROW
#define ROW(T, s, x) (T)(x)
static volatile _Decimal32 values32[] = VALUES32;
static volatile _Decimal64 values64[] = VALUES64;
static volatile _Decimal128 values128[] = VALUES128;
#undef ROW

#define PRINT(T, s, folded, values)                                         \
  for (unsigned i = 0; i < sizeof values / sizeof values[0]; i++) {         \
    T x = values[i];                                                        \
    int run[6] = {CLASSES(x), __builtin_finite##s(x)};                      \
    printf(#T "[%u]:", i);                                                  \
    for (unsigned j = 0; j < 6; j++)                                        \
      printf(" %d%s", run[j], run[j] == folded[i][j] ? "" : "!");           \
    printf("\n");                                                           \
  }

/* Encodings read field by field: the coefficient after the exponent, or
   after `11` and the exponent below an implied `100`; one of 10^p or more
   is non-canonical and reads as zero (IEEE 754-2008 §3.5.2). */
#define SMALL(t, e, c) ((e) << (t) | (c))
#define LARGE(w, t, e, low) ((T)3 << ((w) - 3) | (e) << ((t) - 2) | (low))
#define T unsigned long long
static const T raw32[] = {
    SMALL(23, 6ull, 1),          SMALL(23, 5ull, 9),
    SMALL(23, 5ull, 10),         SMALL(23, 0ull, 1000000),
    SMALL(23, 0ull, 999999),     LARGE(32, 23, 0ull, 0x1FFFFF),
    LARGE(32, 23, 0ull, 0x189680), LARGE(32, 23, 0ull, 0x18967F),
    SMALL(23, 191ull, 0),        SMALL(23, 191ull, 0x7FFFFF) | 1ull << 31};
static const T raw64[] = {
    LARGE(64, 53, 0ull, 9999999999999999ull - (1ull << 53)),
    LARGE(64, 53, 0ull, 10000000000000000ull - (1ull << 53)),
    SMALL(53, 14ull, 9), SMALL(53, 15ull, 1), SMALL(53, 0ull, 1000000000000000ull),
    SMALL(53, 0ull, 999999999999999ull)};
#undef T
#define T unsigned __int128
#define E34 ((T)10000000000000000ull * 10000000000000000ull * 100)
static const T raw128[] = {
    SMALL(113, (T)0, E34), SMALL(113, (T)0, E34 - 1), LARGE(128, 113, (T)0, 1),
    SMALL(113, (T)32, 9),  SMALL(113, (T)33, 1),      SMALL(113, (T)33, E34 - 1)};
#undef T

#define RAW(T, U, raw)                                                      \
  for (unsigned i = 0; i < sizeof raw / sizeof raw[0]; i++) {               \
    union { U bits; T value; } u = {raw[i]};                                \
    volatile T x = u.value;                                                 \
    printf(#raw "[%u]: %d %d\n", i,                                         \
           __builtin_fpclassify(10, 11, 12, 13, 14, x), __builtin_isnormal(x)); \
  }

/* The class codes are `int` arguments: 4294967297 is 1, folded and at
   run time. */
#define WIDE(x) __builtin_fpclassify(0, 1, 4294967297LL, 3, 4, x)
static long long wide = WIDE(1.0dd);

int main(void) {
  PRINT(_Decimal32, d32, folded32, values32)
  PRINT(_Decimal64, d64, folded64, values64)
  PRINT(_Decimal128, d128, folded128, values128)
  /* A NaN's class wins over the others, an infinity's over normal. */
  volatile _Decimal64 nan = -__builtin_nand64("");
  printf("%d %d\n", __builtin_fpclassify(1, 2, 3, 4, 5, nan),
         __builtin_fpclassify(1, 2, 3, 4, 5, __builtin_infd64()));
  RAW(_Decimal32, unsigned, raw32)
  RAW(_Decimal64, unsigned long long, raw64)
  RAW(_Decimal128, unsigned __int128, raw128)
  volatile _Decimal64 one = 1.0dd;
  printf("%lld %lld\n", wide, (long long)WIDE(one));
  return 0;
}
