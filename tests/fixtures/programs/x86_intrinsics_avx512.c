/* The AVX-512, VPCLMULQDQ, VAES, VNNI and AVX-VNNI intrinsics real projects
 * use (docs/design/avx512.md, "Measured use"), with their masked forms,
 * called from functions whose `target` attribute enables them, as
 * libdeflate, zlib-ng and xxHash call them. Prints each result's bytes. A
 * processor without the features prints "skip"; `ALWAYS_FAST` runs the
 * intrinsics unasked, for the interpreter, whose modeled processor reports
 * none of them. `NO_GUARD` leaves out the masked accesses next to an
 * unmapped page. */
#include <immintrin.h>
#include <stdio.h>
#include <string.h>
#ifndef NO_GUARD
#include <sys/mman.h>
#endif

#define F512 __attribute__((target("avx512f,avx512bw,avx512vl,avx512vnni,avx512vpopcntdq")))
#define FCLMUL __attribute__((target("avx512f,vpclmulqdq")))
/* AES too: GCC's VAES does not imply it, and bcc's VAES intrinsics are AES rounds. */
#define FAES __attribute__((target("avx512f,vaes,aes")))
#define FVNNI __attribute__((target("avxvnni")))

static unsigned char in[512] __attribute__((aligned(64)));

static void dump(const char *name, const void *p, unsigned n) {
  const unsigned char *b = p;
  printf("%s:", name);
  for (unsigned i = 0; i < n; i++) printf("%02x", b[i]);
  printf("\n");
}

#define SHOW(name, v) do { __typeof__(v) shown = (v); dump(name, &shown, sizeof shown); } while (0)

F512 static void foundation(void) {
  __m512i a = _mm512_loadu_si512(in + 1), b = _mm512_load_si512(in + 64), c = _mm512_loadu_si512(in + 130);
  SHOW("xor", _mm512_xor_si512(a, b));
  SHOW("add_epi32", _mm512_add_epi32(a, b));
  SHOW("add_epi64", _mm512_add_epi64(a, b));
  SHOW("mask_sub_epi64", _mm512_mask_sub_epi64(a, 0x5a, b, c));
  SHOW("maskz_add_epi32", _mm512_maskz_add_epi32(0xa5c3, a, b));
  SHOW("permutex_epi64", _mm512_permutex_epi64(a, 0x4e));
  SHOW("permutexvar_epi64", _mm512_permutexvar_epi64(b, a));
  SHOW("permutexvar_epi32", _mm512_permutexvar_epi32(c, a));
  SHOW("ternarylogic_96", _mm512_ternarylogic_epi32(a, b, c, 0x96));
  SHOW("ternarylogic_e8", _mm512_ternarylogic_epi32(a, b, c, 0xe8));
  SHOW("mask_ternarylogic", _mm512_mask_ternarylogic_epi64(a, 0x3c, b, c, 0x1e));
  SHOW("extracti64x4", _mm512_extracti64x4_epi64(a, 1));
  SHOW("extracti32x4", _mm512_extracti32x4_epi32(a, 2));
  SHOW("maskz_extracti32x4", _mm512_maskz_extracti32x4_epi32(0x9, a, 3));
  SHOW("maskz_extracti64x4", _mm512_maskz_extracti64x4_epi64(0x6, a, 0));
  SHOW("inserti32x4", _mm512_inserti32x4(a, _mm512_castsi512_si128(b), 2));
  SHOW("inserti64x4", _mm512_inserti64x4(a, _mm512_castsi512_si256(b), 1));
  SHOW("zextsi128", _mm512_zextsi128_si512(_mm512_castsi512_si128(c)));
  SHOW("mul_epu32", _mm512_mul_epu32(a, b));
  SHOW("mullo_epi32", _mm512_mullo_epi32(a, b));
  SHOW("srli_epi64", _mm512_srli_epi64(a, 7));
  SHOW("slli_epi32", _mm512_slli_epi32(a, 31));
  SHOW("slli_epi64", _mm512_slli_epi64(a, 64));
  SHOW("ror_epi64", _mm512_ror_epi64(a, 19));
  SHOW("shuffle_epi32", _mm512_shuffle_epi32(a, _MM_PERM_BADC));
  SHOW("shuffle_i64x2", _mm512_shuffle_i64x2(a, b, 0xb1));
  SHOW("set1_epi8", _mm512_set1_epi8(-3));
  SHOW("set1_epi16", _mm512_set1_epi16(0x1234));
  SHOW("set1_epi64", _mm512_set1_epi64(-2));
  SHOW("set4_epi32", _mm512_set4_epi32(1, 2, 3, 4));
  SHOW("setr_epi64", _mm512_setr_epi64(1, 2, 3, 4, 5, 6, 7, 8));
  SHOW("set_epi32", _mm512_set_epi32(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16));
  SHOW("cmpgt_epi32_mask", _mm512_cmpgt_epi32_mask(a, b));
  SHOW("cmp_epu64_mask", _mm512_cmp_epu64_mask(a, b, _MM_CMPINT_LE));
  SHOW("kortestz", _mm512_kortestz(_mm512_cmpeq_epi32_mask(a, a), 0));
  SHOW("reduce_add_epi32", _mm512_reduce_add_epi32(a));
  SHOW("reduce_max_epu64", _mm512_reduce_max_epu64(a));
  SHOW("popcnt_epi64", _mm512_popcnt_epi64(a));
  SHOW("mask_blend_epi32", _mm512_mask_blend_epi32(0x1234, a, b));
  __m512 f = _mm512_loadu_ps(in + 200), g = _mm512_set1_ps(1.5f);
  SHOW("add_ps", _mm512_add_ps(f, g));
  SHOW("fmadd_ps", _mm512_fmadd_ps(g, g, _mm512_set1_ps(-0.25f)));
  SHOW("cmp_ps_mask", _mm512_cmp_ps_mask(g, _mm512_cvtepi32_ps(_mm512_set1_epi32(2)), _CMP_LT_OQ));
  SHOW("cvtps_epi32", _mm512_cvtps_epi32(_mm512_set1_ps(2.5f)));
  __m512i stored = _mm512_setzero_si512();
  _mm512_storeu_si512((char *)&stored, a);
  SHOW("storeu", stored);
}

