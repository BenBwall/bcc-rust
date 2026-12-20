/* GNU vectors of 32 and 64 bytes at each place a call passes them, built
 * with no vector features, with -mavx2 or with -mavx512f: named arguments
 * between scalars, a result, unnamed arguments that `va_arg` reads, ten
 * arguments that outrun the registers, and the records and unions wrapping
 * one, and vectors of 128 and 256 bytes. Without the features the System V
 * psABI passes them in memory, and Clang returns a vector whole in up to
 * four of the function's widest registers (XMM0-XMM3, YMM0-YMM3 under AVX,
 * ZMM0-ZMM3 under AVX512F), where GCC returns it in memory. With CALLEE the definitions, otherwise the
 * calls; with WHOLE both. Each half links with the other compiler's build
 * of the other. ALWAYS_FAST skips the processor check, which the
 * interpreter cannot make. */
#include <stdarg.h>
#include <stdio.h>

typedef int V32 __attribute__((vector_size(32)));
typedef int V64 __attribute__((vector_size(64)));
typedef float F64 __attribute__((vector_size(64)));
typedef double D32 __attribute__((vector_size(32)));
typedef int V128 __attribute__((vector_size(128)));
typedef int V256 __attribute__((vector_size(256)));
struct S32 { V32 v; };
struct S64 { V64 v; };
union U32 { V32 v; int i; };
union U64 { V64 v; int i; };
struct P32 { V32 v; int tail; };

/* SHAPE(name, type, lanes, element, path to the lanes) */
#define SHAPES(SHAPE)                       \
  SHAPE(v32, V32, 8, int, x)                \
  SHAPE(v64, V64, 16, int, x)               \
  SHAPE(f64, F64, 16, float, x)             \
  SHAPE(d32, D32, 4, double, x)             \
  SHAPE(s32, struct S32, 8, int, x.v)       \
  SHAPE(s64, struct S64, 16, int, x.v)      \
  SHAPE(u32, union U32, 8, int, x.v)        \
  SHAPE(u64, union U64, 16, int, x.v)       \
  SHAPE(p32, struct P32, 8, int, x.v)       \
  SHAPE(v128, V128, 32, int, x)             \
  SHAPE(v256, V256, 64, int, x)

#define HELPERS(name, T, LANES, E, path)                                               \
  static T make_##name(int seed) {                                                 \
    T x;                                                                           \
    __builtin_memset(&x, 0, sizeof x);                                             \
    for (int i = 0; i < LANES; i++) path[i] = (E)(seed * 100 + i);                     \
    return x;                                                                      \
  }                                                                                \
  static unsigned hash_##name(T x) {                                               \
    unsigned h = 17;                                                               \
    for (int i = 0; i < LANES; i++) h = h * 31 + (unsigned)(long long)path[i];         \
    return h;                                                                      \
  }
SHAPES(HELPERS)

#define DECLARE(name, T, LANES, E, path)                                                \
  unsigned named_##name(int k, T a, double d, T b);                                 \
  T result_##name(int k);                                                           \
  unsigned unnamed_##name(int n, ...);                                              \
  unsigned ten_##name(int k, T a0, T a1, T a2, T a3, T a4, T a5, T a6, T a7, T a8, T a9);
SHAPES(DECLARE)

#if defined(CALLEE) || defined(WHOLE)
#define DEFINE(name, T, LANES, E, path)                                                 \
  unsigned named_##name(int k, T a, double d, T b) {                                \
    return hash_##name(a) * 3 + hash_##name(b) + k + (unsigned)d;                   \
  }                                                                                 \
  T result_##name(int k) { return make_##name(k); }                                 \
  unsigned unnamed_##name(int n, ...) {                                             \
    va_list ap;                                                                     \
    va_start(ap, n);                                                                \
    unsigned h = 0;                                                                 \
    for (int i = 0; i < n; i++) {                                                   \
      int k = va_arg(ap, int);                                                      \
      h = h * 7 + hash_##name(va_arg(ap, T)) + k;                                   \
    }                                                                               \
    va_end(ap);                                                                     \
    return h;                                                                       \
  }                                                                                 \
  unsigned ten_##name(int k, T a0, T a1, T a2, T a3, T a4, T a5, T a6, T a7, T a8, T a9) { \
    return hash_##name(a0) + hash_##name(a1) * 2 + hash_##name(a2) * 3 +            \
           hash_##name(a3) * 4 + hash_##name(a4) * 5 + hash_##name(a5) * 6 +        \
           hash_##name(a6) * 7 + hash_##name(a7) * 8 + hash_##name(a8) * 9 +        \
           hash_##name(a9) * 10 + k;                                                \
  }
SHAPES(DEFINE)
#endif

#if !defined(CALLEE) || defined(WHOLE)
#define CALL(name, T, LANES, E, path)                                                    \
  printf(#name " %u %u %u %u\n", named_##name(5, make_##name(1), 2.0, make_##name(2)), \
         hash_##name(result_##name(3)),                                              \
         unnamed_##name(3, 1, make_##name(1), 2, make_##name(2), 3, make_##name(3)), \
         ten_##name(9, make_##name(0), make_##name(1), make_##name(2), make_##name(3), \
                    make_##name(4), make_##name(5), make_##name(6), make_##name(7),   \
                    make_##name(8), make_##name(9)));

int main(void) {
#ifndef ALWAYS_FAST
  __builtin_cpu_init();
#if defined(__AVX512F__)
  if (!__builtin_cpu_supports("avx512f")) {
    printf("skip\n");
    return 0;
  }
#elif defined(__AVX2__)
  if (!__builtin_cpu_supports("avx2")) {
    printf("skip\n");
    return 0;
  }
#endif
#endif
  SHAPES(CALL)
  return 0;
}
#endif
