/* C99 inline-only definitions with no external definition anywhere: a
   call may use the inline definition (C99 6.7.4p6), so an optimizing
   compiler that expands each call needs none, as gcc.dg/pr48837 and
   gcc.dg/20031102-1 assume at -O2. Without optimization the calls name
   the missing external functions and the program does not link, as with
   GCC and Clang at -O0. Prints "42 5 1 6". */
int printf (const char *, ...);

int value = 1;

inline int
twice (int x)
{
  return 2 * x;
}

inline const int *
pick (const int *a, const int *b)
{
  return *a ? a : b;
}

inline char
positive (void)
{
  return __builtin_expect (value == 1, 1);
}

inline int
sum3 (int a, int b, int c)
{
  return twice (a) / 2 + b + c;
}

int
main (void)
{
  int a = 0, b = 5;
  printf ("%d %d %d %d\n", twice (21), *pick (&a, &b), positive (),
          sum3 (1, 2, 3));
  return 0;
}
