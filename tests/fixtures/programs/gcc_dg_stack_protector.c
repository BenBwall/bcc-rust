/* A stack protector's guard: the program runs as usual with every check
   passing, through calls, a dynamic allocation, variadic arguments and
   values returned in registers; then a write past the end of a buffer
   reaches the guard, and the function's return calls __stack_chk_fail,
   which this program defines to report it.  */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void
__stack_chk_fail (void)
{
  puts ("smashed");
  exit (0);
}

struct pair { long a, b; };

static struct pair __attribute__ ((noinline))
pair (long a)
{
  char name[16];
  snprintf (name, sizeof name, "%ld", a);
  struct pair p = { strlen (name), a };
  return p;
}

static double __attribute__ ((noinline))
sum (int n, ...)
{
  char tag[12] = "sum";
  double total = 0;
  va_list ap;
  va_start (ap, n);
  for (int i = 0; i < n; i++)
    total += va_arg (ap, double);
  va_end (ap);
  return total + (double) strlen (tag);
}

static int __attribute__ ((noinline))
dynamic (int n)
{
  char *buffer = __builtin_alloca (n);
  memset (buffer, 'x', n);
  return buffer[n - 1] == 'x';
}

static void __attribute__ ((noinline))
smash (volatile int count)
{
  char buffer[24];
  for (int i = 0; i < count; i++)
    buffer[i] = 42;
  __asm__ volatile ("" : : "r" (buffer) : "memory");
}

int
main (void)
{
  struct pair p = pair (12345);
  printf ("%ld %ld %g %d\n", p.a, p.b, sum (2, 1.5, 2.0), dynamic (100));
  smash (16);
  smash (100);
  puts ("not smashed");
  return 1;
}
