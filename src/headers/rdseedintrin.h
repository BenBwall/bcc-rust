/* rdseedintrin.h - RDSEED intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instruction (Intel SDM
 * Vol. 2B, "RDSEED"); part of bcc and under its licence. Each step stores
 * a seed through its pointer and returns 1, or stores zero and returns 0
 * when the processor had none ready. Both compilers need RDSEED in the
 * calling function; Clang's <immintrin.h> includes this header, and GCC's
 * <x86gprintrin.h>. */

#if defined(__GNUC__) && !defined(__clang__)
#if !defined(__X86GPRINTRIN_H) && !defined(__IMMINTRIN_H)
#error "Never use <rdseedintrin.h> directly; include <x86gprintrin.h> instead."
#endif
#elif !defined(__IMMINTRIN_H)
#error "Never use <rdseedintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __RDSEEDINTRIN_H
#define __RDSEEDINTRIN_H

/* Each compiler's spelling of the steps. */
#if defined(__GNUC__) && !defined(__clang__)
#define __BCC_RDSEED16 __builtin_ia32_rdseed_hi_step
#define __BCC_RDSEED32 __builtin_ia32_rdseed_si_step
#define __BCC_RDSEED64 __builtin_ia32_rdseed_di_step
#else
#define __BCC_RDSEED16 __builtin_ia32_rdseed16_step
#define __BCC_RDSEED32 __builtin_ia32_rdseed32_step
#define __BCC_RDSEED64 __builtin_ia32_rdseed64_step
#endif

static __inline__ int __attribute__((__always_inline__, __nodebug__, __target__("rdseed")))
_rdseed16_step(unsigned short *__p) {
  return (int)__BCC_RDSEED16(__p);
}

static __inline__ int __attribute__((__always_inline__, __nodebug__, __target__("rdseed")))
_rdseed32_step(unsigned int *__p) {
  return (int)__BCC_RDSEED32(__p);
}

static __inline__ int __attribute__((__always_inline__, __nodebug__, __target__("rdseed")))
_rdseed64_step(unsigned long long *__p) {
  return (int)__BCC_RDSEED64(__p);
}

#undef __BCC_RDSEED16
#undef __BCC_RDSEED32
#undef __BCC_RDSEED64

#endif /* __RDSEEDINTRIN_H */
