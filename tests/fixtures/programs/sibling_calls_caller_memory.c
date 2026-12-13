/* Calls in tail position whose callee reaches the caller's own frame
   memory, which a sibling call would hand over: a structure received by
   value, whose copy is in the caller's incoming argument area (its address
   passed on, or stored where the callee reads it), and variable arguments,
   which a va_list started in a local, a global or a copy points into. Each
   must stay an ordinary call. */
#include <stdarg.h>
int printf (const char *, ...);

struct big { long a[4]; };
const struct big *volatile seen;

__attribute__ ((noinline)) long
clobber (long x)
{
  volatile long buffer[64];
  for (int i = 0; i < 64; i++)
    buffer[i] = -1;
  return x + buffer[3] + 1;
}

__attribute__ ((noinline)) long
passed (long a, long b, long c, long d, long e, long f, long x, long y,
        long z, const struct big *p)
{
  return p->a[0] * 1000 + p->a[1] * 100 + p->a[2] * 10 + p->a[3]
         + (x + y + z + a + b + c + d + e + f) * 0;
}

__attribute__ ((noinline)) long
pass_address (struct big s)
{
  return passed (1, 2, 3, 4, 5, 6, 9, 9, 9, &s);
}

__attribute__ ((noinline)) long
stored (long a, long b, long c, long d, long e, long f, long x, long y,
        long z, long w)
{
  return clobber (0) + seen->a[0] * 1000 + seen->a[1] * 100
         + seen->a[2] * 10 + seen->a[3] + (a + b + c + d + e + f + x + y + z
                                           + w) * 0;
}

__attribute__ ((noinline)) long
store_address (struct big s)
{
  seen = &s;
  return stored (1, 2, 3, 4, 5, 6, 9, 9, 9, 9);
}

va_list global;

__attribute__ ((noinline)) int
sum_list (int n, va_list ap)
{
  int s = 0;
  for (int i = 0; i < n; i++)
    {
      s = (int) clobber (s);
      s += va_arg (ap, int) * (i + 1);
    }
  return s;
}

__attribute__ ((noinline)) int
sum_global (int n)
{
  int s = 0;
  for (int i = 0; i < n; i++)
    {
      s = (int) clobber (s);
      s += va_arg (global, int) * (i + 1);
    }
  va_end (global);
  return s;
}

__attribute__ ((noinline)) int
forward_local (int n, ...)
{
  va_list ap;
  va_start (ap, n);
  return sum_list (n, ap);
}

__attribute__ ((noinline)) int
forward_global (int n, ...)
{
  va_start (global, n);
  return sum_global (n);
}

__attribute__ ((noinline)) int
forward_copy (int n, ...)
{
  va_list ap;
  va_start (ap, n);
  va_copy (global, ap);
  va_end (ap);
  return sum_global (n);
}

int
main (void)
{
  struct big s = { { 1, 2, 3, 4 } };
  printf ("%ld %ld\n", pass_address (s), store_address (s));
  printf ("%d %d %d\n", forward_local (9, 1, 2, 3, 4, 5, 6, 7, 8, 9),
          forward_global (9, 1, 2, 3, 4, 5, 6, 7, 8, 9),
          forward_copy (9, 1, 2, 3, 4, 5, 6, 7, 8, 9));
  return 0;
}
