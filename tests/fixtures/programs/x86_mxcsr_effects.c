/* What the F16C, FMA and FXSR instructions do with the processor's state,
   which the intrinsics must leave to the instructions: F16C's narrowing
   honours MXCSR's DAZ and raises exactly the instruction's flags; an
   alternating FMA raises only its own lanes' flags; and FXRSTOR replaces
   registers the compiler must not keep a value in across it. A processor
   without F16C or FMA prints "skip" for that part. */
#include <fenv.h>
#include <immintrin.h>
#include <stdio.h>
#include <string.h>

__attribute__((target("f16c"))) static void narrow(void) {
  /* The smallest positive subnormal: a half's 0x0001 rounding up, and zero
     with DAZ. */
  volatile float tiny = 0x1p-149f;
  unsigned int csr = _mm_getcsr();
  for (unsigned int i = 0; i < 2; i++) {
    _mm_setcsr((csr & ~0x3fu) | (i << 6));
    unsigned int h = _cvtss_sh(tiny, 2);
    printf("daz %u: %04x\n", i, h);
  }
  _mm_setcsr(csr);
  /* An exact conversion raises nothing, an inexact one precision. */
  volatile float x = 1.0f;
  feclearexcept(FE_ALL_EXCEPT);
  unsigned int h = _cvtss_sh(x, _MM_FROUND_CUR_DIRECTION);
  printf("exact: %04x %02x\n", h, fetestexcept(FE_ALL_EXCEPT));
  x = 1.0001f;
  feclearexcept(FE_ALL_EXCEPT);
  h = _cvtss_sh(x, 0);
  printf("inexact: %04x %02x\n", h, fetestexcept(FE_ALL_EXCEPT));
  float back = _cvtsh_ss(0x3555);
  __m128 lanes = _mm_cvtph_ps(_mm_cvtps_ph(_mm_set_ps(65520.0f, -0.0f, 1e-8f, 3.14159f), 0));
  printf("widen: %a %a %a %a %a\n", (double)back, (double)lanes[0], (double)lanes[1],
         (double)lanes[2], (double)lanes[3]);
}

__attribute__((target("fma"))) static void alternate(void) {
  volatile float max = 3.40282346638528859811704183484516925440e38f;
  float m = max;
  __m128 a = {m, m, m, m}, b = {2, 2, 2, 2}, c = {m, -m, m, -m};
  feclearexcept(FE_ALL_EXCEPT);
  __m128 r = _mm_fmaddsub_ps(a, b, c);
  printf("fmaddsub: %a %02x\n", (double)r[0], fetestexcept(FE_ALL_EXCEPT));
}

__attribute__((noinline)) static float preserve(void *area, float x) {
  _fxrstor64(area);
  return x;
}

int main(void) {
  __builtin_cpu_init();
  if (__builtin_cpu_supports("f16c"))
    narrow();
  else
    puts("f16c: skip");
  if (__builtin_cpu_supports("fma"))
    alternate();
  else
    puts("fma: skip");
  _Alignas(16) unsigned char area[512];
  _fxsave64(area);
  memset(area + 160, 0, 16);
  volatile float in = 1.25f;
  printf("fxrstor: %g\n", (double)preserve(area, in));
  return 0;
}