F512 static void bytes_and_words(void) {
  __m512i a = _mm512_loadu_si512(in + 3), b = _mm512_loadu_si512(in + 77);
  SHOW("sad_epu8", _mm512_sad_epu8(a, b));
  SHOW("maddubs_epi16", _mm512_maddubs_epi16(a, b));
  SHOW("maskz_maddubs_epi16", _mm512_maskz_maddubs_epi16(0xf0f0f0f0u, a, b));
  SHOW("madd_epi16", _mm512_madd_epi16(a, b));
  SHOW("add_epi8", _mm512_add_epi8(a, b));
  SHOW("add_epi16", _mm512_add_epi16(a, b));
  SHOW("unpacklo_epi8", _mm512_unpacklo_epi8(a, b));
  SHOW("unpackhi_epi8", _mm512_unpackhi_epi8(a, b));
  SHOW("maskz_set1_epi16", _mm512_maskz_set1_epi16(0x80018001u, 7));
  SHOW("maskz_loadu_epi8", _mm512_maskz_loadu_epi8(0x00ff00ff00ff0f0full, in + 5));
  SHOW("cmpeq_epi8_mask", _mm512_cmpeq_epi8_mask(a, _mm512_set1_epi8(in[3])));
  unsigned char out[64];
  memset(out, 0xee, sizeof out);
  _mm512_mask_storeu_epi8(out, 0x8000000000000001ull, a);
  dump("mask_storeu_epi8", out, sizeof out);
  __m256i y = _mm256_maskz_loadu_epi8(0x0f0f0f0fu, in + 9);
  SHOW("mm256_maskz_loadu_epi8", y);
  SHOW("mm_maskz_loadu_epi8", _mm_maskz_loadu_epi8(0x8421, in + 11));
  memset(out, 0xee, sizeof out);
  _mm256_mask_storeu_epi8(out, 0x80000001u, y);
  dump("mm256_mask_storeu_epi8", out, 32);
  SHOW("mm256_ternarylogic", _mm256_ternarylogic_epi32(y, _mm256_set1_epi32(0x0f0f0f0f), _mm256_set1_epi32(0x33333333), 0xca));
  SHOW("dpbusd_epi32", _mm512_dpbusd_epi32(a, b, _mm512_loadu_si512(in + 140)));
  SHOW("mm256_dpbusd_epi32", _mm256_dpbusd_epi32(y, y, _mm256_set1_epi8(-128)));
  SHOW("mm256_dpbusds_epi32", _mm256_dpbusds_epi32(_mm256_set1_epi32(0x7fffff00), _mm256_set1_epi8(-1), _mm256_set1_epi8(127)));
  SHOW("mm_dpbusd_epi32", _mm_dpbusd_epi32(_mm_set1_epi32(5), _mm256_castsi256_si128(y), _mm_set1_epi8(3)));
}

