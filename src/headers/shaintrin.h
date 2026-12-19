/* shaintrin.h - SHA intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2B, "SHA1RNDS4", "SHA1NEXTE", "SHA1MSG1", "SHA1MSG2", "SHA256RNDS2",
 * "SHA256MSG1", "SHA256MSG2"); part of bcc and under its licence. Plain C
 * over the four 32-bit lanes, lane 3 holding the first word (A, W0), so it
 * runs on every back end; LLVM does not select the instructions from it.
 * Each needs SHA in the calling function, as in GCC and Clang, and
 * `_mm_sha1rnds4_epu32`'s function selector is an immediate from 0 to 3,
 * checked through its builtin. */

#if !defined(__IMMINTRIN_H)
#error "Never use <shaintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __SHAINTRIN_H
#define __SHAINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__SHA__)
#pragma GCC push_options
#pragma GCC target("sha")
#pragma GCC pop_options
#endif

#define __BCC_SHA static __inline__ __attribute__((__always_inline__, __nodebug__, __target__("sha")))

typedef unsigned int __bcc_v4su __attribute__((__vector_size__(16)));

__BCC_SHA unsigned int __bcc_sha_rol(unsigned int __x, int __n) {
  return __x << __n | __x >> (32 - __n);
}

__BCC_SHA unsigned int __bcc_sha_ror(unsigned int __x, int __n) {
  return __x >> __n | __x << (32 - __n);
}

/* SHA-1's round function and constant for each group of twenty rounds
   (FIPS 180-4, §4.1.1 and §4.2.1). */
__BCC_SHA unsigned int __bcc_sha1_f(int __f, unsigned int __b, unsigned int __c,
                                    unsigned int __d) {
  if (__f == 0)
    return (__b & __c) ^ (~__b & __d);
  if (__f == 2)
    return (__b & __c) ^ (__b & __d) ^ (__c & __d);
  return __b ^ __c ^ __d;
}

__BCC_SHA __m128i __bcc_sha1rnds4(__m128i __x, __m128i __y, int __f) {
  static const unsigned int __k[4] = {0x5A827999u, 0x6ED9EBA1u, 0x8F1BBCDCu, 0xCA62C1D6u};
  __bcc_v4su __s = (__bcc_v4su)__x, __w = (__bcc_v4su)__y;
  unsigned int __a = __s[3], __b = __s[2], __c = __s[1], __d = __s[0], __e = 0, __t;
  int __i;
  for (__i = 0; __i < 4; ++__i) {
    /* The first word already holds E (SHA1NEXTE). */
    __t = __bcc_sha1_f(__f, __b, __c, __d) + __bcc_sha_rol(__a, 5) + __w[3 - __i] + __e + __k[__f];
    __e = __d;
    __d = __c;
    __c = __bcc_sha_rol(__b, 30);
    __b = __a;
    __a = __t;
  }
  return (__m128i)(__bcc_v4su){__d, __c, __b, __a};
}

#define _mm_sha1rnds4_epu32(V1, V2, M)                                         \
  ((void)sizeof(__bcc_builtin_ia32_sha1rnds4((__v4si)(__m128i)(V1), (__v4si)(__m128i)(V2), (M))), \
   __bcc_sha1rnds4((__m128i)(V1), (__m128i)(V2), (M) & 3))

__BCC_SHA __m128i _mm_sha1nexte_epu32(__m128i __x, __m128i __y) {
  __bcc_v4su __r = (__bcc_v4su)__y;
  __r[3] += __bcc_sha_rol(((__bcc_v4su)__x)[3], 30);
  return (__m128i)__r;
}

__BCC_SHA __m128i _mm_sha1msg1_epu32(__m128i __x, __m128i __y) {
  __bcc_v4su __s = (__bcc_v4su)__x, __t = (__bcc_v4su)__y;
  return (__m128i)(__bcc_v4su){__s[0] ^ __t[2], __s[1] ^ __t[3], __s[2] ^ __s[0],
                               __s[3] ^ __s[1]};
}

