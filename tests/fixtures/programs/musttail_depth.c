/* Mutual recursion by musttail calls with stack arguments, as deep as
   DEPTH: each call takes its caller's frame, so the stack does not grow. */
int printf (const char *, ...);

long ping (long n, long a, long b, long c, long d, long e, long f, long g,
           long h);

long
pong (long n, long a, long b, long c, long d, long e, long f, long g, long h)
{
  if (n == 0)
    return a + b + c + d + e + f + g + h;
  [[clang::musttail]] return ping (n - 1, b, c, d, e, f, g, h, a + 1);
}

long
ping (long n, long a, long b, long c, long d, long e, long f, long g, long h)
{
  if (n == 0)
    return a - b + c - d + e - f + g - h;
  [[clang::musttail]] return pong (n - 1, h, a, b, c, d, e, f, g);
}

int
main (void)
{
  printf ("%ld\n", ping (DEPTH, 1, 2, 3, 4, 5, 6, 7, 8));
  return 0;
}
