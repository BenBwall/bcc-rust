/* libgcc's decimal exception flags (`__dfp_clear_except`,
   `__dfp_test_except`, `__dfp_raise_except`) and rounding mode
   (`__dfp_set_round`, `__dfp_get_round`), as GCC's `gcc.dg/dfp` tests use
   them: each operation's flags, the flags accumulating until cleared, a
   test reading only the masked flags, a raise without an operation, a
   comparison with a signaling NaN raising invalid where one with a quiet
   NaN raises nothing, and the mode a program stores read back, a number
   libgcc does not define included. FE_* are x86-64's bits. */
#include <stdio.h>

extern void __dfp_set_round(int);
extern int __dfp_get_round(void);
extern void __dfp_clear_except(int); /* As GCC's tests declare it. */
extern int __dfp_test_except(int);
extern void __dfp_raise_except(int);

#define FE_INVALID 0x01
#define FE_DIVBYZERO 0x04
#define FE_OVERFLOW 0x08
#define FE_UNDERFLOW 0x10
#define FE_INEXACT 0x20
#define FE_ALL_EXCEPT 0x3d

volatile _Decimal32 a32, b32, c32;
volatile _Decimal64 a64, b64, c64;
volatile _Decimal128 a128, b128, c128;
volatile int i;
volatile double d;

static void show(const char *what) {
  printf("%-24s %02x\n", what, __dfp_test_except(FE_ALL_EXCEPT));
  __dfp_clear_except(FE_ALL_EXCEPT);
}

int main(void) {
  show("start");
  a64 = 2.DD, b64 = 0.DD, c64 = a64 / b64;
  show("2/0");
  a64 = 0.DD, c64 = a64 / b64;
  show("0/0");
  a32 = __builtin_infd32(), b32 = -a32, c32 = a32 + b32;
  show("inf+-inf");
  a128 = 0.DL, b128 = __builtin_infd128(), c128 = a128 * b128;
  show("0*inf");
  a64 = __builtin_nansd64(""), c64 = a64 + 1.DD;
  show("snan+1");
  a64 = __builtin_nand64(""), c64 = a64 + 1.DD;
  show("nan+1");
  a64 = __builtin_nansd64(""), i = a64 == 1.DD;
  show("snan==1");
  a64 = __builtin_nand64(""), i = a64 < 1.DD;
  show("nan<1");
  a64 = 9.9E384DD, b64 = 1E-3DD, c64 = a64 / b64;
  show("overflow");
  a64 = 1E-383DD, b64 = 1E-16DD, c64 = a64 * b64;
  show("underflow");
  a64 = 1E-398DD, b64 = 1.DD, c64 = a64 * b64;
  show("exact subnormal");
  a128 = 1.DL, b128 = 3.DL, c128 = a128 / b128;
  show("1/3");
  a64 = 1.5DD, i = a64;
  show("(int)1.5");
  a64 = 1E10DD, i = a64;
  show("(int)1e10");
  a64 = 9.999999E96DD, a32 = a64;
  show("64->32 exact");
  a64 = 1.1111111DD, a32 = a64;
  show("64->32 inexact");
  a32 = __builtin_nansd32(""), a64 = a32;
  show("snan 32->64");
  d = 1.0e97, a32 = d;
  show("double->32 overflow");
  d = 0.00048828125, a32 = d;
  show("double->32 inexact");
  a64 = 1.DD, b64 = 3.DD, c64 = a64 / b64;
  a64 = 2.DD, b64 = 0.DD, c64 = a64 / b64;
  printf("%-24s %02x\n", "accumulated", __dfp_test_except(FE_ALL_EXCEPT));
  printf("%-24s %02x\n", "masked", __dfp_test_except(FE_DIVBYZERO | FE_INVALID));
  __dfp_clear_except(FE_INEXACT);
  show("cleared (all, by libgcc)");
  __dfp_raise_except(FE_OVERFLOW | FE_UNDERFLOW);
  show("raised");
  __dfp_raise_except(0x7fffffc2);
  show("raised other bits");
  for (int mode = -1; mode < 7; mode++) {
    __dfp_set_round(mode);
    printf("set %d get %d\n", mode, __dfp_get_round());
  }
  __dfp_set_round(3);
  a64 = 1.DD, b64 = 3.DD, c64 = a64 / b64;
  __dfp_set_round(0);
  a64 = 2.DD, c64 = a64 / b64;
  show("1/3 toward zero, 2/3");
  return 0;
}
