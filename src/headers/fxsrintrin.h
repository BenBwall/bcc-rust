/* fxsrintrin.h - FXSAVE and FXRSTOR intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2A, "FXSAVE", "FXRSTOR"); part of bcc and under its licence. The
 * instructions as assembly, which bcc's interpreter does not run, on the
 * 512-byte area the pointer names, which must be 16-byte aligned. A
 * restore clobbers every register it replaces (<xsaveintrin.h>'s
 * `__BCC_STATE_CLOBBERS`). */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <fxsrintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __FXSRINTRIN_H
#define __FXSRINTRIN_H

#define __BCC_FXSR_ATTRS                                                       \
  __attribute__((__always_inline__, __nodebug__, __target__("fxsr")))

static __inline__ void __BCC_FXSR_ATTRS _fxsave(void *__p) {
  __asm__ __volatile__("fxsave (%0)" ::"r"(__p) : "memory");
}

static __inline__ void __BCC_FXSR_ATTRS _fxrstor(void *__p) {
  __asm__ __volatile__("fxrstor (%0)" ::"r"(__p) : __BCC_STATE_CLOBBERS);
}

#ifdef __x86_64__
static __inline__ void __BCC_FXSR_ATTRS _fxsave64(void *__p) {
  __asm__ __volatile__("fxsave64 (%0)" ::"r"(__p) : "memory");
}

static __inline__ void __BCC_FXSR_ATTRS _fxrstor64(void *__p) {
  __asm__ __volatile__("fxrstor64 (%0)" ::"r"(__p) : __BCC_STATE_CLOBBERS);
}
#endif

#undef __BCC_FXSR_ATTRS

#endif /* __FXSRINTRIN_H */
