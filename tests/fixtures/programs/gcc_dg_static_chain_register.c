/* An indirect call `__builtin_call_with_static_chain` makes passes the
   chain in `%r10`, where GCC and Clang pass it (gcc.dg's cwsc1).  */
#include <stdio.h>

void *__attribute__ ((noinline))
chain_of (void)
{
  void *chain;
  __asm__ ("movq %%r10, %0" : "=r" (chain));
  return chain;
}

void *(*volatile pointer) (void) = chain_of;

int
main (void)
{
  char c[2];
  void *first = __builtin_call_with_static_chain (pointer (), &c[0]);
  void *second = __builtin_call_with_static_chain (pointer (), &c[1]);
  printf ("%d %d\n", first == &c[0], second == &c[1]);
  return 0;
}
