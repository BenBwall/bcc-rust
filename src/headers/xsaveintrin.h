/*===---- xsaveintrin.h - XSAVE intrinsic ----------------------------------===
 *
 * Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
 * See https://llvm.org/LICENSE.txt for license information.
 * SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
 *
 *===-----------------------------------------------------------------------===
 */

/* bcc implements `_xgetbv` of this header, in each compiler's form: Clang's
   macro, so that a caller without XSAVE hears that the builtin needs it, and
   GCC's `always_inline` function with XSAVE, whose result is `long long`,
   so that such a caller hears that inlining failed. GCC declares it in
   <x86gprintrin.h>, which its <immintrin.h> includes; Clang in
   <immintrin.h>. The saves and restores, and `_xsetbv`, are bcc's own:
   the instructions as assembly, which bcc's interpreter does not run, on
   the area the pointer names, with the mask in `%edx:%eax` (Intel SDM Vol.
   2C, "XSAVE", "XRSTOR", "XSETBV"). */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <xsaveintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __XSAVEINTRIN_H
#define __XSAVEINTRIN_H

#ifdef __clang__
#define _xgetbv(A) __builtin_ia32_xgetbv((long long)(A))
#else
static __inline__ long long __attribute__((__always_inline__, __nodebug__, __target__("xsave")))
_xgetbv(unsigned int __A) {
  return __builtin_ia32_xgetbv(__A);
}
#endif

#define __BCC_XSAVE_ATTRS                                                      \
  __attribute__((__always_inline__, __nodebug__, __target__("xsave")))
#define __BCC_XSAVE_ASM(instruction, area, mask)                               \
  __asm__ __volatile__(instruction " (%0)" ::"r"(area), "a"((unsigned int)(mask)),     \
                       "d"((unsigned int)((mask) >> 32))                       \
                       : "memory")

static __inline__ void __BCC_XSAVE_ATTRS _xsave(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsave", __p, __m);
}

static __inline__ void __BCC_XSAVE_ATTRS _xrstor(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xrstor", __p, __m);
}

#ifdef __x86_64__
static __inline__ void __BCC_XSAVE_ATTRS _xsave64(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsave64", __p, __m);
}

static __inline__ void __BCC_XSAVE_ATTRS _xrstor64(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xrstor64", __p, __m);
}
#endif

/* Writes the extended control register `%ecx` selects; only the kernel
   may. */
static __inline__ void __BCC_XSAVE_ATTRS _xsetbv(unsigned int __a, unsigned long long __v) {
  __asm__ __volatile__("xsetbv" ::"c"(__a), "a"((unsigned int)__v),
                       "d"((unsigned int)(__v >> 32))
                       : "memory");
}

#undef __BCC_XSAVE_ATTRS

#endif /* __XSAVEINTRIN_H */
