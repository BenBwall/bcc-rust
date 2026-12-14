/* A call through a pointer to a GNU nested function, made by
   `__builtin_call_with_static_chain`, reaches the nested function with its
   own chain: the trampoline's chain replaces the explicit one, as GCC's
   trampolines overwrite `%r10`.  */
#include <stdio.h>

int
main (void)
{
  int a = 5;
  int f (int x) { return x + a; }
  int (*volatile p) (int) = f;
  int other = 0;
  printf ("%d %d\n", __builtin_call_with_static_chain (p (2), (void *) 0),
          __builtin_call_with_static_chain (p (3), &other));
  return 0;
}
