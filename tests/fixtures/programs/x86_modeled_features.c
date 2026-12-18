/* Every feature a processor reports, through __builtin_cpu_supports or
   CPUID, runs one instruction of its own here, in a function whose target
   has the feature; one it does not report is skipped. bcc's interpreter
   must run every feature its modeled processor reports (and print each),
   so that a program that dispatches on the answer never stops. */
#include <cpuid.h>
#include <immintrin.h>
#include <stdio.h>
#include <x86intrin.h>

static volatile int sink;

#define FEATURE(name, feature, ...)                                          \
  __attribute__((target(feature), noinline)) static void run_##name(void) {  \
    __VA_ARGS__                                                               \
  }
#define TRY(name, text)                                                       \
  if (__builtin_cpu_supports(text)) {                                         \
    run_##name();                                                             \
    printf("%s: ran\n", text);                                                \
  } else {                                                                    \
    printf("%s: absent\n", text);                                             \
  }

FEATURE(sse, "sse", __m128 v = _mm_set1_ps(sink); sink = _mm_cvtss_si32(_mm_add_ps(v, v));)
FEATURE(sse2, "sse2", __m128i v = _mm_set1_epi32(sink); sink = _mm_cvtsi128_si32(_mm_add_epi32(v, v));)
FEATURE(sse3, "sse3", __m128 v = _mm_set1_ps(sink); sink = _mm_cvtss_si32(_mm_hadd_ps(v, v));)
FEATURE(ssse3, "ssse3", __m128i v = _mm_set1_epi8(sink); sink = _mm_cvtsi128_si32(_mm_abs_epi8(v));)
FEATURE(sse41, "sse4.1", __m128i v = _mm_set1_epi32(sink); sink = _mm_cvtsi128_si32(_mm_min_epi32(v, v));)
FEATURE(sse42, "sse4.2", sink = _mm_crc32_u32(sink, 7);)
FEATURE(popcnt, "popcnt", sink = _mm_popcnt_u32(sink + 7);)
FEATURE(avx, "avx", __m256 v = _mm256_set1_ps(sink); sink = _mm256_cvtss_f32(_mm256_add_ps(v, v));)
FEATURE(avx2, "avx2", __m256i v = _mm256_set1_epi32(sink); sink = _mm256_cvtsi256_si32(_mm256_add_epi32(v, v));)
FEATURE(fma, "fma", __m128 v = _mm_set1_ps(sink); sink = _mm_cvtss_si32(_mm_fmadd_ps(v, v, v));)
FEATURE(f16c, "f16c", __m128 v = _mm_set1_ps(sink); sink = _mm_cvtsi128_si32(_mm_cvtps_ph(v, 0));)
FEATURE(aes, "aes", __m128i v = _mm_set1_epi32(sink); sink = _mm_cvtsi128_si32(_mm_aesenc_si128(v, v));)
FEATURE(pclmul, "pclmul", __m128i v = _mm_set1_epi32(sink); sink = _mm_cvtsi128_si32(_mm_clmulepi64_si128(v, v, 0));)
FEATURE(bmi, "bmi", sink = __bextr_u32(sink + 255, 0x0404);)
FEATURE(bmi2, "bmi2", sink = _pdep_u32(sink + 5, 0xf0);)
FEATURE(lzcnt, "lzcnt", sink = _lzcnt_u32(sink + 1);)
FEATURE(adx, "adx", unsigned out; sink = _addcarryx_u32(1, sink, 2, &out) + out;)
FEATURE(sha, "sha", __m128i v = _mm_set1_epi32(sink); sink = _mm_cvtsi128_si32(_mm_sha1msg1_epu32(v, v));)
FEATURE(mmx, "mmx", __m64 v = _mm_set1_pi16(sink); sink = _mm_cvtsi64_si32(_mm_add_pi16(v, v)); _mm_empty();)
FEATURE(rdrnd, "rdrnd", unsigned x; sink = _rdrand32_step(&x);)
FEATURE(rdseed, "rdseed", unsigned x; sink = _rdseed32_step(&x);)
FEATURE(xsave, "xsave", static char area[4096] __attribute__((aligned(64))); _xsave(area, 3);)
FEATURE(fxsave, "fxsr", static char area[512] __attribute__((aligned(16))); _fxsave(area);)
#ifdef __clang__
FEATURE(movbe, "movbe", int x = sink; sink = _loadbe_i32(&x);)
#endif

int main(void) {
  __builtin_cpu_init();
  TRY(sse, "sse")
  TRY(sse2, "sse2")
  TRY(sse3, "sse3")
  TRY(ssse3, "ssse3")
  TRY(sse41, "sse4.1")
  TRY(sse42, "sse4.2")
  TRY(popcnt, "popcnt")
  TRY(avx, "avx")
  TRY(avx2, "avx2")
  TRY(fma, "fma")
  TRY(f16c, "f16c")
  TRY(aes, "aes")
  TRY(pclmul, "pclmul")
  TRY(bmi, "bmi")
  TRY(bmi2, "bmi2")
  TRY(lzcnt, "lzcnt")
  TRY(adx, "adx")
  TRY(sha, "sha")
  TRY(mmx, "mmx")
  TRY(rdrnd, "rdrnd")
  TRY(rdseed, "rdseed")
  TRY(xsave, "xsave")
#ifdef __clang__
  TRY(movbe, "movbe")
#endif
  unsigned a, b, c, d;
  __cpuid(1, a, b, c, d);
  if (d >> 24 & 1) {
    run_fxsave();
    printf("fxsr: ran\n");
  } else {
    printf("fxsr: absent\n");
  }
  if (d >> 19 & 1) {
    _mm_clflush((const void *)&sink);
    printf("clflush: ran\n");
  } else {
    printf("clflush: absent\n");
  }
  if (d >> 4 & 1) {
    unsigned long long t = __rdtsc();
    printf("tsc: %s\n", __rdtsc() >= t ? "ran" : "wrong");
  } else {
    printf("tsc: absent\n");
  }
  return 0;
}
