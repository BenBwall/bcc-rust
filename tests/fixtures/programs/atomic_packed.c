/* `_Atomic` members of a packed structure, below the alignment of their
   size: an integer, `long double`, `float _Complex`, `double _Complex` and
   a structure, read, written and updated in place, and the integer through
   <stdatomic.h>, and the read-modify-write and legacy compare-and-swap
   builtins on an `_Atomic` member, a plain one and a pointer. Compilers
   access them through libatomic's generic routines, and Clang updates them
   by a loop of its generic compare-exchange. */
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
  char gap5;
  int plain;
  char gap6;
  _Atomic short narrow;
  char gap7;
  int *_Atomic cursor;
  char gap8;
  unsigned long long mask;
} p;

static int values[8];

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
  long r1 = atomic_fetch_add(&p.count, 9);
  long r2 = atomic_fetch_sub_explicit(&p.count, 4, memory_order_relaxed);
  long r3 = atomic_fetch_and(&p.count, 0x3c);
  long r4 = atomic_fetch_or(&p.count, 0x101);
  long r5 = atomic_fetch_xor_explicit(&p.count, 0x11, memory_order_acq_rel);
  printf("fetch %ld %ld %ld %ld %ld %ld\n", r1, r2, r3, r4, r5, (long)p.count);
  p.narrow = -3;
  short n1 = atomic_fetch_add(&p.narrow, 1000);
  short n2 = atomic_fetch_sub(&p.narrow, -30000);
  printf("narrow %d %d %d\n", n1, n2, (int)p.narrow);
  p.plain = 100;
  int i1 = __atomic_fetch_add(&p.plain, 5, __ATOMIC_SEQ_CST);
  int i2 = __atomic_sub_fetch(&p.plain, 7, __ATOMIC_ACQUIRE);
  int i3 = __atomic_fetch_nand(&p.plain, 0xf0, __ATOMIC_RELAXED);
  int i4 = __atomic_nand_fetch(&p.plain, 0x55, __ATOMIC_RELEASE);
  int i5 = __atomic_and_fetch(&p.plain, 0x7ff, __ATOMIC_SEQ_CST);
  int i6 = __atomic_or_fetch(&p.plain, 0x1000, __ATOMIC_SEQ_CST);
  int i7 = __atomic_xor_fetch(&p.plain, 0x3, __ATOMIC_SEQ_CST);
  int i8 = __atomic_add_fetch(&p.plain, -1, __ATOMIC_SEQ_CST);
  printf("plain %d %d %d %d %d %d %d %d %d\n", i1, i2, i3, i4, i5, i6, i7, i8,
         p.plain);
  p.mask = 0xff00ff00ff00ff00ull;
  unsigned long long m1 = __atomic_fetch_xor(&p.mask, ~0ull, __ATOMIC_SEQ_CST);
  unsigned long long m2 = __sync_fetch_and_add(&p.mask, 1);
  unsigned long long m3 = __sync_and_and_fetch(&p.mask, 0xfffffull);
  printf("mask %llx %llx %llx %llx\n", m1, m2, m3, p.mask);
  /* The legacy compare-and-swap builtins take the expected value itself. */
  int s1 = __sync_bool_compare_and_swap(&p.mask, 0xf0100ull, 5);
  int s2 = __sync_bool_compare_and_swap(&p.mask, 0xf0100ull, 6);
  unsigned long long s3 =
      __sync_val_compare_and_swap(&p.mask, 5, 0x123456789ull);
  unsigned long long s4 = __sync_val_compare_and_swap(&p.mask, 5, 7);
  int s5 = __sync_val_compare_and_swap(&p.plain, p.plain, -2);
  printf("sync %d %d %llx %llx %d %llx %d\n", s1, s2, s3, s4, s5, p.mask,
         p.plain);
  p.cursor = values;
  int *c1 = atomic_fetch_add(&p.cursor, 3);
  int *c2 = atomic_fetch_sub_explicit(&p.cursor, 1, memory_order_release);
  printf("cursor %d %d %d\n", (int)(c1 - values), (int)(c2 - values),
         (int)(p.cursor - values));
  return 0;
}
