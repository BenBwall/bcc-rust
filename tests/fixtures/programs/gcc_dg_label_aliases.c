/* An alias names its target by the target's symbol, which an assembler
   label replaces (`int x __asm__ ("y")` is the symbol `y`), and an alias
   with a label of its own is emitted under that label, as GCC and Clang
   resolve them.  */
#include <stdio.h>

int same __asm__ ("same") = 0;
extern __typeof (same) same_alias __attribute__ ((weak, alias ("same")));

int renamed __asm__ ("renamed_symbol") = 5;
extern int by_symbol __attribute__ ((alias ("renamed_symbol")));
extern int relabelled __asm__ ("relabelled_symbol")
  __attribute__ ((alias ("renamed_symbol")));

int
target (int x)
{
  return x * 3;
}
int call_alias (int) __asm__ ("call_symbol") __attribute__ ((alias ("target")));

int
main (void)
{
  if (&same != &same_alias || same || same_alias)
    return 1;
  printf ("%d %d %d %d\n", by_symbol, relabelled, &by_symbol == &renamed,
          call_alias (4));
  return 0;
}
