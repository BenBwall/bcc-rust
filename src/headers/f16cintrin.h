/* f16cintrin.h - F16C intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2A, "VCVTPH2PS"; Vol. 2C, "VCVTPS2PH"); part of bcc and under its
 * licence. Each is the instruction (through `__builtin_ia32_vcvtps2ph` and
 * bcc's own spelling of the widening), so MXCSR's rounding mode, DAZ and
 * exception flags apply as on the processor; bcc's interpreter computes
 * the conversions exactly, in the modes it models. Each needs F16C in the
 * calling function, as in GCC and Clang, and the rounding immediate is
 * checked as Clang checks it. */

#if !defined(__IMMINTRIN_H) && !defined(__X86INTRIN_H)
#error "Never use <f16cintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __F16CINTRIN_H
#define __F16CINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__F16C__)
#pragma GCC push_options
#pragma GCC target("f16c")
#pragma GCC pop_options
#endif

#define __BCC_F16C static __inline__ __attribute__((__always_inline__, __nodebug__, __target__("f16c")))

__BCC_F16C float _cvtsh_ss(unsigned short __a) {
  __v8hi __h = {(short)__a, 0, 0, 0, 0, 0, 0, 0};
  return __bcc_builtin_ia32_vcvtph2ps(__h)[0];
}

__BCC_F16C __m128 _mm_cvtph_ps(__m128i __a) {
  return (__m128)__bcc_builtin_ia32_vcvtph2ps((__v8hi)__a);
}

__BCC_F16C __m256 _mm256_cvtph_ps(__m128i __a) {
  return (__m256)__bcc_builtin_ia32_vcvtph2ps256((__v8hi)__a);
}

#define _cvtss_sh(a, imm)                                                      \
  ((unsigned short)(((__v8hi)__builtin_ia32_vcvtps2ph((__v4sf){(a), 0, 0, 0}, (imm)))[0]))
#define _mm_cvtps_ph(a, imm)                                                   \
  ((__m128i)__builtin_ia32_vcvtps2ph((__v4sf)(__m128)(a), (imm)))
#define _mm256_cvtps_ph(a, imm)                                                \
  ((__m128i)__builtin_ia32_vcvtps2ph256((__v8sf)(__m256)(a), (imm)))

#undef __BCC_F16C

#endif /* __F16CINTRIN_H */
