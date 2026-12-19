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

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__XSAVE__)
#pragma GCC push_options
#pragma GCC target("xsave")
#pragma GCC pop_options
#endif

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

/* A restore replaces the x87, MMX and SSE registers (and the upper halves
   of the AVX ones, which a clobbered XMM register takes along), the status
   flags and the x87 status word: the compiler keeps nothing there across
   it, as it keeps nothing across Clang's restore builtins. */
#define __BCC_STATE_CLOBBERS                                                   \
  "memory", "cc", "fpsr", "xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", \
      "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14",       \
      "xmm15", "st", "st(1)", "st(2)", "st(3)", "st(4)", "st(5)", "st(6)",       \
      "st(7)", "mm0", "mm1", "mm2", "mm3", "mm4", "mm5", "mm6", "mm7"
#define __BCC_XRSTOR_ASM(instruction, area, mask)                              \
  __asm__ __volatile__(instruction " (%0)" ::"r"(area), "a"((unsigned int)(mask)),     \
                       "d"((unsigned int)((mask) >> 32))                       \
                       : __BCC_STATE_CLOBBERS)

static __inline__ void __BCC_XSAVE_ATTRS _xsave(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsave", __p, __m);
}

static __inline__ void __BCC_XSAVE_ATTRS _xrstor(void *__p, unsigned long long __m) {
  __BCC_XRSTOR_ASM("xrstor", __p, __m);
}

#ifdef __x86_64__
static __inline__ void __BCC_XSAVE_ATTRS _xsave64(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsave64", __p, __m);
}

static __inline__ void __BCC_XSAVE_ATTRS _xrstor64(void *__p, unsigned long long __m) {
  __BCC_XRSTOR_ASM("xrstor64", __p, __m);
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
