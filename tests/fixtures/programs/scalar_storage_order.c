/* GCC's scalar_storage_order attribute and pragma: the bytes each access
   stores and the values each access reads, for every scalar kind, for
   bit-fields, arrays, nested records and unions, in static and automatic
   objects. Clang ignores the attribute and the pragma, so the same program
   prints the target's order there. Lines starting "x86:" use types whose
   layout wasm32 does not share.
   GNU extension: GCC manual, "Common Type Attributes" and "Scalar Storage
   Order Pragmas". */
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

#define BE __attribute__((scalar_storage_order("big-endian")))
#define LE __attribute__((scalar_storage_order("little-endian")))

static void dump(const char *name, const void *object, unsigned size) {
  const unsigned char *bytes = object;
  printf("%s:", name);
  for (unsigned i = 0; i < size; i++)
    printf(" %02x", bytes[i]);
  printf("\n");
}

enum E { EA = 0x11223344 };

struct BE Scalars {
  char c;
  _Bool b;
  short s;
  int i;
  long long ll;
  enum E e;
  float f;
  double d;
  _Complex float cf;
  _Complex double cd;
};

struct BE Bits {
  unsigned a : 3;
  unsigned b : 7;
  unsigned c : 22;
  int d : 5;
  long long e : 40;
  char f : 2;
  _Bool g : 1;
  unsigned short h : 9;
};

struct BE Wide {
  unsigned long long a : 29, b : 4, c : 31;
};

union BE BitUnion {
  unsigned a : 5;
  unsigned b : 12;
  unsigned long long c : 40;
  int i;
};

struct BE __attribute__((packed)) Packed {
  char c;
  unsigned x : 13;
  int i;
  unsigned y : 30;
  short s;
  unsigned long long z : 63;
};

struct BE Zero {
  int : 0;
  int a : 4;
  int : 3;
  int b : 9;
};

struct BE Signed {
  int a : 7;
  signed char b : 3;
  long long c : 33;
};

struct BE Arrays {
  short a[3];
  int m[2][2];
  char s[5];
  struct {
    int x;
  } in[2];
  struct LE {
    int y;
  } le;
  struct BE {
    int z;
  } be;
  union {
    int u;
    char c[4];
  } un;
  int tail[];
};

union BE Union {
  int i;
  short s;
  char c[4];
  float f;
};

struct BE Volatile {
  volatile int v;
  const int c;
  volatile unsigned bf : 12;
  unsigned rest : 20;
};

struct BE Flexible {
  int n;
  short f[];
};

#pragma scalar_storage_order big-endian
struct Pragma {
  int i;
  struct {
    int j;
  } in;
  union {
    int k;
  };
  int a[2];
};
#pragma scalar_storage_order little-endian
struct PragmaLittle {
  int i;
};
#pragma scalar_storage_order default
struct PragmaDefault {
  int i;
};

struct BE LE Last1 {
  int i;
};
struct LE BE Last2 {
  int i;
};
struct LE Last3 {
  int i;
} BE;
struct BE LE Last4 {
  int i;
} LE BE;
struct __attribute__((scalar_storage_order("little-endian"),
                      scalar_storage_order("big-endian"))) Last5 {
  int i;
} __attribute__((scalar_storage_order("big-endian"),
                 scalar_storage_order("little-endian")));

struct BE Inner {
  int i;
  short s;
};
struct Outer {
  struct Inner in;
  int n;
  struct Inner arr[2];
};

struct BE Strings {
  int w[3];
  unsigned short u[3];
  char c[4];
};

/* Static objects. */
static struct Scalars static_scalars = {.s = 0x1234,
                                        .i = 0x12345678,
                                        .ll = 0x0102030405060708,
                                        .e = EA,
                                        .f = 1.0f,
                                        .d = -2.5,
                                        .cf = 1.0f + 2.0fi,
                                        .cd = 3.0 - 4.0i,
                                        .b = 1,
                                        .c = 0x7f};
static struct Bits static_bits = {5, 0x55, 0x2abcde, -3, 0x123456789a, 1, 1, 0x155};
static struct Arrays static_arrays = {
    {1, 2, 3}, {{1, 2}, {3, 4}}, "abcd", {{5}, {6}}, {7}, {8}, {9}};
