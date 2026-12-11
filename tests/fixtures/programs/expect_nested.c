/* A `__builtin_expect` whose value operand is another one: GCC keeps the
   inner call alone (`fold_builtin_expect`), through parentheses, integer
   conversions and a comparison with an integer constant, and drops the
   outer expected value; Clang evaluates both. A constant inner call
   folds under both, and neither expected value is evaluated. */
#include <stdio.h>

static volatile int value = 7;
static int x, inner, outer;

#define SHOW(name, e)                                                       \
  do {                                                                      \
    x = inner = outer = 0;                                                  \
    long v = (e);                                                           \
    printf("%-10s %ld %d %d %d\n", name, v, x, inner, outer);               \
  } while (0)

int main(void) {
  SHOW("plain", __builtin_expect(__builtin_expect(value, ++inner), ++outer));
  SHOW("paren", __builtin_expect((__builtin_expect(value, ++inner)), ++outer));
  SHOW("cast", __builtin_expect((long)__builtin_expect(value, ++inner), ++outer));
  SHOW("int", __builtin_expect((int)__builtin_expect(value, ++inner), ++outer));
  SHOW("compare", __builtin_expect(__builtin_expect(value, ++inner) == 7, ++outer));
  SHOW("nonzero", __builtin_expect(__builtin_expect(value, ++inner) != 0, ++outer));
  SHOW("prob-in",
       __builtin_expect(__builtin_expect_with_probability(value, ++inner, 0.5), ++outer));
  SHOW("prob-out",
       __builtin_expect_with_probability(__builtin_expect(value, ++inner), ++outer, 0.5));
  SHOW("triple",
       __builtin_expect(__builtin_expect(__builtin_expect(value, ++x), ++inner), ++outer));
  SHOW("constant", __builtin_expect(__builtin_expect(8, ++inner), ++outer));
  /* Not a call once compared with a variable, nor under arithmetic. */
  SHOW("variable", __builtin_expect(__builtin_expect(value, ++inner) == value, ++outer));
  SHOW("negated", __builtin_expect(-__builtin_expect(value, ++inner), ++outer));
  return 0;
}
