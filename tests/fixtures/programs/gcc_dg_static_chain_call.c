/* `__builtin_call_with_static_chain` makes its call with the pointer as
   the static chain, `%r10` on x86-64, and has the call's value; a function
   that takes no chain ignores it.  */
#include <stdio.h>

static int
add (int a, int b)
{
  return a + b;
}

struct pair
{
  long lo, hi;
};

static struct pair
make (long x)
{
  struct pair p = { x, -x };
  return p;
}

static int (*volatile indirect) (int, int) = add;

int
main (void)
{
  char c;
  int direct = __builtin_call_with_static_chain (add (2, 3), &c);
  int through = __builtin_call_with_static_chain ((indirect (4, 5)), (void *) 0);
  struct pair p = __builtin_call_with_static_chain (make (7), &c);
  printf ("%d %d %ld %ld\n", direct, through, p.lo, p.hi);
  return 0;
}
