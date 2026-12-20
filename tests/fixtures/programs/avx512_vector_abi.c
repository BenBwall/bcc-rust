/* 64-byte vectors with AVX512F on the command line (-mavx512f) in each place
 * the System V psABI gives them (§3.2.3, __m512): arguments in %zmm0-%zmm7
 * and, once those are used, on the stack aligned to 64, mixed with scalar
 * and 32-byte arguments; a result in %zmm0; a record holding one vector,
 * which travels as the vector; unnamed vectors that `va_arg` reads from the
 * stack (§3.5.7); calls through pointers; and a static function only this
 * unit calls. With CALLEE the definitions, otherwise the calls; with WHOLE
 * both. Each half links with the other compiler's build of the other.
 * ALWAYS_FAST skips the processor check, which the interpreter cannot
 * make. */
#include <immintrin.h>
#include <stdarg.h>
#include <stdio.h>

struct wrap {
  __m512d v;
};
typedef __m512i (*binary)(__m512i, __m512i);

__m512i add16(__m512i a, __m512i b);
__m512 mix(double x, __m512 a, int k, __m256 q, __m512 b);
__m512i nine(__m512i a0, __m512i a1, __m512i a2, __m512i a3, __m512i a4, __m512i a5,
             __m512i a6, __m512i a7, __m512i a8, long long f);
struct wrap wrapped(struct wrap w, double x);
__m512i sum_va(int n, ...);
__m512i apply(binary f, __m512i a, __m512i b);
extern const binary table[1];

#if defined(CALLEE) || defined(WHOLE)
__m512i add16(__m512i a, __m512i b) { return _mm512_add_epi32(a, b); }

__m512 mix(double x, __m512 a, int k, __m256 q, __m512 b) {
  __m512 wide_q = _mm512_insertf32x4(_mm512_zextps256_ps512(q), _mm256_castps256_ps128(q), 3);
  return _mm512_add_ps(_mm512_mul_ps(a, _mm512_set1_ps((float)(x * k))), _mm512_add_ps(b, wide_q));
}

__m512i nine(__m512i a0, __m512i a1, __m512i a2, __m512i a3, __m512i a4, __m512i a5,
             __m512i a6, __m512i a7, __m512i a8, long long f) {
  __m512i sum = _mm512_add_epi64(_mm512_add_epi64(_mm512_add_epi64(a0, a1), _mm512_add_epi64(a2, a3)),
                                 _mm512_add_epi64(_mm512_add_epi64(a4, a5), _mm512_add_epi64(a6, a7)));
  return _mm512_add_epi64(_mm512_sub_epi64(sum, a8), _mm512_set1_epi64(f));
}

struct wrap wrapped(struct wrap w, double x) {
  w.v = _mm512_mul_pd(w.v, _mm512_set1_pd(x));
  return w;
}

/* Pairs of an int and a vector, the vectors always on the stack. */
__m512i sum_va(int n, ...) {
  va_list ap;
  va_start(ap, n);
  __m512i sum = _mm512_setzero_si512();
  for (int i = 0; i < n; i++) {
    int scale = va_arg(ap, int);
    __m512i v = va_arg(ap, __m512i);
    sum = _mm512_add_epi32(sum, _mm512_mullo_epi32(v, _mm512_set1_epi32(scale)));
  }
  va_end(ap);
  return sum;
}

__m512i apply(binary f, __m512i a, __m512i b) { return f(_mm512_slli_epi32(a, 1), b); }

/* Reached through a pointer: the address escapes to the caller's table. */
static __m512i xor16(__m512i a, __m512i b) { return _mm512_xor_si512(a, b); }
const binary table[1] = {xor16};
#endif

#if !defined(CALLEE) || defined(WHOLE)
static void print(const char *name, const void *p, int n) {
  const unsigned char *b = p;
  printf("%s:", name);
  for (int i = n - 1; i >= 0; i--) printf("%02x", b[i]);
  printf("\n");
}

/* Only this unit calls it; it passes them in ZMM registers all the same. */
static __attribute__((noinline)) __m512i twice(__m512i a, int n) {
  return n ? twice(_mm512_add_epi32(a, a), n - 1) : a;
}

/* Called back from the other half, through a pointer. */
static __m512i sub16(__m512i a, __m512i b) { return _mm512_sub_epi32(a, b); }

static void run(void) {
  __m512i a = _mm512_setr_epi32(1, -2, 3, -4, 5, -6, 7, 0x7fffffff, 9, 10, 11, 12, 13, 14, 15, 16);
  __m512i b = _mm512_set1_epi32(1000);
  __m512i sum = add16(a, b);
  print("add16", &sum, 64);
  __m512 m = mix(2.5, _mm512_set1_ps(-1.5f), 3, _mm256_setr_ps(1, 2, 4, 8, 16, 32, 64, 128),
                 _mm512_set1_ps(0.25f));
  print("mix", &m, 64);
  __m512i v[9];
  for (int i = 0; i < 9; i++) v[i] = _mm512_setr_epi64(i, i * 3, -i, i << 20, 7, -7, i * i, 1);
  __m512i n = nine(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], 77);
  print("nine", &n, 64);
  struct wrap w = wrapped((struct wrap){_mm512_setr_pd(1, -2, 3.5, -4, 5, 6, 0.25, 8)}, 1.5);
  print("wrapped", &w, 64);
  __m512i s = sum_va(3, 2, v[1], -1, v[2], 5, v[3]);
  print("sum_va", &s, 64);
  __m512i applied = apply(sub16, a, b);
  print("apply", &applied, 64);
  __m512i x = table[0](a, b);
  print("table", &x, 64);
  __m512i doubled = twice(v[3], 3);
  print("twice", &doubled, 64);
}

int main(void) {
#ifndef ALWAYS_FAST
  __builtin_cpu_init();
  if (!__builtin_cpu_supports("avx512f")) {
    printf("skip\n");
    return 0;
  }
#endif
  run();
  return 0;
}
#endif
