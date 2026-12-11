/* Conversions of decimal values to the integer types narrower than `int`
   call libgcc's routine for `int` or `unsigned int` by the destination's
   signedness, as GCC's code does (`(unsigned char)x` calls
   `__bid_fixunsddsi`), so a negative value converted to an unsigned type
   raises libgcc's invalid flag and gives 0, not `__bid_fixddsi`'s inexact
   flag and a wrapped value. In-range values, values out of the narrow
   type's range but within `int`'s, and negative ones, from each format,
   with the value and the flags each conversion raised (x86-64's FE_*
   bits). */
#include <stdio.h>

extern void __dfp_clear_except(void);
extern int __dfp_test_except(int);

#define SHOW(T, x)                                                          \
  do {                                                                      \
    __dfp_clear_except();                                                   \
    T converted = (T)(x);                                                   \
    printf(" %s=%lld/%02x", #T, (long long)converted,                       \
           __dfp_test_except(0x3d));                                        \
  } while (0)

#define ROW(D, x)                                                           \
  do {                                                                      \
    volatile D value = (x);                                                 \
    printf("%-12s", #D);                                                    \
    SHOW(_Bool, value);                                                     \
    SHOW(char, value);                                                      \
    SHOW(signed char, value);                                               \
    SHOW(unsigned char, value);                                             \
    SHOW(short, value);                                                     \
    SHOW(unsigned short, value);                                            \
    struct { unsigned u : 5; int s : 5; } bits;                             \
    __dfp_clear_except();                                                   \
    bits.u = value;                                                         \
    bits.s = value;                                                         \
    printf(" bits=%u,%d/%02x\n", bits.u, bits.s, __dfp_test_except(0x3d));  \
  } while (0)

#define VALUES(D, s)                                                        \
  do {                                                                      \
    ROW(D, 1.75##s);                                                        \
    ROW(D, -1.25##s);                                                       \
    ROW(D, -0.5##s);                                                        \
    ROW(D, 255.##s);                                                        \
    ROW(D, 300.5##s);                                                       \
    ROW(D, -129.5##s);                                                      \
    ROW(D, 70000.5##s);                                                     \
    ROW(D, -40000.##s);                                                     \
  } while (0)

int main(void) {
  VALUES(_Decimal32, DF);
  VALUES(_Decimal64, DD);
  VALUES(_Decimal128, DL);
  return 0;
}
