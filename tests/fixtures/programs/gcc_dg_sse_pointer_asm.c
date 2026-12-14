/* An input operand is converted as an rvalue first, so an array or a
   function given to the `x` constraint is its address, which an SSE
   register holds as 64 bits, as GCC and Clang pass it; a pointer output
   comes back the same way.  */
#include <stdio.h>

static int
marker (void)
{
  return 1;
}

int
main (void)
{
  char a[16] = { 0 };
  void *from_array, *from_function, *round_trip;
  __asm__ ("movq %1, %0" : "=r" (from_array) : "x" (a));
  __asm__ ("movq %1, %0" : "=r" (from_function) : "x" (marker));
  __asm__ ("movq %1, %0" : "=x" (round_trip) : "r" (&a[3]));
  unsigned __int128 wide;
  __asm__ ("movdqa %1, %0" : "=x" (wide) : "x" (a));
  printf ("%d %d %d %d\n", from_array == (void *) a, from_function == (void *) marker,
          round_trip == (void *) &a[3], (unsigned long) wide == (unsigned long) (void *) a);
  return 0;
}
