#include <immintrin.h>
int printf(const char *, ...); /* no hosted headers: the tests run freestanding */
#include <stdint.h>
struct S { int a; char c[20]; };
static __m512i gv;
static int cbf(int x) { return x * 2; }
 __attribute__((target("avx512f,avx512bw"))) __attribute__((noinline)) void callee(int *out, const int *p) { _mm512_storeu_si512(out, _mm512_add_epi32(_mm512_loadu_si512(p), _mm512_set1_epi32(1))); }
__attribute__((target("sse4.2"))) __attribute__((noinline)) static void run(void) { int buf[16] = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}; int out[16]; int *p = buf; struct S s0 = {3}; (void)s0; (void)out; (void)p;
  __typeof__(callee(out, buf)) *volatile sink = 0; (void)sink;
  callee(out, buf); printf("%d\n", out[15]);
}
int main(void) { if (!__builtin_cpu_supports("avx512bw")) return 0; run(); return 0; }
