/* Comparisons with an infinity, which nothing lies beyond: `x > +Inf` and
   `x < -Inf` are false for every x, a NaN included; `x <= +Inf` and
   `x >= -Inf` hold for every number and not for a NaN; their negations the
   other way round.  `never` is never called.  */
#include <stdio.h>

extern void never (void);

static int
classify (double x, float y)
{
  int bits = 0;
  if (x > __builtin_inf ())
    never ();
  if (-__builtin_inff () > y)
    never ();
  bits |= (x <= __builtin_inf ()) << 0;
  bits |= (y >= -__builtin_inff ()) << 1;
  bits |= !(x <= __builtin_inf ()) << 2;
  bits |= !(__builtin_inff () >= y) << 3;
  bits |= (x == __builtin_inf ()) << 4;
  bits |= (x < __builtin_inf ()) << 5;
  return bits;
}

void
never (void)
{
  puts ("never");
}

int
main (void)
{
  volatile double values[] = { 0.0, -2.5, __builtin_inf (), -__builtin_inf (),
                               __builtin_nan (""), 1e308 };
  for (int i = 0; i < 6; i++)
    {
      double x = values[i];
      printf (i ? " %d" : "%d", classify (x, (float) x));
    }
  puts ("");
  return 0;
}
