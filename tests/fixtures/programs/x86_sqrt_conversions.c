/* The SSE and SSE2 square roots and conversions to integers are their
 * instructions (SQRTPS, SQRTSS, SQRTPD, SQRTSD, CVTPS2DQ, CVTTPS2DQ,
 * CVTPD2DQ, CVTTPD2DQ, CVTSS2SI, CVTSD2SI and their kin), not library
 * calls: a negative lane gives the default NaN and leaves `errno` alone,
 * a conversion rounds as MXCSR's rounding mode says, and NaN and
 * out-of-range lanes give the integer indefinite and raise FE_INVALID.
 *
 * Each operation runs on special inputs (signed zeros and subnormals,
 * infinities, NaNs with payloads, negative numbers, halfway cases and the
 * edges of the 32- and 64-bit integers), with the other lanes the next
 * inputs, in each rounding mode `fesetround` selects, and prints the
 * result's bits, `errno`, and FE_INVALID and FE_INEXACT. Compared with the
 * builds of GCC and the pinned Clang. NO_FENV keeps the default rounding
 * mode and prints no flags, for the interpreter, which models neither. */
#include <emmintrin.h>
#include <errno.h>
#include <fenv.h>
#include <stdio.h>
#include <string.h>

static const unsigned floats[] = {
    0x00000000u, 0x80000000u, 0x00000001u, 0x807FFFFFu, 0x7F800000u, 0xFF800000u,
    0x7FC01234u, 0xFFA00001u, 0x7F800001u, 0xBF800000u, 0xC0800000u, 0x40000000u,
    0x3F000000u, 0x3FC00000u, 0x40200000u, 0xC0200000u, 0xBF000000u, 0x3F400000u,
    0x4EFFFFFFu, 0x4F000000u, 0xCF000000u, 0xCF000001u, 0x4AFFFFFFu, 0x5EFFFFFFu,
    0x5F000000u, 0xDF000000u, 0xDF000001u, 0x3EAAAAABu, 0x40490FDBu, 0x4F800000u,
};
static const unsigned long long doubles[] = {
    0x0000000000000000ull, 0x8000000000000000ull, 0x0000000000000001ull,
    0x800FFFFFFFFFFFFFull, 0x7FF0000000000000ull, 0xFFF0000000000000ull,
    0x7FF8000000001234ull, 0xFFF4000000000001ull, 0x7FF0000000000001ull,
    0xBFF0000000000000ull, 0xC010000000000000ull, 0x4000000000000000ull,
    0x3FE0000000000000ull, 0x3FF8000000000000ull, 0x4004000000000000ull,
    0xC004000000000000ull, 0xBFE0000000000000ull, 0x41DFFFFFFFC00000ull,
    0x41DFFFFFFFE00000ull, 0x41E0000000000000ull, 0xC1E0000000000000ull,
    0xC1E0000000100000ull, 0xC1E0000000200000ull, 0x432FFFFFFFFFFFFFull,
    0x43DFFFFFFFFFFFFFull, 0x43E0000000000000ull, 0xC3E0000000000000ull,
    0xC3E0000000000001ull, 0x3FD5555555555555ull, 0x400921FB54442D18ull,
};
#define FLOATS (int)(sizeof floats / sizeof *floats)
#define DOUBLES (int)(sizeof doubles / sizeof *doubles)

/* Read through volatile objects, so that no optimizer moves an operation
 * across a change of rounding mode or a test of the flags. */
static volatile __m128 vf;
static volatile __m128d vd;
static volatile __m128 sinkf;
static volatile __m128d sinkd;
static volatile __m128i sinki;
static volatile long long sinkl;

static __m128 lanes_f(int i) {
  float x[4];
  for (int k = 0; k < 4; k++) {
    unsigned bits = floats[(i + k) % FLOATS];
    memcpy(&x[k], &bits, 4);
  }
  return _mm_setr_ps(x[0], x[1], x[2], x[3]);
}

static __m128d lanes_d(int i) {
  double x[2];
  for (int k = 0; k < 2; k++) {
    unsigned long long bits = doubles[(i + k) % DOUBLES];
    memcpy(&x[k], &bits, 8);
  }
  return _mm_setr_pd(x[0], x[1]);
}

