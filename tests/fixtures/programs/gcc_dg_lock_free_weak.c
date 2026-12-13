/* A weak reference to libatomic's routine, which nothing links: it stays
   null, as with GCC and Clang.  */
#include <stdio.h>

extern _Bool optional (unsigned long, const volatile void *)
  __asm__ ("__atomic_is_lock_free") __attribute__ ((weak));

int
main (void)
{
  printf ("%d\n", optional != 0);
  return 0;
}
