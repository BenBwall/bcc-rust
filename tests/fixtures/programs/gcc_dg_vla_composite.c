/* The composite of a pointer to a variable length array and a pointer to
   an array of unknown size points to the variable length array (C99
   §6.2.7p3), so the conditional's operand has a size, as GCC and Clang
   give it in C99, C11 and C17. */
#include <stdio.h>

int main (void) {
  int n = 3, a[3] = { 4, 5, 6 };
  int (*p)[n] = &a, (*q)[] = &a;
  printf ("%zu %d\n", sizeof *(1 ? p : q), (*(0 ? p : q))[2]);
  return 0;
}