static void begin(void) {
  errno = 0;
#ifndef NO_FENV
  feclearexcept(FE_ALL_EXCEPT);
#endif
}

/* `name`, the result's 16 bytes as 32-bit words, `errno` and the flags. */
static void end(const char *name, const void *result, int bytes) {
  int saved = errno;
  unsigned words[4] = {0};
  memcpy(words, result, bytes);
#ifndef NO_FENV
  int flags = (fetestexcept(FE_INVALID) ? 1 : 0) | (fetestexcept(FE_INEXACT) ? 2 : 0);
#endif
  printf(" %s", name);
  for (int k = 0; k < bytes / 4; k++)
    printf(" %08x", words[k]);
  printf(" e%d", saved);
#ifndef NO_FENV
  printf(" f%d", flags);
#endif
  printf("\n");
}

static void floats_at(int i) {
  __m128 x = lanes_f(i);
  __m128 r;
  __m128i n;
  long long l;
  int s;

  vf = x;
  begin();
  r = _mm_sqrt_ps(vf);
  sinkf = r;
  end("sqrt_ps", &r, 16);

  vf = x;
  begin();
  r = _mm_sqrt_ss(vf);
  sinkf = r;
  end("sqrt_ss", &r, 16);

  vf = x;
  begin();
  n = _mm_cvtps_epi32(vf);
  sinki = n;
  end("cvtps_epi32", &n, 16);

  vf = x;
  begin();
  n = _mm_cvttps_epi32(vf);
  sinki = n;
  end("cvttps_epi32", &n, 16);

  vf = x;
  begin();
  s = _mm_cvtss_si32(vf);
  sinkl = s;
  end("cvtss_si32", &s, 4);

  vf = x;
  begin();
  s = _mm_cvttss_si32(vf);
  sinkl = s;
  end("cvttss_si32", &s, 4);

  vf = x;
  begin();
  l = _mm_cvtss_si64(vf);
  sinkl = l;
  end("cvtss_si64", &l, 8);

  vf = x;
  begin();
  l = _mm_cvttss_si64(vf);
  sinkl = l;
  end("cvttss_si64", &l, 8);
}

static void doubles_at(int i) {
  __m128d x = lanes_d(i);
  __m128d r;
  __m128i n;
  long long l;
  int s;

  vd = x;
  begin();
  r = _mm_sqrt_pd(vd);
  sinkd = r;
  end("sqrt_pd", &r, 16);

  vd = x;
  begin();
  r = _mm_sqrt_sd(_mm_set1_pd(-3.0), vd);
  sinkd = r;
  end("sqrt_sd", &r, 16);

  vd = x;
  begin();
  n = _mm_cvtpd_epi32(vd);
  sinki = n;
  end("cvtpd_epi32", &n, 16);

  vd = x;
  begin();
  n = _mm_cvttpd_epi32(vd);
  sinki = n;
  end("cvttpd_epi32", &n, 16);

  vd = x;
  begin();
  s = _mm_cvtsd_si32(vd);
  sinkl = s;
  end("cvtsd_si32", &s, 4);

  vd = x;
  begin();
  s = _mm_cvttsd_si32(vd);
  sinkl = s;
  end("cvttsd_si32", &s, 4);

  vd = x;
  begin();
  l = _mm_cvtsd_si64(vd);
  sinkl = l;
  end("cvtsd_si64", &l, 8);

  vd = x;
  begin();
  l = _mm_cvttsd_si64(vd);
  sinkl = l;
  end("cvttsd_si64", &l, 8);
}

int main(void) {
#ifdef NO_FENV
  static const int modes[] = {0};
  static const char *const names[] = {"nearest"};
#else
  static const int modes[] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
  static const char *const names[] = {"nearest", "downward", "upward", "towardzero"};
#endif
  for (unsigned m = 0; m < sizeof modes / sizeof *modes; m++) {
#ifndef NO_FENV
    fesetround(modes[m]);
#endif
    for (int i = 0; i < FLOATS; i++) {
      printf("%s float %d\n", names[m], i);
      floats_at(i);
    }
    for (int i = 0; i < DOUBLES; i++) {
      printf("%s double %d\n", names[m], i);
      doubles_at(i);
    }
  }
#ifndef NO_FENV
  fesetround(FE_TONEAREST);
#endif
  return 0;
}
