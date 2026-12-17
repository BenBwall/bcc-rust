/* f16cintrin.h - F16C intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2A, "VCVTPH2PS", "VCVTPS2PH"); part of bcc and under its licence.
 * Plain C over the bits, exact for every operand, so it runs on every back
 * end: a half-precision value widens exactly, a signaling NaN quieted; a
 * `float` narrows in the rounding mode of the immediate's bits 1:0 (to
 * nearest even, down, up, toward zero), or MXCSR's when its bit 2 is set,
 * its NaN keeping the payload's top ten bits, quieted. Unlike the
 * instruction, it records no exception in MXCSR. Each needs F16C in the
 * calling function, as in GCC and Clang, and the immediate is checked
 * through its builtin. */

#if !defined(__IMMINTRIN_H) && !defined(__X86INTRIN_H)
#error "Never use <f16cintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __F16CINTRIN_H
#define __F16CINTRIN_H

#define __BCC_F16C static __inline__ __attribute__((__always_inline__, __nodebug__, __target__("f16c")))

__BCC_F16C float __bcc_half_to_float(unsigned short __h) {
  unsigned int __sign = (unsigned int)(__h >> 15) << 31, __exp = (__h >> 10) & 0x1f,
               __mant = __h & 0x3ff, __bits;
  if (__exp == 0x1f)
    __bits = __sign | 0x7f800000u | __mant << 13 | (__mant ? 0x400000u : 0);
  else if (__exp)
    __bits = __sign | (__exp + 112) << 23 | __mant << 13;
  else if (__mant) {
    /* A subnormal half is a normal float: shift its leading one out. */
    int __shift = __builtin_clz(__mant) - 21;
    __bits = __sign | (unsigned int)(113 - __shift) << 23 | ((__mant << __shift) & 0x3ff) << 13;
  } else
    __bits = __sign;
  return __builtin_bit_cast(float, __bits);
}

/* `__f` rounded to half precision in mode `__mode`: 0 to nearest even, 1
   down, 2 up, 3 toward zero. */
__BCC_F16C unsigned short __bcc_float_to_half(float __f, int __mode) {
  unsigned int __bits = __builtin_bit_cast(unsigned int, __f);
  unsigned int __sign = __bits >> 31, __exp = (__bits >> 23) & 0xff, __mant = __bits & 0x7fffff;
  unsigned int __s = __sign << 15, __m, __q, __code;
  unsigned long long __rem, __half;
  int __e, __u, __shift, __away;
  if (__exp == 0xff)
    return (unsigned short)(__s | 0x7c00 | (__mant ? 0x200 | __mant >> 13 : 0));
  if (!__exp && !__mant)
    return (unsigned short)__s;
  /* |f| = m * 2^e0, m an integer of up to 24 bits. */
  __m = __exp ? __mant | 0x800000 : __mant;
  __e = (__exp ? (int)__exp : 1) - 150;
  /* The exponent of the leading bit, and the half's unit in the last place
     there. */
  __u = 31 - __builtin_clz(__m) + __e;
  if (__u > 15)
    __code = 0x7c00;
  else {
    __u = (__u < -14 ? -14 : __u) - 10;
    __shift = __u - __e;
    __q = __shift < 32 ? __m >> __shift : 0;
    __rem = __shift < 64 ? __m & ((1ull << __shift) - 1) : __m;
    __half = __shift < 64 ? 1ull << (__shift - 1) : ~0ull;
    __away = __mode == 0   ? __rem > __half || (__rem == __half && (__q & 1))
             : __mode == 1 ? __sign && __rem
             : __mode == 2 ? !__sign && __rem
                           : 0;
    __q += (unsigned int)(__away != 0);
    /* Subnormal halves encode the multiple itself; a normal one's
       exponent field counts from the unit, so a carry renormalizes. */
    __code = __u == -24 ? __q : (unsigned int)(__u + 24) * 0x400 + __q;
  }
  if (__code >= 0x7c00) {
    /* Overflow: infinity, or the largest finite half where the mode rounds
       toward zero. */
    int __finite = __mode == 3 || (__mode == 1 && !__sign) || (__mode == 2 && __sign);
    __code = __finite ? 0x7bff : 0x7c00;
  }
  return (unsigned short)(__s | __code);
}

/* The mode the immediate selects: its bits 1:0, or with bit 2 MXCSR's
   rounding control, which an SSE addition of `float`s observes. */
__BCC_F16C int __bcc_f16c_dynamic_mode(void) {
  volatile float __one = 1.0f, __tiny = 9.31322574615478515625e-10f; /* 2^-30 */
  if (__one + __tiny > 1.0f)
    return 2;
  if (-__one - __tiny < -1.0f)
    return 1;
  return __one - __tiny < 1.0f ? 3 : 0;
}

__BCC_F16C int __bcc_f16c_mode(int __imm) {
  return __imm & 4 ? __bcc_f16c_dynamic_mode() : __imm & 3;
}

__BCC_F16C float _cvtsh_ss(unsigned short __a) {
  return __bcc_half_to_float(__a);
}

__BCC_F16C __m128 _mm_cvtph_ps(__m128i __a) {
  __v8hu __h = (__v8hu)__a;
  return (__m128){__bcc_half_to_float(__h[0]), __bcc_half_to_float(__h[1]),
                  __bcc_half_to_float(__h[2]), __bcc_half_to_float(__h[3])};
}

__BCC_F16C __m256 _mm256_cvtph_ps(__m128i __a) {
  __v8hu __h = (__v8hu)__a;
  __m256 __r;
  int __i;
  for (__i = 0; __i < 8; ++__i)
    __r[__i] = __bcc_half_to_float(__h[__i]);
  return __r;
}

__BCC_F16C __m128i __bcc_cvtps_ph(__m128 __a, int __imm) {
  __v8hu __r = {0, 0, 0, 0, 0, 0, 0, 0};
  int __mode = __bcc_f16c_mode(__imm), __i;
  for (__i = 0; __i < 4; ++__i)
    __r[__i] = __bcc_float_to_half(__a[__i], __mode);
  return (__m128i)__r;
}

__BCC_F16C __m128i __bcc_cvtps_ph256(__m256 __a, int __imm) {
  __v8hu __r;
  int __mode = __bcc_f16c_mode(__imm), __i;
  for (__i = 0; __i < 8; ++__i)
    __r[__i] = __bcc_float_to_half(__a[__i], __mode);
  return (__m128i)__r;
}

#define _cvtss_sh(a, imm)                                                      \
  ((void)sizeof(__builtin_ia32_vcvtps2ph((__v4sf){(a), 0, 0, 0}, (imm))),        \
   (unsigned short)((__v8hu)__bcc_cvtps_ph((__m128){(a), 0, 0, 0}, (imm)))[0])
#define _mm_cvtps_ph(a, imm)                                                   \
  ((void)sizeof(__builtin_ia32_vcvtps2ph((__v4sf)(__m128)(a), (imm))),           \
   __bcc_cvtps_ph((__m128)(a), (imm)))
#define _mm256_cvtps_ph(a, imm)                                                \
  ((void)sizeof(__builtin_ia32_vcvtps2ph256((__v8sf)(__m256)(a), (imm))),        \
   __bcc_cvtps_ph256((__m256)(a), (imm)))

#undef __BCC_F16C

#endif /* __F16CINTRIN_H */
