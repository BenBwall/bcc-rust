// Emits libgcc's results for decimal operands, one case per line:
//   <op> <hex operand a> <hex operand b or 0> <hex result> <hex flags>
// `harness N SEED [MODE]` draws N random operands per operation; `harness
// directed [MODE]` runs every pair of a fixed list of edge values. MODE is
// libgcc's decimal rounding mode (`__dfp_set_round`), 0 by default; the
// flags are the exception flags the case raised (`__dfp_test_except`, in
// `<fenv.h>`'s x86 bits). The tests of src/decimal_float compile it with
// the host GCC and compare bcc's software routines with libgcc's bit for
// bit.
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <stdlib.h>
typedef unsigned __int128 u128;
static uint64_t s[2] = {0x9E3779B97F4A7C15ull, 0xBF58476D1CE4E5B9ull};
static uint64_t rnd(void){uint64_t a=s[0],b=s[1];s[0]=b;a^=a<<23;s[1]=a^b^(a>>17)^(b>>26);return s[1]+b;}
static u128 rnd128(void){return (u128)rnd()<<64|rnd();}
static uint64_t below(uint64_t n){return rnd()%n;}
static const int P[3]={7,16,34}, BIAS[3]={101,398,6176}, EMAX[3]={191,767,12287}, W[3]={32,64,128}, EB[3]={8,10,14};
static u128 pow10u(int n){u128 r=1;while(n--)r*=10;return r;}
static u128 enc(int f,int neg,u128 c,int biased){
  int w=W[f],t=w-1-EB[f];u128 r;
  if(c>>t) r=((u128)3<<(w-3))|((u128)biased<<(t-2))|(c&(((u128)1<<(t-2))-1));
  else r=((u128)biased<<t)|c;
  if(neg) r|=(u128)1<<(w-1);
  return r;}
static u128 mask(int f){return W[f]==128?~(u128)0:(((u128)1<<W[f])-1);}
// One operand; `near` is a biased exponent to stay close to, or -1.
static u128 gen(int f,int near){
  int k=below(100);
  if(k<3){ // specials
    int w=W[f];u128 r=rnd128()&mask(f);int m=below(6);
    u128 top=(m<2?0x1e:0x1f);r&=~((u128)0x3f<<(w-7));r|=top<<(w-6);
    if(m==3)r|=(u128)1<<(w-7);
    if(m==0)r&=(u128)1<<(w-1)|((u128)0x1e<<(w-6));
    if(m>=4){r&=((u128)0x7f<<(w-7))|(pow10u(below(P[f]))-1>0?rnd128()%pow10u(1+below(P[f]-1)):0);r|=(u128)0x1f<<(w-6);if(below(2))r|=(u128)1<<(w-1);if(m==5)r|=(u128)1<<(w-7);}
    return r;}
  if(k<5) return rnd128()&mask(f); // any bits, non-canonical included
  int digits=below(P[f]+1);u128 c;
  int kind=below(10);
  if(kind<2) c=rnd128()%pow10u(P[f]);
  else if(kind<3) c=pow10u(P[f])-1-below(3);
  else if(kind<4) c=below(4)*pow10u(below(P[f]));
  else if(kind<5) c=pow10u(below(P[f]))*5 % pow10u(P[f]);
  else c=digits?rnd128()%pow10u(digits):0;
  int e;int ek=below(10);
  if(near>=0&&ek<5){e=near+(int)below(2*P[f]+9)-P[f]-4;}
  else if(ek<7) e=BIAS[f]+(int)below(41)-20-(int)below(P[f]);
  else if(ek<8) e=below(EMAX[f]+1);
  else if(ek<9) e=below(2*P[f]+4);
  else e=EMAX[f]-below(2*P[f]+4);
  if(e<0)e=0; if(e>EMAX[f])e=EMAX[f];
  return enc(f,below(2),c,e);}
