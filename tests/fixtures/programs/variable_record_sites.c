/* GNU records with members of variable size defined where a type name or a
   parameter's type is written: the expression the type name is in lays the
   record out, evaluating its members' bounds, when it is evaluated (inside
   `sizeof` too, whose operand is then variably modified), and a function
   lays out a record its parameter's type defines on entry, with the
   parameter, whether it is a nested function or not. GCC 15 prints
   "2 2 12 7 33 4433", as its gcc.dg/typename-vla-5.c, typename-vla-6.c and
   pr106465.c require; GCC 13 prints 1 for the first two and stops with an
   internal error at `inner`'s parameter (PR c/106465). */
#include <stdio.h>
static int literal_operand(void) {
  int a = 1;
  char tmp[2];
  return (int)sizeof(*(++a, (struct { char (*x)[a]; }){&tmp}).x);
}
static int literal_in_operand(void) {
  int a = 1;
  char tmp[2];
  return (int)(++a, sizeof(*((struct { char (*x)[a]; }){&tmp}).x));
}
static int type_operand(int a) {
  return (int)sizeof(struct { char x[a]; int y; });
}
static int cast_operand(int a) {
  return (int)sizeof((struct { char x[a]; } *)0)->x;
}
static int parameter(int m, struct foo { char p[++m]; } *b) {
  struct foo t;
  t.p[0] = 'x';
  *b = t;
  return m * 10 + (int)sizeof(b->p);
}
static int nested(int n) {
  char buffer[32];
  int outer(struct { char p[++n]; } *b) {
    return n * 10 + (int)sizeof(b->p);
  }
  int first = outer((void *)buffer);
  int inner(int m, struct { char p[++m]; } *b) {
    return m * 10 + (int)sizeof(b->p);
  }
  return first * 100 + inner(2, (void *)buffer);
}
int main(void) {
  char buffer[32];
  printf("%d %d %d %d %d %d\n", literal_operand(), literal_in_operand(),
         type_operand(5), cast_operand(7), parameter(2, (void *)buffer),
         nested(3));
  return 0;
}
