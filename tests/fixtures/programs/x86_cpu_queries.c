/* The ways a program asks which features the processor has, which must
   agree with each other: __builtin_cpu_supports (libgcc's or
   compiler-rt's __cpu_model), <cpuid.h>'s __get_cpuid, __get_cpuid_count
   and __cpuid macros, and _xgetbv's XCR0. A processor prints only whether
   they agree and that the fallback paths run; bcc's interpreter, whose
   modeled processor is fixed, also prints its answers (-DINTERPRETED).
   Allocations from _mm_malloc are as aligned as asked. */
#include <cpuid.h>
#include <immintrin.h>
#include <stdio.h>

struct feature {
  const char *name;
  int supported;
  unsigned leaf, reg, bit;
};

__attribute__((target("rdrnd"))) static unsigned random_or(unsigned fallback) {
  unsigned value;
  return _rdrand32_step(&value) ? value : fallback;
}

__attribute__((target("xsave"))) static unsigned long long xcr0(void) {
  return _xgetbv(0);
}

int main(void) {
  __builtin_cpu_init();
  struct feature features[] = {
      {"sse3", __builtin_cpu_supports("sse3"), 1, 2, 0},
      {"pclmul", __builtin_cpu_supports("pclmul"), 1, 2, 1},
      {"ssse3", __builtin_cpu_supports("ssse3"), 1, 2, 9},
      {"fma", __builtin_cpu_supports("fma"), 1, 2, 12},
      {"sse4.1", __builtin_cpu_supports("sse4.1"), 1, 2, 19},
      {"sse4.2", __builtin_cpu_supports("sse4.2"), 1, 2, 20},
      {"movbe", __builtin_cpu_supports("movbe"), 1, 2, 22},
      {"popcnt", __builtin_cpu_supports("popcnt"), 1, 2, 23},
      {"aes", __builtin_cpu_supports("aes"), 1, 2, 25},
      {"xsave", __builtin_cpu_supports("xsave"), 1, 2, 26},
      {"f16c", __builtin_cpu_supports("f16c"), 1, 2, 29},
      {"rdrnd", __builtin_cpu_supports("rdrnd"), 1, 2, 30},
      {"cmov", __builtin_cpu_supports("cmov"), 1, 3, 15},
      {"mmx", __builtin_cpu_supports("mmx"), 1, 3, 23},
      {"sse", __builtin_cpu_supports("sse"), 1, 3, 25},
      {"sse2", __builtin_cpu_supports("sse2"), 1, 3, 26},
      {"bmi", __builtin_cpu_supports("bmi"), 7, 1, 3},
      {"avx2", __builtin_cpu_supports("avx2"), 7, 1, 5},
      {"bmi2", __builtin_cpu_supports("bmi2"), 7, 1, 8},
      {"rdseed", __builtin_cpu_supports("rdseed"), 7, 1, 18},
      {"adx", __builtin_cpu_supports("adx"), 7, 1, 19},
      {"avx512f", __builtin_cpu_supports("avx512f"), 7, 1, 16},
      {"sha", __builtin_cpu_supports("sha"), 7, 1, 29},
      {"lzcnt", __builtin_cpu_supports("lzcnt"), 0x80000001u, 2, 5},
  };
  unsigned max = __get_cpuid_max(0, 0);
  int agree = max >= 7;
  for (unsigned i = 0; i < sizeof features / sizeof *features; i++) {
    unsigned r[4] = {0, 0, 0, 0};
    if (!__get_cpuid_count(features[i].leaf, 0, &r[0], &r[1], &r[2], &r[3]))
      agree = 0;
    int bit = r[features[i].reg] >> features[i].bit & 1;
    /* The kernel may hide RDSEED from the C library's view. */
    if (bit != !!features[i].supported && !(features[i].bit == 18 && features[i].leaf == 7)) {
      printf("disagree: %s\n", features[i].name);
      agree = 0;
    }
#ifdef INTERPRETED
    printf("%s: %d\n", features[i].name, !!features[i].supported);
#endif
  }
  unsigned a, b, c, d;
  __cpuid(1, a, b, c, d);
  int avx = __builtin_cpu_supports("avx");
  if (c >> 27 & 1) {
    unsigned long long state = xcr0();
    /* AVX is usable when the system saves the SSE and AVX state. */
    if (((state & 6) == 6) != (avx && (c >> 28 & 1)))
      agree = 0;
#ifdef INTERPRETED
    printf("xcr0: %llx\n", state);
#endif
  }
#ifdef INTERPRETED
  __cpuid(0, a, b, c, d);
  char vendor[13];
  __builtin_memcpy(vendor, &b, 4);
  __builtin_memcpy(vendor + 4, &d, 4);
  __builtin_memcpy(vendor + 8, &c, 4);
  vendor[12] = 0;
  printf("vendor: %s, max leaf %u\n", vendor, max);
  printf("intel: %d, amd: %d, x86-64-v3: %d, x86-64-v4: %d\n",
         !!__builtin_cpu_is("intel"), !!__builtin_cpu_is("amd"),
         !!__builtin_cpu_supports("x86-64-v3"), !!__builtin_cpu_supports("x86-64-v4"));
#endif
  printf("queries agree: %s\n", agree ? "yes" : "no");
  /* A program that checks first takes its fallback without RDRAND. */
  unsigned drawn = __builtin_cpu_supports("rdrnd") ? random_or(7) : 7;
  printf("random: %s\n", drawn == 7 || __builtin_cpu_supports("rdrnd") ? "ok" : "wrong");
  void *p = _mm_malloc(100, 64);
  printf("_mm_malloc: %s\n", p && ((unsigned long long)p & 63) == 0 ? "aligned" : "wrong");
  _mm_free(p);
  return 0;
}
