/* libdeflate 1.22's x86 CRC-32 and Adler-32 code (lib/x86/crc32_pclmul_template.h,
   adler32_template.h), reduced. Clang 23 and GCC 14 compile it; bcc has no
   AVX-512, VPCLMULQDQ or AVX-VNNI intrinsics in its headers, so every call is
   an implicit declaration. Also zlib-ng 2.2's CMake checks
   (HAVE_AVX512_INTRIN, HAVE_AVX512VNNI_INTRIN, HAVE_VPCLMULQDQ_INTRIN) and
   xxHash 0.8.2's dispatch, which finds no <avx512fintrin.h> and dispatches to
   AVX2 where the reference dispatches to AVX-512.

   bcc --clang-mode -O2 -c avx512-intrinsics.c  */
#include <immintrin.h>

__attribute__((target("vpclmulqdq,avx2")))
__m256i fold_ymm(__m256i a, __m256i b) {
    return _mm256_clmulepi64_epi128(a, b, 0x00);
}

__attribute__((target("avx512bw,avx512vl")))
__m256i ternary(__m256i a, __m256i b, __m256i c) {
    return _mm256_ternarylogic_epi32(a, b, c, 0x96);
}

__attribute__((target("avxvnni")))
__m256i dot(__m256i sum, __m256i a, __m256i b) {
    return _mm256_dpbusd_avx_epi32(sum, a, b);
}

__attribute__((target("avx512f")))
__m512i add512(__m512i a, __m512i b) {
    return _mm512_add_epi32(a, b);
}
