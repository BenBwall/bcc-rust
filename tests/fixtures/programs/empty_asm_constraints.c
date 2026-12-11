/* GCC takes an `asm` input whose constraint, or one alternative of it,
   is empty: the operand is evaluated, side effects included, and the
   assembly receives nothing of it. Clang refuses the form, so this runs
   under the GCC identity only. As in GCC's
   gcc.dg/torture/stackalign/builtin-return-1.c. */
#include <stdio.h>
static int calls;
static int g(void) { return ++calls; }
static int pass(int v) {
  int dummy = v * 2;
  __asm__ ("" : : "" (dummy));
  return dummy;
}
int main(void) {
  int x = 3;
  struct { int a[8]; } s = {{1}};
  double d = 1.5;
  __asm__ ("" : : "" (x++));
  __asm__ volatile ("" : : "" (g()), "" (s), "" (d), "r" (x));
  __asm__ ("" : : "r," (g()));
  printf("%d %d %d %d %g\n", x, calls, pass(21), s.a[0], d);
  return 0;
}
