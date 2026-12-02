/* User always_inline wrappers of SSE3-SSE4.2 intrinsics, built under an
   -march= that bcc ignores but whose features it lends (haswell), and under
   -march=native. Each wrapper borrows the features its intrinsics use, and
   every function it is expanded into must borrow them too: a plain function,
   one whose target attribute names a feature, and through nested wrappers
   defined after their callers. GCC 14 and Clang 23 print the same. */
#include <nmmintrin.h>
#include <stdio.h>

/* A static inline wrapper, as simde and xxHash write them. */
static inline __attribute__((always_inline)) __m128 truncate_lanes(__m128 x) {
    return _mm_round_ps(x, _MM_FROUND_TO_ZERO | _MM_FROUND_NO_EXC);
}

/* GNU's extern inline: no out-of-line definition exists anywhere, so the
   call must be expanded at every optimization level. */
extern __inline __attribute__((gnu_inline, always_inline)) __m128 floor_lanes(__m128 x) {
    return _mm_floor_ps(x);
}

/* Nested wrappers, declared before their callers and defined after them. */
static inline __attribute__((always_inline)) __m128i reverse_bytes(__m128i x);
static inline __attribute__((always_inline)) unsigned checksum(unsigned crc, __m128i x);

__attribute__((noinline)) float plain_truncate(float v) {
    return _mm_cvtss_f32(truncate_lanes(_mm_set1_ps(v)));
}

__attribute__((noinline)) float plain_floor(float v) {
    return _mm_cvtss_f32(floor_lanes(_mm_set1_ps(v)));
}

__attribute__((noinline, target("sse4.1"))) float targeted_sum(float v) {
    __m128 sum = _mm_add_ps(truncate_lanes(_mm_set1_ps(v)), floor_lanes(_mm_set1_ps(-v)));
    return _mm_cvtss_f32(sum);
}

__attribute__((noinline)) unsigned plain_checksum(int seed) {
    __m128i bytes = _mm_setr_epi8(seed, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    return checksum(0xFFFFFFFFu, bytes);
}

__attribute__((noinline, target("sse4.2"))) unsigned targeted_checksum(int seed) {
    __m128i bytes = _mm_setr_epi8(15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, seed);
    return checksum(0, bytes);
}

static inline __attribute__((always_inline)) __m128i reverse_bytes(__m128i x) {
    __m128i order = _mm_setr_epi8(15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0);
    return _mm_shuffle_epi8(x, order);
}

static inline __attribute__((always_inline)) unsigned checksum(unsigned crc, __m128i x) {
    __m128i reversed = reverse_bytes(x);
    crc = _mm_crc32_u32(crc, (unsigned)_mm_extract_epi32(reversed, 0));
    return _mm_crc32_u32(crc, (unsigned)_mm_cvtsi128_si32(_mm_hadd_epi32(reversed, reversed)));
}

int main(void) {
    printf("%g %g\n", plain_truncate(2.7f), plain_truncate(-2.7f));
    printf("%g %g\n", plain_floor(2.7f), plain_floor(-2.7f));
    printf("%g\n", targeted_sum(3.5f));
    printf("%u %u\n", plain_checksum(42), targeted_checksum(42));
    return 0;
}
