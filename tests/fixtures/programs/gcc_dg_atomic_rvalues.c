/* Under GCC's rules a cast to an atomic type and a call of a function
   returning one give a plain value (C17 §6.5.4p5, §6.7.6.3p5), so typeof
   of either redeclares a plain object. A sole `typeof` parameter that
   names `void` is an empty parameter list. */
#include <stdio.h>

struct pair { int a, b; };

_Atomic int counter = 5;
int plain;
extern __typeof__ ((_Atomic int) counter) plain;

_Atomic long next (void) { return counter + 1; }
extern __typeof__ (next ()) wide;
long wide;

_Atomic struct pair make (int a);
extern __typeof__ (make (1)) made;
struct pair made = { 4, 8 };

void *any;

int none (__typeof__ (*any)) { return 3; }

int main (void) {
  plain = (_Atomic int) counter + 1;
  wide = next () * 2;
  printf ("%d %ld %d %d %d %zu\n", plain, wide, made.a, made.b, none (),
          sizeof ((_Atomic short) 1));
  return 0;
}
