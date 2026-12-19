/* clwbintrin.h - CLWB intrinsic for bcc.
 * Written for bcc from Intel's definition of the instruction (Intel SDM
 * Vol. 2A, "CLWB"); part of bcc and under its licence. The instruction as
 * assembly, which bcc's interpreter does not run, on the cache line that
 * holds the byte the pointer names. Needs CLWB in the calling function. */

#if !defined(__IMMINTRIN_H) && !defined(__X86GPRINTRIN_H)
#error "Never use <clwbintrin.h> directly; include <immintrin.h> instead."
#endif

#ifndef __CLWBINTRIN_H
#define __CLWBINTRIN_H

/* GCC's header defines what follows in a `#pragma GCC target` region,
   which declares the extension's builtins from there on, also under -E
   (`ix86_add_new_builtins`). bcc's functions carry their own `target`
   attributes, so the region holds nothing. */
#if !defined(__clang__) && defined(__GNUC__) && !defined(__CLWB__)
#pragma GCC push_options
#pragma GCC target("clwb")
#pragma GCC pop_options
#endif

static __inline__ void __attribute__((__always_inline__, __nodebug__, __target__("clwb")))
_mm_clwb(void const *__p) {
  __asm__ __volatile__("clwb %0" ::"m"(*(const char *)__p) : "memory");
}

#endif /* __CLWBINTRIN_H */
