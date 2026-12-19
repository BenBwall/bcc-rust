/*===---- bmi2intrin.h - BMI2 intrinsics -----------------------------------===
 *
 * Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
 * See https://llvm.org/LICENSE.txt for license information.
 * SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
 *
 *===-----------------------------------------------------------------------===
 */

/* bcc's BMI2 intrinsics, in plain C that is exact for every operand: BZHI
   keeps every bit when bits 7:0 of its index reach the operand's width,
   and PDEP and PEXT take any mask. Every function needs BMI2 under both
   compilers. GCC declares `_mulx_u32` only for 32-bit targets, and the
   header in <x86gprintrin.h>, which its <immintrin.h> includes; Clang
   declares both MULX forms, in <immintrin.h>. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <bmi2intrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __BMI2INTRIN_H
#define __BMI2INTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__BMI2__)
#pragma GCC push_options
#pragma GCC target("bmi2")
#pragma GCC pop_options
#endif

#define __DEFAULT_FN_ATTRS                                                     \
  __attribute__((__always_inline__, __nodebug__, __target__("bmi2")))

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_bzhi_u32(unsigned int __X, unsigned int __Y) {
  unsigned int __index = __Y & 0xff;
  return __index < 32 ? __X & ((1u << __index) - 1) : __X;
}

/* Deposits the low bits of `__X` at the set bits of the mask `__Y`, lowest
   first. */
static __inline__ unsigned int __DEFAULT_FN_ATTRS
_pdep_u32(unsigned int __X, unsigned int __Y) {
  unsigned int __result = 0, __bit;
  for (__bit = 1; __Y; __bit += __bit, __Y &= __Y - 1)
    if (__X & __bit)
      __result |= __Y & -__Y;
  return __result;
}

/* Gathers the bits of `__X` at the set bits of the mask `__Y` into the low
   bits of the result, lowest first. */
static __inline__ unsigned int __DEFAULT_FN_ATTRS
_pext_u32(unsigned int __X, unsigned int __Y) {
  unsigned int __result = 0, __bit;
  for (__bit = 1; __Y; __bit += __bit, __Y &= __Y - 1)
    if (__X & __Y & -__Y)
      __result |= __bit;
  return __result;
}

#if !defined(__x86_64__) || !defined(__GNUC__) || defined(__clang__)
static __inline__ unsigned int __DEFAULT_FN_ATTRS
_mulx_u32(unsigned int __X, unsigned int __Y, unsigned int *__P) {
  unsigned long long __res = (unsigned long long) __X * __Y;
  *__P = (unsigned int)(__res >> 32);
  return (unsigned int)__res;
}
#endif

#ifdef __x86_64__
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_bzhi_u64(unsigned long long __X, unsigned long long __Y) {
  unsigned int __index = (unsigned int)(__Y & 0xff);
  return __index < 64 ? __X & ((1ull << __index) - 1) : __X;
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_pdep_u64(unsigned long long __X, unsigned long long __Y) {
  unsigned long long __result = 0, __bit;
  for (__bit = 1; __Y; __bit += __bit, __Y &= __Y - 1)
    if (__X & __bit)
      __result |= __Y & -__Y;
  return __result;
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_pext_u64(unsigned long long __X, unsigned long long __Y) {
  unsigned long long __result = 0, __bit;
  for (__bit = 1; __Y; __bit += __bit, __Y &= __Y - 1)
    if (__X & __Y & -__Y)
      __result |= __bit;
  return __result;
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_mulx_u64(unsigned long long __X, unsigned long long __Y,
          unsigned long long *__P) {
  unsigned __int128 __res = (unsigned __int128) __X * __Y;
  *__P = (unsigned long long) (__res >> 64);
  return (unsigned long long) __res;
}
#endif /* __x86_64__ */

#undef __DEFAULT_FN_ATTRS

#endif /* __BMI2INTRIN_H */
