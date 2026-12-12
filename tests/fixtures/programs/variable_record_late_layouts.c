/* GNU records with members of variable size that the program uses after
   the operand that defines them, `offsetof` of such a record, and records
   defined in a statement expression inside `sizeof`. GCC lays out a record
   no evaluation reaches before the statement around it, as for a constant
   `sizeof`, so a tag a skipped operand defines has its size afterwards,
   `offsetof`'s type name runs its member bounds once, before the
   statement, wherever the call is, and a record in a statement
   expression's statement waits for that statement, which an unevaluated
   operand never runs. GCC 13 prints what the test expects. */
#include <stdio.h>
static int log;
static int m(int n) {
  log = log * 10 + n;
  return 3;
}
static int g(void) {
  log = log * 10 + 9;
  return 0;
}
static void show(const char *what, unsigned long value) {
  printf("%s %d %lu\n", what, log, value);
  log = 0;
}
int main(void) {
  (void)(0 && sizeof(struct S { char a[m(1)]; } *));
  show("tag", sizeof(struct S));
  typedef struct S T;
  show("typedef", sizeof(T));
  struct S x[3], *p = x;
  show("pointer", (unsigned long)((char *)(p + 2) - (char *)p));
  x[1].a[2] = 7;
  show("object", sizeof x + (unsigned long)x[1].a[2]);
  {
    {
      show("block", sizeof(struct S));
    }
  }
  (void)(1 || sizeof(struct U { char a[m(2)]; } *));
  show("or", sizeof(struct U));
  (void)__builtin_choose_expr(0, sizeof(struct V { char a[m(3)]; } *), 0);
  show("choose", sizeof(struct V));
  show("offsetof", __builtin_offsetof(struct { char a[m(1)]; char b; }, b));
  unsigned long r = (g(), __builtin_offsetof(struct { char a[m(1)]; char b; }, b));
  show("offsetof order", r);
  show("offsetof first", __builtin_offsetof(struct { char a[1]; char b[m(1)]; char c; }, b));
  show("offsetof nested",
       __builtin_offsetof(struct { struct { char x; char y[m(1)]; } s; char a[m(2)]; }, s.y));
  show("offsetof in sizeof", sizeof(__builtin_offsetof(struct { char a[m(1)]; char b; }, b)));
  show("offsetof in array",
       sizeof(char[__builtin_offsetof(struct { char a[m(1)]; char b; }, b)]));
  show("offsetof skipped", 0 && __builtin_offsetof(struct { char a[m(1)]; char b; }, b));
  (void)(0 && __builtin_offsetof(struct W { char a[m(4)]; char b; }, b));
  show("offsetof tag", __builtin_offsetof(struct W, b));
  show("statement expression in sizeof",
       sizeof(({ sizeof(struct { char a[m(1)]; } *); })));
  show("statement expression", ({ sizeof(struct { char a[m(1)]; } *); }));
  {
    goto over;
    (void)(0 && sizeof(struct { char a[m(5)]; } *));
  }
over:
  show("goto", 0);
  return 0;
}
