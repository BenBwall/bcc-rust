/* A fused multiply-add rounds in the program's mode where the floating
   environment is observable: 1 * 1 + 2^-30 rounds up to the next float
   after 1 under FE_UPWARD, from constant operands as from variable ones.
   A processor without FMA prints "skip". */
#include <fenv.h>
#include <immintrin.h>
#include <stdio.h>

#pragma STDC FENV_ACCESS ON

static volatile float tiny = 0x1p-30f;

__attribute__((target("fma"))) static __m128 constant(void) {
  return _mm_fmadd_ss((__m128){1, 2, 3, 4}, (__m128){1, 6, 7, 8}, (__m128){0x1p-30f, 10, 11, 12});
}

__attribute__((target("fma"))) static __m128 variable(void) {
  return _mm_fmadd_ss((__m128){1, 2, 3, 4}, (__m128){1, 6, 7, 8}, (__m128){tiny, 10, 11, 12});
}

int main(void) {
  __builtin_cpu_init();
  if (!__builtin_cpu_supports("fma")) {
    puts("skip");
    return 0;
  }
  if (fesetround(FE_UPWARD))
    return 1;
  printf("%a %a\n", (double)constant()[0], (double)variable()[0]);
  fesetround(FE_TONEAREST);
  return 0;
}
