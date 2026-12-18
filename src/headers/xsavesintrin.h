/* xsavesintrin.h - XSAVES intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2C, "XSAVES", "XRSTORS"); part of bcc and under its licence. The
 * instructions as assembly, which bcc's interpreter does not run; only the
 * kernel may execute them. Needs XSAVES in the calling function. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <xsavesintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __XSAVESINTRIN_H
#define __XSAVESINTRIN_H

#define __BCC_XSAVES_ATTRS                                                     \
  __attribute__((__always_inline__, __nodebug__, __target__("xsaves")))

static __inline__ void __BCC_XSAVES_ATTRS _xsaves(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsaves", __p, __m);
}

static __inline__ void __BCC_XSAVES_ATTRS _xrstors(void *__p, unsigned long long __m) {
  __BCC_XRSTOR_ASM("xrstors", __p, __m);
}

#ifdef __x86_64__
static __inline__ void __BCC_XSAVES_ATTRS _xsaves64(void *__p, unsigned long long __m) {
  __BCC_XSAVE_ASM("xsaves64", __p, __m);
}

static __inline__ void __BCC_XSAVES_ATTRS _xrstors64(void *__p, unsigned long long __m) {
  __BCC_XRSTOR_ASM("xrstors64", __p, __m);
}
#endif

#undef __BCC_XSAVES_ATTRS

#endif /* __XSAVESINTRIN_H */
