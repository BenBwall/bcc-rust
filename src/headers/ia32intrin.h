/* ia32intrin.h - general-purpose x86 intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2: "BSF", "BSR", "BSWAP", "POPCNT", "CRC32", "ROL/ROR", "RDTSCP",
 * "RDPMC"); part of bcc and under its licence. The bit operations are plain
 * C over bcc's builtins: as in GCC and Clang, a bit scan of zero is
 * undefined, and a rotation counts modulo the width. `__crc32b` and its
 * kin are <crc32intrin.h>'s CRC-32C step and need CRC32 in the caller.
 * `__rdtsc` is a builtin; `__rdtscp` and `__rdpmc` are the instructions,
 * as assembly, which bcc's interpreter does not run. `__readeflags`,
 * `__writeeflags` and `_wbinvd` are declared but refused by name: their
 * PUSHF and POPF would write below the stack pointer, where a function's
 * red zone may hold its data, and WBINVD runs only in the kernel. Clang's
 * <x86intrin.h> includes this header; GCC's <x86gprintrin.h>, which its
 * <immintrin.h> includes. */

#if defined(__GNUC__) && !defined(__clang__)
#if !defined(__X86GPRINTRIN_H) && !defined(__IMMINTRIN_H) && !defined(__X86INTRIN_H)
#error "Never use <ia32intrin.h> directly; include <x86gprintrin.h> instead."
#endif
#elif !defined(__X86INTRIN_H)
#error "Never use <ia32intrin.h> directly; include <x86intrin.h> instead."
#endif

#ifndef __IA32INTRIN_H
#define __IA32INTRIN_H

#include <crc32intrin.h>

#define __BCC_IA32_ATTRS __attribute__((__always_inline__, __nodebug__))
#define __BCC_IA32_CRC32_ATTRS __attribute__((__always_inline__, __nodebug__, __target__("crc32")))
#define __BCC_IA32_REFUSED(name)                                               \
  __attribute__((__unavailable__("bcc does not implement " name)))

static __inline__ int __BCC_IA32_ATTRS __bsfd(int __a) {
  return __builtin_ctz((unsigned int)__a);
}

static __inline__ int __BCC_IA32_ATTRS __bsrd(int __a) {
  return 31 - __builtin_clz((unsigned int)__a);
}

static __inline__ int __BCC_IA32_ATTRS __bswapd(int __a) {
  return (int)__builtin_bswap32((unsigned int)__a);
}

static __inline__ int __BCC_IA32_ATTRS _bswap(int __a) {
  return (int)__builtin_bswap32((unsigned int)__a);
}

#define _bit_scan_forward(A) __bsfd((A))
#define _bit_scan_reverse(A) __bsrd((A))

#ifdef __x86_64__
static __inline__ int __BCC_IA32_ATTRS __bsfq(long long __a) {
  return __builtin_ctzll((unsigned long long)__a);
}

static __inline__ int __BCC_IA32_ATTRS __bsrq(long long __a) {
  return 63 - __builtin_clzll((unsigned long long)__a);
}

static __inline__ long long __BCC_IA32_ATTRS __bswapq(long long __a) {
  return (long long)__builtin_bswap64((unsigned long long)__a);
}

#define _bswap64(A) __bswapq((A))
#endif

static __inline__ int __BCC_IA32_ATTRS __popcntd(unsigned int __a) {
  return __builtin_popcount(__a);
}

#define _popcnt32(A) __popcntd((A))

#ifdef __x86_64__
static __inline__ long long __BCC_IA32_ATTRS __popcntq(unsigned long long __a) {
  return __builtin_popcountll(__a);
}

#define _popcnt64(A) __popcntq((A))
#endif

static __inline__ unsigned long long __BCC_IA32_ATTRS
__BCC_IA32_REFUSED("__readeflags") __readeflags(void) {
  return 0;
}

static __inline__ void __BCC_IA32_ATTRS
__BCC_IA32_REFUSED("__writeeflags") __writeeflags(unsigned long long __f) {
  (void)__f;
}

static __inline__ unsigned int __BCC_IA32_ATTRS _castf32_u32(float __a) {
  return __builtin_bit_cast(unsigned int, __a);
}

static __inline__ unsigned long long __BCC_IA32_ATTRS _castf64_u64(double __a) {
  return __builtin_bit_cast(unsigned long long, __a);
}

static __inline__ float __BCC_IA32_ATTRS _castu32_f32(unsigned int __a) {
  return __builtin_bit_cast(float, __a);
}

