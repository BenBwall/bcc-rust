/* An alias target is the symbol, whichever declarations name it: a
   definition under an assembler label is the target even when a
   declaration of the same symbol by its C name, or under the same label,
   comes before or after it, as GCC and Clang resolve them.  */
#include <stdio.h>

int f1 (void) __asm__ ("g1");
int f1 (void) { return 3; }
extern int g1 (void);
extern int a1 (void) __attribute__ ((alias ("g1")));

int f2 (void) __asm__ ("g2");
int f2 (void) { return 4; }
extern int h2 (void) __asm__ ("g2");
extern int a2 (void) __attribute__ ((alias ("g2")));

extern int g3 (void);
int f3 (void) __asm__ ("g3");
int f3 (void) { return 5; }
extern int a3 (void) __attribute__ ((weak, alias ("g3")));

extern int v4;
int w4 __asm__ ("v4") = 6;
extern int a4 __attribute__ ((alias ("v4")));

int
main (void)
{
  printf ("%d %d %d %d %d %d\n", a1 (), g1 (), a2 (), h2 (), a3 (), a4);
  return 0;
}
