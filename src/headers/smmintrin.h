/* smmintrin.h - SSE4.1 and SSE4.2 intrinsics for bcc.
 *
 * Written for bcc; part of bcc and under its licence. Plain C over GNU
 * vector operations, as in <xmmintrin.h>, except the intrinsics with an
 * immediate operand: each is a macro over the GCC/Clang builtin, as Clang's
 * are, which the compiler expands and checks the caller's features for.
 * Functions need SSE4.1, or SSE4.2 for the last ones, as in <pmmintrin.h>. */

#ifndef __SMMINTRIN_H
#define __SMMINTRIN_H

#if !defined(__i386__) && !defined(__x86_64__)
#error "This header is only meant to be used on x86 and x64 architecture"
#endif

#include <tmmintrin.h>

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__SSE4_1__)
#pragma GCC push_options
#pragma GCC target("sse4.1")
#pragma GCC pop_options
#endif
#if !defined(__clang__) && defined(__GNUC__) && !defined(__SSE4_2__)
#pragma GCC push_options
#pragma GCC target("sse4.2")
#pragma GCC pop_options
#endif

#define __BCC_SSE4_1 __BCC_TARGET("sse4.1")
#define __BCC_SSE4_2 __BCC_TARGET("sse4.2")
/* GCC's `_mm_extract_epi32`, `_mm_extract_epi64` and `_mm_extract_ps` are
 * functions of SSE4.1 when it optimizes, and otherwise macros over SSE2
 * builtins any function may use, as Clang's always are; its
 * `_mm_extract_epi8` is such a macro too when it doesn't optimize. */
#if !defined(__clang__) && defined(__GNUC__)
#ifdef __OPTIMIZE__
#define __BCC_EXTRACT_SSE4_1 1
#else
#define __BCC_EXTRACT_SSE2 1
#endif
#endif

/* Rounding */

#define _MM_FROUND_TO_NEAREST_INT 0x00
#define _MM_FROUND_TO_NEG_INF 0x01
#define _MM_FROUND_TO_POS_INF 0x02
#define _MM_FROUND_TO_ZERO 0x03
#define _MM_FROUND_CUR_DIRECTION 0x04
#define _MM_FROUND_RAISE_EXC 0x00
#define _MM_FROUND_NO_EXC 0x08
#define _MM_FROUND_NINT (_MM_FROUND_RAISE_EXC | _MM_FROUND_TO_NEAREST_INT)
#define _MM_FROUND_FLOOR (_MM_FROUND_RAISE_EXC | _MM_FROUND_TO_NEG_INF)
#define _MM_FROUND_CEIL (_MM_FROUND_RAISE_EXC | _MM_FROUND_TO_POS_INF)
#define _MM_FROUND_TRUNC (_MM_FROUND_RAISE_EXC | _MM_FROUND_TO_ZERO)
#define _MM_FROUND_RINT (_MM_FROUND_RAISE_EXC | _MM_FROUND_CUR_DIRECTION)
#define _MM_FROUND_NEARBYINT (_MM_FROUND_NO_EXC | _MM_FROUND_CUR_DIRECTION)

/* ROUNDPS and its kin, with the exceptions the immediate asks for. */
#define _mm_round_ps(X, M) ((__m128)__builtin_ia32_roundps((__v4sf)(__m128)(X), (M)))
#define _mm_round_ss(X, Y, M)                                                   \
  ((__m128)__builtin_ia32_roundss((__v4sf)(__m128)(X), (__v4sf)(__m128)(Y), (M)))
#define _mm_round_pd(X, M) ((__m128d)__builtin_ia32_roundpd((__v2df)(__m128d)(X), (M)))
#define _mm_round_sd(X, Y, M)                                                   \
  ((__m128d)__builtin_ia32_roundsd((__v2df)(__m128d)(X), (__v2df)(__m128d)(Y), (M)))
