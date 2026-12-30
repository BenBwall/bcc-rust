#include <limits.h>
#include <stddef.h>
#include "sys3.h"
#define U_OVF (INT_MAX + 1)
#define U_BIGLD 1e400L
#define U_ID(x) (x)
enum E { E_ONE = 1, E_BIG = 300, E_NEG = -5 };
struct S { char a; short b; unsigned char c; int arr[4]; };
struct KS { int m; unsigned char u; };
extern _Bool g_b; extern char g_c; extern signed char g_sc; extern unsigned char g_uc; extern short g_s;
extern unsigned short g_us; extern int g_i; extern unsigned g_u; extern long g_l; extern unsigned long g_ul;
extern long long g_ll; extern unsigned long long g_ull; extern size_t g_sz; extern enum E g_e;
extern float g_f; extern double g_d; extern long double g_ld; extern void *g_p; extern int g_arr[10];
extern _Atomic int g_ai; extern _Atomic char g_ac; extern _Atomic unsigned short g_aus; extern _Atomic float g_af;
extern volatile short g_vs; extern volatile unsigned char g_vuc; extern const volatile int g_cvi;
static const int fk = 300; static const unsigned fku = 4000000000u; static const long long fkbig = 0x123456789LL;
static const int fkneg = -7; static const int fkarr[3] = {300, -1, 70000}; static const struct KS fkst = {70000, 200};
extern const int fkext;
void s_v__Bool(_Bool); extern _Bool v__Bool;
void s_v_char(char); extern char v_char;
void s_v_signed_char(signed char); extern signed char v_signed_char;
void s_v_unsigned_char(unsigned char); extern unsigned char v_unsigned_char;
void s_v_short(short); extern short v_short;
void s_v_unsigned_short(unsigned short); extern unsigned short v_unsigned_short;
void s_v_int(int); extern int v_int;
void s_v_unsigned(unsigned); extern unsigned v_unsigned;
void s_v_long(long); extern long v_long;
void s_v_unsigned_long(unsigned long); extern unsigned long v_unsigned_long;
void s_v_long_long(long long); extern long long v_long_long;
void s_v_unsigned_long_long(unsigned long long); extern unsigned long long v_unsigned_long_long;
void s_v_enum_E(enum E); extern enum E v_enum_E;
void s_v_size_t(size_t); extern size_t v_size_t;
void s_v___int128(__int128); extern __int128 v___int128;
void s_v_unsigned___int128(unsigned __int128); extern unsigned __int128 v_unsigned___int128;
void s_v_float(float); extern float v_float;
void s_v_double(double); extern double v_double;
void s_v_long_double(long double); extern long double v_long_double;
void s_v__Float16(_Float16); extern _Float16 v__Float16;
struct BF0 { int f : 32; int pad; } bf0;
struct BF1 { _Bool f : 1; int pad; } bf1;
struct BF2 { long f : 40; int pad; } bf2;
struct BF3 { unsigned f : 3; int pad; } bf3;
struct BF4 { long f : 56; int pad; } bf4;
struct BF5 { unsigned f : 32; int pad; } bf5;
struct BF6 { long f : 57; int pad; } bf6;
struct BF7 { short f : 15; int pad; } bf7;
struct BF8 { unsigned long long f : 52; int pad; } bf8;
struct BF9 { unsigned short f : 15; int pad; } bf9;
struct BF10 { unsigned long long f : 59; int pad; } bf10;
struct BF11 { unsigned f : 25; int pad; } bf11;
struct BF12 { enum E f : 2; int pad; } bf12;
struct BF13 { int f : 22; int pad; } bf13;
struct BF14 { short f : 1; int pad; } bf14;
struct BF15 { unsigned short f : 15; int pad; } bf15;
struct BF16 { unsigned __int128 f : 1; int pad; } bf16;
struct BF17 { long long f : 21; int pad; } bf17;
struct BF18 { unsigned short f : 16; int pad; } bf18;
struct BF19 { unsigned __int128 f : 64; int pad; } bf19;
struct BF20 { unsigned char f : 8; int pad; } bf20;
struct BF21 { long long f : 14; int pad; } bf21;
struct BF22 { unsigned __int128 f : 127; int pad; } bf22;
struct BF23 { long f : 61; int pad; } bf23;
static unsigned long fs62 = (1 / 0);
static long long fs63 = 1 ? 0 : (3 << 30);
static long double fs64[2] = { 1, (1LL << 63) };
static int fs65 = (-LLONG_MIN);
static unsigned long fs66 = (INT_MIN >> 32);
static long long fs67[2] = { 1, (-LLONG_MIN) };
enum { FE68 = (int)(LLONG_MAX * 2) };
static unsigned long long fs69 = 1 ? 0 : (-(-2147483647 - 1));
static _Bool fs70 = (1.0 / 0);
static int fs71 = 0 && ((0u - 1));
enum { FE72 = (int)(-1 << 1) };
static double fs73 = 1 ? 0 : ((char)300 + 0);
static size_t fs74 = (ULLONG_MAX + 1);
static int fs75 = 0 && ((1 ? INT_MAX + 1 : 0));
static long long fs76 = 1 ? 0 : (INT_MIN * -1);
enum { FE77 = (int)(0 && 1 / 0) };
static long long fs78 = 0 ? (0u - 1) : 1;
static int fs79 = 0 && ((-LLONG_MIN));
static int fs80 = 0 && ((1 >> -1));
static unsigned char fs81 = 0 ? (INT_MAX * 2) : 1;
static unsigned char fs82[2] = { 1, SYS_ID(INT_MAX + 1) };
static unsigned long fs83 = 0 ? (UINT_MAX + 1) : 1;
static double fs84 = 1 ? 0 : (SHRT_MAX * SHRT_MAX * 4);
static float fs85 = 1 ? 0 : (-1 << 31);
static _Float16 fs86 = (255 << 24);
static size_t fs87[2] = { 1, (INT_MIN % -1) };
static unsigned long long fs88 = (INT_MIN * -1);
static _Float16 fs89 = 1 ? 0 : (INT_MIN >> 32);
static long double fs90 = (0.0 / 0);
static signed char fs91 = ((short)L'\xffff');
static enum E fs92 = 0 ? (65536 * 65536) : 1;
static int fs93 = 0 && ((1 % 0));
static unsigned char fs94 = 0 ? (-(-2147483647 - 1)) : 1;
static unsigned short fs95[2] = { 1, (255 << 24) };
static int fs96 = 0 && (E_ONE);
static char fs97[2] = { 1, (INT_MAX + 1) };
static unsigned long long fs98 = (-(-2147483647 - 1));
static enum E fs99 = 1 ? 0 : (0 - 1u);
static unsigned long long fs100 = 1 ? 0 : (INT_MAX * 2);
static int fs101 = 0 && ((1 << -1));
static unsigned short fs102 = 0 ? (255 << 24) : 1;
static long long fs103 = (INT_MIN - 1);
static long double fs104[2] = { 1, (1 << __builtin_ctz(0x80000000)) };
static int fs105 = 0 && ((INT_MIN * -1));
static long fs106 = 1 ? 0 : (U_OVF);
static int fs107 = (1 ? INT_MAX + 1 : 0);
enum { FE108 = (int)(256 << 24) };
static long long fs109 = 1 ? 0 : (1.0 / 0);
enum { FE110 = (int)(INT_MIN / -1) };
static __int128 fs111 = 1 ? 0 : (INT_MIN * -1);
static unsigned char fs112 = (1 << 31);
static unsigned short fs113 = (SHRT_MAX * SHRT_MAX * 4);
static float fs114 = 1 ? 0 : 1e4932L;
static unsigned char fs115 = 0 ? (1 ? INT_MAX + 1 : 0) : 1;
static long fs116 = 0 ? L'\xffff' : 1;
static int fs117 = 0 && ((0u - 1));
static int fs118 = 0 && ((65536 * 65536));
static int fs119 = 256;
static unsigned long fs120 = 1 ? 0 : (1 >> -1);
static unsigned short fs121 = 0 ? -2147483648 : 1;
static int fs122 = 0 && ((1 << -1));
static long long fs123 = 1 ? 0 : (-INT_MIN);
static long fs124 = 1 ? 0 : 127;
static long double fs125 = (ULLONG_MAX + 1);
static int fs126 = 0 && (256);
static _Float16 fs127 = 1 ? 0 : (LLONG_MAX + 1);
enum { FE128 = (int)(0 - 1u) };
static unsigned short fs129 = 0 ? 0.0 : 1;
static double fs130 = 1 ? 0 : (0 && 1 / 0);
static unsigned long long fs131 = (-LLONG_MIN);
static unsigned fs132 = (1u << 32);
static long long fs133[2] = { 1, 2147483648 };
static unsigned __int128 fs134 = (1e308 * 10);
static unsigned long long fs135[2] = { 1, (U_OVF) };
static int fs136 = 0 && (((1 << 31) - 1));
static unsigned long long fs137 = 0 ? -128 : 1;
static unsigned __int128 fs138 = 1 ? 0 : __builtin_clrsb(0x80000000);
static unsigned long long fs139 = (1u >> 40);
enum { FE140 = (int)(1LL << 63) };
static long long fs141 = 1 ? 0 : 1e10;
static unsigned fs142 = 1 ? 0 : ((unsigned char)((int)(1L << 63)));
static long double fs143 = 0 ? (INT_MIN - 1) : 1;
static __int128 fs144 = (1 << -1);
void fn1(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = E_NEG | (kc << 2);
  v_double = 1 ? (-kneg) : ({ enum E t_ = (1 << 31); t_; });
  { char l_ = (LLONG_MIN / -1); (void)l_; }
  g_i = (int)sizeof(({ int t_ = (1.5 < ((short)(1 << 20))); t_; })) + (int)_Alignof(size_t);
  { _Float16 l_ = _Generic(g_d, long double: _Generic(g_u, long: cvp, short: 0.0, default: 1), char: kcf, default: __builtin_bswap16(0x80000000)); (void)l_; }
  g_i = bf17.f < 1;
  bf15.f++;
  bf2.f -= -549755813888LL;
  v_long = 1 ? kcf : 0x1p128L;
  v_float += -32769;
  v_signed_char = _Generic(g_d, unsigned: (2147483648 - 1e39L), long double: (offsetof(struct S, b) * -1), int: (1 || 1 / 0), default: karr[1]);
  s_v_unsigned(__builtin_choose_expr(0, 70000, g_s));
  s_v_unsigned_short(__builtin_constant_p(255));
  g_aus += _Generic(kc, long double: 0x1p128L, char: (LLONG_MIN / -1), short: ({ long double t_ = g_c; t_; }), default: 32767);
  g_b = bf11.f == 0;
  bf19.f |= (-_Generic(g_u, long: kneg, long double: 255, default: 3.5e38));
  v_unsigned_char = g_i ? (__builtin_types_compatible_p(long, unsigned) << 31) : ((short)(1 << 20));
  g_i = kst.m != cup;
  s_v__Bool(({ unsigned long t_ = _Generic((char)0, int: (1 ? INT_MAX + 1 : 0), char: (1 << 31 >> 31), default: U_BIGLD); t_; }));
  v_long = _Generic(1.0, short: kuc, unsigned char: 0.0, double: kneg, default: g_d);
  v__Bool = g_i ? (INT_MIN % -1) : (LLONG_MAX + 1);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn2(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  { long double l_ = g_ull; (void)l_; }
  v_signed_char = ((kn & 0xff) % (~INT_MIN));
  g_i = 0 || (v_long_double = 2147483647);
  { long double l_ = (__builtin_ffs(~0) ? (0 && 1 / 0) : ksc); (void)l_; }
  g_i = g_uc == g_sz;
  { int l_ = karr[2]; (void)l_; }
  g_i = kss != g_sz;
  switch (g_s) { case (65536 * 65536): break; default: break; }
  { short l_ = (-_Generic('a', float: (UINT_MAX + 1))); (void)l_; }
  switch (g_s) { case (2 << 30): break; default: break; }
  v_long = 1 ? (-1 << 31) : ((-1 >> 64) ? (g_u << __builtin_ffs(g_u)) : ((char)300 + 0));
  v_unsigned___int128 = ((float)4294967296);
  g_uc = kst.u & E_NEG;
  v___int128 -= (1 >> -1);
  v___int128 |= ({ unsigned t_ = (-kneg); t_; });
  g_uc = (kc + 1) - fkarr[1];
  v_short = g_i ? ((__builtin_constant_p(p) ? 255 : -300) + (__builtin_labs(-300) == (0 && 1 / 0))) : fk;
  bf3.f = 1;
  v_unsigned___int128 = ((double)1e40);
  v__Bool = __builtin_object_size(p_ptr, 2);
  v___int128 = ((kn & 0xff) ? (1 << __builtin_ffs(8)) : 3.5e38);
  v_long = g_i ? (kstat % (kn == (INT_MIN * -1))) : ((LLONG_MAX + 1) ^ (1 << 33));
  v_unsigned___int128 = 0 ? _Generic(g_ld, char: __builtin_ffs(kc), unsigned: g_uc, int: (kc + 1), default: 3.5e38) : karr[0];
  v_double = 1 ? (-*pc) : _Generic(1.0, int: *pc, char: 0x1p-150L, long: (256 << 24), default: (1u >> 40));
  bf17.f = -bf17.f;
  bf20.f -= 127;
  v_long_double = (255 << 24);
  g_ai = (1e308 * 10);
  bf7.f |= 16383;
  s_v_unsigned___int128(_Generic(g_s, unsigned: __builtin_expect(70000, 1), float: kneg, default: (1 ? INT_MAX + 1 : 0)));
  v___int128 = ((double)0x1p-150L);
  g_uc = kul >> fku;
  v_double = _Generic(1u, char: __builtin_clz(0x10), long: _Generic(g_d, char: karr[1]), default: (1 << 31));
  bf14.f ^= (1LL << 63);
  bf13.f |= 2097151;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn3(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  s_v_unsigned_short(kst.u);
  v_signed_char = ((unsigned char)kn);
  g_vuc = ((-(-2147483647 - 1)) == g_uc);
  bf15.f *= 32767;
  s_v_long(_Generic(kc, short: (g_s * pc[1]), default: g_s));
  v_unsigned_short = 0 ? (256 << 24) : (1e-50 ? kstat : __builtin_labs(70000));
  s_v___int128(((1 << 31 >> 31) ? E_ONE : (-(-kneg))));
  v_float = _Generic(g_u, unsigned char: (INT_MIN % -1), char: E_NEG);
  v_short = (1e308 * 10);
  g_i = (int)sizeof(__builtin_choose_expr(1, 70000, g_s)) + (char)_Alignof(unsigned long long);
  v___int128 = g_uc;
  v_double = (_Generic((char)0, double: kst.m, float: L'\xffff') - 0);
  g_uc = cp >> fk;
  g_i = (int)sizeof(g_s) + (short)_Alignof(short);
  v_unsigned_long = 1.0L;
  g_uc = (kbig * 2) + kst.u;
  bf1.f = 1;
  v___int128 = -128;
  v_long_long = 0 ? g_ai : __builtin_expect(0x1ff, 1);
  g_i = 0 && (v_size_t = _Generic(1, int: kss, unsigned char: E_ONE, unsigned: g_e, default: __builtin_choose_expr(0, 1.5, g_s)));
  g_i = 1 && (v_unsigned_long_long = (kn & 0xff));
  g_uc = fkneg >> fkneg;
  v_double = __builtin_bswap16(g_u);
  { signed char l_ = (1 || 1 / 0); (void)l_; }
  g_i = _Generic(g_c, float: g_ai, int: (INT_MIN / -1), default: ((unsigned long)E_BIG)) < g_ul;
  g_vuc += g_ull;
  s_v_unsigned_long_long(__builtin_constant_p(0x80000000));
  v_char = 0 ? cp : E_BIG;
  v_size_t = 0 ? (INT_MIN >> 32) : __builtin_clzll(g_u);
  bf22.f &= 1;
  v_unsigned_short = (g_i << __builtin_popcount(2));
  bf4.f &= fkst.m;
  bf4.f = 256;
  v_double = g_i ? 4294967295 : _Generic(1, double: (255 << 24), default: __builtin_object_size(g_arr, 1));
  switch (g_u) { case (SHRT_MAX * SHRT_MAX * 4): break; default: break; }
  bf14.f++;
  v_unsigned_short = cvp;
  v_unsigned_short = (g_ull << __builtin_ctzll(g_u));
  v_signed_char = g_i ? (1 / 0) : *pc;
  { long l_ = karr[1]; (void)l_; }
  v_size_t = kcf;
  v_unsigned_char = g_c;
  bf18.f <<= 2;
  { signed char l_ = _Generic(g_s, unsigned char: cup, default: ((65536 * 65536) || (1L << 63))); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn4(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_unsigned_short = (0.0 / 0);
  v__Float16 = (offsetof(struct S, arr[0x7fffffff]) * 1);
  v_unsigned_char = ((long double)-1);
  bf21.f = 1;
  v__Float16 = __builtin_expect(1 << 31, 1);
  bf21.f ^= 1;
  v__Float16 = _Generic(g_s, float: _Generic(g_l, float: ((1 << __builtin_parity((g_u | 1))) ? (1L << 31) : (0.0 / 0)), unsigned char: ((unsigned long long)(U_OVF)), default: __builtin_constant_p(g_i)), short: (__builtin_constant_p(8) ? -1 : g_c), unsigned char: ({ short t_ = _Generic(g_u, double: fku, float: (__builtin_constant_p(~0) ? 300 : 1), default: kul); t_; }), default: (cvp < SYS_BIGLD));
  bf9.f -= 1;
  v_char /= ((char)(-(1u >> 40)));
  { long long l_ = (1e308 * 10); (void)l_; }
  v_enum_E = (UINT_MAX + 1);
  g_i = 0 || (v_double = (SHRT_MAX * SHRT_MAX * 4));
  s_v__Float16((1 % 0));
  v_enum_E *= (~INT_MIN);
  v_int = g_i ? ((-(SYS_OVF)) * g_ai) : ({ unsigned t_ = (-kneg); t_; });
  v_short = g_i ? kstat : (16777217.0L * (~INT_MIN));
  s_v_char(1e40);
  g_ac = 0x1p-150L;
  v_long_double = ((long double)-2147483648);
  { unsigned long long l_ = __builtin_constant_p(0); (void)l_; }
  v_signed_char = E_NEG;
  v_float = g_i ? (-1 >> 64) : g_vs;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn5(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = bf2.f + 1;
  v_unsigned = g_i ? 16777217.0L : (__builtin_labs(LLONG_MIN) ? (1 ? INT_MAX + 1 : 0) : (0 ? 1 / 0 : 5));
  switch (g_uc) { case 70000: break; default: break; }
  g_i = (int)sizeof(__builtin_choose_expr(0, 300, 1e10)) + (char)_Alignof(long long);
  v_unsigned_long = ((float)L'\xffff');
  v_long_double = 0 ? _Generic(g_u, int: g_ull, float: ((0.0 / 0) ^ (kc + 1)), default: ({ unsigned short t_ = (256 << 24); t_; })) : (INT_MIN % -1);
  s_v_unsigned_char((255 << 24));
  switch (g_i) { case 300: break; default: break; }
  g_uc = pc[1] * karr[1];
  --bf18.f;
  g_uc = karr[0] | kneg;
  v_size_t = 1 ? _Generic(g_i, short: (1 % 0), long double: (-(-2147483647 - 1))) : _Generic((char)0, long: (1 << 33), default: 3.5e38);
  v_unsigned___int128 <<= (kn & 0xff);
  v_long = _Generic(g_f, long: kn, default: ((INT_MIN / -1) - g_vs));
  v_enum_E = _Generic(g_u, long: __builtin_labs(LLONG_MIN), default: __builtin_popcount(3));
  s_v_unsigned(karr[0]);
  { double l_ = _Generic(g_d, short: (g_l ? (SHRT_MAX * SHRT_MAX * 4) : __builtin_expect(0x1ff, 0)), default: (16777217.0L ? E_NEG : (-1 << 31))); (void)l_; }
  v_unsigned_char = _Generic(g_c, short: __builtin_abs(g_i), unsigned char: (ksc << g_l), double: kst.m, default: _Generic(g_u, unsigned: 65535, double: g_uc, default: g_e));
  { long l_ = ((char)(3 << 30)); (void)l_; }
  bf9.f <<= 16384;
  g_vs += (g_c || (0x7fffffff + 0x7fffffff));
  g_af -= -128;
  v_size_t = (__builtin_constant_p(0x80) ? 300 : 1);
  { size_t l_ = ((INT_MIN - 1) << (kn & 0xff)); (void)l_; }
  v___int128 = 1 ? __builtin_bswap32(p) : __builtin_object_size(&g_i, 2);
  bf8.f &= 0;
  g_i = 1 && (v_long_double = (((1 << __builtin_popcount(3)) ? (~INT_MIN) : (1 >> -1)) / ((1LL << 64) & (0.0 / 0))));
  v__Float16 = karr[0];
  s_v_unsigned_long((__builtin_types_compatible_p(int, char) << 300));
  bf22.f++;
  v_unsigned_short = ((double)32768);
  switch (g_s) { case ((1 << 31) - 1): break; default: break; }
  v_unsigned___int128 += (0xff >> __builtin_ctz(2));
  s_v_int(({ int t_ = (-3.5e38); t_; }));
  { unsigned long long l_ = kneg; (void)l_; }
  v_long_long = _Generic(g_c, double: (__builtin_ffs(cp) ? ksc : (1 << -1)), default: ((0.0 / 0) ? kneg : g_i));
  { unsigned char l_ = __builtin_choose_expr(0, 1.5, -129); (void)l_; }
  g_uc = kul << kst.u;
  s_v_unsigned(({ long double t_ = kc; t_; }));
  s_v_long(fku);
  s_v__Bool(_Generic(1u, short: ({ enum E t_ = (INT_MIN >> 32); t_; }), unsigned char: ((INT_MIN * -1) >> kstat), int: (1u << 32), default: (-kneg)));
  v_double = _Generic(g_f, double: (1u << 32), float: __builtin_abs(g_i), default: ((-1 << 1) < (-LLONG_MIN)));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn6(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = ((1 << 31) - 1) != g_ull;
  v___int128 = _Generic(g_ld, unsigned char: 4294967296, char: kc, default: _Generic('a', char: ks, default: (offsetof(struct S, a) << 1000)));
  switch (g_u) { case (LLONG_MIN / -1): break; default: break; }
  v_long_double = _Generic(g_ld, int: ((-__builtin_choose_expr(1, -1, 1e10)) >> E_NEG), unsigned: _Generic((short)1, int: __builtin_clzl((1u << 31)), default: __builtin_expect(70000, 1)));
  v_unsigned_long_long = _Generic(1.0, char: kn, int: ({ long long t_ = kcf; t_; }), default: (1u >> 40));
  g_i = (int)sizeof(_Generic('a', unsigned char: (INT_MIN % -1), short: _Generic(1, long double: E_NEG, unsigned: (-1 << 31)), default: g_i)) + (short)_Alignof(_Float16);
  v_char = 1 ? (-kneg) : (((char)300 + 0) + __builtin_expect(0x1ff, 1));
  v_unsigned_long_long -= (~INT_MIN);
  v_size_t |= (offsetof(struct S, arr[0x7fffffff]) * 1000);
  { char l_ = fkarr[1]; (void)l_; }
  bf7.f <<= 1;
  v_unsigned_short = _Generic(0L, float: SYS_ID(INT_MAX + 1), default: (kc << 2));
  { short l_ = fku; (void)l_; }
  v_double = _Generic(g_l, double: _Generic(g_i, long: karr[0], short: 65535, default: __builtin_constant_p(g_i)), unsigned: __builtin_bswap32(0x80), short: (1.0L ? g_e : ((long)(LLONG_MIN / -1))), default: fkneg);
  { short l_ = 0x1p64L; (void)l_; }
  g_i = (int)sizeof((1e-50 < (1 >> -1))) + (short)_Alignof(signed char);
  { _Bool l_ = (1 << __builtin_ffs(0x100)); (void)l_; }
  v_unsigned = kst.u;
  v_long_double = g_s;
  g_i = (0 - 1u) < g_u;
  v__Bool = (1 || 1 / 0);
  { size_t l_ = __builtin_expect(300, 1); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn7(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = cp + karr[0];
  g_i = 1 || (v_size_t = ((1 / 0) << (-1 >> 64)));
  s_v_float(__builtin_constant_p(kn));
  bf21.f ^= 16383;
  v_unsigned_long_long = _Generic(0L, int: _Generic(kc, long double: g_s, int: _Generic(g_f, char: 0x1p-150L, unsigned: __builtin_choose_expr(1, 300, 300), long: (-1 >> 64), default: g_ld), float: (-g_ai), default: g_c), float: (INT_MIN >> 32), long double: ((unsigned short)((-1e308 * 10) + (-1 << 1))), default: (1LL << 64));
  v_float = g_i ? ksc : (__builtin_llabs(-300) ^ L'\xffff');
  v_int = _Generic(g_c, double: ((long long)(kn & 0xff)), default: g_i);
  bf19.f++;
  s_v_unsigned_char(({ unsigned t_ = 0x1p127L; t_; }));
  g_i = (int)sizeof(({ unsigned long t_ = (SYS_OVF); t_; })) + (int)_Alignof(long double);
  v_char = ((float)256);
  g_uc = fku << (kbig * 2);
  { unsigned l_ = _Generic(1.0, double: 128, char: _Generic(g_c, int: __builtin_clz(0x10), default: (SHRT_MAX * SHRT_MAX * 4)), long: (__builtin_types_compatible_p(int, char) << 300), default: (-1 << 1)); (void)l_; }
  v_unsigned_char = g_i ? 128 : __builtin_labs(-300);
  g_aus += __builtin_popcountl(kn);
  v_char = 1e-50;
  v_unsigned_long = fkneg;
  { _Bool l_ = kll; (void)l_; }
  v_float = 1 ? g_e : '\xff';
  g_vs = ((size_t)(LLONG_MIN / -1));
  bf6.f = 144115188075855871LL;
  bf16.f |= (kss << (kc << 2));
  v_short = g_i ? __builtin_expect(g_i, 0) : g_s;
  v_double += __builtin_bswap16(~0);
  bf6.f -= _Generic(g_c, short: (2 << 30), char: (__builtin_types_compatible_p(long, int) - -1), default: *pc);
  { long long l_ = g_uc; (void)l_; }
  g_i = 0 || (v_unsigned_long = (-INT_MIN));
  g_aus = (1L << 63);
  switch (g_u) { case (-1 << 1): break; default: break; }
  { long long l_ = (__builtin_ffs(0x10) ? E_NEG : __builtin_ffs(0)); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn8(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = (kc << 2) * fkarr[1];
  v_signed_char = g_vs;
  bf14.f = -bf14.f;
  bf10.f <<= ({ short t_ = (255 << 24); t_; });
  v_long_double += p;
  v_char = g_i ? _Generic('a', float: g_d, default: (offsetof(struct S, c) * -1)) : _Generic((short)1, long double: -0.0, default: kbig);
  v_unsigned___int128 = __builtin_choose_expr(1, 300, 300);
  bf10.f |= 288230376151711743LL;
  s_v_unsigned_long_long(__builtin_choose_expr(1, 70000, 300));
  g_i = (int)sizeof(_Generic(g_s, short: kc, unsigned: _Generic(1u, long double: (1 / 0), unsigned char: (U_OVF), default: ksc))) + (short)_Alignof(long long);
  v_unsigned = karr[2];
  v__Float16 = _Generic((short)1, float: (-kst.u), double: ((unsigned)((1 % 0) ? g_i : *pc)), long: kul, default: 0x1p64L);
  g_aus -= (INT_MAX + 1);
  s_v_char(__builtin_object_size(p_ptr, 0));
  bf15.f = -16384;
  v_unsigned = E_NEG;
  switch (g_s) { case (65536 * 65536): break; default: break; }
  g_uc = E_BIG + kc;
  bf4.f = -bf4.f;
  g_aus -= g_u;
  v_char = 1e10;
  switch (g_i) { case (UINT_MAX + 1): break; default: break; }
  s_v_short((1 || 1 / 0));
  v_unsigned_long = g_i ? ((1 << __builtin_parity(0x80000000)) ? 0xffffffffffffffff : g_ld) : (256 << 24);
  { signed char l_ = _Generic(g_f, unsigned char: ({ long double t_ = (1 << __builtin_popcount(g_i)); t_; }), long: 1e39L, default: ({ unsigned long long t_ = (1LL << 63); t_; })); (void)l_; }
  v_char = (1 >> -1);
  g_i = (int)sizeof((((1 << 30 << 2) && (long double)1e300) ? ((U_OVF) >> g_u) : ((-1 << 31) << (INT_MIN >> 32)))) + (char)_Alignof(long double);
  v_long = _Generic(1u, float: 0x1p64L, default: kbig);
  g_uc = cvp | kll;
  { __int128 l_ = (*pc < (INT_MIN % -1)); (void)l_; }
  v_int = (_Generic((char)0, long: kv, char: 255, default: __builtin_object_size(g_p, 3)) < (1 << __builtin_ffs(0x80000000)));
  v_char = (__builtin_types_compatible_p(long, int) - -1);
  { signed char l_ = (__builtin_popcountll(1) - kst.u); (void)l_; }
  g_ac -= (0 && 1 / 0);
  v_double = _Generic(g_ld, double: -1, default: ({ long double t_ = SYS_ID(INT_MAX + 1); t_; }));
  v_int = g_i ? (0u - 1) : ((kn & 0xff) < (LLONG_MAX + 1));
  { long long l_ = cup; (void)l_; }
  v_int = _Generic('a', long double: g_c, unsigned char: kbig, char: (-L'\xffff'), default: (offsetof(struct S, arr[100]) << 20));
  { long long l_ = __builtin_expect(300, 0); (void)l_; }
  g_i = 1 && (v_unsigned_long = (~INT_MIN));
  { long l_ = (g_ld >> __builtin_expect(INT_MAX + 1, 0)); (void)l_; }
  { double l_ = 0xffffffffffffffff; (void)l_; }
  v_unsigned_long_long = g_i ? 3.5e38 : g_uc;
  v_unsigned_long = 0 ? -1.5 : (1L << 63);
  bf7.f = g_ai;
  g_ac -= (LLONG_MAX * 2);
  v_long_long = p;
  v_short = _Generic(1, long double: (pc[1] % __builtin_llabs(INT_MIN)), unsigned char: kneg, default: ((_Bool)kstat));
  { unsigned char l_ = kst.m; (void)l_; }
  switch (g_s) { case (0u - 1): break; default: break; }
  { long l_ = _Generic(g_u, unsigned: (1 << 32), default: kss); (void)l_; }
  v___int128 += _Generic(g_i, double: fk, default: (SYS_ID(INT_MAX + 1) ^ (1 << 31)));
  v_unsigned = 1e-320;
  v_unsigned = (-1 << __builtin_ctz(kn));
  g_i = bf3.f < 1;
  g_uc = kstat << (kc + 1);
  v_int = g_i ? 127 : 2147483647;
  g_uc = bf18.f;
  g_uc = kst.m & kuc;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn9(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_enum_E = _Generic(1, unsigned char: SYS_ID(INT_MAX + 1), long: (kuc ? ((_Bool)1e309L) : g_f), default: (kbig * 2));
  switch (g_u) { case (2 << 30): break; default: break; }
  v_unsigned___int128 = karr[1];
  bf23.f = 0;
  { enum E l_ = ({ unsigned long long t_ = g_uc; t_; }); (void)l_; }
  v_size_t = karr[2];
  g_i = 0 || (v_unsigned_char = (1LL << 63));
  v_unsigned___int128 = ((double)-1);
  { unsigned long long l_ = kuc; (void)l_; }
  s_v_enum_E(g_e);
  bf6.f &= __builtin_choose_expr(1, 70000, -129);
  switch (g_s) { case (INT_MIN / -1): break; default: break; }
  g_ai -= pc[1];
  v_short = (1 << 33);
  v_unsigned_long = ((karr[0] ^ (1 << 31)) < __builtin_constant_p(255));
  s_v_short(__builtin_constant_p(kc));
  switch (g_s) { case 70000: break; default: break; }
  v_unsigned___int128 = fk;
  v_long_long = __builtin_abs(70000);
  v_int = _Generic(g_s, double: (__builtin_object_size(&g_i, 3) | (fk ? (0u - 1) : 0)), char: 65536, default: 65535);
  s_v_long((1 << 31 >> 31));
  g_i = 1 && (v_short = (-(__builtin_constant_p(0xffffffff) ? 300 : g_c)));
  g_i = (int)sizeof((-1 << 1)) + (short)_Alignof(short);
  { int l_ = _Generic((short)1, double: (INT_MIN * -1), long double: _Generic(g_c, double: (1.0 / 0), default: (1 << 30 << 2)), unsigned: (1 / 0), default: 4294967295); (void)l_; }
  g_i = (int)sizeof(1) + (int)_Alignof(unsigned long);
  v_unsigned_short = _Generic(kc, double: g_l, int: ({ int t_ = ((LLONG_MAX + 1) && 0x1p128L); t_; }), default: (kc << 2));
  g_vs += __builtin_ffs(0x10);
  v_double = 0 ? (256 << 24) : ((g_i >> __builtin_popcount(kn)) ? (kn & 0xff) : (kbig * 2));
  { signed char l_ = (offsetof(struct S, b) << -1); (void)l_; }
  v_long_long = kn;
  { unsigned char l_ = 2.5L; (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn10(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  switch (g_u) { case (U_OVF): break; default: break; }
  v_unsigned = _Generic(0L, long: ({ unsigned short t_ = (INT_MIN - 1); t_; }), char: (1u >> 40), float: ((long)(1 || 1 / 0)), default: kss);
  g_ac = (g_ull >> __builtin_ctzll(kn));
  v_signed_char = _Generic(1.0, float: (kn ? __builtin_constant_p(-1) : (kc + 1)), default: _Generic(1u, int: (1e-50 / __builtin_llabs(INT_MIN)), unsigned char: (32768 - __builtin_parity(0)), default: _Generic(1, char: kstat, float: (0xff >> __builtin_popcount(cp)), default: (kc << 2))));
  v_unsigned = g_i ? (-(-kneg)) : ((long double)1e300 | E_NEG);
  g_i = bf7.f + 1;
  v_unsigned_long_long = g_l;
  g_uc = kcf * kv;
  v___int128 = ((float)U_BIGLD);
  switch (g_i) { case (0.0 / 0): break; default: break; }
  g_i = (int)sizeof(SYS_BIGLD) + (char)_Alignof(int);
  g_i = 1 || (v_long_long = 32768);
  v_long /= ((offsetof(struct S, b) + 1) + cp);
  v_unsigned_long_long = _Generic(kc, float: ((char)300 + 0), long double: _Generic(g_u, float: (65536 * 65536), unsigned: __builtin_ctzll(p), short: __builtin_clz(~0), default: (-kll)), short: __builtin_choose_expr(1, 70000, g_s), default: kul);
  g_uc = kcf + kst.u;
  v_unsigned_long = 1 ? -0.0 : ((long long)g_i);
  v_unsigned_long = g_i ? kstat : (1 << 32);
  g_i = __builtin_abs(70000) != kc;
  g_i = ((1 << 31) - 1) != g_ull;
  v_long_long = _Generic(1.0, double: _Generic((short)1, double: _Generic(g_c, long: (0 - 1u), unsigned char: (__builtin_types_compatible_p(long, int) + 8)), char: g_e, default: 65536), long double: g_u, default: (__builtin_constant_p((1u << 31)) ? 300 : g_c));
  switch (g_u) { case (LLONG_MIN / -1): break; default: break; }
  { short l_ = __builtin_expect(70000, 1); (void)l_; }
  v_unsigned_char = _Generic(g_c, short: U_BIGLD, float: ksc, default: ((1 << 32) == -32769));
  g_i = 0 && (v_unsigned_long_long = (__builtin_types_compatible_p(char, unsigned) * 8));
  g_uc = cvp + kn;
  s_v__Float16(_Generic(g_c, char: (3 << 30), float: g_ull, unsigned char: kst.u));
  g_i = 1 || (v_signed_char = ((long)fku));
  g_aus += (1 << 31 >> 31);
  v_char = ((-kneg) && (-1 << 1));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn11(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_long_long = g_i ? (1 >> -1) : _Generic(g_l, char: kss, double: fku, long: (0u - 1), default: (-1e308 * 10));
  switch (g_u) { case (-1 << 31): break; default: break; }
  g_i = 1 || (v_long_double = E_BIG);
  v___int128 = (65536 && ((INT_MIN / -1) < (1 << 33)));
  bf20.f <<= fkst.m;
  v_size_t = ((long double)300);
  v_int = __builtin_llabs(70000);
  v_unsigned_long = 0 ? (g_u << __builtin_ctz(g_i)) : (2.5L * kss);
  switch (g_u) { case (0.0 / 0): break; default: break; }
  bf7.f = (1 << __builtin_parity(0x80000000));
  g_uc = kul + E_ONE;
  v_unsigned_long = 0 ? (kn & 0xff) : __builtin_choose_expr(1, 1.5, 300);
  g_i = (1 << __builtin_ctz(255)) < cup;
  bf2.f *= g_e;
  v_long_double = kuc;
  g_i = 0 || (v_char = g_l);
  g_b = bf9.f == 2;
  g_vuc = __builtin_popcount(255);
  v___int128 = fkbig;
  bf6.f &= -2;
  v_size_t = E_NEG;
  s_v_long_long(0x1p128L);
  s_v_long_long((__builtin_constant_p(8) ? 255 : -300));
  s_v_long(fkneg);
  v_unsigned___int128 <<= fkbig;
  g_i = 0 || (v___int128 = (LLONG_MAX * 2));
  g_i = (int)sizeof(g_uc) + (int)_Alignof(double);
  bf14.f *= -1;
  g_uc = (kc + 1) & karr[1];
  v_unsigned_short = (__builtin_constant_p(255) ? 70000 : g_c);
  g_i = __builtin_constant_p(kn) != kc;
  v_size_t = _Generic(0L, unsigned: (-1e308 * 10), int: (256 << 24), default: __builtin_expect(70000, 0));
  v_unsigned = 32767;
  g_uc = cvp << (kn & 0xff);
  s_v_unsigned(kv);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn12(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v__Float16 = ((double)0x1p-150L);
  v_enum_E = _Generic(kc, unsigned char: ({ short t_ = E_BIG; t_; }), int: ({ char t_ = kul; t_; }), default: 1);
  v_short = kstat;
  g_i = bf0.f < 4294967296LL;
  switch (g_c) { case (INT_MIN / -1): break; default: break; }
  switch (g_c) { case ((char)300 + 0): break; default: break; }
  v__Float16 = (kll ? (0 && 1 / 0) : fkst.m);
  { unsigned __int128 l_ = 1e-320; (void)l_; }
  { int l_ = g_ai; (void)l_; }
  v_long_long |= 3.5e38;
  { unsigned short l_ = (__builtin_constant_p(cp) ? 70000 : 1); (void)l_; }
  v_long_long = _Generic(1.0, int: (((INT_MIN >> 32) % (0xff >> __builtin_popcount(3))) ? ((short)(__builtin_types_compatible_p(char, signed) << 8)) : __builtin_ctzll(~0)));
  v_unsigned = __builtin_object_size(g_p, 2);
  v_signed_char = (0u - 1);
  g_i = (int)sizeof(__builtin_expect(-1, 1)) + (char)_Alignof(unsigned char);
  v_signed_char = (255 << 24);
  v__Bool = _Generic(0L, double: karr[0], unsigned char: g_uc, char: (cp | cp));
  s_v_float((long double)1e300);
  bf17.f |= (1LL << 64);
  g_uc = (-kneg) + kul;
  s_v_unsigned(karr[2]);
  v_int = _Generic(g_s, double: (1L << 31), unsigned char: (0.0 | (-(2 << 30))), float: ((short)(1 << 20)), default: 2.5L);
  bf8.f ^= (-INT_MIN);
  v__Float16 = 0 ? ({ long double t_ = ((1 << 31) - 1); t_; }) : 0x1p64L;
  s_v_long_double(kn);
  v_signed_char = 127;
  v_int = ((cup ^ (1u << 32)) & -0.0);
  g_i = bf6.f + 1;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn13(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_ac += __builtin_abs(70000);
  v_short = ((float)-129);
  v_unsigned_long = ((float)-32769);
  g_b = bf15.f == 1;
  v_unsigned_long_long = ((float)3.5e38);
  switch (g_uc) { case (ULLONG_MAX + 1): break; default: break; }
  g_i = 1 || (v_short = (INT_MIN * -1));
  g_i = 1 && (v__Float16 = (LLONG_MIN / -1));
  g_i = (int)sizeof((1e308 * 10)) + (char)_Alignof(long double);
  g_i = 65535 >= cup;
  { long long l_ = _Generic(g_d, unsigned: ((0 && 1 / 0) ? (1 >> -1) : g_c), long: (__builtin_constant_p(g_i) ? 300 : g_c)); (void)l_; }
  v_long_double += _Generic(1u, char: g_s);
  g_i = (int)sizeof(128) + (int)_Alignof(double);
  switch (g_uc) { case (1L << 63): break; default: break; }
  v_unsigned = 0.0;
  v_double += kstat;
  v_enum_E = (SYS_OVF);
  v__Float16 = 0 ? kst.m : (__builtin_constant_p(INT_MIN) ^ kc);
  s_v_int(((char)300 + 0));
  v_long_double = _Generic(g_i, float: (-1 << 1), unsigned char: kn, int: (UINT_MAX + 1), default: ks);
  g_uc = *pc & karr[0];
  v_size_t = (1 ? INT_MAX + 1 : 0);
  bf0.f = -bf0.f;
  { long long l_ = (SYS_OVF); (void)l_; }
  v_unsigned___int128 = -128;
  s_v_unsigned(__builtin_parity(0x100));
  v_float = _Generic((short)1, long double: __builtin_popcount(0x10), int: g_f, double: (-((0x7fffffff + 0x7fffffff) % (~INT_MIN))), default: (__builtin_types_compatible_p(long, int) * -1));
  g_i = (int)sizeof(__builtin_choose_expr(0, -1, -129)) + (short)_Alignof(double);
  bf21.f |= 8191;
  v_unsigned_long_long = (0 - 1u);
  g_i = (int)sizeof(((char)300 + 0)) + (char)_Alignof(float);
  v__Bool = ((double)SYS_BIGLD);
  bf15.f *= -16384;
  g_ai += ((char)_Generic(g_d, int: (1 << 30 << 2), short: kcf, char: (1 << __builtin_parity(cp)), default: __builtin_clz(0u)));
  g_vuc += (INT_MAX * 2);
  v_unsigned_long = _Generic((char)0, short: __builtin_ctz(0), unsigned: (-(kbig * 2)), default: (-1e308 * 10));
  g_uc = (kc << 2) * pc[1];
  v_double = E_ONE;
  s_v__Bool((*pc % g_d));
  bf4.f <<= 36028797018963968LL;
  v_unsigned *= __builtin_labs(INT_MIN);
  s_v_float(((long)4294967296));
  v___int128 = fk;
  g_i = 0 && (v_signed_char = 0x1p127L);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn14(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  s_v_double(_Generic(g_l, long double: fk, short: ((1e308 * 10) || *pc), unsigned: (__builtin_types_compatible_p(long, signed) << -1), default: (-(1L << 63))));
  bf9.f = 1;
  g_i = bf8.f + 1;
  g_uc = E_ONE | 300;
  g_i = (int)sizeof((-1 << 1)) + (short)_Alignof(_Bool);
  v_unsigned_char = __builtin_object_size(g_p, 0);
  g_i = 0 || (v___int128 = _Generic(1u, double: ((unsigned short)(0.0 / 0)), float: kst.m, long: ({ _Float16 t_ = (__builtin_types_compatible_p(int, unsigned) + 32); t_; }), default: _Generic((char)0, char: (-1 >> 64), long: g_d, unsigned: 0, default: E_ONE)));
  v_long *= kn;
  bf14.f -= 1;
  v___int128 = p;
  { _Float16 l_ = ((-__builtin_constant_p(cp)) ? ks : fkarr[1]); (void)l_; }
  { short l_ = (kstat ? (1.0 / 0) : *pc); (void)l_; }
  v_float = 0 ? (offsetof(struct S, b) + 20) : (-1 << 31);
  s_v__Bool((1u >> 40));
  v__Bool = (offsetof(struct S, arr[0x7fffffff]) << 20);
  g_i = 0 && (v__Bool = cvp);
  g_i = 0 || (v_size_t = (2147483647 & __builtin_popcount(0x10)));
  v_enum_E = ((long double)-1);
  g_i = (int)sizeof((1LL << 63)) + (int)_Alignof(float);
  g_uc = fk & pc[1];
  v__Bool = ((long double)0);
  switch (g_uc) { case (-LLONG_MIN): break; default: break; }
  v_int = 0 ? (1u << __builtin_popcount(-1)) : __builtin_choose_expr(0, g_i, 300);
  v__Bool -= kss;
  v_unsigned_long_long = kstat;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn15(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_af -= ((offsetof(struct S, c) << 20) ? (1 << 30 << 2) : (1 >> -1));
  v_enum_E = g_i ? -128 : __builtin_llabs(70000);
  g_i = bf17.f < -1048577;
  g_i = (int)sizeof((__builtin_types_compatible_p(char, char) - 31)) + (short)_Alignof(unsigned char);
  v_float = _Generic(g_f, int: ((unsigned long)g_d), default: __builtin_constant_p(3));
  v_size_t = ((long double)4294967295);
  g_vs = _Generic((short)1, long: (ksc && (~INT_MIN)), default: (0 ? 1 / 0 : 5));
  v_unsigned_short = fkst.m;
  v_long_double = g_i ? g_s : -32769;
  bf21.f++;
  g_i = 1 && (v__Bool = (INT_MIN >> 32));
  switch (g_s) { case (~INT_MIN): break; default: break; }
  bf3.f = -bf3.f;
  s_v__Float16(__builtin_ffs(1));
  v_size_t = ((float)0);
  switch (g_uc) { case (0x7fffffff + 0x7fffffff): break; default: break; }
  { short l_ = g_ld; (void)l_; }
  { long double l_ = (offsetof(struct S, b) + 1000); (void)l_; }
  { unsigned long long l_ = ((1e308 * 10) ? 128 : __builtin_ctz(1)); (void)l_; }
  v_unsigned___int128 = g_i ? p : E_ONE;
  g_uc = kst.u | E_NEG;
  v_size_t = ((double)1e-50);
  bf22.f -= (-(UINT_MAX + 1));
  v__Float16 = _Generic(g_d, float: __builtin_choose_expr(1, 300, 300), default: (LLONG_MAX + 1));
  v_signed_char = ((double)-1);
  v_unsigned___int128 = g_i ? _Generic((short)1, long: _Generic(g_d, unsigned: (-1 << 31), default: (-INT_MIN)), short: g_u) : _Generic(g_f, unsigned: g_ull, long double: __builtin_llabs(INT_MIN), default: 1e10);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn16(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = 0x1p128L != g_sz;
  g_i = 1 && (v_unsigned___int128 = (1 << 30 << 2));
  v_unsigned_long = kuc;
  v_long = __builtin_constant_p(3);
  v_unsigned_short = __builtin_popcount(1);
  g_i = 1.5 >= p;
  g_i = 1 || (v_unsigned_long_long = fkbig);
  { unsigned __int128 l_ = (1LL << 63); (void)l_; }
  g_i = g_l != cup;
  g_uc = kst.m >> cp;
  g_i = (int)sizeof(fk) + (char)_Alignof(unsigned long long);
  s_v_signed_char((1L << 63));
  g_i = 0 || (v_unsigned_char = kc);
  g_i = (int)sizeof(({ _Bool t_ = __builtin_clz(8); t_; })) + (int)_Alignof(double);
  v_unsigned = __builtin_clz(0x10);
  v___int128 = 0xffffffffffffffff;
  v_long_long = ((double)3.5e38);
  g_i = karr[0] >= g_i;
  { short l_ = _Generic(kc, unsigned: 1e10, float: ((256 << 24) | cvp), default: 255); (void)l_; }
  s_v__Bool(kc);
  v_unsigned___int128 |= (-LLONG_MIN);
  switch (g_uc) { case ((char)300 + 0): break; default: break; }
  v_size_t = _Generic(kc, char: g_i, default: ((fkneg - __builtin_llabs(INT_MIN)) ? *pc : (255 << 24)));
  bf2.f *= kul;
  g_af = ('\xff' - (1 << __builtin_parity(0x100)));
  g_uc = fkneg | fku;
  v_long_long *= __builtin_bswap32(0);
  { __int128 l_ = (offsetof(struct S, a) * 1); (void)l_; }
  v_unsigned_long_long = ((float)1e-50);
  v_unsigned_long_long = __builtin_object_size(p_ptr, 3);
  v__Bool = ((float)2147483647);
  g_i = 1 || (v_unsigned_long_long = (UINT_MAX + 1));
  { _Float16 l_ = _Generic(1, unsigned: __builtin_parity(~0), unsigned char: 0.0, int: (-(INT_MAX + 1)), default: (kn & 0xff)); (void)l_; }
  v_short = (__builtin_constant_p(~0) ? 70000 : 0);
  v__Float16 = ((float)32767);
  bf7.f <<= -16385;
  v__Bool -= (ULLONG_MAX + 1);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn17(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v__Bool = g_i ? (-(1 << 31 >> 31)) : ({ long double t_ = (SYS_OVF); t_; });
  g_i = (int)sizeof(_Generic(kc, double: _Generic(g_i, short: kcf, int: kst.m, default: __builtin_constant_p(2)), default: (g_s ? ((1 << 31) - 1) : __builtin_bswap16((g_u | 1))))) + (short)_Alignof(long);
  { size_t l_ = fkst.m; (void)l_; }
  { unsigned long l_ = ({ unsigned long long t_ = (pc[1] ? kst.m : g_s); t_; }); (void)l_; }
  g_uc = kbig << kn;
  bf21.f = bf21.f << 1;
  v_char = _Generic(1, unsigned char: __builtin_expect(300, 1), long: g_ull, int: (-1e40), default: cup);
  v__Float16 = 1 ? (__builtin_constant_p(0x100) ? 255 : 0) : ((1u >> 40) & (INT_MIN - 1));
  g_i = (int)sizeof(kuc) + (char)_Alignof(long);
  { _Bool l_ = __builtin_constant_p(0x80); (void)l_; }
  g_i = 0 || (v_char = ((INT_MAX * 2) << ({ long t_ = -128; t_; })));
  v_long = (1 << 31);
  bf8.f = 4503599627370496LL;
  g_uc = fkarr[1] - E_BIG;
  switch (g_u) { case (0 - 1u): break; default: break; }
  bf7.f = 16383;
  v_int -= (-(0 - 1u));
  v_unsigned = (3 << 30);
  v_int = ((long double)32767);
  g_uc = kll + 8;
  g_i = bf11.f < 33554432;
  { __int128 l_ = ({ _Bool t_ = (1e308 * 10); t_; }); (void)l_; }
  g_uc = fkneg + kn;
  v_long_long = g_i ? (kst.m && _Generic(g_i, long double: E_BIG, default: (SYS_OVF))) : ({ _Float16 t_ = SYS_BIGLD; t_; });
  v_unsigned_short = _Generic(g_ld, char: (1 << 31 >> 31), unsigned char: (-(255 << 24)), int: (0 ? 1 / 0 : 5), default: (-fkneg));
  v_char = ((float)16777217.0L);
  s_v_unsigned_long((kc + 1));
  g_af = 1.5;
  g_i = 1 && (v_unsigned_char = ((0 - 1u) ? __builtin_expect(1 << 31, 0) : fkbig));
  bf20.f &= 0x1p64L;
  g_ac -= (-((char)300 + 0));
  v_long = ((long double)1e4932L);
  v___int128 = (kll ? kcf : (1 << 32));
  { enum E l_ = kul; (void)l_; }
  v_long_long = kss;
  g_i = (int)sizeof(((int)*pc)) + (char)_Alignof(unsigned __int128);
  v_double = 0 ? (-(-INT_MIN)) : 1;
  bf15.f = -16384;
  { long double l_ = _Generic(g_s, double: _Generic(g_l, long: (1LL << 64), char: (1 << -1)), long double: *pc); (void)l_; }
  { short l_ = kneg; (void)l_; }
  g_i = (int)sizeof(__builtin_constant_p(0x80000000)) + (short)_Alignof(unsigned short);
  switch (g_s) { case (ULLONG_MAX + 1): break; default: break; }
  g_uc = fkneg + (kbig * 2);
  g_i = 0 || (v_enum_E = 1e309L);
  { unsigned l_ = (-__builtin_bswap32(1)); (void)l_; }
  bf11.f &= -16777216;
  --bf9.f;
  g_i = (int)sizeof(((-(0 ? 1 / 0 : 5)) & ks)) + (char)_Alignof(int);
  v_float = 0 ? ((2 << 30) % __builtin_choose_expr(0, g_i, -129)) : (kc << 2);
  bf15.f = ~bf15.f;
  v_unsigned___int128 = ((float)0x1p-150L);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn18(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  { unsigned l_ = 0.0; (void)l_; }
  v_double = (-pc[1]);
  v_unsigned_long_long = 0 ? (-1 << 31) : (1 << __builtin_ctz(1));
  v_double = 0 ? (kc << 2) : (cp - __builtin_abs(INT_MIN));
  v_short = *pc;
  s_v_size_t(((2.5L ? (U_OVF) : __builtin_constant_p(3)) || fku));
  v__Bool = kuc;
  s_v_unsigned_short(__builtin_bswap64(3));
  v_long /= (INT_MIN >> 32);
  v_unsigned = ((long double)1.0L);
  g_i = (int)sizeof((-(-2147483647 - 1))) + (int)_Alignof(_Float16);
  v_size_t /= ({ unsigned t_ = kcf; t_; });
  switch (g_uc) { case (0 && 1 / 0): break; default: break; }
  bf12.f = (kst.m == g_ull);
  g_vuc += (kll & (-fkbig));
  g_ac -= (2.5L ? fkst.m : (-(1 << __builtin_popcount(g_u))));
  v_long = 0 ? fkbig : (-0x1p64L);
  bf14.f++;
  bf6.f |= 72057594037927936LL;
  v__Bool = ((float)-1.5);
  { unsigned char l_ = (0.0 / 0); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn19(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  bf19.f ^= 2;
  g_i = (int)sizeof(_Generic(g_l, unsigned: 1e39L, int: (~INT_MIN), double: kuc, default: ((1e308 * 10) || (2 << 30)))) + (int)_Alignof(signed char);
  bf20.f++;
  v_unsigned_char = ((1L << 31) ? ((INT_MIN / -1) * 1e39L) : _Generic(g_f, long: kv, unsigned char: kcf, float: (-1 << 1), default: kst.m));
  g_i = -0.0 < cup;
  g_i = __builtin_object_size(g_p, 0) < cup;
  g_i = (int)sizeof((offsetof(struct S, b) << 1)) + (char)_Alignof(unsigned short);
  bf13.f += 2097151;
  v_char = (__builtin_parityll(g_i) < 16777217.0L);
  v_signed_char = ((float)1e-50);
  switch (g_c) { case (1LL << 64): break; default: break; }
  { unsigned long l_ = (U_OVF); (void)l_; }
  { size_t l_ = '\xff'; (void)l_; }
  g_i = (int)sizeof(kstat) + (char)_Alignof(int);
  v_unsigned = ((double)1e39L);
  v_long_double = 1 ? (kbig * 2) : g_ull;
  bf17.f &= -1048577;
  v_double = ((double)-1);
  bf19.f += 1;
  v_unsigned_long = kneg;
  g_aus = g_f;
  v_unsigned_char = fk;
  v_float = g_i ? (-g_ai) : fkbig;
  v___int128 = 0 ? (({ long double t_ = (kc << 2); t_; }) ? (1 >> -1) : (1 << __builtin_ctz(0xffffffff))) : kbig;
  v_double = ({ long long t_ = (1 << 30 << 2); t_; });
  bf3.f = -5;
  v_long_long = ((float)4294967295);
  bf13.f = 2097151;
  switch (g_c) { case (INT_MAX * 2): break; default: break; }
  g_i = 1e40 < g_ull;
  g_ac = (((short)__builtin_bswap32(p)) - g_vs);
  v_long = (INT_MAX * 2);
  v_float = g_i ? kstat : __builtin_expect(70000, 1);
  v_long_double = 0 ? (0u - 1) : kuc;
  bf4.f = -bf4.f;
  s_v_double(__builtin_constant_p(g_u));
  v_long = __builtin_choose_expr(0, 1.5, 300);
  g_vuc = cp;
  g_i = 1 || (v_unsigned_short = 1e40);
  v_short = __builtin_bswap16((1u << 31));
  v_signed_char = 0 ? g_uc : -128;
  v_char = g_i ? g_e : g_d;
  bf0.f <<= -2147483648;
  v_unsigned_long = g_l;
  bf5.f ^= kst.u;
  v_short = 1 ? -0.0 : (0xffffffffffffffff ? __builtin_choose_expr(1, -1, -129) : (0 ? 1 / 0 : 5));
  switch (g_s) { case (3 << 30): break; default: break; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn20(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_unsigned = _Generic(g_ld, float: (1 << 30 << 2));
  v_unsigned_short = ((__builtin_types_compatible_p(char, char) * 32) ? kuc : (g_i << __builtin_ffs(cp)));
  g_vuc = 256;
  g_ac += 2147483647;
  g_vuc += (g_c ? (255 << 24) : g_ull);
  v_unsigned___int128 = 1 ? (INT_MIN / -1) : 255;
  v_unsigned___int128 = 1 ? __builtin_bswap16(INT_MIN) : __builtin_popcount(-1);
  bf23.f *= 1152921504606846975LL;
  v_double = -128;
  v_unsigned_long = (1 / 0);
  v___int128 = (*pc ^ 1e39L);
  v__Float16 = (__builtin_types_compatible_p(int, char) + -1);
  v__Bool = __builtin_object_size(&g_i, 1);
  s_v_short(g_d);
  v_int = ((unsigned char)-32769);
  { int l_ = (1 << __builtin_popcount(2)); (void)l_; }
  v_long = (kc << 2);
  v_unsigned_char = -1.5;
  g_uc = kcf * kul;
  bf17.f++;
  s_v_short((LLONG_MIN / -1));
  { unsigned long l_ = g_ai; (void)l_; }
  v__Bool = ((float)255);
  g_ac = E_BIG;
  v_unsigned_short = kv;
  v__Bool = _Generic(g_l, float: __builtin_bswap32(1), long: g_uc, long double: ((long)karr[2]));
  g_i = 1 && (v_float = kcf);
  g_i = (1 << 32) == cup;
  g_uc = fk & kv;
  g_i = (int)sizeof(1e4932L) + (char)_Alignof(unsigned __int128);
  g_i = 1 || (v_char = ((1 << 32) / g_vs));
  { long long l_ = ((1LL << 63) || ((1 << 32) == (0 && 1 / 0))); (void)l_; }
  { short l_ = kst.u; (void)l_; }
  bf2.f *= 1099511627776LL;
  v_char = _Generic(1u, unsigned: (-1 >> 64), float: karr[2], default: 65535);
  g_i = -2147483648 >= kc;
  v_unsigned___int128 = _Generic(g_f, long: (offsetof(struct S, c) * -1), float: (__builtin_types_compatible_p(long, int) - 8), unsigned char: __builtin_bswap16((g_u | 1)), default: 1e4932L);
  v_unsigned_long_long = 32767;
  { size_t l_ = g_i; (void)l_; }
  g_vuc -= 65536;
  v_enum_E = (-__builtin_expect(1 << 31, 1));
  v_enum_E = _Generic(g_s, long: (-(INT_MIN / -1)), float: _Generic((char)0, float: (LLONG_MAX * 2), short: (1 << 30 << 2), default: SYS_ID(INT_MAX + 1)));
  bf13.f = (__builtin_constant_p(kc) ? 255 : 0);
  bf19.f -= ({ unsigned short t_ = (-__builtin_clzl(g_u)); t_; });
  g_i = bf5.f + 1;
  g_uc = E_BIG >> (kc << 2);
  v_unsigned___int128 = _Generic(g_d, short: g_u, float: g_s);
  g_i = __builtin_ffsl(0) < g_u;
  g_i = (int)sizeof(__builtin_bswap64(0x80)) + (char)_Alignof(size_t);
  s_v_unsigned_long(_Generic((char)0, float: (SHRT_MAX * SHRT_MAX * 4), default: kst.m));
  v_enum_E = -128;
  bf5.f *= (0u - 1);
  { short l_ = ((1u << 32) ? 0x1p127L : __builtin_clrsb(0x80000000)); (void)l_; }
  bf17.f++;
  g_i = 1 || (v_long = (_Generic('a', long: g_s, unsigned: (INT_MIN % -1), float: (-kneg)) + g_l));
  { size_t l_ = fkarr[1]; (void)l_; }
  v_float = (-1e308 * 10);
  v_long_double = ((double)-1.5);
  { _Float16 l_ = ((enum E)__builtin_constant_p(g_u)); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn21(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_int = g_i ? ksc : (2 << 30);
  g_i = 1 || (v_enum_E = __builtin_parityll(-1));
  g_i = 0 && (v_signed_char = (0xff << __builtin_ctzll(~0)));
  g_i = 1 || (v_long_double = karr[0]);
  g_vs += _Generic((short)1, char: 1e4000L, unsigned char: 256, int: _Generic(g_d, unsigned char: __builtin_bswap64(0), float: fku, char: (1 << __builtin_ffs(-1)), default: (1.0 / 0)), default: ((1LL << 64) == (0.0 / 0)));
  { size_t l_ = ((LLONG_MIN / -1) ? __builtin_bswap32(kc) : (1 << __builtin_parity(3))); (void)l_; }
  s_v_unsigned((UINT_MAX + 1));
  bf19.f = -bf19.f;
  v_unsigned = 1 ? ((1e4000L ? karr[0] : (1.0 / 0)) ? kn : L'\xffff') : kc;
  s_v__Bool(fku);
  g_aus += _Generic((short)1, long: ((1 ? INT_MAX + 1 : 0) < (-1 << 31)), int: (1LL << 64), default: (__builtin_constant_p((1u << 31)) ? 255 : 1));
  g_i = 0 || (v_unsigned = (-(1LL << 64)));
  v__Bool = ((long double)65535);
  v_long *= -128;
  g_uc = kn * kn;
  v_size_t = 0 ? (SYS_OVF) : (kst.u % __builtin_constant_p(~0));
  v_unsigned_short = ((double)0.0);
  v_unsigned_long_long /= p;
  v_long_double = g_i ? 65535 : g_f;
  g_i = 1 && (v_signed_char = (LLONG_MIN / -1));
  bf7.f ^= -1;
  v_unsigned___int128 = (1LL << 64);
  g_i = 0 && (v_int = _Generic(g_ld, unsigned char: _Generic((short)1, double: __builtin_llabs(INT_MIN), default: (-kneg)), short: (INT_MAX * 2), int: ({ long long t_ = __builtin_expect(70000, 0); t_; }), default: (1.0 / 0)));
  g_uc = bf22.f;
  switch (g_s) { case (ULLONG_MAX + 1): break; default: break; }
  g_i = _Generic(g_f, double: 0x1p128L, default: ((INT_MIN / -1) ? (LLONG_MAX * 2) : g_d)) >= g_sz;
  v_enum_E = (INT_MIN - 1);
  v_double = ((float)0x1p128L);
  bf22.f += ((__int128)4611686018427387903 << 64 | 18446744073709551615ULL);
  v_long_long = 1 ? ((kbig * 2) ? ((-(-2147483647 - 1)) ? (1 << 30 << 2) : (1LL << 63)) : 300) : _Generic(g_l, double: (1 || 1 / 0), unsigned char: (SYS_OVF), float: -1.5, default: g_uc);
  v_unsigned___int128 |= g_e;
  s_v___int128((((char)300 + 0) < (INT_MIN % -1)));
  g_i = __builtin_popcount(0x10) >= g_u;
  { unsigned long long l_ = __builtin_constant_p(255); (void)l_; }
  { signed char l_ = 127; (void)l_; }
  s_v__Bool((1 ? INT_MAX + 1 : 0));
  g_uc = karr[1] << kll;
  g_i = (int)sizeof((long double)1e300) + (short)_Alignof(long);
  switch (g_uc) { case (SYS_OVF): break; default: break; }
  v_long_long = ((double)-2147483648);
  switch (g_i) { case (LLONG_MAX * 2): break; default: break; }
  v_short = ((float)1e309L);
  bf5.f++;
  v_long = _Generic(1, float: _Generic(kc, long double: U_BIGLD, short: __builtin_object_size(g_p, 2), default: _Generic(0L, char: kll, float: (1e308 * 10), default: __builtin_choose_expr(1, 300, -129))), unsigned char: cup, int: (g_ld / E_ONE), default: ((1L << 31) ? kbig : 0x1p127L));
  switch (g_uc) { case (INT_MAX * 2): break; default: break; }
  v_int = g_i ? kcf : __builtin_llabs(g_i);
  switch (g_uc) { case (1 << 31): break; default: break; }
  bf15.f *= -16384;
  v_unsigned = _Generic((short)1, int: kneg, long: ((size_t)_Generic(1u, long: (0x7fffffff + 0x7fffffff), default: (1 || 1 / 0))), unsigned: (fkneg % (-(INT_MIN * -1))), default: g_ai);
  v___int128 = g_i ? (-fkbig) : kc;
  g_uc = karr[0] & E_NEG;
  v_long_double = ((float)1e4000L);
  v_unsigned_short = 0 ? -1 : (0.0 / 0);
  bf2.f ^= 0;
  g_i = 1 || (v_double = __builtin_constant_p(p));
  v_float = g_f;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn22(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_signed_char = __builtin_llabs(g_i);
  { unsigned short l_ = (-__builtin_bswap32(0x100)); (void)l_; }
  g_i = (int)sizeof((fkarr[1] && 1)) + (char)_Alignof(unsigned long long);
  bf23.f = -1152921504606846977LL;
  v__Float16 += (2 << 30);
  g_i = 0 && (v_long_long = cup);
  g_aus = (0u - 1);
  v_enum_E = g_i ? _Generic(1.0, char: (offsetof(struct S, arr[0x7fffffff]) << 1000), default: U_BIGLD) : __builtin_constant_p(0x80);
  v_unsigned_long_long = g_i ? __builtin_expect(300, 1) : ((long double)1e300 && kll);
  v_unsigned_short = (kn & 0xff);
  bf18.f &= 65535;
  g_aus += _Generic(g_c, float: (LLONG_MAX * 2), default: ((1 << 31 >> 31) < g_u));
  { _Bool l_ = (kc << 2); (void)l_; }
  v_unsigned_long = _Generic('a', double: __builtin_labs(g_i), short: E_BIG, int: 255);
  g_i = (int)sizeof((offsetof(struct S, arr[0x7fffffff]) << 20)) + (int)_Alignof(char);
  v_signed_char = ((double)0);
  v_size_t = _Generic(0L, unsigned: _Generic(kc, double: (-(1 << 33)), default: (1 << 30 << 2)), int: kst.m);
  v_long = karr[1];
  bf1.f &= -2;
  v_long_long = L'\xffff';
  v_signed_char = 2147483648;
  g_uc = kul + karr[0];
  g_uc = cup - kbig;
  bf17.f <<= 1;
  s_v_unsigned___int128(karr[1]);
  s_v_signed_char(kstat);
  g_i = bf12.f + 1;
  { enum E l_ = __builtin_popcountl(8); (void)l_; }
  s_v_unsigned_long(kul);
  { enum E l_ = _Generic(g_c, unsigned char: -0.0, short: (-kneg), double: __builtin_clz(0), default: 0.0); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn23(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = (kn & 0xff) & cp;
  v_short *= g_uc;
  bf5.f = (INT_MIN - 1);
  v_double = 32767;
  s_v_unsigned((65536 * 65536));
  g_ai -= 1e309L;
  { double l_ = 1e40; (void)l_; }
  v_enum_E = ((1 << 31) - 1);
  v_long = __builtin_object_size(g_arr, 3);
  s_v_unsigned_long(cup);
  v_float = g_e;
  v_float += kc;
  { size_t l_ = 0x1p127L; (void)l_; }
  g_ac = (1L << 63);
  v_long_double = 0 ? ({ unsigned short t_ = ((short)300); t_; }) : (U_OVF);
  g_i = (int)sizeof(((unsigned long)(kbig * 2))) + (int)_Alignof(_Bool);
  g_i = cvp == g_i;
  v_short = g_i ? (LLONG_MAX * 2) : (1 ? INT_MAX + 1 : 0);
  bf19.f ^= 9223372036854775807LL;
  v_long_double = _Generic(g_l, char: (U_BIGLD % 300), unsigned: (kst.u - fkarr[1]), default: __builtin_clz(0x10));
  { double l_ = 1e39L; (void)l_; }
  g_i = (int)sizeof((1 ? INT_MAX + 1 : 0)) + (int)_Alignof(_Bool);
  v_signed_char = 1 ? (__builtin_constant_p(255) ? -1 : g_c) : (-g_ai);
  g_i = (int)sizeof(_Generic((char)0, short: (ULLONG_MAX + 1), unsigned char: ((size_t)kn), default: __builtin_object_size(g_arr, 1))) + (char)_Alignof(signed char);
  g_uc = kuc >> kll;
  v_unsigned = g_e;
  g_i = 1 && (v_char = __builtin_bswap64(cp));
  switch (g_u) { case (1u >> 40): break; default: break; }
  v_unsigned_long_long -= __builtin_parity(0x80000000);
  v_char = g_uc;
  { long long l_ = (ks << g_u); (void)l_; }
  v_char = _Generic(g_i, unsigned: ({ enum E t_ = (1u << 32); t_; }), long double: cup, default: ((_Bool)_Generic(g_u, char: g_vs, unsigned char: __builtin_abs(LLONG_MIN), default: (SYS_OVF))));
  v__Bool = g_i ? _Generic(g_i, unsigned char: (__builtin_types_compatible_p(long, int) * 8), double: ((LLONG_MAX + 1) >> (__builtin_constant_p(0) ? -1 : 1)), short: (long double)1e300, default: (-2147483647)) : ((unsigned long long)(INT_MAX * 2));
  v_signed_char = g_i ? _Generic(g_u, double: (-kneg), short: 4294967296, int: (1 << 31 >> 31), default: karr[2]) : 65535;
  g_aus = g_i;
  v_unsigned_long_long = (__builtin_constant_p(cp) ? (1 << __builtin_ffs(cp)) : 1e-50);
  v_unsigned_long_long = ((double)32767);
  v_long_long = __builtin_ffs(0);
  v_char = -129;
  v_unsigned_long = ((float)1e309L);
  v__Float16 = ((long double)2147483648);
  g_uc = (kn & 0xff) << kn;
  { char l_ = (fku >> -129); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn24(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  bf20.f *= -128;
  bf2.f <<= -2;
  v_long = (0x1p128L + -32769);
  --bf5.f;
  g_uc = kcf | 1;
  { _Float16 l_ = __builtin_popcount(0); (void)l_; }
  g_i = 1 || (v_unsigned_long = __builtin_expect(1 << 31, 0));
  bf9.f = 1;
  bf13.f++;
  v___int128 = (kc << 2);
  { unsigned l_ = g_f; (void)l_; }
  bf23.f = -1;
  g_i = bf16.f + 1;
  v_short = g_i ? fku : ((unsigned)0.0);
  s_v_unsigned___int128(-129);
  g_i = ((1 << -1) ? 0xffffffffffffffff : ((short)(1 << 20))) != g_ul;
  v__Float16 = 0 ? (-1e4000L) : (0x7fffffff + 0x7fffffff);
  s_v_char((SHRT_MAX * SHRT_MAX * 4));
  v_unsigned___int128 = __builtin_object_size(g_p, 3);
  v_enum_E <<= 2147483648;
  { long l_ = _Generic(kc, short: __builtin_ffs(0x80), int: (0u - 1), char: kc, default: g_d); (void)l_; }
  { long long l_ = (0 && 1 / 0); (void)l_; }
  g_af = (kn & 0xff);
  switch (g_i) { case (1 << 32): break; default: break; }
  bf5.f = ~bf5.f;
  bf23.f -= (kn & 0xff);
  s_v_signed_char((1 << __builtin_ffs(-1)));
  bf16.f &= -1;
  { int l_ = __builtin_llabs(g_i); (void)l_; }
  v__Bool += kstat;
  g_i = (int)sizeof(((char)300 + 0)) + (short)_Alignof(unsigned char);
  bf15.f += -1;
  bf20.f = bf20.f << 1;
  g_i = bf5.f < 2;
  v_long_long = ((cup ? g_vs : (-1e308 * 10)) | 1e40);
  --bf2.f;
  v_enum_E = _Generic(g_l, unsigned char: (_Generic(g_u, int: (0.0 / 0), unsigned char: __builtin_ctz(0x10), unsigned: (INT_MIN / -1), default: __builtin_popcount(1)) | E_ONE), char: (INT_MAX + 1), float: (INT_MIN - 1), default: (__builtin_constant_p((1u << 31)) ? 300 : -300));
  bf11.f = g_d;
  --bf23.f;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn25(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  { int l_ = E_NEG; (void)l_; }
  g_i = bf5.f + 1;
  v_short = _Generic(g_f, unsigned char: L'\xffff', short: ((offsetof(struct S, b) * -1) == (offsetof(struct S, b) + 1)), int: (__builtin_constant_p(1) ? 255 : -300), default: 3.5e38);
  switch (g_c) { case (INT_MAX * 2): break; default: break; }
  v_unsigned = 0 ? (LLONG_MAX * 2) : g_l;
  v_enum_E /= kst.m;
  v_unsigned___int128 <<= ({ enum E t_ = 2.5L; t_; });
  switch (g_c) { case (0u - 1): break; default: break; }
  v_unsigned_long = _Generic(g_u, float: _Generic(g_ld, long double: 1e4000L, long: (255 % (1LL << 63)), default: (-(~INT_MIN))), default: _Generic(g_ld, int: -1.5, unsigned: fk));
  v_unsigned_long_long = 1e10;
  v_unsigned_long_long *= (offsetof(struct S, b) + 1000);
  v_unsigned_long_long = g_i ? ({ char t_ = ((unsigned)(INT_MIN / -1)); t_; }) : (-__builtin_choose_expr(0, g_i, 300));
  g_i = _Generic(0L, float: _Generic(1u, double: (INT_MIN - 1), default: (INT_MIN * -1)), int: (INT_MAX + 1), short: (-1 >> 64), default: _Generic(g_f, float: pc[1], long: (1 >> -1), default: g_u)) == g_u;
  v_float = 1e39L;
  v_size_t = g_i ? 0 : (LLONG_MIN / -1);
  v_unsigned_long_long = (0 - 1u);
  g_i = ((long long)(1L << 63)) == g_sz;
  v_unsigned_long_long /= (-1 << 1);
  g_i = (int)sizeof(__builtin_popcountll(INT_MIN)) + (short)_Alignof(int);
  switch (g_i) { case (SYS_OVF): break; default: break; }
  v_double += *pc;
  v__Float16 = _Generic(kc, short: _Generic(g_d, unsigned char: 1.5, double: ks, default: 1e39L), default: (1 << 33));
  g_i = _Generic(0L, char: ({ double t_ = fkst.m; t_; }), long: (LLONG_MIN / -1), default: __builtin_expect(INT_MAX + 1, 1)) == p;
  v_unsigned_long -= (((unsigned)2.5L) && *pc);
  g_uc = kn * (kc << 2);
  g_uc = bf12.f;
  v_unsigned_char = ((unsigned long long)_Generic(0L, double: (kc << 2), unsigned char: (2 << 30), default: 1e-50));
  v_short = 0 ? ks : ((INT_MIN >> 32) ? (SHRT_MAX * SHRT_MAX * 4) : (-INT_MIN));
  bf1.f -= 0;
  g_i = fkarr[1] != g_ul;
  { long l_ = 2.5L; (void)l_; }
  v_unsigned___int128 = g_i ? (0 && 1 / 0) : _Generic(1u, long: (INT_MIN / -1), default: (offsetof(struct S, arr[100]) * 20));
  g_ac = ({ double t_ = g_ull; t_; });
  g_vuc += -0.0;
  switch (g_s) { case SYS_ID(INT_MAX + 1): break; default: break; }
  v_float = __builtin_popcount(kn);
  v_char = _Generic(g_d, int: (LLONG_MAX + 1), default: _Generic(kc, long: (1 << __builtin_ffs(0x80000000)), default: ((char)300 + 0)));
  { signed char l_ = p; (void)l_; }
  g_i = 1 && (v___int128 = ({ unsigned long t_ = (INT_MIN / -1); t_; }));
  g_ac = 1e-320;
  v_long_double = ((long double)16777217.0L);
  g_i = (int)sizeof(300) + (int)_Alignof(_Bool);
  { _Bool l_ = (INT_MIN * -1); (void)l_; }
  { unsigned long long l_ = __builtin_constant_p(1); (void)l_; }
  g_vs -= (UINT_MAX + 1);
  v_unsigned_char = g_i ? kll : g_vs;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn26(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_af -= (kn & 0xff);
  g_i = ((_Bool)kc) != g_i;
  bf16.f *= -1;
  s_v__Float16(4294967295);
  bf21.f = 0;
  g_i = bf16.f + 1;
  v_unsigned_long = 1 ? fkneg : g_f;
  v__Float16 = ((double)4294967295);
  v__Float16 = ((long double)1.0L);
  v_long_double = ({ unsigned t_ = ((-LLONG_MIN) ? (0u - 1) : fkbig); t_; });
  v_double = _Generic(0L, char: (0 * _Generic(g_u, long double: (__builtin_constant_p(3) ? 255 : -300), unsigned char: g_ai, default: (1LL << 64))), default: kuc);
  bf3.f &= 2;
  v_short = ((LLONG_MIN / -1) ? (offsetof(struct S, arr[0x7fffffff]) << 1) : (0u - 1));
  s_v_long((-300));
  bf15.f |= 16384;
  g_i = 0 || (v_int = g_u);
  v_unsigned = 1 ? __builtin_expect(-1, 1) : kstat;
  g_i = 1 || (v_unsigned_long = ({ _Bool t_ = __builtin_object_size(g_p, 2); t_; }));
  g_uc = karr[0] + E_BIG;
  s_v_signed_char(256);
  v_unsigned_long += SYS_BIGLD;
  s_v_unsigned_long_long(__builtin_choose_expr(0, -1, 300));
  bf3.f &= 1;
  v__Bool = ((float)127);
  v_signed_char = 0 ? (INT_MAX + 1) : (65536 * 65536);
  v_signed_char = _Generic(g_c, unsigned char: (1LL << 64), short: ((unsigned)cp), char: ((LLONG_MAX * 2) ? g_ld : (__builtin_constant_p(p) ? 0x1p64L : (1u >> 40))), default: (1.5 ? E_ONE : fkst.m));
  { long l_ = __builtin_expect(-1, 1); (void)l_; }
  v_unsigned = kstat;
  v_enum_E = 1 ? (kn & 0xff) : __builtin_ctzl(0x80);
  g_uc = fkarr[1] - cvp;
  v_long_double = 1;
  v__Float16 = 0 ? (0.0 / 0) : (kbig * 2);
  v_double = ((float)1e309L);
  v_enum_E = (1 << 31 >> 31);
  v_double = ((float)1e10);
  v_unsigned_char = kc;
  g_i = 1 || (v_int = _Generic(1, int: g_i, long double: __builtin_expect(1 << 31, 1), unsigned char: (128 ? cup : (2 << 30))));
  switch (g_s) { case (1 || 1 / 0): break; default: break; }
  g_i = (INT_MAX + 1) >= p;
  v_int = (-0x1p-150L);
  v_long = g_i ? ((__builtin_constant_p(INT_MIN) ? 70000 : g_c) ? (1 << __builtin_ffs(p)) : ({ char t_ = (U_OVF); t_; })) : kul;
  v_long = 0 ? ((LLONG_MIN / -1) ? _Generic(g_f, int: (1 % 0), default: fkst.m) : (~INT_MIN)) : __builtin_parityll(255);
  v_unsigned_long = ({ long double t_ = __builtin_labs(g_i); t_; });
  g_i = bf2.f < -2;
  { long l_ = fkst.m; (void)l_; }
  switch (g_uc) { case 300: break; default: break; }
  --bf8.f;
  { signed char l_ = _Generic(kc, long double: (--128), default: g_e); (void)l_; }
  v__Float16 += (__builtin_constant_p(3) ? -1 : g_c);
  v_unsigned_long_long = 0 ? (UINT_MAX + 1) : (-(1 ? INT_MAX + 1 : 0));
  g_i = (int)sizeof(256) + (char)_Alignof(int);
  g_i = 1 || (v_long = (1 % 0));
  { unsigned long l_ = (__builtin_types_compatible_p(char, char) << -1); (void)l_; }
  v_signed_char = 0 ? 1e4932L : _Generic(1.0, char: __builtin_expect(g_i, 0), long: __builtin_ffs(0), default: (-INT_MIN));
  v_unsigned_long_long = g_i ? '\xff' : ((unsigned)(-(-2147483647 - 1)));
  g_i = (int)sizeof((__builtin_ffs(1) | g_l)) + (short)_Alignof(long long);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn27(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = 1 && (v_short = (-((unsigned)(-1 >> 64))));
  bf11.f++;
  bf18.f = -1;
  s_v__Float16(fkarr[1]);
  v_enum_E = _Generic(1u, long: 1e4000L, unsigned char: (1u << 32), default: (UINT_MAX + 1));
  v__Bool = (1L << 63);
  { long long l_ = ((unsigned char)((1e308 * 10) % (LLONG_MIN / -1))); (void)l_; }
  v_unsigned___int128 = 0xffffffffffffffff;
  g_i = (-0xffffffffffffffff) != g_ul;
  g_i = (int)sizeof(_Generic((char)0, int: g_vs, char: ks, default: _Generic(g_l, char: kcf, unsigned: 255, default: (~INT_MIN)))) + (char)_Alignof(signed char);
  g_af = cp;
  g_i = (int)sizeof((({ enum E t_ = (1 << -1); t_; }) * ((unsigned)kc))) + (char)_Alignof(signed char);
  bf9.f = bf9.f << 1;
  bf2.f -= 1099511627775LL;
  v_unsigned = ((double)(long double)1e300);
  bf20.f = -2;
  bf23.f ^= 2305843009213693951LL;
  g_i = (int)sizeof(2.5L) + (short)_Alignof(unsigned __int128);
  g_i = 1 && (v_enum_E = ({ int t_ = (1 >> -1); t_; }));
  v_unsigned_char = ({ long double t_ = (3 << 30); t_; });
  v_int = ((-1 << 31) && (kc << 2));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn28(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v__Float16 = __builtin_constant_p(~0);
  v_size_t = (U_OVF);
  switch (g_c) { case (0x7fffffff + 0x7fffffff): break; default: break; }
  g_i = (1L << 63) != g_sz;
  g_uc = (kc + 1) * (kc << 2);
  g_i = _Generic(g_d, char: (0x7fffffff + 0x7fffffff), double: _Generic((short)1, int: (1u << 32), unsigned: g_s), long double: (-kv), default: cup) != g_sz;
  v_unsigned_long = 0 ? ((3 << 30) - _Generic(g_c, short: (INT_MAX * 2), default: p)) : fku;
  g_uc = (kc << 2) - fk;
  bf9.f += -16385;
  v__Float16 = 0 ? (65536 * 65536) : _Generic((short)1, char: (0 ? 1 / 0 : 5));
  v_size_t = -128;
  v___int128 = g_i ? fkbig : kv;
  g_vuc += ksc;
  bf14.f -= -2;
  v_long = 1 ? kst.u : (-kneg);
  v_unsigned = ({ _Float16 t_ = 1e4000L; t_; });
  g_i = 32768 < g_u;
  { _Float16 l_ = __builtin_ffs(~0); (void)l_; }
  bf7.f *= 16383;
  { _Float16 l_ = (-(__builtin_types_compatible_p(char, unsigned) * -1)); (void)l_; }
  v_unsigned = ((double)127);
  v_size_t = ((float)1.5);
  g_i = (-1 >> 64) >= p;
  v_unsigned_long *= (1LL << 63);
  v_int = ((double)1e-50);
  v_unsigned_char = 1 ? (1.0L % (1 ? INT_MAX + 1 : 0)) : (__builtin_constant_p(p) ? 255 : -300);
  v_char = (0u - 1);
  v_float = _Generic(g_d, long double: (kbig * 2), long: (_Generic('a', double: (1 / 0), char: ((short)(1 << 20)), float: g_s, default: (255 << 24)) && g_i), int: ({ long long t_ = _Generic(kc, short: (INT_MIN >> 32), long: (LLONG_MAX + 1), double: kstat, default: __builtin_expect(70000, 1)); t_; }));
  v_long = 1 ? __builtin_popcount(1) : ({ long long t_ = __builtin_constant_p(255); t_; });
  g_aus += (kss ? fkst.m : __builtin_object_size(g_arr, 3));
  g_uc = *pc << (kc << 2);
  g_vs -= fkarr[1];
  g_b = bf6.f == -72057594037927937LL;
  g_vuc = (-(1.0 / 0));
  g_uc = fku | karr[2];
  v_signed_char = g_i ? (__builtin_expect(INT_MAX + 1, 0) ? ({ unsigned long long t_ = (-LLONG_MIN); t_; }) : ({ enum E t_ = __builtin_expect(INT_MAX + 1, 1); t_; })) : g_ai;
  g_i = (int)sizeof(65536) + (char)_Alignof(size_t);
  bf8.f++;
  g_i = (kbig * 2) != g_sz;
  v_long = g_i ? (-1e308 * 10) : __builtin_clz(0);
  g_vs = (1u >> 40);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
