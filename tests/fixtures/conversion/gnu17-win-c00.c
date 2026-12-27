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
struct BF0 { unsigned __int128 f : 83; int pad; } bf0;
struct BF1 { unsigned f : 5; int pad; } bf1;
struct BF2 { _Bool f : 1; int pad; } bf2;
struct BF3 { signed char f : 2; int pad; } bf3;
struct BF4 { long f : 27; int pad; } bf4;
struct BF5 { unsigned char f : 1; int pad; } bf5;
struct BF6 { __int128 f : 65; int pad; } bf6;
struct BF7 { unsigned f : 7; int pad; } bf7;
struct BF8 { long long f : 1; int pad; } bf8;
struct BF9 { unsigned char f : 1; int pad; } bf9;
struct BF10 { _Bool f : 1; int pad; } bf10;
struct BF11 { signed char f : 8; int pad; } bf11;
struct BF12 { unsigned char f : 4; int pad; } bf12;
struct BF13 { int f : 2; int pad; } bf13;
struct BF14 { unsigned __int128 f : 127; int pad; } bf14;
struct BF15 { __int128 f : 1; int pad; } bf15;
struct BF16 { unsigned f : 1; int pad; } bf16;
struct BF17 { unsigned f : 29; int pad; } bf17;
struct BF18 { long long f : 32; int pad; } bf18;
struct BF19 { long long f : 15; int pad; } bf19;
struct BF20 { unsigned f : 32; int pad; } bf20;
struct BF21 { unsigned __int128 f : 64; int pad; } bf21;
struct BF22 { unsigned long long f : 40; int pad; } bf22;
struct BF23 { short f : 8; int pad; } bf23;
static signed char fs61 = (1 << 33);
static int fs62 = 0 && ((0 - 1u));
enum { FE63 = (int)(1 % 0) };
static long fs64 = 0 ? (3 << 30) : 1;
static int fs65 = 0 && ((-2147483648));
static double fs66 = 1 ? 0 : 65536;
static int fs67 = 0 && (((short)(1 << 20)));
static unsigned long fs68 = 1 ? 0 : (SHRT_MAX * SHRT_MAX * 4);
static long double fs69 = 0 ? (INT_MIN * -1) : 1;
static int fs70 = 0 && ((1 << 32));
static int fs71 = 0 && ((1LL << 63));
static __int128 fs72 = (-INT_MIN);
static unsigned char fs73 = 0 ? (0u - 1) : 1;
enum { FE74 = (int)(ULLONG_MAX + 1) };
static int fs75 = 1 ? 0 : ({ unsigned char t_ = (offsetof(struct S, arr[100]) << 20); t_; });
static unsigned long fs76 = 0 ? (-LLONG_MIN) : 1;
static int fs77 = 0 && ((SYS_OVF));
static int fs78 = 1 ? 0 : (1 ? INT_MAX + 1 : 0);
static signed char fs79[2] = { 1, (SYS_OVF) };
static unsigned long fs80 = 1 ? 0 : 127;
static __int128 fs81 = (LLONG_MIN / -1);
static int fs82 = 0 && (((signed char)_Generic(0L, int: (1 << -1), default: (INT_MIN / -1))));
static unsigned short fs83 = 1 ? 0 : fkbig;
static int fs84 = 0 && ((1 << 31 >> 31));
static signed char fs85 = 1 ? 0 : __builtin_abs(70000);
static int fs86 = 0 && ((-1 << 1));
static int fs87 = 0 && ((1e308 * 10));
static long fs88 = 0 ? (-LLONG_MIN) : 1;
static _Bool fs89 = 1 ? 0 : ((char)300 + 0);
static int fs90 = 0 && ((-256));
enum { FE91 = (int)((long)E_ONE) };
static long long fs92 = 1 ? 0 : -1;
static long fs93 = (0.0 / 0);
static double fs94 = (1 << 30 << 2);
static short fs95[2] = { 1, ({ short t_ = ((1 << 31) - 1); t_; }) };
static short fs96 = 1 ? 0 : (1L << 31);
static long long fs97 = 1 ? 0 : (INT_MIN % -1);
static size_t fs98[2] = { 1, fkarr[1] };
static signed char fs99 = (ULLONG_MAX + 1);
static int fs100 = 0 && (1e4932L);
static unsigned short fs101 = 1e309L;
static unsigned long fs102 = 0 ? ({ unsigned long long t_ = 16777217.0L; t_; }) : 1;
static __int128 fs103[2] = { 1, (0x7fffffff + 0x7fffffff) };
static size_t fs104 = SYS_ID(INT_MAX + 1);
static int fs105 = 0 && (((short)(1 << 20)));
enum { FE106 = (int)((INT_MIN - 1) == (offsetof(struct S, a) + 1)) };
static unsigned fs107 = 1 ? 0 : (1LL << 64);
static float fs108 = 1 ? 0 : (0.0 / 0);
static unsigned fs109 = 1 ? 0 : (SHRT_MAX * SHRT_MAX * 4);
static unsigned long long fs110 = 1 ? 0 : (-(-2147483647 - 1));
static int fs111 = 0 && (((1 << 31) - 1));
static int fs112 = 0 && ((0.0 / 0));
static int fs113 = 0 && ((1 / 0));
static _Bool fs114 = 1 ? 0 : (SYS_OVF);
static double fs115 = 1;
static unsigned char fs116 = 1 ? 0 : '\xff';
static int fs117 = 0 && ((1 << 32));
static unsigned fs118 = (-1e308 * 10);
static short fs119 = (INT_MAX * 2);
static __int128 fs120 = E_NEG;
static int fs121 = 0 && ((-INT_MIN));
static int fs122 = 0 && ((1L << 63));
static unsigned char fs123 = 1 ? 0 : (INT_MAX + 1);
static unsigned char fs124 = 0 ? (0 && 1 / 0) : 1;
static int fs125 = 0 && (32768);
static int fs126 = 0 && ((-INT_MIN));
static double fs127 = 0 ? (ULLONG_MAX + 1) : 1;
static unsigned long long fs128 = (2 << 30);
static unsigned long long fs129 = SYS_ID(INT_MAX + 1);
static int fs130 = 0 && (4294967296);
static unsigned short fs131 = (INT_MIN * -1);
static unsigned fs132 = (1 << 31 >> 31);
static unsigned long long fs133 = (-INT_MIN);
static double fs134[2] = { 1, 1.0L };
static unsigned short fs135 = 1 ? 0 : (-(-2147483647 - 1));
static unsigned fs136 = 1 ? 0 : (1.0 / 0);
static unsigned short fs137 = 0 ? (INT_MIN >> 32) : 1;
static signed char fs138 = __builtin_llabs(-300);
static long long fs139 = 1 ? 0 : (U_OVF);
static long long fs140 = (~INT_MIN);
static int fs141 = 0 && (2.5L);
static unsigned fs142 = 0 ? SYS_ID(INT_MAX + 1) : 1;
enum { FE143 = (int)(1LL << 63) };
void fn1(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  s_v_unsigned_char((LLONG_MAX * 2));
  g_i = (int)sizeof(fkarr[1]) + (char)_Alignof(unsigned);
  g_af += (((1 << 31) - 1) << -129);
  v_unsigned_long = (long double)1e300;
  v_unsigned_long = 1 ? fkneg : g_vs;
  bf1.f = bf1.f << 1;
  v_unsigned_short -= __builtin_llabs(70000);
  bf2.f *= 2.5L;
  v_unsigned___int128 = _Generic(g_c, short: ({ _Bool t_ = __builtin_choose_expr(0, -1, -129); t_; }), char: g_d, int: _Generic(1.0, char: __builtin_labs(INT_MIN), default: pc[1]), default: '\xff');
  bf15.f = 0;
  { char l_ = (1 << 30 << 2); (void)l_; }
  v_unsigned_long_long <<= g_c;
  g_af = _Generic(g_s, int: (0.0 / 0), short: g_i, unsigned char: 1e10, default: _Generic(1, long: g_d, long double: g_l, default: ((short)(1 << 20))));
  g_i = (-(-1 << 1)) < g_sz;
  v__Bool = __builtin_ctz(p);
  g_ac -= ({ long t_ = _Generic(1.0, float: cvp, default: kcf); t_; });
  bf7.f = -bf7.f;
  g_i = 0 || (v_unsigned_long_long = (1 << -1));
  s_v_unsigned_long((1 << __builtin_parity(p)));
  v_short = _Generic(g_f, float: 1e-50, char: kneg, long: g_vs, default: (-kneg));
  v_enum_E = 1 ? _Generic((short)1, long: (__builtin_bswap32(kc) * -32769)) : ((-1 >> 64) * (1e308 * 10));
  v_double = ((double)1.0L);
  v_unsigned_long = __builtin_ctz(1);
  bf18.f |= 2147483647;
  g_i = (int)sizeof(g_l) + (short)_Alignof(double);
  { long long l_ = _Generic(g_i, unsigned: ({ short t_ = (3 << 30); t_; }), long: ((offsetof(struct S, b) + 1000) ? (LLONG_MAX * 2) : (1 << 33)), unsigned char: ((char)g_ai), default: (1u >> 40)); (void)l_; }
  v_float = __builtin_expect(0x1ff, 0);
  g_uc = kv & 1;
  v_unsigned_long_long = kbig;
  s_v_unsigned_long(g_ld);
  v_int = (1 << 31 >> 31);
  v_int = __builtin_expect(1 << 31, 1);
  v_long = ((float)2147483647);
  v___int128 += ({ unsigned char t_ = ({ double t_ = (SHRT_MAX * SHRT_MAX * 4); t_; }); t_; });
  v__Bool = _Generic(g_l, short: 255, unsigned char: (0.0 / 0), default: (1 ? INT_MAX + 1 : 0));
  g_i = (int)sizeof(__builtin_constant_p(~0)) + (short)_Alignof(enum E);
  s_v_unsigned_long(__builtin_object_size(p_ptr, 0));
  v_size_t = (fku - karr[2]);
  v___int128 -= (0u - 1);
  v_unsigned_long = ((long double)1e-320);
  g_vs += g_e;
  g_i = (int)sizeof(kbig) + (int)_Alignof(unsigned long long);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn2(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  { unsigned short l_ = karr[0]; (void)l_; }
  v_size_t = __builtin_abs(LLONG_MIN);
  { enum E l_ = -1.5; (void)l_; }
  { unsigned __int128 l_ = 300; (void)l_; }
  v_double += karr[1];
  v_unsigned___int128 <<= ((unsigned short)_Generic('a', char: (1 << 31), unsigned: (0 - 1u), default: (1u << 32)));
  g_i = (int)sizeof(__builtin_llabs(-300)) + (int)_Alignof(double);
  v_double = _Generic(g_c, unsigned char: *pc, char: ((U_OVF) ? __builtin_clz(0x80) : _Generic(g_i, unsigned char: (__builtin_constant_p(p) ? 70000 : -300), default: kst.m)), int: 0, default: g_f);
  s_v_signed_char(g_u);
  { unsigned long long l_ = g_d; (void)l_; }
  g_uc = kss >> fkarr[1];
  g_uc = kn | kc;
  v_enum_E = g_i ? (__builtin_constant_p(3) ? 70000 : 1) : ({ long double t_ = -1; t_; });
  g_i = g_c == kc;
  v_long_double = ({ int t_ = (-INT_MIN); t_; });
  v_long_double += *pc;
  bf8.f = -1;
  v_short = (1u >> 40);
  bf20.f *= kss;
  g_i = (1 << -1) >= p;
  g_af += __builtin_object_size(&g_i, 2);
  g_i = 32768 < g_u;
  v_size_t = ((long double)127);
  v_long_double = (1.0L & (-1 << 31));
  v_unsigned___int128 = _Generic(g_i, long: kst.m, double: kcf, default: g_d);
  g_i = 0 && (v_long = (INT_MAX + 1));
  { unsigned l_ = (INT_MAX + 1); (void)l_; }
  g_uc = cup + E_BIG;
  v_double = _Generic(g_f, long double: ((long)-1), default: _Generic(g_d, long double: _Generic(g_c, long double: (INT_MAX + 1), double: (1 << 30 << 2), unsigned char: (1LL << 64), default: (1 << __builtin_clz(2))), double: __builtin_ffsl(0x80), default: (3 << 30)));
  v__Bool = g_i ? __builtin_object_size(&g_i, 0) : __builtin_abs(INT_MIN);
  g_af += 32767;
  v_size_t -= (__builtin_types_compatible_p(long, signed) << 31);
  v_size_t = 0 ? 1e4000L : ((char)-2147483648);
  v__Bool = _Generic(g_l, unsigned: (kn & 0xff), long double: _Generic(g_c, char: (offsetof(struct S, arr[100]) << -1), long double: (g_u >> __builtin_ffs((1u << 31))), unsigned char: (__builtin_ffsl(2) ? __builtin_expect(300, 1) : -128), default: _Generic(g_u, long double: (LLONG_MAX * 2), long: -2147483648, double: E_BIG, default: ksc)), default: g_s);
  g_i = 0 || (v_double = U_BIGLD);
  g_i = g_d >= g_u;
  g_uc = karr[2] << 8;
  { signed char l_ = (-1 << 31); (void)l_; }
  v_long_long |= ({ short t_ = (__builtin_types_compatible_p(char, char) - 32); t_; });
  { long double l_ = (INT_MAX * 2); (void)l_; }
  v_char = _Generic(1.0, unsigned: (__builtin_constant_p(1) ? -1 : 0));
  v_long_long = _Generic(1, long double: karr[0], default: cvp);
  g_ai = kuc;
  v_long_double = ((double)-129);
  v_unsigned_long_long = g_i ? g_i : (kc + 1);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn3(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_float = _Generic(g_l, unsigned: (kc + 1), float: _Generic(g_l, long double: __builtin_clrsb(2), default: __builtin_expect(300, 1)), long: (1 >> -1), default: (0 ? 1 / 0 : 5));
  g_i = 1 && (v_long = ((char)300 + 0));
  g_vuc -= ({ unsigned char t_ = fk; t_; });
  v__Bool = _Generic(kc, int: (1e4000L ? -1.5 : _Generic(g_u, long: (__builtin_types_compatible_p(char, int) << 300), default: (1L << 63))), double: g_uc, default: (-(-2147483647 - 1)));
  switch (g_u) { case (-1e308 * 10): break; default: break; }
  g_i = E_ONE < g_ul;
  g_uc = (kc + 1) + fkst.m;
  g_i = (int)sizeof(3.5e38) + (short)_Alignof(long);
  { enum E l_ = __builtin_choose_expr(1, g_i, -129); (void)l_; }
  s_v__Bool(({ unsigned short t_ = (-(1LL << 63)); t_; }));
  g_i = 1 && (v_long = ({ int t_ = (1e309L >> g_d); t_; }));
  g_i = 1 && (v_char = g_uc);
  v_long_long = 1;
  s_v_signed_char(karr[2]);
  s_v_long((0 ? 1 / 0 : 5));
  g_uc = kneg - ksc;
  v_enum_E += karr[0];
  s_v_unsigned_long(ks);
  g_ai -= __builtin_constant_p(cp);
  g_i = 0 && (v__Bool = ({ int t_ = (((1 << 31) - 1) / kn); t_; }));
  g_i = (-kneg) != g_ull;
  g_i = (int)sizeof(({ float t_ = g_uc; t_; })) + (char)_Alignof(enum E);
  v_enum_E = _Generic(1.0, int: g_vs);
  bf14.f ^= -1;
  s_v_unsigned_long(0x1p128L);
  v___int128 = 1 ? g_f : ((-(-2147483647 - 1)) ? (offsetof(struct S, arr[0x7fffffff]) + 1) : cp);
  bf12.f = -bf12.f;
  v_float = _Generic(g_ld, unsigned: ((short)L'\xffff'), default: _Generic((char)0, char: _Generic(1.0, unsigned: kbig, double: g_ai, short: (3 << 30), default: -2147483648), long: fkst.m));
  g_i = __builtin_expect(-1, 1) != g_ull;
  s_v_long((-(-1 << 31)));
  switch (g_c) { case -1: break; default: break; }
  switch (g_c) { case (65536 * 65536): break; default: break; }
  v_long_double += _Generic(1.0, float: (3 << 30), default: _Generic(kc, long double: (1 << 33), char: kuc, default: fkbig));
  bf10.f |= 2;
  g_ai = karr[0];
  v_float = __builtin_choose_expr(0, -1, 1e10);
  v___int128 = 1 ? (__builtin_ctzll(INT_MIN) ^ ((1LL << 64) ? (1L << 31) : __builtin_llabs(-300))) : fkbig;
  v_int = 1 ? karr[2] : pc[1];
  bf17.f = (-kll);
  g_vs -= _Generic(g_ld, float: _Generic(g_d, short: kll, int: __builtin_clrsb(1), char: (-1 >> 64), default: -2147483648), long double: __builtin_object_size(g_p, 0), char: (kc + 1));
  { char l_ = g_ld; (void)l_; }
  g_i = bf22.f + 1;
  v_long = (_Generic(g_u, long: (1 || 1 / 0)) + karr[2]);
  v_unsigned_short = ((long double)4294967296);
  { unsigned long l_ = (1.0 / 0); (void)l_; }
  s_v_size_t(__builtin_bswap16(8));
  g_uc = fku - kuc;
  v_float = kst.m;
  v_unsigned_long_long = ((char)300 + 0);
  bf14.f -= (-((__int128)4611686018427387904 << 64 | 1ULL));
  s_v_unsigned_char(E_NEG);
  v_unsigned_short = _Generic(g_l, long: (-1 << __builtin_ctzll((1u << 31))), long double: _Generic(1.0, long double: __builtin_bswap16(0)), unsigned char: __builtin_choose_expr(0, g_i, -129), default: 0.0);
  v__Bool = g_i ? (255 << 24) : (1 << __builtin_ctz(0));
  v_signed_char = _Generic(g_i, long double: ((1 << 31) - 1), double: *pc, unsigned char: (0.0 / 0), default: ks);
  { unsigned char l_ = 1e-50; (void)l_; }
  { signed char l_ = ksc; (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn4(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_long_long = _Generic('a', double: __builtin_object_size(&g_i, 1));
  v_unsigned_short = (-((char)300 + 0));
  g_i = (int)sizeof((-g_vs)) + (short)_Alignof(int);
  switch (g_u) { case (1 % 0): break; default: break; }
  g_uc = E_NEG - fkneg;
  g_i = __builtin_constant_p(255) != g_sz;
  v_short = __builtin_clrsb((g_u | 1));
  g_i = (int)sizeof(g_ai) + (short)_Alignof(long);
  g_i = bf23.f + 1;
  { unsigned char l_ = (-(-2147483647 - 1)); (void)l_; }
  v_enum_E -= (-_Generic(kc, int: (__builtin_types_compatible_p(int, signed) - 31), unsigned: fku, long double: (__builtin_types_compatible_p(int, int) - -1), default: L'\xffff'));
  v__Bool = (-_Generic((short)1, long: 0x1p64L, unsigned char: __builtin_ffsl(g_u), default: (INT_MIN / -1)));
  g_i = 1 || (v_long_double = (-kneg));
  v_unsigned_char = ((float)2147483647);
  v_unsigned_long_long = ((float)1e-50);
  g_af = _Generic(g_i, long double: g_s, long: __builtin_labs(LLONG_MIN), default: (1LL << 63));
  bf2.f ^= (LLONG_MAX * 2);
  g_i = 1 || (v_size_t = fku);
  g_i = (255 << 24) != p;
  bf4.f |= 67108864;
  v_unsigned___int128 = 0 ? (g_u == ((1 << 31) - 1)) : (1L << 63);
  g_uc = kst.u >> fku;
  g_i = ksc < g_ull;
  v_unsigned_char = ((float)2147483648);
  s_v_long_long(({ enum E t_ = kst.u; t_; }));
  v_double = 2147483648;
  v_unsigned___int128 = g_i ? _Generic((char)0, char: (fkarr[1] == kcf), float: (1 << -1), long double: p, default: (offsetof(struct S, arr[100]) << 20)) : (-1 << 1);
  { unsigned __int128 l_ = __builtin_bswap64(3); (void)l_; }
  bf1.f += 31;
  g_i = (int)sizeof(_Generic(g_ld, float: (long double)1e300, unsigned char: (128 ? (0x7fffffff + 0x7fffffff) : kneg))) + (int)_Alignof(unsigned __int128);
  v_unsigned_short = g_i ? (~INT_MIN) : 0x1p127L;
  switch (g_i) { case (0 - 1u): break; default: break; }
  v___int128 = g_i ? __builtin_choose_expr(0, g_i, 1e10) : (INT_MAX * 2);
  v_unsigned_long = (-({ unsigned char t_ = (offsetof(struct S, b) + -1); t_; }));
  v_long = _Generic(g_f, float: 127, long: karr[0], long double: -2147483648);
  v_unsigned_long_long = ((long double)1e-320);
  v_double = g_i ? (-(-2147483647 - 1)) : ((1 << 31 >> 31) * (SHRT_MAX * SHRT_MAX * 4));
  v_signed_char = g_i ? (((-1 >> 64) / SYS_ID(INT_MAX + 1)) ? __builtin_constant_p(255) : __builtin_constant_p(2)) : ((-(-2147483647 - 1)) == (0.0 / 0));
  v_unsigned___int128 = _Generic(g_i, long: (1e10 * fkneg), short: (INT_MIN * -1), long double: ((1u << 32) < (~INT_MIN)), default: fkst.m);
  v_signed_char = ((float)16777217.0L);
  g_i = (int)sizeof(((long long)__builtin_ctz(1))) + (int)_Alignof(long long);
  g_i = (int)sizeof(({ unsigned long long t_ = g_e; t_; })) + (int)_Alignof(unsigned long);
  bf2.f = 1;
  v_char = ((float)1.5);
  { __int128 l_ = 4294967296; (void)l_; }
  g_i = (int)sizeof(1e10) + (int)_Alignof(float);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn5(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = kul & karr[2];
  v_unsigned_short = ((long double)0x1p64L);
  v_long_double += (ULLONG_MAX + 1);
  bf6.f <<= 0;
  g_i = ((int)__builtin_ctzll(g_u)) != g_sz;
  v_unsigned___int128 = ((float)32768);
  g_i = (int)sizeof(128) + (char)_Alignof(double);
  s_v___int128(__builtin_llabs(LLONG_MIN));
  g_aus += L'\xffff';
  g_i = 1 && (v_signed_char = -2147483648);
  g_i = (int)sizeof(((65536 * 65536) || ({ double t_ = (1e308 * 10); t_; }))) + (int)_Alignof(short);
  switch (g_u) { case 300: break; default: break; }
  switch (g_i) { case -1: break; default: break; }
  v_unsigned___int128 = 1 ? (__builtin_types_compatible_p(char, int) << 32) : 2147483648;
  v__Bool = (LLONG_MIN / -1);
  g_uc = E_BIG + kst.u;
  s_v_double((((-1 << 1) / (0x7fffffff + 0x7fffffff)) << cvp));
  v___int128 = L'\xffff';
  g_ai -= _Generic(g_u, long double: (kbig * 2), default: fkarr[1]);
  bf14.f *= 170141183460469231731687303715884105728;
  v_char *= (-1 >> 64);
  g_i = (int)sizeof((1 << 33)) + (char)_Alignof(double);
  s_v_size_t((LLONG_MAX + 1));
  g_i = kll != p;
  bf21.f++;
  { unsigned short l_ = ((char)(__builtin_constant_p(cp) ? 70000 : 0)); (void)l_; }
  v_unsigned = _Generic((char)0, float: E_BIG, unsigned char: (g_ld + kneg));
  g_i = (65536 * 65536) >= kc;
  v_unsigned_long = g_c;
  g_i = bf0.f + 1;
  v_signed_char = (-_Generic(kc, double: (0 ? 1 / 0 : 5), unsigned char: g_l, default: (255 << 24)));
  bf23.f *= 2;
  s_v_long(({ long t_ = ((-1 >> 64) + fku); t_; }));
  g_i = 0 && (v__Bool = _Generic(g_c, short: ((256 << 24) ? (__builtin_constant_p(kc) ? 70000 : 0) : (g_uc << __builtin_clz(3))), long: (1 << 33), default: _Generic(g_f, unsigned char: kneg, default: (1 << -1))));
  g_i = (LLONG_MIN / -1) == kc;
  g_i = 0 && (v_long = pc[1]);
  g_i = ((__builtin_popcount(0x10) % (0.0 / 0)) ? (kst.m / (-INT_MIN)) : ((INT_MAX + 1) >> (ULLONG_MAX + 1))) != g_sz;
  v_long = ((float)1e-320);
  v_size_t = _Generic('a', int: (256 << 24));
  v_unsigned_long_long = 0 ? (INT_MIN >> 32) : __builtin_choose_expr(0, 1.5, -129);
  g_i = (kc << 2) != g_sz;
  v_signed_char = 0 ? _Generic(g_f, long: (0x7fffffff + 0x7fffffff), char: 2147483648, float: kul, default: karr[2]) : ((0u - 1) << (0 ? 1 / 0 : 5));
  v___int128 = ((long double)1e4000L);
  g_i = kbig == p;
  v_unsigned___int128 = _Generic((char)0, unsigned char: (1 << 31), char: pc[1], unsigned: (((signed char)g_s) ^ (0xff >> __builtin_clz(0x80))), default: kuc);
  switch (g_u) { case (1 << 30 << 2): break; default: break; }
  { short l_ = (1u << 32); (void)l_; }
  v_int *= kul;
  switch (g_s) { case (1LL << 63): break; default: break; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn6(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_char = g_i ? (LLONG_MAX * 2) : kss;
  g_i = 0 >= cup;
  { unsigned l_ = E_NEG; (void)l_; }
  v_unsigned_long_long = g_i ? (1 << __builtin_ffs((g_u | 1))) : 65536;
  v_unsigned_long_long = fk;
  g_i = (int)sizeof(__builtin_ctz(g_i)) + (int)_Alignof(unsigned long);
  g_aus -= _Generic(kc, float: __builtin_object_size(g_p, 0), double: (1L << 31), default: (1 << __builtin_clz(kc)));
  s_v_signed_char((INT_MIN * -1));
  switch (g_i) { case (1 / 0): break; default: break; }
  v_long = 1 ? ({ int t_ = ((LLONG_MIN / -1) % karr[2]); t_; }) : (kn & 0xff);
  s_v_unsigned_long((~INT_MIN));
  g_i = __builtin_ctzl(8) != g_ull;
  s_v_short(kn);
  g_i = __builtin_constant_p(255) != g_u;
  v_unsigned_long = (-1e308 * 10);
  v_long = kll;
  g_i = 1 || (v_unsigned_long_long = ({ unsigned short t_ = cp; t_; }));
  s_v_unsigned_short((({ signed char t_ = 1; t_; }) << (-(-2147483647 - 1))));
  switch (g_u) { case (INT_MIN % -1): break; default: break; }
  v_double = (g_s ? __builtin_parity(kc) : 0x1p-150L);
  s_v_short(kss);
  v_long_long = (0u - 1);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn7(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  switch (g_u) { case (-INT_MIN): break; default: break; }
  v_float = g_i ? (((65536 * 65536) ? -32769 : kst.m) & -1.5) : (1 << 31);
  g_uc = karr[1] | (kn & 0xff);
  switch (g_u) { case (SYS_OVF): break; default: break; }
  switch (g_s) { case (1.0 / 0): break; default: break; }
  g_i = (int)sizeof((1 / 0)) + (char)_Alignof(float);
  v_long_double = ((double)1.5);
  { unsigned char l_ = (offsetof(struct S, b) << -1); (void)l_; }
  g_uc = bf17.f;
  v_unsigned_long = _Generic(g_f, unsigned char: 1e4932L, double: g_ld);
  switch (g_s) { case (65536 * 65536): break; default: break; }
  g_i = 1 || (v_unsigned___int128 = E_NEG);
  v_char = __builtin_abs(g_i);
  v___int128 = (INT_MIN % -1);
  g_i = __builtin_choose_expr(0, -1, 300) < p;
  g_vuc = (1 << __builtin_popcount(255));
  { long long l_ = L'\xffff'; (void)l_; }
  bf2.f *= -1;
  v_double = E_BIG;
  v_char = ((float)127);
  switch (g_uc) { case ((char)300 + 0): break; default: break; }
  { int l_ = kuc; (void)l_; }
  bf14.f = 170141183460469231731687303715884105728;
  { __int128 l_ = (_Generic(1u, unsigned: (SHRT_MAX * SHRT_MAX * 4), int: 0x1p-150L, short: (1L << 31), default: (INT_MAX * 2)) ^ (-(0 && 1 / 0))); (void)l_; }
  g_i = g_e < p;
  v_unsigned_long_long = ((double)0.0);
  { __int128 l_ = ({ signed char t_ = 32768; t_; }); (void)l_; }
  bf23.f = bf23.f << 1;
  { size_t l_ = fkarr[1]; (void)l_; }
  v_short = 1e-50;
  g_i = (-1e-50) >= g_ull;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn8(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = (int)sizeof((LLONG_MIN / -1)) + (char)_Alignof(unsigned short);
  v_unsigned = 4294967296;
  g_i = bf10.f < 0;
  g_i = 1 && (v_unsigned = (g_f | 32768));
  g_i = (int)sizeof(__builtin_clz(0u)) + (char)_Alignof(_Bool);
  { signed char l_ = E_NEG; (void)l_; }
  { _Bool l_ = fkneg; (void)l_; }
  { unsigned long long l_ = (INT_MIN >> 32); (void)l_; }
  v_long = (1 || 1 / 0);
  g_i = (__builtin_expect(1 << 31, 1) ? _Generic(1u, unsigned char: (3 << 30), float: kcf, char: (INT_MIN - 1), default: (INT_MIN % -1)) : karr[2]) == g_sz;
  g_i = 1 || (v_int = *pc);
  g_i = (-kneg) == cup;
  g_i = (int)sizeof(kul) + (int)_Alignof(unsigned long);
  g_i = 0 && (v_double = (__builtin_bswap32(3) ? kll : (1 << __builtin_ffs(kn))));
  g_i = 1 && (v_unsigned___int128 = ('\xff' < (__builtin_ffs(0) || (LLONG_MIN / -1))));
  g_af = (1.0 / 0);
  v_size_t = ((long double)-128);
  s_v___int128(karr[0]);
  v_long -= fku;
  v_char = ((unsigned long long)(-1 << 1));
  { unsigned __int128 l_ = ((kc << 2) && (g_e - __builtin_popcount(0u))); (void)l_; }
  g_i = 1 && (v_int = (LLONG_MAX * 2));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn9(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_int = kn;
  g_i = (255 << 24) < g_ul;
  v_unsigned -= __builtin_ctzl(0xffffffff);
  g_i = 1 || (v_float = (256 << 24));
  g_aus = _Generic(g_i, double: ((__builtin_constant_p(kc) ? 300 : -300) + g_ai), unsigned: (256 << 24), default: __builtin_clz(0u));
  { _Bool l_ = -32769; (void)l_; }
  g_vs = cvp;
  { unsigned __int128 l_ = (65536 / _Generic(g_s, long: (1e308 * 10), long double: __builtin_object_size(g_p, 2), default: ((1 << 31) - 1))); (void)l_; }
  v_unsigned_short = _Generic(g_d, float: _Generic(1u, unsigned char: 1e-50, short: (UINT_MAX + 1)), int: fkneg);
  { __int128 l_ = (1 << 33); (void)l_; }
  v_int = ((65536 * 65536) ? 32768 : (1 ? INT_MAX + 1 : 0));
  { size_t l_ = (~INT_MIN); (void)l_; }
  v_float = ((long double)-0.0);
  bf4.f *= 67108864;
  v_long /= _Generic(1.0, char: (offsetof(struct S, arr[0x7fffffff]) + 1000), default: (g_i << __builtin_popcount(~0)));
  g_i = 1 && (v_int = (1u << 32));
  v___int128 = ((double)1.5);
  g_i = (int)sizeof(_Generic(g_u, long double: (__builtin_types_compatible_p(char, char) + 8), double: 16777217.0L, unsigned: (-0.0 ? 0x1p127L : (UINT_MAX + 1)), default: SYS_BIGLD)) + (short)_Alignof(unsigned long long);
  v_double = g_i;
  v_long_long = _Generic(1, unsigned char: __builtin_bswap32(g_i), long: 128, default: 127);
  g_uc = *pc & kneg;
  switch (g_uc) { case (1e308 * 10): break; default: break; }
  g_aus = ({ unsigned long long t_ = (1 % 0); t_; });
  g_uc = kcf + karr[1];
  g_i = 1 || (v_unsigned_long = (UINT_MAX + 1));
  g_i = (int)sizeof(({ unsigned t_ = __builtin_bswap16(8); t_; })) + (char)_Alignof(size_t);
  v_signed_char = ((float)2147483648);
  v_long = ((double)1e40);
  v___int128 = cup;
  v_signed_char = ((1 << 32) | (0 - 1u));
  bf18.f &= 0;
  v__Bool = (-karr[0]);
  { unsigned long l_ = kstat; (void)l_; }
  v_size_t = fkbig;
  g_uc = cvp & *pc;
  g_i = 0 && (v_long = (-__builtin_expect(70000, 1)));
  s_v_double(fkarr[1]);
  v_unsigned_short = (1 << 31);
  g_i = bf4.f < 67108864;
  { _Bool l_ = (LLONG_MAX + 1); (void)l_; }
  { long double l_ = ksc; (void)l_; }
  g_i = (__builtin_ffs(1) ? (1 << -1) : kst.u) != p;
  v_unsigned___int128 = g_i ? (__builtin_object_size(p_ptr, 1) % fkst.m) : cvp;
  bf7.f <<= 128;
  v_long_long = ((float)16777217.0L);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn10(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = bf8.f;
  s_v_signed_char(1e30L);
  switch (g_i) { case (1L << 31): break; default: break; }
  v_size_t = ((float)4294967296);
  { _Bool l_ = kbig; (void)l_; }
  g_ac = ((char)_Generic(1u, unsigned char: (1u << 32), double: (65536 * 65536), default: (-(-2147483647 - 1))));
  s_v_float(fkarr[1]);
  v_float += 1.5;
  v_size_t = g_i ? 1.5 : kll;
  g_uc = bf3.f;
  s_v_unsigned_char(((short)(1 << 20)));
  bf8.f ^= 0;
  v_int = g_i ? (1.0 / 0) : 127;
  g_i = (128 ^ ({ long double t_ = __builtin_choose_expr(1, 70000, g_s); t_; })) != g_ull;
  s_v_long_long(256);
  g_i = (1 << 31) != g_u;
  v_double = ((float)0xffffffffffffffff);
  g_uc = kst.m << E_NEG;
  g_i = bf14.f < -2;
  g_uc = fk * E_ONE;
  g_i = (int)sizeof(g_s) + (char)_Alignof(signed char);
  bf0.f -= E_NEG;
  switch (g_i) { case (2 << 30): break; default: break; }
  v_enum_E = g_i ? _Generic(1u, unsigned char: fkarr[1], long: karr[1], long double: g_vs, default: (-((1 << 31) - 1))) : ((INT_MIN * -1) << (-LLONG_MIN));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn11(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_float = -32769;
  v_unsigned_char = 1 ? (kc + 1) : 16777217.0L;
  v_signed_char |= 1e-50;
  v_unsigned -= ({ float t_ = (1 << -1); t_; });
  { long long l_ = __builtin_llabs(g_i); (void)l_; }
  v_unsigned_char = (long double)1e300;
  bf10.f *= (karr[2] ? fkneg : (65536 * 65536));
  g_i = ({ char t_ = (0x1p64L & fkneg); t_; }) < cup;
  v_float = 0 ? _Generic(g_u, float: __builtin_bswap32((g_u | 1)), default: __builtin_expect(70000, 1)) : ksc;
  g_i = 0 != g_ul;
  g_i = (int)sizeof((kuc % ((INT_MAX * 2) | (INT_MIN >> 32)))) + (short)_Alignof(short);
  v_size_t = (ULLONG_MAX + 1);
  g_i = (int)sizeof(((-(0 && 1 / 0)) ? (1u << 32) : ((LLONG_MIN / -1) | karr[1]))) + (char)_Alignof(unsigned long long);
  v_unsigned_char = g_vs;
  g_uc = kll << (kn & 0xff);
  g_i = bf23.f + 1;
  g_i = 32767 != cup;
  v_unsigned_short = (1u >> __builtin_ffs(8));
  bf1.f = 32;
  v__Bool = 0 ? _Generic((char)0, float: (-1 >> __builtin_ctz(p)), long double: ((1 << -1) ? 0xffffffffffffffff : (0.0 / 0)), default: (g_i < (offsetof(struct S, c) + 1))) : (SYS_OVF);
  v_unsigned_char = kn;
  v_short = 1e309L;
  bf16.f -= 255;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn12(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  { unsigned l_ = (__builtin_constant_p(3) ? -1 : g_c); (void)l_; }
  bf23.f |= 128;
  bf23.f -= 127;
  v_char = (offsetof(struct S, b) + 20);
  v_char = 0 ? _Generic(1, int: (-1 >> 64), default: (1u >> 40)) : (kc << 2);
  g_i = 1 || (v_enum_E = (LLONG_MAX * 2));
  v_char = _Generic(g_l, short: (_Generic(g_l, float: g_ld, char: (0x7fffffff + 0x7fffffff), default: 0x1p127L) == g_s), int: cup, double: __builtin_expect(1 << 31, 1), default: kneg);
  v_float = ((1LL << 63) ? __builtin_bswap16(g_i) : ((1u << 32) ? fkneg : (INT_MIN * -1)));
  v_unsigned = _Generic(g_ld, double: _Generic((short)1, unsigned char: (-LLONG_MIN), float: (1 << 31 >> 31), default: (1 % 0)));
  v_unsigned_long -= (kst.m ^ __builtin_object_size(g_arr, 2));
  { unsigned __int128 l_ = ({ unsigned long long t_ = 32767; t_; }); (void)l_; }
  switch (g_s) { case (INT_MIN - 1): break; default: break; }
  v_unsigned___int128 = cp;
  g_uc = kst.u + kll;
  g_uc = kll & *pc;
  bf8.f *= -2;
  g_uc = kv << E_BIG;
  bf4.f &= -1;
  bf9.f ^= 1;
  v_long = _Generic(g_ld, short: __builtin_bswap32(3), float: kc, unsigned char: (offsetof(struct S, arr[100]) + 1), default: 1e-50);
  v_unsigned_short = _Generic('a', unsigned: (-1 << 1), double: (-(-2147483647 - 1)), unsigned char: fkneg);
  g_i = bf19.f < 1;
  v_unsigned_long = 1 ? _Generic(g_l, float: __builtin_constant_p(0x80), default: kuc) : _Generic(g_d, int: (255 << 24), float: kbig, char: (1 << __builtin_parity(0x80)), default: g_d);
  s_v_short((SHRT_MAX * SHRT_MAX * 4));
  g_uc = fk | kstat;
  v_signed_char = __builtin_bswap32(8);
  v_double = ((double)0x1p64L);
  g_i = 1 || (v_signed_char = (1 ? INT_MAX + 1 : 0));
  v_long_long = (__builtin_constant_p(cp) ? -1 : 0);
  g_uc = kv & E_ONE;
  s_v_unsigned_char(_Generic(1.0, unsigned: kn, default: (INT_MAX + 1)));
  bf21.f += (-((__int128)0 << 64 | 9223372036854775809ULL));
  bf19.f *= -2;
  v_long = ((float)1.5);
  v_int = __builtin_object_size(g_arr, 2);
  v_double = _Generic('a', double: __builtin_bswap16(0x100), default: (kstat << _Generic(g_l, float: (1 << 33), unsigned char: cvp, char: fk, default: (INT_MIN - 1))));
  g_uc = cvp | pc[1];
  v_unsigned_long = 0 ? __builtin_ctz(0x10) : ((-1 << 1) | E_ONE);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn13(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  s_v__Bool(1e4932L);
  v_double = _Generic(g_c, int: 0xffffffffffffffff, short: karr[2]);
  g_i = 1e-50 < kc;
  g_i = 1e309L == cup;
  s_v_double(256);
  { float l_ = (kc << 2); (void)l_; }
  g_b = bf1.f == 0;
  { unsigned __int128 l_ = __builtin_ffsl(8); (void)l_; }
  g_uc = kneg | karr[1];
  v_unsigned_long = 0 ? (1 << 33) : (0x7fffffff + 0x7fffffff);
  bf7.f += -65;
  v_unsigned = ((float)1.5);
  g_i = (int)sizeof(({ unsigned short t_ = (kn & 0xff); t_; })) + (short)_Alignof(double);
  v_unsigned_short = g_i ? cp : cvp;
  s_v_signed_char((((U_OVF) ? (1 % 0) : 0x1p128L) ^ ((INT_MIN - 1) && (1.0 / 0))));
  { size_t l_ = (1e39L * g_u); (void)l_; }
  g_i = (int)sizeof((ULLONG_MAX + 1)) + (short)_Alignof(unsigned __int128);
  v_unsigned_long_long = 1 ? _Generic(g_s, unsigned: __builtin_bswap64((1u << 31)), unsigned char: (256 << 24), char: fkbig, default: kbig) : 1.0L;
  bf19.f = bf19.f << 1;
  g_uc = kss & fkneg;
  g_i = ksc == cup;
  g_i = 1 && (v___int128 = __builtin_choose_expr(0, 1.5, -129));
  v_unsigned___int128 = _Generic(g_ld, unsigned char: _Generic(0L, char: 1e4932L, default: ((-1 << 1) ? __builtin_constant_p(g_u) : (1LL << 64))), default: SYS_ID(INT_MAX + 1));
  v_long_long <<= (-((signed char)E_BIG));
  v_unsigned_char = (-0.0 ^ (E_NEG % (-1 >> __builtin_ctzll(kc))));
  { unsigned char l_ = kss; (void)l_; }
  g_i = 0 || (v_unsigned_short = fkarr[1]);
  g_i = (int)sizeof(kcf) + (int)_Alignof(char);
  v_int = g_i ? __builtin_expect(g_i, 0) : (g_ull ? (~INT_MIN) : pc[1]);
  v_long_long = pc[1];
  v_enum_E = g_f;
  v_int = ((long double)65535);
  { long double l_ = g_s; (void)l_; }
  v__Bool = kuc;
  bf18.f <<= 2;
  g_ai = _Generic(1, int: (1.0 / 0));
  v_long_double = g_i ? cup : (offsetof(struct S, arr[100]) * -1);
  v_long_double += __builtin_expect(g_i, 1);
  v_unsigned_long = g_i ? __builtin_expect(70000, 1) : g_l;
  v_unsigned = (0 ? ((256 << 24) < (-1 << 31)) : 1.0L);
  g_i = 0 && (v_float = (({ short t_ = pc[1]; t_; }) ? ((UINT_MAX + 1) << (kc + 1)) : (-(-2147483647 - 1))));
  switch (g_s) { case (1 % 0): break; default: break; }
  { unsigned long long l_ = (fkneg ? (-(1 >> -1)) : (kbig * 2)); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn14(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_uc = bf12.f;
  v_unsigned_char = ((1 >> -1) ^ (ULLONG_MAX + 1));
  bf13.f &= -3;
  v__Bool -= g_c;
  g_i = g_ai != cup;
  s_v_short(((LLONG_MAX + 1) + 3.5e38));
  g_vuc = (SYS_OVF);
  g_i = (int)sizeof((1.0 / 0)) + (short)_Alignof(long);
  bf23.f &= 2;
  v_unsigned_char = __builtin_object_size(g_arr, 2);
  bf12.f += (kc + 1);
  g_i = 0 || (v_unsigned___int128 = 1.0L);
  switch (g_s) { case ((short)(1 << 20)): break; default: break; }
  { unsigned char l_ = (g_uc >> __builtin_ctzll(g_u)); (void)l_; }
  g_uc = fku << ks;
  g_i = (_Generic(g_ld, double: (offsetof(struct S, arr[0x7fffffff]) << 1000), unsigned char: (1 << __builtin_ffs(g_u)), char: __builtin_bswap64(p), default: kcf) ? kst.u : E_BIG) != g_i;
  g_i = _Generic(g_s, long: (kc + 1), int: (1 << __builtin_parity(0x80000000)), unsigned char: ({ float t_ = ksc; t_; })) != p;
  g_i = (0u - 1) == g_ull;
  g_i = 1 || (v_enum_E = __builtin_object_size(&g_i, 1));
  v_long = _Generic(kc, long double: ((short)(1 << 20)), float: __builtin_object_size(g_arr, 2), default: g_d);
  g_vs = 65536;
  g_i = (int)sizeof(_Generic(g_f, short: _Generic(g_s, float: kn, char: kuc, default: (INT_MIN >> 32)), int: ((LLONG_MIN / -1) ? (1e308 * 10) : (kbig * 2)), default: 4294967295)) + (short)_Alignof(__int128);
  v_long = fkst.m;
  s_v_unsigned(__builtin_choose_expr(1, 300, 300));
  v_unsigned_long = kv;
  g_i = g_i >= g_i;
  v_char = g_i ? _Generic((char)0, double: (256 << 24), default: (1e-320 | (LLONG_MAX + 1))) : (1.0 / 0);
  v_unsigned_long_long = 1 ? (2.5L * (255 << 24)) : ((255 << 24) / (1 << 31));
  { int l_ = _Generic('a', double: ({ long long t_ = kstat; t_; }), int: (UINT_MAX + 1), default: (g_ull | (1 << 33))); (void)l_; }
  v_double = ((double)255);
  g_i = bf18.f + 1;
  bf20.f |= 4294967295LL;
  g_i = (int)sizeof((1 >> -1)) + (int)_Alignof(size_t);
  v_int = ((double)0);
  v_unsigned_short = (__builtin_types_compatible_p(long, signed) - 8);
  g_i = (1e10 && ({ long long t_ = 255; t_; })) != g_ull;
  v_unsigned_long <<= __builtin_expect(300, 1);
  switch (g_c) { case (INT_MIN * -1): break; default: break; }
  g_i = __builtin_parity(2) < g_ull;
  g_uc = fk << cp;
  s_v_unsigned_long((_Generic((char)0, float: (65536 * 65536), default: g_f) || __builtin_popcount(1)));
  v__Bool = g_i ? (1 << 32) : (1.0 / 0);
  s_v_double(__builtin_ctz(p));
  g_vs -= _Generic(g_s, unsigned char: __builtin_expect(INT_MAX + 1, 1), char: (0x7fffffff + 0x7fffffff), default: _Generic(g_i, short: fkst.m, default: (offsetof(struct S, a) + 1)));
  v__Bool = 1e30L;
  g_i = (int)sizeof(_Generic(g_ld, unsigned char: karr[0], double: 2.5L, default: kst.m)) + (short)_Alignof(unsigned __int128);
  g_i = (int)sizeof((offsetof(struct S, b) * 1000)) + (char)_Alignof(_Bool);
  bf3.f ^= _Generic(g_l, double: ((unsigned long long)(1.0 / 0)), int: _Generic(1, double: kss, default: __builtin_bswap32(INT_MIN)), unsigned: _Generic(g_i, unsigned: g_f, char: (INT_MAX * 2), default: kst.m), default: E_BIG);
  g_i = (int)sizeof(1e309L) + (short)_Alignof(double);
  v_long_double = _Generic((short)1, float: 300, long double: 1e30L, double: ((INT_MAX + 1) & fk), default: __builtin_choose_expr(0, 300, 300));
  v_double = (offsetof(struct S, c) * 1000);
  switch (g_c) { case (1u >> 40): break; default: break; }
  s_v_unsigned_long(__builtin_llabs(g_i));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn15(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_unsigned_char = fku;
  { float l_ = (karr[0] ? fkst.m : _Generic('a', double: (1 % 0), long: (0.0 / 0), long double: (1u >> 40), default: g_l)); (void)l_; }
  v_unsigned = (_Generic(1.0, long: (256 << 24), default: (65536 * 65536)) + (-((1 << 31) - 1)));
  { unsigned l_ = (-_Generic('a', double: (3 << 30), char: (1.0 / 0), default: kll)); (void)l_; }
  v_float = ((long double)2147483647);
  g_uc = kc << fkneg;
  g_i = (int)sizeof(L'\xffff') + (int)_Alignof(int);
  v_char = 1 ? (-INT_MIN) : ((1 / 0) < g_ull);
  v_long_long -= (SYS_OVF);
  g_i = 0 || (v_long_double = (-1 >> __builtin_ffs(0x100)));
  { double l_ = (-1 << 31); (void)l_; }
  bf17.f ^= 268435456;
  v_unsigned = g_i ? '\xff' : g_ai;
  s_v_long((INT_MAX + 1));
  bf18.f = -bf18.f;
  g_i = _Generic(kc, long double: (-(-kneg))) == g_sz;
  v_unsigned_char = -1.5;
  bf18.f |= 2147483647;
  switch (g_c) { case (255 << 24): break; default: break; }
  v_float = __builtin_object_size(&g_i, 2);
  v_unsigned_short = g_i ? (offsetof(struct S, a) * 1000) : 2147483648;
  { unsigned short l_ = (__builtin_constant_p(cp) ? 70000 : -300); (void)l_; }
  bf21.f |= -9223372036854775808LL;
  v_double += (g_i & 256);
  v_float = _Generic(g_f, float: (_Generic(kc, unsigned: fkst.m, int: (1u >> 40), default: (ULLONG_MAX + 1)) << ((-(-2147483647 - 1)) << kss)), double: (-(0u - 1)), default: (karr[2] || (__builtin_types_compatible_p(int, char) * 300)));
  v_unsigned_long_long = _Generic(g_f, int: (1 << 32), unsigned char: kst.u, default: (1L << 31));
  switch (g_i) { case SYS_ID(INT_MAX + 1): break; default: break; }
  g_ac = fkarr[1];
  { float l_ = pc[1]; (void)l_; }
  g_i = 1 || (v_int = _Generic(g_i, double: ((1 << 31) ? (1u >> __builtin_popcount(cp)) : (1 << -1)), default: (__builtin_popcount(0u) ? __builtin_expect(INT_MAX + 1, 0) : karr[2])));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn16(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  switch (g_uc) { case (-(-2147483647 - 1)): break; default: break; }
  bf14.f <<= ((__int128)4611686018427387903 << 64 | 18446744073709551615ULL);
  bf0.f |= ((__int128)524287 << 64 | 18446744073709551615ULL);
  switch (g_uc) { case (0 && 1 / 0): break; default: break; }
  g_uc = (kbig * 2) - kv;
  switch (g_uc) { case (1L << 63): break; default: break; }
  g_i = 0 && (v_signed_char = (E_BIG >> E_NEG));
  g_i = (_Generic(g_l, char: (U_OVF), short: g_vs, double: (0u - 1)) ? (0.0 / 0) : (1 << __builtin_ffs(1))) != g_u;
  g_i = 0 || (v_size_t = _Generic(kc, unsigned char: (1 << 32), int: ((1 << 30 << 2) ^ 4294967295), float: ((short)(1 << 20)), default: ((1 << 31 >> 31) & g_s)));
  switch (g_u) { case (1 << 32): break; default: break; }
  bf6.f |= 2;
  v_unsigned_char = ((double)'\xff');
  v_unsigned = 0x1p128L;
  bf15.f &= 1;
  g_i = 1 && (v_char = (cup ? (-kuc) : __builtin_ctzl(3)));
  s_v_long_double((g_c + ((LLONG_MAX * 2) + (1 >> -1))));
  v_long_double = 1 ? kss : -2147483648;
  g_i = 1 && (v_float = kbig);
  { int l_ = (1 << -1); (void)l_; }
  v_unsigned_char = g_i ? -2147483648 : ((1 << 31) - 1);
  bf17.f |= 128;
  g_i = __builtin_choose_expr(1, -1, 300) == p;
  v_short = 0.0;
  bf10.f++;
  v_unsigned___int128 = ((-kneg) ? (-kneg) : (-(256 << 24)));
  v_long_double = 1 ? ((0 - 1u) ? (g_f ? g_u : (LLONG_MAX * 2)) : 1e-50) : pc[1];
  bf7.f <<= 64;
  bf14.f = ~bf14.f;
  v_unsigned___int128 = (1u >> __builtin_ctzll(0xffffffff));
  { _Bool l_ = (pc[1] ? 1e4000L : 1.0L); (void)l_; }
  { long long l_ = g_uc; (void)l_; }
  g_i = 0 || (v_unsigned_long = (((0 && 1 / 0) ? (LLONG_MIN / -1) : (kn & 0xff)) << cp));
  g_vuc = fkst.m;
  v_unsigned_char = __builtin_clz(3);
  switch (g_u) { case (65536 * 65536): break; default: break; }
  { long l_ = g_i; (void)l_; }
  v_unsigned_long_long = (kbig * 2);
  v_long_double = 0 ? g_ai : g_vs;
  v_signed_char = _Generic(kc, unsigned: -129, default: ({ int t_ = _Generic(kc, short: g_c, default: fkst.m); t_; }));
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn17(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  bf1.f = 1e-320;
  g_i = (int)sizeof(_Generic(1.0, long double: karr[1], short: 127, default: ((char)(LLONG_MAX + 1)))) + (char)_Alignof(double);
  v_unsigned_char = ((long double)-1);
  v_int /= -1.5;
  { unsigned l_ = (__builtin_types_compatible_p(char, unsigned) - 32); (void)l_; }
  v_unsigned_long = g_l;
  g_i = 0 && (v_char = (-1e308 * 10));
  v_signed_char += (-1 << 1);
  v_unsigned_char = 0 ? 1e-50 : __builtin_ffs(0x80000000);
  v_enum_E = 1;
  g_i = (int)sizeof(128) + (short)_Alignof(int);
  v_unsigned___int128 = kcf;
  v_double = ((long double)2.5L);
  g_uc = kst.m + fkst.m;
  v_unsigned_char = _Generic(g_f, long double: __builtin_expect(70000, 0), unsigned char: __builtin_expect(g_i, 0), unsigned: (long double)1e300, default: (INT_MAX + 1));
  g_ai = p;
  g_i = 0 || (v_short = (1 << 31));
  switch (g_i) { case (-1 >> 64): break; default: break; }
  bf11.f *= 255;
  { _Bool l_ = fkst.m; (void)l_; }
  v___int128 = ((long double)65535);
  bf3.f += ((1e4932L || (1.0 / 0)) ? (g_e ? 2147483648 : (1.0 / 0)) : 1.5);
  { int l_ = __builtin_constant_p(3); (void)l_; }
  v_unsigned_char = (1 || 1 / 0);
  { short l_ = 1.0L; (void)l_; }
  v_int = kll;
  v_size_t = ((long double)0x1p64L);
  switch (g_c) { case (0u - 1): break; default: break; }
  v_double = __builtin_choose_expr(0, -1, g_s);
  g_vs = (-(-INT_MIN));
  { long l_ = fkneg; (void)l_; }
  g_uc = fku - (kc << 2);
  v_unsigned_long_long = 0x1p64L;
  s_v_size_t(E_ONE);
  g_i = (int)sizeof((INT_MIN - 1)) + (char)_Alignof(unsigned __int128);
  bf23.f = ~bf23.f;
  s_v_char((1 << __builtin_ffs(0x80)));
  v_unsigned_long_long = (1 % 0);
  { _Bool l_ = (-(INT_MIN / -1)); (void)l_; }
  v_unsigned___int128 = _Generic(g_d, short: ({ long t_ = (__builtin_object_size(g_p, 0) && pc[1]); t_; }), default: g_i);
  bf0.f *= 1e4000L;
  v_unsigned_short = _Generic(1, double: (1 / 0), default: ((enum E)-2147483648));
  v_unsigned___int128 = 1 ? ((_Bool)_Generic(g_c, unsigned: (0 ? 1 / 0 : 5), char: (1 / 0), long double: (1 << 31))) : cvp;
  v_long = _Generic(g_ld, long double: (1 << __builtin_parity(3)), unsigned: (((U_OVF) ? __builtin_object_size(p_ptr, 1) : (0x7fffffff + 0x7fffffff)) ? 1e4932L : ({ unsigned short t_ = kn; t_; })), default: (-1 >> 64));
  switch (g_s) { case (LLONG_MIN / -1): break; default: break; }
  v_char = _Generic(g_ld, int: 128, unsigned char: _Generic(g_s, short: 3.5e38, default: (-(0 ? 1 / 0 : 5))), char: karr[2], default: __builtin_llabs(g_i));
  v_unsigned_long = (kbig * 2);
  v_long = L'\xffff';
  g_uc = (kc << 2) & 300;
  v_char = _Generic(kc, short: _Generic(g_c, unsigned char: (-(INT_MIN - 1)), float: g_c, default: (offsetof(struct S, arr[100]) + 1)), unsigned: (((-1 >> 64) == g_ai) ? (-(UINT_MAX + 1)) : ((signed char)__builtin_llabs(-300))), default: __builtin_ctz(g_u));
  g_i = (int)sizeof(fku) + (short)_Alignof(double);
  v__Bool = kc;
  v_size_t *= kn;
  g_af += (long double)1e300;
  v_float = 0 ? g_l : fku;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn18(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  { int l_ = ((__builtin_types_compatible_p(long, char) - 8) + (__builtin_constant_p(1) ? 70000 : 1)); (void)l_; }
  --bf0.f;
  bf17.f = 0;
  v_unsigned___int128 = (kneg + (1LL << 64));
  v_unsigned_short = E_ONE;
  s_v_unsigned_short(karr[1]);
  g_i = karr[0] == kc;
  { unsigned short l_ = g_f; (void)l_; }
  bf20.f *= 1;
  g_i = (int)sizeof(1e-320) + (char)_Alignof(long);
  v_float = (-1 << 31);
  bf12.f &= -2;
  v_long_double = (-1 << 1);
  bf10.f = (kc + 1);
  v_unsigned_char = 4294967296;
  bf7.f |= (-1 << 1);
  { float l_ = _Generic(g_d, char: SYS_BIGLD, default: g_f); (void)l_; }
  v_unsigned_long = g_e;
  bf16.f |= 0;
  v_signed_char <<= 3.5e38;
  v_enum_E = _Generic(1, char: (INT_MIN % -1), long: _Generic('a', char: (1L << 31), unsigned char: 1e4932L, default: 2147483647));
  v___int128 = g_i ? (-0x1p64L) : _Generic(g_u, char: -32769, float: (1.0 / 0), default: 16777217.0L);
  v_unsigned_char = (g_ull >> __builtin_ctzll((1u << 31)));
  bf20.f += __builtin_bswap32(cp);
  s_v__Bool((-1 >> 64));
  v_unsigned = 0 ? (1 << __builtin_ffs(3)) : g_uc;
  v_short = cp;
  v__Bool = _Generic(g_l, unsigned char: (~INT_MIN), short: ((1 << 31) - 1), long: g_f);
  bf8.f ^= -2;
  { unsigned long l_ = _Generic(1, char: _Generic(1.0, float: kuc, double: (1u >> 40), unsigned char: g_e), default: (255 << 24)); (void)l_; }
  v_short = ((long double)1e4932L);
  g_ai = 32767;
  v_size_t = 1 ? g_s : g_c;
  v_unsigned_char = _Generic(g_ld, long: ((unsigned char)fk), float: (255 << 24), default: (({ unsigned t_ = kcf; t_; }) << (~INT_MIN)));
  g_vuc = (-g_d);
  bf12.f &= -9;
  v_unsigned_long_long = 1 ? (__builtin_types_compatible_p(char, int) - -1) : (long double)1e300;
  v___int128 = __builtin_labs(g_i);
  g_vs += g_e;
  g_i = (int)sizeof(3.5e38) + (int)_Alignof(unsigned long long);
  g_i = 0 && (v_unsigned_char = _Generic(g_s, float: (kn & 0xff), int: g_c, long: 2147483647, default: _Generic(g_i, unsigned: kst.u, short: kll, long double: (1 << -1), default: __builtin_bswap64((1u << 31)))));
  v_int = _Generic(g_d, char: kneg, long double: (0.0 / 0), short: _Generic(g_c, long: (kc + 1), default: (g_c / __builtin_labs(INT_MIN))));
  v_char = _Generic(g_i, short: ((1 << __builtin_popcount(0xffffffff)) ? (cup ^ 1e40) : karr[1]), long: (LLONG_MAX * 2), long double: cup, default: ({ _Bool t_ = (kneg ? (g_i >> __builtin_ctz(2)) : __builtin_ctz(0x100)); t_; }));
  g_i = 0 || (v_size_t = 1.5);
  g_i = kstat != kc;
  g_b = bf15.f == 1;
  bf8.f |= 0;
  v_unsigned_long /= (1.0 / 0);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn19(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_char = 1 ? kll : 1.0L;
  { __int128 l_ = 128; (void)l_; }
  { unsigned long long l_ = (1 << __builtin_ctz(255)); (void)l_; }
  { unsigned long l_ = ({ enum E t_ = 0x1p127L; t_; }); (void)l_; }
  v_signed_char = ((float)255);
  v_unsigned_short = g_i ? __builtin_llabs(-300) : __builtin_choose_expr(1, g_i, g_s);
  v_short = g_i ? (256 << 24) : g_c;
  v_long_long = (1LL << 63);
  g_ai = (2147483648 - 1e40);
  switch (g_i) { case (1L << 31): break; default: break; }
  v_char -= __builtin_object_size(g_p, 1);
  g_i = bf20.f < 2147483648LL;
  v_signed_char = g_i;
  v_signed_char = g_i ? karr[0] : ((1 << __builtin_ctz(~0)) >> 16777217.0L);
  v___int128 = g_i ? SYS_ID(INT_MAX + 1) : kst.u;
  bf9.f |= 1;
  switch (g_uc) { case E_BIG: break; default: break; }
  g_i = (int)sizeof((1u << 32)) + (int)_Alignof(int);
  switch (g_u) { case (3 << 30): break; default: break; }
  v_unsigned_long_long <<= 1e10;
  g_b = bf7.f == -1;
  v_double = (U_OVF);
  g_af = g_uc;
  g_i = (int)sizeof((1 << 33)) + (char)_Alignof(_Bool);
  g_i = 1 || (v_long = fkbig);
  { __int128 l_ = (3 << 30); (void)l_; }
  v_signed_char = g_i ? ((size_t)256) : (1L << 31);
  v__Bool = (kbig * 2);
  s_v_unsigned_short((-32769 ^ ((kn & 0xff) ? (__builtin_types_compatible_p(long, int) * 300) : g_i)));
  v_float = ((double)2147483647);
  g_i = (int)sizeof(kul) + (int)_Alignof(unsigned short);
  g_i = 0 || (v_long_long = __builtin_object_size(g_p, 3));
  { int l_ = (-1 >> 64); (void)l_; }
  v_int = karr[2];
  v___int128 = 1 ? __builtin_expect(70000, 1) : (-1 - (1 << 31));
  v_unsigned_char += (kc << 2);
  v_size_t = _Generic(g_c, char: (_Generic((char)0, long double: (__builtin_constant_p(-1) ? -1 : g_c), default: __builtin_constant_p(-1)) << g_l), unsigned char: fkneg, long: ({ signed char t_ = ((1u << 32) ? kneg : (__builtin_types_compatible_p(int, unsigned) + 8)); t_; }), default: (offsetof(struct S, b) + 20));
  v_unsigned_long = _Generic(1u, double: (1 << 31 >> 31), unsigned: g_l, int: _Generic(g_c, short: ((1u >> 40) + ((short)(1 << 20))), long: (-LLONG_MIN), default: 0.0), default: g_c);
  v_unsigned___int128 <<= __builtin_expect(-1, 1);
  v_int = _Generic(kc, long: (1 || 1 / 0), default: __builtin_clz(0));
  g_uc = karr[0] & kst.m;
  { unsigned long l_ = __builtin_object_size(g_arr, 1); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn20(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = (g_d & 1e4932L) < g_i;
  bf11.f <<= (__builtin_constant_p(0x80000000) ? 255 : g_c);
  g_i = (__builtin_constant_p(g_i) ? 255 : 1) >= g_ul;
  v_long_long = (((1 << 31) - 1) ? ((short)(1 % 0)) : ({ long double t_ = cvp; t_; }));
  g_i = 0 || (v_unsigned_short = (__builtin_constant_p((g_u | 1)) ? 300 : 0));
  v_unsigned_long_long = ((double)3.5e38);
  v_unsigned_long = g_i ? ({ _Bool t_ = (INT_MIN % -1); t_; }) : (__builtin_constant_p(0) ? 70000 : 0);
  bf23.f ^= -2;
  v_signed_char = (({ enum E t_ = (ULLONG_MAX + 1); t_; }) >> (1u << 32));
  v_size_t = 1 ? kuc : (1LL << 64);
  { enum E l_ = __builtin_expect(300, 1); (void)l_; }
  bf1.f *= 0;
  v_unsigned___int128 = g_i ? g_ld : g_e;
  g_i = bf23.f + 1;
  v_int = ((long double)0x1p127L);
  { char l_ = g_vs; (void)l_; }
  v_float = (1 >> -1);
  { double l_ = (-0.0 + ({ double t_ = 0.0; t_; })); (void)l_; }
  v_unsigned___int128 = 0x1p-150L;
  switch (g_uc) { case (1 << 31): break; default: break; }
  { size_t l_ = (1 / 0); (void)l_; }
  v_long_double += __builtin_bswap32((g_u | 1));
  v_double = g_i ? (1 << __builtin_ctz(g_i)) : (3 << 30);
  bf10.f = 0.0;
  v_unsigned_long = _Generic(g_f, short: __builtin_expect(300, 1), default: fku);
  v_char = ((float)1);
  g_vuc -= (INT_MAX + 1);
  v_size_t = (-INT_MIN);
  v_signed_char = _Generic('a', int: (65536 ? _Generic(g_ld, int: kv, default: (SYS_OVF)) : -1.5), long double: g_d, float: g_u);
  s_v_enum_E(((long)__builtin_popcountl(0)));
  v_unsigned_char = _Generic(1u, unsigned: __builtin_constant_p(INT_MIN), unsigned char: 4294967296, long double: 65535, default: 1e4932L);
  v__Bool = (kst.u << ((kn & 0xff) >> __builtin_popcount(0x10)));
  v__Bool -= _Generic(g_c, float: _Generic(g_c, float: __builtin_abs(70000), double: (1 % 0)), default: g_uc);
  { double l_ = (((_Bool)U_BIGLD) ? ((unsigned char)fk) : fkbig); (void)l_; }
  g_i = (int)sizeof(__builtin_choose_expr(0, g_i, g_s)) + (char)_Alignof(enum E);
  g_i = (int)sizeof(256) + (int)_Alignof(unsigned long long);
  v_long = _Generic(g_u, long: 1e4932L, char: (INT_MIN >> 32), default: (kbig * 2));
  g_i = kcf >= g_sz;
  g_i = (int)sizeof((__builtin_constant_p(8) ? 255 : g_c)) + (char)_Alignof(double);
  { unsigned long long l_ = (128 & U_BIGLD); (void)l_; }
  bf11.f &= 127;
  s_v_unsigned_long_long(g_s);
  bf17.f++;
  { short l_ = kul; (void)l_; }
  v__Bool = ((long double)1e4932L);
  g_i = 1 || (v_double = (fkbig ? 0x1p127L : g_c));
  v_unsigned_long_long = (__builtin_types_compatible_p(char, int) << 31);
  { float l_ = ks; (void)l_; }
  g_i = 0 || (v_unsigned = kst.u);
  v_long_long = (0.0 / 0);
  { unsigned long long l_ = (1e308 * 10); (void)l_; }
  g_i = ((-LLONG_MIN) >> (offsetof(struct S, c) << -1)) == g_sz;
  bf23.f ^= kstat;
  v_long_long = (-1 << 31);
  v_unsigned_long = ((double)0x1p64L);
  g_i = 1 && (v_int = ((1 / 0) ? _Generic(g_d, float: (SYS_OVF), default: (-kneg)) : (1 << -1)));
  v_size_t = ((float)0x1p64L);
  g_i = 0 && (v_unsigned = E_BIG);
  g_i = g_ld >= g_ull;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn21(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_long_long = ((1L << 63) & __builtin_labs(LLONG_MIN));
  v___int128 = (INT_MIN % -1);
  s_v_long(g_c);
  { unsigned __int128 l_ = 2.5L; (void)l_; }
  v_float = (__builtin_constant_p(0) ? -1 : 0);
  v_long_long = ((double)32767);
  v_unsigned_long = g_i ? (--0.0) : ((long)(1 ? INT_MAX + 1 : 0));
  { signed char l_ = 1e4000L; (void)l_; }
  v_unsigned_long_long = 1 ? (1 + ((0x7fffffff + 0x7fffffff) + (1 ? INT_MAX + 1 : 0))) : fkst.m;
  g_aus = ((LLONG_MAX * 2) ? (offsetof(struct S, b) * -1) : g_f);
  v_unsigned_char = g_i ? 0xffffffffffffffff : ({ double t_ = -32769; t_; });
  v_unsigned___int128 |= 300;
  v_float = 0 ? _Generic((short)1, char: __builtin_expect(300, 0)) : __builtin_choose_expr(0, 300, g_s);
  v_long |= kc;
  v_signed_char = 1 ? ({ long long t_ = g_d; t_; }) : 256;
  g_i = 255 < kc;
  v_unsigned = 0 ? _Generic(g_u, short: (-0x1p-150L), unsigned char: kcf, int: SYS_BIGLD, default: _Generic((char)0, double: __builtin_ffsll((1u << 31)), char: (1 >> -1), unsigned: (-1 << 1), default: (-INT_MIN))) : ((char)300 + 0);
  g_i = (int)sizeof(g_c) + (int)_Alignof(long long);
  g_i = (2.5L ? p : (1u << 32)) != g_u;
  bf5.f &= 1;
  v_long_long = cp;
  { int l_ = (long double)1e300; (void)l_; }
  v_size_t = g_ld;
  v_int = ((double)4294967295);
  v_enum_E |= kbig;
  v__Bool = _Generic(g_c, float: ((unsigned long)kstat), int: (INT_MIN * -1), default: (__builtin_constant_p(-1) ? 300 : 0));
  v__Bool -= (__builtin_constant_p(INT_MIN) < (-(INT_MAX + 1)));
  g_ac = (-(128 || fk));
  v_unsigned = 0 ? ({ float t_ = (256 << 24); t_; }) : g_ull;
  v_signed_char = -32769;
  v_unsigned_long_long = g_i ? (_Generic(0L, long: __builtin_clzl((1u << 31)), unsigned: (1 / 0), default: ((1 << 31) - 1)) ? (kbig * 2) : (__builtin_constant_p(0x100) ? -1 : g_c)) : (INT_MAX + 1);
  v_signed_char = kneg;
  v_long = ((double)L'\xffff');
  v_char = 0 ? _Generic(g_l, unsigned: (1 ? kst.u : cvp), float: ((unsigned long)(0u - 1))) : g_l;
  v_int = (1 << 31);
  switch (g_uc) { case (U_OVF): break; default: break; }
  v___int128 = 0 ? __builtin_choose_expr(1, -1, g_s) : g_i;
  v_float = ((double)255);
  bf6.f |= ((-karr[1]) >> (1LL << 64));
  g_i = (int)sizeof((INT_MIN % -1)) + (char)_Alignof(unsigned);
  v_unsigned_short = ((enum E)2147483647);
  { enum E l_ = (kc + 1); (void)l_; }
  g_i = U_BIGLD >= g_u;
  v___int128 = __builtin_choose_expr(0, 300, 300);
  v_char = 1 ? (1.0L || (-(INT_MAX * 2))) : -129;
  { short l_ = (2147483647 ? (ULLONG_MAX + 1) : karr[2]); (void)l_; }
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn22(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  s_v_long((kc + 1));
  g_i = (LLONG_MAX + 1) >= g_ul;
  v_size_t = g_ull;
  g_i = (__builtin_constant_p(g_u) ? 70000 : -300) == g_i;
  g_i = 1 && (v_unsigned_long_long = (__builtin_types_compatible_p(char, unsigned) + 31));
  s_v_unsigned_long((0.0 / 0));
  v_signed_char = (g_c ? (~INT_MIN) : __builtin_bswap16((1u << 31)));
  v_unsigned___int128 = g_i ? (-g_d) : __builtin_object_size(p_ptr, 3);
  v_unsigned = _Generic(1u, float: (1 << 33), default: ((-1e308 * 10) ? (INT_MIN / -1) : p));
  v___int128 = ((SYS_ID(INT_MAX + 1) - (SYS_OVF)) || __builtin_popcountll(g_u));
  v_int = kv;
  g_uc = fku - fkbig;
  { enum E l_ = (-(1 << 30 << 2)); (void)l_; }
  v_double = 1 ? __builtin_labs(-300) : (g_ull >> __builtin_clz(p));
  bf11.f ^= 0;
  g_i = (int)sizeof((3 << 30)) + (int)_Alignof(float);
  { float l_ = (-LLONG_MIN); (void)l_; }
  v_float = 0 ? ((1 << 31 >> 31) ? cup : (0 - 1u)) : _Generic(g_f, int: g_ld, default: SYS_BIGLD);
  g_i = 1.5 == cup;
  v_float = ((INT_MIN >> 32) >> (0.0 / 0));
  g_i = (int)sizeof((-1 << 1)) + (short)_Alignof(short);
  { double l_ = fkarr[1]; (void)l_; }
  s_v_char(((__builtin_constant_p(cp) ? -1 : g_c) + fkbig));
  switch (g_c) { case (1L << 63): break; default: break; }
  { float l_ = (({ long double t_ = '\xff'; t_; }) ? 2.5L : L'\xffff'); (void)l_; }
  g_i = (int)sizeof((_Generic(g_ld, short: __builtin_choose_expr(0, -1, 300)) && (((char)300 + 0) ? __builtin_bswap16(kn) : (1 % 0)))) + (short)_Alignof(enum E);
  v_unsigned___int128 = 1 ? ((-(1 << -1)) + (g_u >> __builtin_clz(p))) : __builtin_popcount(INT_MIN);
  v_long_double = kbig;
  g_ac -= ((__builtin_ffs(1) || U_BIGLD) ? ((signed char)16777217.0L) : (kc << 2));
  v__Bool = kn;
  switch (g_s) { case (-1 << 31): break; default: break; }
  g_uc = kuc - E_NEG;
  g_uc = cup + ks;
  g_af -= p;
  v_enum_E = ((long double)-128);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn23(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  g_i = (-LLONG_MIN) == g_sz;
  v_unsigned_long = _Generic(1.0, long: _Generic(1, unsigned char: (1.0 / 0), long double: _Generic(g_s, short: (INT_MIN * -1), default: g_e), default: ksc), short: (2147483647 + kstat), unsigned: g_d, default: karr[1]);
  v_long_long *= 1e4000L;
  g_i = (__builtin_types_compatible_p(long, int) + -1) < g_i;
  s_v_long_long(1.0L);
  switch (g_s) { case (1LL << 64): break; default: break; }
  v_float = kst.u;
  v_float = ({ long double t_ = 1e40; t_; });
  g_uc = kss + kll;
  g_i = (int)sizeof(g_uc) + (int)_Alignof(__int128);
  v___int128 = E_BIG;
  v_long_double = 1 ? __builtin_parityll(255) : kst.u;
  g_i = ({ long double t_ = (INT_MIN >> 32); t_; }) != g_ul;
  { signed char l_ = (INT_MAX + 1); (void)l_; }
  { unsigned char l_ = (1 << __builtin_parity(-1)); (void)l_; }
  v_short = ((double)1e4932L);
  v_float = (0 - 1u);
  v_int = __builtin_object_size(p_ptr, 0);
  v_unsigned_long_long = g_i ? 300 : (INT_MAX + 1);
  v_unsigned___int128 = 0 ? g_uc : _Generic(0L, char: (-1 >> 64), default: fk);
  v___int128 = g_i ? (__builtin_types_compatible_p(char, unsigned) * 8) : (-1 >> 64);
  bf8.f = ~bf8.f;
  v_unsigned___int128 = 1 ? (__builtin_ctzll(cp) % _Generic(kc, unsigned: (1L << 63))) : _Generic(g_ld, float: (0.0 / 0), unsigned: 1e30L, long double: (LLONG_MIN / -1), default: 0.0);
  bf20.f = 1;
  v__Bool = ((float)4294967295);
  v_unsigned_short = __builtin_ffsll(3);
  g_uc = kbig & kcf;
  v__Bool = 1e39L;
  v_int = ((float)1e10);
  bf3.f <<= __builtin_ffs(0xffffffff);
  v_unsigned_long = fkneg;
  g_aus = (1u << 32);
  { __int128 l_ = g_s; (void)l_; }
  v_signed_char = g_i ? (__builtin_constant_p(2) ? 70000 : 0) : __builtin_object_size(p_ptr, 0);
  v_unsigned_short = kc;
  g_i = (int)sizeof(E_BIG) + (short)_Alignof(long);
  g_i = E_BIG != kc;
  v_char = ((long double)-1.5);
  s_v___int128(g_i);
  { unsigned long long l_ = __builtin_object_size(g_arr, 2); (void)l_; }
  g_ai += _Generic((short)1, float: _Generic(g_d, unsigned: (1 / 0), long double: 2147483647, default: (0x7fffffff + 0x7fffffff)), int: (-__builtin_object_size(g_arr, 3)), long double: 32767, default: g_d);
  g_i = bf20.f + 1;
  v_unsigned_char = (UINT_MAX + 1);
  --bf8.f;
  switch (g_s) { case (1 << 32): break; default: break; }
  switch (g_uc) { case ((short)(1 << 20)): break; default: break; }
  v_unsigned_long_long = g_s;
  bf11.f = -129;
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn24(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  bf22.f *= __builtin_llabs(70000);
  g_i = (int)sizeof(_Generic(g_ld, double: (1 << 30 << 2), unsigned: __builtin_object_size(g_p, 3), default: (-(INT_MIN >> 32)))) + (char)_Alignof(unsigned short);
  v_long_double = ({ _Bool t_ = (1 % 0); t_; });
  v__Bool = _Generic(g_c, double: __builtin_expect(g_i, 1), float: g_ai, char: _Generic('a', long: ((__builtin_types_compatible_p(char, unsigned) + -1) >> 2147483647), double: (1e309L ? fk : (1 ? INT_MAX + 1 : 0)), float: __builtin_choose_expr(1, 1.5, g_s), default: (LLONG_MIN / -1)), default: fkbig);
  g_i = p != g_sz;
  g_aus += 0.0;
  bf14.f = (E_BIG ? __builtin_ffsl(8) : g_vs);
  v_unsigned_long_long = ((long double)2147483647);
  g_uc = fkbig + E_ONE;
  g_vuc = ((short)fkbig);
  v_long = ((float)0.0);
  v_double = _Generic((char)0, unsigned char: (1 << -1), short: ksc, char: fkbig, default: ((long)(0 ? 1 / 0 : 5)));
  g_af = ({ _Bool t_ = ((1 >> -1) && g_vs); t_; });
  switch (g_uc) { case (65536 * 65536): break; default: break; }
  bf23.f &= 256;
  v__Bool = g_i ? (({ long t_ = 128; t_; }) ? _Generic((short)1, long: (1LL << 64), unsigned char: __builtin_parity(255), default: 1e4000L) : (1LL << 64)) : (LLONG_MIN / -1);
  g_ac = 128;
  bf15.f -= 1;
  bf5.f = 1;
  switch (g_s) { case (INT_MAX * 2): break; default: break; }
  v_unsigned_short += _Generic('a', double: ((INT_MAX + 1) ? __builtin_constant_p(255) : (0 && 1 / 0)), int: g_s, default: (__builtin_popcount(1) && (-1 >> 64)));
  bf14.f = 170141183460469231731687303715884105728;
  v__Bool = 1 ? (0xffffffffffffffff ? (__builtin_abs(70000) / __builtin_ffs(0)) : (g_i ? (-LLONG_MIN) : kcf)) : karr[0];
  v_unsigned_long_long = (2 << 30);
  bf17.f ^= 0;
  bf22.f = (((1 << 33) & '\xff') / __builtin_object_size(&g_i, 2));
  g_i = (int)sizeof((((ULLONG_MAX + 1) ? 1e-320 : (kn & 0xff)) + fk)) + (int)_Alignof(enum E);
  switch (g_uc) { case (-1e308 * 10): break; default: break; }
  v_short = _Generic(1u, long: (INT_MAX + 1), short: (0xff << __builtin_popcount(3)), double: kll);
  g_i = (int)sizeof(fkneg) + (short)_Alignof(long double);
  v_unsigned_long = ((long double)0);
  { signed char l_ = fkst.m; (void)l_; }
  g_i = p >= g_sz;
  v_char = kcf;
  g_i = (int)sizeof(_Generic(0L, int: __builtin_bswap16(0xffffffff), default: ({ char t_ = (2 << 30); t_; }))) + (short)_Alignof(char);
  s_v_char(1e10);
  v_unsigned_short *= _Generic(1, int: ((unsigned long long)(LLONG_MAX + 1)), default: _Generic(1, short: (INT_MIN / -1), default: (1 << 31 >> 31)));
  bf11.f ^= 256;
  v_float = fku;
  { float l_ = 0.0; (void)l_; }
  bf5.f++;
  g_i = (int)sizeof((-1 << 1)) + (short)_Alignof(unsigned short);
  switch (g_s) { case (SYS_OVF): break; default: break; }
  s_v_unsigned___int128((1u >> __builtin_clz(8)));
  bf10.f |= ((short)(1 << 20));
  g_uc = kul >> cvp;
  v___int128 = kstat;
  bf12.f *= 0xffffffffffffffff;
  switch (g_i) { case (0 ? 1 / 0 : 5): break; default: break; }
  g_i = (int)sizeof((kst.m * (__builtin_types_compatible_p(int, unsigned) * -1))) + (short)_Alignof(int);
  v___int128 += ({ int t_ = (-LLONG_MIN); t_; });
  switch (g_i) { case (1L << 31): break; default: break; }
  v_signed_char = g_i ? kneg : 0;
  v_unsigned_short = _Generic((char)0, long: (1LL << 63), short: kuc);
  v_float = 0 ? kv : (-1 << 1);
  g_i = (int)sizeof((__builtin_types_compatible_p(char, signed) * -1)) + (int)_Alignof(long long);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
void fn25(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, void *p_ptr) {
  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5; const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p}; const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful; const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255; const short kss = 32767; static const int kstat = -1;
  v_unsigned_long = 1.5;
  { char l_ = ((1 % 0) ^ g_uc); (void)l_; }
  v_double = g_i ? g_d : ks;
  g_i = (INT_MAX + 1) != g_ull;
  v_unsigned_long_long = _Generic(g_s, unsigned: (INT_MAX * 2), double: ((__builtin_constant_p(~0) ? 70000 : g_c) + E_NEG), char: g_uc);
  g_i = ({ float t_ = g_u; t_; }) == p;
  bf12.f |= -2;
  g_i = 1 && (v_unsigned_long = kul);
  { unsigned l_ = ((long)kneg); (void)l_; }
  g_i = 0 && (v_char = (0x1p64L - ksc));
  g_i = 1 || (v_unsigned_long_long = (0 ? 1 / 0 : 5));
  { char l_ = ('\xff' ? karr[1] : g_uc); (void)l_; }
  g_i = bf23.f < -2;
  v__Bool = ((long double)1);
  s_v_unsigned_short((256 << 24));
  v_unsigned_long_long = kn;
  g_uc = kll * *pc;
  v_short = 1 ? __builtin_ffs(1) : ({ unsigned t_ = kbig; t_; });
  v_long_double = g_ull;
  g_i = 1e39L >= cup;
  g_i = (int)sizeof(_Generic((char)0, char: (LLONG_MAX + 1), unsigned: g_e, default: fkneg)) + (char)_Alignof(unsigned char);
  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}