#define _mm_ceil_ps(X) _mm_round_ps((X), _MM_FROUND_CEIL)
#define _mm_ceil_pd(X) _mm_round_pd((X), _MM_FROUND_CEIL)
#define _mm_ceil_ss(X, Y) _mm_round_ss((X), (Y), _MM_FROUND_CEIL)
#define _mm_ceil_sd(X, Y) _mm_round_sd((X), (Y), _MM_FROUND_CEIL)
#define _mm_floor_ps(X) _mm_round_ps((X), _MM_FROUND_FLOOR)
#define _mm_floor_pd(X) _mm_round_pd((X), _MM_FROUND_FLOOR)
#define _mm_floor_ss(X, Y) _mm_round_ss((X), (Y), _MM_FROUND_FLOOR)
#define _mm_floor_sd(X, Y) _mm_round_sd((X), (Y), _MM_FROUND_FLOOR)

/* Blends: lane `i` from `V2` where bit `i` of `M`, or the top bit of the
 * mask's lane, is set. */

#define _mm_blend_pd(V1, V2, M)                                                 \
  ((__m128d)__builtin_ia32_blendpd((__v2df)(__m128d)(V1), (__v2df)(__m128d)(V2), (int)(M)))
#define _mm_blend_ps(V1, V2, M)                                                 \
  ((__m128)__builtin_ia32_blendps((__v4sf)(__m128)(V1), (__v4sf)(__m128)(V2), (int)(M)))
#define _mm_blend_epi16(V1, V2, M)                                              \
  ((__m128i)__builtin_ia32_pblendw128((__v8hi)(__m128i)(V1), (__v8hi)(__m128i)(V2), (int)(M)))
__BCC_SSE4_1 __m128d _mm_blendv_pd(__m128d __a, __m128d __b, __m128d __m) {
  return __bcc_select_pd((__v2di)__m < 0, __b, __a);
}
__BCC_SSE4_1 __m128 _mm_blendv_ps(__m128 __a, __m128 __b, __m128 __m) {
  return __bcc_select_ps((__v4si)__m < 0, __b, __a);
}
__BCC_SSE4_1 __m128i _mm_blendv_epi8(__m128i __a, __m128i __b, __m128i __m) {
  __v16qs __s = (__v16qs)__m < 0;
  return (__m128i)((__s & (__v16qs)__b) | (~__s & (__v16qs)__a));
}

/* Multiplication */

__BCC_SSE4_1 __m128i _mm_mullo_epi32(__m128i __a, __m128i __b) { return (__m128i)((__v4su)__a * (__v4su)__b); }
__BCC_SSE4_1 __m128i _mm_mul_epi32(__m128i __a, __m128i __b) {
  __v4si __x = (__v4si)__a, __y = (__v4si)__b;
  return (__m128i){(long long)__x[0] * __y[0], (long long)__x[2] * __y[2]};
}

/* Dot products: the products `M`'s high bits select, summed, stored in
 * the lanes its low bits select. */
#define _mm_dp_ps(X, Y, M) ((__m128)__builtin_ia32_dpps((__v4sf)(__m128)(X), (__v4sf)(__m128)(Y), (M)))
#define _mm_dp_pd(X, Y, M)                                                      \
  ((__m128d)__builtin_ia32_dppd((__v2df)(__m128d)(X), (__v2df)(__m128d)(Y), (M)))

/* Loads */

__BCC_SSE4_1 __m128i _mm_stream_load_si128(const void *__p) { return *(const __m128i *)__p; }

/* Minimum and maximum */

#define __BCC_MINMAX(name, type, op)                                            \
  __BCC_SSE4_1 __m128i name(__m128i __a, __m128i __b) {                            \
    type __x = (type)__a, __y = (type)__b;                                      \
    type __m = (type)(__x op __y);                                              \
    return (__m128i)((__m & __x) | (~__m & __y));                               \
  }
__BCC_MINMAX(_mm_min_epi8, __v16qs, <)
__BCC_MINMAX(_mm_max_epi8, __v16qs, >)
__BCC_MINMAX(_mm_min_epu16, __v8hu, <)
__BCC_MINMAX(_mm_max_epu16, __v8hu, >)
__BCC_MINMAX(_mm_min_epi32, __v4si, <)
__BCC_MINMAX(_mm_max_epi32, __v4si, >)
__BCC_MINMAX(_mm_min_epu32, __v4su, <)
__BCC_MINMAX(_mm_max_epu32, __v4su, >)