static int biased(int f,u128 v){int w=W[f],t=w-1-EB[f];if(((v>>(w-3))&3)==3)return (v>>(t-2))&((1<<EB[f])-1);return (v>>t)&((1<<EB[f])-1);}
void __dfp_set_round(int);int __dfp_test_except(int);void __dfp_clear_except(void);
// Each case's flags are those raised since the previous case's line.
static void out(const char*op,u128 a,u128 b,u128 r){printf("%s %016lx%016lx %016lx%016lx %016lx%016lx %x\n",op,(uint64_t)(a>>64),(uint64_t)a,(uint64_t)(b>>64),(uint64_t)b,(uint64_t)(r>>64),(uint64_t)r,__dfp_test_except(0x3d));__dfp_clear_except();}
#define LOAD(T,v,x) T v; {u128 t_=(x); memcpy(&v,&t_,sizeof v);}
#define BITS(v) ({u128 t_=0; memcpy(&t_,&v,sizeof v); t_;})
static u128 pair_b(int f,u128 a){
  int k=below(10);
  if(k<1) return a^((u128)below(2)<<(W[f]-1));
  if(k<6) return gen(f,biased(f,a));
  return gen(f,-1);}
_Decimal32 __bid_addsd3(_Decimal32,_Decimal32),__bid_subsd3(_Decimal32,_Decimal32),__bid_mulsd3(_Decimal32,_Decimal32),__bid_divsd3(_Decimal32,_Decimal32);
_Decimal64 __bid_adddd3(_Decimal64,_Decimal64),__bid_subdd3(_Decimal64,_Decimal64),__bid_muldd3(_Decimal64,_Decimal64),__bid_divdd3(_Decimal64,_Decimal64);
_Decimal128 __bid_addtd3(_Decimal128,_Decimal128),__bid_subtd3(_Decimal128,_Decimal128),__bid_multd3(_Decimal128,_Decimal128),__bid_divtd3(_Decimal128,_Decimal128);
// Arithmetic calls libgcc's routines by name: GCC may commute the operands
// of `x + y` and `x * y`, which decides which NaN operand propagates.
#define ARITH_CALLS(sfx,m,x,y,a,b) {volatile __typeof__(x) r; r=__bid_add##m##3(x,y);out("add" sfx,a,b,BITS(r));r=__bid_sub##m##3(x,y);out("sub" sfx,a,b,BITS(r)); \
  r=__bid_mul##m##3(x,y);out("mul" sfx,a,b,BITS(r));r=__bid_div##m##3(x,y);out("div" sfx,a,b,BITS(r));}
#define ARITH(F,T,sfx,m) for(long i=0;i<n;i++){u128 a=gen(F,-1),b=pair_b(F,a);LOAD(T,x,a)LOAD(T,y,b) ARITH_CALLS(sfx,m,x,y,a,b) \
  out("cmp" sfx,a,b,(u128)((x==y)|(x!=y)<<1|(x<y)<<2|(x<=y)<<3|(x>y)<<4|(x>=y)<<5|__builtin_isunordered(x,y)<<6));}
