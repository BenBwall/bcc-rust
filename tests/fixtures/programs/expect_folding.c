/* `__builtin_expect` and `__builtin_expect_with_probability` of a value
   the claimed compiler takes for a constant fold to it converted to
   `long`, whatever the expected value, which is then never evaluated, a
   constant query in it included; in constant contexts too. GCC takes no
   comma or subscript for a constant there and evaluates the expected
   value; Clang folds them, but not a `__builtin_constant_p` it leaves to
   the optimizer. */
#include <stdio.h>

extern long hint;
long hint = 1;
static int seen;

enum { A = __builtin_expect(2.5, 1), B = __builtin_expect(2, hint) };
static int bound[__builtin_expect(3, hint)];
_Static_assert(__builtin_expect(2, hint) == 2, "assert");
static long folded = __builtin_expect(7.9, hint);
static long probable = __builtin_expect_with_probability(-3.5, hint, 0.5);

#define P(e)                                                                \
  do {                                                                      \
    seen = 0;                                                               \
    long v = __builtin_expect((e), ++seen);                                 \
    printf("%-28s %ld %d\n", #e, v, seen);                                  \
  } while (0)

int main(int argc, char **argv) {
  (void)argv;
  printf("%d %d %zu %ld %ld\n", A, B, sizeof bound / sizeof bound[0], folded, probable);
  switch (argc) {
  case __builtin_expect(1, hint):
    printf("case\n");
    break;
  default:
    break;
  }
  seen = 0;
  long v = __builtin_expect(8, __builtin_constant_p(argc) + ++seen);
  printf("constant query in the hint %ld %d\n", v, seen);
  seen = 0;
  v = __builtin_expect_with_probability(9, ++seen, 0.9);
  printf("probability %ld %d\n", v, seen);
  P(8);
  P(2.5);
  P(A);
  P(sizeof(int));
  P(1 ? 8 : argc);
  P(0 && argc);
  P((char)300);
  P(argc);
  P((1, 8));
  P("ab"[0]);
#ifdef __clang__
  /* GCC answers this query at -O0 but not when it optimizes. */
  P(__builtin_constant_p(argc));
#endif
  return 0;
}
