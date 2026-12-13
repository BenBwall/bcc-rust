/* `__atomic_is_lock_free` with a size not known to be lock free asks
   libatomic, whose answer on x86-64 is whether the object lies within one
   aligned 8-byte word.  */
#include <stddef.h>
#include <stdio.h>

int
main (void)
{
  static _Alignas (8) char buffer[16];
  volatile size_t three = 3, four = 4, nine = 9;
  printf ("%d %d %d %d %d\n", __atomic_is_lock_free (three, 0),
          __atomic_is_lock_free (four, buffer),
          __atomic_is_lock_free (four, buffer + 6),
          __atomic_is_lock_free (3, buffer + 5),
          __atomic_is_lock_free (nine, buffer));
  return 0;
}