int __bid_eqdd2(_Decimal64,_Decimal64),__bid_nedd2(_Decimal64,_Decimal64),__bid_ltdd2(_Decimal64,_Decimal64),__bid_ledd2(_Decimal64,_Decimal64),__bid_gtdd2(_Decimal64,_Decimal64),__bid_gedd2(_Decimal64,_Decimal64),__bid_unorddd2(_Decimal64,_Decimal64);
int __bid_eqsd2(_Decimal32,_Decimal32),__bid_nesd2(_Decimal32,_Decimal32),__bid_ltsd2(_Decimal32,_Decimal32),__bid_lesd2(_Decimal32,_Decimal32),__bid_gtsd2(_Decimal32,_Decimal32),__bid_gesd2(_Decimal32,_Decimal32),__bid_unordsd2(_Decimal32,_Decimal32);
int __bid_eqtd2(_Decimal128,_Decimal128),__bid_netd2(_Decimal128,_Decimal128),__bid_lttd2(_Decimal128,_Decimal128),__bid_letd2(_Decimal128,_Decimal128),__bid_gttd2(_Decimal128,_Decimal128),__bid_getd2(_Decimal128,_Decimal128),__bid_unordtd2(_Decimal128,_Decimal128);
#define RAWCMP(F,T,sfx,m) for(long i=0;i<n/4;i++){u128 a=gen(F,-1),b=pair_b(F,a);LOAD(T,x,a)LOAD(T,y,b) \
  out("eq" sfx,a,b,(u128)(uint32_t)__bid_eq##m##2(x,y));out("ne" sfx,a,b,(u128)(uint32_t)__bid_ne##m##2(x,y));out("lt" sfx,a,b,(u128)(uint32_t)__bid_lt##m##2(x,y));out("le" sfx,a,b,(u128)(uint32_t)__bid_le##m##2(x,y)); \
  out("gt" sfx,a,b,(u128)(uint32_t)__bid_gt##m##2(x,y));out("ge" sfx,a,b,(u128)(uint32_t)__bid_ge##m##2(x,y));out("unord" sfx,a,b,(u128)(uint32_t)__bid_unord##m##2(x,y));}
#define CONVD(F,T,sfx,G,U,sfx2) for(long i=0;i<n;i++){u128 a=gen(F,below(2)?BIAS[F]-BIAS[G]+(int)below(EMAX[G]+40)-20:-1);LOAD(T,x,a) volatile U r=(U)x;out("conv" sfx sfx2,a,0,BITS(r));}
#define TOINT(F,T,sfx) for(long i=0;i<n;i++){u128 a=gen(F,BIAS[F]+(int)below(26)-4);LOAD(T,x,a) \
  {volatile int r=(int)x;out("fixsi" sfx,a,0,(u128)(uint32_t)r);}{volatile unsigned r=(unsigned)x;out("fixunssi" sfx,a,0,(u128)r);} \
  {volatile long r=(long)x;out("fixdi" sfx,a,0,(u128)(uint64_t)r);}{volatile unsigned long r=(unsigned long)x;out("fixunsdi" sfx,a,0,(u128)r);}}
static uint64_t rint64(void){int k=below(8);uint64_t v=rnd();if(k<3)v>>=below(64);if(k==3)v=below(3);if(k==4)v=(uint64_t)1<<below(64);if(k==5)v=~v>>below(64);if(k==6){uint64_t p=1;int d=below(20);while(d--)p*=10;v=p-1+below(3);}return v;}
#define FROMINT(F,T,sfx) for(long i=0;i<n;i++){uint64_t v=rint64(); \
  {volatile int iv=(int)v;volatile T r=iv;out("floatsi" sfx,(u128)(uint32_t)iv,0,BITS(r));}{volatile unsigned iv=(unsigned)v;volatile T r=iv;out("floatunssi" sfx,(u128)iv,0,BITS(r));} \
  {volatile long iv=(long)v;volatile T r=iv;out("floatdi" sfx,(u128)(uint64_t)iv,0,BITS(r));}{volatile unsigned long iv=v;volatile T r=iv;out("floatunsdi" sfx,(u128)iv,0,BITS(r));}}
// Binary operands: sign, exponent field of `eb` bits, fraction of `fb` bits.
static u128 genbin(int eb,int fb,int x87){
  int k=below(20);u128 frac=rnd128()&(((u128)1<<fb)-1);uint64_t emax=((uint64_t)1<<eb)-1,e;int bias=emax/2;
  if(k==0)e=emax,frac=0; else if(k==1)e=emax; else if(k==2)e=0; else if(k==3)e=0,frac=0;
  else if(k<10)e=bias-70+below(140); else if(k<14)e=bias-400+below(800); else e=1+below(emax-1);
  if(e>=emax&&k>1)e=emax-1;
  if(k>=4&&below(4)==0)frac&=~(((u128)1<<below(fb))-1); // short significands
  if(k>=4&&below(8)==0)frac=0;
  u128 r=((u128)below(2)<<(eb+fb+x87))|((u128)e<<(fb+x87))|frac;
  if(x87&&e!=0)r|=(u128)1<<63;
  return r;}
#define FROMBIN(BT,eb,fb,x87,bs,F,T,sfx) for(long i=0;i<n;i++){u128 a=genbin(eb,fb,x87);LOAD(BT,x,a) volatile T r=(T)x;out("from" bs sfx,a,0,BITS(r));}
#define TOBIN(BT,bs,F,T,sfx,lo,hi) for(long i=0;i<n;i++){u128 a=gen(F,below(4)?BIAS[F]+(lo)+(int)below((hi)-(lo)):-1);LOAD(T,x,a) volatile BT r=(BT)x;u128 rb=0;memcpy(&rb,(void*)&r,sizeof(BT)==16&&sizeof(long double)==16&&__builtin_types_compatible_p(BT,long double)?10:sizeof(BT));out("to" bs sfx,a,0,rb);}

