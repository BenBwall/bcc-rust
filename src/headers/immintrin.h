/* bcc x86 intrinsic resource umbrella. SSE2 baseline; declarations and
 * target-attributed bodies through AVX2 are available to the front end,
 * with BMI, BMI2, LZCNT and `_xgetbv` of XSAVE. */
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
#include <bmiintrin.h>
#include <bmi2intrin.h>
#include <lzcntintrin.h>
#include <xsaveintrin.h>
#endif
