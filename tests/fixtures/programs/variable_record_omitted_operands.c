/* GNU records with members of variable size defined in operands that code
   generation omits: a constant `&&` or `||` operand, an arm
   `__builtin_choose_expr` does not select, a constant `?:`'s other arm, an
   unselected `_Generic` association, a `__builtin_constant_p` operand. GCC
   13 lays each record out before the statement around it, also a cast's,
   a compound literal's and a `sizeof` of variable size there, which never
   run, and so does bcc; a statement expression's own statements and code
   that is never reached (`if (0)`, after `return`) lay nothing out. Each
   shape once crashed lowering, which evaluated a bound typed in an omitted
   operand. GCC 13 prints what the test expects. */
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
  show("and", r);
  r = 1 || sizeof(struct { char a[m(1)]; } *);
  show("or", r);
  r = g() && 0 && sizeof(struct { char a[m(1)]; } *);
  show("decided and", r);
  r = 0 && sizeof(sizeof(struct { char a[m(1)]; } *));
  show("nested sizeof", r);
  r = 0 && _Alignof(struct { char a[m(1)]; } *);
  show("alignof", r);
  r = 0 && sizeof(typeof(struct { char a[m(1)]; } *));
  show("typeof", r);
  r = 0 && (unsigned long)(struct { char a[m(1)]; } *)0;
  show("cast", r);
  r = 0 && (struct { char a[m(1)]; } *){0};
  show("compound literal", r);
  r = 0 && sizeof(void (*)(struct { char a[m(1)]; } *));
  show("prototype", r);
  r = 0 && ({ unsigned long q = sizeof(struct { char a[m(1)]; } *); q; });
  show("statement expression", r);
  r = 0 && sizeof(struct { char a[m(1)]; });
  show("variable size", r);
  r = __builtin_choose_expr(1, 0, sizeof(struct { char a[m(1)]; } *));
  show("choose", r);
  r = __builtin_choose_expr(0, 0, sizeof(struct { char a[m(1)]; } *));
  show("choose selected", r);
  unsigned long q = 0 && sizeof(struct { char a[m(1)]; } *);
  show("declaration", q);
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
