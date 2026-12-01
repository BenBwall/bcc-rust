/* The BMI, BMI2 and LZCNT intrinsics over special and pseudo-random
   operands: zero, all ones, every single bit and every low mask, and
   BEXTR controls and BZHI indexes 0 to 300, whose fields can exceed the
   operand's width. Each line hashes one intrinsic's results. Built with
   `-mbmi -mbmi2 -mlzcnt`; Clang's extra forms (`_mm_tzcnt_*`,
   `_bextr2_*` and, on x86-64, `_mulx_u32`) under `__clang__` only. */
#include <immintrin.h>
#include <stdio.h>

#define COUNT 300

static unsigned long long values[COUNT];
static unsigned long long state = 0x9E3779B97F4A7C15ull;

static unsigned long long next(void) {
  state ^= state << 13;
  state ^= state >> 7;
  state ^= state << 17;
  return state;
}

static void fill(void) {
  int i = 0, bit;
  values[i++] = 0;
  values[i++] = ~0ull;
  values[i++] = 0xFFFFFFFFull;
  values[i++] = 0xFFFFull;
  for (bit = 0; bit < 64; ++bit) {
    values[i++] = 1ull << bit;
    values[i++] = (1ull << bit) - 1;
  }
  while (i < COUNT) {
    unsigned long long r = next();
    switch (i % 4) {
    case 0: values[i] = r; break;
    case 1: values[i] = r & next(); break;
    case 2: values[i] = r & 0xFFFFFFFFull; break;
    default: values[i] = r >> (next() & 63); break;
    }
    ++i;
  }
}

static unsigned long long hash;
static const char *current;

static void start(const char *name) {
  hash = 1469598103934665603ull;
  current = name;
}

static void take(unsigned long long value) {
  hash = (hash ^ value) * 1099511628211ull;
}

static void finish(void) { printf("%-14s %016llx\n", current, hash); }

#define UNARY(NAME, T)                                                         \
  start(#NAME);                                                                \
  for (i = 0; i < COUNT; ++i)                                                  \
    take((unsigned long long)NAME((T)values[i]));                              \
  finish()

#define BINARY(NAME, T)                                                        \
  start(#NAME);                                                                \
  for (i = 0; i < COUNT; ++i)                                                  \
    for (j = 0; j < 8; ++j)                                                    \
      take((unsigned long long)NAME((T)values[i],                              \
                                    (T)values[(i * 7 + j * 101) % COUNT]));    \
  finish()

/* Bits 7:0 of the control run from 0 to 300 (so wrap past 255), bits 15:8
   take another value up to 300, and random bits lie above. */
#define CONTROL(NAME, T)                                                       \
  start(#NAME);                                                                \
  for (i = 0; i < COUNT; i += 10)                                              \
    for (j = 0; j <= 300; ++j)                                                 \
      take((unsigned long long)NAME(                                           \
          (T)values[i],                                                        \
          (T)(((values[(i + j) % COUNT] >> 16) << 16) | (unsigned)(j & 0xff) | \
              ((unsigned)((j * 37 + i) % 301 & 0xff) << 8))));                 \
  finish()

#define BEXTR3(NAME, T)                                                        \
  start(#NAME);                                                                \
  for (i = 0; i < COUNT; i += 20)                                              \
    for (j = 0; j <= 300; j += 7)                                              \
      for (k = 0; k <= 300; k += 11)                                           \
        take((unsigned long long)NAME((T)values[i], j, k));                    \
  finish()

#define MULX(NAME, T)                                                          \
  start(#NAME);                                                                \
  for (i = 0; i < COUNT; ++i)                                                  \
    for (j = 0; j < 8; ++j) {                                                  \
      T high;                                                                  \
      take(NAME((T)values[i], (T)values[(i * 7 + j * 101) % COUNT], &high));   \
      take(high);                                                              \
    }                                                                          \
  finish()

int main(void) {
  int i, j, k;
  fill();
  UNARY(__tzcnt_u16, unsigned short);
  UNARY(_tzcnt_u16, unsigned short);
  UNARY(__tzcnt_u32, unsigned int);
  UNARY(_tzcnt_u32, unsigned int);
  UNARY(__tzcnt_u64, unsigned long long);
  UNARY(_tzcnt_u64, unsigned long long);
  BINARY(__andn_u32, unsigned int);
  BINARY(_andn_u32, unsigned int);
  BINARY(__andn_u64, unsigned long long);
  BINARY(_andn_u64, unsigned long long);
  CONTROL(__bextr_u32, unsigned int);
  CONTROL(__bextr_u64, unsigned long long);
  BEXTR3(_bextr_u32, unsigned int);
  BEXTR3(_bextr_u64, unsigned long long);
  UNARY(__blsi_u32, unsigned int);
  UNARY(_blsi_u32, unsigned int);
  UNARY(__blsi_u64, unsigned long long);
  UNARY(_blsi_u64, unsigned long long);
  UNARY(__blsmsk_u32, unsigned int);
  UNARY(_blsmsk_u32, unsigned int);
  UNARY(__blsmsk_u64, unsigned long long);
  UNARY(_blsmsk_u64, unsigned long long);
  UNARY(__blsr_u32, unsigned int);
  UNARY(_blsr_u32, unsigned int);
  UNARY(__blsr_u64, unsigned long long);
  UNARY(_blsr_u64, unsigned long long);
  CONTROL(_bzhi_u32, unsigned int);
  CONTROL(_bzhi_u64, unsigned long long);
  BINARY(_pdep_u32, unsigned int);
  BINARY(_pdep_u64, unsigned long long);
  BINARY(_pext_u32, unsigned int);
  BINARY(_pext_u64, unsigned long long);
  MULX(_mulx_u64, unsigned long long);
  UNARY(__lzcnt16, unsigned short);
  UNARY(__lzcnt32, unsigned int);
  UNARY(_lzcnt_u32, unsigned int);
  UNARY(__lzcnt64, unsigned long long);
  UNARY(_lzcnt_u64, unsigned long long);
#ifdef __clang__
  UNARY(_mm_tzcnt_32, unsigned int);
  UNARY(_mm_tzcnt_64, unsigned long long);
  CONTROL(_bextr2_u32, unsigned int);
  CONTROL(_bextr2_u64, unsigned long long);
  MULX(_mulx_u32, unsigned int);
#endif
  return 0;
}
