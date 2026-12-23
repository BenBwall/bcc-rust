/* The AVX-512 operations bcc's headers compute in C rather than with the
   instruction (VGETEXP, VGETMANT, VRNDSCALE, VFIXUPIMM, VFPCLASS, the
   embedded-rounding and 64-bit conversions, the floating reductions,
   VFMADDSUB): each run on edge operands under MXCSR's four rounding modes,
   with denormals-are-zero and flush-to-zero off and on, with all, no and
   some lanes selected, and its results and the six MXCSR flags (the
   denormal flag too) folded into one hash per intrinsic. The expected
   output is the pinned Clang's build with REFERENCE on an AVX-512 host
   (`avx512_exact.expected`). With VALUES_ONLY, for the interpreter, which
   runs no MXCSR access, each runs to nearest with the defaults and folds
   its results alone (`avx512_exact.values.expected`).
   scripts/avx512_exact_check.py compares the same operations line by line
   on many more inputs. */
#include <immintrin.h>
#include <stdio.h>
#include <string.h>

#ifdef REFERENCE
/* VFMADDSUB and VFMSUBADD in the encodings Intel documents for the
   intrinsics (132 with A the destination for the mask forms) or Clang uses
   (213 with B the destination): each writes the product A * B, so its NaN
   is the first of A, B and C, and C's sign is never flipped, where Clang's
   build of fmsubadd negates C. */
#define FMA_REFERENCE(name, type, op213, op132)                                        \
  static __attribute__((target("avx512f"))) type ref_##name(type a, type b, type c) { \
    __asm__ volatile(op213 " %2, %1, %0" : "+v"(b) : "v"(a), "v"(c));                  \
    return b;                                                                         \
  }                                                                                   \
  static __attribute__((target("avx512f"))) type ref_mask_##name(type a, unsigned m, type b, type c) { \
    __asm__ volatile("kmovw %3, %%k1\n\t" op132 " %2, %1, %0%{%%k1%}"                  \
                     : "+v"(a) : "v"(c), "v"(b), "r"(m) : "k1");                      \
    return a;                                                                         \
  }                                                                                   \
  static __attribute__((target("avx512f"))) type ref_maskz_##name(unsigned m, type a, type b, type c) { \
    __asm__ volatile("kmovw %3, %%k1\n\t" op213 " %2, %1, %0%{%%k1%}%{z%}"             \
                     : "+v"(b) : "v"(a), "v"(c), "r"(m) : "k1");                      \
    return b;                                                                         \
  }
FMA_REFERENCE(fmaddsub_ps, __m512, "vfmaddsub213ps", "vfmaddsub132ps")
FMA_REFERENCE(fmaddsub_pd, __m512d, "vfmaddsub213pd", "vfmaddsub132pd")
FMA_REFERENCE(fmsubadd_ps, __m512, "vfmsubadd213ps", "vfmsubadd132ps")
FMA_REFERENCE(fmsubadd_pd, __m512d, "vfmsubadd213pd", "vfmsubadd132pd")
#define _mm512_fmaddsub_ps ref_fmaddsub_ps
#define _mm512_fmaddsub_pd ref_fmaddsub_pd
#define _mm512_fmsubadd_ps ref_fmsubadd_ps
#define _mm512_fmsubadd_pd ref_fmsubadd_pd
#define _mm512_mask_fmaddsub_ps(a, m, b, c) ref_mask_fmaddsub_ps(a, (unsigned)(m), b, c)
#define _mm512_mask_fmaddsub_pd(a, m, b, c) ref_mask_fmaddsub_pd(a, (unsigned)(m), b, c)
#define _mm512_mask_fmsubadd_ps(a, m, b, c) ref_mask_fmsubadd_ps(a, (unsigned)(m), b, c)
#define _mm512_mask_fmsubadd_pd(a, m, b, c) ref_mask_fmsubadd_pd(a, (unsigned)(m), b, c)
#define _mm512_maskz_fmaddsub_ps(m, a, b, c) ref_maskz_fmaddsub_ps((unsigned)(m), a, b, c)
#define _mm512_maskz_fmaddsub_pd(m, a, b, c) ref_maskz_fmaddsub_pd((unsigned)(m), a, b, c)
#define _mm512_maskz_fmsubadd_ps(m, a, b, c) ref_maskz_fmsubadd_ps((unsigned)(m), a, b, c)
#define _mm512_maskz_fmsubadd_pd(m, a, b, c) ref_maskz_fmsubadd_pd((unsigned)(m), a, b, c)
#endif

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

