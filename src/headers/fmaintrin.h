/* fmaintrin.h - FMA intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2A, "VFMADD132PS/VFMADD213PS/VFMADD231PS" and their kin); part of
 * bcc and under its licence. Each lane is `a * b + c` rounded once, through
 * `__bcc_builtin_elementwise_fma` (Clang's elementwise fused multiply-add
 * under a spelling of bcc's own), which is the instruction where the
 * calling function has FMA (as it must, in GCC and Clang alike) and C's
 * `fma` elsewhere: `fmsub` negates `c`, `fnmadd` the product and `fnmsub`
 * both, as Clang's do; `fmaddsub` subtracts in the even lanes and adds in
 * the odd ones, `fmsubadd` the reverse, negating the addend's lanes first
 * so that each lane is one fused operation, as the instruction's; the `_ss`
 * and `_sd` forms compute lane 0 and keep `a`'s others. */

#if !defined(__IMMINTRIN_H) && !defined(__X86INTRIN_H)
#error "Never use <fmaintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __FMAINTRIN_H
#define __FMAINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__FMA__)
#pragma GCC push_options
#pragma GCC target("fma")
#pragma GCC pop_options
#endif

#define __BCC_FMA static __inline__ __attribute__((__always_inline__, __nodebug__, __target__("fma")))

__BCC_FMA __m128 _mm_fmadd_ps(__m128 __a, __m128 __b, __m128 __c) {
  return (__m128)__bcc_builtin_elementwise_fma((__v4sf)__a, (__v4sf)__b, (__v4sf)__c);
}

__BCC_FMA __m128d _mm_fmadd_pd(__m128d __a, __m128d __b, __m128d __c) {
  return (__m128d)__bcc_builtin_elementwise_fma((__v2df)__a, (__v2df)__b, (__v2df)__c);
}

__BCC_FMA __m256 _mm256_fmadd_ps(__m256 __a, __m256 __b, __m256 __c) {
  return (__m256)__bcc_builtin_elementwise_fma((__v8sf)__a, (__v8sf)__b, (__v8sf)__c);
}

__BCC_FMA __m256d _mm256_fmadd_pd(__m256d __a, __m256d __b, __m256d __c) {
  return (__m256d)__bcc_builtin_elementwise_fma((__v4df)__a, (__v4df)__b, (__v4df)__c);
}

__BCC_FMA __m128 _mm_fmadd_ss(__m128 __a, __m128 __b, __m128 __c) {
  __v4sf __r = (__v4sf)__a;
  __r[0] = __bcc_builtin_elementwise_fma(__r[0], ((__v4sf)__b)[0], ((__v4sf)__c)[0]);
  return (__m128)__r;
}

__BCC_FMA __m128d _mm_fmadd_sd(__m128d __a, __m128d __b, __m128d __c) {
  __v2df __r = (__v2df)__a;
  __r[0] = __bcc_builtin_elementwise_fma(__r[0], ((__v2df)__b)[0], ((__v2df)__c)[0]);
  return (__m128d)__r;
}

__BCC_FMA __m128 _mm_fmsub_ps(__m128 __a, __m128 __b, __m128 __c) {
  return (__m128)__bcc_builtin_elementwise_fma((__v4sf)__a, (__v4sf)__b, -(__v4sf)__c);
}

__BCC_FMA __m128d _mm_fmsub_pd(__m128d __a, __m128d __b, __m128d __c) {
  return (__m128d)__bcc_builtin_elementwise_fma((__v2df)__a, (__v2df)__b, -(__v2df)__c);
}

__BCC_FMA __m256 _mm256_fmsub_ps(__m256 __a, __m256 __b, __m256 __c) {
  return (__m256)__bcc_builtin_elementwise_fma((__v8sf)__a, (__v8sf)__b, -(__v8sf)__c);
}

__BCC_FMA __m256d _mm256_fmsub_pd(__m256d __a, __m256d __b, __m256d __c) {
  return (__m256d)__bcc_builtin_elementwise_fma((__v4df)__a, (__v4df)__b, -(__v4df)__c);
}

__BCC_FMA __m128 _mm_fmsub_ss(__m128 __a, __m128 __b, __m128 __c) {
  __v4sf __r = (__v4sf)__a;
  __r[0] = __bcc_builtin_elementwise_fma(__r[0], ((__v4sf)__b)[0], -((__v4sf)__c)[0]);
  return (__m128)__r;
}

__BCC_FMA __m128d _mm_fmsub_sd(__m128d __a, __m128d __b, __m128d __c) {
  __v2df __r = (__v2df)__a;
  __r[0] = __bcc_builtin_elementwise_fma(__r[0], ((__v2df)__b)[0], -((__v2df)__c)[0]);
  return (__m128d)__r;
}

__BCC_FMA __m128 _mm_fnmadd_ps(__m128 __a, __m128 __b, __m128 __c) {
  return (__m128)__bcc_builtin_elementwise_fma(-(__v4sf)__a, (__v4sf)__b, (__v4sf)__c);
}

__BCC_FMA __m128d _mm_fnmadd_pd(__m128d __a, __m128d __b, __m128d __c) {
  return (__m128d)__bcc_builtin_elementwise_fma(-(__v2df)__a, (__v2df)__b, (__v2df)__c);
}

__BCC_FMA __m256 _mm256_fnmadd_ps(__m256 __a, __m256 __b, __m256 __c) {
  return (__m256)__bcc_builtin_elementwise_fma(-(__v8sf)__a, (__v8sf)__b, (__v8sf)__c);
}