// Edge values of format `f`: zeros of several exponents and signs, cohort
// members, ties, the extreme finite values, subnormals, infinities, quiet
// and signaling NaNs with payloads, and a non-canonical coefficient.
static int edges(int f,u128*v){
  int n=0,b=BIAS[f],e=EMAX[f],p=P[f];u128 top=pow10u(p)-1;int w=W[f];
  v[n++]=enc(f,0,0,b);v[n++]=enc(f,1,0,b);v[n++]=enc(f,0,0,0);v[n++]=enc(f,1,0,e);
  v[n++]=enc(f,0,1,b);v[n++]=enc(f,0,10,b-1);v[n++]=enc(f,0,100,b-2);v[n++]=enc(f,1,1,b);
  v[n++]=enc(f,0,5,b-1);v[n++]=enc(f,0,15,b-1);v[n++]=enc(f,0,25,b-1);v[n++]=enc(f,0,3,b);
  v[n++]=enc(f,0,top,e);v[n++]=enc(f,1,top,e);v[n++]=enc(f,0,1,0);v[n++]=enc(f,0,top/10,0);
  v[n++]=enc(f,0,pow10u(p-1),0);v[n++]=enc(f,0,top,b-p);v[n++]=enc(f,0,7,b+p);v[n++]=enc(f,0,2,b-p-1);
  v[n++]=(u128)0x1e<<(w-6);v[n++]=(u128)0x3e<<(w-6);
  v[n++]=(u128)0x1f<<(w-6)|123;v[n++]=(u128)0x3f<<(w-6)|45;v[n++]=(u128)0x1f<<(w-6)|(u128)1<<(w-7)|7;
  v[n++]=((u128)3<<(w-3))|((u128)b<<(w-1-EB[f]-2))|(((u128)1<<(w-1-EB[f]-2))-1); // non-canonical
  return n;}
#define DIRECTED(F,T,sfx,m) {u128 v[32];int n=edges(F,v);for(int i=0;i<n;i++)for(int j=0;j<n;j++){LOAD(T,x,v[i])LOAD(T,y,v[j]) ARITH_CALLS(sfx,m,x,y,v[i],v[j]) \
  out("cmp" sfx,v[i],v[j],(u128)((x==y)|(x!=y)<<1|(x<y)<<2|(x<=y)<<3|(x>y)<<4|(x>=y)<<5|__builtin_isunordered(x,y)<<6));}}
#define DIRECTED_CONV(F,T,sfx,U,sfx2) {u128 v[32];int n=edges(F,v);for(int i=0;i<n;i++){LOAD(T,x,v[i]) volatile U r=(U)x;out("conv" sfx sfx2,v[i],0,BITS(r));}}
#define DIRECTED_TOBIN(F,T,sfx,BT,bs) {u128 v[32];int n=edges(F,v);for(int i=0;i<n;i++){LOAD(T,x,v[i]) volatile BT r=(BT)x;u128 rb=0;memcpy(&rb,(void*)&r,sizeof(BT)==16&&__builtin_types_compatible_p(BT,long double)?10:sizeof(BT));out("to" bs sfx,v[i],0,rb);}}
#define DIRECTED_TOINT(F,T,sfx) {u128 v[32];int n=edges(F,v);for(int i=0;i<n;i++){LOAD(T,x,v[i]) \
  {volatile int r=(int)x;out("fixsi" sfx,v[i],0,(u128)(uint32_t)r);}{volatile unsigned r=(unsigned)x;out("fixunssi" sfx,v[i],0,(u128)r);} \
  {volatile long r=(long)x;out("fixdi" sfx,v[i],0,(u128)(uint64_t)r);}{volatile unsigned long r=(unsigned long)x;out("fixunsdi" sfx,v[i],0,(u128)r);}}}