__BCC_SHA __m128i _mm_sha1msg2_epu32(__m128i __x, __m128i __y) {
  __bcc_v4su __s = (__bcc_v4su)__x, __t = (__bcc_v4su)__y;
  unsigned int __w16 = __bcc_sha_rol(__s[3] ^ __t[2], 1);
  unsigned int __w17 = __bcc_sha_rol(__s[2] ^ __t[1], 1);
  unsigned int __w18 = __bcc_sha_rol(__s[1] ^ __t[0], 1);
  unsigned int __w19 = __bcc_sha_rol(__s[0] ^ __w16, 1);
  return (__m128i)(__bcc_v4su){__w19, __w18, __w17, __w16};
}

/* SHA-256's functions (FIPS 180-4, §4.1.2). */
__BCC_SHA unsigned int __bcc_sha256_sigma0(unsigned int __x) {
  return __bcc_sha_ror(__x, 7) ^ __bcc_sha_ror(__x, 18) ^ (__x >> 3);
}

__BCC_SHA unsigned int __bcc_sha256_sigma1(unsigned int __x) {
  return __bcc_sha_ror(__x, 17) ^ __bcc_sha_ror(__x, 19) ^ (__x >> 10);
}

__BCC_SHA __m128i _mm_sha256rnds2_epu32(__m128i __x, __m128i __y, __m128i __k) {
  __bcc_v4su __s = (__bcc_v4su)__x, __t = (__bcc_v4su)__y, __wk = (__bcc_v4su)__k;
  unsigned int __a = __t[3], __b = __t[2], __c = __s[3], __d = __s[2];
  unsigned int __e = __t[1], __f = __t[0], __g = __s[1], __h = __s[0];
  int __i;
  for (__i = 0; __i < 2; ++__i) {
    unsigned int __ch = (__e & __f) ^ (~__e & __g);
    unsigned int __maj = (__a & __b) ^ (__a & __c) ^ (__b & __c);
    unsigned int __s1 = __bcc_sha_ror(__e, 6) ^ __bcc_sha_ror(__e, 11) ^ __bcc_sha_ror(__e, 25);
    unsigned int __s0 = __bcc_sha_ror(__a, 2) ^ __bcc_sha_ror(__a, 13) ^ __bcc_sha_ror(__a, 22);
    unsigned int __t1 = __ch + __s1 + __wk[__i] + __h;
    __h = __g;
    __g = __f;
    __f = __e;
    __e = __t1 + __d;
    __d = __c;
    __c = __b;
    __b = __a;
    __a = __t1 + __maj + __s0;
  }
  return (__m128i)(__bcc_v4su){__f, __e, __b, __a};
}

__BCC_SHA __m128i _mm_sha256msg1_epu32(__m128i __x, __m128i __y) {
  __bcc_v4su __s = (__bcc_v4su)__x, __t = (__bcc_v4su)__y;
  return (__m128i)(__bcc_v4su){__s[0] + __bcc_sha256_sigma0(__s[1]),
                               __s[1] + __bcc_sha256_sigma0(__s[2]),
                               __s[2] + __bcc_sha256_sigma0(__s[3]),
                               __s[3] + __bcc_sha256_sigma0(__t[0])};
}

__BCC_SHA __m128i _mm_sha256msg2_epu32(__m128i __x, __m128i __y) {
  __bcc_v4su __s = (__bcc_v4su)__x, __t = (__bcc_v4su)__y;
  unsigned int __w16 = __s[0] + __bcc_sha256_sigma1(__t[2]);
  unsigned int __w17 = __s[1] + __bcc_sha256_sigma1(__t[3]);
  unsigned int __w18 = __s[2] + __bcc_sha256_sigma1(__w16);
  unsigned int __w19 = __s[3] + __bcc_sha256_sigma1(__w17);
  return (__m128i)(__bcc_v4su){__w16, __w17, __w18, __w19};
}

#undef __BCC_SHA

#endif /* __SHAINTRIN_H */
