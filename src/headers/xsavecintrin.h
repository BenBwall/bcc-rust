/* xsavecintrin.h - XSAVEC intrinsics for bcc.
 * Written for bcc from Intel's definition of the instruction (Intel SDM
 * Vol. 2C, "XSAVEC"); part of bcc and under its licence. The instruction
 * as assembly, which bcc's interpreter does not run, saving the state
 * components of the mask in `%edx:%eax` to the area the pointer names in
 * the compacted form. Needs XSAVEC in the calling function. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <xsavecintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __XSAVECINTRIN_H
#define __XSAVECINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__XSAVEC__)
#pragma GCC push_options
#pragma GCC target("xsavec")
#pragma GCC pop_options
#endif

static __inline__ void __attribute__((__always_inline__, __nodebug__, __target__("xsavec")))
_xsavec(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsavec", __p, __m);
}

#ifdef __x86_64__
static __inline__ void __attribute__((__always_inline__, __nodebug__, __target__("xsavec")))
_xsavec64(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsavec64", __p, __m);
}
#endif

#endif /* __XSAVECINTRIN_H */
