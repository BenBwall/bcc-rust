/* bcc umbrella of the x86 intrinsics that use general registers alone. */
#ifndef __X86GPRINTRIN_H
#define __X86GPRINTRIN_H
/* GCC's umbrella includes this, and programs rely on `ptrdiff_t` from it. */
#if defined(__GNUC__) && !defined(__clang__)
#include <stddef.h>
#endif
#include <popcntintrin.h>
#include <uintrintrin.h>
/* GCC's umbrella declares BMI, BMI2, LZCNT and `_xgetbv`; Clang's leaves
   them to <immintrin.h>. */
#if defined(__GNUC__) && !defined(__clang__)
#include <bmiintrin.h>
#include <bmi2intrin.h>
#include <lzcntintrin.h>
#include <xsaveintrin.h>
#endif
#endif
