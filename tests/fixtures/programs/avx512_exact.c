/* The AVX-512 operations bcc's headers compute in C rather than with the
   instruction (VGETEXP, VGETMANT, VRNDSCALE, VFIXUPIMM, VFPCLASS, the
   embedded-rounding and 64-bit conversions, the floating reductions,
   VFMADDSUB): each run on edge operands under MXCSR's four rounding modes,
   with all, no and some lanes selected, and its results and the six MXCSR
   flags (the denormal flag too) folded into one hash per intrinsic. The
   expected output is the pinned Clang's build on an AVX-512 host
   (`avx512_exact.expected`); scripts/avx512_exact_check.py compares the
   same operations line by line on many more inputs. */
#include <immintrin.h>
#include <stdio.h>
#include <string.h>

static const unsigned long long f64[] = {
  0x0, 0x8000000000000000, 0x1, 0x800FFFFFFFFFFFFF, 0x0010000000000000, 0x3FF0000000000000,
  0xBFF0000000000000, 0x3FE0000000000000, 0xC004000000000000, 0x4330000000000001, 0x41E0000000000000,
  0xC1E0000000100000, 0x43E0000000000000, 0x7FEFFFFFFFFFFFFF, 0x7FF0000000000000, 0xFFF0000000000000,
  0x7FF8000000001234, 0x7FF0000000000001, 0xFFF4000000000ABC, 0x400921FB54442D18, 0x3FB999999999999A,
};
static const unsigned f32[] = {
  0x0, 0x80000000, 0x1, 0x807FFFFF, 0x00800000, 0x3F800000, 0xBF800000, 0x3F000000, 0xC0200000,
  0x4B000001, 0x4F000000, 0xCF000001, 0x5F000000, 0x7F7FFFFF, 0x7F800000, 0xFF800000, 0x7FC01234,
  0x7F800001, 0xFFA00ABC, 0x40490FDB, 0x3DCCCCCD,
};
#define COUNT 21

static unsigned long long hash;
static void fold(const void *p, unsigned n, unsigned flags) {
  const unsigned char *b = p;
  for (unsigned i = 0; i < n; i++)
    hash = (hash ^ b[i]) * 0x100000001B3ull;
  hash = (hash ^ flags) * 0x100000001B3ull;
}

static __m512d A, B, C;
static __m512 AS, BS, CS;
static __m512i T;
static __mmask16 M;

/* Lane i of each operand takes edge value (i * step + shift) % COUNT. */
static void load(int step, int shift) {
  unsigned long long d[3][8];
  unsigned s[3][16];
  for (int k = 0; k < 3; k++) {
    for (int i = 0; i < 8; i++)
      d[k][i] = f64[(i * step + shift + 7 * k) % COUNT];
    for (int i = 0; i < 16; i++)
      s[k][i] = f32[(i * step + shift + 7 * k) % COUNT];
  }
  memcpy(&A, d[0], 64), memcpy(&B, d[1], 64), memcpy(&C, d[2], 64);
  memcpy(&AS, s[0], 64), memcpy(&BS, s[1], 64), memcpy(&CS, s[2], 64);
  unsigned long long t[8];
  for (int i = 0; i < 8; i++)
    t[i] = 0x0123456789ABCDEFull * (unsigned long long)(step + i) ^ (unsigned long long)shift << 40;
  memcpy(&T, t, 64);
}

