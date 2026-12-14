/* GCC's SSE and SSE2 bitwise builtins, which Clang lacks: each works on
   the bits of its operands, a NaN's payload and a zero's sign included,
   and the `andn` forms complement their first operand.  */
#include <stdio.h>
#include <string.h>

typedef long long v2di __attribute__ ((vector_size (16)));
typedef float v4sf __attribute__ ((vector_size (16)));
typedef double v2df __attribute__ ((vector_size (16)));

static unsigned long long
bits (double d)
{
  unsigned long long u;
  memcpy (&u, &d, sizeof u);
  return u;
}

int
main (void)
{
  v2di a = { 0x0f0f0f0f0f0f0f0fLL, -1 };
  v2di b = { 0x00ff00ff00ff00ffLL, 0x1234 };
  v2di r[4] = { __builtin_ia32_pand128 (a, b), __builtin_ia32_pandn128 (a, b),
                __builtin_ia32_por128 (a, b), __builtin_ia32_pxor128 (a, b) };
  for (int i = 0; i < 4; i++)
    printf ("%016llx %016llx\n", (unsigned long long) r[i][0],
            (unsigned long long) r[i][1]);
  v4sf x = { -0.0f, 1.5f, __builtin_nanf ("0x123"), -2.0f };
  v4sf m = (v4sf) (__attribute__ ((vector_size (16))) int) { 0x7fffffff, -1, -1, 0 };
  v4sf y = __builtin_ia32_andps (x, m);
  v4sf z = __builtin_ia32_xorps (x, __builtin_ia32_orps (m, m));
  v4sf w = __builtin_ia32_andnps (m, x);
  for (int i = 0; i < 4; i++)
    {
      unsigned u[3];
      memcpy (&u[0], &y[i], 4);
      memcpy (&u[1], &z[i], 4);
      memcpy (&u[2], &w[i], 4);
      printf ("%08x %08x %08x\n", u[0], u[1], u[2]);
    }
  v2df p = { -3.0, 0.5 };
  v2df q = { -0.0, -0.0 };
  v2df s[4] = { __builtin_ia32_andpd (p, q), __builtin_ia32_andnpd (q, p),
                __builtin_ia32_orpd (p, q), __builtin_ia32_xorpd (p, q) };
  for (int i = 0; i < 4; i++)
    printf ("%016llx %016llx\n", bits (s[i][0]), bits (s[i][1]));
  return 0;
}
