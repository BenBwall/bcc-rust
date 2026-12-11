/* Decimal floating values printed as their BID encodings: conversions from
   every binary floating type and integer width at run time (libgcc's
   routines) and as constants (GCC's folds, which choose another member of
   a value's cohort), conversions between the decimal formats, quantum
   preservation in arithmetic, infinities, NaNs and invalid operations, and
   conversions to integers and binary types. decimal_float.expected is the
   output of the program built by GCC 13.3 on x86-64 Linux. */
#include <stdio.h>
#include <string.h>
#include <stdint.h>
static void p32(const char*n,_Decimal32 d){uint32_t u;memcpy(&u,&d,4);printf("%-28s %08x\n",n,u);}
static void p64(const char*n,_Decimal64 d){uint64_t u;memcpy(&u,&d,8);printf("%-28s %016lx\n",n,u);}
static void p128(const char*n,_Decimal128 d){uint64_t u[2];memcpy(u,&d,16);printf("%-28s %016lx%016lx\n",n,u[1],u[0]);}
volatile double vd; volatile float vf; volatile long double vl; volatile __float128 vq;
volatile _Decimal64 v64; volatile _Decimal32 v32; volatile _Decimal128 v128;
volatile long vi; volatile unsigned long vu;
static _Decimal64 b64(uint64_t u){_Decimal64 d;memcpy(&d,&u,8);return d;}
static _Decimal32 b32(uint32_t u){_Decimal32 d;memcpy(&d,&u,4);return d;}
struct S { _Decimal32 x; _Decimal128 y[2]; } aggregate = { 2.5df, { 1.0dl, 2.00dl } };
int main(void){
  aggregate.y[1] += aggregate.x; p128("member", aggregate.y[1]);
  { _Decimal64 a[3] = { 1, 2, 3 }, t = 0; for (int i = 0; i < 3; i++) t += a[i]; p64("sum", t); printf("compare %d %d %d\n", t == 6, (int)t, t > 5.99dd); }
  double ds[]={1.0,0.5,0.1,3.0,1e22,1e23,0.25,123456789.0,1e-5,0.75,1e300,5e-324,2.5,1024.0,1.0/3, 9007199254740993.0, 0.0, -0.0, 1e16, 1e17, 123456.5,1e15, 0.001953125};
  for(unsigned i=0;i<sizeof ds/sizeof*ds;i++){vd=ds[i];char b[64];sprintf(b,"d->64 %g",ds[i]);p64(b,(_Decimal64)vd);sprintf(b,"d->32 %g",ds[i]);p32(b,(_Decimal32)vd);sprintf(b,"d->128 %g",ds[i]);p128(b,(_Decimal128)vd);}
  p64("const d->64 1.0",(_Decimal64)1.0);p64("const d->64 0.5",(_Decimal64)0.5);p64("const d->64 0.1",(_Decimal64)0.1);p64("const 1e22",(_Decimal64)1e22);p64("const 1e23",(_Decimal64)1e23);
  p64("const 0.25",(_Decimal64)0.25);p64("const 1024.0",(_Decimal64)1024.0);p64("const 1/3",(_Decimal64)(1.0/3));p128("const128 0.1",(_Decimal128)0.1);p128("const128 1/3",(_Decimal128)(1.0/3));p32("const32 0.1",(_Decimal32)0.1);
  p64("const 1e300",(_Decimal64)1e300);p64("const 5e-324",(_Decimal64)5e-324);p64("const 123456.5",(_Decimal64)123456.5);
  vf=0.1f;p64("f->64 0.1f",(_Decimal64)vf);p64("constf 0.1f",(_Decimal64)0.1f);
  vl=0.1L;p64("l->64 0.1L",(_Decimal64)vl);p64("constl 0.1L",(_Decimal64)0.1L);p128("l->128 0.1L",(_Decimal128)vl);p128("constl128 0.1L",(_Decimal128)0.1L);
  vq=0.1Q;p128("q->128 0.1Q",(_Decimal128)vq);p128("constq 0.1Q",(_Decimal128)0.1Q);
  vi=123;p64("i 123",(_Decimal64)vi);p64("ci 123",(_Decimal64)123L);vi=-9223372036854775807L-1;p64("i min",(_Decimal64)vi);p64("ci min",(_Decimal64)(-9223372036854775807L-1));p32("i32 min",(_Decimal32)vi);p32("ci32 min",(_Decimal32)(-9223372036854775807L-1));
  vu=18446744073709551615UL;p64("u max",(_Decimal64)vu);p64("cu max",(_Decimal64)18446744073709551615UL);p128("u128",(_Decimal128)vu);
  vi=0;p64("i 0",(_Decimal64)vi);p32("i32 0",(_Decimal32)vi);
  v64=1.50dd;p32("64->32 1.50",(_Decimal32)v64);p128("64->128 1.50",(_Decimal128)v64);
  v64=1.234567890123456dd;p32("64->32 r",(_Decimal32)v64);p32("c64->32 r",(_Decimal32)1.234567890123456dd);
  v64=9.9999995E96dd;p32("64->32 ovf",(_Decimal32)v64);v64=1E-398dd;p32("64->32 unf",(_Decimal32)v64);v64=0E-398dd;p32("64->32 0unf",(_Decimal32)v64);v64=0E300dd;p32("64->32 0ovf",(_Decimal32)v64);
  v64=b64(0x7c00000000000000ull);p64("nan64 123",v64);p32("nan64->32",(_Decimal32)v64);p128("nan64->128",(_Decimal128)v64);
  v32=b32(0x7c000000u);p32("nan32 123",v32);p64("nan32->64",(_Decimal64)v32);p128("nan32->128",(_Decimal128)v32);
  v64=b64(0x7e00000000000000ull);p64("snan64 7",v64);p64("snan+1",v64+1);p32("snan64->32",(_Decimal32)v64);
  v64=b64(0x7800000000000000ull);p64("inf",v64);p64("inf-inf",v64-v64);p64("0*inf",0.dd*v64);p64("-inf",-v64);
  v64=0.dd;p64("0/0",v64/v64);v64=1.dd;volatile _Decimal64 z=0.dd;p64("1/0",v64/z);p64("-1/0",-v64/z);p64("1/-0",v64/-z);
  v64=1.0dd;volatile _Decimal64 w=3.dd;p64("1.0/3",v64/w);w=4.dd;p64("1.0/4",v64/w);w=2.00dd;p64("1.0/2.00",v64/w);v64=1.dd;p64("1/2.00",v64/w);v64=100.dd;w=4.dd;p64("100/4",v64/w);v64=1E10dd;w=1E-5dd;p64("1E10/1E-5",v64/w);
  v64=1.0dd;w=2.00dd;p64("1.0+2.00",v64+w);p64("1.0*2.00",v64*w);p64("1.0-1.00",v64-1.00dd);v64=-1.0dd;p64("-1.0+1.00",v64+1.00dd);
  v64=1.5dd;vi=(long)v64;printf("toint %ld\n",vi);v64=-1.5dd;printf("toint %ld\n",(long)v64);v64=1e30dd;printf("toint ovf %ld %lu %d %u\n",(long)v64,(unsigned long)v64,(int)v64,(unsigned)v64);
  v64=-1.dd;printf("neg to unsigned %lu %u\n",(unsigned long)v64,(unsigned)v64);v64=b64(0x7c00000000000000ull);printf("nan to int %ld %lu %d %u\n",(long)v64,(unsigned long)v64,(int)v64,(unsigned)v64);
  v64=-0.5dd;printf("-0.5 to unsigned %lu %u\n",(unsigned long)v64,(unsigned)v64);
  v64=1.5dd;vd=v64;printf("todbl %a\n",vd);v64=0.1dd;vd=v64;printf("todbl %a\n",vd);vf=v64;printf("toflt %a\n",vf);vl=v64;printf("told %La\n",vl);
  return 0;}