/* Insertion and extraction */

#define _mm_insert_ps(X, Y, N)                                                  \
  ((__m128)__builtin_ia32_insertps128((__v4sf)(__m128)(X), (__v4sf)(__m128)(Y), (N)))
#define _mm_insert_epi8(X, I, N)                                                \
  ((__m128i)__builtin_ia32_vec_set_v16qi((__v16qi)(__m128i)(X), (int)(I), (int)(N)))
#define _mm_insert_epi32(X, I, N)                                               \
  ((__m128i)__builtin_ia32_vec_set_v4si((__v4si)(__m128i)(X), (int)(I), (int)(N)))
#define _mm_insert_epi64(X, I, N)                                               \
  ((__m128i)__builtin_ia32_vec_set_v2di((__v2di)(__m128i)(X), (long long)(I), (int)(N)))
#define _MM_MK_INSERTPS_NDX(X, Y, Z) (((X) << 6) | ((Y) << 4) | (Z))
#define _MM_PICK_OUT_PS(X, N) _mm_insert_ps(_mm_setzero_ps(), (X), _MM_MK_INSERTPS_NDX((N), 0, 0x0e))

/* Lane `__n` of a vector, which any function may read; the macros check
 * the immediate with the builtin they stand for. */
__BCC_SSE int __bcc_extract_ps(__m128 __x, int __n) { return ((__v4si)__x)[__n & 3]; }
__BCC_SSE int __bcc_extract_epi8(__m128i __x, int __n) { return ((__v16qu)__x)[__n & 15]; }
__BCC_SSE int __bcc_extract_epi32(__m128i __x, int __n) { return ((__v4si)__x)[__n & 3]; }
__BCC_SSE long long __bcc_extract_epi64(__m128i __x, int __n) { return __x[__n & 1]; }
#ifdef __BCC_EXTRACT_SSE4_1
/* GCC's functions, named as the intrinsics, which GCC names refusing them. */
__BCC_SSE4_1 int (_mm_extract_ps)(__m128 __x, const int __n) { return __bcc_extract_ps(__x, __n); }
__BCC_SSE4_1 int (_mm_extract_epi32)(__m128i __x, const int __n) {
  return __bcc_extract_epi32(__x, __n);
}
__BCC_SSE4_1 long long (_mm_extract_epi64)(__m128i __x, const int __n) {
  return __bcc_extract_epi64(__x, __n);
}
#define __bcc_extract_ps_lane (_mm_extract_ps)
#define __bcc_extract_epi32_lane (_mm_extract_epi32)
#define __bcc_extract_epi64_lane (_mm_extract_epi64)
#else
#define __bcc_extract_ps_lane __bcc_extract_ps
#define __bcc_extract_epi32_lane __bcc_extract_epi32
#define __bcc_extract_epi64_lane __bcc_extract_epi64
#endif
#define _mm_extract_ps(X, N)                                                    \
  __BCC_IMMEDIATE(__builtin_ia32_vec_ext_v4sf((__v4sf)(__m128)(X), (int)(N)),   \
                  __bcc_extract_ps_lane((__m128)(X), (int)(N)))
#define _MM_EXTRACT_FLOAT(D, X, N)                                              \
  do {                                                                          \
    int __bcc_lane = __BCC_IMMEDIATE(__builtin_ia32_vec_ext_v4sf((__v4sf)(__m128)(X), (int)(N)), \
                                     __bcc_extract_ps((__m128)(X), (int)(N)));  \
    __builtin_memcpy(&(D), &__bcc_lane, sizeof(float));                         \
  } while (0)
#ifdef __BCC_EXTRACT_SSE2
#define _mm_extract_epi8(X, N)                                                  \
  __BCC_IMMEDIATE(__builtin_ia32_vec_ext_v16qi((__v16qi)(__m128i)(X), (int)(N)), \
                  __bcc_extract_epi8((__m128i)(X), (int)(N)))
#else
#define _mm_extract_epi8(X, N)                                                  \
  ((int)(unsigned char)__builtin_ia32_vec_ext_v16qi((__v16qi)(__m128i)(X), (int)(N)))
