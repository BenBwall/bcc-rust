/* Decimal values meeting `_Float16` excess precision, binary and GNU
   integer complex types, GNU component designators and builtins, at run
   time and in static initializers. Values print as BID encodings or in
   hexadecimal, so every bit is compared. */
#include <stdio.h>
#include <string.h>

static void bits64(const char *label, _Decimal64 d) {
  unsigned long long b;
  memcpy(&b, &d, sizeof b);
  printf("%s %016llx\n", label, b);
}

static void bits32(const char *label, _Decimal32 d) {
  unsigned b;
  memcpy(&b, &d, sizeof b);
  printf("%s %08x\n", label, b);
}

static void bits128(const char *label, _Decimal128 d) {
  unsigned long long b[2];
  memcpy(b, &d, sizeof b);
  printf("%s %016llx%016llx\n", label, b[1], b[0]);
}

/* A `_Float16` sum converts from its `float` excess, unrounded. */
static void excess(void) {
  volatile _Float16 x = 1.0f16, y = 0x1p-12f16;
  printf("excess %a %a %a\n", (double)(_Decimal64)(x + y),
         (double)(_Decimal32)(x + y), (double)(_Decimal128)(x + y));
  _Decimal64 assigned = x + y;
  printf("assigned %a\n", (double)assigned);
  printf("rounded %a\n", (double)(_Decimal64)(_Float16)(x + y));
}

/* Casts to `_Float16` and to complex types fold in static initializers. */
static _Float16 h = (_Float16)1.25dd;
static _Float16 h_implicit = 0.1df;
static double _Complex c = (double _Complex)1.25dd;
static double _Complex c_implicit = 1.25dd;
static float _Complex cf = (float _Complex)0.1dl;
static long double _Complex cl = 0.1dd;
static _Complex _Float128 cq = (_Complex _Float128)0.1dd;
static _Float16 _Complex ch = 0.1dd;
static __complex__ int ci = (__complex__ int)2.5dd;
static __complex__ int ci_implicit = -7.9dd;
static __complex__ unsigned char cu = 300.5dd;
static _Decimal64 from_complex = (_Decimal64)(3 + 4i);
static _Decimal32 from_complex_double = (_Decimal32)(1.5 + 2.5i);

static void statics(void) {
  printf("h %a %a\n", (double)h, (double)h_implicit);
  printf("c %a %a %a %a\n", __real__ c, __imag__ c, __real__ c_implicit,
         __imag__ c_implicit);
  printf("cf %a %a\n", (double)__real__ cf, (double)__imag__ cf);
  printf("cl %La %La\n", __real__ cl, __imag__ cl);
  printf("cq %a %a\n", (double)__real__ cq, (double)__imag__ cq);
  printf("ch %a %a\n", (double)__real__ ch, (double)__imag__ ch);
  printf("ci %d %d %d %d %d %d\n", __real__ ci, __imag__ ci,
         __real__ ci_implicit, __imag__ ci_implicit, __real__ cu, __imag__ cu);
  bits64("from_complex", from_complex);
  bits32("from_complex_double", from_complex_double);
}

/* The same conversions at run time, between decimal values and GNU complex
   integers as with the binary complex types. */
static void runtime(void) {
  volatile _Decimal64 d = 2.5dd, n = -7.9dd;
  volatile _Decimal32 s = 0.1df;
  volatile _Decimal128 t = 300.5dl;
  volatile __complex__ int ci = 3 + 4i;
  volatile __complex__ unsigned long long cul = 5 + 6i;
  volatile __complex__ short cs = -9 + 1i;
  volatile double _Complex cd = 1.5 + 2.5i;
  __complex__ int r = (__complex__ int)d;
  __complex__ long long rl = (__complex__ long long)n;
  __complex__ unsigned char rc = (__complex__ unsigned char)t;
  printf("to complex int %d %d %lld %lld %d %d\n", __real__ r, __imag__ r,
         __real__ rl, __imag__ rl, __real__ rc, __imag__ rc);
  bits64("from complex int", (_Decimal64)ci);
  bits32("from complex ull", (_Decimal32)cul);
  bits128("from complex short", (_Decimal128)cs);
  bits64("from complex double", (_Decimal64)cd);
  _Decimal64 assigned = ci;
  bits64("assigned complex int", assigned);
  double _Complex z = d;
  float _Complex zf = s;
  _Float16 _Complex zh = s;
  printf("to complex %a %a %a %a %a %a\n", __real__ z, __imag__ z,
         (double)__real__ zf, (double)__imag__ zf, (double)__real__ zh,
         (double)__imag__ zh);
  _Float16 hh = (_Float16)d;
  printf("to half %a\n", (double)hh);
}

/* GNU component designators and builtins on real decimal operands. */
static _Decimal64 imag_static = __imag__ 2.5dd;
static _Decimal64 real_static = __real__ 2.5dd;
static int constant_p = __builtin_constant_p(1.0dd);
static int class_static = __builtin_classify_type(1.0dl);

static void gnu(void) {
  volatile _Decimal64 d = 2.5dd;
  volatile _Decimal32 s = 2.5df;
  volatile _Decimal128 t = 2.5dl;
  _Decimal64 local = 4.25dd;
  bits64("real", __real__ d);
  bits64("imag", __imag__ d);
  bits32("imag32", __imag__ s);
  bits128("imag128", __imag__ t);
  bits64("real_static", real_static);
  bits64("imag_static", imag_static);
  __real__ local = 1.5dd;
  bits64("real lvalue", local);
  printf("classify %d %d %d %d\n", __builtin_classify_type(1.0dd),
         __builtin_classify_type(s), __builtin_classify_type(t), class_static);
  printf("constant_p %d %d %d\n", constant_p, __builtin_constant_p(2.5df),
         __builtin_constant_p(1.0dl + 2));
}

/* GCC folds a conversion to `__bf16` (libgcc 13 has no routine for it)
   with one rounding: through `float`, 1.003906250001 would round to 1.
   A `__bf16` converts through its exact `float` value. */
static __bf16 bf_folded = 1.003906250001dd;
static __bf16 bf_cast = (__bf16)1.003906250000000000001dl;
static __bf16 bf_negative = -2.5df;

static void bfloat(void) {
  unsigned short x[3];
  memcpy(&x[0], &bf_folded, 2);
  memcpy(&x[1], &bf_cast, 2);
  memcpy(&x[2], &bf_negative, 2);
  printf("bf16 %04x %04x %04x\n", x[0], x[1], x[2]);
  volatile __bf16 b = (__bf16)0.1;
  _Decimal64 d = b;
  bits64("from bf16", d);
  bits128("from bf16 128", (_Decimal128)b);
}

int main(void) {
  excess();
  bfloat();
  statics();
  runtime();
  gnu();
  return 0;
}
