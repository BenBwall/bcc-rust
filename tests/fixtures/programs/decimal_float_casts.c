/* GCC's folder drops the middle conversion of `(T)(M)x` when one of `x`'s
   type and `M` is binary and the other decimal floating and `M` is at
   least as precise as `x`'s type (match.pd), at -O0 as at -O2: the value
   converts to `T` straight from `x`. A constant `x` converts to `M` first,
   and a narrower `M` stays. */
#include <stdio.h>
#include <string.h>

static void b32(const char *label, _Decimal32 d) {
  unsigned b;
  memcpy(&b, &d, sizeof b);
  printf("%s %08x\n", label, b);
}

static void b64(const char *label, _Decimal64 d) {
  unsigned long long b;
  memcpy(&b, &d, sizeof b);
  printf("%s %016llx\n", label, b);
}

static void b128(const char *label, _Decimal128 d) {
  unsigned long long b[2];
  memcpy(b, &d, sizeof b);
  printf("%s %016llx%016llx\n", label, b[1], b[0]);
}

static double through_argument(double x) { return x; }
static double through_return(volatile float *f) { return (_Decimal32)*f; }

int main(void) {
  volatile float f = 123456789.0f;
  volatile double dbl = 1.0 / 3;
  volatile long double ld = 1.0L / 3;
  volatile __float128 q = 1.0Q / 3;
  volatile _Float16 h = 0x1.ffcp+10f16;
  volatile _Decimal32 d32 = 0.1df;
  volatile _Decimal64 d64 = 0.1dd;
  volatile _Decimal128 d128 = 0.1dl;
  /* Binary, then decimal. */
  double a = (_Decimal32)f;
  printf("implicit %a\n", a);
  printf("explicit %a\n", (double)((_Decimal32)(f)));
  printf("argument %a\n", through_argument((_Decimal32)f));
  printf("return %a\n", through_return(&f));
  printf("int %d\n", (int)(_Decimal32)f);
  printf("chain %d\n", (int)(double)(_Decimal32)f);
  _Bool truth = (_Decimal32)(float)(d32 - d32);
  printf("bool %d\n", truth);
  double _Complex z = (_Decimal32)f;
  printf("complex %a\n", __real__ z);
  printf("double %a\n", (double)(_Decimal64)dbl);
  printf("half %a\n", (double)(_Decimal32)h);
  b64("decimal", (_Decimal64)(_Decimal32)f);
  b64("arithmetic", (_Decimal32)f + 1.0dd);
  printf("kept %La\n", (long double)(_Decimal64)ld);
  printf("q %a\n", (double)(__float128)(_Decimal128)q);
  /* Decimal, then binary. */
  b32("float", (_Decimal32)(float)d32);
  b32("sum", (_Decimal32)(float)(d32 + d32));
  b32("wider", (_Decimal32)(double)d32);
  b64("double", (_Decimal64)(double)d64);
  b64("long double", (_Decimal64)(long double)d64);
  b64("narrow kept", (_Decimal64)(float)d64);
  b128("binary128", (_Decimal128)(__float128)d128);
  b128("x87 kept", (_Decimal128)(long double)d128);
  /* A constant converts to the middle type first. */
  b32("constant", (_Decimal32)(float)0.1df);
  printf("constant %a\n", (double)(_Decimal32)123456789.0f);
  return 0;
}
