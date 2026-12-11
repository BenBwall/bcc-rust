/* `__builtin_expect` and `__builtin_expect_with_probability` of a
   constant value fold to it, converted to `long`, wherever GCC and Clang
   require a constant: static initializers, enumerators, array bounds,
   `case` labels and `_Static_assert`, whatever the expected value is.
   Both then drop the expected value: its side effects happen only when
   the value is no constant. */
#include <stdio.h>
int g = 9;
static int calls;
static long hint(void) { return ++calls; }
static long a = __builtin_expect(2.5 != 0, 1);
static long b = __builtin_expect(3 != 0, 1);
static long c = __builtin_expect(7, 0) + 1;
static long d = __builtin_expect(2.5, 1);
static long e = __builtin_expect(-4, g);
static double f = __builtin_expect_with_probability(5, 1, 0.5);
static int t = __builtin_expect(3, 0) ? 10 : 20;
static unsigned char u = (unsigned char)__builtin_expect(0x1ff, 0);
enum { E = __builtin_expect(4, 4), F = __builtin_expect_with_probability(6 != 0, 1, 0.9) * 8 };
static char bound[__builtin_expect(3, 0)];
_Static_assert(__builtin_expect(1.5, 1) == 1, "converted to long");
_Static_assert(sizeof bound == 3, "a constant bound");

static int classify(int v) {
  switch (v) {
  case __builtin_expect(2, 0): return 20;
  case __builtin_expect_with_probability(5, 5, 1.0): return 50;
  default: return 0;
  }
}

int main(void) {
  long r = __builtin_expect(8, hint());
  long s = __builtin_expect_with_probability(9, hint(), 0.25);
  long v = __builtin_expect(g, hint());
  printf("%ld %ld %ld %ld %ld %g %d %d\n", a, b, c, d, e, f, t, u);
  printf("%d %d %d %d %d\n", E, F, (int)sizeof bound, classify(2), classify(5));
  printf("%ld %ld %ld %d\n", r, s, v, calls);
  return 0;
}
