/* The conversion family under -Wconversion -Wno-sign-conversion
 * -Werror=shorten-64-to-32, a pragma region and a system header's macro. */
#include <implicit-conversion-macros.h>
short narrow(int i) { return i; }
unsigned sign(int i) { return i; }
int shorten(long l) { return l; }
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wimplicit-int-conversion"
short quiet(int i) { return i; }
#pragma clang diagnostic pop
#pragma clang diagnostic warning "-Wsign-conversion"
unsigned loud(int i) { return i; }
short macro(int i) { return NARROW(i); }
short user_macro_operand(long l) { return SAME(l); }
float precision(double d) { return d; }
short global;
void contexts(int i, long l) {
  short v = NARROW(i);
  global = NARROW(i);
  global = SAME(l);
  short w = SAME(l) + 1;
  (void)v; (void)w;
}
