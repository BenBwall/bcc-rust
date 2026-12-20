/* A `static` function taking and returning a 64-byte vector, reached
 * from another object in each way a C program can give it out: through a
 * table its forward declaration fills, a returned pointer, a callback, an
 * alias, and an assembler name. With CALLEE the definitions, otherwise the
 * calls; each half links with the other compiler's build of the other, so
 * both must pass the vector in ZMM registers, as the psABI says under
 * AVX512F. ALWAYS_FAST skips the processor check, which the interpreter
 * cannot make. */
#include <stdio.h>

typedef int V __attribute__((vector_size(64)));
typedef V (*unary)(V);

#ifdef CALLEE
static V add1(V);
unary const table[1] = {add1};
static __attribute__((noinline)) V add1(V x) { return x + 1; }

static __attribute__((noinline)) V add2(V x) { return x + 2; }
unary returned(void) { return add2; }

static __attribute__((noinline)) V add3(V x) { return x + 3; }
V call_back(V (*apply)(unary, V), V x) { return apply(add3, x); }

static __attribute__((noinline)) V add4(V x) { return x + 4; }
extern V aliased(V) __attribute__((alias("add4")));

static __attribute__((used, noinline)) V add5(V x) { return x + 5; }
__asm__(".globl named\n.set named, add5");
#else
extern unary const table[1];
unary returned(void);
V call_back(V (*apply)(unary, V), V x);
V aliased(V);
V named(V);

static V apply(unary f, V x) { return f(x); }

static void print(const char *name, V v) { printf("%s %d %d\n", name, v[0], v[15]); }

int main(void) {
#ifndef ALWAYS_FAST
  __builtin_cpu_init();
  if (!__builtin_cpu_supports("avx512f")) {
    printf("skip\n");
    return 0;
  }
#endif
  V a = {10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20};
  print("table", table[0](a));
  print("returned", returned()(a));
  print("callback", call_back(apply, a));
  print("alias", aliased(a));
  print("asm", named(a));
  return 0;
}
#endif
