/* `++` and `--` on a complex operand step its real part and keep its
   imaginary part, the sign of a zero included (C2y; a GNU extension
   before it), and an imaginary integer constant may carry its `i` or `j`
   anywhere among its suffix letters.  */
#include <stdio.h>

static int
sign (double x)
{
  return __builtin_signbit (x) != 0;
}

int
main (void)
{
  _Complex float a = __builtin_complex (0.0f, -0.0f);
  _Complex float old = a++;
  printf ("%g %d %g %d\n", __real__ old, sign (__imag__ old), __real__ a,
          sign (__imag__ a));
  _Complex double b = __builtin_complex (-0.0, 2.0);
  --b;
  _Complex double c = b--;
  printf ("%g %g %g %g\n", __real__ b, __imag__ b, __real__ c, __imag__ c);
  _Complex long double d = 1.5L;
  ++d;
  printf ("%Lg %Lg\n", __real__ d, __imag__ d);
  _Complex int e = 7;
  e++;
  e--;
  --e;
  printf ("%d %d\n", __real__ e, __imag__ e);
  _Complex long double i = 1ill, j = 4JLL, k = 2uil;
  _Complex long long l = 3liu;
  printf ("%Lg %Lg %Lg %lld %d\n", __real__ (i * i), __imag__ j, __imag__ k,
          __imag__ l, (int) sizeof l);
  return 0;
}
