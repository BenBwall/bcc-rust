/* _Decimal32, _Decimal64 and _Decimal128 across the System V x86-64 ABI, as
   GCC passes them (SSE, and SSE with SSEUP for _Decimal128): scalars in
   vector registers and on the stack, structures of decimals alone, mixed
   with float and double, and in memory, and variadic arguments, which are
   not promoted. Built whole, or as the callee half (-DCALLEE_ONLY) and the
   caller half (-DCALLER_ONLY) by different compilers; the caller prints
   each result's encoding. */
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef _Decimal32 D32; typedef _Decimal64 D64; typedef _Decimal128 D128;
struct S1 { D64 d; int i; };
struct S2 { D32 a; D32 b; float f; };
struct S3 { D128 q; };
struct S4 { D64 a; D64 b; D64 c; };   /* memory class */
struct S5 { double x; D64 d; };
D32 f32(D32 a, D32 b, int i, D32 c);
D64 f64(D64 a, double x, D64 b, long l);
D128 f128(D128 a, D128 b, D64 c, D32 d);
D64 many(D64 a0, D64 a1, D64 a2, D64 a3, D64 a4, D64 a5, D64 a6, D64 a7, D64 a8, D128 q, D32 s);
struct S1 s1(struct S1 v);
struct S2 s2(struct S2 v);
struct S3 s3(struct S3 v);
struct S4 s4(struct S4 v);
struct S5 s5(struct S5 v);
D64 vsum(int n, ...);   /* n pairs: kind (0=D32,1=D64,2=D128), value */
#ifndef CALLER_ONLY
D32 f32(D32 a, D32 b, int i, D32 c) { return a * b + i - c; }
D64 f64(D64 a, double x, D64 b, long l) { return a / b + (D64)x + l; }
D128 f128(D128 a, D128 b, D64 c, D32 d) { return a - b + c * d; }
D64 many(D64 a0, D64 a1, D64 a2, D64 a3, D64 a4, D64 a5, D64 a6, D64 a7, D64 a8, D128 q, D32 s) {
  return a0 + a1*2 + a2*3 + a3*4 + a4*5 + a5*6 + a6*7 + a7*8 + a8*9 + (D64)q + s; }
struct S1 s1(struct S1 v) { v.d *= 2; v.i += 1; return v; }
struct S2 s2(struct S2 v) { v.a += v.b; v.f *= 2; return v; }
struct S3 s3(struct S3 v) { v.q = -v.q / 3; return v; }
struct S4 s4(struct S4 v) { struct S4 r = { v.c, v.b, v.a + 1 }; return r; }
struct S5 s5(struct S5 v) { v.d += (D64)v.x; v.x = 0.5; return v; }
D64 vsum(int n, ...) { va_list ap; va_start(ap, n); D64 t = 0;
  for (int i = 0; i < n; i++) { int k = va_arg(ap, int);
    if (k == 0) t += va_arg(ap, D32); else if (k == 1) t += va_arg(ap, D64); else t += (D64)va_arg(ap, D128); }
  va_end(ap); return t; }
#endif
#ifndef CALLEE_ONLY
static void p32(const char*n,D32 d){uint32_t u;memcpy(&u,&d,4);printf("%s %08x\n",n,u);}
static void p64(const char*n,D64 d){uint64_t u;memcpy(&u,&d,8);printf("%s %016lx\n",n,u);}
static void p128(const char*n,D128 d){uint64_t u[2];memcpy(u,&d,16);printf("%s %016lx%016lx\n",n,u[1],u[0]);}
/* Read at run time: GCC folds a constant converted to a decimal type to
   another member of its cohort than libgcc's conversion gives. */
static volatile double point_one = 0.1, two = 2.0;
int main(void) {
  p32("f32", f32(1.5df, 2.25df, 3, 0.125df));
  p64("f64", f64(1.0dd, point_one, 3.dd, -7));
  p128("f128", f128(1.000dl, 2.5dl, 3.1dd, -4.0df));
  p64("many", many(1.dd,2.dd,3.dd,4.dd,5.dd,6.dd,7.dd,8.dd,9.dd,10.0dl,0.5df));
  struct S1 a = s1((struct S1){ 1.25dd, 41 }); p64("s1.d", a.d); printf("s1.i %d\n", a.i);
  struct S2 b = s2((struct S2){ 1.5df, 2.5df, 1.5f }); p32("s2.a", b.a); p32("s2.b", b.b); printf("s2.f %a\n", b.f);
  struct S3 c = s3((struct S3){ 1.0dl }); p128("s3.q", c.q);
  struct S4 d = s4((struct S4){ 1.dd, 2.dd, 3.dd }); p64("s4.a", d.a); p64("s4.b", d.b); p64("s4.c", d.c);
  struct S5 e = s5((struct S5){ two, 1.dd }); p64("s5.d", e.d); printf("s5.x %a\n", e.x);
  p64("vsum", vsum(4, 0, 1.5df, 1, 2.25dd, 2, 3.125dl, 1, -0.001dd));
  return 0;
}
#endif
