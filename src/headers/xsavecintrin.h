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
