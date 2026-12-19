/*===---- bmiintrin.h - BMI intrinsics -------------------------------------===
 *
 * Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
 * See https://llvm.org/LICENSE.txt for license information.
 * SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
 *
 *===-----------------------------------------------------------------------===
 */

/* bcc's BMI intrinsics, in plain C that is exact for every operand: TZCNT
   of zero is the operand's width, and BEXTR's start and length fields
   (bits 7:0 and 15:8 of its control) may exceed it. Each compiler's form:
   Clang's lets every caller count trailing zeros, as TZCNT runs as BSF on
   processors without BMI, and gives its other names as macros; GCC's needs
   BMI for every function, has no `_bextr2_*` or `_mm_tzcnt_*`, and gives
   each name its own function. GCC declares them in <x86gprintrin.h>, which
   its <immintrin.h> includes; Clang in <immintrin.h>. */

#if !defined(__X86INTRIN_H) && !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <bmiintrin.h> directly; include <x86intrin.h> instead."
#endif

#ifndef __BMIINTRIN_H
#define __BMIINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__BMI__)
#pragma GCC push_options
#pragma GCC target("bmi")
#pragma GCC pop_options
#endif

#define __DEFAULT_FN_ATTRS                                                     \
  __attribute__((__always_inline__, __nodebug__, __target__("bmi")))
#if defined(__GNUC__) && !defined(__clang__)
#define __RELAXED_FN_ATTRS __DEFAULT_FN_ATTRS
#else
#define __RELAXED_FN_ATTRS __attribute__((__always_inline__, __nodebug__))
#endif

static __inline__ unsigned short __RELAXED_FN_ATTRS
__tzcnt_u16(unsigned short __X) {
  return __X ? (unsigned short)__builtin_ctz(__X) : 16;
}

static __inline__ unsigned int __RELAXED_FN_ATTRS
__tzcnt_u32(unsigned int __X) {
  return __X ? (unsigned int)__builtin_ctz(__X) : 32;
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
__andn_u32(unsigned int __X, unsigned int __Y) {
  return ~__X & __Y;
}

/* AMD-specified, double-leading-underscore version of BEXTR: bits 7:0 of
   the control are the first bit, 15:8 the count. */
static __inline__ unsigned int __DEFAULT_FN_ATTRS
__bextr_u32(unsigned int __X, unsigned int __Y) {
  unsigned int __start = __Y & 0xff, __count = (__Y >> 8) & 0xff;
  __X = __start < 32 ? __X >> __start : 0;
  return __count < 32 ? __X & ((1u << __count) - 1) : __X;
}

/* Intel-specified, single-leading-underscore version of BEXTR */
static __inline__ unsigned int __DEFAULT_FN_ATTRS
_bextr_u32(unsigned int __X, unsigned int __Y, unsigned int __Z) {
  return __bextr_u32(__X, ((__Y & 0xff) | ((__Z & 0xff) << 8)));
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
__blsi_u32(unsigned int __X) {
  return __X & -__X;
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
__blsmsk_u32(unsigned int __X) {
  return __X ^ (__X - 1);
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
__blsr_u32(unsigned int __X) {
  return __X & (__X - 1);
}

#ifdef __x86_64__
static __inline__ unsigned long long __RELAXED_FN_ATTRS
__tzcnt_u64(unsigned long long __X) {
  return __X ? (unsigned long long)__builtin_ctzll(__X) : 64;
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
__andn_u64(unsigned long long __X, unsigned long long __Y) {
  return ~__X & __Y;
}

/* AMD-specified, double-leading-underscore version of BEXTR */
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
__bextr_u64(unsigned long long __X, unsigned long long __Y) {
  unsigned int __start = (unsigned int)(__Y & 0xff);
  unsigned int __count = (unsigned int)((__Y >> 8) & 0xff);
  __X = __start < 64 ? __X >> __start : 0;
  return __count < 64 ? __X & ((1ull << __count) - 1) : __X;
}

/* Intel-specified, single-leading-underscore version of BEXTR */
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_bextr_u64(unsigned long long __X, unsigned int __Y, unsigned int __Z) {
  return __bextr_u64(__X, ((__Y & 0xff) | ((__Z & 0xff) << 8)));
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
__blsi_u64(unsigned long long __X) {
  return __X & -__X;
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
__blsmsk_u64(unsigned long long __X) {
  return __X ^ (__X - 1);
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
__blsr_u64(unsigned long long __X) {
  return __X & (__X - 1);
}
#endif /* __x86_64__ */

#if defined(__GNUC__) && !defined(__clang__)
static __inline__ unsigned short __DEFAULT_FN_ATTRS
_tzcnt_u16(unsigned short __X) {
  return __tzcnt_u16(__X);
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_tzcnt_u32(unsigned int __X) {
  return __tzcnt_u32(__X);
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_andn_u32(unsigned int __X, unsigned int __Y) {
  return __andn_u32(__X, __Y);
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_blsi_u32(unsigned int __X) {
  return __blsi_u32(__X);
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_blsmsk_u32(unsigned int __X) {
  return __blsmsk_u32(__X);
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_blsr_u32(unsigned int __X) {
  return __blsr_u32(__X);
}

#ifdef __x86_64__
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_tzcnt_u64(unsigned long long __X) {
  return __tzcnt_u64(__X);
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_andn_u64(unsigned long long __X, unsigned long long __Y) {
  return __andn_u64(__X, __Y);
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_blsi_u64(unsigned long long __X) {
  return __blsi_u64(__X);
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_blsmsk_u64(unsigned long long __X) {
  return __blsmsk_u64(__X);
}

static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_blsr_u64(unsigned long long __X) {
  return __blsr_u64(__X);
}
#endif /* __x86_64__ */

#else /* Clang */

#define _tzcnt_u16 __tzcnt_u16
#define _tzcnt_u32 __tzcnt_u32
#define _andn_u32 __andn_u32
#define _blsi_u32 __blsi_u32
#define _blsmsk_u32 __blsmsk_u32
#define _blsr_u32 __blsr_u32

/* Clang's alias; cl declares none, so a program built as cl may define
 * its own. */
#if !defined(_MSC_VER) || defined(__clang__)
static __inline__ int __RELAXED_FN_ATTRS
_mm_tzcnt_32(unsigned int __X) {
  return (int)__tzcnt_u32(__X);
}
#endif

/* Intel-specified, single-leading-underscore version of BEXTR2 */
static __inline__ unsigned int __DEFAULT_FN_ATTRS
_bextr2_u32(unsigned int __X, unsigned int __Y) {
  return __bextr_u32(__X, __Y);
}

#ifdef __x86_64__
#define _tzcnt_u64 __tzcnt_u64
#define _andn_u64 __andn_u64
#define _blsi_u64 __blsi_u64
#define _blsmsk_u64 __blsmsk_u64
#define _blsr_u64 __blsr_u64

#if !defined(_MSC_VER) || defined(__clang__)
static __inline__ long long __RELAXED_FN_ATTRS
_mm_tzcnt_64(unsigned long long __X) {
  return (long long)__tzcnt_u64(__X);
}
#endif

/* Intel-specified, single-leading-underscore version of BEXTR2 */
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_bextr2_u64(unsigned long long __X, unsigned long long __Y) {
  return __bextr_u64(__X, __Y);
}
#endif /* __x86_64__ */

#endif /* GCC or Clang */

#undef __RELAXED_FN_ATTRS
#undef __DEFAULT_FN_ATTRS

#endif /* __BMIINTRIN_H */
