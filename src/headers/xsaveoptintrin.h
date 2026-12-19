/* xsaveoptintrin.h - XSAVEOPT intrinsics for bcc.
 * Written for bcc from Intel's definition of the instruction (Intel SDM
 * Vol. 2C, "XSAVEOPT"); part of bcc and under its licence. The
 * instruction as assembly, which bcc's interpreter does not run, saving
 * the state components of the mask in `%edx:%eax` to the area the pointer
 * names. Needs XSAVEOPT in the calling function. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <xsaveoptintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __XSAVEOPTINTRIN_H
#define __XSAVEOPTINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__XSAVEOPT__)
#pragma GCC push_options
#pragma GCC target("xsaveopt")
#pragma GCC pop_options
#endif

static __inline__ void __attribute__((__always_inline__, __nodebug__, __target__("xsaveopt")))
_xsaveopt(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsaveopt", __p, __m);
}

#ifdef __x86_64__
static __inline__ void __attribute__((__always_inline__, __nodebug__, __target__("xsaveopt")))
_xsaveopt64(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsaveopt64", __p, __m);
}
#endif

#endif /* __XSAVEOPTINTRIN_H */
