/* A known difference: bcc evaluates the bounds of one declarator's
   dimensions outermost first, after the member bounds of the record they
   are arrays of; GCC 13 evaluates the innermost first and prints "132"
   twice. C leaves the order of these evaluations unspecified (C99
   §6.7.5.2p5). */
#include <stdio.h>
static int log;
static int m(int n) {
  log = log * 10 + n;
  return 2;
}
static void parameter(int n, struct { char a[m(1)]; } (*p)[m(2)][m(3)]) {
  (void)n;
  (void)p;
  printf("%d\n", log);
  log = 0;
}
int main(void) {
  (void)sizeof(struct { char a[m(1)]; }[m(2)][m(3)]);
  printf("%d\n", log);
  log = 0;
  parameter(0, 0);
  return 0;
}