FCLMUL static void carry_less(void) {
  __m512i a = _mm512_loadu_si512(in + 17), b = _mm512_loadu_si512(in + 90);
  SHOW("clmul512_00", _mm512_clmulepi64_epi128(a, b, 0x00));
  SHOW("clmul512_11", _mm512_clmulepi64_epi128(a, b, 0x11));
  SHOW("clmul256_10", _mm256_clmulepi64_epi128(_mm512_castsi512_si256(a), _mm512_castsi512_si256(b), 0x10));
}

FAES static void rounds(void) {
  __m512i a = _mm512_loadu_si512(in + 33), b = _mm512_loadu_si512(in + 99);
  SHOW("aesenc512", _mm512_aesenc_epi128(a, b));
  SHOW("aesdeclast512", _mm512_aesdeclast_epi128(a, b));
  SHOW("aesenclast256", _mm256_aesenclast_epi128(_mm512_castsi512_si256(a), _mm512_castsi512_si256(b)));
}

FVNNI static void avx_vnni(void) {
  __m256i a = _mm256_loadu_si256((const void *)(in + 41)), b = _mm256_loadu_si256((const void *)(in + 7));
  SHOW("dpbusd_avx", _mm256_dpbusd_avx_epi32(a, a, b));
  SHOW("mm_dpbusd_avx", _mm_dpbusd_avx_epi32(_mm256_castsi256_si128(a), _mm256_castsi256_si128(b), _mm256_castsi256_si128(a)));
}

#ifndef NO_GUARD
/* A masked load or store reads and writes no element its mask leaves out:
 * the bytes before an unmapped page, with the mask ending there. */
F512 static void fault_suppression(void) {
  long page = 4096;
  unsigned char *p = mmap(0, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  if (p == MAP_FAILED || mprotect(p + page, page, PROT_NONE) != 0) {
    puts("guard:unavailable");
    return;
  }
  unsigned char *end = p + page - 10;
  memset(p, 0x5a, page);
  SHOW("guard_load", _mm512_maskz_loadu_epi8(0x3ff, end));
  _mm512_mask_storeu_epi8(end, 0x2ff, _mm512_set1_epi8(1));
  dump("guard_store", end, 10);
  SHOW("guard_load32", _mm512_mask_loadu_epi32(_mm512_set1_epi32(-1), 0x3, end - 6));
  munmap(p, 2 * page);
}
#endif

int main(void) {
#ifndef ALWAYS_FAST
  __builtin_cpu_init();
  if (!__builtin_cpu_supports("avx512f") || !__builtin_cpu_supports("avx512bw") ||
      !__builtin_cpu_supports("avx512vl") || !__builtin_cpu_supports("avx512vnni") ||
      !__builtin_cpu_supports("avx512vpopcntdq") || !__builtin_cpu_supports("vpclmulqdq") ||
      !__builtin_cpu_supports("vaes") || !__builtin_cpu_supports("avxvnni")) {
    puts("skip");
    return 0;
  }
#endif
  for (unsigned i = 0; i < sizeof in; i++) in[i] = (unsigned char)(i * 151u + (i >> 3) * 29u + 7u);
  foundation();
  bytes_and_words();
  carry_less();
  rounds();
  avx_vnni();
#ifndef NO_GUARD
  fault_suppression();
#endif
  return 0;
}