#define CASE(name, expr)                                                     \
  static __attribute__((noinline)) void name(void) {                         \
    hash = 0xCBF29CE484222325ull;                                            \
    for (int step = 1; step < 6; step++)                                     \
      for (int shift = 0; shift < COUNT; shift += 2)                         \
        for (int mode = 0; mode < 4; mode++)                                 \
          for (int k = 0; k < 3; k++) {                                      \
            load(step, shift);                                               \
            M = k == 0 ? 0xFFFF : k == 1 ? 0 : (__mmask16)(0x9C35 * (step + shift)); \
            _mm_setcsr(0x1F80 | mode << 13);                                 \
            __auto_type r = expr;                                            \
            unsigned flags = _mm_getcsr() & 0x3F;                            \
            _mm_setcsr(0x1F80);                                              \
            fold(&r, sizeof r, flags);                                       \
          }                                                                  \
    printf("%s %016llx\n", #name, hash);                                     \
  }

CASE(getexp_pd, _mm512_mask_getexp_pd(B, (__mmask8)M, A))
CASE(getexp_ps, _mm512_maskz_getexp_ps(M, AS))
CASE(getmant_pd_p75_src, _mm512_getmant_pd(A, _MM_MANT_NORM_p75_1p5, _MM_MANT_SIGN_src))
CASE(getmant_pd_p5_2_nan, _mm512_mask_getmant_pd(B, (__mmask8)M, A, _MM_MANT_NORM_p5_2, _MM_MANT_SIGN_nan))
CASE(getmant_ps_1_2_zero, _mm512_maskz_getmant_ps(M, AS, _MM_MANT_NORM_1_2, _MM_MANT_SIGN_zero))
CASE(getmant_ps_p5_1_nan, _mm512_getmant_ps(AS, _MM_MANT_NORM_p5_1, _MM_MANT_SIGN_nan))
CASE(roundscale_pd_0, _mm512_roundscale_pd(A, 0x00))
CASE(roundscale_pd_3c, _mm512_mask_roundscale_pd(B, (__mmask8)M, A, 0x3C))
CASE(roundscale_pd_f5, _mm512_roundscale_pd(A, 0xF5))
CASE(roundscale_ps_4b, _mm512_maskz_roundscale_ps(M, AS, 0x4B))
CASE(roundscale_ps_12, _mm512_roundscale_ps(AS, 0x12))
CASE(fixupimm_pd_ff, _mm512_fixupimm_pd(A, B, T, 0xFF))
CASE(fixupimm_pd_5a, _mm512_mask_fixupimm_pd(A, (__mmask8)M, B, T, 0x5A))
CASE(fixupimm_ps_a5, _mm512_maskz_fixupimm_ps(M, AS, BS, T, 0xA5))
CASE(fpclass_pd, _mm512_fpclass_pd_mask(A, 0x99))
CASE(fpclass_ps, _mm512_mask_fpclass_ps_mask(M, AS, 0x66))
CASE(cvt_roundpd_epi32_cur, _mm512_cvt_roundpd_epi32(A, _MM_FROUND_CUR_DIRECTION))
CASE(cvt_roundpd_epi32_down, _mm512_maskz_cvt_roundpd_epi32((__mmask8)M, A, _MM_FROUND_TO_NEG_INF | _MM_FROUND_NO_EXC))
CASE(cvt_roundps_epi32_near, _mm512_cvt_roundps_epi32(AS, _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC))
CASE(cvt_roundps_epi32_zero, _mm512_mask_cvt_roundps_epi32(T, M, AS, _MM_FROUND_TO_ZERO | _MM_FROUND_NO_EXC))
CASE(cvtpd_epi64, _mm512_mask_cvtpd_epi64(T, (__mmask8)M, A))
CASE(cvttps_epi64, _mm512_cvttps_epi64(_mm512_castps512_ps256(AS)))
CASE(cvtepi64_pd, _mm512_maskz_cvtepi64_pd((__mmask8)M, T))
CASE(cvtepi64_ps, _mm512_cvtepi64_ps(T))
CASE(reduce_add_pd, _mm512_mask_reduce_add_pd((__mmask8)M, A))
CASE(reduce_add_ps, _mm512_reduce_add_ps(AS))
CASE(reduce_mul_ps, _mm512_mask_reduce_mul_ps(M, AS))
CASE(reduce_max_pd, _mm512_reduce_max_pd(A))
CASE(reduce_min_ps, _mm512_mask_reduce_min_ps(M, AS))
CASE(fmaddsub_pd, _mm512_fmaddsub_pd(A, B, C))
CASE(fmsubadd_ps, _mm512_mask_fmsubadd_ps(AS, M, BS, CS))

int main(void) {
  getexp_pd(), getexp_ps(), getmant_pd_p75_src(), getmant_pd_p5_2_nan(), getmant_ps_1_2_zero();
  getmant_ps_p5_1_nan(), roundscale_pd_0(), roundscale_pd_3c(), roundscale_pd_f5();
  roundscale_ps_4b(), roundscale_ps_12(), fixupimm_pd_ff(), fixupimm_pd_5a(), fixupimm_ps_a5();
  fpclass_pd(), fpclass_ps(), cvt_roundpd_epi32_cur(), cvt_roundpd_epi32_down();
  cvt_roundps_epi32_near(), cvt_roundps_epi32_zero(), cvtpd_epi64(), cvttps_epi64();
  cvtepi64_pd(), cvtepi64_ps(), reduce_add_pd(), reduce_add_ps(), reduce_mul_ps();
  reduce_max_pd(), reduce_min_ps(), fmaddsub_pd(), fmsubadd_ps();
  return 0;
}
