/* One write past a local character array, through a volatile index: under
   a stack protector level that guards the function, the write reaches the
   guard, not the scalars declared around the array, and the return calls
   __stack_chk_fail, which glibc ends with SIGABRT.  Under a level that does
   not guard it, the write lands wherever the frame has it, and the program
   goes on, as GCC's code does.  */
#include <stdio.h>

void use (void *);

void
use (void *p)
{
  __asm__ volatile ("" : : "r" (p) : "memory");
}

static long __attribute__ ((noinline))
smash (volatile int index)
{
  long below = 1;
  char buffer[8];
  long above = 2;
  use (&below);
  use (&above);
  buffer[index] = 42;
  use (buffer);
  return below + above;
}

int
main (void)
{
  printf ("%ld\n", smash (8));
  return 0;
}