/* Every pairing of quiet and signaling NaNs among the three operands of
   VFMADDSUB, one per lane, each operand's NaN marked by its payload. */
static const unsigned nan_rows[16][3] = {
  {0x7f8000a2, 0x7fc000b1, 0x3f800000}, {0x7fc000a1, 0x7f8000b2, 0x3f800000},
  {0x7fc000a1, 0x3f800000, 0x7f8000c2}, {0x7f8000a2, 0x3f800000, 0x7fc000c1},
  {0x3f800000, 0x7fc000b1, 0x7f8000c2}, {0x3f800000, 0x7f8000b2, 0x7fc000c1},
  {0x7fc000a1, 0x7fc000b1, 0x3f800000}, {0x3f800000, 0x7fc000b1, 0xffc000c1},
  {0xffc000a1, 0x3f800000, 0x7fc000c1}, {0x7fc000a1, 0x7fc000b1, 0x7fc000c1},
  {0x7f8000a2, 0x7f8000b2, 0x7f8000c2}, {0x3f800000, 0x3f800000, 0xff8000c2},
  {0x7f800000, 0x00000000, 0x3f800000}, {0x3f800000, 0x3f800000, 0xffc000c1},
  {0x3f800000, 0x7f8000b2, 0xff8000c2}, {0x7f8000a2, 0x3f800000, 0x7f8000c2},
};
static __m512 NA, NB, NC;
static __attribute__((constructor)) void nan_operands(void) {
  unsigned a[16], b[16], c[16];
  for (int i = 0; i < 16; i++)
    a[i] = nan_rows[i][0], b[i] = nan_rows[i][1], c[i] = nan_rows[i][2];
  memcpy(&NA, a, 64), memcpy(&NB, b, 64), memcpy(&NC, c, 64);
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

#ifdef VALUES_ONLY
#define MODES 1
#define CONTROLS 1
#define SET_CSR(control, mode) ((void)(control), (void)(mode))
#define FLAGS() 0u
#else
#define MODES 4
#define CONTROLS 4
#define SET_CSR(control, mode) _mm_setcsr(0x1F80 | (control) | (mode) << 13)
#define FLAGS() (_mm_getcsr() & 0x3F)
#endif
/* Off, denormals-are-zero, flush-to-zero, both. */
static const unsigned controls[4] = {0, 0x40, 0x8000, 0x8040};

#define CASE(name, expr)                                                     \
  static __attribute__((noinline)) void name(void) {                         \
    hash = 0xCBF29CE484222325ull;                                            \
    for (int step = 1; step < 6; step++)                                     \
      for (int shift = 0; shift < COUNT; shift += 2)                         \
        for (int control = 0; control < CONTROLS; control++)                 \
          for (int mode = 0; mode < MODES; mode++)                           \
            for (int k = 0; k < 3; k++) {                                    \
              load(step, shift);                                             \
              M = k == 0 ? 0xFFFF : k == 1 ? 0 : (__mmask16)(0x9C35 * (step + shift)); \
              SET_CSR(controls[control], mode);                              \
              __auto_type r = expr;                                          \
              unsigned flags = FLAGS();                                      \
              SET_CSR(0, 0);                                                 \
              fold(&r, sizeof r, flags);                                     \
            }                                                                \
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
CASE(fmaddsub_nans, _mm512_fmaddsub_ps(NA, NB, NC))
CASE(fmsubadd_nans, _mm512_maskz_fmsubadd_ps(M, NA, NB, NC))

int main(void) {
  getexp_pd(), getexp_ps(), getmant_pd_p75_src(), getmant_pd_p5_2_nan(), getmant_ps_1_2_zero();
  getmant_ps_p5_1_nan(), roundscale_pd_0(), roundscale_pd_3c(), roundscale_pd_f5();
  roundscale_ps_4b(), roundscale_ps_12(), fixupimm_pd_ff(), fixupimm_pd_5a(), fixupimm_ps_a5();
  fpclass_pd(), fpclass_ps(), cvt_roundpd_epi32_cur(), cvt_roundpd_epi32_down();
  cvt_roundps_epi32_near(), cvt_roundps_epi32_zero(), cvtpd_epi64(), cvttps_epi64();
  cvtepi64_pd(), cvtepi64_ps(), reduce_add_pd(), reduce_add_ps(), reduce_mul_ps();
  reduce_max_pd(), reduce_min_ps(), fmaddsub_pd(), fmsubadd_ps(), fmaddsub_nans(), fmsubadd_nans();
  return 0;
}
