/* bcc umbrella of the x86 intrinsics that use general registers alone. */
#ifndef __X86GPRINTRIN_H
#define __X86GPRINTRIN_H
/* GCC's umbrella includes this, and programs rely on `ptrdiff_t` from it. */
#if defined(__GNUC__) && !defined(__clang__)
#include <stddef.h>
#endif
#include <popcntintrin.h>
#include <uintrintrin.h>
/* GCC's umbrella declares BMI, BMI2, LZCNT, RDRAND, RDSEED, RDPID,
   FSGSBASE, ADX, CLFLUSHOPT, CLWB, FXSR, the XSAVE family and <ia32intrin.h>;
   Clang's leaves them to <immintrin.h> and <x86intrin.h>. */
#if defined(__GNUC__) && !defined(__clang__)
#include <bmiintrin.h>
#include <bmi2intrin.h>
#include <lzcntintrin.h>
#include <xsaveintrin.h>
#include <fxsrintrin.h>
#include <xsaveoptintrin.h>
#include <xsavecintrin.h>
#include <xsavesintrin.h>
#include <clflushoptintrin.h>
#include <clwbintrin.h>
#include <__bcc_gprintrin.h>
#include <rdseedintrin.h>
#include <adxintrin.h>
#include <ia32intrin.h>
#endif
#endif
