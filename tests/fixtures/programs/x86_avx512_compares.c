/* The floating comparisons into masks and vectors with each of the 32
 * predicates of VCMPPS (Intel SDM Vol. 2A, "CMPPS", Table 3-1) on a quiet
 * NaN: the result and whether the predicate signals (FE_INVALID), for the
 * 128-, 256- and 512-bit forms; a masked comparison, whose masked-out lanes
 * raise nothing however they compare; and the macro forms' operands, each
 * evaluated once. x86_avx512_compares.expected holds the pinned Clang's
 * output at -O0. */
#include <fenv.h>
#include <immintrin.h>
#include <stdio.h>
#include <string.h>
#pragma STDC FENV_ACCESS ON

/* An operand counted as it is evaluated (a function would pass the vector
   in ZMM registers, which the native back end refuses). */
static int calls;
#define counted(v) (calls++, (v))
#define counted_i(v) (calls++, (v))

#define FLAG (fetestexcept(FE_INVALID) != 0)
#define ROW(P)                                                                  \
  do {                                                                          \
    volatile __mmask16 k;                                                       \
    volatile int m;                                                             \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    k = _mm512_cmp_ps_mask(q512, z512, P);                                      \
    printf("%2d 512ps %04x %d", P, (unsigned)k, FLAG);                          \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    k = _mm512_cmp_pd_mask(qd512, zd512, P);                                    \
    printf("  512pd %02x %d", (unsigned)k, FLAG);                               \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    m = _mm256_movemask_ps(_mm256_cmp_ps(q256, z256, P));                       \
    printf("  256ps %02x %d", (unsigned)m, FLAG);                               \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    m = _mm_movemask_ps(_mm_cmp_ps(q128, z128, P));                             \
    printf("  128ps %x %d", (unsigned)m, FLAG);                                 \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    k = _mm256_cmp_ps_mask(q256, z256, P);                                      \
    printf("  vl256ps %02x %d\n", (unsigned)k, FLAG);                           \
  } while (0)

int main(void) {
  unsigned quiet = 0x7fc00000u, signaling = 0x7f800001u;
  unsigned long long quiet_d = 0x7ff8000000000000ull;
  volatile float q, s;
  volatile double qd;
  memcpy((void *)&q, &quiet, 4);
  memcpy((void *)&s, &signaling, 4);
  memcpy((void *)&qd, &quiet_d, 8);
  __m512 q512 = _mm512_set1_ps(q), z512 = _mm512_setzero_ps();
  __m512d qd512 = _mm512_set1_pd(qd), zd512 = _mm512_setzero_pd();
  __m256 q256 = _mm256_set1_ps(q), z256 = _mm256_setzero_ps();
  __m128 q128 = _mm_set1_ps(q), z128 = _mm_setzero_ps();
  ROW(0); ROW(1); ROW(2); ROW(3); ROW(4); ROW(5); ROW(6); ROW(7);
  ROW(8); ROW(9); ROW(10); ROW(11); ROW(12); ROW(13); ROW(14); ROW(15);
  ROW(16); ROW(17); ROW(18); ROW(19); ROW(20); ROW(21); ROW(22); ROW(23);
  ROW(24); ROW(25); ROW(26); ROW(27); ROW(28); ROW(29); ROW(30); ROW(31);
  /* The predicates whose result is constant still compare: each raises
     invalid for a signaling NaN, and the _OS and _US ones for a quiet one
     too. */
  __m512 s512 = _mm512_set1_ps(s);
  __m128 s128 = _mm_set1_ps(s);
#define CONSTANT(P)                                                             \
  do {                                                                          \
    volatile __mmask16 k;                                                       \
    volatile int m;                                                             \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    k = _mm512_cmp_ps_mask(s512, z512, P);                                      \
    printf("snan %2d 512ps %04x %d", P, (unsigned)k, FLAG);                     \
    feclearexcept(FE_ALL_EXCEPT);                                               \
    m = _mm_movemask_ps(_mm_cmp_ps(s128, z128, P));                             \
    printf("  128ps %x %d\n", (unsigned)m, FLAG);                               \
  } while (0)
  CONSTANT(11); CONSTANT(15); CONSTANT(27); CONSTANT(31);
  /* A signaling NaN in lane 1 only, which the mask leaves out. */
  __m512 one_nan = _mm512_mask_blend_ps(2, z512, _mm512_set1_ps(s));
  volatile __mmask16 selected = 1, r;
  feclearexcept(FE_ALL_EXCEPT);
  r = _mm512_mask_cmp_ps_mask(selected, one_nan, z512, _CMP_EQ_OQ);
  printf("masked %04x %d\n", (unsigned)r, FLAG);
  feclearexcept(FE_ALL_EXCEPT);
  r = _mm512_mask_cmplt_ps_mask(selected, one_nan, z512);
  printf("masked lt %04x %d\n", (unsigned)r, FLAG);
  /* Each operand evaluated once. */
  calls = 0;
  r = _mm512_cmp_ps_mask(counted(z512), counted(z512), _CMP_EQ_OQ);
  printf("once cmp %04x %d\n", (unsigned)r, calls);
  calls = 0;
  r = _mm512_mask_cmp_ps_mask(selected, counted(z512), counted(z512), _CMP_EQ_OQ);
  printf("once mask cmp %04x %d\n", (unsigned)r, calls);
  calls = 0;
  volatile __m512i x = _mm512_shuffle_epi32(counted_i(_mm512_set1_epi32(7)), 0);
  printf("once shuffle %d %d\n", _mm512_cvtsi512_si32(x), calls);
  calls = 0;
  volatile __m128i e = _mm512_extracti32x4_epi32(counted_i(_mm512_set1_epi32(9)), 3);
  printf("once extract %d %d\n", _mm_cvtsi128_si32(e), calls);
  return 0;
}
