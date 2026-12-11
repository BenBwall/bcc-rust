/* GCC's -fsso-struct: the scalar storage order of the structures and unions
   that name none, which `#pragma scalar_storage_order default` returns to.
   GNU extension: GCC manual, "Options Controlling C Dialect". */
#include <stdio.h>
#include <string.h>

static void dump(const char *name, const void *object, unsigned size) {
  const unsigned char *bytes = object;
  printf("%s:", name);
  for (unsigned i = 0; i < size; i++)
    printf(" %02x", bytes[i]);
  printf("\n");
}

struct Unnamed {
  int i;
  unsigned bits : 12;
  unsigned rest : 4;
  struct {
    short s;
  } inner;
  union {
    int u;
  };
};

struct __attribute__((scalar_storage_order("little-endian"))) Little {
  int i;
};

struct __attribute__((scalar_storage_order("big-endian"))) Big {
  int i;
};

#pragma scalar_storage_order big-endian
struct PragmaBig {
  int i;
};
#pragma scalar_storage_order little-endian
struct PragmaLittle {
  int i;
};
#pragma scalar_storage_order default
struct PragmaDefault {
  int i;
};

static struct Unnamed static_unnamed = {0x12345678, 0xabc, 5, {0x1234}, {0x12345678}};

int main(void) {
  struct Unnamed unnamed;
  memset(&unnamed, 0, sizeof unnamed);
  unnamed.i = 0x12345678;
  unnamed.bits = 0xabc;
  unnamed.rest = 5;
  unnamed.inner.s = 0x1234;
  unnamed.u = 0x12345678;
  struct Little little = {0x12345678};
  struct Big big = {0x12345678};
  struct PragmaBig pragma_big = {0x12345678};
  struct PragmaLittle pragma_little = {0x12345678};
  struct PragmaDefault pragma_default = {0x12345678};
  dump("static unnamed", &static_unnamed, sizeof static_unnamed);
  dump("unnamed", &unnamed, sizeof unnamed);
  dump("little", &little, sizeof little);
  dump("big", &big, sizeof big);
  dump("pragma big", &pragma_big, sizeof pragma_big);
  dump("pragma little", &pragma_little, sizeof pragma_little);
  dump("pragma default", &pragma_default, sizeof pragma_default);
  printf("%x %x %x %x %x\n", unnamed.i + static_unnamed.i, unnamed.bits,
         unnamed.rest, unnamed.inner.s, pragma_default.i);
  return 0;
}