static struct Flexible static_flexible = {2, {1, 2}};
static struct Pragma static_pragma = {0x12345678, {0x12345678}, {0x12345678}, {1, 2}};
static struct Outer static_outer = {{0x12345678, 0x1234},
                                    0x12345678,
                                    {[1] = {.s = 0x4321, .i = 0x1020304}}};
static struct Strings static_strings = {L"ab", u"cd", "xyz"};
static union Union static_union = {0x12345678};
static union Union static_union_float = {.f = 1.0f};
static struct Wide static_wide = {23, 9, 0x12345678};
static struct Packed static_packed = {1, 0x1abc, 0x12345678, 0x2abcdef1, 0x1234,
                                      0x123456789abcdef1};
static const struct Inner constant_inner = {0x0a0b0c0d, 0x0e0f};

/* A cast to a union stores its member in the order of the union that holds
   it, at every depth of nested casts. */
union BE CastInner {
  unsigned n;
};
union CastOuter {
  union CastInner i;
};
union BE CastReverse {
  union CastInner i;
  unsigned m;
};
union CastNative {
  unsigned n;
};
union BE CastHolder {
  union CastNative i;
};
static union CastOuter static_cast_outer =
    (union CastOuter)(union CastInner)0x01020304u;
static union CastReverse static_cast_reverse =
    (union CastReverse)(union CastInner)0x01020304u;
static union CastHolder static_cast_holder =
    (union CastHolder)(union CastNative)0x01020304u;

struct BE PointerForms {
  unsigned a[3];
  unsigned m[2][2];
  _Complex int z;
  volatile _Complex float vz;
};

/* GCC reads and writes an element through a pointer into a reverse array in
   reverse order where it folds the indirection to the element: the pointer
   is the array's decay or address moved by integer constants. */
static void pointer_forms(void) {
  struct PointerForms f;
  volatile int one = 1;
  int i = one;
  memset(&f, 0, sizeof f);
  *(f.a + 1) = 0x01020304;
  *(2 + f.a) = 0x05060708;
  *f.a = 0x090a0b0c;
  dump("pointer forms a", f.a, sizeof f.a);
  printf("pointer forms a read: %x %x %x %x\n", *(f.a + 2 - 1), (f.a + 2)[0],
         *(*&f.a + 1), (&f.a)[0][2]);
  **&f.m[1] = 0x11121314;
  **(&f.m[0] + 1) += 1;
  *(f.m[0] + 1) = 0x15161718;
  (*(f.m + i))[0] = 0x191a1b1c;
  dump("pointer forms m", f.m, sizeof f.m);
  /* A row reached through the decay of the whole matrix is read in the
     target's order, after GCC's warning. */
  printf("pointer forms m read: %x %x %x %x\n", **(f.m + 1), *(*(f.m + 1) + 0),
         (*(f.m + i))[1], *f.m[1]);
  struct PointerForms *p = &f;
  (i ? p->m : p->m)[1][1] = 0x21222324;
  (one, p->m)[0][1] = 0x25262728;
  ({ p->m; })[0][0] = 0x292a2b2c;
  dump("pointer forms selected", f.m, sizeof f.m);
  /* A pointer object holds no order. */
  unsigned *q = f.a;
  q[1] = 0x31323334;
  dump("pointer forms object", f.a, sizeof f.a);
  printf("pointer forms object read: %x\n", *q);
  /* GCC takes the address of a part of a reverse complex scalar, and reads
     it in the target's order through the pointer. */
  f.z = 0x01020304 + 0x05060708i;
  const int *real = &__real__ f.z;
  printf("pointer forms complex: %x %x\n", *real, __imag__ f.z);
  f.vz = 1.5f + 2.5fi;
  __imag__ f.vz += 1.0f;
  __real__ f.vz = 0.5f;
  dump("pointer forms volatile", (const char *)&f + offsetof(struct PointerForms, vz),
       sizeof f.vz);
  printf("pointer forms volatile read: %g %g\n", (double)__real__ f.vz,
         (double)__imag__ f.vz);
}

static int sum(int count, ...) {
  va_list arguments;
  va_start(arguments, count);
  struct Pragma first = va_arg(arguments, struct Pragma);
  struct Inner second = va_arg(arguments, struct Inner);
  va_end(arguments);
  return first.i + first.in.j + first.a[1] + second.i + second.s;
}

static struct Inner make(int i, short s) {
  struct Inner made = {i, s};
  return made;
}

