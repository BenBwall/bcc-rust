/* Each SSE square root raises FE_INVALID for a negative lane that the
 * program never reads, as GCC's and Clang's builds do: the packed forms use
 * lane 0 of {4, ..., -1}, and the scalar forms an upper lane, which they
 * copy, beside a discarded root of -1. The inputs are volatile so that no
 * compiler sees them. With SIGNALING (built with GCC's -fsignaling-nans),
 * a discarded conversion and a generic square root raise it too. Each line
 * is the name, the lane read and whether FE_INVALID is set. */
#pragma STDC FENV_ACCESS ON
#include <emmintrin.h>
#include <fenv.h>
#include <stdio.h>

volatile float bad_f = -1;
volatile double bad_d = -1;
volatile float sink_f;
volatile double sink_d;

static void report(const char *name, double lane) {
  printf("%s %g %d\n", name, lane, fetestexcept(FE_INVALID) != 0);
}

int main(void) {
  __m128 ps = _mm_set_ps(bad_f, 4, 4, 4);
  feclearexcept(FE_ALL_EXCEPT);
  sink_f = _mm_cvtss_f32(_mm_sqrt_ps(ps));
  report("sqrt_ps", sink_f);

  __m128d pd = _mm_set_pd(bad_d, 4);
  feclearexcept(FE_ALL_EXCEPT);
  sink_d = _mm_cvtsd_f64(_mm_sqrt_pd(pd));
  report("sqrt_pd", sink_d);

  __m128 ss = _mm_set_ps(2, 4, 4, bad_f);
  feclearexcept(FE_ALL_EXCEPT);
  union {
    __m128 v;
    float lane[4];
  } root_ss = {_mm_sqrt_ss(ss)};
  sink_f = root_ss.lane[3];
  report("sqrt_ss", sink_f);

  __m128d sd_input = _mm_set_pd(4, bad_d);
  __m128d sd_merge = _mm_set_pd(2, 0);
  feclearexcept(FE_ALL_EXCEPT);
  union {
    __m128d v;
    double lane[2];
  } root_sd = {_mm_sqrt_sd(sd_merge, sd_input)};
  sink_d = root_sd.lane[1];
  report("sqrt_sd", sink_d);

#ifdef SIGNALING
  __m128 big = _mm_set_ps(1, 1, 1, -bad_f * 0x1p40f);
  feclearexcept(FE_ALL_EXCEPT);
  (void)_mm_cvtps_epi32(big);
  report("cvtps2dq", 0);

  typedef double v2df __attribute__((vector_size(16)));
  v2df generic = {4, bad_d};
  feclearexcept(FE_ALL_EXCEPT);
  sink_d = __builtin_elementwise_sqrt(generic)[0];
  report("elementwise", sink_d);
#endif
  return 0;
}
