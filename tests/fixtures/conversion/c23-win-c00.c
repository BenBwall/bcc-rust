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
enum EU : unsigned char { EU_A = 1, EU_B = 200 };
constexpr int fcx = 300; constexpr long long fcxl = 0x100000000LL;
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
void s_v__BitInt7(_BitInt(7)); extern _BitInt(7) v__BitInt7;
void s_v_unsigned__BitInt9(unsigned _BitInt(9)); extern unsigned _BitInt(9) v_unsigned__BitInt9;
void s_v__BitInt65(_BitInt(65)); extern _BitInt(65) v__BitInt65;
void s_v_unsigned__BitInt128(unsigned _BitInt(128)); extern unsigned _BitInt(128) v_unsigned__BitInt128;
void s_v__BitInt200(_BitInt(200)); extern _BitInt(200) v__BitInt200;
void s_v_enum_EU(enum EU); extern enum EU v_enum_EU;
void s_v_float(float); extern float v_float;
void s_v_double(double); extern double v_double;
void s_v_long_double(long double); extern long double v_long_double;
struct BF0 { unsigned _BitInt(128) f : 61; int pad; } bf0;
struct BF1 { signed char f : 3; int pad; } bf1;
struct BF2 { __int128 f : 65; int pad; } bf2;
struct BF3 { unsigned __int128 f : 58; int pad; } bf3;
struct BF4 { _BitInt(129) f : 88; int pad; } bf4;
struct BF5 { unsigned _BitInt(200) f : 1; int pad; } bf5;
struct BF6 { enum EU f : 3; int pad; } bf6;
struct BF7 { _BitInt(100) f : 70; int pad; } bf7;
struct BF8 { unsigned _BitInt(12) f : 1; int pad; } bf8;
struct BF9 { _BitInt(129) f : 79; int pad; } bf9;
struct BF10 { unsigned _BitInt(12) f : 5; int pad; } bf10;
struct BF11 { short f : 2; int pad; } bf11;
struct BF12 { enum EU f : 1; int pad; } bf12;
struct BF13 { short f : 16; int pad; } bf13;
struct BF14 { long long f : 48; int pad; } bf14;
struct BF15 { short f : 4; int pad; } bf15;
struct BF16 { unsigned _BitInt(128) f : 2; int pad; } bf16;
struct BF17 { unsigned _BitInt(12) f : 10; int pad; } bf17;
struct BF18 { unsigned _BitInt(128) f : 60; int pad; } bf18;
struct BF19 { unsigned long long f : 6; int pad; } bf19;
struct BF20 { unsigned __int128 f : 22; int pad; } bf20;
struct BF21 { unsigned __int128 f : 101; int pad; } bf21;
struct BF22 { short f : 12; int pad; } bf22;
struct BF23 { unsigned long long f : 12; int pad; } bf23;
static int fs69 = 0 && (fku);
static char fs70[2] = { 1, (1LL << 63) };
static unsigned fs71 = (INT_MIN * -1);
static unsigned long long fs72 = 0 ? ((unsigned _BitInt(8))255 + 1) : 1;
static enum EU fs73 = (LLONG_MIN / -1);
static int fs74 = 0 && ((-INT_MIN));
static char fs75 = 1 ? 0 : (LLONG_MIN / -1);
static int fs76 = (0 ? 1 / 0 : 5);
static _Bool fs77[2] = { 1, (INT_MIN >> 32) };
static enum E fs78[2] = { 1, (INT_MIN * -1) };
static int fs79 = 0 && (__builtin_abs(-300));
static long double fs80 = 0 ? g_e : 1;
static char fs81 = 1 ? 0 : 1e30L;
static enum EU fs82 = 1 ? 0 : ((_BitInt(8))127 + 1);
static double fs83 = (1 / 0);
static unsigned long fs84 = (INT_MAX * 2);
static int fs85 = 0 && ((-1wb));
static unsigned short fs86 = 1 ? 0 : (SYS_OVF);
static _BitInt(200) fs87 = (-((1L << 31) << (1.0 / 0)));
static enum EU fs88[2] = { 1, (0 && 1 / 0) };
static int fs89 = 1 ? 0 : (1LL << 64);
static int fs90 = 0 && ((-E_NEG));
static unsigned long long fs91 = (offsetof(struct S, arr[100]) * 1000);
static _Bool fs92 = (0 && 1 / 0);
static _BitInt(7) fs93 = (1 << 31 >> 31);
static unsigned char fs94[2] = { 1, (0.0 / 0) };
static float fs95 = 1 ? 0 : ((char)300 + 0);
static _BitInt(65) fs96 = 0 ? (INT_MIN >> 32) : 1;
static unsigned short fs97 = -128;
static unsigned fs98 = 0 ? (0x7fwb + 1) : 1;
static unsigned fs99 = ((short)(1 << 20));
static long fs100 = 1 ? 0 : 1e-320;
static enum E fs101 = 1 ? 0 : (1LL << 63);
static unsigned _BitInt(128) fs102 = 1 ? 0 : (INT_MIN >> 32);
enum { FE103 = (int)32767 };
static unsigned __int128 fs104 = 0 ? '\xff' : 1;
static unsigned __int128 fs105 = 1 ? 0 : E_BIG;
static unsigned fs106 = (LLONG_MIN / -1);
static unsigned _BitInt(9) fs107 = 0 ? -32769 : 1;
static float fs108 = 0 ? (INT_MIN / -1) : 1;
static unsigned _BitInt(128) fs109 = 1 ? 0 : (U_OVF);
static __int128 fs110[2] = { 1, (0 ? 1 / 0 : 5) };
static _Bool fs111 = 1 ? 0 : (--128);
static long long fs112 = 0 ? (65536 * 65536) : 1;
static char fs113 = 0 ? (255 << 24) : 1;
static int fs114 = 0 && (SYS_ID(INT_MAX + 1));
enum { FE115 = (int)((char)300 + 0) };
static _BitInt(200) fs116[2] = { 1, (1.0 / 0) };
static int fs117 = 0 && ((INT_MAX + 1));
static unsigned long long fs118 = 1 ? 0 : 1e39L;
static unsigned _BitInt(9) fs119 = 1 ? 0 : (LLONG_MAX * 2);
static int fs120 = 0 && ((INT_MAX + 1));
enum { FE121 = (int)(65536 * 65536) };
static unsigned long fs122[2] = { 1, (0 && 1 / 0) };
static long double fs123 = 1 ? 0 : (-1 >> 64);
static int fs124 = 0 && ((0x7fwb + 1));
static int fs125 = 0 && ((1wb << 1));
enum { FE126 = (int)(1L << 63) };
enum { FE127 = (int)(SYS_OVF) };
static long fs128 = 0 ? (INT_MIN >> 32) : 1;
static float fs129 = (0x7fwb + 1);
static int fs130 = 0 && (((unsigned long)1e4000L));
static enum EU fs131 = 1 ? 0 : (1LL << 63);
static _BitInt(200) fs132 = 1 ? 0 : 2.5L;
static int fs133 = (1 >> -1);
static int fs134 = 0 && ((LLONG_MAX + 1));
static int fs135 = 0 && (32767);
enum { FE136 = (int)__builtin_clz((1u << 31)) };
static unsigned long fs137 = 256;
static unsigned __int128 fs138 = (1 || 1 / 0);
static unsigned short fs139 = 0 ? (1 << 31 >> 31) : 1;
static long long fs140 = 1e10;
static int fs141 = 0 && ((SHRT_MAX * SHRT_MAX * 4));
static float fs142 = 0 ? ((1 << 31) - 1) : 1;
static _BitInt(200) fs143 = (INT_MIN - 1);
static unsigned short fs144 = (1wb << 1);
static _BitInt(65) fs145 = 0 ? fkst.m : 1;
static float fs146[2] = { 1, (1.0 / 0) };
static int fs147 = 0 && (g_e);
static long long fs148 = 0 ? (1u >> __builtin_ctzll(0x80)) : 1;
static long long fs149 = 1 ? 0 : ((char)300 + 0);
static _BitInt(200) fs150 = 1 ? 0 : __builtin_ffs(0);
static short fs151 = 0 ? ((unsigned short)1e-320) : 1;
void fn1(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { _BitInt(65) l_ = (1 % 0); (void)l_; }
  v_enum_E = ((double)2.5L);
  g_ac = g_ld;
  v__Bool = (((__builtin_types_compatible_p(char, unsigned) + 32) ? __builtin_object_size(g_p, 1) : 1e309L) ? 127 : (0 - 1u));
  g_i = 1e4932L >= g_sz;
  bf11.f *= -2;
  v_char = ((long double)2147483647);
  v_unsigned_short = 0 ? (kn & 0xff) : __builtin_constant_p(2);
  v_unsigned_long = kn;
  v__BitInt65 = 1 ? (-1 << 1) : 255;
  { double l_ = (((1 ? INT_MAX + 1 : 0) + (1 << 32)) ^ __builtin_expect(300, 1)); (void)l_; }
  g_uc = bf12.f;
  g_i = kul != cup;
  bf14.f = bf14.f << 1;
  bf17.f |= -513;
  v_unsigned_char = g_i ? g_vs : L'\xffff';
  g_i = 1 && (v_enum_EU = (1 << __builtin_ffs(0x80)));
  v_unsigned__BitInt128 /= p;
  { signed char l_ = (0x7fffffff + 0x7fffffff); (void)l_; }
  v_unsigned__BitInt9 = 0xffffffffffffffff;
  g_i = 1 || (v_char = (cxf ? _Generic(1.0, long double: ((short)(1 << 20)), double: (1 >> -1), default: (0x7fffffff + 0x7fffffff)) : __builtin_choose_expr(0, 1.5, 300)));
  g_i = 0 || (v_unsigned_short = __builtin_bswap16(0x100));
  g_vuc -= _Generic(g_s, long double: (offsetof(struct S, a) + 1), float: (1u << 32), unsigned char: __builtin_abs(g_i), default: 1e39L);
  v_enum_EU = (karr[1] ? ((INT_MIN * -1) % (0x7fffffff + 0x7fffffff)) : kuc);
  bf0.f -= 1152921504606846976LL;
  bf16.f = 4;
  switch (g_s) { case (1 || 1 / 0): break; default: break; }
  v_unsigned_short = g_i ? (g_ai >> ((1 << 30 << 2) == g_d)) : ((1 || 1 / 0) < (-LLONG_MIN));
  v_long_long = ((float)1e40);
  { long double l_ = kn; (void)l_; }
  g_i = (int)sizeof(kc) + (int)_Alignof(size_t);
  g_ac = (ks == _Generic(1, long: E_NEG, default: (1 << 33)));
  switch (g_i) { case (-(-2147483647 - 1)): break; default: break; }
  g_i = (int)sizeof((_Generic(1, int: -2147483648, default: (65536 * 65536)) ? (-(1 << 31)) : (256 << 24))) + (char)_Alignof(_BitInt(200));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn2(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v__BitInt65 = g_i;
  v_unsigned__BitInt128 *= g_u;
  v_unsigned_long = ((long double)'\xff');
  v_signed_char = _Generic(g_l, float: (-LLONG_MIN), unsigned: (1 << __builtin_popcount(0xffffffff)), int: __builtin_popcount(0), default: 0xffffffffffffffff);
  g_vuc -= ((-0.0 & (0 - 1u)) ? (LLONG_MIN / -1) : karr[0]);
  switch (g_c) { case (1L << 63): break; default: break; }
  v__BitInt7 = 1 ? (-kneg) : __builtin_constant_p((1u << 31));
  v__Bool *= g_ull;
  g_i = 0 || (v_short = (g_ull << __builtin_ctzll(cp)));
  g_ac -= ((1e40 ^ (-INT_MIN)) | _Generic((char)0, long double: (U_OVF), double: cxu, default: (__builtin_types_compatible_p(int, char) << 32)));
  v_int = (offsetof(struct S, arr[100]) * 1);
  g_i = (int)sizeof(-1) + (short)_Alignof(_BitInt(65));
  g_i = 0 || (v___int128 = ((1 << 31) - 1));
  g_i = (kbig * 2) != cup;
  v_unsigned_short = g_i ? (__builtin_clrsb(cp) ? (-ksc) : 1e4932L) : (0 ? 1 / 0 : 5);
  { signed char l_ = g_ai; (void)l_; }
  v__BitInt7 = (0 | kc);
  g_i = (INT_MIN / -1) == cup;
  v__Bool *= (__builtin_constant_p(cp) ? 300 : -300);
  v_long = (INT_MIN >> 32);
  v_long_long /= (0u - 1);
  { unsigned __int128 l_ = ((int)((3 << 30) ? (65536 * 65536) : g_d)); (void)l_; }
  v_unsigned___int128 = (1.0 / 0);
  g_i = g_ld == kc;
  s_v_short(__builtin_parity(kn));
  v___int128 = 1 ? __builtin_popcountl(0x80000000) : ((unsigned char)((_BitInt(8))127 + 1));
  bf15.f -= g_vs;
  bf22.f = ~bf22.f;
  g_i = (int)sizeof((2 << 30)) + (short)_Alignof(_BitInt(65));
  bf6.f++;
  g_uc = fkbig & kbig;
  bf13.f = 1;
  v_long <<= (g_ull >> __builtin_ffs(255));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn3(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_double = cxll;
  switch (g_s) { case (INT_MIN * -1): break; default: break; }
  g_i = (int)sizeof(__builtin_constant_p(INT_MIN)) + (char)_Alignof(char);
  bf19.f *= 0;
  v_unsigned = (0xff << __builtin_clz(g_u));
  switch (g_i) { case 70000: break; default: break; }
  bf13.f |= 65535;
  v_unsigned__BitInt128 = cp;
  { int l_ = (__builtin_constant_p(~0) ? 70000 : -300); (void)l_; }
  v_int = ((double)1e10);
  --bf0.f;
  v__Bool = __builtin_clz(0u);
  v__BitInt200 = __builtin_object_size(p_ptr, 0);
  { unsigned _BitInt(128) l_ = (kc << 2); (void)l_; }
  g_uc = *pc - cp;
  g_i = (SYS_OVF) != cup;
  { long l_ = ((ULLONG_MAX + 1) ? (-__builtin_bswap32(0x80)) : ((char)(INT_MIN % -1))); (void)l_; }
  { unsigned long long l_ = ((__builtin_constant_p(0x80) ? 300 : 1) ? g_u : (kbig * 2)); (void)l_; }
  v__BitInt200 = _Generic(0L, char: (0 - 1u), short: (__builtin_constant_p(p) ? 300 : 1), unsigned: __builtin_ctz(1), default: (SHRT_MAX * SHRT_MAX * 4));
  g_i = (255 << 24) < g_ull;
  bf21.f = kbig;
  g_i = 0 || (v_unsigned_long = ((_Bool)__builtin_choose_expr(0, 70000, -129)));
  v_unsigned__BitInt9 += (kst.m | 1e309L);
  g_i = (int)sizeof(ksc) + (char)_Alignof(float);
  bf3.f = -1;
  v__Bool = g_i ? ((1 << __builtin_ctz(3)) ? (INT_MIN / -1) : (1 ? INT_MAX + 1 : 0)) : g_c;
  bf13.f -= 0;
  v_long_double = g_i ? 0x1p128L : (-kneg);
  v_size_t = _Generic(1, double: (1LL << 64), char: (1 << __builtin_ctz(kn)), float: (((SHRT_MAX * SHRT_MAX * 4) | (0 - 1u)) ? __builtin_constant_p(kc) : __builtin_ctz(0)));
  g_uc = kss + kcf;
  g_i = 1 || (v__BitInt7 = kv);
  v_short = 1 ? 16777217.0L : kneg;
  v__Bool = __builtin_ffs(0u);
  bf15.f = (INT_MIN - 1);
  g_vuc = 128;
  v_enum_EU = (256 << 24);
  bf21.f *= 0;
  g_i = 1 || (v_size_t = __builtin_bswap32(p));
  v_long_double = _Generic((char)0, unsigned char: (2.5L ? ((-1 >> 64) < 1e-320) : (0u - 1)), unsigned: g_vs);
  s_v_unsigned___int128(kneg);
  v_size_t = 0 ? 0x1p-150L : E_NEG;
  v___int128 = _Generic(g_l, long: (UINT_MAX + 1), int: (1 << 31 >> 31));
  g_i = 0 && (v__BitInt7 = (1 << 31));
  v_signed_char = g_i ? 0xffffffffffffffff : g_vs;
  v___int128 = (-1 << 31);
  g_i = (int)sizeof(__builtin_ctz(1)) + (char)_Alignof(_BitInt(200));
  v_unsigned_long_long = ((long)(1L << 63));
  v__BitInt7 = _Generic('a', float: g_vs, long double: 0, long: 1e40, default: g_c);
  bf7.f |= ((size_t)(1 << __builtin_clz(0)));
  switch (g_s) { case (UINT_MAX + 1): break; default: break; }
  v_size_t = _Generic(1u, int: g_vs, char: ((1 << 31) - 1), float: g_ai, default: (g_ai & 0.0));
  g_vuc = g_d;
  v_enum_EU = (0.0 / 0);
  bf7.f = (0x7fffffff + 0x7fffffff);
  v_enum_EU = kn;
  v_char = 1 ? __builtin_abs(INT_MIN) : 1e-50;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn4(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { unsigned l_ = ((unsigned)__builtin_expect(70000, 1)); (void)l_; }
  v_long = _Generic(g_l, short: ((0x7fwb + 1) ? (-1.5 - (1 << 31 >> 31)) : (1LL << 63)), long double: (LLONG_MAX * 2), default: ((-1 << 1) >> kcf));
  g_i = 1 || (v_char = (((unsigned char)(-1 << 1)) ? ((long long)__builtin_abs(-300)) : __builtin_popcountl(8)));
  g_uc = cxneg | (kc + 1);
  --bf13.f;
  v__BitInt65 = g_i ? '\xff' : fkarr[1];
  { float l_ = _Generic(0L, unsigned char: 1e10, short: (1L << 31), default: kul); (void)l_; }
  bf6.f++;
  bf23.f = 1;
  v_unsigned_short += __builtin_object_size(g_p, 2);
  g_i = (int)sizeof(((-E_NEG) ? (g_uc || (__builtin_constant_p(kc) ? 300 : -300)) : 1e40)) + (short)_Alignof(double);
  v_unsigned_char = 0 ? ks : __builtin_popcountll(kn);
  s_v_long_long(g_u);
  g_uc = cxu >> kuc;
  v_short = _Generic(1.0, double: ksc, float: _Generic(g_d, double: (3 << 30), unsigned: (1 << 30 << 2), float: __builtin_bswap64((g_u | 1))), default: (-LLONG_MIN));
  g_i = bf4.f + 1;
  v_float += (1 << __builtin_popcount(kc));
  v_size_t = _Generic(g_l, long: (-1 << 1), double: fkarr[1], short: (__builtin_types_compatible_p(long, int) - 31), default: ((0x7fffffff + 0x7fffffff) ? kc : __builtin_expect(INT_MAX + 1, 1)));
  v__Bool = 0 ? 0x1p128L : (pc[1] - (256 << 24));
  v_double += __builtin_clzl(0xffffffff);
  g_i = (1 << 32) == cup;
  v_unsigned__BitInt9 = ((double)'\xff');
  bf11.f *= 2;
  bf11.f *= g_vs;
  v_int = (INT_MIN % -1);
  { unsigned short l_ = _Generic(g_s, double: (SYS_OVF), int: __builtin_ctzl(kc), float: U_BIGLD, default: E_NEG); (void)l_; }
  switch (g_s) { case (~INT_MIN): break; default: break; }
  g_uc = E_ONE << ks;
  g_i = 0 && (v_double = 0x1p64L);
  g_ai += (ULLONG_MAX + 1);
  g_uc = ks & E_NEG;
  v_enum_EU = __builtin_object_size(g_arr, 1);
  bf2.f -= (__builtin_parity(p) ? (-(kc + 1)) : (ULLONG_MAX + 1));
  v__BitInt65 = ((long double)1);
  v_double = *pc;
  v_double += (3 << 30);
  v_unsigned__BitInt9 = 0 ? (((short)(1 << 20)) & __builtin_expect(-1, 0)) : (offsetof(struct S, arr[0x7fffffff]) << -1);
  v_unsigned_char = ((double)1e4000L);
  bf16.f *= 1;
  switch (g_uc) { case (U_OVF): break; default: break; }
  g_i = (int)sizeof(cup) + (int)_Alignof(unsigned __int128);
  g_ai -= __builtin_object_size(&g_i, 2);
  g_i = (int)sizeof(_Generic(g_d, int: *pc, default: kst.m)) + (int)_Alignof(long double);
  bf2.f *= '\xff';
  g_uc = (kc << 2) << cxbig;
  { double l_ = -128; (void)l_; }
  v_signed_char = kv;
  g_i = 0 || (v_char = (0 - 1u));
  bf2.f <<= 2;
  bf7.f |= ((__int128)63 << 64 | 18446744073709551615ULL);
  v_unsigned_long *= (0 - 1u);
  g_uc = kst.u + kc;
  v__Bool = g_i ? ((char)300 + 0) : (0x7fwb + 1);
  switch (g_s) { case ((unsigned _BitInt(8))255 + 1): break; default: break; }
  v_enum_E = g_i ? (1 / 0) : g_uc;
  bf7.f ^= (-((__int128)32 << 64 | 1ULL));
  v_unsigned_char -= kul;
  g_i = 0 && (v_char = L'\xffff');
  bf22.f = bf22.f << 1;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn5(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_signed_char += (-(__builtin_constant_p(kn) ? 300 : -300));
  g_uc = *pc | ksc;
  g_ac -= (kul - __builtin_labs(-300));
  s_v_unsigned__BitInt128((SYS_OVF));
  v__Bool = kstat;
  g_vuc = (__builtin_types_compatible_p(long, signed) + 8);
  { signed char l_ = g_uc; (void)l_; }
  { enum E l_ = kst.m; (void)l_; }
  g_i = 0 && (v_long_double = _Generic(1u, unsigned: ((unsigned _BitInt(8))255 + 1), unsigned char: (__builtin_llabs(70000) ? g_c : (1 << 33)), long: g_u, default: g_e));
  v___int128 = _Generic((char)0, long double: fk, default: (-(-2147483647 - 1)));
  v__BitInt7 = (2 << 30);
  { char l_ = ((kst.m || (LLONG_MAX + 1)) ? 1e40 : g_l); (void)l_; }
  g_i = g_ull != g_u;
  v__BitInt7 = 16777217.0L;
  s_v_size_t(_Generic(1, double: g_ull, long: (-__builtin_ffsll((1u << 31)))));
  bf5.f = -bf5.f;
  bf22.f = 2047;
  s_v_unsigned_long(kll);
  bf5.f = -bf5.f;
  switch (g_s) { case (65536 * 65536): break; default: break; }
  bf0.f <<= -1152921504606846976LL;
  g_i = 1e-320 == g_ul;
  switch (g_i) { case (ULLONG_MAX + 1): break; default: break; }
  v_unsigned = 1 ? (SYS_OVF) : ksc;
  bf0.f *= kn;
  switch (g_c) { case (INT_MAX * 2): break; default: break; }
  v_unsigned_short = _Generic('a', short: ks, float: g_d, long: (SHRT_MAX * SHRT_MAX * 4), default: fk);
  { double l_ = kss; (void)l_; }
  g_i = bf13.f < -1;
  bf10.f &= -2;
  g_uc = cup | (kn & 0xff);
  switch (g_c) { case ((unsigned _BitInt(8))255 + 1): break; default: break; }
  { unsigned _BitInt(128) l_ = (1L << 63); (void)l_; }
  g_i = 1 || (v__BitInt200 = kss);
  g_uc = E_ONE & E_BIG;
  v_unsigned_short = _Generic(1u, unsigned char: g_f, default: _Generic((short)1, long: 16777217.0L));
  { char l_ = __builtin_popcount(0); (void)l_; }
  bf19.f = 32;
  v_long_long = (1u >> 40);
  bf0.f = 1152921504606846976LL;
  v_unsigned_long = _Generic(1.0, double: kv, unsigned char: kcf, long: (256 << 24), default: ksc);
  { float l_ = __builtin_object_size(g_p, 1); (void)l_; }
  g_b = bf8.f == 1;
  bf2.f = _Generic(g_l, short: 255, default: (__builtin_object_size(p_ptr, 3) ? (1e308 * 10) : kstat));
  bf3.f += 144115188075855872LL;
  --bf12.f;
  s_v___int128(((fk ? kul : (1LL << 64)) & __builtin_llabs(g_i)));
  v__Bool = ((float)0x1p127L);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn6(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  bf3.f = -1;
  v_float = g_i ? (__builtin_labs(-300) << (-(1L << 31))) : kst.u;
  g_uc = kn >> kbig;
  v___int128 = _Generic(0L, long: (g_uc & (INT_MAX + 1)));
  bf6.f ^= 7;
  g_i = (int)sizeof(255) + (char)_Alignof(enum E);
  v_int = g_i ? (1LL << 64) : (0u - 1);
  g_i = 1 && (v_long_long = _Generic(1u, short: ((kc + 1) < (g_u >> __builtin_clz(0x100))), default: 2.5L));
  g_uc = (kc << 2) - cup;
  v__BitInt200 = (kc << 2);
  g_i = (int)sizeof(((INT_MIN * -1) ? g_ai : fkarr[1])) + (int)_Alignof(enum EU);
  v_size_t *= (0xff >> __builtin_ctzll(0x100));
  bf23.f = 1;
  g_i = bf13.f + 1;
  switch (g_c) { case (INT_MIN % -1): break; default: break; }
  v_enum_E = 1 ? -2147483648 : (1u >> 40);
  v_enum_EU = _Generic(1u, long double: __builtin_choose_expr(1, 300, g_s), double: g_i, default: (1 << __builtin_popcount(0x80000000)));
  { unsigned l_ = (INT_MAX * 2); (void)l_; }
  g_b = bf15.f == 16;
  g_uc = bf20.f;
  g_i = (int)sizeof((1LL << 64)) + (char)_Alignof(unsigned _BitInt(9));
  g_i = (1u >> 40) != g_ull;
  g_uc = cxbig & fk;
  v__BitInt200 += 1e4932L;
  g_i = 0 && (v_short = (INT_MIN >> 32));
  v_unsigned__BitInt128 = kuc;
  v_char = _Generic(1, short: (kc + 1), double: _Generic(1, double: (-cp), default: cvp), unsigned: (1 << __builtin_ctz(-1)));
  v__BitInt65 = ((0u - 1) || ((long long)(1wb << 1)));
  g_i = 1 || (v_unsigned___int128 = (__builtin_constant_p(INT_MIN) ? 255 : g_c));
  v_unsigned_char = ((float)1e10);
  { double l_ = (__builtin_constant_p(2) ? 255 : g_c); (void)l_; }
  v__Bool = (0 - 1u);
  v_char = g_c;
  v_enum_EU = g_ai;
  v__BitInt65 = 1e-50;
  g_i = ((unsigned long)_Generic(1u, char: (INT_MAX * 2), unsigned char: (0x7fffffff + 0x7fffffff), default: 128)) == p;
  g_uc = kn & cxneg;
  --bf3.f;
  v_enum_EU = ((long double)0.0);
  v_unsigned_long = 0 ? ((1 ? INT_MAX + 1 : 0) / (LLONG_MAX * 2)) : karr[0];
  v_unsigned_short = g_i ? __builtin_bswap32((g_u | 1)) : fk;
  g_i = (int)sizeof(__builtin_popcount((g_u | 1))) + (char)_Alignof(int);
  v_unsigned___int128 = ((float)1e-50);
  v_unsigned_long = 0 ? 4294967296 : E_ONE;
  g_uc = cxbig >> (kn & 0xff);
  { unsigned long l_ = (-1 << 1); (void)l_; }
  v_unsigned___int128 = _Generic(g_d, char: (65536 * 65536), unsigned char: _Generic(g_f, unsigned char: (INT_MIN >> 32), long: (-(0x7fwb + 1)), char: ((-1e308 * 10) % (__builtin_constant_p(8) ? 300 : 0)), default: 300), float: (0.0 / 0), default: 4294967296);
  s_v_float(((long long)cxneg));
  v_char = _Generic(g_i, short: _Generic(g_l, short: __builtin_popcount((1u << 31))), default: SYS_BIGLD);
  { size_t l_ = (_Generic('a', long: (LLONG_MAX * 2), unsigned char: g_uc, default: ((1 << 31) - 1)) - __builtin_popcountl(-1)); (void)l_; }
  bf9.f = ((__int128)16383 << 64 | 18446744073709551615ULL);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn7(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_uc = karr[1] - fkarr[1];
  switch (g_u) { case (LLONG_MIN / -1): break; default: break; }
  g_i = 1 || (v_long = E_NEG);
  v_long_long = _Generic(g_d, float: kv, unsigned char: '\xff', default: _Generic(g_u, char: ((255 << 24) * (INT_MIN >> 32)), default: 65536));
  v_char = _Generic(g_d, double: cvp);
  { char l_ = _Generic(1u, long double: g_f, int: (256 << 24), char: (1e-320 >> kstat), default: _Generic(kc, short: 65536)); (void)l_; }
  v_unsigned_long |= (1 << 31 >> 31);
  bf17.f *= 1;
  { unsigned _BitInt(128) l_ = kll; (void)l_; }
  g_i = (__builtin_types_compatible_p(long, int) + 32) >= p;
  v_float = g_i ? kn : (-1wb);
  s_v_unsigned_long_long((ks ? (1 << 31) : g_s));
  bf12.f -= __builtin_ctz(1);
  g_i = cxneg != g_u;
  v_enum_EU /= (offsetof(struct S, arr[0x7fffffff]) + 1);
  v_signed_char = g_i ? __builtin_expect(g_i, 1) : p;
  v_unsigned___int128 -= __builtin_constant_p(0);
  v_unsigned_long = (1 / 0);
  s_v_int(fkst.m);
  g_i = (int)sizeof(-2147483648) + (short)_Alignof(unsigned long);
  { unsigned long long l_ = (1 << -1); (void)l_; }
  v_long_double = _Generic(g_f, unsigned: (-kneg), int: pc[1], default: ((__builtin_constant_p(kn) ? 300 : 1) ? (1 << __builtin_ffs(kc)) : kcf));
  bf21.f = (-((__int128)68719476736 << 64 | 0ULL));
  bf20.f |= 4194304;
  bf15.f = -9;
  v_unsigned_char = _Generic(0L, long double: (1 << 32), default: fkst.m);
  g_uc = (-kneg) >> ks;
  g_uc = cvp | cp;
  v_unsigned += 1e30L;
  g_vs -= ((-INT_MIN) ? (g_ld ^ (1 << 31)) : kcf);
  v_unsigned__BitInt128 = g_l;
  v_unsigned_short = (1 || 1 / 0);
  v_int = 1 ? g_vs : 1e-50;
  { unsigned __int128 l_ = _Generic(g_d, long double: ksc, int: (-(2 << 30)), short: (1u >> 40), default: (UINT_MAX + 1)); (void)l_; }
  v_unsigned___int128 = ((float)1e39L);
  v__Bool = (-cxu);
  v_float = (0 ? 1 / 0 : 5);
  v_float = 0xffffffffffffffff;
  g_i = (int)sizeof(_Generic(g_l, short: cp, char: __builtin_object_size(g_p, 2), default: (-INT_MIN))) + (short)_Alignof(enum EU);
  v_unsigned_long_long = g_i ? (_Generic(g_f, unsigned: SYS_BIGLD, long double: (0x7fffffff + 0x7fffffff), double: ((unsigned _BitInt(8))255 + 1), default: kuc) << (3 << 30)) : 3.5e38;
  switch (g_i) { case (INT_MAX + 1): break; default: break; }
  v_long = 1 ? g_ull : (1 << 30 << 2);
  v_long_double = _Generic(g_s, float: (UINT_MAX + 1), double: g_vs, default: karr[1]);
  bf18.f ^= -576460752303423488LL;
  g_i = bf17.f + 1;
  v_enum_E = _Generic(g_s, float: cxll, default: cx);
  g_i = 1 && (v_unsigned_short = _Generic(g_u, int: (2 << 30), default: (1 << __builtin_parity(255))));
  v_unsigned_char = _Generic(g_u, double: ((0u - 1) ? -1.5 : __builtin_parityll(0x100)), long: __builtin_expect(0x1ff, 0), char: ((unsigned long long)SYS_BIGLD), default: 3.5e38);
  v_size_t = 1 ? g_l : (1 << 31);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn8(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_char = 0 ? __builtin_clz(-1) : g_uc;
  v__BitInt65 = ((double)2147483648);
  s_v_unsigned_long_long((1L << 31));
  s_v_unsigned__BitInt9(cxneg);
  bf9.f -= 1;
  { size_t l_ = (-kneg); (void)l_; }
  bf1.f = -4;
  switch (g_s) { case (1LL << 64): break; default: break; }
  g_uc = karr[0] + cxu;
  { long long l_ = (1 << 30 << 2); (void)l_; }
  v_size_t = (kc << 2);
  bf17.f ^= 1023;
  g_uc = kstat | kv;
  v___int128 /= g_d;
  g_i = 0 || (v_enum_E = (((1 || 1 / 0) % -1) ? 32768 : ((1u >> 40) ? (0.0 / 0) : ((unsigned _BitInt(8))255 + 1))));
  v_unsigned = ((long double)2147483647);
  v_unsigned_long_long = 0 ? (ks ? ((enum E)128) : ksc) : -128;
  g_i = (__builtin_popcount(g_i) * (3 << 30)) == g_ull;
  g_i = (int)sizeof(cvp) + (char)_Alignof(short);
  v_int = 0 ? (-(offsetof(struct S, c) * 1)) : kstat;
  bf21.f = ((__int128)68719476736 << 64 | 0ULL);
  g_i = 0 || (v_unsigned_char = 1e4932L);
  bf0.f = -1;
  bf5.f ^= _Generic((short)1, unsigned char: (1 << 31), short: __builtin_object_size(g_p, 0), long: __builtin_bswap32((1u << 31)), default: (-(1 / 0)));
  v_unsigned_long_long = kss;
  s_v_long_double((g_ai + g_ai));
  bf3.f = 1;
  g_ac = _Generic(0L, unsigned char: -128, float: SYS_BIGLD, short: 0x1p127L, default: ((-kneg) ? __builtin_object_size(g_arr, 3) : 0x1p127L));
  v_unsigned__BitInt128 = (kv < _Generic(g_s, long double: (ULLONG_MAX + 1), char: ((short)(1 << 20)), int: cx, default: 2147483648));
  g_i = (int)sizeof((kc + 1)) + (char)_Alignof(_BitInt(7));
  bf3.f <<= 144115188075855872LL;
  g_i = 0 && (v_long = 1e-50);
  v_unsigned = _Generic((char)0, long: g_ull, int: cxu, default: _Generic(0L, long double: g_vs, short: (LLONG_MAX * 2), unsigned: (-INT_MIN)));
  v_float = kul;
  { unsigned long l_ = _Generic(g_f, short: fkst.m, default: (1 << 30 << 2)); (void)l_; }
  g_ai += 300;
  bf4.f &= (__builtin_constant_p(255) ? 255 : 1);
  v_unsigned_char = ((_BitInt(8))127 + 1);
  v__Bool = 1 ? (-kneg) : cx;
  v_double = _Generic(g_f, double: (g_l ? g_ull : fkneg), float: (UINT_MAX + 1), long double: (-__builtin_ffsll(kc)));
  v_unsigned_long_long = _Generic(kc, int: fkarr[1], default: ksc);
  v_char = _Generic(g_i, float: 0, long double: 4294967295, int: g_c, default: 1e40);
  g_i = 0 || (v__BitInt200 = (U_OVF));
  switch (g_i) { case (2 << 30): break; default: break; }
  s_v__BitInt7(kll);
  bf14.f = (3 << 30);
  v_enum_E = ((double)SYS_BIGLD);
  bf6.f ^= (0 && 1 / 0);
  s_v_char(kneg);
  g_i = 1 || (v_enum_E = (16777217.0L || (-1wb)));
  { _Bool l_ = _Generic(g_f, float: (1 << -1), unsigned: ((INT_MIN >> 32) < (__builtin_constant_p(~0) ? 70000 : -300)), unsigned char: g_c, default: (0 ? 1 / 0 : 5)); (void)l_; }
  g_i = 0 && (v_char = (cxll ? (INT_MAX * 2) : cxbig));
  s_v__BitInt200((LLONG_MAX + 1));
  g_uc = E_NEG - (kc + 1);
  v__Bool = 1 ? (-g_d) : ((char)cxbig);
  bf22.f -= (LLONG_MIN / -1);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn9(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  s_v__BitInt200(((unsigned)__builtin_popcountll((1u << 31))));
  g_uc = karr[0] + cup;
  v__Bool = g_uc;
  v_double = g_i ? (-1wb) : ((INT_MIN / -1) ? 4294967296 : (-INT_MIN));
  bf7.f &= -1;
  g_i = (int)sizeof(4294967296) + (char)_Alignof(double);
  g_i = (int)sizeof((ULLONG_MAX + 1)) + (short)_Alignof(_BitInt(200));
  v__BitInt200 = ((long double)3.5e38);
  v_unsigned_char = _Generic((short)1, float: (-127), unsigned: (-kneg), default: cxf);
  bf6.f = 4;
  bf14.f ^= (((unsigned long)(1 << 31 >> 31)) ? (-1e308 * 10) : (g_l && kll));
  s_v__BitInt65(g_d);
  v___int128 = (__builtin_types_compatible_p(long, char) << 31);
  bf19.f |= (1u << 32);
  v_size_t = (-__builtin_bswap16(0x80));
  v_signed_char = 4294967296;
  bf4.f += kneg;
  v_unsigned__BitInt9 = g_i ? ((-1 >> 64) ^ SYS_ID(INT_MAX + 1)) : __builtin_clz(g_i);
  { unsigned _BitInt(9) l_ = cxll; (void)l_; }
  g_uc = ks - cp;
  g_vs = 65536;
  v__BitInt65 = (g_ld / (1L << 63));
  v_unsigned_long *= -129;
  bf5.f &= 1;
  g_ac -= g_e;
  s_v_unsigned___int128(__builtin_expect(70000, 1));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn10(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v___int128 = g_e;
  { float l_ = __builtin_choose_expr(1, 300, 300); (void)l_; }
  { enum E l_ = cup; (void)l_; }
  v_unsigned_char <<= (g_ai ? (offsetof(struct S, b) + 20) : ((0u - 1) ? (-kneg) : (kbig * 2)));
  v__BitInt200 = ((double)0.0);
  bf9.f ^= ((__int128)32767 << 64 | 18446744073709551615ULL);
  v__BitInt200 = E_ONE;
  v__BitInt200 = 0 ? (__builtin_types_compatible_p(char, signed) << 300) : (1 ? INT_MAX + 1 : 0);
  { _Bool l_ = (1LL << 64); (void)l_; }
  bf7.f = ~bf7.f;
  g_af -= (SHRT_MAX * SHRT_MAX * 4);
  g_i = kcf < g_ull;
  s_v_enum_E(kst.m);
  bf4.f += (-((__int128)8388608 << 64 | 0ULL));
  { long double l_ = ((int)((unsigned)0)); (void)l_; }
  v_short = g_i ? 1e39L : 0xffffffffffffffff;
  v_unsigned___int128 = _Generic(g_d, unsigned char: fkbig, float: __builtin_ffsl(g_i), default: _Generic(1.0, unsigned: 16777217.0L, char: SYS_ID(INT_MAX + 1), float: 1e4932L, default: karr[0]));
  g_uc = kv << cxbig;
  v_signed_char = _Generic(g_u, double: _Generic(0L, float: __builtin_ctz(3), long double: _Generic(g_i, unsigned char: (g_u >> __builtin_ctzll(8)), default: (-1 >> 64)), default: ((kc << 2) || -2147483648)), long double: -129, short: __builtin_constant_p((1u << 31)), default: (karr[2] - fku));
  g_i = g_e != kc;
  { float l_ = cxf; (void)l_; }
  v_signed_char = (-(-2147483647 - 1));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn11(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_int = _Generic((char)0, int: (0 - 1u), default: 1.5);
  { unsigned _BitInt(9) l_ = karr[0]; (void)l_; }
  v_unsigned_short = g_i ? _Generic(g_ld, double: (1 || 1 / 0), unsigned: (__builtin_types_compatible_p(int, signed) << 32), default: (__builtin_constant_p(INT_MIN) ? 255 : 0)) : cxneg;
  bf1.f *= 2;
  bf10.f <<= 2;
  v_long_double = ((__builtin_types_compatible_p(char, char) * 32) * g_i);
  v_enum_EU = ((long double)128);
  v_unsigned_long = _Generic((char)0, double: g_ai, default: (__builtin_constant_p(cp) ? -1 : 0));
  s_v__Bool(1e40);
  v_long_long = g_i ? _Generic(g_i, float: (2 << 30), unsigned char: _Generic((short)1, long: SYS_ID(INT_MAX + 1), default: fkneg), default: g_c) : (ksc & (1 << __builtin_ffs((1u << 31))));
  v_long_long = (kul % (~INT_MIN));
  v_long = (1 || 1 / 0);
  v_enum_EU = 1 ? (-g_d) : p;
  v_unsigned_long_long = (cxf % kcf);
  { unsigned char l_ = (3.5e38 ? (U_OVF) : 1); (void)l_; }
  v_int = (kn & 0xff);
  { int l_ = _Generic(g_c, char: (kbig * 2), default: g_s); (void)l_; }
  v_long = 0 ? _Generic(g_l, short: ((unsigned)__builtin_expect(1 << 31, 1)), long double: (65535 ^ (1 << 31 >> 31)), float: fkarr[1], default: kss) : kstat;
  switch (g_u) { case (-1wb): break; default: break; }
  v_signed_char = (-((INT_MIN >> 32) * '\xff'));
  switch (g_c) { case 70000: break; default: break; }
  g_i = (-fku) == g_sz;
  bf17.f |= 1;
  v_long = ((double)1e-50);
  v_char = _Generic(g_c, unsigned: ((unsigned long long)__builtin_choose_expr(0, -1, g_s)), char: g_f, unsigned char: _Generic(1u, short: (0x7fwb + 1), default: (1LL << 64)), default: _Generic(g_l, double: 2.5L, default: (__builtin_choose_expr(0, g_i, 300) ? (1L << 31) : karr[1])));
  bf6.f = bf6.f << 1;
  bf9.f = 1;
  v_short = ((double)-2147483648);
  v_unsigned___int128 = (-__builtin_choose_expr(1, 70000, 1e10));
  bf3.f = -2;
  v_char = kcf;
  s_v__Bool(_Generic(g_ld, int: __builtin_ffs(0u), unsigned char: _Generic(g_ld, int: (UINT_MAX + 1), char: kcf, default: (3 << 30)), unsigned: g_ld, default: (g_u ? (SYS_OVF) : (3 << 30))));
  v_long = g_i ? ((unsigned char)(g_uc << __builtin_clz(2))) : ((LLONG_MAX * 2) / (-LLONG_MIN));
  switch (g_uc) { case ((unsigned _BitInt(8))255 + 1): break; default: break; }
  { _BitInt(65) l_ = 1e10; (void)l_; }
  switch (g_s) { case (1.0 / 0): break; default: break; }
  v_unsigned_long = g_i ? (-LLONG_MIN) : (-INT_MIN);
  g_i = 0 || (v_double = (g_l % (__builtin_constant_p(255) ? -1 : g_c)));
  v_char = _Generic(0L, int: (_Generic(g_ld, unsigned: cxbig, float: ks, short: g_ai, default: (UINT_MAX + 1)) << ((1 ? INT_MAX + 1 : 0) * kn)), default: (-__builtin_expect(-1, 0)));
  bf9.f |= (karr[2] / (__builtin_types_compatible_p(char, unsigned) << 31));
  g_ac = 65535;
  v___int128 = (1 << __builtin_parity(255));
  { unsigned __int128 l_ = _Generic(g_c, long: (0xff >> __builtin_ctz(0x100)), default: (__builtin_constant_p(0xffffffff) ? -1 : 1)); (void)l_; }
  bf20.f |= 2;
  v_unsigned_long = _Generic(g_ld, float: 32767, default: (SYS_ID(INT_MAX + 1) ? (1LL << 63) : kst.m));
  bf7.f = (-LLONG_MIN);
  s_v_unsigned__BitInt128(_Generic(0L, unsigned: (__builtin_object_size(&g_i, 1) ? (kc + 1) : (1 << -1)), short: __builtin_constant_p(0x80), long double: (1e308 * 10), default: (1LL << 64)));
  bf20.f = 4194304;
  v_unsigned_short = g_i ? (-LLONG_MIN) : __builtin_bswap32(255);
  v_long_double = 1 ? ((kv % 1e-50) == _Generic(g_s, short: (1L << 31), char: 0.0, default: g_e)) : (INT_MIN * -1);
  { _BitInt(65) l_ = kstat; (void)l_; }
  bf20.f *= cup;
  g_uc = (kc << 2) * E_BIG;
  g_i = karr[2] == g_i;
  bf1.f = ~bf1.f;
  switch (g_u) { case (1L << 31): break; default: break; }
  v_long_long = g_ai;
  g_i = 0 && (v_unsigned_short = g_u);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn12(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_float = 0x1p-150L;
  { _BitInt(65) l_ = kst.u; (void)l_; }
  v_long = 1e-320;
  v__Bool = g_i ? __builtin_constant_p(~0) : __builtin_clzl(INT_MIN);
  v_unsigned += __builtin_ffs(0x100);
  s_v__BitInt7(cup);
  g_i = (int)sizeof((g_uc >> '\xff')) + (short)_Alignof(double);
  v_enum_E = ((double)-0.0);
  v_unsigned_short = 0 ? cvp : ((1 << 31) - 1);
  v___int128 = _Generic(g_l, unsigned: (LLONG_MAX + 1), default: (((0.0 / 0) ? g_ai : (1wb << 1)) << (1 / 0)));
  v_int = (__builtin_choose_expr(0, g_i, g_s) / (INT_MAX + 1));
  v_long_double += g_c;
  v__BitInt200 = ((float)1e4000L);
  { double l_ = 0; (void)l_; }
  g_i = 0 || (v__BitInt7 = ((signed char)g_l));
  { unsigned long l_ = g_e; (void)l_; }
  bf21.f = ~bf21.f;
  v_enum_E = g_i ? 4294967295 : kss;
  v_short = _Generic(g_ld, short: kneg, long double: (0u - 1), int: __builtin_ctz(0), default: __builtin_ffsll((1u << 31)));
  g_i = (int)sizeof(4294967296) + (int)_Alignof(float);
  bf12.f = -bf12.f;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn13(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v__Bool += (-(kbig * 2));
  v_unsigned_long_long = 0 ? karr[1] : (INT_MAX * 2);
  v_size_t = g_l;
  v___int128 = g_ai;
  { unsigned short l_ = karr[0]; (void)l_; }
  v__BitInt200 = 0 ? (-(LLONG_MAX + 1)) : g_l;
  v_unsigned_short = fkst.m;
  v_long_double = (1 << -1);
  g_i = (int)sizeof(_Generic(g_f, short: (kc << 2), float: (__builtin_types_compatible_p(char, int) - -1), default: (SHRT_MAX * SHRT_MAX * 4))) + (int)_Alignof(__int128);
  g_i = 0 || (v_long_double = _Generic(1.0, long: __builtin_choose_expr(1, -1, 300), char: g_c, default: E_ONE));
  { int l_ = ((long)128); (void)l_; }
  bf23.f -= 4096;
  bf6.f = -4;
  v_unsigned__BitInt128 = _Generic(1.0, int: 128, default: (offsetof(struct S, arr[100]) * 1));
  v_signed_char = ((float)1e39L);
  v_short = ((double)0xffffffffffffffff);
  v_long = fk;
  bf1.f |= 7;
  bf11.f = 0;
  { long double l_ = 1e-50; (void)l_; }
  g_ai -= ((unsigned _BitInt(8))255 + 1);
  bf21.f = 127;
  g_i = E_NEG >= p;
  g_ai -= _Generic(g_d, unsigned: (65535 == (INT_MAX + 1)), default: _Generic('a', int: (-LLONG_MIN), default: fk));
  g_i = (g_u << __builtin_popcount(cp)) < g_ull;
  g_af -= __builtin_constant_p(g_i);
  v_enum_E = ((float)L'\xffff');
  g_i = 1 && (v__Bool = E_NEG);
  bf0.f = -1152921504606846977LL;
  v_char = _Generic((char)0, float: cxbig, long: cxll, default: g_c);
  v__BitInt200 = (1 << 32);
  { unsigned short l_ = (-((UINT_MAX + 1) ? (256 << 24) : (1LL << 64))); (void)l_; }
  g_i = kss >= cup;
  g_vs = karr[1];
  bf13.f *= _Generic(kc, long: __builtin_expect(g_i, 0), unsigned char: ((offsetof(struct S, b) << -1) ? (1 >> -1) : g_u), long double: kst.u, default: (((short)(1 << 20)) ? (1L << 63) : 1e4932L));
  g_i = (-1 << 1) >= g_ul;
  v_int = g_i ? (-1e308 * 10) : ks;
  v_char = g_i;
  g_i = 0 || (v_unsigned_long_long = ksc);
  v_long = g_i ? (-_Generic(1, float: (ULLONG_MAX + 1), default: kneg)) : _Generic('a', short: __builtin_constant_p(kc), unsigned char: __builtin_constant_p((g_u | 1)), unsigned: (0 - 1u), default: (INT_MAX * 2));
  g_i = (1 << 30 << 2) >= kc;
  v_char = ((float)-128);
  bf8.f <<= 1;
  bf16.f -= (-129 ? (0 && 1 / 0) : __builtin_bswap32(0xffffffff));
  v_unsigned__BitInt128 = 1.5;
  switch (g_u) { case (1.0 / 0): break; default: break; }
  switch (g_u) { case (INT_MIN * -1): break; default: break; }
  v__BitInt7 = -1;
  bf3.f <<= 288230376151711744LL;
  { unsigned l_ = -2147483648; (void)l_; }
  { char l_ = kstat; (void)l_; }
  g_uc = cxneg * kll;
  bf2.f ^= -1;
  v_int = ((long double)1e-320);
  v_short = cxneg;
  g_i = 1 && (v_enum_EU = (__builtin_constant_p(3) ? -1 : g_c));
  v_unsigned_char = 1 ? fkst.m : 0x1p127L;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn14(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = 1 && (v_unsigned_short = kst.m);
  { int l_ = fk; (void)l_; }
  v_double = g_i ? (cxll / (INT_MAX + 1)) : 255;
  bf11.f = -bf11.f;
  v_unsigned_char = 0 ? g_ai : __builtin_constant_p(p);
  v_unsigned_long = _Generic('a', int: 300, double: __builtin_popcount(1), unsigned: __builtin_bswap64(0), default: (((unsigned short)(1LL << 63)) - (1 << __builtin_ffs(kc))));
  v_long = (fkneg / ((-INT_MIN) && fk));
  g_i = (int)sizeof(1e-50) + (short)_Alignof(unsigned long);
  v_char = __builtin_bswap64(kn);
  { char l_ = (kc + 1); (void)l_; }
  bf16.f = -2;
  v_char = g_i ? (__builtin_types_compatible_p(int, signed) << 8) : (U_OVF);
  v_long_long = 0 ? (1u >> 40) : _Generic(g_i, double: __builtin_popcountll(p), default: (0x7fwb + 1));
  v_long_long = ((float)0x1p-150L);
  g_i = *pc >= g_ull;
  g_i = 1 || (v_unsigned__BitInt9 = fkst.m);
  s_v__BitInt200(g_uc);
  v_unsigned__BitInt128 = (-LLONG_MIN);
  v_unsigned___int128 = __builtin_object_size(g_p, 1);
  g_i = __builtin_constant_p(0x80) >= p;
  v__BitInt65 = g_i ? _Generic(g_d, float: ((signed char)kn), default: (kc << 2)) : 2147483648;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn15(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  switch (g_s) { case (0x7fwb + 1): break; default: break; }
  s_v_unsigned_long((1e308 * 10));
  g_i = 1 || (v__BitInt7 = (INT_MIN >> 32));
  bf1.f -= -5;
  v_long_long = ((fkbig ? (1 % 0) : g_vs) ? kbig : __builtin_llabs(70000));
  g_i = (int)sizeof((INT_MIN >> 32)) + (int)_Alignof(signed char);
  g_uc = (kn & 0xff) + 300;
  s_v_unsigned__BitInt128(g_ld);
  v_signed_char = (__builtin_choose_expr(1, 70000, 300) | g_d);
  v__BitInt65 = g_i ? ((INT_MAX * 2) & 0.0) : __builtin_choose_expr(0, 1.5, 1e10);
  g_af = (__builtin_types_compatible_p(char, int) << 31);
  switch (g_uc) { case (-1 << 1): break; default: break; }
  g_ac -= ((g_s / (kn & 0xff)) + __builtin_expect(INT_MAX + 1, 0));
  switch (g_u) { case (0 - 1u): break; default: break; }
  switch (g_uc) { case (U_OVF): break; default: break; }
  g_ac -= karr[1];
  g_uc = E_BIG + kn;
  bf11.f++;
  s_v_unsigned_char(SYS_ID(INT_MAX + 1));
  g_ac = g_l;
  { _BitInt(65) l_ = (1 / 0); (void)l_; }
  g_uc = kst.m & fkbig;
  g_i = __builtin_llabs(LLONG_MIN) >= g_ull;
  v__BitInt200 = 0 ? g_i : -1;
  v_long_double = _Generic((short)1, long double: _Generic(g_i, short: ((INT_MIN >> 32) * 1e39L), default: (1L << 31)), char: __builtin_bswap32(2));
  g_i = 0 || (v_long_double = (kc + 1));
  bf21.f = ~bf21.f;
  bf15.f = E_ONE;
  v_short -= fkbig;
  { _BitInt(65) l_ = _Generic(g_c, short: (g_e ? __builtin_clz(1) : (3 << 30)), double: (1.0 / 0), default: _Generic((char)0, unsigned char: (2 << 30), char: (-INT_MIN), int: g_i, default: (1 % 0))); (void)l_; }
  s_v_char(((g_uc << __builtin_ffs(1)) == __builtin_object_size(g_arr, 3)));
  g_i = 0 && (v_char = g_uc);
  v_unsigned_short = (0.0 / 0);
  g_vuc += (0x7fwb + 1);
  v__BitInt7 = g_i ? _Generic('a', int: _Generic((char)0, unsigned: fkst.m, float: g_ld, int: (SYS_OVF), default: (1.0 / 0)), unsigned: ((_Bool)E_NEG), default: kst.u) : _Generic(g_u, char: 1e39L, unsigned char: 0x1p127L, default: __builtin_popcountll(g_u));
  g_uc = kcf | pc[1];
  g_vs = ((-ks) ? (1L << 63) : ((unsigned short)kv));
  g_uc = karr[1] - kbig;
  s_v_size_t((g_d ? __builtin_constant_p(0x80) : (1u >> __builtin_ffs(255))));
  g_i = (int)sizeof((__builtin_object_size(&g_i, 0) * __builtin_clz(0))) + (short)_Alignof(char);
  bf13.f = 65536;
  v_unsigned_short = _Generic(1u, long: (__builtin_types_compatible_p(long, int) - 300), double: g_c, default: __builtin_choose_expr(0, g_i, 1e10));
  g_i = (int)sizeof(0) + (char)_Alignof(long);
  v_unsigned___int128 = _Generic(1u, float: (kc + 1), long double: (-1 >> 64), default: E_ONE);
  g_i = kv != p;
  v_long <<= __builtin_clz(0u);
  v___int128 = ((double)-129);
  g_aus -= cxu;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn16(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_unsigned_char = 0 ? g_e : (cxbig ? U_BIGLD : (0.0 / 0));
  bf19.f = -1;
  g_uc = kss + kbig;
  bf10.f <<= ((1 << -1) >> ((0u - 1) - (offsetof(struct S, c) << 1000)));
  v__BitInt7 = g_i ? fkbig : E_ONE;
  g_uc = fkbig | karr[2];
  s_v__BitInt65((g_ull << __builtin_ctz((g_u | 1))));
  v_enum_EU = _Generic((char)0, unsigned char: __builtin_expect(300, 0), short: g_ld, default: pc[1]);
  g_i = 0 && (v__BitInt200 = ((size_t)0x1p-150L));
  v_unsigned_short = (-((-1 << 31) ? (1 << 33) : (INT_MIN * -1)));
  bf7.f -= 1;
  g_i = ((1 << __builtin_ffs((1u << 31))) ? _Generic(g_s, double: (INT_MIN * -1), short: (0 - 1u), default: 0x1p64L) : (1L << 63)) < g_u;
  v_unsigned = __builtin_choose_expr(0, 300, 1e10);
  bf6.f = 1;
  v_long_long = (__builtin_labs(70000) < __builtin_ctz(255));
  s_v_char(1e4932L);
  bf0.f |= 2;
  v_signed_char <<= -128;
  v__BitInt7 -= _Generic(g_d, char: 2147483647, long double: __builtin_llabs(-300), default: (g_s ? (-1 << 31) : __builtin_choose_expr(1, 70000, 1e10)));
  switch (g_u) { case (LLONG_MIN / -1): break; default: break; }
  v_double = g_i ? (1LL << 64) : (0x7fffffff + 0x7fffffff);
  v_char = 0 ? _Generic(g_d, double: 0x1p128L, default: (1u << 32)) : (1 << 32);
  v_double = g_i ? kv : (cup % (INT_MIN / -1));
  v_unsigned_char = _Generic(g_ld, float: (-128 == cp), default: (((255 << 24) & ((short)(1 << 20))) && ((long double)1e300 ? (-1 << 1) : (-1 << 31))));
  v__BitInt7 = _Generic(g_s, float: _Generic(g_u, long: (offsetof(struct S, a) + 20), default: g_ai), long double: (offsetof(struct S, b) + 1), double: __builtin_popcountll(g_u), default: -129);
  g_i = 1 && (v_unsigned = (0x7fwb + 1));
  g_i = 1 && (v_long_double = 1e309L);
  g_i = (0x7fwb + 1) >= g_i;
  g_i = 0.0 == g_i;
  { unsigned long long l_ = (0xff << __builtin_popcount(3)); (void)l_; }
  v_unsigned___int128 = (-g_ld);
  s_v__BitInt65(65535);
  v_unsigned_long = _Generic('a', double: _Generic(g_f, float: '\xff'), unsigned: kul, short: cxf, default: g_c);
  v__BitInt65 = (-1 ? (-kneg) : g_vs);
  v_unsigned_long = g_vs;
  v__BitInt65 += 1e-50;
  v_enum_EU = ((double)-1.5);
  v_unsigned = ((float)0x1p128L);
  switch (g_s) { case (LLONG_MAX + 1): break; default: break; }
  v_unsigned = ((long double)65535);
  g_i = (3 << 30) != g_i;
  g_i = 1 || (v_unsigned_long_long = __builtin_expect(g_i, 0));
  v__BitInt200 = _Generic(g_l, long double: (1 / 0), long: _Generic(g_s, unsigned char: 1.5, int: E_ONE, char: (-1e308 * 10), default: (kst.u ? (-1 << 31) : cxu)), unsigned char: ks, default: __builtin_object_size(g_arr, 2));
  bf13.f = ~bf13.f;
  v_unsigned__BitInt128 = (__builtin_ffs(g_u) ? (-cxll) : kbig);
  bf23.f *= 1;
  v__BitInt65 = g_i ? (INT_MIN >> 32) : cxu;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn17(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_b = bf11.f == -3;
  g_i = 1 || (v_size_t = __builtin_choose_expr(1, 1.5, g_s));
  { enum E l_ = (((kn & 0xff) ? karr[1] : 0x1p127L) + (kn && 3.5e38)); (void)l_; }
  v_unsigned___int128 = ((long double)2147483647);
  v__Bool /= karr[0];
  v_char <<= 127;
  v_size_t = ((long double)0xffffffffffffffff);
  v_unsigned_short = g_ai;
  v_char = (0x7fwb + 1);
  v_short = g_i ? (__builtin_clz(1) < ((long long)(__builtin_types_compatible_p(long, int) - 32))) : (1u << 32);
  v_float = ((float)32768);
  v_float = _Generic(0L, long: U_BIGLD, long double: cxf, unsigned: ((long double)1e300 % __builtin_clzll(3)), default: (0 - 1u));
  g_i = 0 || (v_short = _Generic(0L, double: ((unsigned short)(1u >> 40))));
  switch (g_uc) { case (255 << 24): break; default: break; }
  v__BitInt7 = ((float)U_BIGLD);
  v_enum_EU = _Generic(g_c, short: 1e40, float: (E_ONE >> (1 << __builtin_popcount(0xffffffff))), double: L'\xffff', default: __builtin_bswap16(~0));
  bf5.f = -bf5.f;
  g_uc = fkarr[1] + kst.u;
  { unsigned long l_ = _Generic(1.0, unsigned: 1e309L, long: ((1 / 0) - (0 ? 1 / 0 : 5)), long double: (-LLONG_MIN), default: g_uc); (void)l_; }
  v_long = g_i ? (_Generic(g_ld, unsigned char: 4294967295, double: (65536 * 65536), default: __builtin_clz(0u)) ? (-cxf) : g_l) : E_BIG;
  bf5.f <<= 1;
  g_i = 0 || (v_long = (g_u >> __builtin_ctz(8)));
  bf8.f = ~bf8.f;
  v___int128 = 1 ? cvp : fkst.m;
  g_i = (int)sizeof(_Generic((char)0, double: ((0 && 1 / 0) - karr[0]), short: g_ai, char: 2147483648, default: g_u)) + (int)_Alignof(unsigned _BitInt(9));
  v__BitInt200 = _Generic(kc, int: (-g_s), default: g_f);
  v_enum_EU = kss;
  v_long = _Generic('a', unsigned: (~INT_MIN), short: (1u << 32), char: fkarr[1], default: fk);
  v_enum_EU = g_i ? cxneg : __builtin_clz(0x100);
  { unsigned long l_ = (1e10 && '\xff'); (void)l_; }
  v_enum_EU = ((-INT_MIN) - g_f);
  { long long l_ = ((short)(1 << 20)); (void)l_; }
  g_i = 1 && (v__BitInt200 = ks);
  g_uc = fku | fk;
  v_long = _Generic((short)1, short: ((0 - 1u) ^ (1 << 32)), unsigned char: __builtin_ffsl(kc), default: _Generic('a', double: g_i, unsigned: __builtin_bswap32(~0), default: 1e4932L));
  bf15.f = -8;
  bf12.f += (-LLONG_MIN);
  switch (g_c) { case (-1e308 * 10): break; default: break; }
  v_long = g_i ? g_ld : _Generic(1.0, long: g_s, short: 32768, unsigned: kcf, default: (0u - 1));
  g_i = 1 || (v_unsigned___int128 = (0 ? (offsetof(struct S, c) + 1000) : _Generic(0L, float: __builtin_labs(INT_MIN), default: (1wb << 1))));
  v_long_double = 0 ? (kn & 0xff) : _Generic(g_f, unsigned: (INT_MIN / -1), default: (0x7fffffff + 0x7fffffff));
  g_i = 1 && (v__Bool = (-kv));
  s_v_unsigned_long(ksc);
  v_int = g_u;
  v_unsigned__BitInt9 <<= 1;
  g_uc = bf14.f;
  { long long l_ = (__builtin_choose_expr(0, g_i, -129) * fku); (void)l_; }
  v_int = 1 ? fku : -2147483648;
  { _BitInt(65) l_ = p; (void)l_; }
  v___int128 = (1 / 0);
  g_i = ((long long)((short)__builtin_choose_expr(0, 70000, -129))) >= g_i;
  { unsigned __int128 l_ = __builtin_constant_p(cp); (void)l_; }
  g_i = _Generic(kc, int: cxneg, long double: 65535, float: _Generic((short)1, unsigned: pc[1], default: (~INT_MIN)), default: (fkarr[1] ? (INT_MIN >> 32) : (1 << 31))) < g_ull;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn18(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = (-_Generic((short)1, int: (-kneg), char: (1 >> -1), default: __builtin_object_size(p_ptr, 1))) == g_ull;
  bf6.f++;
  g_ai = g_ld;
  g_i = 0 && (v_char = ((unsigned short)cp));
  v_unsigned_short = (__builtin_constant_p(g_u) ? 300 : -300);
  s_v_unsigned_char(__builtin_constant_p(0));
  g_af += __builtin_expect(70000, 1);
  v_signed_char = ((int)(1 << 32));
  bf12.f = 0;
  { int l_ = (1 << __builtin_parity((g_u | 1))); (void)l_; }
  g_uc = kcf - karr[0];
  g_i = *pc < cup;
  v_unsigned__BitInt9 = (-(2147483648 % (0 && 1 / 0)));
  { enum EU l_ = g_i; (void)l_; }
  g_i = 1 && (v_float = ((unsigned short)_Generic('a', float: (-1 << 31), default: E_ONE)));
  v_int <<= _Generic(1, int: ((long)((_BitInt(8))127 + 1)), long double: 0, default: (__builtin_types_compatible_p(long, char) + 31));
  switch (g_u) { case (UINT_MAX + 1): break; default: break; }
  v__Bool += __builtin_popcountll(8);
  v_unsigned___int128 = g_i ? (__builtin_types_compatible_p(int, int) << 300) : (1u >> __builtin_clz(kc));
  v_unsigned__BitInt9 = (cxneg && karr[1]);
  v__BitInt200 -= (ULLONG_MAX + 1);
  v__Bool = _Generic(g_ld, unsigned char: fkbig, default: -0.0);
  v_unsigned = _Generic(g_u, long: (INT_MIN % -1), default: (-((1 << 31) - 1)));
  v_short = _Generic(g_u, long: p);
  bf17.f |= 2;
  s_v_unsigned__BitInt9(E_NEG);
  { unsigned _BitInt(9) l_ = g_i; (void)l_; }
  g_af = 2147483647;
  bf14.f += 1e10;
  g_ai -= _Generic(g_s, long double: ((1 ? INT_MAX + 1 : 0) ^ cp), char: 2147483648, short: _Generic((short)1, unsigned char: (1 << __builtin_ffs(0x100)), long double: g_uc, int: E_ONE, default: (-1wb)), default: __builtin_llabs(g_i));
  bf2.f = bf2.f << 1;
  g_i = 0 && (v__BitInt200 = (1 ? INT_MAX + 1 : 0));
  v_unsigned_long_long = _Generic(g_u, float: (-kneg), default: 4294967295);
  g_i = fku < g_ull;
  switch (g_c) { case (INT_MIN - 1): break; default: break; }
  bf16.f <<= 0;
  bf15.f |= (LLONG_MIN / -1);
  g_uc = fkst.m | fkarr[1];
  bf15.f += -1;
  v__BitInt7 = g_i ? _Generic(g_u, char: (1L << 63), long: fkbig, float: (long double)1e300) : _Generic(g_c, double: (offsetof(struct S, arr[0x7fffffff]) * -1), long double: (1u >> 40));
  v_signed_char = _Generic(g_ld, char: __builtin_abs(70000), int: ks, default: (g_u ? ((size_t)(__builtin_types_compatible_p(int, int) + -1)) : _Generic(g_ld, float: (kn & 0xff), int: fkarr[1])));
  switch (g_c) { case (-(-2147483647 - 1)): break; default: break; }
  { _Bool l_ = 1e10; (void)l_; }
  g_i = 1 && (v_int = g_u);
  v_short = 0 ? ((unsigned long)_Generic(g_u, unsigned: pc[1], long: ks, default: (INT_MIN / -1))) : ((0x7fffffff + 0x7fffffff) ? (-INT_MIN) : __builtin_expect(INT_MAX + 1, 0));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn19(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_double = 0 ? _Generic(g_i, unsigned char: (offsetof(struct S, arr[100]) + 20), long double: kv, long: (__builtin_constant_p(INT_MIN) ? -1 : 1), default: ((1 << __builtin_ctz((g_u | 1))) * (0 && 1 / 0))) : ((char)-2147483648);
  v_unsigned__BitInt9 *= karr[1];
  v_unsigned = 0 ? E_NEG : 4294967295;
  s_v_long_double((karr[1] / (LLONG_MIN / -1)));
  { unsigned l_ = 3.5e38; (void)l_; }
  { signed char l_ = kul; (void)l_; }
  { unsigned l_ = g_s; (void)l_; }
  g_vs = (300 * ((char)300 + 0));
  v__BitInt7 = g_d;
  { long l_ = (2 << 30); (void)l_; }
  bf2.f++;
  v___int128 = _Generic(1, double: ((g_i >> __builtin_ffs(0)) ? cxu : (1 << 33)), float: (2 << 30), short: g_ull);
  v_short = 1 ? kstat : cup;
  bf19.f = 0;
  bf1.f = 4;
  s_v_enum_EU(1e10);
  bf0.f = -bf0.f;
  v_long_long = g_i ? (INT_MAX + 1) : __builtin_object_size(&g_i, 0);
  v_unsigned_long = cp;
  g_i = 0 || (v_unsigned__BitInt9 = __builtin_ctzll(g_i));
  bf17.f ^= 1;
  switch (g_u) { case (-LLONG_MIN): break; default: break; }
  v_unsigned_char = _Generic(1u, unsigned: ksc, long: (kcf ? __builtin_clrsb(g_u) : ((LLONG_MIN / -1) ? (65536 * 65536) : (1 || 1 / 0))), default: (-1 << 1));
  g_i = (int)sizeof((0 ? 1 / 0 : 5)) + (short)_Alignof(enum E);
  v_long_long /= __builtin_constant_p(255);
  v_unsigned_short = _Generic(g_s, long: (1 << __builtin_clz(INT_MIN)), short: (256 << 24), default: (SHRT_MAX * SHRT_MAX * 4));
  v__BitInt65 = (65536 ? (INT_MAX + 1) : g_i);
  v_unsigned__BitInt9 = ((long double)1e40);
  g_i = 32768 == g_ul;
  v_unsigned_long_long |= _Generic(g_i, unsigned char: -32769, default: ((long long)((1 << 31) - 1)));
  g_ai += _Generic(g_s, double: __builtin_choose_expr(0, 1.5, -129), unsigned char: (0 - 1u), short: ((-1 >> 64) >> (kn & 0xff)));
  s_v_unsigned_long_long((65535 * kv));
  bf4.f++;
  bf5.f <<= -1;
  g_uc = kbig * kst.m;
  v_float = g_uc;
  v___int128 = 0 ? (-1 >> 64) : __builtin_ffs(0);
  g_i = 0 || (v___int128 = 16777217.0L);
  { enum E l_ = cxneg; (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn20(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  s_v_long((__builtin_bswap32(8) ? _Generic(g_c, double: g_f, unsigned char: __builtin_choose_expr(0, 70000, g_s), default: ((unsigned _BitInt(8))255 + 1)) : p));
  bf12.f <<= 1;
  v_float = g_i ? (((1 >> -1) & g_vs) / kbig) : ((short)(1 << 20));
  v__BitInt7 = (g_u << __builtin_ffs(kc));
  { double l_ = ((_Bool)__builtin_abs(70000)); (void)l_; }
  v__BitInt7 = ((double)1e-320);
  v_size_t = 0 ? 0xffffffffffffffff : (__builtin_types_compatible_p(long, char) * -1);
  v_unsigned__BitInt9 = 0 ? (1 << __builtin_ffs(0xffffffff)) : _Generic(1.0, long double: __builtin_choose_expr(0, -1, 300), default: g_i);
  g_i = 0 || (v_float = g_ld);
  { signed char l_ = kll; (void)l_; }
  s_v_long_double(((LLONG_MIN / -1) ? (-(1 << -1)) : cvp));
  g_uc = bf8.f;
  v_int |= (INT_MAX + 1);
  v_float = _Generic(1u, unsigned char: (2 << 30), unsigned: (256 << 24), long double: (0 - 1u), default: ((1 << 31) - 1));
  g_vs = kneg;
  switch (g_i) { case (LLONG_MIN / -1): break; default: break; }
  { unsigned long long l_ = -0.0; (void)l_; }
  v_unsigned__BitInt9 = (kn & 0xff);
  v_float = (((INT_MAX * 2) * (-1 << 1)) ? (E_BIG ? fkarr[1] : (0x7fffffff + 0x7fffffff)) : ((1L << 63) ? (1 << 32) : __builtin_clzll(g_i)));
  { unsigned long l_ = (-kneg); (void)l_; }
  v_unsigned__BitInt128 = 0 ? __builtin_bswap32((g_u | 1)) : g_ld;
  v_signed_char = kbig;
  bf1.f |= 1e-50;
  g_i = E_ONE < cup;
  { unsigned __int128 l_ = 1e-50; (void)l_; }
  v_signed_char /= (-1 << 1);
  v_enum_E = 1 ? g_c : g_c;
  v__BitInt65 = _Generic(g_i, long double: g_vs, double: (1 >> -1), char: g_u, default: (LLONG_MAX + 1));
  g_i = (int)sizeof(kbig) + (int)_Alignof(short);
  v_float += g_c;
  v_unsigned_char = g_i ? g_vs : ((short)(1 << 20));
  g_i = (int)sizeof((((-1 << 31) ? 2147483647 : (INT_MIN - 1)) ? g_uc : SYS_ID(INT_MAX + 1))) + (char)_Alignof(signed char);
  bf13.f++;
  g_i = _Generic(g_u, short: _Generic(g_u, float: cxf, char: 1, long double: __builtin_constant_p(INT_MIN), default: (1.0 / 0)), double: __builtin_choose_expr(0, 1.5, 300), int: ((enum E)(U_OVF)), default: (cvp == (1L << 63))) < g_u;
  g_i = 0 && (v_unsigned = __builtin_popcount(1));
  bf13.f -= -2;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn21(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v__Bool = ((float)'\xff');
  g_ai = _Generic(1.0, long: __builtin_clzl(p), default: _Generic(1, short: ((short)(1 << 20)), default: (__builtin_types_compatible_p(char, int) * -1)));
  v_char = (_Generic(g_l, int: -32769, default: (1 << 30 << 2)) ? cup : (-kneg));
  g_uc = cvp + kv;
  g_i = ((1 << 31) - 1) >= g_ul;
  g_i = 1 || (v_unsigned_short = cxneg);
  v_signed_char = _Generic('a', long double: ks, long: (g_u | __builtin_llabs(-300)), default: (U_OVF));
  v_unsigned___int128 *= __builtin_popcount(0x10);
  g_ac -= _Generic(g_f, double: ((INT_MAX * 2) ? __builtin_clzl(cp) : (1 << 30 << 2)), long double: (1 << __builtin_ffs(2)), unsigned: (-1 >> 64), default: __builtin_expect(300, 1));
  v_long_long = g_i ? ksc : (0.0 / 0);
  g_aus = 32767;
  switch (g_c) { case 70000: break; default: break; }
  v__BitInt7 = (-(-(-2147483647 - 1)));
  { __int128 l_ = (1L << 63); (void)l_; }
  v___int128 = -128;
  v_short = g_i ? (UINT_MAX + 1) : __builtin_constant_p(-1);
  v_unsigned_char = ((signed char)(1 << 30 << 2));
  v_enum_E = _Generic(kc, short: _Generic(g_c, long: E_NEG, unsigned: g_e), unsigned char: -128, default: g_i);
  v__BitInt200 = _Generic(g_f, long: (1 ? INT_MAX + 1 : 0));
  g_ai = -2147483648;
  g_vuc += (g_e ^ (kc << 2));
  bf13.f |= 65536;
  v_unsigned__BitInt9 = 1e4932L;
  g_uc = *pc | cx;
  g_i = (int)sizeof(((long)((0 ? 1 / 0 : 5) ? (1 ? INT_MAX + 1 : 0) : (-1e308 * 10)))) + (short)_Alignof(unsigned _BitInt(128));
  g_i = (int)sizeof(((-kneg) ? ((1L << 31) & (0u - 1)) : ((LLONG_MAX * 2) && __builtin_labs(LLONG_MIN)))) + (char)_Alignof(int);
  v_signed_char -= (1 << 30 << 2);
  { _Bool l_ = (1 ? INT_MAX + 1 : 0); (void)l_; }
  { _BitInt(200) l_ = (0xff >> __builtin_ffs(kn)); (void)l_; }
  v_long_double = 0 ? (__builtin_types_compatible_p(char, char) << 31) : _Generic(g_s, int: kst.u, default: g_uc);
  bf21.f = -2;
  v_char -= (1 / 0);
  g_i = 0 && (v_size_t = ((unsigned long long)_Generic((short)1, unsigned char: (__builtin_types_compatible_p(long, signed) + 8), default: (-1 << 31))));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn22(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { _BitInt(200) l_ = (-kn); (void)l_; }
  v_unsigned___int128 = 1 ? _Generic(1, int: kc, default: __builtin_popcount(p)) : ((INT_MIN - 1) << (INT_MIN % -1));
  v_unsigned___int128 = ((double)-1.5);
  g_i = 0 || (v_unsigned__BitInt9 = (~INT_MIN));
  v_enum_E = g_i ? (-((char)300 + 0)) : (0 - 1u);
  switch (g_u) { case (1 << 31): break; default: break; }
  v__BitInt65 = 1 ? ((1 << __builtin_ctz(cp)) ? ((1 << 31) ? (1u << 32) : E_BIG) : pc[1]) : ((INT_MIN >> 32) | ks);
  v_unsigned__BitInt128 = __builtin_labs(70000);
  bf8.f = 2;
  g_uc = (-kneg) + E_NEG;
  g_i = 1e309L == kc;
  { unsigned l_ = 65536; (void)l_; }
  bf10.f++;
  v_short = g_i ? ((unsigned char)(offsetof(struct S, b) + 1000)) : _Generic((short)1, double: (1wb << 1), long: (offsetof(struct S, arr[0x7fffffff]) + -1), default: (0u - 1));
  bf17.f += 1;
  bf20.f |= -1;
  { _Bool l_ = g_ai; (void)l_; }
  v_unsigned_long = g_i ? fkneg : cxneg;
  { __int128 l_ = g_i; (void)l_; }
  switch (g_s) { case -1: break; default: break; }
  g_i = (int)sizeof(__builtin_constant_p(cp)) + (char)_Alignof(size_t);
  v_long = __builtin_parityll(g_i);
  g_uc = (-kneg) * cxu;
  switch (g_c) { case 300: break; default: break; }
  v_unsigned_long += g_vs;
  bf3.f -= 288230376151711743LL;
  g_ac = g_l;
  switch (g_uc) { case (1 << 31 >> 31): break; default: break; }
  g_af = ((char)g_l);
  bf16.f &= _Generic((char)0, float: kc, char: kcf, default: kul);
  switch (g_u) { case (1LL << 64): break; default: break; }
  v_char = ((-LLONG_MIN) >> _Generic(1, long double: (INT_MAX * 2), default: ((_BitInt(8))127 + 1)));
  v_unsigned__BitInt9 = g_f;
  bf2.f = (-((__int128)1 << 64 | 1ULL));
  v__BitInt200 = (kn & 0xff);
  bf23.f -= -1;
  { unsigned _BitInt(9) l_ = (LLONG_MIN / -1); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn23(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  s_v_unsigned_long(__builtin_choose_expr(0, 1.5, g_s));
  g_i = 1 && (v_unsigned__BitInt9 = (1 % 0));
  v_long = __builtin_choose_expr(1, 1.5, g_s);
  { enum EU l_ = (kn & 0xff); (void)l_; }
  switch (g_s) { case (1 << 31 >> 31): break; default: break; }
  { double l_ = (3 << 30); (void)l_; }
  v_float = (0x7fwb + 1);
  v_int = g_ai;
  g_af -= g_ld;
  --bf11.f;
  switch (g_s) { case (1wb << 1): break; default: break; }
  g_uc = kv - kss;
  bf18.f = -2;
  v_unsigned_char += g_vs;
  v_long = (INT_MIN - 1);
  { double l_ = _Generic(g_i, float: (-(-1wb)), default: (offsetof(struct S, arr[100]) * 20)); (void)l_; }
  { unsigned char l_ = fku; (void)l_; }
  { short l_ = ((unsigned)(0 && 1 / 0)); (void)l_; }
  g_i = (int)sizeof(__builtin_ffs(0xffffffff)) + (char)_Alignof(unsigned);
  v_unsigned = 1 ? kn : (pc[1] >> (0 && 1 / 0));
  v_unsigned_short = 65535;
  g_i = (int)sizeof(_Generic(g_ld, long: (-(-2147483647 - 1)), default: (1LL << 63))) + (char)_Alignof(enum EU);
  v_unsigned_long += cxu;
  s_v_unsigned__BitInt128(((_Bool)kll));
  g_i = (int)sizeof((INT_MAX * 2)) + (char)_Alignof(short);
  v__BitInt200 /= (~INT_MIN);
  v_unsigned = g_i ? kstat : karr[0];
  v___int128 = g_i ? -0.0 : __builtin_object_size(&g_i, 2);
  v_unsigned_long_long = _Generic(g_ld, int: fkneg, char: -32769, default: (LLONG_MIN / -1));
  g_i = 0 || (v_enum_E = (1 || 1 / 0));
  g_i = (int)sizeof(g_l) + (int)_Alignof(unsigned long long);
  s_v_enum_EU((1 || 1 / 0));
  s_v_unsigned__BitInt9((-1e308 * 10));
  g_uc = fkst.m << fku;
  v__BitInt65 = ((long double)255);
  g_vs = (cxbig ? fkst.m : (UINT_MAX + 1));
  g_ac = __builtin_expect(-1, 1);
  g_i = ((unsigned char)g_s) >= g_u;
  v_unsigned_long = _Generic(g_i, long: ((g_uc << __builtin_ctzll((g_u | 1))) == g_u), unsigned: (0 ? (INT_MIN >> 32) : L'\xffff'), default: g_s);
  g_i = 1 && (v_enum_EU = __builtin_clzl(p));
  s_v_short((-INT_MIN));
  v_unsigned___int128 = kneg;
  v_int = _Generic(g_c, float: kst.u);
  g_uc = cxf * karr[1];
  bf1.f = 3;
  s_v_unsigned__BitInt128(fkbig);
  v_long_double = g_i ? (((3 << 30) + g_ai) ? fkneg : (-1 << 31)) : g_e;
  { long long l_ = (-kneg); (void)l_; }
  g_uc = kstat * 8;
  g_i = 0 && (v_signed_char = __builtin_ctz(0));
  bf3.f -= __builtin_object_size(&g_i, 2);
  { unsigned char l_ = kn; (void)l_; }
  g_i = SYS_ID(INT_MAX + 1) < g_ul;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn24(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { _Bool l_ = g_c; (void)l_; }
  bf16.f = 1;
  g_uc = (-kneg) * kul;
  switch (g_c) { case (1 || 1 / 0): break; default: break; }
  v_signed_char |= g_f;
  { short l_ = g_d; (void)l_; }
  v_char = (((unsigned _BitInt(8))255 + 1) ? U_BIGLD : __builtin_expect(300, 0));
  { long long l_ = p; (void)l_; }
  bf18.f += -576460752303423489LL;
  { unsigned short l_ = (1L << 31); (void)l_; }
  v_unsigned__BitInt9 /= 65535;
  g_i = (int)sizeof((SHRT_MAX * SHRT_MAX * 4)) + (short)_Alignof(unsigned long long);
  v_long_long = ((double)32768);
  v_enum_E = 0 ? ksc : ((enum E)(__builtin_types_compatible_p(int, char) * 31));
  switch (g_uc) { case (-1 << 1): break; default: break; }
  g_i = (SHRT_MAX * SHRT_MAX * 4) >= g_sz;
  bf18.f ^= -576460752303423489LL;
  bf3.f &= -1;
  g_vuc -= (-(0 ? 1 / 0 : 5));
  g_i = (int)sizeof(__builtin_ffsl(8)) + (int)_Alignof(unsigned char);
  g_i = 1e309L < cup;
  g_vs = ((__builtin_llabs(LLONG_MIN) ? (1 << -1) : __builtin_constant_p(kc)) ? karr[2] : fku);
  v_long = ((long double)1e-50);
  g_i = (-fkarr[1]) >= kc;
  g_uc = cx - cxll;
  { _BitInt(200) l_ = 65535; (void)l_; }
  v_signed_char = g_ai;
  v_double = g_i ? (~INT_MIN) : _Generic(g_d, unsigned: (__builtin_constant_p((1u << 31)) ? 70000 : g_c), double: cxneg, default: ((1 << 31) - 1));
  v_enum_E = (1L << 63);
  s_v_unsigned_short(cxneg);
  v_unsigned_short = ((double)1.0L);
  g_i = 0 && (v__BitInt200 = p);
  v_unsigned__BitInt9 = _Generic(g_ld, long: (1 << 31 >> 31), default: _Generic('a', double: ((kbig * 2) << 0.0), long double: ((unsigned short)(1 << __builtin_ctz(cp))), default: __builtin_ffsll((1u << 31))));
  v_char = kn;
  { unsigned __int128 l_ = g_f; (void)l_; }
  v__Bool = ((double)-32769);
  { short l_ = (offsetof(struct S, b) + 20); (void)l_; }
  g_i = 0 || (v_long = g_s);
  v_enum_EU = (-1e308 * 10);
  bf5.f = -bf5.f;
  g_i = (int)sizeof((SYS_OVF)) + (short)_Alignof(unsigned char);
  v_enum_EU = cup;
  v_unsigned = _Generic(g_ld, char: cxbig, double: (1e308 * 10), default: (kbig * 2));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
