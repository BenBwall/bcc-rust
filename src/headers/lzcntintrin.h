/*===---- lzcntintrin.h - LZCNT intrinsics ---------------------------------===
 *
 * Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
 * See https://llvm.org/LICENSE.txt for license information.
 * SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
 *
 *===-----------------------------------------------------------------------===
 */

/* bcc's LZCNT intrinsics, in plain C that is exact for every operand: LZCNT
   of zero is the operand's width. Each compiler's form: Clang lets every
   caller count leading zeros, as its own code for a processor without LZCNT
   handles zero, and gives `__lzcnt16` and `__lzcnt64` as macros, which
   MSVC's own `__lzcnt` family takes the place of; GCC needs LZCNT for every
   function and gives each name its own function, in <x86gprintrin.h>,
   which its <immintrin.h> includes. */

#if !defined(__X86INTRIN_H) && !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <lzcntintrin.h> directly; include <x86intrin.h> instead."
#endif

#ifndef __LZCNTINTRIN_H
#define __LZCNTINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__LZCNT__)
#pragma GCC push_options
#pragma GCC target("lzcnt")
#pragma GCC pop_options
#endif

#if defined(__GNUC__) && !defined(__clang__)
#define __DEFAULT_FN_ATTRS                                                     \
  __attribute__((__always_inline__, __nodebug__, __target__("lzcnt")))
#else
#define __DEFAULT_FN_ATTRS __attribute__((__always_inline__, __nodebug__))
#endif

static __inline__ unsigned short __DEFAULT_FN_ATTRS
__bcc_lzcnt_u16(unsigned short __X) {
  return __X ? (unsigned short)(__builtin_clz(__X) - 16) : 16;
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
__lzcnt32(unsigned int __X) {
  return __X ? (unsigned int)__builtin_clz(__X) : 32;
}

static __inline__ unsigned int __DEFAULT_FN_ATTRS
_lzcnt_u32(unsigned int __X) {
  return __lzcnt32(__X);
}

#ifdef __x86_64__
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
_lzcnt_u64(unsigned long long __X) {
  return __X ? (unsigned long long)__builtin_clzll(__X) : 64;
}
#endif

#if defined(__GNUC__) && !defined(__clang__)
static __inline__ unsigned short __DEFAULT_FN_ATTRS
__lzcnt16(unsigned short __X) {
  return __bcc_lzcnt_u16(__X);
}

#ifdef __x86_64__
static __inline__ unsigned long long __DEFAULT_FN_ATTRS
__lzcnt64(unsigned long long __X) {
  return _lzcnt_u64(__X);
}
#endif
#elif !defined(_MSC_VER)
#define __lzcnt16(X) __bcc_lzcnt_u16((unsigned short)(X))
#ifdef __x86_64__
#define __lzcnt64(X) _lzcnt_u64((unsigned long long)(X))
#endif
#endif

#undef __DEFAULT_FN_ATTRS

#endif /* __LZCNTINTRIN_H */
