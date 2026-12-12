/* GCC warns of a constant read/write or locality argument of
   __builtin_prefetch out of range and prefetches with zero instead. */
#include <stdio.h>

enum { bogus = 4 };

int main (void) {
  int a[4] = { 1, 2, 3, 4 };
  __builtin_prefetch (a, 0, 3);
  __builtin_prefetch (a, -1, 0);
  __builtin_prefetch (a, 2, 1);
  __builtin_prefetch (a, 1, bogus);
  printf ("%d\n", a[0] + a[3]);
  return 0;
}