static void directed(void){
  DIRECTED(0,_Decimal32,"32",sd) DIRECTED(1,_Decimal64,"64",dd) DIRECTED(2,_Decimal128,"128",td)
  DIRECTED_CONV(0,_Decimal32,"32",_Decimal64,"to64") DIRECTED_CONV(0,_Decimal32,"32",_Decimal128,"to128")
  DIRECTED_CONV(1,_Decimal64,"64",_Decimal32,"to32") DIRECTED_CONV(1,_Decimal64,"64",_Decimal128,"to128")
  DIRECTED_CONV(2,_Decimal128,"128",_Decimal32,"to32") DIRECTED_CONV(2,_Decimal128,"128",_Decimal64,"to64")
  DIRECTED_TOINT(0,_Decimal32,"32") DIRECTED_TOINT(1,_Decimal64,"64") DIRECTED_TOINT(2,_Decimal128,"128")
  DIRECTED_TOBIN(0,_Decimal32,"32",float,"b32") DIRECTED_TOBIN(1,_Decimal64,"64",double,"b64") DIRECTED_TOBIN(2,_Decimal128,"128",long double,"x87")
  DIRECTED_TOBIN(2,_Decimal128,"128",__float128,"b128") DIRECTED_TOBIN(0,_Decimal32,"32",_Float16,"b16")
}
int main(int argc,char**argv){
  if(argc>1&&!strcmp(argv[1],"directed")){if(argc>2)__dfp_set_round(atoi(argv[2]));directed();return 0;}
  long n=argc>1?atol(argv[1]):1000; if(argc>2){s[0]^=strtoull(argv[2],0,0);} if(argc>3)__dfp_set_round(atoi(argv[3]));
  ARITH(0,_Decimal32,"32",sd) ARITH(1,_Decimal64,"64",dd) ARITH(2,_Decimal128,"128",td)
  RAWCMP(0,_Decimal32,"32",sd) RAWCMP(1,_Decimal64,"64",dd) RAWCMP(2,_Decimal128,"128",td)
  CONVD(0,_Decimal32,"32",1,_Decimal64,"to64") CONVD(0,_Decimal32,"32",2,_Decimal128,"to128")
  CONVD(1,_Decimal64,"64",0,_Decimal32,"to32") CONVD(1,_Decimal64,"64",2,_Decimal128,"to128")
  CONVD(2,_Decimal128,"128",0,_Decimal32,"to32") CONVD(2,_Decimal128,"128",1,_Decimal64,"to64")
  TOINT(0,_Decimal32,"32") TOINT(1,_Decimal64,"64") TOINT(2,_Decimal128,"128")
  FROMINT(0,_Decimal32,"32") FROMINT(1,_Decimal64,"64") FROMINT(2,_Decimal128,"128")
  FROMBIN(float,8,23,0,"b32",0,_Decimal32,"32") FROMBIN(float,8,23,0,"b32",1,_Decimal64,"64") FROMBIN(float,8,23,0,"b32",2,_Decimal128,"128")
  FROMBIN(double,11,52,0,"b64",0,_Decimal32,"32") FROMBIN(double,11,52,0,"b64",1,_Decimal64,"64") FROMBIN(double,11,52,0,"b64",2,_Decimal128,"128")
  FROMBIN(long double,15,63,1,"x87",0,_Decimal32,"32") FROMBIN(long double,15,63,1,"x87",1,_Decimal64,"64") FROMBIN(long double,15,63,1,"x87",2,_Decimal128,"128")
  FROMBIN(__float128,15,112,0,"b128",0,_Decimal32,"32") FROMBIN(__float128,15,112,0,"b128",1,_Decimal64,"64") FROMBIN(__float128,15,112,0,"b128",2,_Decimal128,"128")
  FROMBIN(_Float16,5,10,0,"b16",0,_Decimal32,"32") FROMBIN(_Float16,5,10,0,"b16",1,_Decimal64,"64") FROMBIN(_Float16,5,10,0,"b16",2,_Decimal128,"128")
  TOBIN(float,"b32",0,_Decimal32,"32",-60,100) TOBIN(float,"b32",1,_Decimal64,"64",-70,110) TOBIN(float,"b32",2,_Decimal128,"128",-90,130)
  TOBIN(double,"b64",0,_Decimal32,"32",-101,190) TOBIN(double,"b64",1,_Decimal64,"64",-345,670) TOBIN(double,"b64",2,_Decimal128,"128",-370,700)
  TOBIN(long double,"x87",0,_Decimal32,"32",-101,190) TOBIN(long double,"x87",1,_Decimal64,"64",-398,760) TOBIN(long double,"x87",2,_Decimal128,"128",-5000,10000)
  TOBIN(__float128,"b128",0,_Decimal32,"32",-101,190) TOBIN(__float128,"b128",1,_Decimal64,"64",-398,760) TOBIN(__float128,"b128",2,_Decimal128,"128",-5010,10020)
  TOBIN(_Float16,"b16",0,_Decimal32,"32",-20,40) TOBIN(_Float16,"b16",1,_Decimal64,"64",-30,50) TOBIN(_Float16,"b16",2,_Decimal128,"128",-50,70)
  return 0;}
