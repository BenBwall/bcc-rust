/* RDRAND and RDSEED through <immintrin.h>: each step either stores a
   number and returns 1, or stores zero and returns 0. A processor prints
   "ready" for a generator that gave valid, varying numbers within a few
   hundred tries; bcc's interpreter models one whose generator never has a
   number ready, which prints "never ready". A processor without the
   instruction prints "skip". The time-stamp counter grows between two
   reads, on a processor and in the interpreter, whose counter counts its
   reads. */
#include <x86intrin.h>
#include <stdio.h>

#define STEPS(name, step16, step32, step64)                                    \
  static const char *name(void) {                                             \
    unsigned long long previous = 0;                                          \
    int valid = 0, varied = 0;                                                \
    for (int i = 0; i < 300; i++) {                                           \
      unsigned short a = 0x5a5a;                                              \
      unsigned int b = 0x5a5a5a5au;                                           \
      unsigned long long c = 0x5a5a5a5a5a5a5a5aull;                           \
      int ok16 = step16(&a), ok32 = step32(&b), ok64 = step64(&c);            \
      if ((!ok16 && a) || (!ok32 && b) || (!ok64 && c) || ok16 > 1 ||          \
          ok32 > 1 || ok64 > 1)                                               \
        return "wrong";                                                       \
      if (ok64) {                                                             \
        varied |= valid && c != previous;                                     \
        previous = c;                                                         \
      }                                                                       \
      valid += ok16 && ok32 && ok64;                                          \
    }                                                                         \
    return !valid ? "never ready" : varied ? "ready" : "constant";            \
  }

__attribute__((target("rdrnd"))) STEPS(rdrand, _rdrand16_step, _rdrand32_step,
                                       _rdrand64_step)
__attribute__((target("rdseed"))) STEPS(rdseed, _rdseed16_step, _rdseed32_step,
                                        _rdseed64_step)

int main(void) {
#ifdef INTERPRETED
  int rdrnd = 1, seed = 1;
#else
  __builtin_cpu_init();
  int rdrnd = __builtin_cpu_supports("rdrnd"), seed = __builtin_cpu_supports("rdseed");
#endif
  printf("rdrand: %s\n", rdrnd ? rdrand() : "skip");
  printf("rdseed: %s\n", seed ? rdseed() : "skip");
  unsigned long long before = __rdtsc(), after = __rdtsc();
  printf("rdtsc: %s\n", after > before ? "grows" : "stuck");
  return 0;
}
