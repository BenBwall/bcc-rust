/* A bare `weakref` takes its target from an `alias` on a redeclaration,
   before or after it, as GCC's attr-weakref-1 declares them.  The target
   need not be defined anywhere: a weak reference to a symbol no unit
   defines is a null pointer.  */
#include <stdio.h>

typedef int ftype (void);

extern ftype absent;
static ftype Wabsent __attribute__ ((weakref));
extern ftype Wabsent __attribute__ ((alias ("absent")));

int
present (void)
{
  return 7;
}

static ftype Wpresent __attribute__ ((weakref));
extern ftype Wpresent __attribute__ ((alias ("present")));

extern int absent_object;
static int Wobject __attribute__ ((alias ("absent_object")));
static int Wobject __attribute__ ((weakref));

static ftype *volatile pointers[] = { &Wabsent, &Wpresent };

int
main (void)
{
  printf ("%d %d %d %d\n", pointers[0] == 0, pointers[1] == &present,
          Wpresent (), &Wobject == 0);
  return 0;
}