__BCC_FMA __m256d _mm256_fnmadd_pd(__m256d __a, __m256d __b, __m256d __c) {
  return (__m256d)__bcc_builtin_elementwise_fma(-(__v4df)__a, (__v4df)__b, (__v4df)__c);
}

__BCC_FMA __m128 _mm_fnmadd_ss(__m128 __a, __m128 __b, __m128 __c) {
  __v4sf __r = (__v4sf)__a;
  __r[0] = __bcc_builtin_elementwise_fma(-__r[0], ((__v4sf)__b)[0], ((__v4sf)__c)[0]);
  return (__m128)__r;
}

__BCC_FMA __m128d _mm_fnmadd_sd(__m128d __a, __m128d __b, __m128d __c) {
  __v2df __r = (__v2df)__a;
  __r[0] = __bcc_builtin_elementwise_fma(-__r[0], ((__v2df)__b)[0], ((__v2df)__c)[0]);
  return (__m128d)__r;
}

__BCC_FMA __m128 _mm_fnmsub_ps(__m128 __a, __m128 __b, __m128 __c) {
  return (__m128)__bcc_builtin_elementwise_fma(-(__v4sf)__a, (__v4sf)__b, -(__v4sf)__c);
}

__BCC_FMA __m128d _mm_fnmsub_pd(__m128d __a, __m128d __b, __m128d __c) {
  return (__m128d)__bcc_builtin_elementwise_fma(-(__v2df)__a, (__v2df)__b, -(__v2df)__c);
}

__BCC_FMA __m256 _mm256_fnmsub_ps(__m256 __a, __m256 __b, __m256 __c) {
  return (__m256)__bcc_builtin_elementwise_fma(-(__v8sf)__a, (__v8sf)__b, -(__v8sf)__c);
}

__BCC_FMA __m256d _mm256_fnmsub_pd(__m256d __a, __m256d __b, __m256d __c) {
  return (__m256d)__bcc_builtin_elementwise_fma(-(__v4df)__a, (__v4df)__b, -(__v4df)__c);
}

__BCC_FMA __m128 _mm_fnmsub_ss(__m128 __a, __m128 __b, __m128 __c) {
  __v4sf __r = (__v4sf)__a;
  __r[0] = __bcc_builtin_elementwise_fma(-__r[0], ((__v4sf)__b)[0], -((__v4sf)__c)[0]);
  return (__m128)__r;
}

__BCC_FMA __m128d _mm_fnmsub_sd(__m128d __a, __m128d __b, __m128d __c) {
  __v2df __r = (__v2df)__a;
  __r[0] = __bcc_builtin_elementwise_fma(-__r[0], ((__v2df)__b)[0], -((__v2df)__c)[0]);
  return (__m128d)__r;
}

__BCC_FMA __m128 _mm_fmaddsub_ps(__m128 __a, __m128 __b, __m128 __c) {
  __v4sf __addend = (__v4sf)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 0)
      __addend[__i] = -__addend[__i];
  return (__m128)__bcc_builtin_elementwise_fma((__v4sf)__a, (__v4sf)__b, __addend);
}

__BCC_FMA __m128d _mm_fmaddsub_pd(__m128d __a, __m128d __b, __m128d __c) {
  __v2df __addend = (__v2df)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 0)
      __addend[__i] = -__addend[__i];
  return (__m128d)__bcc_builtin_elementwise_fma((__v2df)__a, (__v2df)__b, __addend);
}

__BCC_FMA __m256 _mm256_fmaddsub_ps(__m256 __a, __m256 __b, __m256 __c) {
  __v8sf __addend = (__v8sf)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 0)
      __addend[__i] = -__addend[__i];
  return (__m256)__bcc_builtin_elementwise_fma((__v8sf)__a, (__v8sf)__b, __addend);
}

__BCC_FMA __m256d _mm256_fmaddsub_pd(__m256d __a, __m256d __b, __m256d __c) {
  __v4df __addend = (__v4df)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 0)
      __addend[__i] = -__addend[__i];
  return (__m256d)__bcc_builtin_elementwise_fma((__v4df)__a, (__v4df)__b, __addend);
}

__BCC_FMA __m128 _mm_fmsubadd_ps(__m128 __a, __m128 __b, __m128 __c) {
  __v4sf __addend = (__v4sf)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 1)
      __addend[__i] = -__addend[__i];
  return (__m128)__bcc_builtin_elementwise_fma((__v4sf)__a, (__v4sf)__b, __addend);
}

__BCC_FMA __m128d _mm_fmsubadd_pd(__m128d __a, __m128d __b, __m128d __c) {
  __v2df __addend = (__v2df)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 1)
      __addend[__i] = -__addend[__i];
  return (__m128d)__bcc_builtin_elementwise_fma((__v2df)__a, (__v2df)__b, __addend);
}

__BCC_FMA __m256 _mm256_fmsubadd_ps(__m256 __a, __m256 __b, __m256 __c) {
  __v8sf __addend = (__v8sf)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 1)
      __addend[__i] = -__addend[__i];
  return (__m256)__bcc_builtin_elementwise_fma((__v8sf)__a, (__v8sf)__b, __addend);
}

__BCC_FMA __m256d _mm256_fmsubadd_pd(__m256d __a, __m256d __b, __m256d __c) {
  __v4df __addend = (__v4df)__c;
  int __i;
  for (__i = 0; __i < (int)(sizeof(__addend) / sizeof(__addend[0])); ++__i)
    if ((__i & 1) == 1)
      __addend[__i] = -__addend[__i];
  return (__m256d)__bcc_builtin_elementwise_fma((__v4df)__a, (__v4df)__b, __addend);
}

#undef __BCC_FMA

#endif /* __FMAINTRIN_H */
