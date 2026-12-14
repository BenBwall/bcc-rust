/* `_Atomic` members of a packed structure, below the alignment of their
   size: an integer, `long double`, `float _Complex`, `double _Complex` and
   a structure, read, written and updated in place, and the integer through
   <stdatomic.h>. Compilers access them through libatomic's generic
   routines. */
#include <stdatomic.h>
#include <stdio.h>

struct S {
  int a, b, c;
};

struct __attribute__((packed)) P {
  char tag;
  _Atomic long count;
  char gap;
  _Atomic long double wide;
  char gap2;
  _Atomic(float _Complex) small;
  char gap3;
  _Atomic(double _Complex) pair;
  char gap4;
  _Atomic struct S record;
} p;

int main(void) {
  p.count = 5;
  p.count += 2;
  long old = p.count++;
  printf("count %ld %ld\n", old, (long)p.count);
  long seen = atomic_load(&p.count);
  atomic_store(&p.count, seen * 2);
  long before = atomic_exchange(&p.count, 40);
  long want = 40;
  int done = atomic_compare_exchange_strong(&p.count, &want, 41);
  int again = atomic_compare_exchange_strong(&p.count, &want, 42);
  printf("builtins %ld %ld %d %d %ld %ld\n", seen, before, done, again, want,
         (long)p.count);
  p.wide = 1.5L;
  p.wide *= 3;
  --p.wide;
  printf("wide %Lg\n", (long double)p.wide);
  p.small = __builtin_complex(1.0f, 2.0f);
  p.small *= __builtin_complex(0.0f, 1.0f);
  p.small += 1;
  float _Complex small = p.small;
  printf("small %g %g\n", (double)__real__ small, (double)__imag__ small);
  p.pair = __builtin_complex(3.0, -4.0);
  p.pair -= __builtin_complex(1.0, 1.0);
  p.pair++;
  double _Complex pair = p.pair;
  printf("pair %g %g\n", __real__ pair, __imag__ pair);
  struct S s = {1, 2, 3};
  p.record = s;
  s = p.record;
  printf("record %d %d %d\n", s.a, s.b, s.c);
  return 0;
}
