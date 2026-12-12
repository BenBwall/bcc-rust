/* GCC zero-initializes an atomic structure or union given C23's empty
   initializer; Clang refuses it. */
#include <stdio.h>

struct S { int x; long y; };
union U { int x; double d; };

_Atomic struct S file_record = {};
_Atomic union U file_union = {};

static void dirty (void) {
  volatile char fill[256];
  for (int i = 0; i < 256; ++i)
    fill[i] = (char) (i | 1);
}

static long local (void) {
  _Atomic struct S record = {};
  _Atomic union U u = {};
  struct S r = record;
  union U v = u;
  return r.x + r.y + v.x;
}

int main (void) {
  dirty ();
  long l = local ();
  struct S r = file_record;
  union U u = file_union;
  printf ("%ld %d %ld %d\n", l, r.x, r.y, u.x);
  return 0;
}
