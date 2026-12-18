/* F16C's conversions read MXCSR and raise its flags, so under FENV_ACCESS
   an optimizer may neither drop one whose result goes unused (its flags
   are still observable) nor merge two of the same operand across a change
   of the rounding mode. A processor without F16C prints "skip". */
#include <fenv.h>
#include <immintrin.h>
#include <stdio.h>

#pragma STDC FENV_ACCESS ON

static volatile float inexact = 1.0001f;
static volatile unsigned short signaling = 0x7c01;

__attribute__((target("f16c"))) static void discarded(void) {
  feclearexcept(FE_ALL_EXCEPT);
  (void)_cvtss_sh(inexact, 0);
  printf("narrow: %02x\n", fetestexcept(FE_ALL_EXCEPT));
  float x = inexact;
  feclearexcept(FE_ALL_EXCEPT);
  (void)_mm_cvtps_ph(_mm_set_ps(x, x, x, x), 0);
  printf("narrow 128: %02x\n", fetestexcept(FE_ALL_EXCEPT));
  feclearexcept(FE_ALL_EXCEPT);
  (void)_mm256_cvtps_ph(_mm256_set1_ps(x), 0);
  printf("narrow 256: %02x\n", fetestexcept(FE_ALL_EXCEPT));
  feclearexcept(FE_ALL_EXCEPT);
  (void)_cvtsh_ss(signaling);
  printf("widen: %02x\n", fetestexcept(FE_ALL_EXCEPT));
}

__attribute__((target("f16c"))) static void ordered(void) {
  float a = inexact;
  /* Immediate 4 rounds in MXCSR's mode, which fesetround sets. */
  fesetround(FE_DOWNWARD);
  unsigned int down = _cvtss_sh(a, _MM_FROUND_CUR_DIRECTION);
  fesetround(FE_UPWARD);
  unsigned int up = _cvtss_sh(a, _MM_FROUND_CUR_DIRECTION);
  fesetround(FE_TONEAREST);
  printf("fesetround: %04x %04x\n", down, up);
  unsigned int csr = _mm_getcsr();
  _mm_setcsr((csr & ~0x6000u) | 0x2000u);
  down = _cvtss_sh(a, _MM_FROUND_CUR_DIRECTION);
  _mm_setcsr((csr & ~0x6000u) | 0x4000u);
  up = _cvtss_sh(a, _MM_FROUND_CUR_DIRECTION);
  _mm_setcsr(csr);
  printf("setcsr: %04x %04x\n", down, up);
}

int main(void) {
  __builtin_cpu_init();
  if (!__builtin_cpu_supports("f16c")) {
    puts("f16c: skip");
    return 0;
  }
  discarded();
  ordered();
  return 0;
}
