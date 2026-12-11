/* Decimal arithmetic and conversions in each of libgcc's five decimal
   rounding modes (`__dfp_set_round`, BID numbering: 0 to nearest even,
   1 downward, 2 upward, 3 toward zero, 4 to nearest away from zero), with
   the encoding of each result and the exception flags it raised
   (`__dfp_test_except`, in x86-64's FE_* bits). The operands are volatile,
   so every operation runs in libgcc's routines, or in the interpreter's
   copy of them, under the mode set at run time: ties, results just inside
   and beyond the greatest finite value, subnormal results and the least
   subnormal, exact cancellation (whose zero is negative only downward),
   and the conversions between the decimal formats, integers and the
   binary formats. A negative operand is negated in its initializer: GCC
   converts `(_Decimal32)-x` as `-(_Decimal32)x`, which differs from
   bcc's order outside the symmetric modes. */
#include <stdio.h>
#include <string.h>

extern void __dfp_set_round(int);
extern int __dfp_get_round(void);
extern void __dfp_clear_except(void);
extern int __dfp_test_except(int);

static void flags(void) {
  printf(" [%02x]\n", __dfp_test_except(0x3d));
  __dfp_clear_except();
}

static void d32(const char *what, _Decimal32 x) {
  unsigned bits;
  memcpy(&bits, &x, sizeof bits);
  printf("  %-12s %08x", what, bits);
  flags();
}

static void d64(const char *what, _Decimal64 x) {
  unsigned long long bits;
  memcpy(&bits, &x, sizeof bits);
  printf("  %-12s %016llx", what, bits);
  flags();
}

static void d128(const char *what, _Decimal128 x) {
  unsigned long long bits[2];
  memcpy(bits, &x, sizeof bits);
  printf("  %-12s %016llx%016llx", what, bits[1], bits[0]);
  flags();
}

static void integer(const char *what, long long x) {
  printf("  %-12s %lld", what, x);
  flags();
}

static void binary(const char *what, double x) {
  unsigned long long bits;
  memcpy(&bits, &x, sizeof bits);
  printf("  %-12s %016llx", what, bits);
  flags();
}

static void half(const char *what, _Float16 x) {
  unsigned short bits;
  memcpy(&bits, &x, sizeof bits);
  printf("  %-12s %04x", what, bits);
  flags();
}

static void single(const char *what, float x) {
  unsigned bits;
  memcpy(&bits, &x, sizeof bits);
  printf("  %-12s %08x", what, bits);
  flags();
}

volatile _Decimal32 one32 = 1.DF, three32 = 3.DF, half32 = 0.5DF,
                    big32 = 1234567.DF, max32 = 9.999999E96DF,
                    tiny32 = 1E-95DF, ten32 = 10.DF;
volatile _Decimal64 one64 = 1.DD, three64 = 3.DD, half64 = 0.5DD,
                    even64 = 1234567890123456.DD,
                    odd64 = 1234567890123455.DD,
                    max64 = 9.999999999999999E384DD, ten64 = 10.DD,
                    least64 = 1E-398DD, normal64 = 1E-383DD,
                    two64 = 2.DD, tie64 = 1.1111125DD,
                    negative_tie64 = -1.1111125DD,
                    above64 = 1.1111135DD, wide64 = 1.111111111111111DD;
volatile _Decimal128 one128 = 1.DL, three128 = 3.DL, half128 = 0.5DL,
                     even128 = 1234567890123456789012345678901234.DL,
                     tie128 = 1.1111111111111125DL,
                     negative_tie128 = -1.1111111111111125DL, huge128 = 1E97DL,
                     small128 = 1E-400DL, large128 = 1E400DL;
volatile int int_tie = 12345675, int_long = 123456789;
volatile long long long_tie = 12345678901234565LL;
volatile double tenth = 0.1, negative_tenth = -0.1, minute = 1e-100,
                vast = 1e300, below95 = 9.99999995e-96;
/* Just below the least normal magnitudes: libgcc decides tininess after
   rounding, so a result rounding up to the least normal value raises no
   underflow. */
volatile _Decimal64 below_float = 1.17549434e-38DD,
                    product64 = 999999999e-392DD, factor64 = 1.000000001DD;
volatile _Decimal128 below32 = 9.9999995e-96DL;
volatile _Decimal32 product32 = 9090909e-101DF, factor32 = 0.11DF;
/* Midway between two _Float16 values by a hair: libgcc converts through
   float, which rounds it to the midpoint, and then to even. */
volatile _Decimal64 half_tie = 1.000488281250001DD;

static void run(int mode) {
  __dfp_set_round(mode);
  printf("mode %d (get_round %d)\n", mode, __dfp_get_round());
  __dfp_clear_except();
  d64("1/3", one64 / three64);
  d64("-1/3", -one64 / three64);
  d64("2/3", two64 / three64);
  d64("tie even", even64 + half64);
  d64("tie odd", odd64 + half64);
  d64("-tie odd", -odd64 - half64);
  d64("max*10", max64 * ten64);
  d64("-max*10", -max64 * ten64);
  d64("max+1", max64 + one64);
  d64("normal/3", normal64 / three64);
  d64("least/2", least64 / two64);
  d64("-least/2", -least64 / two64);
  d64("least*3/2", least64 * three64 / two64);
  d64("1-1", one64 - one64);
  d64("-1+1", -one64 + one64);
  d32("1/3", one32 / three32);
  d32("-1/3", -one32 / three32);
  d32("tie", big32 + half32);
  d32("max*10", max32 * ten32);
  d32("tiny/3", tiny32 / three32);
  d128("1/3", one128 / three128);
  d128("-1/3", -one128 / three128);
  d128("tie", even128 + half128);
  d32("64->32 tie", tie64);
  d32("64->32", above64);
  d32("-64->32 tie", negative_tie64);
  d64("128->64 tie", tie128);
  d64("-128->64", negative_tie128);
  d32("128->32 huge", huge128);
  d64("128->64 tiny", small128);
  d32("int tie", int_tie);
  d32("-int tie", -int_tie);
  d32("int", int_long);
  d64("long tie", long_tie);
  integer("2.5->int", (int)(wide64 * two64));
  integer("1e10->int", (int)(max64 / max64 * 1E10DD));
  binary("1/3->double", one64 / three64);
  binary("0.1df->dbl", one32 / ten32);
  single("1/3->float", one64 / three64);
  binary("tiny->double", small128);
  binary("large->double", large128);
  d32("0.1->32", tenth);
  d64("0.1->64", tenth);
  d32("-0.1->32", negative_tenth);
  d32("1e-100->32", minute);
  d32("1e300->32", vast);
  d128("1e300->128", vast);
  single("tiny->float", below_float);
  d32("tiny 128->32", below32);
  d32("tiny dbl->32", below95);
  d32("tiny mul32", product32 * factor32);
  d64("tiny mul64", product64 * factor64);
  half("tie->f16", half_tie);
}

int main(void) {
  for (int mode = 0; mode < 5; mode++)
    run(mode);
  __dfp_set_round(0);
  return 0;
}
