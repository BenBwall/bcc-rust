/* Classifying a decimal signaling NaN raises no exception (C23 §F.3
   paragraph 6): each classification of a volatile signaling or quiet NaN
   of each format leaves libgcc's decimal invalid flag clear, as a
   comparison with it would not. GCC 13 fails on `isnormal` and
   `fpclassify` of a decimal value with an internal error, so this checks
   bcc's compiled code against its expected output alone. */
#include <stdio.h>

extern void __dfp_clear_except(int);
extern int __dfp_test_except(int);
#define INVALID 1 /* FE_INVALID on x86-64 */

#define CHECK(name, expression)                                             \
  do {                                                                      \
    __dfp_clear_except(INVALID);                                            \
    int value = (expression);                                               \
    printf(" %s=%d%s", name, value, __dfp_test_except(INVALID) ? "!" : ""); \
  } while (0)

#define CLASSIFY(T, s, x)                                                   \
  do {                                                                      \
    printf("%s", #x);                                                       \
    CHECK("fpclassify", __builtin_fpclassify(0, 1, 2, 3, 4, x));            \
    CHECK("isnormal", __builtin_isnormal(x));                               \
    CHECK("isnan", __builtin_isnan(x));                                     \
    CHECK("isinf", __builtin_isinf(x));                                     \
    CHECK("isinf_sign", __builtin_isinf_sign(x));                           \
    CHECK("isfinite", __builtin_isfinite(x));                               \
    CHECK("signbit", !!__builtin_signbit(x));                               \
    CHECK("issignaling", __builtin_issignaling(x));                         \
    CHECK("isnan" #s, __builtin_isnan##s(x));                               \
    CHECK("isinf" #s, __builtin_isinf##s(x));                               \
    CHECK("finite" #s, __builtin_finite##s(x));                             \
    printf("\n");                                                           \
  } while (0)

static volatile _Decimal32 snan32 = __builtin_nansd32(""), nan32 = -__builtin_nand32("");
static volatile _Decimal64 snan64 = -__builtin_nansd64(""), nan64 = __builtin_nand64("");
static volatile _Decimal128 snan128 = __builtin_nansd128(""), nan128 = __builtin_nand128("");

int main(void) {
  CLASSIFY(_Decimal32, d32, snan32);
  CLASSIFY(_Decimal32, d32, nan32);
  CLASSIFY(_Decimal64, d64, snan64);
  CLASSIFY(_Decimal64, d64, nan64);
  CLASSIFY(_Decimal128, d128, snan128);
  CLASSIFY(_Decimal128, d128, nan128);
  /* A comparison raises it, so the flag is read. */
  __dfp_clear_except(INVALID);
  volatile int less = snan64 < 1.0dd;
  printf("less=%d%s\n", less, __dfp_test_except(INVALID) ? "!" : "");
  return 0;
}
