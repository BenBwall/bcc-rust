/* bcc x86 intrinsic resource umbrella. SSE2 baseline; declarations and
 * target-attributed bodies through AVX2 are available to the front end,
 * with FMA, F16C, SHA, BMI, BMI2, LZCNT, MOVBE (Clang's identity), RDRAND,
 * RDSEED, RDPID, FSGSBASE, ADX, CLFLUSHOPT, CLWB, FXSR and the XSAVE
 * family. */
#ifndef __IMMINTRIN_H
#define __IMMINTRIN_H
#include <mmintrin.h>
#include <xmmintrin.h>
#include <emmintrin.h>
#include <pmmintrin.h>
#include <tmmintrin.h>
#include <smmintrin.h>
#include <nmmintrin.h>
#include <wmmintrin.h>
#include <avxintrin.h>
#include <avx2intrin.h>
#include <fmaintrin.h>
#include <f16cintrin.h>
#include <shaintrin.h>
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
/* GCC's <immintrin.h> includes <x86gprintrin.h>, which has these. */
#if defined(__GNUC__) && !defined(__clang__)
#include <ia32intrin.h>
#endif
/* AVX-512, VPCLMULQDQ, VAES, VNNI and AVX-VNNI, last: the command line
 * leaves this include out until the translation unit names what it declares
 * (docs/design/avx512.md). */
#include <__bcc_avx512.h>
#endif
