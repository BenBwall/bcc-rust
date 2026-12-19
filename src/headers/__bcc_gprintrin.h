/* __bcc_gprintrin.h - general-register x86 intrinsics for bcc.
 * Written for bcc from Intel's definitions of the instructions (Intel SDM
 * Vol. 2: "RDRAND", "RDPID", "RDFSBASE/RDGSBASE", "WRFSBASE/WRGSBASE",
 * "MOVBE"); part of bcc and under its licence. Clang declares these in
 * <immintrin.h>, GCC (except MOVBE, which it lacks) in <x86gprintrin.h>,
 * which its <immintrin.h> includes; each needs its feature in the calling
 * function.
 *
 * Each RDRAND step stores a random number through its pointer and returns
 * 1, or stores zero and returns 0 when the processor had none ready. The
 * MOVBE loads and stores are plain C over unaligned byte swaps. RDPID and
 * the FS and GS base accesses are the instructions, as assembly, which
 * bcc's interpreter does not run. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <__bcc_gprintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __BCC_GPRINTRIN_H
#define __BCC_GPRINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__RDRND__)
#pragma GCC push_options
#pragma GCC target("rdrnd")
#pragma GCC pop_options
#endif
#if !defined(__clang__) && defined(__GNUC__) && !defined(__RDPID__)
#pragma GCC push_options
#pragma GCC target("rdpid")
#pragma GCC pop_options
#endif
#if !defined(__clang__) && defined(__GNUC__) && !defined(__FSGSBASE__)
#pragma GCC push_options
#pragma GCC target("fsgsbase")
#pragma GCC pop_options
#endif

#define __BCC_GPR_ATTRS(feature)                                               \
  __attribute__((__always_inline__, __nodebug__, __target__(feature)))

static __inline__ int __BCC_GPR_ATTRS("rdrnd") _rdrand16_step(unsigned short *__p) {
  return (int)__builtin_ia32_rdrand16_step(__p);
}

static __inline__ int __BCC_GPR_ATTRS("rdrnd") _rdrand32_step(unsigned int *__p) {
  return (int)__builtin_ia32_rdrand32_step(__p);
}

static __inline__ int __BCC_GPR_ATTRS("rdrnd") _rdrand64_step(unsigned long long *__p) {
  return (int)__builtin_ia32_rdrand64_step(__p);
}

/* IA32_TSC_AUX, which the operating system sets to the processor's
   number. */
static __inline__ unsigned int __BCC_GPR_ATTRS("rdpid") _rdpid_u32(void) {
  unsigned long long __id;
  __asm__ __volatile__("rdpid %0" : "=r"(__id));
  return (unsigned int)__id;
}

#ifdef __x86_64__
static __inline__ unsigned int __BCC_GPR_ATTRS("fsgsbase") _readfsbase_u32(void) {
  unsigned int __v;
  __asm__ __volatile__("rdfsbase %0" : "=r"(__v));
  return __v;
}

static __inline__ unsigned long long __BCC_GPR_ATTRS("fsgsbase") _readfsbase_u64(void) {
  unsigned long long __v;
  __asm__ __volatile__("rdfsbase %0" : "=r"(__v));
  return __v;
}

static __inline__ unsigned int __BCC_GPR_ATTRS("fsgsbase") _readgsbase_u32(void) {
  unsigned int __v;
  __asm__ __volatile__("rdgsbase %0" : "=r"(__v));
  return __v;
}

static __inline__ unsigned long long __BCC_GPR_ATTRS("fsgsbase") _readgsbase_u64(void) {
  unsigned long long __v;
  __asm__ __volatile__("rdgsbase %0" : "=r"(__v));
  return __v;
}

static __inline__ void __BCC_GPR_ATTRS("fsgsbase") _writefsbase_u32(unsigned int __v) {
  __asm__ __volatile__("wrfsbase %0" ::"r"(__v) : "memory");
}

static __inline__ void __BCC_GPR_ATTRS("fsgsbase") _writefsbase_u64(unsigned long long __v) {
  __asm__ __volatile__("wrfsbase %0" ::"r"(__v) : "memory");
}

static __inline__ void __BCC_GPR_ATTRS("fsgsbase") _writegsbase_u32(unsigned int __v) {
  __asm__ __volatile__("wrgsbase %0" ::"r"(__v) : "memory");
}

static __inline__ void __BCC_GPR_ATTRS("fsgsbase") _writegsbase_u64(unsigned long long __v) {
  __asm__ __volatile__("wrgsbase %0" ::"r"(__v) : "memory");
}
#endif

#if !defined(__GNUC__) || defined(__clang__)
/* A big-endian load or store of any alignment: the packed record's member
   may sit anywhere, and `may_alias` lets it read any object. */
struct __bcc_be16 {
  unsigned short __v;
} __attribute__((__packed__, __may_alias__));
struct __bcc_be32 {
  unsigned int __v;
} __attribute__((__packed__, __may_alias__));
struct __bcc_be64 {
  unsigned long long __v;
} __attribute__((__packed__, __may_alias__));

static __inline__ short __BCC_GPR_ATTRS("movbe") _loadbe_i16(void const *__p) {
  return (short)__builtin_bswap16(((const struct __bcc_be16 *)__p)->__v);
}

static __inline__ void __BCC_GPR_ATTRS("movbe") _storebe_i16(void *__p, short __d) {
  ((struct __bcc_be16 *)__p)->__v = __builtin_bswap16((unsigned short)__d);
}

static __inline__ int __BCC_GPR_ATTRS("movbe") _loadbe_i32(void const *__p) {
  return (int)__builtin_bswap32(((const struct __bcc_be32 *)__p)->__v);
}

static __inline__ void __BCC_GPR_ATTRS("movbe") _storebe_i32(void *__p, int __d) {
  ((struct __bcc_be32 *)__p)->__v = __builtin_bswap32((unsigned int)__d);
}

#ifdef __x86_64__
static __inline__ long long __BCC_GPR_ATTRS("movbe") _loadbe_i64(void const *__p) {
  return (long long)__builtin_bswap64(((const struct __bcc_be64 *)__p)->__v);
}

static __inline__ void __BCC_GPR_ATTRS("movbe") _storebe_i64(void *__p, long long __d) {
  ((struct __bcc_be64 *)__p)->__v = __builtin_bswap64((unsigned long long)__d);
}
#endif
#endif

#undef __BCC_GPR_ATTRS

#endif /* __BCC_GPRINTRIN_H */
