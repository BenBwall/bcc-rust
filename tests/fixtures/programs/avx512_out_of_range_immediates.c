/* Each immediate that bcc's AVX-512 headers mark as computing what Clang's
 * instruction computes for an out-of-range value (`EXACT_OUT_OF_RANGE` in
 * scripts/generate_avx512_headers.py, the check's code plus 200), at raw
 * values outside its range, in the bound of a variable-length array in a
 * cast type: Clang 23 compiles them there, and so does bcc only for these.
 * Each line prints a case's result bytes; `avx512_out_of_range_immediates.expected`
 * holds the pinned Clang's output on an AVX-512 host
 * (`x86_intrinsics.rs`, `exact_out_of_range_immediates_match_clang`).
 * Each CASE names its intrinsic and immediate parameter as the generator
 * does, and the test checks that the cases cover exactly the marked
 * immediates. */
#include <immintrin.h>
#include <stdio.h>
#include <string.h>

static int sink[1];

static void dump(const char *name, const char *param, int value, const void *r, unsigned size) {
    const unsigned char *bytes = r;
    printf("%s %s %d ", name, param, value);
    for (unsigned i = 0; i < size; i++)
        printf("%02x", bytes[i]);
    printf("\n");
}

/* The bound evaluates EXPR: a cast to a pointer to a variable-length
 * array, then pointer arithmetic, which needs the array's size. */