#endif
#define _mm_extract_epi32(X, N)                                                 \
  __BCC_IMMEDIATE(__builtin_ia32_vec_ext_v4si((__v4si)(__m128i)(X), (int)(N)),  \
                  __bcc_extract_epi32_lane((__m128i)(X), (int)(N)))
#define _mm_extract_epi64(X, N)                                                 \
  __BCC_IMMEDIATE(__builtin_ia32_vec_ext_v2di((__v2di)(__m128i)(X), (int)(N)),  \
                  __bcc_extract_epi64_lane((__m128i)(X), (int)(N)))

/* Tests */

__BCC_SSE4_1 int _mm_testz_si128(__m128i __m, __m128i __v) {
  __m128i __t = __m & __v;
  return (__t[0] | __t[1]) == 0;
}
__BCC_SSE4_1 int _mm_testc_si128(__m128i __m, __m128i __v) {
  __m128i __t = ~__m & __v;
  return (__t[0] | __t[1]) == 0;
}
__BCC_SSE4_1 int _mm_testnzc_si128(__m128i __m, __m128i __v) {
  return !_mm_testz_si128(__m, __v) && !_mm_testc_si128(__m, __v);
}
#define _mm_test_all_ones(V) _mm_testc_si128((V), _mm_set1_epi32(-1))
#define _mm_test_mix_ones_zeros(M, V) _mm_testnzc_si128((M), (V))
#define _mm_test_all_zeros(M, V) _mm_testz_si128((M), (V))

/* Comparison, packing and conversion */

__BCC_SSE4_1 __m128i _mm_cmpeq_epi64(__m128i __a, __m128i __b) { return (__m128i)(__a == __b); }
__BCC_SSE4_1 __m128i _mm_packus_epi32(__m128i __a, __m128i __b) {
  __v4si __x = (__v4si)__a, __y = (__v4si)__b;
  __v8hu __r;
  int __i;
  for (__i = 0; __i < 4; ++__i) {
    __r[__i] = (unsigned short)__BCC_CLAMP(__x[__i], 0, 65535);
    __r[__i + 4] = (unsigned short)__BCC_CLAMP(__y[__i], 0, 65535);
  }
  return (__m128i)__r;
}
/* The low lanes of `V` sign- or zero-extended to wider lanes. */
#define __BCC_EXTEND(name, from, to, lanes)                                     \
  __BCC_SSE4_1 __m128i name(__m128i __v) {                                         \
    from __x = (from)__v;                                                       \
    to __r;                                                                     \
    int __i;                                                                    \
    for (__i = 0; __i < (lanes); ++__i)                                         \
      __r[__i] = __x[__i];                                                      \
    return (__m128i)__r;                                                        \
  }
__BCC_EXTEND(_mm_cvtepi8_epi16, __v16qs, __v8hi, 8)
__BCC_EXTEND(_mm_cvtepi8_epi32, __v16qs, __v4si, 4)
__BCC_EXTEND(_mm_cvtepi8_epi64, __v16qs, __v2di, 2)
__BCC_EXTEND(_mm_cvtepi16_epi32, __v8hi, __v4si, 4)
__BCC_EXTEND(_mm_cvtepi16_epi64, __v8hi, __v2di, 2)
__BCC_EXTEND(_mm_cvtepi32_epi64, __v4si, __v2di, 2)
__BCC_EXTEND(_mm_cvtepu8_epi16, __v16qu, __v8hi, 8)
__BCC_EXTEND(_mm_cvtepu8_epi32, __v16qu, __v4si, 4)
__BCC_EXTEND(_mm_cvtepu8_epi64, __v16qu, __v2di, 2)
__BCC_EXTEND(_mm_cvtepu16_epi32, __v8hu, __v4si, 4)
__BCC_EXTEND(_mm_cvtepu16_epi64, __v8hu, __v2di, 2)
__BCC_EXTEND(_mm_cvtepu32_epi64, __v4su, __v2di, 2)

