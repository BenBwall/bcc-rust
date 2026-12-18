/* adxintrin.h - ADX intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2A, "ADCX", "ADOX"); part of bcc and under its licence. The sums
 * with carry are those of <adcintrin.h>, and like Clang's and GCC's they
 * may become ADC as well as ADCX. Clang needs ADX in a caller of
 * `_addcarryx_*`; GCC takes them anywhere. Clang's <immintrin.h> includes
 * this header with <adcintrin.h>, and GCC's <x86gprintrin.h>. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#if defined(__GNUC__) && !defined(__clang__)
#error "Never use <adxintrin.h> directly; include <x86gprintrin.h> instead."
#else
#error "Never use <adxintrin.h> directly; include <immintrin.h> instead."
#endif
#endif

#ifndef __ADXINTRIN_H
#define __ADXINTRIN_H

#include <adcintrin.h>

#if defined(__GNUC__) && !defined(__clang__)
#define __BCC_ADX_ATTRS __attribute__((__always_inline__, __nodebug__))
#else
#define __BCC_ADX_ATTRS __attribute__((__always_inline__, __nodebug__, __target__("adx")))
#endif

static __inline__ unsigned char __BCC_ADX_ATTRS
_addcarryx_u32(unsigned char __cf, unsigned int __x, unsigned int __y, unsigned int *__p) {
  return __builtin_ia32_addcarryx_u32(__cf, __x, __y, __p);
}

static __inline__ unsigned char __BCC_ADX_ATTRS
_addcarryx_u64(unsigned char __cf, unsigned long long __x, unsigned long long __y,
               unsigned long long *__p) {
  return __builtin_ia32_addcarryx_u64(__cf, __x, __y, __p);
}

#undef __BCC_ADX_ATTRS

#endif /* __ADXINTRIN_H */