#define CASE(NAME, PARAM, VALUE, T, EXPR)                                      \
    do {                                                                       \
        T r_;                                                                  \
        memset(&r_, 0, sizeof r_);                                             \
        int *volatile q_ = (int *)((int (*)[(r_ = (EXPR), 1)])(void *)sink + 1); \
        (void)q_;                                                              \
        dump(#NAME, #PARAM, VALUE, &r_, sizeof r_);                            \
    } while (0)

int main(void) {
    int words[16], words2[16];
    float floats[16], floats2[16];
    double doubles[8], doubles4[4];
    for (int i = 0; i < 16; i++) {
        words[i] = i * 0x01010101 + 7;
        words2[i] = 1000 - i * 37;
        floats[i] = (i % 3 == 0 ? -1.0f : 1.0f) * (0.75f + 1.375f * (float)i);
        floats2[i] = 2.5f - 0.625f * (float)i;
    }
    for (int i = 0; i < 8; i++)
        doubles[i] = -3.25 + 1.5 * (double)i;
    for (int i = 0; i < 4; i++)
        doubles4[i] = 100.5 - 7.25 * (double)i;
    __m512i v = _mm512_loadu_si512(words), w = _mm512_loadu_si512(words2);
    __m512i t = _mm512_set1_epi32(0x76543210);
    __m512 vf = _mm512_loadu_ps(floats), wf = _mm512_loadu_ps(floats2);
    __m512d vd = _mm512_loadu_pd(doubles);
    __m256d yd = _mm256_loadu_pd(doubles4);
    __m256 yf = _mm256_loadu_ps(floats2 + 4);
    __m128i x = _mm_loadu_si128((const void *)words2), x2 = _mm_loadu_si128((const void *)(words + 4));
    CASE(_mm256_extractf32x4_ps, I, 2, __m128, _mm256_extractf32x4_ps(yf, 2));
    CASE(_mm256_extractf32x4_ps, I, 3, __m128, _mm256_extractf32x4_ps(yf, 3));
    CASE(_mm256_extractf32x4_ps, I, 4, __m128, _mm256_extractf32x4_ps(yf, 4));
    CASE(_mm256_extractf32x4_ps, I, 255, __m128, _mm256_extractf32x4_ps(yf, 255));
    CASE(_mm256_extractf32x4_ps, I, 256, __m128, _mm256_extractf32x4_ps(yf, 256));
    CASE(_mm256_extractf32x4_ps, I, 257, __m128, _mm256_extractf32x4_ps(yf, 257));
    CASE(_mm256_extractf32x4_ps, I, 300, __m128, _mm256_extractf32x4_ps(yf, 300));
    CASE(_mm256_extractf32x4_ps, I, 511, __m128, _mm256_extractf32x4_ps(yf, 511));
    CASE(_mm256_extractf32x4_ps, I, 1000, __m128, _mm256_extractf32x4_ps(yf, 1000));
    CASE(_mm256_extractf32x4_ps, I, -1, __m128, _mm256_extractf32x4_ps(yf, -1));
    CASE(_mm256_extractf32x4_ps, I, 2147483647, __m128, _mm256_extractf32x4_ps(yf, 2147483647));
    CASE(_mm256_extractf32x4_ps, I, (-2147483647 - 1), __m128, _mm256_extractf32x4_ps(yf, (-2147483647 - 1)));
    CASE(_mm512_alignr_epi32, I, 255, __m512i, _mm512_alignr_epi32(v, w, 255));
    CASE(_mm512_alignr_epi32, I, 256, __m512i, _mm512_alignr_epi32(v, w, 256));
    CASE(_mm512_alignr_epi32, I, 257, __m512i, _mm512_alignr_epi32(v, w, 257));
    CASE(_mm512_alignr_epi32, I, 258, __m512i, _mm512_alignr_epi32(v, w, 258));
    CASE(_mm512_alignr_epi32, I, 300, __m512i, _mm512_alignr_epi32(v, w, 300));
    CASE(_mm512_alignr_epi32, I, 511, __m512i, _mm512_alignr_epi32(v, w, 511));
    CASE(_mm512_alignr_epi32, I, 1000, __m512i, _mm512_alignr_epi32(v, w, 1000));
    CASE(_mm512_alignr_epi32, I, -1, __m512i, _mm512_alignr_epi32(v, w, -1));
    CASE(_mm512_alignr_epi32, I, 2147483647, __m512i, _mm512_alignr_epi32(v, w, 2147483647));
    CASE(_mm512_alignr_epi32, I, (-2147483647 - 1), __m512i, _mm512_alignr_epi32(v, w, (-2147483647 - 1)));
    CASE(_mm512_alignr_epi64, I, 255, __m512i, _mm512_alignr_epi64(v, w, 255));
    CASE(_mm512_alignr_epi64, I, 256, __m512i, _mm512_alignr_epi64(v, w, 256));
    CASE(_mm512_alignr_epi64, I, 257, __m512i, _mm512_alignr_epi64(v, w, 257));
    CASE(_mm512_alignr_epi64, I, 258, __m512i, _mm512_alignr_epi64(v, w, 258));
    CASE(_mm512_alignr_epi64, I, 300, __m512i, _mm512_alignr_epi64(v, w, 300));
    CASE(_mm512_alignr_epi64, I, 511, __m512i, _mm512_alignr_epi64(v, w, 511));
    CASE(_mm512_alignr_epi64, I, 1000, __m512i, _mm512_alignr_epi64(v, w, 1000));
    CASE(_mm512_alignr_epi64, I, -1, __m512i, _mm512_alignr_epi64(v, w, -1));
    CASE(_mm512_alignr_epi64, I, 2147483647, __m512i, _mm512_alignr_epi64(v, w, 2147483647));
    CASE(_mm512_alignr_epi64, I, (-2147483647 - 1), __m512i, _mm512_alignr_epi64(v, w, (-2147483647 - 1)));
    CASE(_mm512_cmp_epi32_mask, P, 8, __mmask16, _mm512_cmp_epi32_mask(v, w, 8));
    CASE(_mm512_cmp_epi32_mask, P, 9, __mmask16, _mm512_cmp_epi32_mask(v, w, 9));
    CASE(_mm512_cmp_epi32_mask, P, 10, __mmask16, _mm512_cmp_epi32_mask(v, w, 10));
    CASE(_mm512_cmp_epi32_mask, P, 255, __mmask16, _mm512_cmp_epi32_mask(v, w, 255));
    CASE(_mm512_cmp_epi32_mask, P, 256, __mmask16, _mm512_cmp_epi32_mask(v, w, 256));
    CASE(_mm512_cmp_epi32_mask, P, 257, __mmask16, _mm512_cmp_epi32_mask(v, w, 257));
    CASE(_mm512_cmp_epi32_mask, P, 300, __mmask16, _mm512_cmp_epi32_mask(v, w, 300));
    CASE(_mm512_cmp_epi32_mask, P, 511, __mmask16, _mm512_cmp_epi32_mask(v, w, 511));
    CASE(_mm512_cmp_epi32_mask, P, 1000, __mmask16, _mm512_cmp_epi32_mask(v, w, 1000));
    CASE(_mm512_cmp_epi32_mask, P, -1, __mmask16, _mm512_cmp_epi32_mask(v, w, -1));
    CASE(_mm512_cmp_epi32_mask, P, 2147483647, __mmask16, _mm512_cmp_epi32_mask(v, w, 2147483647));
    CASE(_mm512_cmp_epi32_mask, P, (-2147483647 - 1), __mmask16, _mm512_cmp_epi32_mask(v, w, (-2147483647 - 1)));
    CASE(_mm512_cmp_ps_mask, P, 32, __mmask16, _mm512_cmp_ps_mask(vf, wf, 32));
    CASE(_mm512_cmp_ps_mask, P, 33, __mmask16, _mm512_cmp_ps_mask(vf, wf, 33));
    CASE(_mm512_cmp_ps_mask, P, 34, __mmask16, _mm512_cmp_ps_mask(vf, wf, 34));
    CASE(_mm512_cmp_ps_mask, P, 255, __mmask16, _mm512_cmp_ps_mask(vf, wf, 255));
    CASE(_mm512_cmp_ps_mask, P, 256, __mmask16, _mm512_cmp_ps_mask(vf, wf, 256));
    CASE(_mm512_cmp_ps_mask, P, 257, __mmask16, _mm512_cmp_ps_mask(vf, wf, 257));
    CASE(_mm512_cmp_ps_mask, P, 300, __mmask16, _mm512_cmp_ps_mask(vf, wf, 300));
    CASE(_mm512_cmp_ps_mask, P, 511, __mmask16, _mm512_cmp_ps_mask(vf, wf, 511));
    CASE(_mm512_cmp_ps_mask, P, 1000, __mmask16, _mm512_cmp_ps_mask(vf, wf, 1000));
    CASE(_mm512_cmp_ps_mask, P, -1, __mmask16, _mm512_cmp_ps_mask(vf, wf, -1));
    CASE(_mm512_cmp_ps_mask, P, 2147483647, __mmask16, _mm512_cmp_ps_mask(vf, wf, 2147483647));
    CASE(_mm512_cmp_ps_mask, P, (-2147483647 - 1), __mmask16, _mm512_cmp_ps_mask(vf, wf, (-2147483647 - 1)));
    CASE(_mm512_extractf64x4_pd, I, 2, __m256d, _mm512_extractf64x4_pd(vd, 2));
    CASE(_mm512_extractf64x4_pd, I, 3, __m256d, _mm512_extractf64x4_pd(vd, 3));
    CASE(_mm512_extractf64x4_pd, I, 4, __m256d, _mm512_extractf64x4_pd(vd, 4));
    CASE(_mm512_extractf64x4_pd, I, 255, __m256d, _mm512_extractf64x4_pd(vd, 255));
    CASE(_mm512_extractf64x4_pd, I, 256, __m256d, _mm512_extractf64x4_pd(vd, 256));
    CASE(_mm512_extractf64x4_pd, I, 257, __m256d, _mm512_extractf64x4_pd(vd, 257));
    CASE(_mm512_extractf64x4_pd, I, 300, __m256d, _mm512_extractf64x4_pd(vd, 300));
    CASE(_mm512_extractf64x4_pd, I, 511, __m256d, _mm512_extractf64x4_pd(vd, 511));
    CASE(_mm512_extractf64x4_pd, I, 1000, __m256d, _mm512_extractf64x4_pd(vd, 1000));
    CASE(_mm512_extractf64x4_pd, I, -1, __m256d, _mm512_extractf64x4_pd(vd, -1));
    CASE(_mm512_extractf64x4_pd, I, 2147483647, __m256d, _mm512_extractf64x4_pd(vd, 2147483647));
    CASE(_mm512_extractf64x4_pd, I, (-2147483647 - 1), __m256d, _mm512_extractf64x4_pd(vd, (-2147483647 - 1)));
    CASE(_mm512_extracti32x4_epi32, I, 4, __m128i, _mm512_extracti32x4_epi32(v, 4));
    CASE(_mm512_extracti32x4_epi32, I, 5, __m128i, _mm512_extracti32x4_epi32(v, 5));
    CASE(_mm512_extracti32x4_epi32, I, 6, __m128i, _mm512_extracti32x4_epi32(v, 6));
    CASE(_mm512_extracti32x4_epi32, I, 255, __m128i, _mm512_extracti32x4_epi32(v, 255));
    CASE(_mm512_extracti32x4_epi32, I, 256, __m128i, _mm512_extracti32x4_epi32(v, 256));
    CASE(_mm512_extracti32x4_epi32, I, 257, __m128i, _mm512_extracti32x4_epi32(v, 257));
    CASE(_mm512_extracti32x4_epi32, I, 300, __m128i, _mm512_extracti32x4_epi32(v, 300));
    CASE(_mm512_extracti32x4_epi32, I, 511, __m128i, _mm512_extracti32x4_epi32(v, 511));
    CASE(_mm512_extracti32x4_epi32, I, 1000, __m128i, _mm512_extracti32x4_epi32(v, 1000));
    CASE(_mm512_extracti32x4_epi32, I, -1, __m128i, _mm512_extracti32x4_epi32(v, -1));
    CASE(_mm512_extracti32x4_epi32, I, 2147483647, __m128i, _mm512_extracti32x4_epi32(v, 2147483647));
    CASE(_mm512_extracti32x4_epi32, I, (-2147483647 - 1), __m128i, _mm512_extracti32x4_epi32(v, (-2147483647 - 1)));
    CASE(_mm512_extracti64x2_epi64, I, 4, __m128i, _mm512_extracti64x2_epi64(v, 4));
    CASE(_mm512_extracti64x2_epi64, I, 5, __m128i, _mm512_extracti64x2_epi64(v, 5));
    CASE(_mm512_extracti64x2_epi64, I, 6, __m128i, _mm512_extracti64x2_epi64(v, 6));
    CASE(_mm512_extracti64x2_epi64, I, 255, __m128i, _mm512_extracti64x2_epi64(v, 255));
    CASE(_mm512_extracti64x2_epi64, I, 256, __m128i, _mm512_extracti64x2_epi64(v, 256));
    CASE(_mm512_extracti64x2_epi64, I, 257, __m128i, _mm512_extracti64x2_epi64(v, 257));
    CASE(_mm512_extracti64x2_epi64, I, 300, __m128i, _mm512_extracti64x2_epi64(v, 300));
    CASE(_mm512_extracti64x2_epi64, I, 511, __m128i, _mm512_extracti64x2_epi64(v, 511));
    CASE(_mm512_extracti64x2_epi64, I, 1000, __m128i, _mm512_extracti64x2_epi64(v, 1000));
    CASE(_mm512_extracti64x2_epi64, I, -1, __m128i, _mm512_extracti64x2_epi64(v, -1));
    CASE(_mm512_extracti64x2_epi64, I, 2147483647, __m128i, _mm512_extracti64x2_epi64(v, 2147483647));
    CASE(_mm512_extracti64x2_epi64, I, (-2147483647 - 1), __m128i, _mm512_extracti64x2_epi64(v, (-2147483647 - 1)));
    CASE(_mm512_fixupimm_ps, I, 255, __m512, _mm512_fixupimm_ps(vf, wf, t, 255));
    CASE(_mm512_fixupimm_ps, I, 256, __m512, _mm512_fixupimm_ps(vf, wf, t, 256));
    CASE(_mm512_fixupimm_ps, I, 257, __m512, _mm512_fixupimm_ps(vf, wf, t, 257));
    CASE(_mm512_fixupimm_ps, I, 258, __m512, _mm512_fixupimm_ps(vf, wf, t, 258));
    CASE(_mm512_fixupimm_ps, I, 300, __m512, _mm512_fixupimm_ps(vf, wf, t, 300));
    CASE(_mm512_fixupimm_ps, I, 511, __m512, _mm512_fixupimm_ps(vf, wf, t, 511));
    CASE(_mm512_fixupimm_ps, I, 1000, __m512, _mm512_fixupimm_ps(vf, wf, t, 1000));
    CASE(_mm512_fixupimm_ps, I, -1, __m512, _mm512_fixupimm_ps(vf, wf, t, -1));
    CASE(_mm512_fixupimm_ps, I, 2147483647, __m512, _mm512_fixupimm_ps(vf, wf, t, 2147483647));
    CASE(_mm512_fixupimm_ps, I, (-2147483647 - 1), __m512, _mm512_fixupimm_ps(vf, wf, t, (-2147483647 - 1)));
    CASE(_mm512_getmant_ps, C, 4, __m512, _mm512_getmant_ps(vf, 0, 4));
    CASE(_mm512_getmant_ps, C, 5, __m512, _mm512_getmant_ps(vf, 0, 5));
    CASE(_mm512_getmant_ps, C, 6, __m512, _mm512_getmant_ps(vf, 0, 6));
    CASE(_mm512_getmant_ps, C, 255, __m512, _mm512_getmant_ps(vf, 0, 255));
    CASE(_mm512_getmant_ps, C, 256, __m512, _mm512_getmant_ps(vf, 0, 256));
    CASE(_mm512_getmant_ps, C, 257, __m512, _mm512_getmant_ps(vf, 0, 257));
    CASE(_mm512_getmant_ps, C, 300, __m512, _mm512_getmant_ps(vf, 0, 300));
    CASE(_mm512_getmant_ps, C, 511, __m512, _mm512_getmant_ps(vf, 0, 511));
    CASE(_mm512_getmant_ps, C, 1000, __m512, _mm512_getmant_ps(vf, 0, 1000));
    CASE(_mm512_getmant_ps, C, -1, __m512, _mm512_getmant_ps(vf, 0, -1));
    CASE(_mm512_getmant_ps, C, 2147483647, __m512, _mm512_getmant_ps(vf, 0, 2147483647));
    CASE(_mm512_getmant_ps, C, (-2147483647 - 1), __m512, _mm512_getmant_ps(vf, 0, (-2147483647 - 1)));
    CASE(_mm512_insertf64x4, I, 2, __m512d, _mm512_insertf64x4(vd, yd, 2));
    CASE(_mm512_insertf64x4, I, 3, __m512d, _mm512_insertf64x4(vd, yd, 3));
    CASE(_mm512_insertf64x4, I, 4, __m512d, _mm512_insertf64x4(vd, yd, 4));
    CASE(_mm512_insertf64x4, I, 255, __m512d, _mm512_insertf64x4(vd, yd, 255));
    CASE(_mm512_insertf64x4, I, 256, __m512d, _mm512_insertf64x4(vd, yd, 256));
    CASE(_mm512_insertf64x4, I, 257, __m512d, _mm512_insertf64x4(vd, yd, 257));
    CASE(_mm512_insertf64x4, I, 300, __m512d, _mm512_insertf64x4(vd, yd, 300));
    CASE(_mm512_insertf64x4, I, 511, __m512d, _mm512_insertf64x4(vd, yd, 511));
    CASE(_mm512_insertf64x4, I, 1000, __m512d, _mm512_insertf64x4(vd, yd, 1000));
    CASE(_mm512_insertf64x4, I, -1, __m512d, _mm512_insertf64x4(vd, yd, -1));
    CASE(_mm512_insertf64x4, I, 2147483647, __m512d, _mm512_insertf64x4(vd, yd, 2147483647));
    CASE(_mm512_insertf64x4, I, (-2147483647 - 1), __m512d, _mm512_insertf64x4(vd, yd, (-2147483647 - 1)));
    CASE(_mm512_inserti32x4, I, 4, __m512i, _mm512_inserti32x4(v, x, 4));
    CASE(_mm512_inserti32x4, I, 5, __m512i, _mm512_inserti32x4(v, x, 5));
    CASE(_mm512_inserti32x4, I, 6, __m512i, _mm512_inserti32x4(v, x, 6));
    CASE(_mm512_inserti32x4, I, 255, __m512i, _mm512_inserti32x4(v, x, 255));
    CASE(_mm512_inserti32x4, I, 256, __m512i, _mm512_inserti32x4(v, x, 256));
    CASE(_mm512_inserti32x4, I, 257, __m512i, _mm512_inserti32x4(v, x, 257));
    CASE(_mm512_inserti32x4, I, 300, __m512i, _mm512_inserti32x4(v, x, 300));
    CASE(_mm512_inserti32x4, I, 511, __m512i, _mm512_inserti32x4(v, x, 511));
    CASE(_mm512_inserti32x4, I, 1000, __m512i, _mm512_inserti32x4(v, x, 1000));
    CASE(_mm512_inserti32x4, I, -1, __m512i, _mm512_inserti32x4(v, x, -1));
    CASE(_mm512_inserti32x4, I, 2147483647, __m512i, _mm512_inserti32x4(v, x, 2147483647));
    CASE(_mm512_inserti32x4, I, (-2147483647 - 1), __m512i, _mm512_inserti32x4(v, x, (-2147483647 - 1)));
    CASE(_mm512_mask_extracti32x4_epi32, I, 4, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 4));
    CASE(_mm512_mask_extracti32x4_epi32, I, 5, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 5));
    CASE(_mm512_mask_extracti32x4_epi32, I, 6, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 6));
    CASE(_mm512_mask_extracti32x4_epi32, I, 255, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 255));
    CASE(_mm512_mask_extracti32x4_epi32, I, 256, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 256));
    CASE(_mm512_mask_extracti32x4_epi32, I, 257, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 257));
    CASE(_mm512_mask_extracti32x4_epi32, I, 300, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 300));
    CASE(_mm512_mask_extracti32x4_epi32, I, 511, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 511));
    CASE(_mm512_mask_extracti32x4_epi32, I, 1000, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 1000));
    CASE(_mm512_mask_extracti32x4_epi32, I, -1, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, -1));
    CASE(_mm512_mask_extracti32x4_epi32, I, 2147483647, __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, 2147483647));
    CASE(_mm512_mask_extracti32x4_epi32, I, (-2147483647 - 1), __m128i, _mm512_mask_extracti32x4_epi32(x, 5, v, (-2147483647 - 1)));
    CASE(_mm512_mask_shuffle_epi32, I, 255, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 255));
    CASE(_mm512_mask_shuffle_epi32, I, 256, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 256));
    CASE(_mm512_mask_shuffle_epi32, I, 257, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 257));
    CASE(_mm512_mask_shuffle_epi32, I, 258, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 258));
    CASE(_mm512_mask_shuffle_epi32, I, 300, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 300));
    CASE(_mm512_mask_shuffle_epi32, I, 511, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 511));
    CASE(_mm512_mask_shuffle_epi32, I, 1000, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 1000));
    CASE(_mm512_mask_shuffle_epi32, I, -1, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, -1));
    CASE(_mm512_mask_shuffle_epi32, I, 2147483647, __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, 2147483647));
    CASE(_mm512_mask_shuffle_epi32, I, (-2147483647 - 1), __m512i, _mm512_mask_shuffle_epi32(w, 0x5a5a, v, (-2147483647 - 1)));
    CASE(_mm512_permute_ps, C, 255, __m512, _mm512_permute_ps(vf, 255));
    CASE(_mm512_permute_ps, C, 256, __m512, _mm512_permute_ps(vf, 256));
    CASE(_mm512_permute_ps, C, 257, __m512, _mm512_permute_ps(vf, 257));
    CASE(_mm512_permute_ps, C, 258, __m512, _mm512_permute_ps(vf, 258));
    CASE(_mm512_permute_ps, C, 300, __m512, _mm512_permute_ps(vf, 300));
    CASE(_mm512_permute_ps, C, 511, __m512, _mm512_permute_ps(vf, 511));
    CASE(_mm512_permute_ps, C, 1000, __m512, _mm512_permute_ps(vf, 1000));
    CASE(_mm512_permute_ps, C, -1, __m512, _mm512_permute_ps(vf, -1));
    CASE(_mm512_permute_ps, C, 2147483647, __m512, _mm512_permute_ps(vf, 2147483647));
    CASE(_mm512_permute_ps, C, (-2147483647 - 1), __m512, _mm512_permute_ps(vf, (-2147483647 - 1)));
    CASE(_mm512_permutex_epi64, C, 255, __m512i, _mm512_permutex_epi64(v, 255));
    CASE(_mm512_permutex_epi64, C, 256, __m512i, _mm512_permutex_epi64(v, 256));
    CASE(_mm512_permutex_epi64, C, 257, __m512i, _mm512_permutex_epi64(v, 257));
    CASE(_mm512_permutex_epi64, C, 258, __m512i, _mm512_permutex_epi64(v, 258));
    CASE(_mm512_permutex_epi64, C, 300, __m512i, _mm512_permutex_epi64(v, 300));
    CASE(_mm512_permutex_epi64, C, 511, __m512i, _mm512_permutex_epi64(v, 511));
    CASE(_mm512_permutex_epi64, C, 1000, __m512i, _mm512_permutex_epi64(v, 1000));
    CASE(_mm512_permutex_epi64, C, -1, __m512i, _mm512_permutex_epi64(v, -1));
    CASE(_mm512_permutex_epi64, C, 2147483647, __m512i, _mm512_permutex_epi64(v, 2147483647));
    CASE(_mm512_permutex_epi64, C, (-2147483647 - 1), __m512i, _mm512_permutex_epi64(v, (-2147483647 - 1)));
    CASE(_mm512_roundscale_ps, B, 255, __m512, _mm512_roundscale_ps(vf, 255));
    CASE(_mm512_roundscale_ps, B, 256, __m512, _mm512_roundscale_ps(vf, 256));
    CASE(_mm512_roundscale_ps, B, 257, __m512, _mm512_roundscale_ps(vf, 257));
    CASE(_mm512_roundscale_ps, B, 258, __m512, _mm512_roundscale_ps(vf, 258));
    CASE(_mm512_roundscale_ps, B, 300, __m512, _mm512_roundscale_ps(vf, 300));
    CASE(_mm512_roundscale_ps, B, 511, __m512, _mm512_roundscale_ps(vf, 511));
    CASE(_mm512_roundscale_ps, B, 1000, __m512, _mm512_roundscale_ps(vf, 1000));
    CASE(_mm512_roundscale_ps, B, -1, __m512, _mm512_roundscale_ps(vf, -1));
    CASE(_mm512_roundscale_ps, B, 2147483647, __m512, _mm512_roundscale_ps(vf, 2147483647));
    CASE(_mm512_roundscale_ps, B, (-2147483647 - 1), __m512, _mm512_roundscale_ps(vf, (-2147483647 - 1)));
    CASE(_mm512_shuffle_epi32, I, 255, __m512i, _mm512_shuffle_epi32(v, 255));
    CASE(_mm512_shuffle_epi32, I, 256, __m512i, _mm512_shuffle_epi32(v, 256));
    CASE(_mm512_shuffle_epi32, I, 257, __m512i, _mm512_shuffle_epi32(v, 257));
    CASE(_mm512_shuffle_epi32, I, 258, __m512i, _mm512_shuffle_epi32(v, 258));
    CASE(_mm512_shuffle_epi32, I, 300, __m512i, _mm512_shuffle_epi32(v, 300));
    CASE(_mm512_shuffle_epi32, I, 511, __m512i, _mm512_shuffle_epi32(v, 511));
    CASE(_mm512_shuffle_epi32, I, 1000, __m512i, _mm512_shuffle_epi32(v, 1000));
    CASE(_mm512_shuffle_epi32, I, -1, __m512i, _mm512_shuffle_epi32(v, -1));
    CASE(_mm512_shuffle_epi32, I, 2147483647, __m512i, _mm512_shuffle_epi32(v, 2147483647));
    CASE(_mm512_shuffle_epi32, I, (-2147483647 - 1), __m512i, _mm512_shuffle_epi32(v, (-2147483647 - 1)));
    CASE(_mm512_shuffle_i32x4, I, 255, __m512i, _mm512_shuffle_i32x4(v, w, 255));
    CASE(_mm512_shuffle_i32x4, I, 256, __m512i, _mm512_shuffle_i32x4(v, w, 256));
    CASE(_mm512_shuffle_i32x4, I, 257, __m512i, _mm512_shuffle_i32x4(v, w, 257));
    CASE(_mm512_shuffle_i32x4, I, 258, __m512i, _mm512_shuffle_i32x4(v, w, 258));
    CASE(_mm512_shuffle_i32x4, I, 300, __m512i, _mm512_shuffle_i32x4(v, w, 300));
    CASE(_mm512_shuffle_i32x4, I, 511, __m512i, _mm512_shuffle_i32x4(v, w, 511));
    CASE(_mm512_shuffle_i32x4, I, 1000, __m512i, _mm512_shuffle_i32x4(v, w, 1000));
    CASE(_mm512_shuffle_i32x4, I, -1, __m512i, _mm512_shuffle_i32x4(v, w, -1));
    CASE(_mm512_shuffle_i32x4, I, 2147483647, __m512i, _mm512_shuffle_i32x4(v, w, 2147483647));
    CASE(_mm512_shuffle_i32x4, I, (-2147483647 - 1), __m512i, _mm512_shuffle_i32x4(v, w, (-2147483647 - 1)));
    CASE(_mm512_shuffle_ps, I, 255, __m512, _mm512_shuffle_ps(vf, wf, 255));
    CASE(_mm512_shuffle_ps, I, 256, __m512, _mm512_shuffle_ps(vf, wf, 256));
    CASE(_mm512_shuffle_ps, I, 257, __m512, _mm512_shuffle_ps(vf, wf, 257));
    CASE(_mm512_shuffle_ps, I, 258, __m512, _mm512_shuffle_ps(vf, wf, 258));
    CASE(_mm512_shuffle_ps, I, 300, __m512, _mm512_shuffle_ps(vf, wf, 300));
    CASE(_mm512_shuffle_ps, I, 511, __m512, _mm512_shuffle_ps(vf, wf, 511));
    CASE(_mm512_shuffle_ps, I, 1000, __m512, _mm512_shuffle_ps(vf, wf, 1000));
    CASE(_mm512_shuffle_ps, I, -1, __m512, _mm512_shuffle_ps(vf, wf, -1));
    CASE(_mm512_shuffle_ps, I, 2147483647, __m512, _mm512_shuffle_ps(vf, wf, 2147483647));
    CASE(_mm512_shuffle_ps, I, (-2147483647 - 1), __m512, _mm512_shuffle_ps(vf, wf, (-2147483647 - 1)));
    CASE(_mm_cmp_epi32_mask, P, 8, __mmask8, _mm_cmp_epi32_mask(x, x2, 8));
    CASE(_mm_cmp_epi32_mask, P, 9, __mmask8, _mm_cmp_epi32_mask(x, x2, 9));
    CASE(_mm_cmp_epi32_mask, P, 10, __mmask8, _mm_cmp_epi32_mask(x, x2, 10));
    CASE(_mm_cmp_epi32_mask, P, 255, __mmask8, _mm_cmp_epi32_mask(x, x2, 255));
    CASE(_mm_cmp_epi32_mask, P, 256, __mmask8, _mm_cmp_epi32_mask(x, x2, 256));
    CASE(_mm_cmp_epi32_mask, P, 257, __mmask8, _mm_cmp_epi32_mask(x, x2, 257));
    CASE(_mm_cmp_epi32_mask, P, 300, __mmask8, _mm_cmp_epi32_mask(x, x2, 300));
    CASE(_mm_cmp_epi32_mask, P, 511, __mmask8, _mm_cmp_epi32_mask(x, x2, 511));
    CASE(_mm_cmp_epi32_mask, P, 1000, __mmask8, _mm_cmp_epi32_mask(x, x2, 1000));
    CASE(_mm_cmp_epi32_mask, P, -1, __mmask8, _mm_cmp_epi32_mask(x, x2, -1));
    CASE(_mm_cmp_epi32_mask, P, 2147483647, __mmask8, _mm_cmp_epi32_mask(x, x2, 2147483647));
    CASE(_mm_cmp_epi32_mask, P, (-2147483647 - 1), __mmask8, _mm_cmp_epi32_mask(x, x2, (-2147483647 - 1)));
    return 0;
}