static int take(struct Inner by_value, struct Inner *by_pointer) {
  by_value.i += by_pointer->i;
  by_pointer->s = (short)by_value.i;
  return by_value.i;
}

__attribute__((noinline)) static int read_through(const struct Inner *p) {
  return p->i * 3 + p->s;
}

int main(void) {
  dump("static scalars", &static_scalars, sizeof static_scalars);
  dump("static bits", &static_bits, sizeof static_bits);
  dump("static arrays", &static_arrays, sizeof static_arrays);
  dump("static flexible", &static_flexible, sizeof static_flexible + 4);
  dump("static pragma", &static_pragma, sizeof static_pragma);
  dump("static outer", &static_outer, sizeof static_outer);
  dump("static strings", &static_strings, sizeof static_strings);
  dump("static union", &static_union, sizeof static_union);
  dump("static cast outer", &static_cast_outer, sizeof static_cast_outer);
  dump("static cast reverse", &static_cast_reverse,
       sizeof static_cast_reverse);
  dump("static cast holder", &static_cast_holder, sizeof static_cast_holder);
  printf("static casts read: %x %x %x\n", static_cast_outer.i.n,
         static_cast_reverse.i.n, static_cast_holder.i.n);
  pointer_forms();
  dump("static union float", &static_union_float, sizeof static_union_float);
  dump("static wide", &static_wide, sizeof static_wide);
  dump("static packed", &static_packed, sizeof static_packed);
  printf("static reads: %x %x %llx %x %g %g %g %g %d %d\n", static_scalars.s,
         static_scalars.i, static_scalars.ll, (unsigned)static_scalars.e,
         (double)static_scalars.f, static_scalars.d,
         (double)__real__ static_scalars.cf, __imag__ static_scalars.cd,
         static_scalars.b, static_scalars.c);
  printf("static strings read: %x %x %c\n", static_strings.w[0],
         static_strings.u[1], static_strings.c[1]);
  printf("constant: %x %x %d\n", constant_inner.i, constant_inner.s,
         read_through(&constant_inner));

  /* Scalars, written one at a time. */
  struct Scalars a;
  memset(&a, 0, sizeof a);
  a.c = 0x12;
  a.b = 1;
  a.s = 0x1234;
  a.i = 0x12345678;
  a.ll = 0x0102030405060708;
  a.e = EA;
  a.f = 1.0f;
  a.d = 1.0;
  a.cf = 1.0f + 2.0fi;
  a.cd = 1.0 + 2.0i;
  dump("scalars", &a, sizeof a);
  printf("sizes: %u %u\n", (unsigned)sizeof a, (unsigned)_Alignof(struct Scalars));
  struct Scalars a2 = a;
  a2.i += 1;
  a2.s++;
  --a2.ll;
  a2.d *= 2;
  a2.f = a2.f + (float)a2.i;
  a2.cf *= 2;
  __real__ a2.cd = 7.0;
  __imag__ a2.cd += 1.0;
  a2.e = (enum E)(a2.e >> 8);
  a2.b ^= 1;
  a2.c <<= 1;
  int old = a2.i++;
  int new = ++a2.i;
  dump("updated", &a2, sizeof a2);
  printf("updated reads: %d %d %lld %g %g %g %g %g %g %x %d %d %d %d\n", a2.i,
         a2.s, a2.ll, a2.d, (double)a2.f, (double)__real__ a2.cf,
         (double)__imag__ a2.cf, __real__ a2.cd, __imag__ a2.cd, (unsigned)a2.e,
         a2.b, a2.c, old, new);
  printf("conditions: %d %d %d\n", a2.s ? 1 : 2, a2.b ? 1 : 2,
         a.i == 0x12345678 && a.s < a.i);

  /* Bit-fields. */
  struct Bits b;
  memset(&b, 0, sizeof b);
  b.a = 5;
  b.b = 0x55;
  b.c = 0x2abcde;
  b.d = -3;
  b.e = 0x123456789a;
  b.f = 1;
  b.g = 1;
  b.h = 0x155;
  dump("bits", &b, sizeof b);
  printf("bits read: %d %d %x %d %llx %d %d %x\n", b.a, b.b, b.c, b.d,
         (long long)b.e, b.f, b.g, b.h);
  b.a++;
  b.b += 3;
  b.c |= 1;
  b.d = -b.d;
  b.e >>= 4;
  b.f--;
  b.g = !b.g;
  int assigned = (b.h = 0x3ff);
  dump("bits updated", &b, sizeof b);
  printf("bits updated read: %d %d %x %d %llx %d %d %x %d\n", b.a, b.b, b.c,
         b.d, (long long)b.e, b.f, b.g, b.h, assigned);
  struct Wide w;
  memset(&w, 0, sizeof w);
  w.a = 23;
  w.b = 9;
  w.c = 0x12345678;
  dump("wide", &w, sizeof w);
  w.a++;
  w.b += 3;
  w.c |= 1;
  printf("wide read: %x %x %x %d\n", (unsigned)w.a, (unsigned)w.b,
         (unsigned)w.c, w.a ? 10 : 20);
  union BitUnion bu;
  memset(&bu, 0, sizeof bu);
  bu.a = 0x15;
  dump("bit union a", &bu, sizeof bu);
  bu.b = 0xabc;
  dump("bit union b", &bu, sizeof bu);
  bu.c = 0x123456789a;
  dump("bit union c", &bu, sizeof bu);
  printf("bit union read: %x %x %x\n", bu.a, bu.b, bu.i);
  struct Packed k;
  memset(&k, 0, sizeof k);
  k.c = 1;
  k.x = 0x1abc;
  k.i = 0x12345678;
  k.y = 0x2abcdef1;
  k.s = 0x1234;
  k.z = 0x123456789abcdef1;
  dump("packed", &k, sizeof k);
  printf("packed read: %x %x %x %x %llx\n", k.x, k.i, k.y, k.s,
         (unsigned long long)k.z);
  struct Zero z;
  memset(&z, 0, sizeof z);
  z.a = 5;
  z.b = 0x155;
  dump("zero", &z, sizeof z);
  struct Signed g;
  memset(&g, 0, sizeof g);
  g.a = -5;
  g.b = -2;
  g.c = -123456789;
  dump("signed", &g, sizeof g);
  printf("signed read: %d %d %lld\n", g.a, g.b, (long long)g.c);
  struct Signed g2 = {-5, -2, -123456789};
  printf("signed automatic read: %d %d %lld\n", g2.a, g2.b, (long long)g2.c);

  /* Arrays, nested records and unions. */
  struct Arrays r;
  memset(&r, 0, sizeof r);
  r.a[1] = 0x1234;
  r.m[1][0] = 0x12345678;
  r.s[0] = 'a';
  r.in[1].x = 0x12345678;
  r.le.y = 0x12345678;
  r.be.z = 0x12345678;
  r.un.u = 0x12345678;
  dump("arrays", &r, sizeof r);
  1 [r.a] = 0x4321;
  (r.a)[2] = 0x1122;
  (*r.m)[1] = 0x1a2b3c4d;
  (*(r.m + 1))[1] = 0x5a6b7c8d;
  (*&r.a)[0] = 0x0102;
  r.m[0][0] += r.m[1][0];
  int index = 1;
  r.m[index][index]++;
  dump("arrays updated", &r, sizeof r);
  printf("arrays read: %x %x %x %x %x %x %x\n", r.a[0], r.a[1], r.a[2],
         r.m[0][0], r.m[0][1], r.m[1][1], r.a[index] + r.m[index][0]);
  short *decayed = r.a;
  decayed[0] = 0x0304;
  int(*row)[2] = r.m;
  row[1][0] = 0x01020304;
  dump("arrays through pointers", &r, sizeof r);
  printf("arrays through pointers read: %x %x\n", r.a[0], r.m[1][0]);
  struct Arrays automatic_arrays = {
      {1, 2, 3}, {{1, 2}, {3, 4}}, "abcd", {{5}, {6}}, {7}, {8}, {9}};
  dump("automatic arrays", &automatic_arrays, sizeof automatic_arrays);
  struct Arrays designated = {.m[1][1] = 0x0a0b0c0d, .a = {[2] = 0x0102}, .be.z = 3};
  dump("designated arrays", &designated, sizeof designated);

  union Union u;
  u.i = 0x12345678;
  dump("union", &u, sizeof u);
  printf("union read: %x %x\n", u.s, u.c[0]);
  u.f = 1.0f;
  dump("union float", &u, sizeof u);
  printf("union float read: %x\n", u.i);

  struct Volatile v = {1, 0x12345678, 0x123};
  printf("volatile initial read: %x %x %x\n", v.v, v.c, v.bf);
  memset(&v, 0, sizeof v);
  v.bf = 0x123;
  v.v = 0x12345678;
  v.v += 1;
  v.bf++;
  dump("volatile", &v, sizeof v);
  printf("volatile read: %x %x %x\n", v.v, v.c, v.bf);

  /* Pragmas and the last attribute. */
  struct Pragma p = static_pragma;
  p.i++;
  p.in.j += 2;
  p.k += 3;
  p.a[0] = p.a[1] + 0x100;
  dump("pragma", &p, sizeof p);
  struct PragmaLittle pl = {0x12345678};
  struct PragmaDefault pd = {0x12345678};
  struct Last1 l1 = {0x12345678};
  struct Last2 l2 = {0x12345678};
  struct Last3 l3 = {0x12345678};
  dump("pragma little", &pl, sizeof pl);
  dump("pragma default", &pd, sizeof pd);
  dump("last 1", &l1, sizeof l1);
  dump("last 2", &l2, sizeof l2);
  dump("last 3", &l3, sizeof l3);
  struct Last4 l4 = {0x12345678};
  struct Last5 l5 = {0x12345678};
  dump("last 4", &l4, sizeof l4);
  dump("last 5", &l5, sizeof l5);

  /* Whole records keep their bytes. */
  struct Outer o = static_outer;
  o.in = (struct Inner){0x11223344, 0x5566};
  o.arr[0] = make(0x01020304, 0x0506);
  o.n = take(o.in, &o.arr[1]);
  dump("outer", &o, sizeof o);
  printf("outer read: %x %x %x %x %d\n", o.in.i, o.arr[0].i, o.arr[1].s,
         make(7, 8).i, sum(2, p, o.in));
  struct Inner copies[2] = {o.in, o.arr[0]};
  struct Inner *pointer = &copies[1];
  pointer->i <<= 4;
  pointer->i ^= 0xff;
  pointer->s = -pointer->s;
  dump("copies", copies, sizeof copies);
  printf("copies read: %x %d %d\n", pointer->i, pointer->s,
         (&copies[0])->i == o.in.i);
  int native = 0x12345678;
  struct Inner filled;
  memcpy(&filled, &native, sizeof native);
  filled.s = 0;
  printf("memcpy read: %x\n", filled.i);

#ifdef __x86_64__
  {
    struct BE Pointers {
      int *p;
      void (*fp)(void);
      long l;
      int *pa[2];
      __int128 x;
      unsigned __int128 t : 124, t1 : 4;
    } q;
    typedef int v4 __attribute__((vector_size(16)));
    struct BE Vector {
      v4 v;
      __float128 quad;
      _Float16 half;
    } vq;
    memset(&q, 0, sizeof q);
    memset(&vq, 0, sizeof vq);
    q.p = (int *)0x1122334455667788;
    q.fp = (void (*)(void))0x1122334455667788;
    q.l = 0x1122334455667788;
    q.pa[1] = (int *)0x1122334455667788;
    q.x = ((__int128)0x0102030405060708 << 64) | 0x090a0b0c0d0e0f10;
    q.t = 1;
    q.t1 = 2;
    dump("x86: pointers", &q, sizeof q);
    q.x += 1;
    q.t += q.t1;
    printf("x86: pointers read: %d %lx %llx %llx %d\n", q.p == q.pa[1], q.l,
           (unsigned long long)(q.x >> 64), (unsigned long long)q.x, (int)q.t);
    vq.v = (v4){1, 2, 3, 4};
    vq.quad = 2.0;
    vq.half = 2.0;
    dump("x86: vector", &vq, sizeof vq);
    printf("x86: vector read: %d %g %g\n", vq.v[2], (double)vq.quad,
           (double)vq.half);
    /* GCC 13 emits zero for a static _Float16 in reverse order, so only
       the binary128 member is initialized here. */
    static struct BE {
      __float128 quad;
    } static_quad = {1.0};
    dump("x86: static quad", &static_quad, sizeof static_quad);
    static struct BE {
      long double ld;
    } static_extended = {1.0L};
    dump("x86: static extended", &static_extended, sizeof static_extended);
  }
#endif
  return 0;
}
