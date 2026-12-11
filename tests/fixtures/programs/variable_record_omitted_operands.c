/* GNU records with members of variable size defined in operands that code
   generation omits. A record no evaluation reaches is laid out before the
   statement around it (`variable_record_layouts.c`), but not inside an
   operand bcc omits: a constant `&&` or `||` operand, an arm
   `__builtin_choose_expr` does not select, a statement that is never
   reached. There its bounds stay unevaluated (log 0), where GCC 13 still
   lays the record out (log 1) except in `if (0)` and after `return`; the
   arms of a constant `?:`, an unselected `_Generic` association and a
   `__builtin_constant_p` operand are laid out as GCC lays them out. Each
   shape once crashed lowering, which evaluated a bound in an omitted
   operand. */
#include <stdio.h>
static int log;
static int m(int n) {
  log = log * 10 + n;
  return 2;
}
static int g(void) { return 0; }
static void show(const char *what, unsigned long value) {
  printf("%s %d %lu\n", what, log, value);
  log = 0;
}
int main(void) {
  unsigned long r;
  r = 0 && sizeof(struct { char a[m(1)]; } *);
  show("and", r); /* GCC: and 1 0 */
  r = 1 || sizeof(struct { char a[m(1)]; } *);
  show("or", r); /* GCC: or 1 1 */
  r = g() && 0 && sizeof(struct { char a[m(1)]; } *);
  show("decided and", r); /* GCC: decided and 1 0 */
  r = 0 && sizeof(sizeof(struct { char a[m(1)]; } *));
  show("nested sizeof", r); /* GCC: nested sizeof 1 0 */
  r = 0 && _Alignof(struct { char a[m(1)]; } *);
  show("alignof", r); /* GCC: alignof 1 0 */
  r = 0 && sizeof(typeof(struct { char a[m(1)]; } *));
  show("typeof", r); /* GCC: typeof 1 0 */
  r = 0 && (unsigned long)(struct { char a[m(1)]; } *)0;
  show("cast", r); /* GCC: cast 1 0 */
  r = 0 && (struct { char a[m(1)]; } *){0};
  show("compound literal", r); /* GCC: compound literal 1 0 */
  r = 0 && sizeof(void (*)(struct { char a[m(1)]; } *));
  show("prototype", r); /* GCC: prototype 1 0 */
  r = 0 && ({ unsigned long q = sizeof(struct { char a[m(1)]; } *); q; });
  show("statement expression", r);
  r = 0 && sizeof(struct { char a[m(1)]; });
  show("variable size", r); /* GCC: variable size 1 0 */
  r = __builtin_choose_expr(1, 0, sizeof(struct { char a[m(1)]; } *));
  show("choose", r); /* GCC: choose 1 0 */
  r = __builtin_choose_expr(0, 0, sizeof(struct { char a[m(1)]; } *));
  show("choose selected", r);
  unsigned long q = 0 && sizeof(struct { char a[m(1)]; } *);
  show("declaration", q); /* GCC: declaration 1 0 */
  r = 1 ? 0 : sizeof(struct { char a[m(1)]; } *);
  show("conditional else", r);
  r = 0 ? sizeof(struct { char a[m(1)]; } *) : 0;
  show("conditional then", r);
  r = 1 ?: sizeof(struct { char a[m(1)]; } *);
  show("conditional omitted", r);
  r = 1 ? 0 : sizeof(sizeof(struct { char a[m(1)]; } *));
  show("conditional nested sizeof", r);
  r = _Generic(0, int: 0, long: sizeof(struct { char a[m(1)]; } *));
  show("generic", r);
  r = __builtin_constant_p(sizeof(struct { char a[m(1)]; } *));
  show("constant_p", r);
  r = 0;
  if (0)
    r = sizeof(struct { char a[m(1)]; } *);
  show("if 0", r);
  if (r == 0)
    return 0;
  r = sizeof(struct { char a[m(1)]; } *);
  show("after return", r);
  return 0;
}
