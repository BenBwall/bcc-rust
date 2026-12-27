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
void s_v__Float16(_Float16); extern _Float16 v__Float16;
struct BF0 { unsigned char f : 8; int pad; } bf0;
struct BF1 { __int128 f : 91; int pad; } bf1;
struct BF2 { enum EU f : 4; int pad; } bf2;
struct BF3 { enum EU f : 2; int pad; } bf3;
struct BF4 { unsigned __int128 f : 107; int pad; } bf4;
struct BF5 { long long f : 64; int pad; } bf5;
struct BF6 { unsigned long long f : 63; int pad; } bf6;
struct BF7 { short f : 1; int pad; } bf7;
struct BF8 { __int128 f : 94; int pad; } bf8;
struct BF9 { _BitInt(12) f : 2; int pad; } bf9;
struct BF10 { unsigned __int128 f : 65; int pad; } bf10;
struct BF11 { unsigned long long f : 18; int pad; } bf11;
struct BF12 { int f : 5; int pad; } bf12;
struct BF13 { unsigned _BitInt(200) f : 184; int pad; } bf13;
struct BF14 { unsigned _BitInt(200) f : 16; int pad; } bf14;
struct BF15 { short f : 16; int pad; } bf15;
struct BF16 { unsigned __int128 f : 50; int pad; } bf16;
struct BF17 { enum E f : 1; int pad; } bf17;
struct BF18 { unsigned long long f : 63; int pad; } bf18;
struct BF19 { unsigned _BitInt(200) f : 129; int pad; } bf19;
struct BF20 { __int128 f : 97; int pad; } bf20;
struct BF21 { unsigned short f : 2; int pad; } bf21;
struct BF22 { signed char f : 1; int pad; } bf22;
struct BF23 { unsigned __int128 f : 2; int pad; } bf23;
enum { FE70 = (int)(LLONG_MAX * 2) };
static int fs71 = 0 && ((offsetof(struct S, c) << -1));
static unsigned _BitInt(9) fs72 = ((short)(1 << 20));
static int fs73[2] = { 1, (1 >> -1) };
static int fs74 = 0 && (65535);
static enum E fs75[2] = { 1, (1.0 / 0) };
static int fs76 = 0 && (((char)300 + 0));
enum { FE77 = (int)(1LL << 64) };
static int fs78 = 0 && ((1 << 32));
static _BitInt(7) fs79 = (3 << 30);
static int fs80 = 0 && ((INT_MIN * -1));
static enum EU fs81 = 0 ? (-LLONG_MIN) : 1;
static unsigned char fs82 = (INT_MIN / -1);
static _Bool fs83 = 0 ? 2147483647 : 1;
static enum E fs84 = 1 ? 0 : (256 << 24);
enum { FE85 = (int)(0.0 / 0) };
static int fs86 = 0 && ((0.0 / 0));
static short fs87 = 0 ? (65536 * 65536) : 1;
static __int128 fs88 = (SYS_OVF);
static size_t fs89 = (1 << 31);
static __int128 fs90 = 0 ? __builtin_abs(LLONG_MIN) : 1;
static unsigned _BitInt(128) fs91 = 1 ? 0 : (INT_MIN - 1);
static enum E fs92 = 1 ? 0 : (INT_MIN * -1);
static double fs93 = (0 ? 1 / 0 : 5);
static long long fs94 = (1LL << 63);
static _BitInt(200) fs95 = (0.0 / 0);
static int fs96 = 0 && ((-1e308 * 10));
static unsigned _BitInt(128) fs97 = 0 ? (INT_MIN >> 32) : 1;
static enum E fs98 = 0 ? ((int)(-__builtin_object_size(g_arr, 2))) : 1;
static _Bool fs99 = 0 ? (1L << 31) : 1;
static size_t fs100 = (INT_MAX + 1);
static int fs101 = 0 && (SYS_ID(INT_MAX + 1));
static unsigned _BitInt(128) fs102 = 1 ? 0 : (U_OVF);
static __int128 fs103 = U_BIGLD;
static unsigned __int128 fs104 = 0 ? (INT_MIN * -1) : 1;
static double fs105[2] = { 1, __builtin_ctz(1) };
enum { FE106 = (int)-128 };
static unsigned short fs107 = 0 ? -0.0 : 1;
static _BitInt(7) fs108 = 1 ? 0 : (1LL << 64);
static enum EU fs109[2] = { 1, ((enum E)((255 << 24) | (1u << 32))) };
static int fs110 = 0 && (((1 << 31) - 1));
enum { FE111 = (int)fk };
static unsigned fs112[2] = { 1, (-1wb) };
static _BitInt(200) fs113 = 0 ? (0 - 1u) : 1;
static double fs114 = 0 ? ((char)300 + 0) : 1;
static short fs115 = 1 ? 0 : (-1 << 1);
static long double fs116 = 0xffffffffffffffff;
static int fs117 = 0 && ((1 << 31));
static enum EU fs118 = (UINT_MAX + 1);
static long double fs119 = 1 ? 0 : (1 << 31 >> 31);
static _Float16 fs120[2] = { 1, (1 >> -1) };
static unsigned long fs121 = 0 ? (((1 << 30 << 2) | (INT_MIN >> 32)) & g_e) : 1;
static unsigned short fs122[2] = { 1, (0 ? 1 / 0 : 5) };
static unsigned short fs123 = 0 ? fkarr[1] : 1;
static _BitInt(65) fs124 = (INT_MIN % -1);
static unsigned fs125[2] = { 1, (1 || 1 / 0) };
static enum E fs126 = 0 ? (__builtin_ctz(0u) < (0.0 / 0)) : 1;
enum { FE127 = (int)(INT_MAX * 2) };
static float fs128 = (INT_MIN >> 32);
static unsigned _BitInt(128) fs129[2] = { 1, (INT_MIN % -1) };
static unsigned __int128 fs130 = 1 ? 0 : 16777217.0L;
static signed char fs131 = 0 ? SYS_BIGLD : 1;
static size_t fs132 = (0u - 1);
static long fs133 = 0 ? (0 - 1u) : 1;
static int fs134 = 0 && (g_e);
static _BitInt(200) fs135 = 1 ? 0 : __builtin_abs(70000);
static unsigned short fs136[2] = { 1, (0u - 1) };
static _Float16 fs137 = (0 && 1 / 0);
static size_t fs138[2] = { 1, fkbig };
static _Float16 fs139 = 1 ? 0 : (LLONG_MAX * 2);
static double fs140[2] = { 1, (1 || 1 / 0) };
static long long fs141 = ((long long)(LLONG_MAX + 1));
static char fs142 = (1u << 32);
static size_t fs143 = 0 ? (SYS_ID(INT_MAX + 1) * (0x7fwb + 1)) : 1;
static int fs144 = 0 ? ((1 << 31) - 1) : 1;
static enum EU fs145 = 0 ? (1 / 0) : 1;
static int fs146 = 0 && ((INT_MIN % -1));
static int fs147 = 0 && (((_BitInt(8))127 + 1));
static unsigned long fs148 = 1 ? 0 : ((1 << 31) - 1);
static int fs149 = 1 ? 0 : (0 && 1 / 0);
static unsigned long long fs150 = (-LLONG_MIN);
static int fs151 = 0 && (((short)(1 << 20)));
static _BitInt(7) fs152 = 1 ? 0 : (1 << 33);
void fn1(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { _Bool l_ = g_uc; (void)l_; }
  g_vs = (-1wb);
  v_unsigned_short = ((0 ? 1 / 0 : 5) ^ kv);
  g_i = (int)sizeof(_Generic(g_ld, double: _Generic(g_ld, double: (1 ? INT_MAX + 1 : 0), int: (LLONG_MIN / -1), default: __builtin_ffsll(3)), default: cxbig)) + (int)_Alignof(_Bool);
  v_unsigned___int128 = 1 ? (__builtin_types_compatible_p(int, char) - 31) : __builtin_ffs(0x10);
  bf1.f <<= cx;
  s_v_enum_E((-kv));
  v_unsigned_char = E_NEG;
  bf11.f = 1;
  { unsigned short l_ = cxneg; (void)l_; }
  v_unsigned_long = (1u >> __builtin_ffs((1u << 31)));
  { unsigned long l_ = ksc; (void)l_; }
  g_i = 1 && (v_enum_EU = ((__builtin_types_compatible_p(long, int) << 8) - _Generic(kc, short: g_c, long double: (INT_MIN - 1), float: (1 << __builtin_ctz(0)), default: (-1wb))));
  { char l_ = g_e; (void)l_; }
  v_unsigned_char = _Generic(g_ld, char: ((p | (offsetof(struct S, arr[0x7fffffff]) * -1)) & __builtin_expect(300, 0)), default: (1 >> -1));
  v__BitInt7 |= (g_ull ? (g_ull << __builtin_ctz(0xffffffff)) : (0u - 1));
  bf7.f++;
  bf7.f &= 0;
  { unsigned l_ = (3 << 30); (void)l_; }
  { _Bool l_ = (((-1 << 1) || -128) || g_u); (void)l_; }
  bf16.f = 1125899906842624LL;
  bf16.f *= 1125899906842624LL;
  g_i = (int)sizeof(((unsigned long long)kul)) + (int)_Alignof(short);
  g_ai += (UINT_MAX + 1);
  v_float = cup;
  v__Bool = 1e40;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn2(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  s_v__BitInt7(g_vs);
  v_int = 0 ? ((g_s << (__builtin_types_compatible_p(char, signed) + -1)) ? (1 % 0) : (1 << -1)) : g_u;
  v__Float16 = _Generic(g_u, unsigned char: _Generic(g_c, long: 255, default: fkst.m), char: ((kbig * 2) ? kstat : (-1 << 31)), default: cx);
  g_uc = karr[0] & fkst.m;
  v__BitInt200 = ((enum E)cvp);
  { signed char l_ = g_l; (void)l_; }
  g_i = 0 || (v__BitInt65 = _Generic(1u, long: ((1 << 31 >> 31) * cp), double: (kn & 0xff), default: _Generic('a', double: g_vs, default: -2147483648)));
  v_int /= ((enum E)(g_d * (ULLONG_MAX + 1)));
  g_uc = kv - fkneg;
  g_i = 0 && (v_int = cxbig);
  v_int /= (1 / 0);
  v_long_long |= (-__builtin_expect(300, 0));
  v_unsigned_short *= cvp;
  v_long_double = g_i ? 1e4932L : (0x7fwb + 1);
  { long long l_ = (INT_MIN % -1); (void)l_; }
  s_v_unsigned__BitInt128((1LL << 64));
  v_char *= (1 << __builtin_ffs(p));
  g_i = bf23.f < 1;
  v_unsigned_long_long *= ((unsigned long)kv);
  v_unsigned_long = 1 ? (_Generic(g_i, int: __builtin_clz(1), short: ((char)300 + 0), default: kst.u) & _Generic((char)0, char: (1 >> -1), unsigned char: (2 << 30), float: 1e30L, default: (-1e308 * 10))) : ((short)(1 << 20));
  g_b = bf16.f == -562949953421313LL;
  switch (g_uc) { case (1 % 0): break; default: break; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn3(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { unsigned _BitInt(9) l_ = (1 << 31); (void)l_; }
  { _BitInt(65) l_ = __builtin_choose_expr(0, 70000, g_s); (void)l_; }
  bf5.f -= cp;
  g_i = 1 && (v_unsigned__BitInt9 = cp);
  v_signed_char = ((double)U_BIGLD);
  v_unsigned___int128 = 1 ? __builtin_clrsb(~0) : (0 ? 1 / 0 : 5);
  switch (g_i) { case ((char)300 + 0): break; default: break; }
  g_i = 1 && (v_long_double = -129);
  switch (g_uc) { case (1 << 31 >> 31): break; default: break; }
  v_long_long = _Generic(g_d, int: 2147483647, long: _Generic(1u, float: (g_uc >> kneg), default: kss));
  v_double = 1 ? g_d : (-1 << 1);
  bf15.f = -2;
  g_i = 0 && (v_int = g_u);
  v__BitInt7 = ((double)-32769);
  v_unsigned_long_long = g_i ? (0u - 1) : (-(1L << 63));
  { unsigned char l_ = g_d; (void)l_; }
  g_uc = cvp >> fkbig;
  v_unsigned__BitInt128 = g_i ? fkbig : (1 << __builtin_clz(0x80000000));
  { unsigned __int128 l_ = E_NEG; (void)l_; }
  g_i = (int)sizeof(g_l) + (int)_Alignof(unsigned _BitInt(128));
  s_v_long_long(karr[1]);
  g_af -= (g_i >> __builtin_ctzll(255));
  g_vs -= (__builtin_types_compatible_p(int, unsigned) - 32);
  { unsigned short l_ = (offsetof(struct S, c) * -1); (void)l_; }
  { _BitInt(7) l_ = kstat; (void)l_; }
  { _Bool l_ = cxbig; (void)l_; }
  g_vs = __builtin_expect(-1, 1);
  g_uc = kst.m - kst.u;
  g_i = (int)sizeof((ksc * __builtin_clz(0))) + (int)_Alignof(_Float16);
  switch (g_u) { case (1wb << 1): break; default: break; }
  v_double = (1.0 / 0);
  v__Float16 = 1 ? _Generic(g_s, long double: __builtin_ctzl(cp), default: __builtin_expect(0x1ff, 0)) : (-__builtin_ffs(1));
  g_uc = karr[1] >> fkarr[1];
  g_i = (int)sizeof((LLONG_MAX * 2)) + (char)_Alignof(unsigned);
  v___int128 = _Generic((char)0, int: (-__builtin_object_size(g_arr, 3)), default: __builtin_constant_p(0));
  bf2.f *= 2;
  s_v_float(0.0);
  { _Bool l_ = 0xffffffffffffffff; (void)l_; }
  v_enum_E = __builtin_parity(g_u);
  g_i = 0 && (v_unsigned__BitInt9 = 4294967295);
  v_unsigned = 255;
  g_i = 1e40 == p;
  g_uc = cxf + karr[1];
  switch (g_i) { case ((1 << 31) - 1): break; default: break; }
  v_unsigned___int128 -= _Generic('a', double: __builtin_ctzl(1), unsigned: 2147483648, default: (1 << 31 >> 31));
  g_i = __builtin_constant_p(8) >= cup;
  g_uc = fkst.m | kstat;
  v__Float16 = L'\xffff';
  switch (g_uc) { case (255 << 24): break; default: break; }
  { enum E l_ = cp; (void)l_; }
  g_af = __builtin_bswap32((1u << 31));
  v_unsigned = __builtin_bswap64(1);
  v__BitInt200 = g_i ? (1 << __builtin_ffs(1)) : E_BIG;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn4(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_unsigned_short = 1 ? cxneg : ((-(-2147483647 - 1)) | g_ld);
  g_i = 1 && (v__BitInt200 = E_NEG);
  v__Float16 = (-1e308 * 10);
  g_i = 0 && (v_long_double = (kst.u ? kss : cup));
  v_short = g_i;
  { long l_ = (1u >> 40); (void)l_; }
  v___int128 = _Generic(g_s, unsigned: ((1 ? INT_MAX + 1 : 0) || ((1 / 0) && E_NEG)), char: (-(__builtin_constant_p(1) ? 255 : g_c)), default: cvp);
  v_unsigned_char /= cxbig;
  v_enum_EU -= _Generic(g_ld, char: cxneg, float: fku, unsigned char: 1e309L, default: ((256 << 24) >> (INT_MAX + 1)));
  v__Bool -= (-(INT_MIN - 1));
  v_int = ((float)1e309L);
  switch (g_uc) { case (1u << 32): break; default: break; }
  bf13.f <<= -12259964326927110866866776217202473468949912977468817409wb;
  g_i = (int)sizeof((kc + 1)) + (short)_Alignof(unsigned short);
  v_unsigned_char = ((float)-1);
  { _BitInt(7) l_ = (1 << __builtin_popcount(255)); (void)l_; }
  v_unsigned__BitInt128 = __builtin_parity(kn);
  v_unsigned_long = (__builtin_constant_p(p) ? 300 : -300);
  v_long_long = g_i ? cp : 300;
  g_af -= (_Generic((char)0, long: (-1 >> 64), short: ((unsigned _BitInt(8))255 + 1), default: kll) < (INT_MIN * -1));
  bf18.f = 4611686018427387904LL;
  v_unsigned___int128 = g_i ? (fkst.m & 0x1p64L) : ((1 << 33) ? __builtin_bswap64(kn) : karr[1]);
  v_float += 2147483647;
  s_v_unsigned___int128(((_BitInt(8))127 + 1));
  g_i = 0 && (v_long = g_uc);
  v_unsigned_char = _Generic(g_f, short: (1 << __builtin_ffs(-1)), char: ((_BitInt(8))127 + 1), default: g_uc);
  g_i = 0 || (v__Bool = (-1wb));
  v__BitInt65 = _Generic(0L, unsigned: __builtin_ctzl(p), int: (__builtin_types_compatible_p(int, signed) + 32), default: (offsetof(struct S, a) << 1));
  bf12.f++;
  g_i = 0 && (v_double = cxf);
  bf7.f -= -2;
  bf17.f ^= ((int)g_f);
  g_uc = fkbig & cxbig;
  g_i = cxf < g_u;
  bf10.f ^= ((__int128)1 << 64 | 18446744073709551615ULL);
  v_long = _Generic(g_u, short: (offsetof(struct S, arr[100]) << -1), default: __builtin_llabs(-300));
  g_i = 1 && (v_float = 0.0);
  v_unsigned_long |= (((1 << 31 >> 31) || __builtin_constant_p(0)) * kul);
  g_i = (int)sizeof(_Generic(1u, unsigned char: __builtin_object_size(g_p, 1), double: (-2147483648 && fkarr[1]), int: __builtin_constant_p(0xffffffff), default: (-ksc))) + (short)_Alignof(float);
  bf23.f += fku;
  v_double = ((unsigned long)((1 << __builtin_ffs(0x80)) ? fku : (1u << 32)));
  s_v__Bool(g_s);
  v_long = __builtin_bswap32(2);
  g_aus -= pc[1];
  v_short = _Generic(g_i, unsigned: (offsetof(struct S, arr[100]) + -1), char: (0u - 1), default: fkst.m);
  g_af = (kn & 0xff);
  bf14.f |= -32769;
  v_float = g_d;
  g_i = ((size_t)(kn & 0xff)) >= g_ull;
  v__BitInt200 = _Generic(g_u, short: pc[1], float: cxneg, default: __builtin_ffs(0x10));
  { unsigned _BitInt(9) l_ = ((0u - 1) + (-(__builtin_constant_p(~0) ? 255 : -300))); (void)l_; }
  { unsigned _BitInt(128) l_ = (~INT_MIN); (void)l_; }
  v__BitInt65 = 0 ? L'\xffff' : ((-1 >> 64) << (LLONG_MIN / -1));
  { enum E l_ = ((INT_MIN - 1) ? (2 << 30) : kc); (void)l_; }
  s_v__Float16(((-129 ? (0.0 / 0) : (1 << 31 >> 31)) | fkneg));
  v_short = (_Generic('a', long: 1.5, unsigned char: (-1 >> 64), float: 16777217.0L, default: (1 << 32)) ? (1 << 33) : ((1 << __builtin_popcount(0xffffffff)) / (1 << 31)));
  s_v_size_t((__builtin_constant_p(1) ? 70000 : 1));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn5(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  switch (g_u) { case (1u << 32): break; default: break; }
  bf13.f += (256 << 24);
  g_i = 0 || (v_unsigned_char = __builtin_parity(INT_MIN));
  bf12.f = ~bf12.f;
  v_short = g_i ? _Generic(g_ld, double: __builtin_constant_p(g_i), default: -32769) : g_uc;
  v_char = _Generic(kc, unsigned char: g_f, default: karr[0]);
  v___int128 = g_i ? (-(-1 << 31)) : ((0x7fwb + 1) ? (__builtin_types_compatible_p(long, int) - 300) : (UINT_MAX + 1));
  bf12.f = ~bf12.f;
  g_b = bf2.f == 7;
  bf22.f |= __builtin_object_size(&g_i, 1);
  g_vs += __builtin_bswap16(g_u);
  { signed char l_ = 32768; (void)l_; }
  { unsigned l_ = (__builtin_constant_p(0x100) ? 70000 : g_c); (void)l_; }
  g_uc = cx << *pc;
  { unsigned _BitInt(128) l_ = 2147483647; (void)l_; }
  v_unsigned_long_long = ((long double)-128);
  v___int128 = __builtin_expect(INT_MAX + 1, 1);
  v_float = g_i ? 1e4000L : E_ONE;
  v_char = ((double)4294967295);
  v_unsigned = g_i ? __builtin_ctzl(0x100) : (-1 >> 64);
  bf21.f = -2;
  switch (g_s) { case (1 >> -1): break; default: break; }
  s_v_enum_E(1e309L);
  { long double l_ = karr[0]; (void)l_; }
  v_unsigned___int128 = ((float)0xffffffffffffffff);
  g_vuc -= (__builtin_expect(g_i, 0) ? (g_i ? (UINT_MAX + 1) : (0.0 / 0)) : karr[1]);
  g_i = __builtin_ffs(0) == kc;
  s_v__BitInt200((1LL << 64));
  v_signed_char = g_i ? (INT_MIN - 1) : ((long)__builtin_labs(g_i));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn6(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = 1 || (v_long_double = (INT_MAX + 1));
  v_enum_EU = (-1wb);
  s_v_unsigned__BitInt9((1 << 30 << 2));
  switch (g_c) { case (INT_MAX + 1): break; default: break; }
  g_i = (int)sizeof(_Generic(g_d, unsigned: __builtin_choose_expr(1, 300, -129))) + (int)_Alignof(unsigned long);
  s_v_unsigned_long_long(fk);
  bf6.f = ((__int128)0 << 64 | 9223372036854775808ULL);
  v_float = 1e4000L;
  v__Float16 += (1 << __builtin_ctz((g_u | 1)));
  switch (g_s) { case 70000: break; default: break; }
  v__Bool -= ((_BitInt(8))127 + 1);
  g_i = 65535 >= kc;
  switch (g_i) { case (1 << 31): break; default: break; }
  v_enum_EU *= (((-INT_MIN) ? (__builtin_constant_p(kn) ? 70000 : -300) : (U_OVF)) || 32768);
  bf6.f = ~bf6.f;
  bf14.f += ((-INT_MIN) && __builtin_choose_expr(0, 1.5, 300));
  s_v___int128((((unsigned short)(1 << 31)) ? kul : (LLONG_MAX + 1)));
  v__BitInt200 = ((long double)32768);
  v_int = ((1L << 31) ? ((unsigned)(kn & 0xff)) : ((unsigned)(__builtin_types_compatible_p(int, signed) + 31)));
  v___int128 = (-INT_MIN);
  g_i = 0 || (v__Bool = __builtin_constant_p(cp));
  g_i = (int)sizeof(cxu) + (char)_Alignof(unsigned short);
  g_aus += cp;
  v_unsigned_long = g_i ? kul : (__builtin_object_size(g_p, 3) == (1.0 / 0));
  switch (g_uc) { case (INT_MIN - 1): break; default: break; }
  g_uc = (kc << 2) & kn;
  g_af += (-kneg);
  switch (g_s) { case (1 << -1): break; default: break; }
  bf1.f <<= ((__int128)67108864 << 64 | 0ULL);
  bf6.f = 4611686018427387904LL;
  bf11.f = __builtin_choose_expr(1, g_i, -129);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn7(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_aus = (1 << __builtin_ctz(cp));
  g_i = (int)sizeof(g_e) + (char)_Alignof(long long);
  v__BitInt200 = ((double)-1);
  bf1.f -= 1;
  v__BitInt7 -= (1 << 32);
  { enum EU l_ = kcf; (void)l_; }
  v_size_t = (__builtin_types_compatible_p(long, signed) << 300);
  v_unsigned__BitInt9 *= (kbig * 2);
  g_uc = cxf & kss;
  { unsigned long l_ = g_u; (void)l_; }
  v_float = ((double)1e39L);
  v_unsigned_long = g_ld;
  v_long |= E_BIG;
  g_ai = g_e;
  switch (g_i) { case (SYS_OVF): break; default: break; }
  v_unsigned_long = g_i ? E_NEG : kul;
  v___int128 = (g_uc == g_ull);
  s_v__BitInt200(fk);
  bf18.f = -bf18.f;
  s_v__BitInt7((kul | (-1 >> 64)));
  v_char = E_NEG;
  bf12.f = 0;
  v_enum_EU = (g_uc >> __builtin_popcount(kn));
  v_enum_E = g_i ? ((int)_Generic(g_c, char: __builtin_abs(g_i), default: g_ull)) : (1 / 0);
  v___int128 = _Generic((char)0, long: (1 << __builtin_parity(0xffffffff)), float: ((unsigned short)(0u - 1)), double: (-__builtin_object_size(p_ptr, 2)), default: 65535);
  switch (g_u) { case (SYS_OVF): break; default: break; }
  v___int128 = -1;
  v_long_long |= E_ONE;
  g_uc = ksc + 300;
  g_uc = kst.u + E_NEG;
  bf9.f *= -2;
  v_unsigned__BitInt9 = (kc << 2);
  bf23.f = -1;
  g_i = 1 && (v_unsigned_long = (1 << 30 << 2));
  g_uc = E_ONE & ks;
  { double l_ = cxneg; (void)l_; }
  v_signed_char = g_i ? (__builtin_llabs(70000) % (__builtin_types_compatible_p(int, unsigned) - 8)) : (1 || 1 / 0);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn8(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { _BitInt(7) l_ = karr[0]; (void)l_; }
  { unsigned _BitInt(9) l_ = (-(karr[0] ? (1LL << 64) : kv)); (void)l_; }
  { long long l_ = cxu; (void)l_; }
  v_unsigned___int128 = 1 ? -1 : (g_f && fkarr[1]);
  { float l_ = _Generic(g_d, double: (0u - 1), long: __builtin_labs(g_i), default: g_d); (void)l_; }
  v_unsigned = __builtin_constant_p(255);
  v_double += g_uc;
  --bf19.f;
  g_i = (int)sizeof((long double)1e300) + (int)_Alignof(long);
  v_size_t = _Generic(g_l, char: kstat, default: ((1u >> 40) || (2147483647 + (INT_MAX + 1))));
  { enum E l_ = _Generic(0L, double: (__builtin_choose_expr(0, 300, -129) & (~INT_MIN))); (void)l_; }
  g_i = 0 && (v__Bool = (1e309L ? ksc : (-g_c)));
  bf1.f -= ((__int128)67108864 << 64 | 0ULL);
  g_af -= (__builtin_ctzl(8) * _Generic(1.0, double: ((unsigned _BitInt(8))255 + 1), int: (1 >> -1), char: 1e-50, default: 16777217.0L));
  v_double = ((double)1e40);
  v__BitInt7 = __builtin_popcountll(255);
  v_double = ((float)1e30L);
  g_uc = pc[1] - kst.u;
  bf15.f = 32767;
  g_i = (int)sizeof((__builtin_types_compatible_p(char, signed) * -1)) + (int)_Alignof(long);
  switch (g_uc) { case (INT_MIN / -1): break; default: break; }
  { long double l_ = kn; (void)l_; }
  v__BitInt7 = _Generic('a', float: (1 << __builtin_popcount((g_u | 1))), short: cup, long double: (__builtin_constant_p(8) * (offsetof(struct S, arr[0x7fffffff]) * 20)), default: E_NEG);
  g_uc = fkst.m | 8;
  g_uc = fku * ks;
  v_long = _Generic(g_i, char: (karr[1] ? g_ld : _Generic(kc, long double: cxbig, short: __builtin_constant_p(~0), default: cxu)), double: __builtin_choose_expr(1, 70000, 1e10), default: kss);
  v_signed_char -= 1e-320;
  v_long_long = (LLONG_MAX + 1);
  { __int128 l_ = (~INT_MIN); (void)l_; }
  v_double = (255 << 24);
  bf20.f -= (g_vs == ((unsigned _BitInt(8))255 + 1));
  switch (g_s) { case (2 << 30): break; default: break; }
  v_enum_E = g_i ? cup : fkneg;
  g_uc = fk - kss;
  v__Bool = g_i ? ((SYS_ID(INT_MAX + 1) >> 128) ? kst.u : (1 << 33)) : ((unsigned _BitInt(8))255 + 1);
  v_unsigned__BitInt9 = karr[2];
  bf2.f &= -2;
  v_enum_EU = 1 ? kneg : kss;
  g_uc = (kbig * 2) << cx;
  g_af = __builtin_expect(300, 0);
  g_uc = kcf - cxu;
  bf8.f *= ((__int128)536870911 << 64 | 18446744073709551615ULL);
  v_unsigned_short |= (kc ^ E_ONE);
  g_uc = cxll * cup;
  bf14.f = 65536;
  v__BitInt65 = 0x1p128L;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn9(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_float += ((short)(1 << 20));
  v_double = 1 ? __builtin_ffs(0) : (-1 << 31);
  { unsigned short l_ = 1.5; (void)l_; }
  bf16.f *= -562949953421313LL;
  bf19.f <<= 1;
  v_long_double = 1 ? ((_Bool)U_BIGLD) : (-1wb);
  g_i = 0 && (v_enum_E = __builtin_ctz(0u));
  v__BitInt7 = g_i ? (2 << 30) : (__builtin_expect(70000, 1) - fkneg);
  bf8.f = (-((__int128)536870912 << 64 | 0ULL));
  { enum EU l_ = 1e10; (void)l_; }
  v_float = ((float)2147483647);
  g_uc = kstat * E_BIG;
  bf8.f &= ((__int128)1073741823 << 64 | 18446744073709551615ULL);
  g_i = 1 || (v_long_double = 256);
  v_float = g_i ? (1.0 / 0) : E_NEG;
  v__BitInt7 = 1e40;
  bf20.f |= 1;
  v__Bool = ((double)255);
  v_double = _Generic(kc, unsigned: (-(1 << 32)), default: (kc << 2));
  switch (g_u) { case SYS_ID(INT_MAX + 1): break; default: break; }
  g_i = __builtin_clz(0x100) < g_ul;
  g_uc = fku << cp;
  g_i = (int)sizeof(kbig) + (int)_Alignof(__int128);
  { double l_ = (((0x7fwb + 1) << -129) || kbig); (void)l_; }
  s_v_long((INT_MAX * 2));
  s_v__BitInt200((-4294967296));
  bf20.f++;
  g_uc = kv - kst.u;
  v_long = 0 ? (1 ? INT_MAX + 1 : 0) : pc[1];
  s_v_size_t((INT_MIN - 1));
  bf6.f += (-1 << 31);
  g_i = (1 << -1) != p;
  g_uc = cxneg + kll;
  v_float = _Generic(0L, double: g_e, unsigned: kuc, default: ((1 << -1) ? kstat : (kc << 2)));
  g_vs = _Generic(g_f, char: cxneg, long double: L'\xffff', int: (3 << 30), default: (1e39L * 0x1p128L));
  g_i = (int)sizeof(g_i) + (char)_Alignof(unsigned _BitInt(128));
  v_long_long = __builtin_abs(LLONG_MIN);
  v_long_double = ((float)255);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn10(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  s_v__BitInt7(((offsetof(struct S, arr[100]) << 1) >> (INT_MAX + 1)));
  v___int128 = (((enum E)(2 << 30)) ? (1u >> 40) : (p ? E_BIG : (0x7fwb + 1)));
  v_long_long = _Generic(1u, double: kss, unsigned char: ((int)(-(INT_MIN * -1))), default: (1LL << 63));
  g_i = (int)sizeof(0.0) + (char)_Alignof(size_t);
  { unsigned __int128 l_ = g_f; (void)l_; }
  g_i = (int)sizeof((32767 && g_d)) + (char)_Alignof(signed char);
  g_i = 1 || (v_long_double = (__builtin_types_compatible_p(char, int) - 31));
  g_uc = kst.m + kcf;
  v_signed_char = ((double)1e4000L);
  bf8.f = (-((__int128)536870912 << 64 | 1ULL));
  v_long = (-(-2147483647 - 1));
  g_i = (int)sizeof(fk) + (int)_Alignof(enum EU);
  bf11.f = -bf11.f;
  v_double = __builtin_constant_p((g_u | 1));
  { unsigned _BitInt(9) l_ = (__builtin_types_compatible_p(long, int) << 300); (void)l_; }
  bf7.f = 1;
  { enum EU l_ = (-_Generic(g_i, unsigned char: (65536 * 65536), unsigned: (SYS_OVF), double: (INT_MIN / -1))); (void)l_; }
  switch (g_uc) { case (kc): break; default: break; }
  v__Float16 = 0 ? (1 << 33) : ((char)300 + 0);
  s_v_short((3 << 30));
  v_long = (1u >> 40);
  { enum E l_ = __builtin_ffs(0); (void)l_; }
  g_b = bf20.f == -2;
  s_v_unsigned__BitInt128(_Generic(1u, unsigned: 2.5L, default: (-LLONG_MIN)));
  g_i = (int)sizeof((__builtin_constant_p(-1) ? -1 : 0)) + (int)_Alignof(__int128);
  v_unsigned_char = (255 << 24);
  g_ac = kneg;
  bf13.f *= -12259964326927110866866776217202473468949912977468817408wb;
  s_v_enum_EU(__builtin_bswap16(kc));
  g_i = (int)sizeof(-2147483648) + (short)_Alignof(long double);
  v_enum_E = _Generic('a', short: kn, default: (1LL << 64));
  { unsigned __int128 l_ = (1 % 0); (void)l_; }
  g_i = 1 && (v__BitInt65 = (U_OVF));
  g_i = 1 || (v__Bool = (karr[0] == 1e-50));
  g_ac += (0xff << __builtin_popcount(g_i));
  s_v_long(cx);
  g_uc = cxbig - kneg;
  g_i = g_ai == g_u;
  v_size_t = ((long double)-32769);
  { _Float16 l_ = (((LLONG_MAX * 2) ? pc[1] : (LLONG_MAX + 1)) % kuc); (void)l_; }
  g_i = ks != kc;
  v_long = kul;
  v___int128 = 1 ? kuc : g_ull;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn11(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { size_t l_ = __builtin_bswap32(-1); (void)l_; }
  v_long = __builtin_choose_expr(1, 1.5, 1e10);
  g_aus = _Generic((char)0, unsigned: 1.0L, float: (kst.u == g_c), default: (INT_MIN * -1));
  switch (g_s) { case (0 && 1 / 0): break; default: break; }
  bf4.f -= 2;
  switch (g_uc) { case (1 >> -1): break; default: break; }
  g_i = (int)sizeof((-fkarr[1])) + (char)_Alignof(char);
  v_long = ((float)0x1p-150L);
  v_long_long = kneg;
  v_unsigned___int128 = 0 ? (0x7fwb + 1) : (((short)(1 << 20)) + *pc);
  g_i = (int)sizeof(((g_i << __builtin_ctzll(0xffffffff)) ^ 1.5)) + (char)_Alignof(unsigned char);
  bf9.f *= 1e-320;
  v_unsigned_long_long = (-LLONG_MIN);
  v__Bool += karr[1];
  bf11.f |= 0;
  v_unsigned___int128 = 0 ? kul : 1e-320;
  g_i = 0 || (v_unsigned_long_long = g_uc);
  v___int128 += ((LLONG_MAX * 2) / kstat);
  g_af = ((__builtin_types_compatible_p(int, unsigned) << 31) & (g_ull ? (offsetof(struct S, c) << 20) : (g_uc << __builtin_ctzll(p))));
  v__Float16 = g_i ? (__builtin_constant_p(3) ? 300 : -300) : _Generic(1u, char: 128, unsigned char: (0 - 1u), default: cup);
  g_i = (int)sizeof(_Generic(1, unsigned: E_NEG, unsigned char: ((0 - 1u) - cxf), default: g_f)) + (int)_Alignof(_BitInt(200));
  g_uc = cxu | kn;
  { enum EU l_ = (-kneg); (void)l_; }
  { signed char l_ = (_Generic(1, long double: (INT_MAX + 1), char: (kbig * 2), short: (1 << 31 >> 31), default: 255) ? (offsetof(struct S, arr[0x7fffffff]) * 20) : (-(1L << 63))); (void)l_; }
  g_i = 1 && (v_unsigned___int128 = kul);
  bf14.f |= -32769;
  v_size_t = g_i ? __builtin_popcountll(0x80) : (g_u << __builtin_ffs(~0));
  v___int128 = ((double)0.0);
  v__BitInt65 = 0 ? ((0x7fffffff + 0x7fffffff) ? ks : (-(INT_MIN % -1))) : cxbig;
  g_i = bf1.f + 1;
  g_ai = (-1e308 * 10);
  bf22.f &= ((char)cx);
  v__Bool = 65536;
  g_i = 1 || (v_double = ((300 ? g_ld : __builtin_choose_expr(0, 1.5, -129)) ? (1u >> 40) : __builtin_constant_p(INT_MIN)));
  switch (g_u) { case (256 << 24): break; default: break; }
  bf19.f = -bf19.f;
  v_short = g_i ? fku : (-1 >> 64);
  v_enum_E = fkarr[1];
  v_unsigned_short = ((float)1e-50);
  s_v_unsigned_char(((unsigned long)(-1wb)));
  v__BitInt200 = 0 ? ((short)(kbig * 2)) : __builtin_popcountll(INT_MIN);
  g_i = (int)sizeof((65536 * 65536)) + (char)_Alignof(long long);
  g_vuc = -129;
  switch (g_u) { case (1L << 63): break; default: break; }
  v_enum_EU = (-(INT_MIN % -1));
  v__BitInt7 = _Generic((char)0, unsigned char: _Generic(1u, long: __builtin_constant_p(p), double: __builtin_expect(70000, 0), default: fkst.m), default: _Generic((short)1, long double: 1e4000L, int: (kc + 1), unsigned: (g_ull << __builtin_clz(kc))));
  v_int = g_i ? (__builtin_types_compatible_p(long, int) * -1) : ((short)(1 << 20));
  v_unsigned__BitInt9 = 1 ? 127 : _Generic(g_l, int: (1 >> -1), default: (1wb << 1));
  s_v___int128((0x7fwb + 1));
  switch (g_u) { case (1wb << 1): break; default: break; }
  v_int -= (1LL << 63);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn12(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v__BitInt200 <<= (kstat / _Generic(g_l, unsigned char: (1 << __builtin_ffs(255)), default: cxneg));
  g_ai = __builtin_choose_expr(1, 1.5, 300);
  g_i = (kbig * 2) == p;
  switch (g_c) { case (1 << 30 << 2): break; default: break; }
  g_i = g_l < g_u;
  { _BitInt(200) l_ = __builtin_choose_expr(0, g_i, 300); (void)l_; }
  v_unsigned_char = (((~INT_MIN) * 256) == (__builtin_types_compatible_p(char, unsigned) + 31));
  g_i = E_ONE != p;
  g_uc = karr[2] | kstat;
  switch (g_s) { case (LLONG_MAX + 1): break; default: break; }
  v__BitInt65 = kstat;
  g_i = kul == p;
  g_i = (((-1 << 31) ? kst.m : (INT_MIN - 1)) ? g_l : __builtin_expect(300, 1)) == g_ull;
  v_unsigned_long_long = (1LL << 63);
  bf12.f &= 15;
  g_uc = kuc * cxll;
  v_unsigned___int128 = (-1e308 * 10);
  v_unsigned_char = (g_c ? (g_ull ? cxf : __builtin_object_size(p_ptr, 0)) : (-(-2147483647 - 1)));
  v_enum_E <<= kbig;
  bf19.f <<= 2;
  v_unsigned = ((long double)1e-50);
  v_double = (INT_MIN >> 32);
  v_size_t = g_ull;
  v_short = g_e;
  g_i = 0 || (v_short = cx);
  { unsigned long l_ = (U_OVF); (void)l_; }
  g_i = 0 || (v_long = ((1LL << 63) ? ((_BitInt(8))127 + 1) : (1 << 31)));
  switch (g_c) { case (1 >> -1): break; default: break; }
  bf12.f = -bf12.f;
  { _Float16 l_ = __builtin_object_size(&g_i, 3); (void)l_; }
  v_long_double = (1wb << 1);
  bf10.f += ((__int128)1 << 64 | 18446744073709551615ULL);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn13(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v__Bool = _Generic(g_s, unsigned: 0xffffffffffffffff, short: _Generic(1.0, unsigned: cp, default: ((unsigned long long)kul)), double: g_ull, default: ((1 << 31) - 1));
  g_i = (1LL << 64) == g_ull;
  g_i = g_ld >= g_ul;
  g_i = 0 && (v_unsigned_long_long = ((short)(1 << 20)));
  v_float = 1 ? kuc : (-(__builtin_types_compatible_p(long, char) * 31));
  v_char = 0 ? _Generic((char)0, float: (offsetof(struct S, arr[0x7fffffff]) * 1000), unsigned: _Generic((char)0, long double: __builtin_choose_expr(1, 70000, -129), unsigned char: (1LL << 64), default: (-(-2147483647 - 1))), double: ((1 << 31) - 1), default: 1e30L) : (-(-2147483647 - 1));
  v___int128 = _Generic(1, unsigned: (LLONG_MAX * 2), unsigned char: g_u);
  v_char = __builtin_expect(70000, 0);
  g_i = 128 != g_i;
  v_unsigned__BitInt9 = _Generic(g_d, int: (-cxneg), default: (__builtin_clzl(g_i) ^ ks));
  v_enum_EU = 1 ? (-kll) : ((LLONG_MAX + 1) ? (-1 >> 64) : __builtin_expect(-1, 1));
  g_vuc = fkst.m;
  bf12.f <<= -1;
  g_i = kss != kc;
  { _Bool l_ = 1e4000L; (void)l_; }
  bf19.f = 0;
  bf21.f = ~bf21.f;
  { unsigned _BitInt(9) l_ = (g_u << __builtin_ctz(~0)); (void)l_; }
  g_uc = karr[0] | pc[1];
  v_long_long = g_i ? ((short)__builtin_parity(cp)) : cx;
  v__BitInt7 = 0 ? (65536 * 65536) : g_c;
  v__BitInt65 = 300;
  g_i = (int)sizeof(g_l) + (int)_Alignof(__int128);
  v_unsigned_long = 1 ? (1 << __builtin_parity(3)) : (1 << 31);
  s_v_enum_E(fku);
  v_unsigned *= cp;
  switch (g_i) { case (1 << 32): break; default: break; }
  g_i = (int)sizeof(((cxbig & __builtin_constant_p(1)) >> (SHRT_MAX * SHRT_MAX * 4))) + (char)_Alignof(_BitInt(200));
  v_unsigned___int128 = __builtin_choose_expr(1, 1.5, g_s);
  g_uc = fk & karr[2];
  v_enum_EU = ((float)-1);
  bf5.f *= 0;
  bf17.f = 1;
  v__Float16 = g_i ? (0x1p128L * kuc) : kstat;
  g_i = ((kbig * 2) << (1 % 0)) >= g_ull;
  s_v_size_t((p << 1e309L));
  g_vuc = _Generic(1.0, float: ((kc << 2) ? g_i : g_u), long double: (ks / fk), unsigned char: (1e308 * 10), default: (256 << 24));
  v_char = 1 ? _Generic(g_u, short: ((1.0 / 0) >> __builtin_ffs(p)), default: (SYS_OVF)) : 0;
  v_enum_EU = __builtin_bswap64(INT_MIN);
  g_i = (int)sizeof(((__builtin_types_compatible_p(char, int) << 8) ? __builtin_expect(70000, 0) : (-(255 << 24)))) + (char)_Alignof(unsigned short);
  g_vs += 1.0L;
  bf19.f = _Generic((short)1, short: 0x1p-150L, unsigned char: (255 << 24), float: 1e4000L, default: (-(1e308 * 10)));
  v__BitInt7 = _Generic(g_f, char: _Generic((char)0, int: (1L << 31), short: ((-LLONG_MIN) + 1e-320), default: cup), unsigned char: 1.5, short: g_c, default: (__builtin_constant_p(0x80) ? 300 : 0));
  v_signed_char = (1 << __builtin_ctz(0x100));
  g_vs += 1e-50;
  v_double = g_i ? __builtin_ctz(0u) : _Generic(kc, long: (1 << __builtin_ffs(-1)), long double: (LLONG_MAX + 1), unsigned: cxneg, default: (INT_MIN >> 32));
  { long l_ = _Generic(g_f, int: (LLONG_MAX * 2), unsigned char: g_ld, short: fkarr[1], default: ((1 << 31 >> 31) ? (LLONG_MAX * 2) : __builtin_popcountll(kc))); (void)l_; }
  switch (g_i) { case (255 << 24): break; default: break; }
  v_unsigned__BitInt9 = 1 ? _Generic(1, float: ((256 << 24) * kstat), unsigned char: (LLONG_MAX * 2), default: (offsetof(struct S, arr[100]) << 1000)) : (-(0u - 1));
  g_uc = (kn & 0xff) | ksc;
  g_uc = cxu >> E_BIG;
  v_float = g_i ? ((g_vs ? kss : (__builtin_constant_p(~0) ? 300 : 1)) ? ((unsigned long long)(1u << 32)) : -32769) : g_l;
  bf5.f -= ((1wb << 1) % (1 / 0));
  g_uc = cup - ks;
  v_size_t = g_i ? kss : 256;
  v_short = _Generic((short)1, float: ((long long)__builtin_clrsb(0x80)), long double: E_NEG, short: __builtin_constant_p(1), default: ((0x7fwb + 1) && (0x7fwb + 1)));
  g_uc = bf22.f;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn14(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  bf2.f -= -1;
  g_aus += (-__builtin_bswap64(0x80000000));
  v_long = (_Generic((short)1, unsigned char: 0x1p128L, unsigned: fkst.m, char: fk, default: (1 / 0)) || (-fkbig));
  g_i = ((signed char)_Generic(g_f, unsigned char: 4294967296, unsigned: 1e4000L, default: g_ull)) >= g_u;
  switch (g_i) { case (-1e308 * 10): break; default: break; }
  switch (g_u) { case (1u << 32): break; default: break; }
  v_unsigned__BitInt9 = _Generic(1u, unsigned char: (__builtin_constant_p(0xffffffff) ? 255 : -300), double: (cx ? g_u : ((1u << 32) ? ((short)(1 << 20)) : kuc)), short: g_e, default: (((char)300 + 0) == 2147483648));
  g_i = E_ONE < g_i;
  switch (g_u) { case (2 << 30): break; default: break; }
  bf23.f *= 2;
  bf14.f *= -32769;
  g_b = bf17.f == -2;
  v_enum_EU = 1 ? ((-(-1 << 31)) - (-(0x7fffffff + 0x7fffffff))) : (65536 * 65536);
  v__BitInt200 = 0 ? ((_Bool)(UINT_MAX + 1)) : (INT_MIN - 1);
  { double l_ = kss; (void)l_; }
  v__BitInt65 = g_i ? 1.0L : L'\xffff';
  v_unsigned_long = g_u;
  g_af = fku;
  { _BitInt(200) l_ = (kn & 0xff); (void)l_; }
  { unsigned long l_ = (UINT_MAX + 1); (void)l_; }
  g_i = 0 || (v_long = cx);
  g_uc = bf15.f;
  s_v___int128(__builtin_bswap64((g_u | 1)));
  bf16.f ^= 1125899906842623LL;
  bf2.f = 0;
  v__BitInt65 /= kll;
  bf21.f -= -2;
  g_uc = karr[0] * (kn & 0xff);
  g_b = bf18.f == -4611686018427387904LL;
  g_i = (int)sizeof(kneg) + (int)_Alignof(unsigned);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn15(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = (int)sizeof(cvp) + (int)_Alignof(long);
  bf18.f <<= p;
  g_uc = pc[1] & pc[1];
  g_aus = (((enum E)(0 ? 1 / 0 : 5)) + E_NEG);
  g_i = (int)sizeof(g_ull) + (int)_Alignof(int);
  v_unsigned__BitInt128 = cup;
  v__BitInt200 = g_i ? -1 : __builtin_bswap32(8);
  { long long l_ = 300; (void)l_; }
  bf0.f = -bf0.f;
  { unsigned char l_ = 1.5; (void)l_; }
  v_unsigned__BitInt9 = 1 ? (__builtin_constant_p(kn) ? 255 : 1) : __builtin_clzll(-1);
  v_signed_char = _Generic(g_f, unsigned: 4294967296, long: (_Generic(g_i, long double: (INT_MAX * 2), default: (SHRT_MAX * SHRT_MAX * 4)) ? g_l : cxbig), int: (cup | _Generic(g_s, char: L'\xffff', float: (LLONG_MAX * 2), short: (LLONG_MAX * 2), default: 1e-320)));
  g_i = ((_BitInt(8))127 + 1) < p;
  s_v_enum_EU(E_ONE);
  g_i = ((short)(1 << 20)) == g_ul;
  g_uc = kll * (kbig * 2);
  v_short = g_e;
  g_i = _Generic(g_d, short: (fkbig - g_c), unsigned: (2 << 30), float: (__builtin_constant_p(kn) ? -1 : g_c)) == kc;
  bf10.f ^= (-((__int128)1 << 64 | 1ULL));
  v_unsigned_long = _Generic(g_u, double: 128, default: (-__builtin_popcountl(8)));
  v_long_long = g_i ? g_l : E_BIG;
  g_uc = (kc + 1) << (kc << 2);
  bf14.f++;
  g_i = (int)sizeof(g_d) + (int)_Alignof(_BitInt(200));
  v_unsigned_short = _Generic(g_f, float: (kc << 2), default: (p & kuc));
  bf19.f = -340282366920938463463374607431768211457wb;
  v_char /= (~INT_MIN);
  v_long = __builtin_choose_expr(1, -1, 1e10);
  bf13.f++;
  g_i = (int)sizeof(0x1p128L) + (int)_Alignof(unsigned _BitInt(9));
  v_double = 4294967295;
  { signed char l_ = _Generic(g_f, char: __builtin_ctz(0), float: (0 / (1 << 33)), default: _Generic(1.0, long: (1 << __builtin_ffs(255)), default: fk)); (void)l_; }
  g_ac = __builtin_parity(8);
  v_unsigned_long = ((float)300);
  v__Float16 = ((double)1e10);
  g_uc = bf1.f;
  { short l_ = (offsetof(struct S, a) * 1000); (void)l_; }
  v__Bool = g_ull;
  v__BitInt65 = _Generic(0L, int: (-(1 << 33)), default: (__builtin_bswap32(0x80000000) == (1 / 0)));
  g_i = (int)sizeof(__builtin_expect(g_i, 0)) + (char)_Alignof(_BitInt(7));
  g_uc = kc + ks;
  g_i = (int)sizeof(g_ld) + (short)_Alignof(_Bool);
  v_unsigned = 1e-320;
  v_enum_E = 0 ? __builtin_constant_p(kc) : ((-1e308 * 10) ? (0 - 1u) : g_d);
  v_unsigned = _Generic(g_c, int: (INT_MIN - 1), default: _Generic(1u, char: cxu, unsigned: ks, unsigned char: ((1 << 33) < (SYS_OVF)), default: _Generic(g_f, short: (~INT_MIN), int: __builtin_expect(g_i, 0))));
  { enum EU l_ = g_e; (void)l_; }
  switch (g_i) { case (1u >> 40): break; default: break; }
  s_v_int(1e39L);
  g_b = bf19.f == 680564733841876926926749214863536422912wb;
  v_signed_char = (kneg ? kc : __builtin_object_size(p_ptr, 1));
  v_unsigned___int128 = _Generic(g_l, double: (offsetof(struct S, arr[0x7fffffff]) + 1), long double: (1u << 32), unsigned: ((1 << 33) || (1 << __builtin_parity(-1))), default: kv);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn16(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  bf18.f++;
  v_long = 1 ? fk : (1 << 32);
  g_i = bf18.f < -1;
  switch (g_uc) { case (SHRT_MAX * SHRT_MAX * 4): break; default: break; }
  g_uc = E_ONE * ksc;
  v_float = (kn ? ((long)karr[2]) : (__builtin_constant_p(g_u) ? 70000 : g_c));
  v_short = _Generic(g_d, unsigned: (-karr[1]), long double: kc, double: g_ai, default: (((1LL << 64) ? (256 << 24) : ((short)(1 << 20))) * __builtin_choose_expr(0, 70000, 1e10)));
  bf10.f &= 1;
  g_i = 127 == kc;
  v_unsigned__BitInt128 = fkbig;
  s_v_unsigned_long(1e4000L);
  g_ai = kll;
  v__Bool = (kc << 2);
  v__Float16 = 1 ? (SHRT_MAX * SHRT_MAX * 4) : cx;
  g_i = 1 && (v__BitInt65 = (kbig + (cp / *pc)));
  g_i = 1 && (v_signed_char = __builtin_bswap16(3));
  g_i = (0 - 1u) >= g_i;
  g_i = (int)sizeof((1 << __builtin_popcount((1u << 31)))) + (int)_Alignof(unsigned short);
  v__Bool = ((long double)-32769);
  v_size_t = 0 ? *pc : (-(UINT_MAX + 1));
  v_float = 1 ? 1.5 : __builtin_parity(~0);
  v_unsigned_long_long = -1;
  v_unsigned += fk;
  g_i = 0 || (v_double = (kbig * 2));
  { float l_ = (-_Generic(g_i, float: (1wb << 1), double: (-1 << 31))); (void)l_; }
  s_v___int128(kc);
  bf18.f = bf18.f << 1;
  g_i = (int)sizeof((fkbig || kst.m)) + (short)_Alignof(unsigned long long);
  v__BitInt65 = g_i ? g_i : (INT_MIN % -1);
  v_unsigned__BitInt9 = 1 ? g_u : karr[1];
  v_signed_char = 0 ? _Generic(g_i, long: cx, float: cxf, long double: (__builtin_constant_p(0) ? 70000 : -300), default: _Generic(g_c, float: (INT_MIN - 1), char: (0 ? 1 / 0 : 5), default: (INT_MIN * -1))) : (1u >> 40);
  v_unsigned___int128 = g_i ? g_ld : fkbig;
  v__Bool = 1 ? (-LLONG_MIN) : 4294967296;
  v_unsigned__BitInt9 = g_i ? __builtin_expect(1 << 31, 0) : 3.5e38;
  v__BitInt7 += (1u << 32);
  v_short = __builtin_bswap64(8);
  { float l_ = cxu; (void)l_; }
  v_signed_char *= karr[0];
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn17(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_unsigned_long_long = 0 ? (-1 << 1) : (1 >> -1);
  g_ai = 0.0;
  v_enum_EU -= (offsetof(struct S, b) + 1);
  v_unsigned___int128 = kuc;
  v_unsigned = _Generic(g_l, char: cp, default: (1 << 32));
  bf14.f = ((INT_MAX + 1) ? (offsetof(struct S, a) << 1) : g_i);
  --bf13.f;
  v_enum_EU = (-cvp);
  v_unsigned_char += ((signed char)_Generic(g_l, long: fku, float: 300, int: (U_OVF), default: ((unsigned _BitInt(8))255 + 1)));
  g_i = (int)sizeof(kuc) + (char)_Alignof(unsigned char);
  v__BitInt7 = (__builtin_parityll(kn) & -1);
  v_enum_EU -= (INT_MAX * 2);
  g_i = bf3.f + 1;
  g_vuc += (~INT_MIN);
  g_i = 1 && (v_short = g_i);
  switch (g_u) { case (~INT_MIN): break; default: break; }
  v_enum_E = g_c;
  s_v_long_double((-(-2147483647 - 1)));
  v__Float16 = SYS_BIGLD;
  switch (g_s) { case (0.0 / 0): break; default: break; }
  g_ai += __builtin_ffs(0x10);
  v_float = (-kneg);
  v_long_long = ((double)-129);
  s_v_float((g_e | fkarr[1]));
  g_aus = cxll;
  v___int128 = __builtin_ffs(0);
  g_vuc -= _Generic((short)1, unsigned: E_NEG);
  g_uc = kcf | cxneg;
  --bf6.f;
  v_int = g_i ? _Generic(kc, char: (kn & 0xff), unsigned: U_BIGLD, default: cxll) : (1L << 31);
  s_v_unsigned_short((-((1 << 31) < (1LL << 64))));
  bf14.f = 2147483648;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn18(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = (_Generic(1.0, unsigned: (U_OVF)) << 1e39L) != p;
  v_short = -1;
  v_char = (__builtin_types_compatible_p(char, int) << 300);
  v_int = (__builtin_constant_p(3) ? 255 : 0);
  { _BitInt(7) l_ = (g_i >> __builtin_ffs(p)); (void)l_; }
  v_unsigned___int128 = ((double)4294967295);
  v_char /= fkneg;
  v_enum_EU = __builtin_object_size(g_p, 0);
  g_i = (int)sizeof(karr[2]) + (char)_Alignof(_Float16);
  v_unsigned += ((char)((short)(1 << 20)));
  bf1.f++;
  bf0.f <<= 256;
  g_uc = kbig + (-kneg);
  v_short = ((1 || 1 / 0) == ((INT_MAX * 2) || (INT_MIN / -1)));
  bf15.f |= 0;
  v_short = g_i ? 65535 : (-1 >> __builtin_clz(0x100));
  v_unsigned = ((-1 >> 64) ? cp : 1e-50);
  g_i = (int)sizeof((__builtin_types_compatible_p(char, unsigned) << 31)) + (char)_Alignof(short);
  v_enum_E = ((float)1e10);
  switch (g_c) { case (1 % 0): break; default: break; }
  g_ai += __builtin_parity(kn);
  g_vuc = g_u;
  v_unsigned_short = 4294967295;
  { unsigned __int128 l_ = kst.m; (void)l_; }
  { unsigned long long l_ = karr[2]; (void)l_; }
  v_float += _Generic(g_s, float: (SHRT_MAX * SHRT_MAX * 4), double: (karr[2] ? ((short)(1 << 20)) : 2147483647), short: (__builtin_types_compatible_p(long, int) + 8), default: fkbig);
  v_unsigned___int128 = ((int)(-(1e308 * 10)));
  v_unsigned__BitInt128 = (4294967295 && *pc);
  g_i = (int)sizeof(__builtin_bswap64(0)) + (short)_Alignof(unsigned char);
  v_float = (kn & 0xff);
  g_i = 1 && (v__Bool = (INT_MIN - 1));
  v__BitInt200 -= (-(-2147483647 - 1));
  v_unsigned__BitInt9 = __builtin_object_size(&g_i, 3);
  v_float = _Generic(0L, short: E_ONE, default: 65535);
  v__BitInt7 = kbig;
  v_long = _Generic((short)1, double: (0xff << __builtin_ctz(kn)));
  v_enum_EU = ((float)1e4000L);
  v_unsigned___int128 = (INT_MAX + 1);
  g_uc = fkbig - E_BIG;
  { long l_ = __builtin_choose_expr(1, -1, 1e10); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn19(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  s_v_enum_EU(((__builtin_types_compatible_p(char, unsigned) + 8) << ((_BitInt(8))127 + 1)));
  v___int128 = _Generic(0L, unsigned: 128, default: E_ONE);
  v_signed_char = _Generic(g_f, double: 65535, default: ((int)0));
  v_unsigned_char = __builtin_object_size(g_p, 0);
  g_vs += _Generic(g_u, unsigned char: (SYS_OVF), long: kneg, char: __builtin_expect(g_i, 1), default: g_e);
  g_ac += (4294967296 && (0 && 1 / 0));
  v_signed_char = (((0 ? 1 / 0 : 5) ? __builtin_object_size(g_arr, 0) : __builtin_llabs(INT_MIN)) ? fkneg : cxu);
  v__Bool = __builtin_parityll(0x80000000);
  g_i = (INT_MIN * -1) < cup;
  v__BitInt65 = kv;
  v_long = (65536 >> _Generic(g_f, unsigned: (1 / 0), char: 2.5L, default: (-LLONG_MIN)));
  g_i = 0 || (v_unsigned_long_long = (LLONG_MAX * 2));
  v_unsigned_long_long += 1e4932L;
  v_short *= ((1u >> 40) || g_i);
  v_long = g_i ? (INT_MIN * -1) : g_u;
  g_uc = cvp >> fkarr[1];
  g_uc = kstat | ks;
  bf21.f *= 4;
  { _Float16 l_ = E_ONE; (void)l_; }
  g_uc = E_BIG | kul;
  bf1.f = bf1.f << 1;
  v_enum_E = p;
  { unsigned char l_ = 1; (void)l_; }
  bf16.f &= (g_ai ? 127 : cxbig);
  v_unsigned_char = ((long double)4294967296);
  g_i = 1 && (v_short = _Generic(1, short: (-1 << 31), long double: g_d, default: (1wb << 1)));
  v_int = ((long double)1e40);
  g_i = __builtin_constant_p(INT_MIN) < p;
  g_i = 1e309L == g_sz;
  v_short = _Generic(kc, float: cxneg, unsigned: ks, default: p);
  v_unsigned_short = 0 ? (karr[2] ? g_e : (1e4000L && (INT_MIN - 1))) : g_uc;
  switch (g_s) { case ((short)(1 << 20)): break; default: break; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn20(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = (int)sizeof(0xffffffffffffffff) + (short)_Alignof(char);
  g_i = (int)sizeof(_Generic(g_c, int: __builtin_constant_p(cp), unsigned: ((kc << 2) * (1 << 30 << 2)), char: (INT_MAX * 2), default: kbig)) + (int)_Alignof(char);
  v__BitInt65 = (0 - 1u);
  v_unsigned_char = g_i ? -0.0 : cvp;
  v_unsigned__BitInt128 = ((double)65535);
  v_char = ((double)1);
  { long double l_ = cvp; (void)l_; }
  g_i = 1 || (v__BitInt200 = (offsetof(struct S, arr[0x7fffffff]) + 1));
  v___int128 = __builtin_constant_p(255);
  v_double += ((short)kn);
  bf1.f = 1;
  v_size_t = (0xff << __builtin_popcount(0xffffffff));
  { unsigned _BitInt(9) l_ = kn; (void)l_; }
  g_i = 0 || (v__BitInt65 = -32769);
  bf19.f *= kss;
  v_size_t += (__builtin_constant_p(kn) >> ((INT_MAX + 1) && __builtin_abs(LLONG_MIN)));
  g_uc = kstat << cvp;
  v_float = ((long double)1.0L);
  g_vuc += 0x1p64L;
  bf13.f *= 0;
  g_i = 0 && (v_long = (1 << -1));
  g_i = 1 || (v_unsigned = __builtin_expect(g_i, 1));
  v_unsigned_char = _Generic(g_l, long double: 2147483648);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn21(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_unsigned_long_long = kcf;
  v__BitInt65 = 1 ? 1e-320 : (g_e || (1 << 33));
  bf16.f++;
  v_unsigned___int128 = _Generic(g_u, int: (((INT_MAX * 2) - (1 << 31)) >> (kn & 0xff)), default: (-(1u >> 40)));
  s_v_enum_EU(((short)(~INT_MIN)));
  g_i = (-1wb) != p;
  v__BitInt7 = ((float)-1);
  { unsigned l_ = g_l; (void)l_; }
  v__Bool += (g_ull << __builtin_ffs(INT_MIN));
  g_uc = E_NEG >> ksc;
  g_uc = kst.m + fku;
  g_i = bf11.f < 131071;
  v_enum_EU = 1 ? g_ull : __builtin_ctz(0x80);
  g_i = ((int)kneg) == g_ul;
  v_unsigned_long_long = g_i ? (-kneg) : fk;
  s_v__BitInt200(2147483648);
  v_enum_EU = fk;
  v___int128 = g_i ? __builtin_choose_expr(1, 1.5, 300) : g_d;
  s_v_enum_EU((-0x1p64L));
  v_unsigned_long_long = _Generic(0L, char: _Generic((short)1, char: (SYS_OVF), short: ((_BitInt(8))127 + 1), long double: fkst.m, default: p), long double: SYS_BIGLD, long: cxu, default: fku);
  v_char = (-((U_OVF) ? (1 << __builtin_parity(kc)) : (INT_MAX + 1)));
  { enum E l_ = _Generic(g_ld, double: 1e-50, default: (-LLONG_MIN)); (void)l_; }
  s_v_enum_EU(SYS_BIGLD);
  v_unsigned_short = kst.u;
  s_v_short((-_Generic(g_s, long double: (UINT_MAX + 1), long: __builtin_ctzll(255), default: (1.0 / 0))));
  s_v_long_long((1wb << 1));
  switch (g_c) { case (INT_MIN >> 32): break; default: break; }
  v_char |= _Generic(g_l, unsigned: (1 << __builtin_ffs(kn)), char: (__builtin_types_compatible_p(long, signed) + 32), default: *pc);
  { unsigned long long l_ = g_f; (void)l_; }
  g_i = _Generic(g_l, long: _Generic(1, short: cx), long double: cup, default: (0.0 / 0)) != p;
  v_int = (__builtin_types_compatible_p(int, int) + 8);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn22(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v_unsigned_short = _Generic(g_l, long double: (1 >> -1), default: (SYS_OVF));
  v__BitInt7 = 0 ? _Generic(g_l, long double: -0.0, default: (karr[2] ? (__builtin_constant_p(8) ? 70000 : 1) : (0 ? 1 / 0 : 5))) : (SYS_ID(INT_MAX + 1) >> 1e-320);
  v__Bool = _Generic(0L, char: 4294967295, unsigned char: (cvp ? ((-kneg) ? (INT_MIN / -1) : L'\xffff') : g_c), default: kv);
  v__BitInt7 = 0 ? _Generic('a', unsigned: 65536, int: ((_BitInt(8))127 + 1), float: 255, default: (1e308 * 10)) : __builtin_choose_expr(0, 300, 1e10);
  --bf21.f;
  v_char = ((long double)1.0L);
  bf4.f ^= __builtin_object_size(g_arr, 3);
  g_i = (int)sizeof((kc + 1)) + (char)_Alignof(long);
  s_v_unsigned_long_long(cp);
  v_int = _Generic(g_c, long: (LLONG_MAX + 1), long double: cxll, unsigned char: pc[1], default: (g_f ? 300 : (-1 >> __builtin_clz(2))));
  g_i = (1wb << 1) < cup;
  g_i = kss == g_sz;
  g_uc = bf3.f;
  { long l_ = (1 << 30 << 2); (void)l_; }
  { unsigned l_ = kst.u; (void)l_; }
  g_i = bf13.f < -2;
  bf4.f ^= 2;
  v_unsigned_char = _Generic(g_u, short: ((g_s || (-1 >> 64)) ? (1.0 / 0) : (cxneg ? (SHRT_MAX * SHRT_MAX * 4) : (1 << __builtin_clz(255)))), char: (SYS_OVF));
  v_enum_EU = g_i ? (__builtin_constant_p(p) ? -1 : -300) : (~INT_MIN);
  v_short |= (kneg ? ((signed char)2147483648) : ((_BitInt(8))127 + 1));
  bf23.f = p;
  v_int = cp;
  g_uc = *pc * cx;
  s_v_unsigned_short((4294967296 ? ksc : (__builtin_constant_p(g_i) | (1e308 * 10))));
  g_i = bf22.f + 1;
  v_unsigned__BitInt9 = kc;
  g_uc = (kn & 0xff) << cvp;
  v_float = g_i ? (INT_MIN / -1) : ((unsigned long long)(3 << 30));
  g_i = 0x1p128L == g_u;
  g_i = 0 && (v_signed_char = (karr[0] << (-kss)));
  bf18.f = ~bf18.f;
  g_i = (int)sizeof(0.0) + (char)_Alignof(_Float16);
  v_unsigned__BitInt128 = g_i ? (1 << 31 >> 31) : ((size_t)(UINT_MAX + 1));
  g_i = (int)sizeof(E_NEG) + (char)_Alignof(enum EU);
  switch (g_c) { case SYS_ID(INT_MAX + 1): break; default: break; }
  v_enum_EU = ((double)1e-50);
  bf3.f ^= 4;
  switch (g_uc) { case (255 << 24): break; default: break; }
  --bf15.f;
  bf21.f += -2;
  { unsigned short l_ = (1u << 32); (void)l_; }
  v_short = _Generic(g_d, char: g_u, default: (0 && kcf));
  s_v_long_double(-1);
  bf16.f = ~bf16.f;
  g_uc = kbig + kll;
  bf11.f <<= 0;
  v_double += kst.u;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn23(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_i = (1e308 * 10) == cup;
  v_unsigned___int128 = pc[1];
  v_int = 1 ? kll : ((unsigned short)(1.0 / 0));
  g_i = ((unsigned short)((1 << -1) / ((short)(1 << 20)))) >= cup;
  switch (g_i) { case (LLONG_MAX * 2): break; default: break; }
  bf20.f &= ((__int128)4294967295 << 64 | 18446744073709551615ULL);
  g_i = ((INT_MIN % -1) ? E_BIG : (-1e308 * 10)) != p;
  g_i = 0 || (v_unsigned___int128 = _Generic(0L, long: (-1 << 31), char: g_ull, float: kll, default: (1 ? INT_MAX + 1 : 0)));
  bf18.f |= -1;
  v___int128 = 1 ? (-(1 << __builtin_parity(INT_MIN))) : ksc;
  g_uc = cxneg << kss;
  g_i = (int)sizeof(g_ld) + (int)_Alignof(unsigned short);
  v_size_t = kc;
  v_unsigned__BitInt128 = _Generic(1, float: _Generic(1.0, float: ((char)(SHRT_MAX * SHRT_MAX * 4)), long double: 0x1p64L, short: (__builtin_bswap32(0x80000000) ^ -2147483648), default: (kn & 0xff)), long double: (0x7fffffff + 0x7fffffff), double: (-32769 ? kbig : (cvp % (1L << 31))), default: (2147483648 || __builtin_clz(1)));
  bf14.f = -1;
  v_unsigned__BitInt128 = p;
  v_unsigned___int128 = ((long double)255);
  g_af -= E_ONE;
  bf19.f = -340282366920938463463374607431768211457wb;
  g_vs -= fkarr[1];
  g_i = (0 ? 1 / 0 : 5) < cup;
  v__Bool *= (1e308 * 10);
  v_double += 1e4000L;
  v__BitInt7 = _Generic(g_i, unsigned: __builtin_abs(-300), long double: (1 << __builtin_popcount(0xffffffff)), unsigned char: (-LLONG_MIN), default: __builtin_ffs(0));
  g_i = 4294967296 == g_ul;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn24(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  g_uc = kul & ksc;
  { _BitInt(65) l_ = __builtin_ctz(1); (void)l_; }
  v_unsigned___int128 = kuc;
  v_long_long = 1 ? __builtin_object_size(g_p, 2) : *pc;
  bf21.f <<= kuc;
  g_i = (1L << 31) < g_ul;
  { char l_ = g_ld; (void)l_; }
  v_enum_EU -= kc;
  v_size_t = g_i ? __builtin_choose_expr(0, 70000, 300) : g_ld;
  bf11.f -= 0;
  bf19.f += p;
  bf10.f = g_s;
  v_unsigned_long = 2.5L;
  v_short = ((int)g_ull);
  v_size_t = ((double)-2147483648);
  v_enum_E = ((double)32768);
  g_ac -= _Generic('a', unsigned char: _Generic(g_f, double: (__builtin_types_compatible_p(int, signed) << -1), default: __builtin_bswap16(1)), int: p, default: _Generic(g_f, float: __builtin_expect(0x1ff, 0), default: cup));
  v_signed_char = g_i ? _Generic(g_u, char: 1e-50, default: __builtin_bswap64(0x80000000)) : cxll;
  g_i = (kbig * 2) == g_u;
  { char l_ = _Generic(1.0, char: 1e40, int: kss, default: (((char)300 + 0) ? -129 : (1 ? INT_MAX + 1 : 0))); (void)l_; }
  v__Bool = g_i ? g_vs : ((unsigned short)__builtin_labs(70000));
  bf22.f <<= -2;
  { enum EU l_ = kv; (void)l_; }
  g_i = 1 || (v_enum_E = __builtin_abs(g_i));
  s_v_unsigned_char(_Generic(1u, double: (ULLONG_MAX + 1)));
  g_i = (int)sizeof(_Generic(kc, unsigned: (1 % 0))) + (char)_Alignof(long double);
  g_i = 1 && (v_long_long = (-g_uc));
  switch (g_c) { case (-LLONG_MIN): break; default: break; }
  g_i = (__builtin_abs(g_i) && ((1u << 32) + g_c)) != g_i;
  { _BitInt(200) l_ = g_l; (void)l_; }
  g_uc = fkneg >> kll;
  g_i = (int)sizeof(E_ONE) + (int)_Alignof(int);
  switch (g_s) { case (~INT_MIN): break; default: break; }
  { double l_ = (-(-2147483647 - 1)); (void)l_; }
  switch (g_u) { case (INT_MIN * -1): break; default: break; }
  v_enum_EU = 1 ? (~INT_MIN) : ks;
  v_enum_E += ((0xff << __builtin_ctzll(3)) >> __builtin_popcountl(-1));
  switch (g_i) { case (1 / 0): break; default: break; }
  v_double = 0 ? ((~INT_MIN) % (1 << 33)) : _Generic(g_d, long: 2147483648, default: (__builtin_types_compatible_p(long, char) * 31));
  { unsigned short l_ = 1e39L; (void)l_; }
  { unsigned _BitInt(9) l_ = __builtin_choose_expr(1, 70000, 300); (void)l_; }
  { unsigned __int128 l_ = (cxneg & 300); (void)l_; }
  switch (g_u) { case (SYS_OVF): break; default: break; }
  v__BitInt65 = (-LLONG_MIN);
  { short l_ = -1.5; (void)l_; }
  g_i = karr[0] >= g_i;
  v___int128 = 1 ? ((((char)300 + 0) == fkst.m) ? _Generic(1, unsigned: (65536 * 65536)) : ((1 / 0) ? __builtin_labs(g_i) : __builtin_bswap16(g_u))) : __builtin_choose_expr(0, 70000, -129);
  v_long_double = E_ONE;
  g_uc = bf12.f;
  g_uc = karr[2] - fk;
  v_unsigned_char = ((long double)0x1p127L);
  g_uc = (-kneg) * cp;
  g_i = 0 && (v_long_long = cxll);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn25(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  { long l_ = __builtin_constant_p(kn); (void)l_; }
  switch (g_uc) { case (-1 << 1): break; default: break; }
  g_vuc = 1e4000L;
  bf21.f += (3 << 30);
  bf13.f *= (1 << __builtin_ctz(2));
  g_vuc = __builtin_constant_p(0x80000000);
  g_ac = (kcf + ((unsigned short)(256 << 24)));
  bf21.f ^= 2;
  switch (g_c) { case ((short)(1 << 20)): break; default: break; }
  v_long = 1;
  v_unsigned_long_long += kstat;
  v__BitInt200 *= _Generic(g_i, short: ((short)(1 << 20)), unsigned: __builtin_expect(INT_MAX + 1, 0), long double: kstat);
  bf17.f |= 0;
  v_size_t = 0 ? g_ld : (0 ? 1 / 0 : 5);
  bf5.f |= g_s;
  v_char = 1 ? (offsetof(struct S, arr[0x7fffffff]) + 1000) : fkbig;
  v__Bool = 0 ? cx : karr[1];
  v_unsigned = cx;
  v__BitInt7 = ((double)2.5L);
  v_unsigned___int128 *= (1 << 32);
  --bf3.f;
  v___int128 /= E_NEG;
  switch (g_u) { case (1L << 31): break; default: break; }
  v_unsigned_long = __builtin_constant_p(p);
  v_long_double = kuc;
  v_signed_char = g_i ? cup : ((0 - 1u) && g_u);
  g_ac += ((1 << 33) ? (0 && 1 / 0) : kbig);
  v__BitInt65 <<= __builtin_ctzl(0x80);
  g_i = (int)sizeof((1u >> 40)) + (char)_Alignof(_BitInt(200));
  v_double = _Generic(1u, unsigned char: kv, default: 0x1p127L);
  v_signed_char = ((long double)1e4932L);
  g_uc = fkarr[1] << cxf;
  v__Float16 = g_i ? (-65536) : (__builtin_object_size(p_ptr, 0) ? (kc + 1) : cvp);
  g_i = (int)sizeof(g_u) + (short)_Alignof(unsigned short);
  g_i = (1 >> -1) < cup;
  v_unsigned__BitInt128 = ((long double)1.5);
  g_uc = kv << kstat;
  g_i = (int)sizeof(kneg) + (short)_Alignof(short);
  v__BitInt200 = g_i ? kul : cxll;
  v__Float16 = (1 << __builtin_popcount(0xffffffff));
  v_short = g_i ? (LLONG_MAX + 1) : (32767 ? fk : __builtin_popcountll(g_i));
  v_unsigned_char = ((float)255);
  g_uc = pc[1] - cxneg;
  g_i = (int)sizeof(E_ONE) + (int)_Alignof(float);
  v_unsigned__BitInt128 = ((long double)0x1p64L);
  v_enum_E = _Generic(kc, unsigned: __builtin_ffsll(0x80));
  v_int = ((double)1e4932L);
  g_i = (int)sizeof(karr[0]) + (short)_Alignof(size_t);
  g_uc = kstat & E_NEG;
  g_vs -= __builtin_bswap16(INT_MIN);
  v___int128 = g_i ? 1.0L : __builtin_constant_p(2);
  v___int128 -= (INT_MIN >> 32);
  v_unsigned_char = _Generic(1u, char: g_ld, default: (ULLONG_MAX + 1));
  g_uc = cxll - cup;
  bf5.f ^= ((__int128)0 << 64 | 9223372036854775808ULL);
  bf12.f |= 300;
  v_short = _Generic(g_u, unsigned: E_ONE, unsigned char: _Generic(g_c, unsigned: (INT_MIN / -1), short: g_e, default: (0x7fwb + 1)), long double: (-INT_MIN), default: (ks | karr[2]));
  { signed char l_ = ((1 << 31) - 1); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn26(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1; constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1; constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;
  v___int128 = 1 ? (g_e ? ((_BitInt(8))127 + 1) : __builtin_object_size(&g_i, 1)) : 0x1p64L;
  switch (g_s) { case (kc): break; default: break; }
  v_char /= (-65536);
  switch (g_i) { case ((1 << 31) - 1): break; default: break; }
  { unsigned l_ = (0x7fffffff + 0x7fffffff); (void)l_; }
  s_v_unsigned_long_long(_Generic(g_u, short: 1.5, unsigned: g_e, long: kn, default: karr[0]));
  v_unsigned___int128 = 1e30L;
  { unsigned _BitInt(9) l_ = __builtin_clzll(8); (void)l_; }
  v__BitInt65 = 1 ? cxneg : (((1 << 31) - 1) ? (0u - 1) : (-kneg));
  { enum E l_ = __builtin_bswap64(2); (void)l_; }
  { _BitInt(200) l_ = 0xffffffffffffffff; (void)l_; }
  bf3.f = -bf3.f;
  switch (g_i) { case (1 || 1 / 0): break; default: break; }
  g_i = p >= g_i;
  v_enum_EU = ((float)2147483648);
  g_uc = pc[1] >> kn;
  v__BitInt200 = 1 ? __builtin_ctz(0x10) : ((1 % 0) % (1 << 31 >> 31));
  v_unsigned_long_long *= ((0x7fffffff + 0x7fffffff) == __builtin_clz(0u));
  v_enum_E = _Generic((char)0, char: __builtin_choose_expr(1, 70000, g_s), unsigned char: (INT_MIN * -1), short: _Generic('a', unsigned: __builtin_constant_p(p), int: ((0 - 1u) ? cvp : (INT_MIN % -1)), short: (1u >> 40), default: 2147483648));
  g_i = ((char)(kn & 0xff)) >= g_i;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