/* MPSADBW: eight sums of absolute differences of four bytes. */
#define _mm_mpsadbw_epu8(X, Y, M)                                               \
  ((__m128i)__builtin_ia32_mpsadbw128((__v16qi)(__m128i)(X), (__v16qi)(__m128i)(Y), (M)))
/* The smallest unsigned word and the lowest index holding it. */
__BCC_SSE4_1 __m128i _mm_minpos_epu16(__m128i __v) {
  __v8hu __x = (__v8hu)__v;
  int __at = 0, __i;
  for (__i = 1; __i < 8; ++__i)
    if (__x[__i] < __x[__at])
      __at = __i;
  return (__m128i)(__v8hu){__x[__at], (unsigned short)__at, 0, 0, 0, 0, 0, 0};
}

/* SSE4.2 */

#define _SIDD_UBYTE_OPS 0x00
#define _SIDD_UWORD_OPS 0x01
#define _SIDD_SBYTE_OPS 0x02
#define _SIDD_SWORD_OPS 0x03
#define _SIDD_CMP_EQUAL_ANY 0x00
#define _SIDD_CMP_RANGES 0x04
#define _SIDD_CMP_EQUAL_EACH 0x08
#define _SIDD_CMP_EQUAL_ORDERED 0x0c
#define _SIDD_POSITIVE_POLARITY 0x00
#define _SIDD_NEGATIVE_POLARITY 0x10
#define _SIDD_MASKED_POSITIVE_POLARITY 0x20
#define _SIDD_MASKED_NEGATIVE_POLARITY 0x30
#define _SIDD_LEAST_SIGNIFICANT 0x00
#define _SIDD_MOST_SIGNIFICANT 0x40
#define _SIDD_BIT_MASK 0x00
#define _SIDD_UNIT_MASK 0x40

/* The string comparisons of PCMPxSTRx. */
#define _mm_cmpistrm(A, B, M)                                                   \
  ((__m128i)__builtin_ia32_pcmpistrm128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpistri(A, B, M)                                                   \
  ((int)__builtin_ia32_pcmpistri128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpestrm(A, LA, B, LB, M)                                           \
  ((__m128i)__builtin_ia32_pcmpestrm128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                        (int)(LB), (int)(M)))
#define _mm_cmpestri(A, LA, B, LB, M)                                           \
  ((int)__builtin_ia32_pcmpestri128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                    (int)(LB), (int)(M)))
#define _mm_cmpistra(A, B, M)                                                   \
  ((int)__builtin_ia32_pcmpistria128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpistrc(A, B, M)                                                   \
  ((int)__builtin_ia32_pcmpistric128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpistro(A, B, M)                                                   \
  ((int)__builtin_ia32_pcmpistrio128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpistrs(A, B, M)                                                   \
  ((int)__builtin_ia32_pcmpistris128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpistrz(A, B, M)                                                   \
  ((int)__builtin_ia32_pcmpistriz128((__v16qi)(__m128i)(A), (__v16qi)(__m128i)(B), (int)(M)))
#define _mm_cmpestra(A, LA, B, LB, M)                                           \
  ((int)__builtin_ia32_pcmpestria128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                     (int)(LB), (int)(M)))
#define _mm_cmpestrc(A, LA, B, LB, M)                                           \
  ((int)__builtin_ia32_pcmpestric128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                     (int)(LB), (int)(M)))
#define _mm_cmpestro(A, LA, B, LB, M)                                           \
  ((int)__builtin_ia32_pcmpestrio128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                     (int)(LB), (int)(M)))
#define _mm_cmpestrs(A, LA, B, LB, M)                                           \
  ((int)__builtin_ia32_pcmpestris128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                     (int)(LB), (int)(M)))
#define _mm_cmpestrz(A, LA, B, LB, M)                                           \
  ((int)__builtin_ia32_pcmpestriz128((__v16qi)(__m128i)(A), (int)(LA), (__v16qi)(__m128i)(B), \
                                     (int)(LB), (int)(M)))

__BCC_SSE4_2 __m128i _mm_cmpgt_epi64(__m128i __a, __m128i __b) { return (__m128i)(__a > __b); }

#include <popcntintrin.h>

#include <crc32intrin.h>

#endif /* __SMMINTRIN_H */
