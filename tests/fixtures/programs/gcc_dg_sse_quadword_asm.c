/* A 16-byte value takes a whole SSE register for the `x` constraint, as
   GCC moves it there with `movdqa`: `__int128`, `__float128`, a vector and,
   under GCC's rules, a structure of 16 bytes.  The template sees all 128
   bits.  */
#include <stdio.h>
#include <string.h>

typedef int v4si __attribute__ ((vector_size (16)));
struct pair
{
  long lo, hi;
};

struct packed
{
  char tag;
  __int128 value;
} __attribute__ ((packed));

int
main (void)
{
  __int128 a = ((__int128) 5 << 64) | 7;
  __asm__ ("paddq %0, %0" : "+x" (a));
  __int128 b;
  __asm__ ("movdqa %1, %0" : "=x" (b) : "x" (a));
  unsigned __int128 c = ~(unsigned __int128) 0;
  __asm__ ("psrlq $60, %0" : "+x" (c));
  v4si v = { 1, 2, 3, 4 };
  v4si w = { 10, 20, 30, 40 };
  __asm__ ("paddd %1, %0" : "+x" (v) : "x" (w));
  struct pair p = { 1, 2 };
  __asm__ ("pshufd $0x4e, %0, %0" : "+x" (p));
  __float128 q = 2;
  unsigned char bytes[16];
  __asm__ ("" : "+x" (q));
  memcpy (bytes, &q, sizeof bytes);
  struct packed s[3] = { { 1, 3 }, { 2, 4 }, { 3, 5 } };
  for (int i = 0; i < 3; i++)
    __asm__ ("paddq %0, %0" : "+x" (s[i].value));
  printf ("%lld %lld %lld %lld %llx %llx\n", (long long) (a >> 64), (long long) a,
          (long long) (b >> 64), (long long) b, (unsigned long long) (c >> 64),
          (unsigned long long) c);
  printf ("%d %d %d %d %ld %ld %d %d\n", v[0], v[1], v[2], v[3], p.lo, p.hi,
          bytes[15], bytes[14]);
  printf ("%d %d %d\n", (int) s[0].value, (int) s[1].value, (int) s[2].value);
  return 0;
}