static __inline__ double __BCC_IA32_ATTRS _castu64_f64(unsigned long long __a) {
  return __builtin_bit_cast(double, __a);
}

static __inline__ unsigned int __BCC_IA32_CRC32_ATTRS
__crc32b(unsigned int __c, unsigned char __d) {
  return __bcc_crc32c(__c, __d, 1);
}

static __inline__ unsigned int __BCC_IA32_CRC32_ATTRS
__crc32w(unsigned int __c, unsigned short __d) {
  return __bcc_crc32c(__c, __d, 2);
}

static __inline__ unsigned int __BCC_IA32_CRC32_ATTRS
__crc32d(unsigned int __c, unsigned int __d) {
  return __bcc_crc32c(__c, __d, 4);
}

#ifdef __x86_64__
static __inline__ unsigned long long __BCC_IA32_CRC32_ATTRS
__crc32q(unsigned long long __c, unsigned long long __d) {
  return __bcc_crc32c((unsigned int)__c, __d, 8);
}
#endif

/* The counter `__a` selects, in `%edx:%eax`; it faults unless the kernel
   lets user code read it. */
static __inline__ unsigned long long __BCC_IA32_ATTRS __rdpmc(int __a) {
  unsigned int __lo, __hi;
  __asm__ __volatile__("rdpmc" : "=a"(__lo), "=d"(__hi) : "c"(__a));
  return (unsigned long long)__hi << 32 | __lo;
}

/* The time-stamp counter in `%edx:%eax`, and IA32_TSC_AUX in `%ecx`. */
static __inline__ unsigned long long __BCC_IA32_ATTRS __rdtscp(unsigned int *__a) {
  unsigned int __lo, __hi;
  __asm__ __volatile__("rdtscp" : "=a"(__lo), "=d"(__hi), "=c"(*__a));
  return (unsigned long long)__hi << 32 | __lo;
}

#define _rdtsc() __rdtsc()
#define _rdpmc(A) __rdpmc(A)

static __inline__ void __BCC_IA32_ATTRS __BCC_IA32_REFUSED("_wbinvd") _wbinvd(void) {}

static __inline__ unsigned char __BCC_IA32_ATTRS __rolb(unsigned char __x, int __c) {
  return __builtin_rotateleft8(__x, (unsigned char)__c);
}

static __inline__ unsigned char __BCC_IA32_ATTRS __rorb(unsigned char __x, int __c) {
  return __builtin_rotateright8(__x, (unsigned char)__c);
}

static __inline__ unsigned short __BCC_IA32_ATTRS __rolw(unsigned short __x, int __c) {
  return __builtin_rotateleft16(__x, (unsigned short)__c);
}

static __inline__ unsigned short __BCC_IA32_ATTRS __rorw(unsigned short __x, int __c) {
  return __builtin_rotateright16(__x, (unsigned short)__c);
}

static __inline__ unsigned int __BCC_IA32_ATTRS __rold(unsigned int __x, int __c) {
  return __builtin_rotateleft32(__x, (unsigned int)__c);
}

static __inline__ unsigned int __BCC_IA32_ATTRS __rord(unsigned int __x, int __c) {
  return __builtin_rotateright32(__x, (unsigned int)__c);
}

#ifdef __x86_64__
static __inline__ unsigned long long __BCC_IA32_ATTRS __rolq(unsigned long long __x, int __c) {
  return __builtin_rotateleft64(__x, (unsigned long long)__c);
}

static __inline__ unsigned long long __BCC_IA32_ATTRS __rorq(unsigned long long __x, int __c) {
  return __builtin_rotateright64(__x, (unsigned long long)__c);
}
#endif

/* MSVC's <stdlib.h> declares `_rotl` and its kin as functions. */
#ifndef _MSC_VER
#ifdef __LP64__
#define _lrotl(a, b) __rolq((a), (b))
#define _lrotr(a, b) __rorq((a), (b))
#else
#define _lrotl(a, b) __rold((a), (b))
#define _lrotr(a, b) __rord((a), (b))
#endif
#define _rotl(a, b) __rold((a), (b))
#define _rotr(a, b) __rord((a), (b))
#endif
#define _rotwl(a, b) __rolw((a), (b))
#define _rotwr(a, b) __rorw((a), (b))

#undef __BCC_IA32_ATTRS
#undef __BCC_IA32_CRC32_ATTRS
#undef __BCC_IA32_REFUSED

#endif /* __IA32INTRIN_H */
