#include <limits.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "sys2.h"
enum Neg { NEG_A = -5, NEG_B = -1, POS_C = 7 };
enum E1 { E1_A, E1_B, E1_C };
struct Inner { short arr[4]; int v; };
struct St { char m_c; unsigned char m_uc; short m_s; unsigned short m_us; int m_i; unsigned m_u; long m_l; size_t m_sz;
  float m_f; double m_d; struct Inner in; unsigned bu3 : 3; int bs5 : 5; unsigned bu1 : 1; int bs1 : 1; unsigned bu8 : 8;
  unsigned bu16 : 16; int bs12 : 12; unsigned long long bw40 : 40; unsigned bu31 : 31;
  unsigned char (*cb)(int); void (*cbv)(short); };
struct Big { char pad[300]; int tail; };
struct Pair { unsigned char a; struct { short b; } in; };
union Un { char c; float f; long l; };
extern struct St g_st, *g_ps, *g_pp, g_sa[8];
extern _Bool g_b; extern char g_c; extern signed char g_sc; extern unsigned char g_uc; extern short g_s; extern unsigned short g_us;
extern int g_i; extern unsigned g_u; extern long g_l; extern unsigned long g_ul; extern long long g_ll; extern unsigned long long g_ull;
extern size_t g_sz, g_len; extern ptrdiff_t g_pd; extern ssize_t g_ssz; extern uint8_t g_u8; extern int8_t g_i8; extern uint16_t g_u16;
extern int16_t g_i16; extern uint32_t g_u32; extern int32_t g_i32; extern uint64_t g_u64; extern int64_t g_i64;
extern wchar_t g_wc; extern char16_t g_c16; extern char32_t g_c32; extern enum Neg g_eneg; extern enum E1 g_e1;
extern float g_f; extern double g_d; extern long double g_ld; extern _Complex float g_cf; extern _Complex double g_cd;
extern unsigned char *g_puc; extern int16_t *g_ps16; extern int *g_pi; extern unsigned *g_pu; extern int g_arr[10];
extern char g_buf[64]; extern const char *g_str; extern const wchar_t *g_wstr; extern char *g_p1, *g_p2, *g_pend;
extern unsigned char (*g_fp_uc)(int); extern short (*g_fp_s)(long); extern void (*g_fp_v)(unsigned char);
unsigned char rf_uc(int); int16_t rf_s16(int);
void vari(int, ...);
void take_uc(unsigned char); void take_s(short); void take_i(int); void take_u(unsigned); void take_f(float);
void take_sz(size_t); void take_u16(uint16_t); void take_b(_Bool); void take_c(char); void take_ll(long long);
#define MASK8 0xffu
extern __int128 g_i128; extern unsigned __int128 g_u128;
int knr();
int knr_def(a) short a; { return a; }
static struct St v4 = { .m_uc = INT64_MIN, .bu3 = INT32_MAX, .bs5 = 4294967296, .in.arr = { [1] = 0xff } };
static uint16_t v8[] = { 2, INT32_MAX, PTRDIFF_MAX };
static char32_t v17 = sizeof(struct Big) + -129;
static struct St v22 = { .m_uc = UINT8_C(300), .bu3 = _Alignof(long double), .bs5 = 7, .in.arr = { [1] = LONG_MAX } };
static int32_t v30 = sizeof(int) ? '\x80' : 0x7fffffff;
static unsigned char v32[] = { 32767, 32767, -32769 };
static int16_t v37 = 0xfff;
static struct St v46 = { .m_uc = 0x7fffffff, .bu3 = 0xff, .bs5 = 0xffffffff, .in.arr = { [1] = true } };
static unsigned char v50[] = { U'\x10000', 64, 0xffff };
static unsigned long v59 = INT_MAX - 4294967296;
static unsigned char v66 = sizeof(int) ? LONG_MAX : U'\x10000';
static char32_t v67 = 0xffff;
static uint8_t v78 = 1 ? (1 << 15) : '\0';
static unsigned char v80[] = { UINT64_MAX, '\0', 1000 };
static uintptr_t v89 = LLONG_MIN + 255;
static double v91 = LLONG_MIN;
static int8_t v101 = 7 / 1u;
static uint16_t v104[] = { UINT_MAX, POS_C, (255 & -1) };
static struct Pair v111 = { .a = (1u << 31), .in = { .b = sizeof g_buf } };
static uint8_t v115 = 15;
static struct Pair v123 = { .a = 0x7f, .in = { .b = (1 << 7) } };
static struct Pair v129 = { .a = NEG_B, .in = { .b = 100 } };
static signed char v137 = SYS_NUL * ~0;
static __int128 v139 = -129;
static char v146[] = { 1e-50, 0x7f, 1000 };
static unsigned v156 = 0 ? '\x80' : PTRDIFF_MAX;
static struct St v160 = { .m_uc = sizeof(g_arr) / sizeof(g_arr[0]), .bu3 = 15, .bs5 = (1 << 15), .in.arr = { [1] = L'\xffff' } };
static int8_t v164[] = { SYS_NUL, SYS_NUL, (1 << 15) };
static unsigned char v170[] = { 1000, 255, INT8_MAX };
static uint8_t v180 = sizeof(int) ? -1u : offsetof(struct Big, tail);
static unsigned long long v181 = 15;
static struct Pair v189 = { .a = 65536, .in = { .b = true } };
static int8_t v194[] = { 1u, 63, 0x1ff };
static __int128 v204 = 0 ? u'x' : offsetof(struct Big, tail);
static unsigned long v205 = LONG_MAX;
static int16_t v215 = 300 / INT32_MAX;
static struct St v220 = { .m_uc = INT_MAX, .bu3 = (1 << 8), .bs5 = sizeof(g_arr) / sizeof(g_arr[0]), .in.arr = { [1] = 16 } };
static short v224[] = { 1u, INT_MAX, 63 };
static _Bool v233 = sizeof g_buf + UINT_MAX;
static uint16_t v239 = true + UINT64_MAX;
static long v245 = LONG_MAX / '\0';
static intptr_t v252 = sizeof(int) ? 127 : 32767;
static unsigned char v254[] = { INT32_MAX, INT16_MIN, UINT16_MAX };
static struct St v262 = { .m_uc = '\x80', .bu3 = UINT64_MAX, .bs5 = 0, .in.arr = { [1] = 1u } };
static struct St v268 = { .m_uc = sizeof(int), .bu3 = (1 << 8), .bs5 = 0, .in.arr = { [1] = 64 } };
static struct Pair v273 = { .a = INT32_MAX, .in = { .b = E1_B } };
static struct Pair v279 = { .a = INT32_MAX, .in = { .b = SCHAR_MIN } };
static enum Neg v283 = (-1 >> 1);
static struct Pair v291 = { .a = 0xffff, .in = { .b = _Alignof(long double) } };
static struct St v298 = { .m_uc = LLONG_MIN, .bu3 = SHRT_MAX, .bs5 = -129, .in.arr = { [1] = 0x7fffffff } };
static __int128 v306 = sizeof(int) ? UINT32_C(1) : INT16_MIN;
static uint8_t v311 = INT16_MIN + '\0';
static struct St v316 = { .m_uc = 63, .bu3 = UCHAR_MAX, .bs5 = INT64_MIN, .in.arr = { [1] = 255u } };
static struct Pair v321 = { .a = 0x1p63, .in = { .b = 0x7f } };
static int8_t v326[] = { 0x7fffffff, ~0u, CHAR_BIT };
static unsigned char v332[] = { 127, (-1 >> 1), E1_B };
static struct St v340 = { .m_uc = _Alignof(long double), .bu3 = INT8_MAX, .bs5 = 0x1ff, .in.arr = { [1] = 256 } };
static struct St v346 = { .m_uc = 0xfff, .bu3 = 0xff, .bs5 = 0xffffffffffffffff, .in.arr = { [1] = 1ULL } };
static int8_t v350[] = { 0xffff, (1u << 31), 0x7fffffff };
static struct St v358 = { .m_uc = 255u, .bu3 = UINT8_MAX, .bs5 = SYS_NUL, .in.arr = { [1] = U'\x10000' } };
__attribute__((unused)) static int v364_fn(int x) { return x - '0'; }
__attribute__((unused)) static float v388_fn(int x) { return x - '0'; }
__attribute__((unused)) static int v399_fn(unsigned x) { return x ? 255 : 256; }
__attribute__((unused)) static uint16_t v400_fn(unsigned char x) { return x + 1; }
short fn_0(void) {
  if (g_d < 1) g_i++;
  g_b++;
  g_ps->m_c = g_st.bu31;
  float v366[] = { (1L ? (g_ps->m_c ? 127 : UINT8_MAX) : (g_st.bs1 ? g_st.m_uc : UINT_MAX)), (1 << 7), [3] = g_st.bu3 };
  char16_t v370 = g_l;
  float v371 = g_sa[2].m_s;
  *g_puc = (g_st.bu1 ? (g_i ? g_st.bu1 : 32768) : (L'\xffff' ? 7 : _Alignof(long double)));
  unsigned long long v373 = PTRDIFF_MIN;
  g_i = g_i8 << 8;
  g_u16 = ({ unsigned long t_ = (-4294967295.0); t_ * 2; });
  unsigned v374 = SYS_ABS(-300);
  g_c32 = ((g_buf[g_i] << 0) == (UINT8_C(255) % (g_i | 1))) ^ ((0xff << g_i) <= (g_s++));
  float v375 = SYS_NUL;
  unsigned long v376 = g_l < 0 ? (1 ? (g_i ? g_pd : g_pd) : g_u128) : (1 ? g_l : (g_sz ? g_b : 1u));
  g_i = g_f * g_i;
  g_pd = g_i64 / 256;
  ssize_t v379 = PTRDIFF_MIN;
  g_i32 = (({ int t_ = UINT_MAX; t_ + 1; }) <= __builtin_expect(g_sz, 0)) ^ (__builtin_bswap32(EOF) <= 0x80000000);
  unsigned long long v380 = (unsigned long long)((0.1f / g_ps->m_d)) - (g_ps->m_d * g_d);
  size_t v381 = g_c == EOF;
  _Complex double v382 = g_cd;
  size_t v383 = UINT16_MAX;
  *g_ps16 <<= (7 - g_i16);
  ptrdiff_t v384 = SYS_ABS(g_i);
  g_st.bu31 += ((enum Neg)((1ULL << 40)));
  uint64_t v385 = -g_sz;
  int v386 = (int)((*g_puc = g_eneg)) + (g_u * g_arr[-1 + 2]);
  wchar_t v387 = '\xff';
  float v389 = g_cf;
  int16_t v390 = g_ssz;
  g_st.bu1 ^= 127;
  g_i = 1e10;
  unsigned __int128 v393 = (__int128)1 << 100;
  g_pd = g_ull >> 63;
  g_ps->m_f = g_i;
  g_st.m_i /= ({ int t_ = 0x80000000; t_ + 1; });
  unsigned char v396 = (g_p1 - g_p2) / 2;
  int64_t v397 = (int64_t)(__builtin_floor(g_ld)) * ((short)(g_st.bu3));
  char32_t v398 = 0x10000;
  take_uc((g_cd * 2));
  *g_pu >>= g_ps->m_u;
  wchar_t v401 = g_ssz < 0 ? 0 : g_ssz;
  long long v403 = g_d * 100;
  g_sz = g_s >> 0;
  unsigned char v404 = offsetof(struct Big, tail);
  g_st.bu31 |= sys_bswap16(*g_pu);
  g_i16 = g_us % g_u;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] + 1;
  size_t v405 = (char *)g_ps - (char *)g_sa;
  uint16_t v406 = 1 ? ((g_u > 3) ? (1 ? g_u128 : g_wc) : g_u16) : (1 ? g_u : (g_l < 0 ? g_e1 : 300));
  size_t v407 = g_sz;
  g_u128 = (g_st.bs5 >= _Alignof(long double)) ^ (__builtin_ffsll((1ULL << 40)) < g_b);
  int8_t v408 = (g_u64 & 0xffffffffu);
  short v409 = _Alignof(struct Big);
  g_s = g_i8 << g_st.bs1;
  for (ssize_t i = sizeof g_buf - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  return 0;
}
__attribute__((unused)) static _Bool v410_fn(int64_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static float v429_fn(int64_t x) { return x & 0xff; }
void fn_1(void) {
  g_st.m_s = (g_cf + 1.0);
  wchar_t v411 = u'a' + 1;
  g_uc = ({ size_t t_ = (g_ld / 0x80000000); t_ * 2; });
  g_i = true + 1;
  g_ld += ~(sys_lo8(({ wchar_t t_ = UINT8_MAX; t_; })));
  g_wc = g_u16 + 0xff;
  unsigned short v413 = (unsigned short)(((g_cf + 1.0) - (g_ps->m_f + g_u16))) - __builtin_inff();
  char v414 = (char)(g_ssz) * (g_cf + 1.0);
  g_d = g_f + 1;
  g_ps->m_i *= ({ uint16_t t_ = (({ int t_ = 15; t_ + 1; }) * ({ char t_ = g_eneg; t_; })); t_; });
  double v417 = 255;
  wchar_t v419 = g_i;
  g_uc = ++g_st.bu8;
  g_st.bu8 = g_uc ^ g_st.bu8;
  g_b = __builtin_popcount(g_u);
  union Un v423 = { .l = (0xffffffffffffffff >> 24) };
  g_sa[1].bu8 = g_u128;
  g_us = (g_ps->m_s != -((({ g_c; }) % 2))) & (({ g_c16; }) > +(EOF));
  for (size_t i = 10 - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  for (uint32_t i = 10 - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  g_i64 = (g_st.bu8 > g_pp->in.v) & (((g_c16 += (0xffffffff != g_st.bu3)) + (sys_bswap16(g_i) + (UINT64_MAX ? (15 ? g_pp->in.v : 7) : (g_st.bs5 ? 1ULL : sizeof(struct Big))))) == g_ssz);
  char v425 = (char)(g_u32) + ((signed char)(((g_sa[2].m_s % 7) != 63)));
  uint32_t v426 = (g_u16 << 8 | g_u8);
  g_f = g_f * 2.0;
  g_sc = __builtin_bswap16(g_us);
  unsigned char v431 = g_d * 100;
  g_b++;
  { ssize_t i = sys_strlen(g_str); while (i--) g_arr[i % 10] = g_sz - i; }
  long v432 = sys_lo8(g_i);
  uint8_t v433 = g_len;
  if (g_ps->m_f <= g_ll) g_i++;
  g_i = 1.5;
  union Un v441 = { .l = g_ps->m_f };
  long long v443 = g_u128 * 2;
  for (long i = 0; i < g_len; i++) g_uc = i;
  wchar_t v444 = sizeof g_buf - g_len;
  intptr_t v445 = (intptr_t)(((({ int t_ = g_u64; t_ + 1; }) % 2) ? ((g_st.bu8 &= (true != g_sa[2].m_s)) ? g_st.bs5 : UCHAR_MAX) : (*g_puc ? g_wstr[g_i] : ((g_sa[g_sz].m_i | 0x80000000) / g_uc)))) / (g_st.bu8++);
  g_pd = __builtin_bswap16(g_us);
  signed char v446 = true;
  g_wc = g_i128 >> 7;
  int v447 = sizeof(int) * 100;
  g_ll = g_ull % -2;
  unsigned short v448 = SYS_ABS(-300);
  int64_t v449 = g_i64;
  uint32_t v450 = (char *)g_ps - (char *)g_sa;
  g_c16 = ((g_ps->bu3 |= (((64 >= CHAR_MAX) - 1) ? ((1u << 31) ? (32 % -4) : (127 > 15)) : ((*g_pu == g_buf[g_sz]) ? 0x7fffffff : ((-1 >> 1) & g_i)))) < SHRT_MAX) + (-(g_uc) >= ((POS_C > g_ps->bu16) ? (~(g_ps->m_u) ? __builtin_expect(__builtin_expect(g_ps->bu3, 0), 0) : (g_u16 & (g_c |= g_u128))) : (g_sa[g_i].m_uc ? sizeof(g_arr) / sizeof(g_arr[0]) : ((ssize_t)((*g_ps16 != g_ul))))));
  int32_t v451 = (int32_t)(g_pi[-1]) + (__builtin_parity((g_st.m_i ? (g_c32 ? g_c : g_ps->in.arr[g_uc]) : (U'\x10000' ? g_u16 : g_pp->in.v))) >> 8);
  int v452 = g_u128 >> 100;
  g_ps->m_f = (float)0.1;
  long v455 = SYS_MIN(g_i, g_sz);
  int v456 = g_u128 >> 100;
  unsigned __int128 v457 = (unsigned __int128)((300 | (--g_u16))) / (({ int t_ = (SHRT_MAX * g_st.bu16); t_ + 1; }) ? (__imag__ g_cf + 65504.0) : ((g_ps->m_uc <<= g_u8) * (g_u8 &= 31)));
  g_c32 = ('\xff' > ((32767 != (((g_p1 - g_p2) >= 4294967296) << 256)) * 255)) ^ (sys_getc() != (g_sa[2].m_s ? (({ ((INT64_MIN < UINT8_MAX) * 8); }) ? !(((unsigned long)('\0'))) : (-1 >> 1)) : (g_st.m_sz ? (++g_wc) : ((g_i64 <= 0x7fffffff) << (g_u & 7)))));
  g_st.m_l = __builtin_parity((sys_lo8(0xffffffffffffffff) <= g_st.bu16));
  unsigned char v459[] = { g_i64, -1u, [3] = g_ps->bu3 };
  unsigned v463 = -sizeof(int);
  g_wc = g_us / g_uc;
  g_ps->bu3 = 1.0f;
  return;
}
__attribute__((unused)) static unsigned char v478_fn(float x) { return x * 2; }
int fn_2(void) {
  g_u128 = __builtin_abs(g_i);
  double v464 = g_ll * g_ll;
  g_ps->m_f = g_f + 1;
  g_d = g_d * 2;
  signed char v469 = '0' + g_i;
  g_i = g_i8++;
  ssize_t v470 = -g_sz;
  g_i = (g_i64 < (g_st.m_sz ? (g_sc ? g_u64 : (g_us--)) : ((((g_st.m_sz < *g_pu) - 256) != (g_i32 ? (g_ps->m_sz ? 32767 : UINT8_C(300)) : (g_st.m_u ? g_c32 : *g_ps16))) ? NEG_A : __builtin_abs(SCHAR_MIN)))) - (g_st.bs1 > ({ ((g_l >> 63) - (int)sizeof(u'x')); }));
  g_buf[g_i] <<= 255;
  char v471 = (char)(g_u) / g_cf;
  g_pd = __builtin_signbit(g_f);
  ssize_t v472 = (g_u > 3) ? ((g_u > 3) ? (0 ? -129 : 300) : g_u32) : (1 ? g_u64 : (g_i ? g_ll : g_i));
  g_wc = g_b - 256;
  uint64_t v474 = (uint64_t)(g_st.bs1) / 0.1f;
  float v475 = g_i128;
  wchar_t v476 = (wchar_t)(EOF) / g_ps->m_f;
  unsigned long long v477 = g_c ? (g_l < 0 ? (g_b ? g_u8 : UINT_MAX) : g_i64) : (g_b ? g_ull : (g_sz ? g_l : g_u8));
  g_ps->m_u = __builtin_choose_expr(1, g_st.m_us, 0);
  g_st.m_i = g_i16 + g_c16;
  g_i = 1.5;
  g_i = g_eneg * E1_A;
  int16_t v483 = (g_u16 >> 8);
  _Bool v485 = INFINITY;
  g_pi[-1] = *g_ps16;
  g_st.m_us = UCHAR_MAX;
  { ssize_t i = sizeof g_buf; while (i--) g_s = i * 2; }
  for (int i = g_us; i > 0; --i) g_uc = i;
  uintptr_t v486 = g_u16;
  signed char v487 = (signed char)(0) + g_arr[-1 + 2];
  g_c32 /= g_st.bw40;
  ptrdiff_t v488 = (g_u32 & 0xffff);
  int32_t v489 = g_u8;
  knr_def((g_ul |= g_e1));
  int v490 = g_u128;
  int v491 = sizeof(g_i) * CHAR_BIT;
  unsigned __int128 v492 = (__int128)1 << 100;
  struct St v493 = { .m_c = ((--g_c16) ? (((g_st.bu16 ? (g_i8 ? g_c16 : g_st.m_u) : (g_u8 ? g_puc[g_i] : 65536)) * g_ps->m_sz) ? SYS_MIN(({ enum E1 t_ = 'a'; t_; }), +(sizeof(struct Big))) : (g_u128 ? (g_buf[g_i] ? (g_sc = offsetof(struct Big, tail)) : rf_uc(g_sa[2].m_s)) : ((0xfff ^ '\0') ? (g_st.m_s >= g_ps->in.arr[1]) : (g_i16++)))) : ((((char)(SYS_NUL)) + g_i16) ? (-129 ^ (g_st.bu3 <<= g_u32)) : ((*g_ps16 << g_st.bu3) >> 64))), .m_uc = ((g_b += 127) | ({ true; })), .in = { .arr = { 255, (g_sa[g_sz].m_i ^ INT64_C(1)) } }, .bu3 = (--g_st.bu3) };
  intptr_t v498 = g_i8;
  unsigned v499 = (g_p1 - g_p2) / 2;
  g_i = INFINITY;
  g_wc /= (NAN * g_ld);
  enum E1 v502 = (g_u64 & 0xffffffffu);
  g_i = true + g_b;
  unsigned short v504 = SYS_ABS(-300);
  ssize_t v505 = SIZE_MAX;
  g_ps->m_sz = ((__builtin_huge_val() * g_ld) * (sizeof(g_arr) / sizeof(g_arr[0]) & ((USHRT_MAX <= g_ps->bu16) + 3)));
  g_buf[g_i] |= !((({ int t_ = g_u16; t_ + 1; }) << 3));
  g_st.m_sz >>= g_sa[2].m_s;
  g_ps->m_f = g_i;
  g_eneg = g_sc / -2;
  g_pp->in.v ^= (g_st.bw40++);
  unsigned v508 = sys_tolower(g_c);
  int16_t v509 = SYS_HTONS(g_i);
  ptrdiff_t v510 = &g_buf[8] - &g_buf[0];
  for (unsigned i = 0; i < g_l; i++) g_ps->in.arr[i & 3] = i;
  g_i = ({ uint16_t t_ = sys_tolower(g_c); t_; });
  uint64_t v512 = g_f;
  g_ps->m_s = ((uint32_t)((UINT8_C(255) << 0)));
  g_st.m_s >>= (((g_i16 | g_str[g_sz]) <= (255u | (g_st.bs12 <= 4294967296))) * g_us);
  return 0;
}
__attribute__((unused)) static unsigned v518_fn(unsigned char x) { return x * 2; }
__attribute__((unused)) static char v519_fn(float x) { return x - '0'; }
__attribute__((unused)) static long long v531_fn(float x) { return x & 0xff; }
__attribute__((unused)) static _Bool v532_fn(double x) { return 1.5; }
__attribute__((unused)) static int v533_fn(size_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static char v540_fn(char x) { return x * 2; }
__attribute__((unused)) static long long v541_fn(float x) { return (x > 0) ? x : -x; }
int fn_3(void) {
  long double v513 = g_i ? (g_l < 0 ? (g_b ? g_f : g_sc) : g_c16) : (g_i ? g_c16 : (g_sz ? 255 : UINT_MAX));
  uintptr_t v514 = g_i % 256;
  long v515 = 0 ? (g_c ? (g_sz ? g_e1 : g_ll) : g_i16) : (g_b ? g_u32 : (0 ? g_eneg : g_i128));
  uint8_t v516 = g_u64;
  __int128 v517 = (unsigned __int128)UINT64_MAX + 1;
  g_eneg = g_l / 257;
  *g_pi = g_ull;
  g_u128 = ((g_ll & g_i128) >= (g_c32 & 300)) * ((SCHAR_MIN ? (g_sa[1].bu8 ? g_i64 : INT16_MIN) : (g_i8 ? g_st.bu1 : -32769)) != ((uintptr_t)(g_uc)));
  g_st.bu8 *= ((g_i >= g_pp->in.v) | 255);
  g_sa[2].m_s = ({ -128; });
  g_st.bu16 <<= ((wchar_t)(2));
  g_wc = g_uc % 255;
  int v520 = g_i128;
  double v521 = 0x1.fffffep127;
  g_ps->bu16 = (65535 != *g_puc);
  g_i = g_eneg < 1;
  char v525 = SIZE_MAX;
  uint64_t v527 = (--2147483649.0);
  g_ps->m_sz = 1L;
  g_st.bs5 %= 1u;
  ssize_t v528 = SYS_HTONS(g_u);
  __int128 v529 = g_sz ? (g_i ? (g_i ? 0 : g_i128) : g_e1) : (g_l < 0 ? g_l : (1 ? g_c16 : g_l));
  float v530 = g_u128 * 2;
  g_st.m_uc++;
  g_b += +(g_i128);
  { ptrdiff_t i = 0; do { g_s = i * 2; } while (++i < g_us); }
  g_wc = ({ __int128 t_ = ({ uint8_t t_ = g_sa[g_i].m_uc; t_; }); (t_ & 0xff); });
  g_i32 -= (g_f / g_d);
  float v534 = UINT8_C(300);
  g_c32 = ({ int8_t t_ = (g_us ? (g_ps->bu3 ? g_u64 : g_l) : (INT_MIN ? g_st.bu31 : LONG_MAX)); t_ * 2; });
  *g_puc += 256;
  unsigned v535 = g_p2 - g_p1 + 1;
  --g_us;
  { uint8_t i = g_len; while (i--) g_sz = i; }
  unsigned char v537 = g_d * 100;
  char v538 = (char)(g_ps->m_f) * __real__ g_cd;
  int64_t v539 = (g_u32 & 0xffff);
  g_ps->m_u = g_u;
  *g_ps16 -= (255 & -1);
  g_d = g_u;
  g_st.m_l ^= g_st.bs5;
  char v544 = 'ab';
  g_i32 -= __builtin_huge_val();
  float v545 = g_cf;
  uint64_t v546 = g_sz / 2;
  g_st.m_l *= (0x1p64 + -1u);
  if (g_d < g_i) g_i++;
  g_s %= (g_b / 10);
  double v549 = __real__ g_cd;
  g_s = g_i32 % 257;
  g_ssz = g_u16 % sizeof(long);
  int v551 = 3.5e38;
  if (g_f <= 16777216) g_i++;
  return 0;
}
__attribute__((unused)) static _Bool v555_fn(int x) { return 1.5; }
__attribute__((unused)) static long long v558_fn(double x) { return x; }
__attribute__((unused)) static long long v562_fn(long x) { return x * 2; }
__attribute__((unused)) static size_t v564_fn(long x) { return x ? 255 : 256; }
__attribute__((unused)) static enum Neg v567_fn(float x) { return x % 10; }
__attribute__((unused)) static long long v570_fn(unsigned char x) { return x * 2; }
__attribute__((unused)) static unsigned char v574_fn(unsigned char x) { return x ? 255 : 256; }
__attribute__((unused)) static short v578_fn(double x) { return x % 10; }
__attribute__((unused)) static unsigned v585_fn(size_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static long long v587_fn(unsigned char x) { return 1.5; }
void fn_4(void) {
  double v554 = (__int128)1 << 100;
  g_st.bu8 = g_st.bs1 + g_u8;
  g_i = g_st.bs5++;
  { long i = 0; do { g_uc = i; } while (++i < g_us); }
  ssize_t v556 = g_u16;
  ptrdiff_t v557 = g_p2 - g_p1 + 1;
  _Bool v559 = CHAR_MAX;
  g_ps->in.arr[g_uc] = ((unsigned)(UINT64_C(0xffffffffff)));
  g_ps->m_f = g_f * 2.0;
  g_l = __builtin_ffs(g_i);
  int16_t v563 = sizeof g_buf - 1;
  long long v566 = __builtin_fabs(16777216.0);
  *g_ps16 *= __builtin_inff();
  g_u = ({ int8_t t_ = (-(float)0.1); t_ * 2; });
  { unsigned i = 0; do { g_u = i; } while (++i < g_u); }
  char16_t v568 = g_wc + 1;
  g_st.m_sz = ({ uint16_t t_ = g_i128; t_; });
  g_sa[1].bu8 ^= (g_st.m_u ^ g_ps->in.arr[g_uc]);
  _Bool v569 = __real__ g_cd;
  g_i32 = ((g_u128 <<= g_st.bu1) < ({ char t_ = g_ps->bu16; t_; })) ^ ((g_u16++) < __builtin_choose_expr(1, LONG_MAX, 0));
  *g_puc = g_c32;
  int v571 = &g_buf[8] - &g_buf[0];
  g_ps->in.arr[-1 + g_i] = ({ long long t_ = 64; t_; });
  if (g_ps->m_f != 0x7fffffff) g_i++;
  { unsigned i = g_sz; while (i--) g_ps->in.arr[i & 3] = i; }
  if (g_ps->m_f < INT_MAX) g_i++;
  size_t v577 = g_sz + g_i;
  g_i32 = ({ uint32_t t_ = g_puc[g_i]; t_; });
  size_t v579 = g_sz + g_i;
  g_wc++;
  g_u8 = g_u16 * g_st.bs12;
  g_ps->cbv((g_ld / 1L));
  g_uc = ++g_c16;
  char32_t v580 = 0x10000;
  g_sa[1].bu8 = 'a';
  int v581 = (g_p1 - g_p2) / 2;
  char v582 = (char)((g_ps->bu3 + g_c)) / (++g_st.bs12);
  g_uc = __builtin_ctzll(g_ull | 1);
  g_d = g_f * 2.0;
  for (unsigned char i = g_l - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  uint16_t v586 = g_sz / 2;
  g_wc = g_st.m_sz--;
  g_st.bu31++;
  _Bool v588 = 'a' + 200;
  int v589 = (int)(g_st.bw40) + (g_ps->m_f / g_d);
  signed char v590 = (signed char)((g_buf[g_sz] * g_c32)) - 0x1.0000001p0;
  for (unsigned i = g_l; i > 0; --i) g_u = i;
  g_c16 = g_c - g_u16;
  { long i = 0; do { g_i += i; } while (++i < g_i); }
  uint64_t v591 = sys_strlen(g_str);
  return;
}
__attribute__((unused)) static short v601_fn(double x) { return x >> 8; }
__attribute__((unused)) static enum Neg v603_fn(long x) { return x * 2; }
__attribute__((unused)) static _Bool v624_fn(char x) { return x + 1; }
__attribute__((unused)) static int8_t v625_fn(int64_t x) { return (x > 0) ? x : -x; }
unsigned char fn_5(void) {
  g_sz %= g_i64;
  enum E1 v592 = (g_u16 << 8 | g_u8);
  g_c = __builtin_bswap64(g_ull);
  g_st.bs5 = g_st.bs1 ^ g_c;
  uint16_t v593 = (g_u32 & 0xffff);
  g_c = g_st.bu3 ^ 8;
  int8_t v594 = EOF + g_i;
  g_eneg = ({ char16_t t_ = ((enum E1)(g_ps->bu16)); t_; });
  ssize_t v595 = (ssize_t)(({ int t_ = 63; t_ + 1; })) + (g_pi - g_arr);
  g_i = g_eneg < g_u;
  unsigned char v598 = sizeof g_arr / sizeof g_arr[0];
  g_d = g_u;
  g_us = g_st.m_l--;
  g_d *= ((uint8_t)(g_buf[g_i]));
  { unsigned char i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_i); }
  _Bool v602 = 2;
  *g_puc += g_sz;
  for (long i = 0; i < g_us; i++) g_s = i * 2;
  for (size_t i = g_i; i > 0; --i) g_len = i + 1;
  g_st.bu1 += g_sz;
  g_ps->bu16 = __builtin_clz(g_st.m_us | 1);
  g_i = g_eneg | g_u;
  { short i = 0; do { g_s = i * 2; } while (++i < g_u); }
  g_d = g_sz;
  g_st.bs1 -= sys_tolower(g_c);
  g_st.bu16 = g_st.bu3 << g_st.bu3;
  char v608 = SYS_MIN(g_i, g_sz);
  { short i = 0; do { g_c = g_str[i]; } while (++i < g_sz); }
  g_st.bu31 /= g_cd;
  __int128 v609 = -1;
  g_eneg = NEG_A | POS_C;
  ssize_t v612 = CHAR_MAX;
  g_ps->cbv(~(g_st.m_sz));
  g_sc = __builtin_abs(g_i);
  ssize_t v613 = INT_MIN;
  g_e1 = (INT_MIN < (--g_b)) * (g_i32 <= NEG_A);
  uint64_t v614 = (uint64_t)((g_pp->in.v &= 65536)) - (g_ps->m_d * 0x1.000002p0);
  vari(0, g_ps->m_d, __builtin_fabs(g_ld));
  g_u16 = ({ int32_t t_ = ((short)(*g_pi)); t_; });
  ptrdiff_t v615 = g_pi - g_arr;
  for (size_t i = 0; i < g_us; i++) g_s = i * 2;
  int64_t v616 = g_ssz < 0 ? 0 : g_ssz;
  g_uc = g_b ? 255 : 256;
  g_uc = g_b ? 255 : 256;
  char v619 = g_b ? (g_l < 0 ? (g_i ? g_i16 : g_c) : 1.5) : ((g_u > 3) ? g_pd : (1 ? g_u16 : 0));
  g_ps->bs5 <<= (INT8_MIN / (g_i | 1));
  long v620 = WCHAR_MAX;
  for (size_t i = 0; i < g_sz; i++) g_us = i << 1;
  short v621 = &g_buf[8] - &g_buf[0];
  for (ssize_t i = g_len - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  g_ps->bu16 |= 1u << 15;
  int v622 = (int)((-1e10)) + ((PTRDIFF_MAX == g_ssz) + 8);
  { unsigned i = g_us; while (i--) g_s = i * 2; }
  enum E1 v623 = g_sz * 2;
  *g_puc += g_sz;
  g_b = __builtin_object_size(g_buf, 0);
  return 0;
}
__attribute__((unused)) static int8_t v662_fn(int x) { return -1; }
__attribute__((unused)) static int v666_fn(unsigned char x) { return x * 2; }
void fn_6(void) {
  char16_t v626 = L'\xffff';
  g_c16 = g_u8 << g_st.bu16;
  __int128 v627 = g_u128;
  for (size_t i = 0; i < g_len; i++) g_f += i;
  for (unsigned char i = sizeof g_buf - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  g_c16++;
  uint16_t v628 = (uint16_t)(g_sa[2].m_s) + sys_lo8(g_ps->m_sz);
  { short i = g_l; while (i--) g_us = i << 1; }
  --g_st.m_s;
  unsigned char v629 = sizeof(struct Big);
  double v630 = g_i;
  char16_t v631 = WCHAR_MAX;
  g_ull |= ((((CHAR_BIT >> 4) < (g_st.m_s |= g_i8)) - 8) ^ false);
  uint32_t v632 = (uint32_t)(g_d) - g_sc;
  { unsigned i = g_u; while (i--) g_us = i << 1; }
  g_i = true + g_b;
  int16_t v634 = INT_MIN;
  _Bool v635 = INT64_MAX;
  long double v636 = g_st.m_us;
  g_st.bs12 = g_st.bu16 + g_u16;
  unsigned char v638 = g_p2 - g_p1 + 1;
  g_i = true + 1;
  int v640 = SYS_HI(g_u);
  unsigned short v641 = true;
  g_f = g_sz;
  double v644 = false;
  *g_puc += 256;
  float v646 = g_i;
  _Bool v647 = g_c ? (g_sz ? (g_sz ? g_eneg : -129) : -1) : (g_i ? g_i16 : (g_l < 0 ? g_wc : g_sc));
  int16_t v648 = SIZE_MAX;
  g_d = g_d * 2;
  g_i8 = __builtin_signbit(g_f);
  g_uc = g_b ? 255 : 256;
  g_st.bw40 = g_st.bu31 - 1;
  vari(0, __builtin_bswap32(((65536 / 7) & (g_pi[-1] &= g_ps->m_u))), (g_i32 & ((g_pi - g_arr) | (g_st.m_s / (g_i | 1)))));
  ssize_t v652 = INT_MIN;
  union Un v656 = { .f = (g_d + UINT64_C(0xffffffffff)) };
  g_ull = 1 << sizeof(int);
  unsigned v659 = g_f + 0.5f;
  for (int i = 0; i < g_sz; i++) g_buf[i] = i;
  for (short i = g_len; i > 0; --i) g_uc = i;
  g_st.m_uc = g_i16 & g_c;
  unsigned v660 = sizeof(long) * g_i;
  unsigned long long v661 = INT_MAX;
  int v663 = g_u128 >> 100;
  g_st.bu31 += __builtin_inff();
  unsigned v664 = g_l < 0 ? (g_i ? (g_i ? -1 : g_wc) : g_sz) : (g_i ? g_ll : (g_l < 0 ? g_i32 : g_i8));
  short v665 = (int)sizeof(struct Big);
  g_uc = g_b ? 255 : 256;
  float v668 = sys_getc();
  unsigned v670 = 2147483647.0;
  for (ptrdiff_t i = sizeof g_buf - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  g_c32 = ((255 * ((unsigned short)((POS_C % 16)))) >= g_e1) & (((!(g_ps->in.arr[g_uc]) << 31) != ({ CHAR_BIT; })) == SYS_NUL);
  g_b = g_i16 / 0x7f;
  g_c32 ^= (-(g_pi[-1]) & (((uint32_t)(g_buf[g_i])) / sizeof(int)));
  g_st.m_uc = g_st.bu16 % g_st.bw40;
  int v671 = (int)((&g_buf[8] - &g_buf[1])) - (({ int t_ = 0xffffffff; t_ + 1; }) ? (g_cd * 2) : (8 - (g_i32 += g_arr[-1 + 2])));
  int8_t v672 = g_pd;
  return;
}
__attribute__((unused)) static enum Neg v685_fn(long x) { return x ? 255 : 256; }
__attribute__((unused)) static uint16_t v698_fn(int x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static unsigned v701_fn(unsigned char x) { return x & 0xff; }
__attribute__((unused)) static char v720_fn(unsigned char x) { return x + 1; }
int fn_7(void) {
  int v674 = g_f + 0.5f;
  g_st.bs1 += (SYS_MIN((g_i16 * g_ull), (++g_c)) ^ ((uintptr_t)((++g_st.bs12))));
  g_u8 = g_us << g_i;
  g_us = (g_eneg > ((uint64_t)(g_u128))) ^ ((g_sa[2].m_s <<= __builtin_ffsll(16)) <= __builtin_choose_expr(1, (+(g_l) % 2), 0));
  g_i = 2.5f;
  double v677 = ((((unsigned long)((255u >> g_st.bu3))) <= (UCHAR_MAX / g_sz)) - 8);
  g_i = 1.5;
  g_d = g_f + 1;
  unsigned char v683 = sizeof g_arr / sizeof g_arr[0];
  int64_t v684 = g_l;
  *g_puc += 1;
  g_uc = ++g_st.bu31;
  g_i = 1.5;
  float v688 = 256;
  long v690 = g_pend - g_p1;
  struct St *v695 = &(struct St){ .m_s = __builtin_parity(-(+(g_ull))), .bs5 = ((g_cf + 1.0) * ((0.5 / g_ld) * -(g_st.bu1))) };
  g_eneg = g_eneg + 1;
  size_t v700 = g_f;
  int v702 = 1.0;
  g_uc = g_b ? 255 : 256;
  g_eneg = NEG_A | POS_C;
  unsigned short v706 = INT64_MAX;
  unsigned long long v707 = -1;
  g_b |= g_i;
  g_st.m_us = g_b >> 255;
  _Bool v710 = 3.5e38;
  for (size_t i = g_len; i > 0; --i) g_uc = i;
  unsigned v711 = WCHAR_MAX;
  g_sa[g_i].m_uc ^= g_i;
  ptrdiff_t v712 = g_u32;
  g_sa[g_i].m_uc ^= g_i;
  short v713 = &g_buf[8] - &g_buf[0];
  g_b &= g_uc;
  g_i64 = ((g_b--) >= 1L) | (15 > g_u128);
  size_t v715 = g_p1 - g_p2;
  short v716 = g_b ? (g_c ? (g_c ? g_i128 : g_u64) : g_u32) : (g_c ? g_c32 : (g_sz ? g_f : g_i128));
  g_u64 = (((g_wc |= g_u128) + ((ptrdiff_t)(rf_s16('\0')))) <= g_e1) | ((((E1_B != g_ps->in.arr[-1 + g_i]) >= rf_uc(g_i16)) > (((char)(g_sa[g_i].m_uc)) ^ (g_i16 |= _Alignof(long double)))) < SYS_HI((((g_i64 > 0x7fffffff) | 3) ? ((65535 ? (UCHAR_MAX ? g_u16 : NEG_A) : (g_ps->bs5 ? (255 & -1) : SCHAR_MIN)) ? (g_u8--) : __builtin_abs(g_sc)) : (sys_bswap16(g_l) ? g_sa[g_sz].m_i : SYS_MIN(g_ps->m_sz, g_c)))));
  g_b = g_b / 255;
  g_st.m_i -= __builtin_floor(((-2147483649.0 * 0.1L) / 0x1p64));
  int v718 = g_cd;
  g_ps->m_c += (-(g_cf + 1.0));
  _Bool v719 = g_cf * g_d;
  g_ps->bu16 |= 0x100;
  g_c16 = g_u16--;
  long double v721 = 0;
  *g_ps16 -= ((ptrdiff_t)(({ unsigned char t_ = g_l; t_; })));
  int32_t v723 = sizeof g_buf - g_len;
  g_i = g_st.m_s++;
  *g_ps16 -= (g_i / 16);
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  _Complex float v724 = g_sz ? (g_c ? ((g_u > 3) ? g_i : g_wc) : g_i128) : (1 ? g_uc : (g_sz ? g_e1 : g_i64));
  g_st.m_c = !(g_st.m_c);
  for (uint8_t i = 10; i > 0; --i) g_f += i;
  g_st.bs1 >>= ((((++g_b) ? ((g_st.bs5 ? (UINT16_MAX ? 127 : g_i8) : (EOF ? g_u128 : 'a')) ? INT_MIN : 0x80000000) : (((CHAR_MAX <= (1 << 15)) | 2) ? g_st.bu16 : (++g_b))) <= (g_i * (g_ps->m_c - g_st.bs1))) | 8);
  _Bool v725 = EOF;
  g_eneg = g_ssz / 2;
  return 0;
}
__attribute__((unused)) static size_t v750_fn(char x) { return 300; }
__attribute__((unused)) static float v755_fn(float x) { return -1; }
__attribute__((unused)) static unsigned char v769_fn(int x) { return x >> 8; }
unsigned char fn_8(void) {
  g_sa[g_sz].m_i /= g_ssz;
  g_i16 -= (g_ps->m_s - ({ int t_ = E1_A; t_ + 1; }));
  g_ps->m_c = g_st.bu3;
  g_st.m_us = (g_cf + 1.0);
  (*g_fp_v)((((g_e1 |= g_st.bu1) != (g_st.m_sz ? (g_i ? g_ps->bu16 : g_i128) : (g_st.m_sz ? g_ps->bu16 : g_st.m_l))) + 8));
  float v726 = SYS_HI(g_u);
  g_st.bu1 >>= ((g_st.m_s % 3) >= g_i128);
  g_arr[-1 + 2] = ((16 == g_s) & (--g_st.bu1));
  g_i128 = g_i128 % 255;
  g_i = -0.5;
  g_u16 = -1 >> 0;
  signed char v729 = g_c - '0';
  g_u16 = g_eneg << 16;
  int32_t v730 = INT8_MIN;
  g_e1 ^= (g_uc / 16);
  struct St *v735 = &(struct St){ .m_s = ((CHAR_MAX != (*g_pu % 7)) << 3), .bs5 = (-129 ? (EOF ? (g_uc ? (g_ull ? g_ps->bs5 : g_u) : (PTRDIFF_MAX ? '\0' : 65535)) : g_sa[1].bu8) : (({ int t_ = g_ps->bu3; t_ + 1; }) ? (*g_puc <<= g_ps->bu3) : g_st.m_us)) };
  char v736 = L'\xffff';
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] << 1;
  enum E1 v737 = g_sz * 2;
  g_st.m_c = g_st.bu31 - -1;
  enum Neg v738 = (g_u64 & 0xffffffffu);
  unsigned v740 = (((long double)(g_sa[g_sz].m_i)) / __builtin_sqrtf(g_d));
  g_wc = g_pd << 63;
  float v741 = g_u128;
  _Bool v742 = 0.5;
  g_l = g_i8 >> g_st.bu3;
  short v744 = g_d * 100;
  struct St v745 = { .m_c = ((g_st.bu3 & g_ps->m_i) | *g_pu), .m_uc = (g_ps->m_u |= POS_C), .in = { .arr = { 127, 7 } }, .bu3 = ((double)(((long double)(32768)))) };
  g_ps->m_uc %= (g_st.bs5--);
  g_ps->cbv((g_sa[1].bu8 += g_i64));
  g_st.m_s = g_uc & g_us;
  unsigned v751 = g_p2 - g_p1 + 1;
  g_i8 = g_us % g_c;
  g_st.m_s++;
  _Complex float v752 = g_d;
  g_l = ({ unsigned long long t_ = (((sizeof(int) <= g_us) - 2) - g_st.bw40); t_ * 2; });
  intptr_t v753 = g_i * g_sz;
  _Complex float v754 = g_sz ? ((g_u > 3) ? (0 ? g_pd : g_i8) : g_sz) : (g_l < 0 ? 300 : (g_b ? g_u8 : 1u));
  g_wc = g_st.bw40 % g_i8;
  size_t v756 = SYS_MIN(g_i, g_sz);
  double v757 = g_cf * g_d;
  { long i = 0; do { g_uc = i; } while (++i < g_us); }
  long long v758 = sys_bswap16(g_u);
  g_sa[g_i].m_uc ^= g_i;
  uint64_t v759 = g_sz / 2;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] << 2;
  char v761 = g_f + 0.5f;
  double v762 = __builtin_bswap64(100);
  g_c++;
  uint16_t v764 = g_sz - 1;
  uint16_t v765 = g_i ? (g_c ? (g_i ? g_i16 : g_e1) : 255) : (1 ? g_i8 : (g_c ? g_i8 : g_s));
  enum Neg v766 = g_len - sizeof(int);
  g_st.bs1 = g_sc ^ g_s;
  ssize_t v767 = SYS_HTONS(g_i);
  char32_t v768 = g_pd;
  g_st.bu8 /= (INT64_C(1) | (NEG_A & '\x80'));
  g_ul = g_uc % 2;
  return 0;
}
__attribute__((unused)) static enum Neg v774_fn(char x) { return x & 0xff; }
__attribute__((unused)) static unsigned char v780_fn(int64_t x) { return 1.5; }
__attribute__((unused)) static enum Neg v818_fn(unsigned x) { return 300; }
__attribute__((unused)) static float v820_fn(size_t x) { return x; }
int fn_9(void) {
  int16_t v770 = g_u % 256;
  g_sc += g_st.m_sz;
  uint64_t v772 = g_f;
  int v773 = g_ll;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] ^ 1;
  g_u = g_i64 / 0x10000;
  g_ul = __builtin_bswap16(g_us);
  int v775 = u'\xff';
  double v776 = g_u128;
  ssize_t v777 = (ssize_t)(65504.0) + ('\0' << 0);
  long long v778 = -1;
  g_st.bu31 %= ({ g_ps->in.arr[g_uc]; });
  char v779 = true;
  g_sa[g_i].m_uc = (g_st.bu3--);
  g_pd = g_wc >> 32;
  g_i = -0.5;
  g_l = ({ unsigned t_ = (g_arr[-1 + 2] / g_sz); (t_ & 0xff); });
  unsigned long long v783 = -1;
  ssize_t v784 = g_i % 256;
  wchar_t v785 = '0' + g_i;
  g_ps->m_f = g_f * 2.0;
  knr((++g_wc));
  wchar_t v788 = g_sz / 2;
  ptrdiff_t v789 = SYS_MIN(g_i, g_sz);
  char v790 = sizeof(struct Big);
  uint16_t v792[] = { g_c32, 0x1ff, [3] = g_st.m_l };
  float v796 = -0.0;
  g_sa[g_i].m_uc ^= g_i;
  double v798 = g_ll * g_ll;
  __int128 v799 = (__int128)(((double)(g_sz))) / ({ int t_ = g_sa[2].m_s; t_ + 1; });
  uint32_t v800 = g_p1 - g_p2;
  int v801 = (int)(g_i16) - (g_cd * 2);
  g_st.bu31 |= g_u;
  uint32_t v802 = -g_sz;
  _Bool v803 = g_cf;
  g_e1 = g_i8 % 10;
  g_u64 = ({ unsigned long t_ = (g_c ? g_ps->m_d : g_ps->m_f); t_ * 2; });
  g_uc = g_st.bw40--;
  int v804 = g_u128;
  g_u8 = ({ int8_t t_ = g_cf; t_ + 1; });
  ptrdiff_t v805 = g_pend - g_p1;
  g_i32 = __builtin_expect(g_l, 0);
  char v807[] = { UINT8_MAX, 0x80000000, [3] = g_sc };
  short v811 = sys_bswap16(g_u);
  union Un v815 = { .c = ((g_wc < g_uc) + 256) };
  g_s = g_u8 + g_i16;
  g_b += 1;
  g_st.bu8 = g_st.bu16 / g_st.bu1;
  g_st.bs12 = g_st.bs5 * g_wc;
  _Bool v819 = SYS_MIN(g_uc, 300);
  g_i64 = __builtin_signbit(g_f);
  g_eneg = __builtin_expect(g_l, 0);
  g_st.bw40 <<= (g_puc[g_i] + g_b);
  ptrdiff_t v821 = (ptrdiff_t)((g_s = g_st.m_u)) / g_buf[g_i];
  uint32_t v822 = g_u16;
  int32_t v823 = g_u % 256;
  return 0;
}
__attribute__((unused)) static int v824_fn(size_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static long long v825_fn(int x) { return x & 0xff; }
__attribute__((unused)) static long long v827_fn(size_t x) { if (x) return x; return 0; }
__attribute__((unused)) static size_t v831_fn(unsigned char x) { return x ? 255 : 256; }
__attribute__((unused)) static short v832_fn(long x) { return -1; }
__attribute__((unused)) static int v834_fn(double x) { return x; }
__attribute__((unused)) static uint16_t v855_fn(char x) { return x; }
__attribute__((unused)) static int8_t v858_fn(int x) { return x & 0xff; }
unsigned char fn_10(void) {
  for (unsigned i = g_l; i > 0; --i) g_ps->in.arr[i & 3] = i;
  float v826 = g_ll;
  g_b = g_u16 >> 1;
  g_st.m_c += g_sa[g_sz].m_i;
  g_c32 = g_u64 / 3;
  enum E1 v828 = g_i64;
  g_c16 = ((g_ps->m_uc - g_buf[g_i]) >= ((g_st.m_u != g_eneg) | g_ll)) | (g_st.bu8 != *g_puc);
  long v829 = 0 ? (g_i ? (g_l < 0 ? -1 : g_u128) : g_i16) : (g_i ? g_i128 : ((g_u > 3) ? g_u32 : g_u16));
  for (unsigned i = g_u - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  _Complex double v830 = (_Complex float)1.5;
  g_arr[-1 + 2] += (g_c >> g_i);
  g_u = __builtin_isnan(g_d);
  unsigned char v833 = '\0';
  g_st.bs1 = g_st.bs1 >> g_wc;
  g_f = g_f + 1;
  float v837 = g_pp->in.v;
  char v840 = g_d * 100;
  g_ps->bu16 |= g_uc;
  g_st.m_uc = g_cf;
  for (uint8_t i = g_i - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  g_sa[g_i].m_uc ^= 0xff;
  unsigned short v841 = PTRDIFF_MIN;
  int16_t v842 = g_u64;
  g_ps->m_f /= g_i32;
  enum Neg v843 = g_sz;
  uint32_t v844 = (g_u8 << 8);
  g_b ^= 1;
  enum E1 v846 = g_l;
  g_pi[-1] = sys_getc();
  union Un v850 = { .c = ((unsigned long)(g_c16)) };
  g_st.m_s = (sizeof(int) | -128);
  uintptr_t v852 = g_u % 256;
  g_c16 = __builtin_strlen(g_str);
  char v853 = -sizeof(int);
  g_ull = __builtin_strlen(g_str);
  { unsigned char i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < g_len); }
  g_u128 %= g_ull;
  for (size_t i = 0; i < g_ps->m_sz; i++) g_c = g_str[i];
  g_st.m_us = g_i16 | g_st.bs12;
  g_buf[g_i] = ((ssize_t)(g_pp->in.v));
  char v854 = WCHAR_MIN;
  g_st.bs12 /= (*g_ps16 ? (g_ps->in.arr[g_uc] ? g_puc[g_i] : g_c) : (0x80000000 ? 'a' : g_uc));
  signed char v856 = INT_MIN;
  _Bool v857 = 'ab';
  g_sa[g_i].m_uc ^= g_c;
  g_uc = g_i8 / g_u16;
  g_st.bs1 -= -(g_ps->in.arr[1]);
  g_st.bs12 *= sys_fabsf(1.0f);
  double v859 = g_u128 & 0xffffffff;
  g_u16 = g_u / 2;
  char v860 = -sizeof(int);
  long long v861 = (__int128)1 << 100;
  return 0;
}
__attribute__((unused)) static unsigned char v883_fn(double x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int8_t v889_fn(int x) { return x % 10; }
unsigned char fn_11(void) {
  enum Neg v862 = NEG_A;
  g_sa[g_i].m_uc ^= 0xff;
  _Bool v865 = g_f;
  g_c = ((1 << 15) < (g_pi - g_arr)) + (NEG_B != *g_ps16);
  _Bool v866 = SYS_ABS(g_i);
  g_i = 1e10;
  g_i = g_st.m_us++;
  { size_t i = 0; do { g_len = i + 1; } while (++i < g_u); }
  double v869 = g_u128 >> 100;
  signed char v870 = EOF + g_i;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] ^ g_uc;
  struct Pair v873 = { INFINITY, { g_ps->in.arr[g_uc] } };
  uint16_t v876 = (g_u64 >> 32);
  _Bool v877 = (_Bool)(g_ps->bu16) - INT8_MIN;
  g_st.m_u = g_wstr[g_i];
  g_u128 >>= g_ps->in.arr[-1 + g_i];
  int16_t v878 = (int16_t)((g_ps->m_i / (g_i | 1))) - __builtin_huge_val();
  take_sz(2147483647.0);
  g_st.bs1 >>= __builtin_bswap64(g_arr[-1 + 2]);
  int64_t v879 = g_u8;
  { size_t i = 0; do { g_buf[i] = i; } while (++i < g_len); }
  g_ps->in.arr[-1 + g_i] = (g_st.bs12 ? (CHAR_BIT ? NEG_B : 65536) : (127 ? g_st.m_i : g_st.bs12));
  unsigned __int128 v880 = g_i128 >> 64;
  g_pd <<= ({ intptr_t t_ = UINT64_MAX; t_; });
  g_i8 <<= (PTRDIFF_MAX + 0x7fffffff);
  short v881 = (short)(((size_t)(NEG_A))) / sys_getc();
  short v882 = g_c - '0';
  g_st.m_u = g_uc ^ 8;
  g_st.bu8 *= (g_st.bu31 + offsetof(struct Big, tail));
  g_i16 = g_wc & g_b;
  uint64_t v884 = (g_u8 << 8);
  g_st.bu1 = g_wc - g_st.bu1;
  uint64_t v885 = 0 ? (g_i ? (g_i ? g_ssz : g_s) : 1u) : (1 ? g_pd : (g_b ? g_eneg : g_us));
  int32_t v886 = g_sz / 2;
  g_st.m_s = g_i8;
  double v887 = 1.5;
  _Bool v890 = __real__ g_cd;
  g_sc = __builtin_choose_expr(1, 300, 2);
  struct Pair v893 = { SYS_NUL, { ((double)(g_f)) } };
  g_uc = g_b << g_b;
  enum Neg v897 = 3;
  g_wc = __builtin_abs(g_i);
  uint32_t v899 = (g_p1 - g_p2);
  if (g_d != 0) g_i++;
  g_wc = ({ uint32_t t_ = +(EOF); t_ * 2; });
  g_ssz >>= 4294967296;
  g_ssz = g_i64 / 0x10000;
  _Complex double v902 = g_cd * 2;
  intptr_t v903 = g_pd;
  short v904 = (char *)g_ps - (char *)g_sa;
  g_c32 = g_c32 >> 8;
  ssize_t v905 = sizeof g_buf - g_len;
  int16_t v906 = (g_u8 << 8);
  unsigned short v907 = SYS_ABS(g_i);
  g_d = g_i;
  unsigned char v910 = g_pi - g_arr;
  ssize_t v911 = sizeof g_buf - g_len;
  g_d = g_f + 1;
  return 0;
}
__attribute__((unused)) static _Bool v942_fn(double x) { return x % 10; }
__attribute__((unused)) static unsigned v946_fn(long x) { return -1; }
__attribute__((unused)) static short v949_fn(double x) { return x & 0xff; }
__attribute__((unused)) static unsigned char v957_fn(unsigned x) { return x ? 255 : 256; }
unsigned char fn_12(void) {
  g_st.m_us = g_st.bu3 ^ g_us;
  *g_pu ^= g_ps->m_i;
  unsigned long v914 = EOF;
  g_u32 = __builtin_signbit(g_f);
  float v915 = 1.0;
  char v916 = g_wstr[0];
  g_ps->in.arr[1] = g_buf[g_sz];
  g_c = (__builtin_ffsll(({ int16_t t_ = *g_ps16; t_; })) == (g_u8--)) | (SIZE_MAX != ({ (0x80000000 / sizeof(int)); }));
  short v917 = g_p2 - g_p1 + 1;
  int v918 = '0' + g_i % 10;
  g_ps->m_i &= (!(UINT16_MAX) ? ((g_wc |= ((UCHAR_MAX == 64) * 255)) ? g_i32 : INT_MAX) : (LONG_MAX ? (*g_ps16 / g_uc) : (((int32_t)(g_e1)) << g_st.bu3)));
  if (g_f >= 16777216) g_i++;
  g_ps->bs5 = (0.1 * g_ps->m_f);
  _Bool v921 = g_cd;
  size_t v922 = SYS_NUL;
  unsigned char v923 = u'\xff';
  g_ld -= (-(0.5 + g_d));
  g_st.bw40 = g_st.bu31 - g_st.bu1;
  *g_ps16 ^= ({ int t_ = SIZE_MAX; t_ + 1; });
  int v924 = UINT16_MAX;
  int16_t v925 = UINT_MAX;
  long double v926 = 32768;
  short v929[] = { sizeof(int), ~0u, [3] = ((int32_t)((__builtin_abs(g_i8) ^ g_pd))) };
  g_c = g_u128 >> -1;
  float v933 = ~0u;
  g_ul = ({ char t_ = (&g_buf[8] - &g_buf[1]); t_ + 1; });
  for (uint32_t i = 0; i < g_us; i++) g_c = g_str[i];
  uint16_t v935 = UINT16_MAX;
  g_i = g_eneg * NEG_B;
  float v938 = 0.5;
  uint64_t v940 = g_pd;
  ptrdiff_t v941 = g_c == EOF;
  g_u16 = g_st.bw40 << g_st.bw40;
  g_s &= ((intptr_t)(g_ll));
  char16_t v943 = g_wc + 1;
  short v944 = 'a' + 200;
  { size_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_sz); }
  int v945 = g_cf;
  g_sa[g_i].m_uc ^= 0xff;
  short v947 = (short)(((__builtin_ffsll(65536) << g_i) ? (-0x1p24) : (g_cf * 1.0L))) / -2.5;
  char32_t v948 = g_l;
  g_ssz = g_u >> 16;
  g_sa[g_i].m_uc ^= g_c;
  g_st.bu8 ^= g_c;
  g_st.bu31 -= 63;
  unsigned char v950 = g_c - '0';
  g_u128 = ({ intptr_t t_ = (!(g_st.m_us) ^ (++g_st.bu31)); (t_ & 0xff); });
  g_st.m_uc = ((g_st.m_uc < sys_lo8(g_eneg)) << 8);
  float v951 = PTRDIFF_MIN;
  unsigned char v952 = offsetof(struct St, m_sz);
  if (g_d <= UINT64_MAX) g_i++;
  unsigned v956 = NEG_B;
  g_l = __builtin_constant_p(g_i);
  wchar_t v958 = (int)g_sz - g_i;
  unsigned long long v959 = (__int128)1 << 100;
  g_sa[2].m_s %= g_pi[-1];
  return 0;
}
__attribute__((unused)) static long long v961_fn(int x) { return -1; }
__attribute__((unused)) static char v969_fn(float x) { return x * 2; }
__attribute__((unused)) static char v979_fn(char x) { return x + 1; }
int fn_13(void) {
  for (size_t i = 0; i < g_ps->m_sz; i++) g_c = g_str[i];
  g_uc = ++g_b;
  int v960 = (unsigned __int128)UINT64_MAX + 1;
  g_st.m_uc |= ((long long)(E1_A));
  g_e1 = ({ unsigned long t_ = (INT_MAX == 16); t_; });
  *g_ps16 = (128 % 16);
  *g_ps16 -= !(UINT8_C(300));
  enum E1 v962 = (enum E1)(({ int t_ = *g_pi; t_ + 1; })) / (1L << 64);
  g_uc *= '\0';
  g_i128 <<= (g_st.m_i + g_u8);
  short v963 = "abc"[1];
  struct St *v968 = &(struct St){ .m_s = 300, .bs5 = (g_d / 2147483648.0) };
  g_i16 = g_st.bu31 % g_st.bs5;
  long double v970 = (0x1.000002p0 / g_ps->m_f);
  intptr_t v972 = (intptr_t)(((float)(1e10))) / (g_st.bs1 = g_ps->bu3);
  g_uc = g_b ? 255 : 256;
  g_u8 = g_u8 + g_wc;
  g_sa[g_i].m_uc ^= 0x100;
  g_st.m_uc = (g_i >= 63);
  g_e1 = ((g_wc >> 31) < __builtin_abs(0xfff)) * (sizeof(int) < 0xffffffffffffffff);
  long v974 = g_l < 0 ? (1 ? (g_sz ? g_u16 : g_ll) : g_eneg) : (0 ? g_b : ((g_u > 3) ? 300 : g_u));
  char v975 = SYS_HI(g_u);
  g_st.m_uc = g_c16 % g_wc;
  int32_t v976 = -g_sz;
  float v977 = DBL_MIN;
  g_st.bs1 = g_st.bw40 / g_i8;
  short v980 = SYS_MIN(g_i, g_sz);
  uint8_t v981 = (uint8_t)(-INFINITY) / 0;
  char16_t v982 = g_u32;
  _Complex float v983 = g_cd;
  g_st.m_s = g_u8 >> g_st.bs5;
  g_st.bs5 = g_i16 - 255;
  g_i16 = g_st.bs1 >> g_st.bw40;
  { long i = g_ps->m_sz; while (i--) g_arr[i % 10] = g_sz - i; }
  unsigned v984 = (char *)g_ps - (char *)g_sa;
  g_st.m_us *= (g_ps->m_c | -128);
  g_ll &= (*g_puc << g_st.bu3);
  unsigned __int128 v985 = g_u128;
  unsigned v986 = (unsigned)((g_sa[g_sz].m_i &= g_sz)) + g_pp->in.v;
  unsigned char v988[] = { (g_b != g_ll), INT8_MIN, [3] = __builtin_clz(UINT16_MAX | 1) };
  g_fp_v(g_st.bw40);
  ptrdiff_t v992 = (g_u32 >> 16);
  *g_pu = ((int16_t)(L'\xffff'));
  _Complex float v993 = g_cd;
  unsigned long long v994 = -1;
  char32_t v995 = WCHAR_MAX;
  uint16_t v996 = (uint16_t)((0xfff - SYS_NUL)) - (INT64_C(1) ? g_ps->m_f : g_ps->m_f);
  g_ps->m_sz = ((g_ps->m_uc > E1_A) - 255);
  g_st.bw40 = g_st.bu1 | g_i8;
  ptrdiff_t v997 = CHAR_MAX;
  g_i = NAN;
  uint32_t v1000 = (uint32_t)(INT8_MIN) + g_arr[-1 + 2];
  g_ps->cbv((INT8_MAX != g_ps->m_s));
  g_u8 = g_st.bw40 * g_st.bs1;
  enum E1 v1001 = g_l;
  unsigned v1003 = g_d * 100;
  g_wc = g_sc & 255;
  return 0;
}
__attribute__((unused)) static char v1004_fn(float x) { if (x) return x; return 0; }
__attribute__((unused)) static long long v1032_fn(char x) { return -1; }
__attribute__((unused)) static float v1051_fn(int x) { return x >> 8; }
__attribute__((unused)) static int8_t v1056_fn(float x) { return 300; }
void fn_14(void) {
  g_st.m_c &= (--g_st.bs12);
  g_i16 = __builtin_signbit(g_f);
  enum Neg v1005 = g_uc;
  long long v1007 = g_i128 >> 64;
  union Un v1011 = { .c = g_ps->m_d };
  if (g_f > 0x7fffffff) g_i++;
  g_uc = ++g_wc;
  uint32_t v1015 = (g_p1 - g_p2) / 2;
  g_u128 = g_u64 << 24;
  g_i16 = ((g_st.bu8 >> 64) >= (g_st.m_i = (g_wc ? (offsetof(struct St, m_l) ? INT16_C(-1) : g_c32) : (g_buf[g_sz] ? UINT8_MAX : g_sa[g_sz].m_i)))) ^ (({ ptrdiff_t t_ = (POS_C / 3); t_; }) != ((char)((INT16_MIN + U'\x10000'))));
  unsigned char v1016 = g_p1 - g_p2;
  float v1017 = -1;
  *g_pi &= (g_ps->m_i &= g_ps->in.arr[g_uc]);
  for (ssize_t i = g_len - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  enum Neg v1018 = POS_C;
  uintptr_t v1020 = g_u8;
  if (g_f == 16777216) g_i++;
  for (int i = g_ps->m_sz; i > 0; --i) g_s = i * 2;
  struct Pair v1025 = { g_ps->bu16, { (false * ((unsigned short)(g_st.bw40))) } };
  g_i = 2.5f;
  int16_t v1030 = SYS_ABS(-300);
  char v1031 = L'\xffff';
  g_i = g_eneg | g_u;
  char v1035 = SYS_HTONS(g_i);
  float v1036 = (!('\0') ? (sys_getc() ? sys_tolower(g_c) : __builtin_clrsb(63)) : (g_s ? ((uint32_t)(g_sa[g_i].m_uc)) : g_u128));
  --g_st.m_s;
  knr_def(((~0u * g_c16) & ((ssize_t)(64))));
  if (g_d <= INT_MAX) g_i++;
  enum E1 v1040 = (enum E1)(((g_ps->m_f + 1e40f) * ({ UINT32_C(1); }))) - ((g_buf[g_sz] ? (g_ssz ? g_st.bs5 : g_st.bs5) : (g_l ? g_c16 : g_ps->m_uc)) ? (((g_st.m_i <= g_st.m_c) - 255) ? (-1 & g_u128) : g_st.bu1) : (('\0' <= g_st.bu1) ? ((uint8_t)(sizeof(struct Big))) : __builtin_bswap64(g_i128)));
  char16_t v1041 = (char16_t)(((SIZE_MAX - g_st.bu8) ? (~(UINT8_C(300)) ? SYS_MIN(EOF, g_ps->m_sz) : *g_pi) : (INT64_C(1) ? (g_ps->bs5 >= offsetof(struct Big, tail)) : ({ *g_pi; })))) * (-(DBL_MAX / false));
  g_st.bu16 <<= g_u16;
  double v1042 = g_ll;
  g_st.m_uc = g_st.bu1 >> 2;
  g_buf[g_sz] /= '\0';
  g_ps->m_f = g_ld;
  { unsigned char i = g_i; while (i--) g_arr[i % 10] = g_sz - i; }
  int v1045 = g_i128 + g_u;
  long v1046 = &g_buf[8] - &g_buf[0];
  uint32_t v1047 = (uint32_t)(__imag__ g_cf) - __builtin_nanf("");
  intptr_t v1048 = g_sz ? (g_l < 0 ? (g_sz ? 1.5 : g_wc) : g_i16) : (g_sz ? g_u64 : (0 ? g_i32 : g_u32));
  g_sc &= g_i16;
  unsigned __int128 v1049 = g_ll * g_ll;
  g_b = ((g_ps->m_sz + g_pd) < 100) - (((({ g_pi[-1]; }) > (g_i8 ? (g_ps->in.arr[g_uc] ? g_puc[g_i] : g_st.bu31) : (g_pp->in.v ? g_st.bu16 : g_ps->in.arr[g_uc]))) << 256) <= +(((uint8_t)(g_u8))));
  for (size_t i = 0; i < g_i; i++) g_buf[i] = i;
  short v1050 = g_pend - g_p1;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] >> g_i;
  long long v1052 = g_u128;
  long v1053 = UINT8_C(255);
  unsigned char v1054 = (unsigned char)(((INT_MIN / sizeof(int)) / 0x1000000)) / (g_i8--);
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] / g_i;
  g_us = g_st.bu3 / g_st.bs12;
  int32_t v1055 = SYS_MIN(g_uc, 300);
  long long v1057 = g_u128 & 0xffffffff;
  uint32_t v1058 = g_sz / 2;
  size_t v1059 = SYS_MIN(g_uc, 300);
  long double v1060 = 63;
  return;
}
__attribute__((unused)) static enum Neg v1066_fn(size_t x) { return x ? 255 : 256; }
__attribute__((unused)) static unsigned char v1077_fn(long x) { return x - '0'; }
__attribute__((unused)) static int8_t v1083_fn(long x) { return x - '0'; }
__attribute__((unused)) static char v1090_fn(size_t x) { return x ? 255 : 256; }
__attribute__((unused)) static float v1093_fn(unsigned x) { return x * 2; }
void fn_15(void) {
  g_d = (g_ld + '\x80');
  g_ps->bu3 = ~(UINT32_C(1));
  unsigned char v1065 = NEG_B;
  g_u8 = (g_sz >= g_i64) ^ (g_e1 >= 0);
  for (long i = g_i - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  unsigned char v1067 = g_p1 - g_p2;
  union Un v1071 = { .f = g_ld };
  g_st.bu31 /= -32769;
  g_c16 = g_u16 * 0x7f;
  long double v1073 = 0x1p128;
  if (g_d == 2147483647) g_i++;
  float v1078 = 0x1.0000001p0;
  char v1080 = SYS_MIN(g_uc, 300);
  wchar_t v1081 = g_c;
  wchar_t v1082 = (wchar_t)(U'\x10000') / (g_pd << -1);
  uint64_t v1085 = g_f;
  g_sa[1].bu8 += ("abc"[g_i]);
  uint16_t v1086 = (uint16_t)(0x1p-150) + g_sa[1].bu8;
  g_ps->bu16 |= MASK8;
  char16_t v1087 = U'\x10ffff';
  int32_t v1088 = g_u8;
  g_st.bu31 = g_st.bu8 * -1;
  char v1089 = INT_MAX;
  char16_t v1091 = g_c16;
  g_l = (((char)(INT32_MAX)) == __builtin_clz(g_st.bw40 | 1)) & ((0x1ff <= NEG_A) < (++g_s));
  g_st.bs12 >>= g_arr[-1 + 2];
  int16_t v1092 = g_c ? (g_b ? (1 ? g_wc : g_sz) : g_c) : (g_sz ? g_u64 : (0 ? g_i32 : g_u32));
  knr(g_i128);
  for (ptrdiff_t i = sizeof g_buf - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  g_st.bs1 /= INT_MAX;
  for (ssize_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  g_c = 0xff << 31;
  union Un v1097 = { .c = g_i32 };
  g_u8 = g_us % g_i;
  float v1099 = -(*g_ps16);
  g_ps->m_f = g_ld;
  g_sz = g_u16 % sizeof(long);
  float v1103 = g_d;
  g_i128 = ({ __int128 t_ = (g_c + g_sz); t_ * 2; });
  float v1105 = g_u128 & 0xffffffff;
  g_ps->m_uc %= +(0xfff);
  union Un v1109 = { .f = (g_d / g_ps->m_d) };
  _Bool v1111 = '\x80';
  size_t v1112 = g_pi - g_arr;
  g_st.bw40 *= NAN;
  g_u64 = ({ signed char t_ = __builtin_parity(g_u16); t_ * 2; });
  for (unsigned char i = 0; i < 10; i++) g_sz = i;
  size_t v1113 = sys_tolower(g_c);
  unsigned v1115 = g_d * 100;
  short v1116 = 'ab';
  unsigned v1117 = (unsigned)((g_f - g_d)) - (g_ps->m_u > g_st.m_uc);
  double v1118 = (_Complex float)1.5;
  unsigned long long v1119 = UINT16_MAX;
  size_t v1120 = sys_strlen(g_str);
  { uint32_t i = 10; while (i--) g_ps->in.arr[i & 3] = i; }
  return;
}
unsigned char fn_16(void) {
  { uint8_t i = sys_strlen(g_str); while (i--) g_buf[i] = i; }
  uint8_t v1121 = sizeof g_buf - g_len;
  unsigned v1122 = INT_MIN;
  g_us = __builtin_object_size(g_buf, 0);
  g_buf[g_i] %= (SYS_HI(g_u64) < (g_ull + 200));
  unsigned char v1123 = U'\x10ffff';
  g_d /= (-0x1.000002p0);
  uint8_t v1124 = "abc"[1];
  short v1125 = 0x10000;
  g_wc = g_i16 ^ g_wc;
  { unsigned i = 10; while (i--) g_buf[i] = i; }
  g_c <<= _Alignof(long double);
  int v1126 = g_i128;
  g_s = g_i32 / 3;
  g_u8 = ((g_st.bu1 <<= g_i) > -129) - (E1_A != ((UINT64_C(0xffffffffff) | g_arr[-1 + 2]) >> g_i));
  int v1127 = (_Complex float)1.5;
  g_u32 = -1 >> 31;
  for (unsigned char i = 0; i < g_ps->m_sz; i++) g_len = i + 1;
  if (g_f != 16777217) g_i++;
  uint32_t v1130 = g_sz + g_i;
  *g_pu = g_buf[g_sz];
  g_s <<= g_l;
  int32_t v1131 = EOF;
  unsigned short v1132 = SYS_MIN(g_uc, 300);
  unsigned char v1133 = g_pend - g_p1;
  char16_t v1134 = (char16_t)(g_cd) + ((g_cf + 1.0) / g_cd);
  struct St v1135 = { .m_c = g_f, .m_uc = ((1L >= g_ps->m_c) >> 33), .in = { .arr = { POS_C, (g_d - 0x1p64) } }, .bu3 = (((float)0.1 * g_f) * (g_ull ? 0x1p64 : g_d)) };
  g_sz = g_b << g_i;
  for (unsigned char i = g_i; i > 0; --i) g_sz = i;
  signed char v1141 = (signed char)(EOF) / (g_st.bs5 ? (SYS_MIN(offsetof(struct Big, tail), 64) ? SYS_NUL : g_c32) : (((1 << 15) << 7) ? (g_st.bu3 ? (4294967296 ? g_st.m_sz : g_st.bu16) : (false ? INT_MIN : g_ps->m_i)) : __builtin_choose_expr(1, g_sz, 0)));
  float v1143[] = { ((g_wc << 3) / g_i), 0x7f, [3] = 7 };
  g_c32 = (g_fp_uc(g_ps->bu16) >= ((INT8_MIN <= 32768) * 255)) << (g_i8 < ((g_i32 / 3) < ({ uint64_t t_ = g_ps->m_u; t_; })));
  unsigned long long v1147 = g_ll * g_ll;
  g_st.bu3 &= (++g_i16);
  g_st.m_l /= ((g_pi[-1] & INT_MIN) ^ g_eneg);
  g_ps->m_s = 0.0;
  int v1148 = sys_getc();
  int16_t v1149 = g_len - sizeof(int);
  long long v1150 = SYS_NUL;
  g_ssz += ((g_uc ? (CHAR_MAX ? g_st.bu3 : g_i128) : (*g_pu ? g_i64 : g_st.bu31)) == (g_st.bu8 * g_i64));
  unsigned char v1151 = (int)sizeof(struct Big);
  knr(g_st.bs5);
  g_uc = g_b >> g_b;
  g_i16 = __builtin_clz(g_u | 1);
  { int i = g_ps->m_sz; while (i--) g_arr[i % 10] = g_sz - i; }
  if (g_ps->m_f < 0) g_i++;
  g_e1 = g_wc % 255;
  g_sa[2].m_s += g_sa[2].m_s;
  for (uint32_t i = 0; i < g_u; i++) g_f += i;
  g_arr[-1 + 2] <<= ((UINT8_C(300) | g_u32) / sizeof(int));
  uint64_t v1154 = (g_p1 - g_p2);
  g_d = g_f * 2.0;
  g_st.bu16 /= __builtin_nanf("");
  uint32_t v1157 = g_pend - g_p1;
  long v1158 = g_p2 - g_p1 + 1;
  g_eneg = NEG_A | POS_C;
  { ssize_t i = g_u; while (i--) g_us = i << 1; }
  g_ps->m_f = 0x1.fffffep127;
  g_u16 = g_st.bu1 ^ 0x7f;
  g_fp_v(*g_pu);
  return 0;
}
__attribute__((unused)) static _Bool v1194_fn(unsigned x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned char v1197_fn(double x) { return x >> 8; }
int fn_17(void) {
  g_pi[-1] >>= (--g_st.bs5);
  g_b++;
  for (unsigned i = 0; i < g_l; i++) g_f += i;
  for (unsigned char i = g_sz; i > 0; --i) g_buf[i] = i;
  wchar_t v1164 = g_sz + g_i;
  int8_t v1165 = g_i8;
  uint16_t v1166 = g_i * g_sz;
  struct St v1167 = { .m_c = (g_st.m_us * (1 << 8)), .m_uc = E1_B, .in = { .arr = { INT32_MAX, +(g_sc) } }, .bu3 = (g_ll &= g_st.m_sz) };
  g_sa[g_sz].m_i = rf_s16(g_st.bs1);
  _Complex float v1172 = __real__ g_cd;
  g_sa[1].bu8 = g_f;
  g_u16 -= ((g_st.m_sz < g_st.bu31) - 1);
  unsigned __int128 v1173 = (g_u > 3) ? (g_b ? (g_b ? g_ull : g_us) : g_ul) : (g_sz ? g_sz : (g_l < 0 ? g_u : g_pd));
  __int128 v1174 = g_u128 >> 100;
  g_i128 -= INT_MIN;
  g_pd = g_b % 7u;
  g_u8 = g_pd / 0x10000;
  uint8_t v1175 = g_l;
  unsigned v1176 = &g_buf[8] - &g_buf[0];
  struct Pair v1179 = { ((g_st.m_sz == g_ul) - g_ull), { ((uint64_t)(0x1ff)) } };
  g_pd = __builtin_strlen(g_str);
  g_st.bw40 = g_st.bs1 << g_us;
  g_wc = __builtin_bswap64(g_ull);
  enum E1 v1182 = (g_u32 & 0xffff);
  int8_t v1183 = g_pd;
  unsigned char v1185 = POS_C;
  g_ps->in.arr[1] = __imag__ g_cf;
  g_st.m_c += g_ssz;
  g_ps->m_sz = (-0.5);
  g_e1 = g_s >> 8;
  int64_t v1186 = g_len;
  g_ps->in.arr[g_uc] = (1ULL << 40);
  knr(INT64_MIN);
  g_c32 = __builtin_ffs(g_i);
  g_sz = ({ uint32_t t_ = (g_ps->m_f * g_buf[g_i]); t_ + 1; });
  for (short i = g_u - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  g_c16 = ({ uint32_t t_ = (g_u32 % 0x1000000); t_; });
  g_st.bu1 %= g_pd;
  for (unsigned i = sizeof g_buf - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  float v1187 = '\xff';
  float v1189 = 1.0f;
  g_i = 1.5;
  for (short i = sys_strlen(g_str) - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  double v1193 = g_u128 >> 100;
  g_i16 &= ((int8_t)(g_sc));
  g_u128 = __builtin_strlen(g_str);
  int v1195 = g_pend - g_p1;
  g_st.m_i = (g_st.bu16--);
  unsigned v1196 = (unsigned)(((long double)(0x1p24))) / g_ps->m_f;
  size_t v1198 = g_i;
  g_st.m_us <<= (sizeof g_buf ? (g_i8 ? g_u : g_ll) : (*g_pi ? -1u : '\xff'));
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  g_st.bs12 |= g_i128;
  int v1199 = g_wc;
  signed char v1200 = EOF;
  signed char v1201 = (signed char)((++g_c16)) * +(g_sz);
  g_ps->m_f = g_i;
  int v1205[] = { (g_arr[-1 + 2] >> 15), 300, [3] = INT8_MAX };
  return 0;
}
__attribute__((unused)) static _Bool v1212_fn(int x) { return x % 10; }
__attribute__((unused)) static short v1221_fn(int x) { return x; }
__attribute__((unused)) static int v1226_fn(double x) { return x & 0xff; }
__attribute__((unused)) static _Bool v1234_fn(unsigned x) { return x * 2; }
int fn_18(void) {
  long long v1209 = g_i128;
  short v1211 = E1_B;
  enum Neg v1213 = g_i64;
  g_st.m_uc = (g_f - g_f);
  size_t v1214 = (char *)g_ps - (char *)g_sa;
  uint32_t v1215 = (uint32_t)((g_ull ? g_f : g_f)) / (POS_C ^ NEG_B);
  for (int i = 0; i < g_ps->m_sz; i++) g_arr[i % 10] = g_sz - i;
  char16_t v1216 = (char16_t)((g_u64 |= g_st.bu3)) + __builtin_nanf("");
  g_i16 = g_b | g_b;
  g_d = g_f * 2.0;
  double v1219 = INT8_MAX;
  g_arr[-1 + 2] ^= 1;
  g_c = 1u << 16;
  float v1222 = g_ssz;
  g_uc = ++g_c;
  size_t v1224 = sys_bswap16(g_u);
  ssize_t v1225 = g_i % 256;
  g_i = NAN;
  char v1229 = 1 ? (g_l < 0 ? (g_c ? g_i64 : 255) : g_c32) : ((g_u > 3) ? 255 : (0 ? g_uc : 1u));
  unsigned char v1230 = sizeof(struct Big) * 1000;
  g_st.bs5 *= (g_cd * 2);
  g_ps->m_s++;
  { long i = 0; do { g_i += i; } while (++i < sys_strlen(g_str)); }
  g_i = 2.5f;
  int32_t v1233 = (int32_t)((0x7f + g_arr[-1 + 2])) / (16 | CHAR_MAX);
  if (g_ps->m_f == 16777217) g_i++;
  g_b++;
  g_st.m_i = (HUGE_VALF / 0x1p-150);
  { size_t i = g_ps->m_sz; while (i--) g_us = i << 1; }
  g_st.m_s *= g_d;
  struct St *v1242 = &(struct St){ .m_s = (g_ps->m_s ? (2 ? (1 << 7) : g_st.bu1) : (g_ps->m_u ? sizeof g_buf : g_pp->in.v)), .bs5 = INT_MIN };
  float v1243 = g_u128 >> 100;
  g_ps->m_sz += ((1 << 7) & *g_puc);
  short v1244 = (char *)g_ps - (char *)g_sa;
  union Un v1248 = { .l = (g_ps->bu3 & -1) };
  for (int i = sizeof g_buf - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_i8 = g_wc % g_st.bs1;
  struct Pair v1252 = { (g_puc[g_i] += g_st.bu3), { (g_ld - g_ps->m_d) } };
  g_st.bs12 -= (&g_buf[8] - &g_buf[1]);
  _Complex double v1255 = (_Complex float)1.5;
  g_st.m_us++;
  unsigned char v1257 = NEG_B;
  g_sz = __builtin_object_size(g_buf, 0);
  g_st.bs1 = g_st.bs1 + g_us;
  int32_t v1258 = PTRDIFF_MIN;
  uint32_t v1259 = (uint32_t)(~(127)) / ((float)(g_ps->bs5));
  g_ps->m_c = __builtin_nanf("");
  g_b++;
  size_t v1261 = sys_bswap16(g_u);
  g_eneg = NEG_A | POS_C;
  g_buf[g_i] &= (++g_st.bu31);
  g_c = g_ssz << 15;
  g_ssz = g_u8 >> -1;
  short v1264 = SYS_ABS(-300);
  g_us = ({ signed char t_ = g_u; t_ * 2; });
  g_us = g_st.bs5 * g_c16;
  return 0;
}
__attribute__((unused)) static uint16_t v1265_fn(char x) { return 300; }
__attribute__((unused)) static uint16_t v1287_fn(size_t x) { return x * 2; }
__attribute__((unused)) static unsigned char v1288_fn(unsigned x) { return x % 10; }
__attribute__((unused)) static float v1295_fn(char x) { return x - '0'; }
unsigned char fn_19(void) {
  g_i16 = g_i8 >> g_uc;
  g_i16 = g_st.bs5 >> g_sc;
  for (unsigned i = 10 - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  char32_t v1266 = g_len;
  enum Neg v1267 = 3;
  g_c = g_sc - g_c;
  signed char v1269 = '\xff';
  size_t v1270 = (size_t)((g_sa[1].bu8 &= g_sc)) - (g_l | g_i);
  *g_puc += g_sz;
  g_st.bs1 &= ~(g_ull);
  uint16_t v1271 = sys_strlen(g_str);
  g_c32 = __builtin_classify_type(g_i);
  int8_t v1272 = SYS_MIN(g_uc, 300);
  g_buf[g_i] = ((double)(g_ld));
  short v1274[] = { *g_pu, 0xfff, [3] = (g_st.bu16 - g_st.bu8) };
  g_wc = ({ int8_t t_ = g_f; t_; });
  uint8_t v1278 = g_u16;
  g_u = ({ enum Neg t_ = sys_fabsf(DBL_MIN); t_ * 2; });
  unsigned v1279 = g_pi - g_arr;
  g_wc = ({ uint16_t t_ = g_st.bu16; t_ + 1; });
  if (g_f <= 0) g_i++;
  g_st.bu3 = g_st.bs1 - g_u8;
  int v1282 = 'ab';
  int16_t v1283 = sizeof(int) * 100;
  unsigned __int128 v1284 = (unsigned __int128)UINT64_MAX + 1;
  { uint32_t i = g_l; while (i--) g_i += i; }
  g_b = g_u8 % 2;
  g_buf[g_i] = -(CHAR_BIT);
  g_f = (g_ul ? g_ps->m_d : g_f);
  for (short i = 0; i < 10; i++) g_f += i;
  g_us %= ((g_u < SYS_NUL) | 256);
  g_us = __builtin_popcount(g_u);
  uint8_t v1289 = SYS_ABS(-300);
  g_i64 = ({ uint64_t t_ = __builtin_huge_val(); t_; });
  g_st.bu31 *= 0xffffffff;
  int8_t v1290 = (int8_t)((0xffff + g_b)) / (*g_pu & 100);
  int v1291 = g_ll;
  signed char v1292 = (g_u > 3) ? (g_i ? (g_b ? g_eneg : g_sc) : g_ull) : (g_b ? g_i128 : (g_i ? g_u32 : g_ll));
  for (int i = g_ps->m_sz; i > 0; --i) g_c = g_str[i];
  { uint8_t i = 0; do { g_len = i + 1; } while (++i < sizeof g_buf); }
  uint32_t v1293 = g_pend - g_p1;
  unsigned long long v1294 = g_ll;
  g_i = g_st.bu16++;
  g_i = 3.0;
  g_d = g_ps->m_f;
  g_c = g_i16 / 0xff;
  unsigned char v1300 = INT_MIN;
  g_ull = 1 >> 15;
  int16_t v1301 = SYS_HTONS(g_u);
  float v1302 = (-g_ps->m_d);
  g_i = g_st.m_us++;
  int32_t v1304 = (g_u8 << 8);
  uint64_t v1305 = g_u8;
  size_t v1306 = sys_bswap16(g_u);
  g_ps->m_f = g_f * 2.0;
  double v1309 = g_ll * g_ll;
  return 0;
}
__attribute__((unused)) static size_t v1314_fn(long x) { if (x) return x; return 0; }
__attribute__((unused)) static int8_t v1325_fn(int x) { return -1; }
__attribute__((unused)) static enum Neg v1355_fn(long x) { return -1; }
__attribute__((unused)) static unsigned v1359_fn(double x) { return -1; }
__attribute__((unused)) static int v1361_fn(float x) { return x - '0'; }
__attribute__((unused)) static _Bool v1362_fn(float x) { return x; }
short fn_20(void) {
  g_i = 1e10;
  if (g_ps->m_f > 16777217) g_i++;
  struct St *v1319 = &(struct St){ .m_s = (1.0f + g_ps->m_d), .bs5 = (g_b--) };
  g_i = g_f * g_i;
  int32_t v1322 = UINT_MAX;
  unsigned long long v1323 = sys_getc();
  double v1324 = g_ll;
  { unsigned char i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < g_len); }
  for (unsigned char i = g_ps->m_sz - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  int v1326 = g_ll * g_ll;
  int v1328[] = { __builtin_ffsll(((g_ps->m_s >= g_sa[2].m_s) + g_u32)), sizeof g_buf, [3] = __builtin_abs((32767 ? (g_st.bs1 ? g_ps->in.arr[g_uc] : g_sc) : (g_ps->in.arr[g_uc] ? CHAR_BIT : g_st.bs5))) };
  unsigned long long v1332 = SYS_MIN(g_uc, 300);
  _Bool v1333 = (g_u > 3) ? (g_c ? (g_l < 0 ? g_pd : g_ll) : g_u8) : ((g_u > 3) ? g_b : (g_b ? g_i16 : g_f));
  g_i16++;
  union Un v1337 = { .l = (--g_c) };
  uint16_t v1339 = sys_strlen(g_str);
  g_u16 = ({ _Bool t_ = -(((g_st.m_sz >= g_st.m_uc) - 256)); (t_ & 0xff); });
  enum Neg v1340 = (g_u8 << 8);
  g_ul = ((++g_sc) <= (g_wc--)) * (g_ssz <= ((enum E1)((g_st.m_sz &= g_st.m_u))));
  int v1341 = &g_buf[8] - &g_buf[0];
  char32_t v1342 = (char32_t)((((0x80000000 ? (0x1ff ? g_i16 : g_st.bs12) : (g_u16 ? g_c : g_ps->m_i)) <= (32767 ? (INT16_C(-1) ? offsetof(struct St, m_l) : g_ull) : (g_st.m_us ? '\xff' : g_ssz))) - g_b)) * g_ps->m_i;
  g_ll = (g_st.m_uc < 7) & ((UINT16_MAX ^ sys_tolower(g_c)) <= g_l);
  char v1343 = sizeof g_arr / sizeof g_arr[0];
  long v1344 = INT8_MIN;
  for (short i = g_us; i > 0; --i) g_arr[i % 10] = g_sz - i;
  g_ssz = g_us >> 40;
  int v1345 = g_wc;
  g_i8 = __builtin_choose_expr(1, 300, 2);
  g_sa[g_i].m_uc ^= ~g_uc;
  int v1346 = (g_u > 3) ? ((g_u > 3) ? (g_i ? g_sz : g_b) : g_i16) : (g_l < 0 ? g_wc : (g_i ? g_u32 : g_uc));
  { int i = g_ps->m_sz; while (i--) g_len = i + 1; }
  g_st.bs12 = g_st.bu3 >> g_st.bu8;
  struct St v1347 = { .m_c = (g_st.bs12--), .m_uc = ((long double)(((ptrdiff_t)(g_ll)))), .in = { .arr = { (g_u16 |= ({ int t_ = g_u8; t_ + 1; })), (("abc"[g_i]) / 0x1000000) } }, .bu3 = g_i16 };
  knr_def(g_eneg);
  g_u8 = g_i16 >> g_sc;
  uint16_t v1352 = UINT_MAX;
  g_ps->bu16 = (255.0 - ((float)(offsetof(struct St, m_l))));
  g_buf[g_i] = ({ int t_ = __builtin_labs('\x80'); t_ + 1; });
  g_c16 -= ((4294967296 - 255) & g_l);
  double v1353 = g_d;
  enum E1 v1354 = g_u32;
  int v1357 = g_f;
  short v1358 = 'ab';
  uint16_t v1360 = (g_u16 >> 8);
  g_st.m_s = ((uint32_t)(g_st.bs12));
  long v1363 = g_pend - g_p1;
  g_us = g_c16 / 8;
  for (uint8_t i = g_u - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  int v1364 = g_cd * 2;
  ptrdiff_t v1365 = g_l;
  short v1366 = g_wc;
  uint16_t v1367 = (uint16_t)((-(g_sz ? 1.0f : 255))) - ((U'\x10000' <= g_i8) ? (((size_t)(g_st.bu16)) ? (g_st.m_i = g_st.bw40) : (~0 / g_sz)) : (((unsigned char)(LONG_MAX)) ? (g_sa[g_sz].m_i | g_buf[g_i]) : (g_u + g_u128)));
  g_wc = g_st.bs12 + g_st.bu16;
  uint16_t v1368 = (uint16_t)(g_ul) - ((32 & g_ssz) ? ((g_ps->m_s >> 15) ? (*g_puc - (1 << 7)) : g_st.bs1) : ((g_ul = g_b) ? (0xffff % 10) : __builtin_choose_expr(1, *g_ps16, 0)));
  return 0;
}
__attribute__((unused)) static size_t v1372_fn(float x) { return -1; }
__attribute__((unused)) static enum Neg v1374_fn(unsigned x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned char v1375_fn(int64_t x) { return x >> 8; }
__attribute__((unused)) static _Bool v1380_fn(int x) { return 300; }
__attribute__((unused)) static char v1404_fn(int64_t x) { return 300; }
int fn_21(void) {
  g_st.m_s = g_ssz;
  ptrdiff_t v1369 = INT8_MIN;
  double v1370 = 1.0f;
  _Bool v1373 = g_i;
  g_ssz = g_ul / g_u;
  long long v1376 = UINT8_C(300);
  enum Neg v1377 = g_sz + g_i;
  g_ssz = ({ short t_ = -0.0; t_ + 1; });
  signed char v1378 = "abc"[1];
  ptrdiff_t v1379 = &g_buf[8] - &g_buf[0];
  g_i = g_sc++;
  double v1381 = g_cd * 2;
  g_c16 = g_st.bu1 - 4;
  size_t v1382 = (g_p1 - g_p2);
  int8_t v1383 = SYS_MAX(g_i, 255);
  unsigned long long v1384 = (unsigned __int128)UINT64_MAX + 1;
  g_d = g_sz;
  int v1387 = "\xff"[0];
  g_b *= g_b;
  int v1389 = sizeof(long) * g_i;
  g_i = true + 1;
  g_wc = g_us--;
  g_sa[g_i].m_uc ^= g_i;
  g_c32 = g_u128 / g_u;
  struct Pair v1393 = { (g_st.m_c += ("abc"[0])), { __builtin_huge_val() } };
  g_i = INFINITY;
  int v1398 = L'\xffff';
  uint16_t v1399 = g_i % 10;
  uint16_t v1400 = UINT8_C(300);
  g_st.bs12 >>= ({ ({ uint64_t t_ = sizeof(struct Big); t_; }); });
  g_i = 1e10;
  *g_ps16 = (g_st.m_i <<= (g_st.bu31 + 1u));
  g_u16 = __builtin_constant_p(g_i);
  g_buf[g_i] ^= (g_pp->in.v & (g_st.bs5 ? (4294967296 ? INT16_C(-1) : g_l) : (200 ? g_buf[g_sz] : g_pd)));
  g_buf[g_sz] %= __builtin_parity((++g_wc));
  g_i128 = g_i32 >> g_st.bu3;
  long v1403 = WCHAR_MAX;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] ^ g_i;
  g_uc = ++g_u16;
  g_i = g_wc++;
  g_b++;
  union Un v1409 = { .f = (__builtin_bswap64(g_st.m_c) ^ ((wchar_t)(g_u))) };
  g_sz = ({ uint64_t t_ = (((g_st.m_c & g_st.m_uc) >= (g_u | g_ps->m_i)) | 3); t_; });
  char v1411 = g_c ? (0 ? (0 ? g_eneg : 1u) : 1u) : (g_c ? g_c32 : ((g_u > 3) ? g_sc : 300));
  g_st.bu16 = g_st.bs1 * g_u8;
  struct Pair v1414 = { ((g_st.bs1 ? g_ps->m_d : HUGE_VALF) * (g_ps->bu3 += g_st.bu1)), { ({ int t_ = ((INT_MAX > 'a') << 1); t_ + 1; }) } };
  g_d = g_d * 2;
  for (short i = sys_strlen(g_str); i > 0; --i) g_len = i + 1;
  g_i = 1e10;
  _Bool v1421 = (_Bool)(((int32_t)((g_buf[g_i] ^ g_buf[g_sz])))) * 0xff;
  g_ll = g_ul >> g_i;
  g_i = 2.5f;
  g_c32 = __builtin_constant_p(g_i);
  g_u128 = ({ enum E1 t_ = UCHAR_MAX; t_; });
  g_pd = ({ ssize_t t_ = g_ssz; t_ + 1; });
  return 0;
}
__attribute__((unused)) static unsigned v1428_fn(float x) { return x - '0'; }
__attribute__((unused)) static unsigned v1454_fn(double x) { return x - '0'; }
void fn_22(void) {
  g_u8 = __builtin_types_compatible_p(int, long);
  g_u32 = g_c16 % 255;
  size_t v1424 = g_c == EOF;
  g_sc = g_u16 / 0x10000;
  unsigned long long v1425 = (unsigned long long)(__builtin_fabs((g_f - 0x1p-150))) * 256.0;
  enum E1 v1426 = (enum E1)((1e308 + (g_ps->in.arr[g_uc] == 0xffffffffffffffff))) / __real__ g_cd;
  int16_t v1427 = (int16_t)((g_st.bu1 <<= 0x80000000)) * ({ int t_ = g_st.bw40; t_ + 1; });
  int32_t v1429 = g_u % 256;
  { ssize_t i = 0; do { g_u = i; } while (++i < 10); }
  if (g_ps->m_f != 0) g_i++;
  g_uc = g_b ? 255 : 256;
  _Bool v1433 = INT8_MIN;
  char v1434 = EOF;
  long long v1435 = g_u128 >> 100;
  g_i = 2.5f;
  ssize_t v1438 = (ssize_t)(((long long)(g_st.m_l))) + ((g_ps->bu16 = g_ps->in.arr[-1 + g_i]) ? (rf_uc(g_st.m_sz) ? sys_strlen(g_str) : (g_eneg % 0x1000000)) : ((g_p1 - g_p2) ? g_ps->m_c : g_e1));
  g_fp_v(128);
  g_st.bu8 -= (UINT64_MAX - (g_eneg >> 31));
  g_wc -= *g_pi;
  g_puc[g_i] = __real__ g_cd;
  float v1439 = g_d;
  for (int i = g_u; i > 0; --i) g_u = i;
  g_c32 = g_ull << 0;
  --g_us;
  unsigned long long v1440 = EOF;
  g_ps->m_u %= ({ int t_ = ((enum E1)(g_st.m_c)); t_ + 1; });
  g_d = g_d * 2;
  double v1443 = L'\xffff';
  g_fp_v((sizeof(g_arr) - 32767 & SYS_HI(-32769)));
  for (int i = g_sz - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  int v1445 = PTRDIFF_MIN;
  intptr_t v1446 = g_ssz;
  g_c32 = ((&g_buf[8] - &g_buf[1]) > (++g_uc)) | (((SIZE_MAX != g_st.bu8) ? (((unsigned long long)(g_st.m_uc)) ? rf_uc(g_ps->m_i) : UCHAR_MAX) : (32 ? (g_s % (g_i | 1)) : __builtin_ctzll(g_pi[-1] | 1))) >= g_st.bw40);
  g_ps->bu16 |= 1u << 15;
  float v1447 = sys_getc();
  unsigned v1449 = POS_C;
  char v1450 = SYS_HTONS(g_i);
  long v1451 = PTRDIFF_MIN;
  int64_t v1452 = (int64_t)((g_st.bs1++)) * (-g_d);
  size_t v1453 = g_c ? (g_b ? (1 ? g_i : g_u64) : g_b) : ((g_u > 3) ? g_u : (1 ? g_sz : g_u));
  --g_st.m_i;
  g_ps->bu16 |= 1 << 16;
  g_st.m_uc &= ((g_ps->m_i & g_st.m_us) & ((g_sa[g_sz].m_i >= g_st.m_l) | 255));
  int16_t v1455 = g_sz;
  g_b++;
  unsigned char v1457 = g_c32;
  g_buf[g_sz] = (__builtin_choose_expr(1, 0xffffffffffffffff, 0) ? (-DBL_MAX) : -128);
  knr((((int64_t)(0x7fffffff)) ? (g_st.bu3 ? (g_puc[g_i] != g_st.bw40) : (g_puc[g_i] == g_ps->bu3)) : (~(g_sa[g_sz].m_i) ? g_ssz : __builtin_popcount(g_ssz))));
  g_st.bu1 = g_i16 & 1;
  g_puc[g_i] = __builtin_bswap16((g_b ? (g_st.m_uc ? g_ll : g_sz) : (g_i ? g_st.m_s : UINT8_C(300))));
  g_ps->bs5 = 7;
  int32_t v1458 = g_u16;
  long long v1459 = sys_lo8(g_i);
  g_i8 = g_st.bs5 / g_st.bs5;
  unsigned char v1460 = g_wc + 1;
  _Bool v1461 = __real__ g_cd;
  { unsigned char i = sys_strlen(g_str); while (i--) g_c = g_str[i]; }
  g_i |= (g_eneg += '\x80');
  return;
}
__attribute__((unused)) static short v1462_fn(unsigned x) { return x >> 8; }
__attribute__((unused)) static size_t v1463_fn(unsigned char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int v1467_fn(int x) { return 1.5; }
__attribute__((unused)) static unsigned v1494_fn(size_t x) { return x ? 255 : 256; }
__attribute__((unused)) static int v1503_fn(unsigned char x) { return 300; }
__attribute__((unused)) static _Bool v1504_fn(double x) { return 300; }
int fn_23(void) {
  g_u128 *= (g_c16 != UCHAR_MAX);
  g_i8 = ((g_st.m_sz + 1) > ((-32769 < g_ll) << 1)) * ((g_pi - g_arr) > 31);
  g_i = g_f * g_i;
  __int128 v1466 = g_ll;
  __int128 v1468 = (__int128)(~(g_st.m_uc)) * g_ps->m_d;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] ^ 2;
  unsigned char v1469 = sizeof(struct Big);
  { unsigned char i = 0; do { g_i += i; } while (++i < g_u); }
  short v1470 = sizeof g_arr / sizeof g_arr[0];
  _Bool v1471 = (_Bool)(((g_buf[g_i] >= g_ps->in.arr[1]) + 256)) + ((ptrdiff_t)(*g_ps16));
  char v1472 = SYS_NUL;
  g_st.m_s = (HUGE_VALF + HUGE_VALF);
  g_i = INFINITY;
  g_b++;
  g_i64 = (("abc"[g_i]) != (g_ps->bu3 <= UCHAR_MAX)) & ((1 << 8) <= '\x80');
  float v1476 = 2147483648.0;
  g_u16 = g_ll << 4;
  long v1478 = offsetof(struct Big, tail);
  for (uint8_t i = g_us; i > 0; --i) g_len = i + 1;
  float v1479 = (-0x1p24);
  __int128 v1481 = g_u128 >> 100;
  double v1482 = 0x1p24;
  g_uc = g_st.bs5 ^ g_st.bs1;
  g_e1 = g_c32 << g_st.bu3;
  g_c16 = g_st.bw40 << g_u8;
  float v1484 = g_i;
  size_t v1486 = g_e1;
  int8_t v1487 = sys_tolower(g_c);
  int16_t v1488 = g_u;
  unsigned __int128 v1489 = g_u128 >> 100;
  int v1490 = g_ll * g_ll;
  long v1491 = sizeof(struct Big) * 1000;
  if (g_d >= 2147483647) g_i++;
  for (ptrdiff_t i = g_len; i > 0; --i) g_ps->in.arr[i & 3] = i;
  g_u8 &= ({ (1 << 7); });
  g_i128 = __builtin_ctzll(g_ull | 1);
  g_st.bu3 = g_i8 * -1;
  g_wc = g_st.bu1 >> g_i8;
  size_t v1496 = (g_d * g_f);
  uint32_t v1497 = g_i % 256;
  g_eneg = ((g_b &= 63) == g_wstr[g_i]) + (g_i32 < ((g_i < g_st.m_u) + 8));
  unsigned long long v1498 = SYS_ABS(-300);
  { long i = sys_strlen(g_str); while (i--) g_f += i; }
  g_i128 = g_uc << 63;
  g_st.bs1 -= (g_us--);
  double v1499 = g_u128 * 2;
  unsigned v1500 = g_i + sizeof(int);
  unsigned char v1501 = EOF + g_i;
  uint8_t v1502 = (int)sizeof(struct Big);
  g_u16 = g_c >> g_st.bw40;
  unsigned v1505 = sizeof g_buf - 1;
  for (size_t i = g_us; i > 0; --i) g_u = i;
  float v1506 = g_u128 & 0xffffffff;
  { size_t i = sizeof g_buf; while (i--) g_ps->in.arr[i & 3] = i; }
  return 0;
}
__attribute__((unused)) static enum Neg v1527_fn(int x) { if (x) return x; return 0; }
__attribute__((unused)) static size_t v1531_fn(int x) { return SYS_MIN(x, 10); }
unsigned char fn_24(void) {
  if (g_d < 16777217) g_i++;
  char32_t v1509 = (char32_t)((g_u16 << 8)) + -(-1);
  union Un v1513 = { .c = g_d };
  g_f *= (_Alignof(long double) >> 4);
  g_eneg = g_eneg + 1;
  int v1517 = g_ll;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  *g_ps16 = ((0x1ff <= *g_pu) - 8);
  enum E1 v1518 = g_i % 256;
  _Bool v1519 = g_b * 3;
  g_st.bu1 |= __builtin_constant_p(INT8_MIN);
  g_ul = ({ int t_ = (CHAR_MAX ^ g_st.m_us); t_ + 1; });
  g_st.bu31 = g_st.bu16 | g_us;
  g_ps->m_s = ({ int t_ = g_st.m_c; t_ + 1; });
  g_eneg = g_eneg + 1;
  take_b((g_s <= g_wc));
  g_st.m_c = g_i64;
  uint64_t v1523 = g_d * 100;
  g_st.m_uc = g_uc << g_st.bu1;
  uint8_t v1524 = g_u;
  g_eneg = POS_C;
  g_uc = g_i16 & g_sc;
  g_u128 = ({ uint16_t t_ = 1000; t_ * 2; });
  unsigned v1528 = EOF;
  g_ps->m_f = g_i;
  g_st.bw40 = g_s << g_st.bu3;
  char16_t v1532 = g_ssz < 0 ? 0 : g_ssz;
  short v1534 = g_eneg;
  *g_puc += g_sz;
  float v1535 = (L'\xffff' & POS_C);
  int64_t v1537 = g_ssz;
  uint16_t v1538 = g_len;
  unsigned long long v1539 = g_i128 + g_u;
  uint32_t v1540 = &g_buf[8] - &g_buf[0];
  char16_t v1541 = g_i * g_sz;
  g_st.bs5 += (sizeof(struct Big) << 7);
  unsigned char v1542 = g_pi - g_arr;
  enum E1 v1543 = g_l < 0 ? (g_l < 0 ? (0 ? g_sz : g_i16) : 0) : ((g_u > 3) ? g_u : ((g_u > 3) ? g_uc : -129));
  for (unsigned char i = g_u; i > 0; --i) g_i += i;
  { ptrdiff_t i = 0; do { g_s = i * 2; } while (++i < g_i); }
  g_ps->m_i = g_st.m_c;
  g_st.m_l /= ((CHAR_BIT > 31) * 8);
  --g_st.m_us;
  if (g_d > 16777217) g_i++;
  unsigned long v1546 = (unsigned long)((g_i16 ? 0.1L : g_ssz)) / (g_i128 + g_st.m_c);
  g_i64 = ((32 + g_u32) != (g_ps->m_u != g_c32)) ^ (((g_ll != g_st.m_i) * 255) >= (g_st.bw40 <<= g_st.bs12));
  signed char v1547 = "abc"[1];
  if (g_d > 16777217) g_i++;
  unsigned short v1550 = INT8_MIN;
  size_t v1552 = g_f;
  __int128 v1553 = g_i128 >> 64;
  g_e1 = ({ char t_ = g_st.m_s; t_; });
  g_ps->m_i |= +(U'\x10000');
  _Bool v1554 = -1;
  int64_t v1555 = 1 ? (0 ? (0 ? g_sz : 0) : g_i8) : (1 ? g_ul : (g_i ? -1 : -1));
  g_d = 0x1.000002p0;
  g_b |= (g_sa[1].bu8 & g_ps->m_s);
  g_d = g_d;
  return 0;
}
__attribute__((unused)) static uint16_t v1581_fn(float x) { return x ? 255 : 256; }
__attribute__((unused)) static _Bool v1589_fn(float x) { return -1; }
__attribute__((unused)) static enum Neg v1624_fn(double x) { return x - '0'; }
short fn_25(void) {
  long v1560 = g_c ? (0 ? (g_b ? g_ul : g_u128) : g_c) : (1 ? g_uc : (g_sz ? g_u16 : g_u128));
  uint8_t v1561 = sizeof g_buf - 1;
  g_i = 3.0;
  g_st.m_u = (g_st.m_uc &= EOF);
  char32_t v1564 = (char32_t)((g_ld + 128)) / (g_sa[g_sz].m_i % 7);
  unsigned char v1566[] = { ((ptrdiff_t)(0xff)), POS_C, [3] = __builtin_floor(1e308) };
  uint16_t v1570 = (g_u64 & 0xffffffffu);
  intptr_t v1571 = g_i;
  g_sa[g_i].m_uc = g_u128;
  int v1572 = PTRDIFF_MIN;
  unsigned v1573 = (int)sizeof(struct Big);
  uint8_t v1574 = g_ssz;
  g_u128 = g_s % 2;
  g_sa[g_sz].m_i = +(g_st.m_uc);
  union Un v1578 = { .c = (g_p1 - g_p2) };
  ptrdiff_t v1580 = CHAR_MAX;
  g_i = g_st.bu8++;
  g_sz %= (g_c16 >> g_st.bu3);
  short v1582 = '\377';
  ssize_t v1583 = (ssize_t)((g_ld + g_ps->m_d)) / ~(g_st.m_i);
  int v1584 = g_i128 >> 64;
  g_d = g_d * 2;
  g_i = NAN;
  *g_ps16 *= (g_i16 << g_uc);
  size_t v1591 = g_d * 100;
  unsigned char v1592 = L'\xffff';
  long v1593 = SYS_ABS(-300);
  union Un v1597 = { .c = (g_sa[g_i].m_uc ? (2 ? g_st.m_c : g_st.bu8) : (g_s ? g_ps->bu3 : 2)) };
  g_ps->m_sz = SYS_MIN(g_eneg, g_pi[-1]);
  g_f = 1e40f;
  char16_t v1601 = u'a' + 1;
  uint64_t v1602 = g_sz;
  { unsigned i = 0; do { g_uc = i; } while (++i < sys_strlen(g_str)); }
  struct St *v1607 = &(struct St){ .m_s = (g_s >> -1), .bs5 = 1e40f };
  int v1608 = &g_buf[8] - &g_buf[0];
  g_b++;
  signed char v1610 = 'x';
  uint16_t v1611 = EOF + g_i;
  intptr_t v1612 = (g_u16 << 8 | g_u8);
  g_i16 = (({ uint64_t t_ = INT_MAX; t_; }) < (g_ps->m_s * UCHAR_MAX)) - (((~0 >= g_sz) - g_sz) < (g_ps->in.arr[g_uc] ? (g_b ? g_st.m_sz : UINT32_MAX) : (g_e1 ? g_i32 : UINT8_C(300))));
  g_st.m_s = g_st.bw40 & g_us;
  g_u8 = __builtin_object_size(g_buf, 0);
  g_f = g_d;
  g_fp_v(g_d);
  g_eneg = NEG_A | POS_C;
  g_eneg = g_pd << 15;
  for (size_t i = 10; i > 0; --i) g_c = g_str[i];
  g_u16 = (g_wc >= (E1_B << 31)) * ((UINT32_C(1) == g_c32) > g_wstr[g_i]);
  char16_t v1617 = (g_u32 >> 16);
  wchar_t v1618 = 'z' - 'a';
  int8_t v1619 = (int)g_sz - g_i;
  g_i32 = g_u32 << 40;
  g_i = g_f * g_i;
  int32_t v1622 = g_len;
  int8_t v1623 = SYS_MAX(g_i, 255);
  int v1625 = (int)((g_pi[-1] >> 31)) - -(g_ll);
  g_ps->m_s %= (sizeof g_buf | g_e1);
  return 0;
}
__attribute__((unused)) static unsigned v1652_fn(size_t x) { return x * 2; }
void fn_26(void) {
  g_i16 = ({ int64_t t_ = ((float)(1.0L)); t_ + 1; });
  wchar_t v1626 = "\xff"[0];
  g_sa[g_sz].m_i = g_d;
  ptrdiff_t v1627 = g_pend - g_p1;
  long v1628 = g_p2 - g_p1 + 1;
  short v1629 = "\xff"[0];
  int64_t v1630 = (int64_t)(g_st.m_us) + g_ps->m_f;
  long v1631 = g_pend - g_p1;
  g_st.m_l = 0x7f;
  for (long i = 0; i < sys_strlen(g_str); i++) g_sz = i;
  size_t v1633 = (1e40f / g_d);
  struct St *v1638 = &(struct St){ .m_s = (0x1ff % (g_i | 1)), .bs5 = ((long double)(g_d)) };
  g_st.m_c = g_b % 8;
  g_c -= (g_ps->m_d * *g_puc);
  unsigned v1639 = g_pend - g_p1;
  g_st.m_uc = g_i16 & g_sc;
  g_st.m_s = g_st.bu1 * g_s;
  g_st.bu1 = g_u8 << 8;
  unsigned long v1640 = (g_u > 3) ? (g_b ? (g_b ? g_wc : g_b) : g_c32) : (g_l < 0 ? g_f : (0 ? g_s : g_b));
  long long v1641 = -1;
  if (g_f > 0) g_i++;
  uint64_t v1644 = g_c ? (g_l < 0 ? (g_sz ? g_f : g_us) : 255) : (g_c ? g_i64 : ((g_u > 3) ? 1.5 : g_i64));
  float v1645 = (float)0.1;
  g_b = (((u'x' >= g_ull) * g_u) != g_str[g_sz]) - (g_str[g_sz] != g_st.bs12);
  g_i = g_c16++;
  int v1647 = sizeof(long) * g_i;
  knr(((g_st.m_sz != g_st.m_us) + 255));
  g_st.bs12 = g_st.bw40 ^ -1;
  g_eneg += UINT64_C(0xffffffffff);
  { uint32_t i = 0; do { g_uc = i; } while (++i < g_u); }
  { int i = sys_strlen(g_str); while (i--) g_c = g_str[i]; }
  g_u64 = g_b * 7;
  g_i16 = __builtin_bswap16(g_us);
  g_i = g_eneg * NEG_B;
  unsigned long long v1651 = (unsigned long long)(g_ld) + g_d;
  g_ll = __builtin_expect(g_l, 0);
  g_i = (g_ps->m_s > __builtin_ctzll(g_ps->m_sz | 1)) - (~(g_st.m_sz) != ((g_buf[g_sz] == g_st.bs12) | 255));
  int v1653 = sizeof g_arr / sizeof g_arr[0];
  if (g_ps->m_f <= 1e10) g_i++;
  _Complex float v1656 = 2.0i;
  g_st.bu16 += g_d;
  if (g_ps->m_f == g_i) g_i++;
  g_st.m_c = ((_Bool)(-1));
  for (ssize_t i = 0; i < sys_strlen(g_str); i++) g_c = g_str[i];
  long double v1659 = (g_st.bs1--);
  char v1662 = -INFINITY;
  g_ps->bu16 = __builtin_expect(1ULL, 0);
  g_ps->in.arr[1] -= g_c;
  int v1663 = U'\x10ffff';
  g_i64 = g_uc >> g_i;
  float v1664 = (_Complex float)1.5;
  unsigned char v1665 = sizeof g_buf - 1;
  g_st.m_sz = (-HUGE_VALF);
  uint32_t v1666 = 0 ? (0 ? (g_c ? g_us : g_u8) : g_i32) : (g_i ? g_pd : (0 ? g_i64 : 1u));
  if (g_d != 1) g_i++;
  long double v1669 = (g_d - E1_A);
  long long v1671 = (g_u > 3) ? (g_b ? (g_c ? g_l : g_b) : UINT_MAX) : (0 ? g_e1 : (g_sz ? g_i16 : g_sc));
  int v1672 = g_ll;
  g_i = true + 1;
  return;
}
__attribute__((unused)) static int8_t v1696_fn(char x) { return x % 10; }
__attribute__((unused)) static char v1698_fn(int64_t x) { return x - '0'; }
__attribute__((unused)) static float v1716_fn(size_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static char v1728_fn(int x) { return x >> 8; }
int fn_27(void) {
  signed char v1674 = sys_tolower(g_c);
  uint8_t v1675 = g_i ? (g_b ? (g_b ? g_i32 : g_wc) : g_u16) : (g_sz ? g_u64 : ((g_u > 3) ? g_eneg : g_c));
  short v1676 = WCHAR_MAX;
  g_e1 = g_ull >> 15;
  g_d = (g_ps->m_d + +(0x1ff));
  g_i = g_eneg | 1;
  if (g_f != 0) g_i++;
  g_eneg = g_eneg + 1;
  g_s = ({ uint16_t t_ = g_d; (t_ & 0xff); });
  int v1686 = NEG_A;
  float v1687 = g_cd * 2;
  if (g_ps->m_f < 16777217) g_i++;
  g_st.m_c = g_us ^ g_b;
  struct St v1690 = { .m_c = !((g_s >= g_i64)), .m_uc = ({ ((g_i64 >= -1) << 256); }), .in = { .arr = { g_st.bu16, 0x7fffffff } }, .bu3 = E1_A };
  long v1695 = g_pi - g_arr;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] | 2;
  uint32_t v1697 = g_pi - g_arr;
  g_st.bu1 <<= __builtin_popcount(g_sa[1].bu8);
  g_b = g_u64 / 2;
  for (uint32_t i = g_l; i > 0; --i) g_us = i << 1;
  g_i16 = g_i8 & g_u8;
  g_u8 = __builtin_ffs(g_i);
  g_e1 |= g_sc;
  double v1699 = g_i;
  short v1701 = g_f;
  g_ps->m_sz /= g_st.bu16;
  float v1702 = g_u128 & 0xffffffff;
  for (unsigned char i = 10; i > 0; --i) g_f += i;
  unsigned short v1703 = WCHAR_MAX;
  g_i32 = ({ unsigned char t_ = g_st.bu8; t_ + 1; });
  g_ps->m_f = 3.4e38;
  unsigned v1707 = g_f;
  uint32_t v1708 = (g_u > 3) ? ((g_u > 3) ? (1 ? g_u128 : g_s) : g_c32) : ((g_u > 3) ? g_i16 : (g_l < 0 ? 0 : g_ll));
  g_sa[1].bu8 /= ((255 & -1) < g_ps->m_c);
  unsigned short v1709 = INT64_MAX;
  for (ptrdiff_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  char16_t v1710 = g_sz - 1;
  g_pd %= (g_st.bu3 ? ((*g_pi + g_i128) ? (g_u32 & g_i8) : (g_p1 - g_p2)) : (SYS_HI(4294967296) ? (++g_u8) : __builtin_clrsb(2)));
  g_st.bs12 *= (UINT32_MAX * g_st.bu8);
  int8_t v1711 = g_i;
  ptrdiff_t v1712 = CHAR_MAX;
  g_st.bu8 = g_c - 8;
  g_d = g_ld;
  g_ssz = g_e1 % 255;
  g_st.bw40 = g_us << 0xff;
  g_st.m_c = (-(g_s) | (g_l <<= CHAR_MAX));
  g_ps->in.arr[g_uc] += (((g_buf[g_i] <= g_st.m_l) != __builtin_labs(UCHAR_MAX)) | g_wc);
  g_uc = g_b ? 255 : 256;
  g_ps->bu16 ^= __builtin_labs((g_st.m_s >= g_ps->m_i));
  g_st.m_sz = ({ (0 ^ g_sa[2].m_s); });
  int v1717 = g_i128 + g_u;
  g_i = NAN;
  struct Pair v1722 = { (g_u * ((g_ll == g_ps->m_u) - 3)), { (g_sz == (g_sa[g_sz].m_i >> 4)) } };
  _Bool v1726 = g_f + 0.5f;
  double v1727 = g_ll * g_ll;
  char32_t v1729 = (char32_t)(g_ps->m_d) + __builtin_bswap32(g_c);
  return 0;
}
__attribute__((unused)) static int8_t v1734_fn(int x) { if (x) return x; return 0; }
__attribute__((unused)) static _Bool v1738_fn(float x) { return x >> 8; }
__attribute__((unused)) static char v1751_fn(float x) { return 300; }
__attribute__((unused)) static enum Neg v1767_fn(float x) { return x * 2; }
unsigned char fn_28(void) {
  g_wc = ((g_st.bu3 % 10) == g_st.m_u) ^ ((g_arr[-1 + 2] ^ 16) >= rf_uc(0x7fffffff));
  { uint32_t i = 0; do { g_u = i; } while (++i < g_l); }
  short v1730 = (short)(1e40) / ((int32_t)(200));
  char v1731 = SYS_MAX(g_i, 255);
  g_i128 = g_c32 >> 0;
  g_i = INFINITY;
  long long v1735 = g_u128 * 2;
  if (g_f == 16777216) g_i++;
  wchar_t v1739 = 'ab';
  long v1740 = g_pend - g_p1;
  { ptrdiff_t i = 0; do { g_u = i; } while (++i < sizeof g_buf); }
  g_u128 = ({ unsigned t_ = (false ? g_f : g_ps->m_f); t_ + 1; });
  g_i = 2.5f;
  unsigned __int128 v1743 = g_ll * g_ll;
  g_u128 = (+(g_st.m_l) <= ({ int t_ = g_pp->in.v; t_ + 1; })) * (g_sa[g_sz].m_i < (g_st.m_l = U'\x10000'));
  g_b -= g_b;
  g_c16 |= ({ 65536; });
  g_l *= (g_f + g_f);
  g_ll = g_b >> sizeof(int);
  signed char v1745 = 'a' + 200;
  g_eneg = POS_C;
  g_u8 = ({ unsigned char t_ = (0x1p64 - g_ps->m_d); t_; });
  unsigned long v1748 = WCHAR_MAX;
  g_c16 = g_st.m_uc--;
  g_ll = g_e1 << 32;
  enum Neg v1749 = g_ssz;
  unsigned char v1750 = U'\x10ffff';
  g_arr[-1 + 2] = (g_st.bu3 ? g_d : g_ld);
  double v1752 = 0.1f;
  wchar_t v1754 = g_u64;
  int v1755 = L'a' - 1;
  *g_ps16 -= !(g_st.bu16);
  short v1757 = 3.5e38;
  g_i128 = g_i128 % 256;
  *g_ps16 %= 128;
  g_i128 = g_uc % -2;
  g_b *= g_uc;
  g_i16 = ({ unsigned __int128 t_ = (g_eneg >= UCHAR_MAX); (t_ & 0xff); });
  _Bool v1759 = g_b * 3;
  g_uc = g_st.bu8 - 0xff;
  g_sa[g_i].m_uc = (INT16_C(-1) ? (g_ul ? 63 : PTRDIFF_MAX) : (g_c16 ? 300 : INT_MAX));
  g_uc = g_us << g_st.bs1;
  unsigned v1760 = (unsigned)(g_us) + g_ps->m_u;
  union Un v1764 = { .c = g_sa[1].bu8 };
  g_us = __builtin_offsetof(struct Big, tail);
  size_t v1766 = CHAR_MAX;
  g_sc = __builtin_bswap32(g_u);
  g_i128 |= g_ps->m_s;
  g_us = ({ enum Neg t_ = ((sizeof(g_arr) / sizeof(g_arr[0]) < ~0u) | g_c32); t_ * 2; });
  g_ull = __builtin_popcount(g_u);
  for (long i = g_i; i > 0; --i) g_f += i;
  char16_t v1768 = L'\xffff';
  _Complex float v1769 = 0 ? (g_c ? (g_i ? g_ul : g_ll) : UINT_MAX) : (g_i ? g_pd : (g_c ? g_u128 : g_ull));
  g_sc -= (0x1p-150 * 3.5e38);
  g_u8 = g_u16 ^ g_st.bu16;
  g_st.bu16 = g_u8 * g_c16;
  return 0;
}
__attribute__((unused)) static int v1779_fn(double x) { return x >> 8; }
__attribute__((unused)) static _Bool v1793_fn(long x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static float v1794_fn(long x) { return x % 10; }
__attribute__((unused)) static float v1804_fn(size_t x) { return -1; }
unsigned char fn_29(void) {
  take_uc(sys_getc());
  g_c16 = g_st.bs5 & 4;
  __int128 v1770 = g_u128;
  g_us <<= __builtin_expect(g_st.m_u, 0);
  for (uint8_t i = 0; i < sizeof g_buf; i++) g_u = i;
  g_u128 = (((int8_t)(g_st.m_l)) < g_u128) * ((255u > g_ps->in.arr[1]) > ~(~0u));
  g_ps->bu16 |= 0x100;
  signed char v1771 = g_b ? (0 ? ((g_u > 3) ? g_sc : g_u16) : g_l) : (g_c ? g_pd : (g_i ? g_i64 : g_sz));
  g_u >>= (UINT64_C(0xffffffffff) / 10);
  uint32_t v1772 = g_pi - g_arr;
  short v1773 = g_pend - g_p1;
  g_ps->m_i |= (USHRT_MAX % (g_i | 1));
  uint32_t v1774 = (g_u16 << 8 | g_u8);
  g_ssz /= g_fp_uc(63);
  float v1775 = g_cf * g_d;
  g_e1 = ({ uint16_t t_ = g_ps->in.arr[1]; (t_ & 0xff); });
  enum Neg v1776 = 3;
  { ssize_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_ps->m_sz); }
  g_st.bu16 -= (7 ? g_ps->m_d : g_ull);
  char32_t v1778 = u'a' + 1;
  g_b++;
  unsigned v1781 = (unsigned)(INT16_MIN) - (255.0 - 4294967295.0);
  unsigned v1782 = sizeof(g_i) * CHAR_BIT;
  g_ps->m_i = (-g_ps->m_f);
  g_ps->m_c = (g_sa[g_i].m_uc * CHAR_BIT);
  for (uint8_t i = g_l - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  g_i = g_f * g_i;
  g_i = g_wc++;
  g_fp_v((g_st.m_i ? (LONG_MAX ? g_i16 : 0xffffffffffffffff) : (UINT32_C(1) ? 0xffffffffffffffff : SCHAR_MIN)));
  unsigned long long v1785 = (unsigned __int128)UINT64_MAX + 1;
  g_d = g_d * 2;
  int v1788 = g_i128;
  long v1789 = (g_p1 - g_p2) / 2;
  uintptr_t v1790 = (uintptr_t)((('\x80' >= g_ps->in.arr[-1 + g_i]) << 256)) + ({ char16_t t_ = g_st.m_c; t_; });
  g_arr[-1 + 2] = g_i32;
  g_u128 >>= -(g_sc);
  g_ps->m_s *= sys_fabsf(g_ps->m_f);
  unsigned __int128 v1791 = g_ll;
  int16_t v1792 = (int16_t)((g_i16 <= 16)) - (INT16_C(-1) ^ sizeof(g_arr) / sizeof(g_arr[0]));
  g_e1 <<= g_us;
  long long v1795 = g_i128 >> 64;
  for (long i = sys_strlen(g_str); i > 0; --i) g_len = i + 1;
  { short i = g_sz; while (i--) g_f += i; }
  _Bool v1797 = g_f + 0.5f;
  long long v1798 = g_i128;
  g_ps->m_f *= ~(g_puc[g_i]);
  uint8_t v1799 = g_u32;
  enum Neg v1800 = (g_u32 & 0xffff);
  __int128 v1801 = g_ll;
  unsigned __int128 v1802 = (unsigned __int128)UINT64_MAX + 1;
  g_i16 *= __builtin_clrsb(_Alignof(long double));
  float v1803 = sys_strlen(g_str);
  g_sa[g_i].m_uc ^= 0xff;
  g_ps->m_s &= (g_i16 ? (g_st.bu1 ? 8 : g_eneg) : (g_i ? g_u16 : g_puc[g_i]));
  g_u32 = (g_b <= __builtin_choose_expr(1, (255 & -1), 0)) * (((ssize_t)(E1_B)) >= ((unsigned __int128)(*g_ps16)));
  int8_t v1805 = (int8_t)((UCHAR_MAX ? 0x1.fffffep127 : g_c32)) + 0x1.0000001p0;
  return 0;
}
__attribute__((unused)) static char v1806_fn(unsigned x) { if (x) return x; return 0; }
__attribute__((unused)) static _Bool v1826_fn(double x) { return 1.5; }
__attribute__((unused)) static char v1827_fn(size_t x) { return 300; }
int fn_30(void) {
  for (short i = sys_strlen(g_str); i > 0; --i) g_ps->in.arr[i & 3] = i;
  uint32_t v1807 = g_p1 - g_p2;
  g_s = g_sz >> 40;
  ssize_t v1808 = SYS_HI(g_u);
  g_ull = ({ uint8_t t_ = (g_st.bu3--); t_ + 1; });
  intptr_t v1809 = (intptr_t)(+((int)sizeof(0x7f))) - (((g_st.bu31 <= sizeof g_buf) + 256) * ((g_ps->bu3 >= 32767) + 2));
  ptrdiff_t v1810 = (g_u8 << 8);
  g_ps->in.arr[g_uc] = (g_st.bs1 % 2);
  g_wc = g_s << g_st.bs5;
  char32_t v1811 = L'\xffff';
  g_f = g_ll;
  double v1814 = g_i;
  short v1815 = 0x10000;
  char32_t v1816 = (g_u32 >> 16);
  _Bool v1817 = (_Bool)((-(g_d / 0x7fffffff))) - 2147483648.0;
  g_ps->m_i *= g_st.bs12;
  g_ll = __builtin_abs(g_i);
  g_u32 = __builtin_choose_expr(1, 300, 2);
  double v1818 = 128;
  g_us = g_i8 >> g_uc;
  for (uint32_t i = sys_strlen(g_str); i > 0; --i) g_c = g_str[i];
  *g_ps16 ^= (sizeof(g_arr) / sizeof(g_arr[0]) ^ (g_st.bu3--));
  size_t v1820 = g_pd;
  intptr_t v1821 = -g_sz;
  for (long i = g_u; i > 0; --i) g_u = i;
  g_st.bu31 = g_st.bs1 / 0x7f;
  long v1822 = &g_buf[8] - &g_buf[0];
  __int128 v1823 = (__int128)(g_st.bu3) - (({ int t_ = 255; t_ + 1; }) ? __builtin_inff() : (g_ps->m_f + sizeof g_buf));
  g_i32 >>= offsetof(struct Big, tail);
  unsigned long long v1824 = -1;
  float v1825 = INT_MAX;
  { uint8_t i = g_us; while (i--) g_buf[i] = i; }
  g_ps->m_d += (SIZE_MAX ? ((NEG_B ^ g_ll) ? (NEG_B ? (255u ? g_wc : g_st.m_sz) : (g_st.bs5 ? g_st.m_u : (1 << 8))) : g_s) : (((__int128)(g_st.m_c)) ? (~0 >> 1) : (g_st.bs1 ^ g_ps->bu3)));
  g_i16 = ({ intptr_t t_ = ((sizeof(struct Big) == sys_strlen(g_str)) - 1); t_ + 1; });
  char16_t v1828 = L'a' - 1;
  _Bool v1829 = SYS_MIN(g_i, g_sz);
  if (g_f != UINT64_MAX) g_i++;
  g_uc = g_b ? 255 : 256;
  char v1833 = SYS_MAX(g_i, 255);
  g_st.m_sz = ((((-1 >> 1) == EOF) << 255) ? (g_f + g_ld) : (UINT16_MAX ? g_f : g_u));
  g_u32 = __builtin_popcount(g_u);
  float v1834 = 'a';
  unsigned short v1836 = (unsigned short)(((g_b++) | g_ps->m_sz)) + g_pp->in.v;
  g_ull = g_b - 7;
  ptrdiff_t v1838 = (g_p1 - g_p2) / 2;
  g_fp_v(UINT64_MAX);
  char16_t v1839 = u'\xffff';
  { ssize_t i = g_len; while (i--) g_buf[i] = i; }
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  g_buf[g_sz] = 0x80000000;
  long long v1840 = g_ll * g_ll;
  g_e1 = ({ uint16_t t_ = ({ (g_c ^ g_ll); }); t_; });
  for (size_t i = 0; i < g_u; i++) g_f += i;
  float v1841 = g_i128 + g_u;
  float v1842 = g_i128 + g_u;
  char16_t v1843 = WCHAR_MAX;
  long v1844 = sizeof(int) * 100;
  return 0;
}
int fn_31(void) {
  char v1845 = (char)((((float)(INT16_MIN)) - __builtin_ffsll(g_i8))) + (true % g_i);
  g_f = g_u;
  int v1848 = g_p2 - g_p1 + 1;
  g_sz = ({ uint32_t t_ = (-((long double)(g_ps->m_f))); t_; });
  long long v1849 = -1;
  g_l = g_u32 << (g_u & 31);
  ssize_t v1850 = UINT16_MAX;
  if (g_f != g_ll) g_i++;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] << 1;
  uint8_t v1853 = g_l;
  signed char v1854 = INT64_MAX;
  g_c = g_st.bs5 - 4;
  long long v1856 = 0x1p128;
  uint64_t v1857 = (uint64_t)(g_e1) + g_sa[g_i].m_uc;
  { unsigned i = g_i; while (i--) g_buf[i] = i; }
  g_ul |= ({ int t_ = g_wc; t_; });
  if (g_d == 0) g_i++;
  g_u16 = ({ wchar_t t_ = ((ssize_t)((sizeof(g_arr) / sizeof(g_arr[0]) % g_sz))); (t_ & 0xff); });
  g_b = __builtin_signbit(g_f);
  uint16_t v1860 = (g_u64 >> 32);
  long long v1861 = g_ll;
  double v1862 = 0.0;
  g_b = g_st.bw40 >> g_st.bs1;
  _Complex float v1864 = (_Complex float)1.5;
  _Complex float v1865 = g_d;
  for (long i = sizeof g_buf - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  g_sa[1].bu8 = ((g_sa[g_i].m_uc += g_ps->m_u) - sys_bswap16(g_i32));
  { ptrdiff_t i = 0; do { g_u = i; } while (++i < g_l); }
  unsigned long long v1866 = PTRDIFF_MIN;
  g_sc = ((g_i16--) > (*g_pu <= (g_ps->bs5 + g_st.m_s))) * ((~(-1) ? (g_st.m_s ? (g_u64 / 2) : g_i) : (({ int t_ = NEG_B; t_ + 1; }) ? (g_st.bu16 &= g_u64) : g_u128)) <= ((g_sa[2].m_s |= -32769) / 16));
  g_i = true + g_b;
  (*g_fp_v)(__builtin_popcount((65536 != g_c)));
  g_b++;
  short v1870 = g_d * 100;
  g_ps->in.arr[g_uc] = (*g_puc <<= !(false));
  intptr_t v1871 = g_i;
  g_u8 = g_st.bs12 << g_st.bs12;
  g_i = g_d;
  unsigned char v1874 = g_pend - g_p1;
  long double v1875 = g_ps->m_s;
  g_i32 %= (((unsigned short)(NEG_A)) * (1L ^ g_buf[g_i]));
  unsigned __int128 v1877 = g_ll;
  int v1879 = -NEG_A;
  g_st.m_c = g_st.bs12 - g_c16;
  uint32_t v1880 = (uint32_t)((((g_sz <<= g_i) != (g_st.bu8 + (1 << 15))) - 255)) / (65536 - ((ptrdiff_t)(UINT64_C(0xffffffffff))));
  g_ps->m_u %= (g_u16 &= +((1ULL << 40)));
  long long v1881 = g_u128 >> 100;
  int32_t v1882 = SYS_NUL;
  g_st.bu1 >>= +(g_i8);
  for (int i = g_sz - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  struct St v1883 = { .m_c = (CHAR_BIT / g_sz), .m_uc = ((128 < (int)sizeof(g_eneg)) * 255), .in = { .arr = { ((float)((g_wc &= g_puc[g_i]))), (({ unsigned long long t_ = E1_A; t_; }) ^ (g_b++)) } }, .bu3 = (g_i16++) };
  g_d = g_f * 2.0;
  { size_t i = sys_strlen(g_str); while (i--) g_len = i + 1; }
  g_i = INFINITY;
  g_st.m_u ^= g_c;
  g_c16 = (g_ps->in.arr[-1 + g_i] == g_i64) + (__builtin_bswap64((255u > UCHAR_MAX)) < ((__builtin_labs(g_eneg) <= (--g_c)) * g_i8));
  int32_t v1892 = (int)g_sz - g_i;
  g_u8 = g_st.bw40 >> 255;
  take_u16(((g_l + SCHAR_MIN) != (offsetof(struct Big, tail) * g_sc)));
  g_arr[-1 + 2] = sys_strlen(g_str);
  return 0;
}
__attribute__((unused)) static long long v1907_fn(char x) { if (x) return x; return 0; }
__attribute__((unused)) static enum Neg v1914_fn(int x) { return -1; }
__attribute__((unused)) static _Bool v1920_fn(size_t x) { return x - '0'; }
__attribute__((unused)) static enum Neg v1926_fn(double x) { return x % 10; }
unsigned char fn_32(void) {
  g_i32 /= (++g_st.bs5);
  uint16_t v1894[] = { ((true % g_i) ? ((g_u8 &= g_c32) ? ((g_eneg * *g_pi) % 2) : ({ (offsetof(struct St, m_l) + 256); })) : (__builtin_bswap64((INT8_MIN * 1L)) ? (--g_st.bu3) : (({ 'a'; }) * rf_s16(g_c32)))), 'a', [3] = g_sa[g_i].m_uc };
  (*g_fp_v)(rf_s16((g_pi[-1] <<= (0xff / 0x1000000))));
  ssize_t v1898 = g_sz ? ((g_u > 3) ? (g_b ? 1u : g_i) : g_eneg) : (g_i ? g_sc : (g_c ? g_u128 : g_i16));
  g_ull += ((g_ps->in.arr[1] |= g_puc[g_i]) << -1);
  int32_t v1899 = UINT_MAX;
  unsigned v1900 = PTRDIFF_MIN;
  __int128 v1901 = (__int128)1 << 100;
  unsigned long long v1902 = g_ll * g_ll;
  uint64_t v1903 = g_sz / 2;
  char v1905 = 0x1p24;
  g_sa[2].m_s |= g_sa[g_sz].m_i;
  int8_t v1906 = EOF;
  int v1908 = 'z' - 'a';
  uint64_t v1909 = (uint64_t)((sys_getc() < ((unsigned)(0)))) * (g_wc--);
  if (g_d != 16777216) g_i++;
  if (g_ps->m_f != UINT64_MAX) g_i++;
  g_st.bu31 = g_st.bu8 * g_st.bs1;
  { int i = 0; do { g_s = i * 2; } while (++i < g_ps->m_sz); }
  for (uint32_t i = g_len - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  g_i = g_eneg == g_u;
  _Bool v1917 = (_Bool)((({ int t_ = ((uint16_t)(0xffffffffffffffff)); t_ + 1; }) - __builtin_labs((UINT8_C(255) ? (g_st.bs1 ? g_st.bu8 : g_st.bu3) : (sizeof(int) ? *g_puc : _Alignof(long double)))))) * ((g_ps->m_uc += (g_st.bs12++)) & ((g_u32 ^ g_st.m_s) ? (g_ps->bu3 ? (g_sa[1].bu8 - g_ps->m_uc) : (*g_puc - g_i8)) : ((g_st.bu31 << 16) ? g_arr[-1 + 2] : (0xff + E1_A))));
  g_f = g_f * 2.0;
  g_ssz <<= g_ps->m_uc;
  g_st.m_l = (g_ssz += -(g_st.m_l));
  union Un v1924 = { .f = ((255u == ((g_st.bw40 ? (65535 ? g_c : g_i64) : (g_u64 ? g_st.bu16 : LLONG_MIN)) > 2)) << 2) };
  g_c32 |= (g_st.bs1 = (g_b = g_st.bu1));
  g_uc = g_us % 0x7f;
  g_st.bu3 >>= g_sa[g_i].m_uc;
  g_d *= ((0 % -4) != 32767);
  for (size_t i = 0; i < g_len; i++) g_arr[i % 10] = g_sz - i;
  char v1927 = sizeof g_arr / sizeof g_arr[0];
  g_us = g_st.bu8--;
  char v1928 = '0' + g_i % 10;
  for (long i = sizeof g_buf; i > 0; --i) g_i += i;
  g_sa[g_sz].m_i = 3.4e38;
  { int i = g_len; while (i--) g_ps->in.arr[i & 3] = i; }
  for (long i = g_sz - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  long long v1929 = g_ll;
  long long v1931 = (-g_cf);
  char16_t v1932 = L'x';
  for (ptrdiff_t i = g_sz - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  *g_puc = (((++g_u16) < INT8_MAX) | g_eneg);
  long long v1933 = INT8_MIN;
  g_i64 = (((uint64_t)((((g_ll ? (g_ull ? g_pi[-1] : LLONG_MIN) : (g_ps->m_s ? 1 : 256)) != ({ g_pd; })) + 8))) == rf_uc(INT16_MIN)) + (({ int t_ = (((--g_b) <= g_wstr[g_i]) + 8); t_ + 1; }) == ((g_ps->in.arr[-1 + g_i] ? (((g_st.bu31 > g_ps->m_u) << 255) ? (g_st.m_c >= g_pd) : ({ int t_ = 0x7fffffff; t_ + 1; })) : (LLONG_MIN ? (UINT16_MAX - g_i8) : g_st.m_sz)) - ((127 >> 1) * __builtin_popcount(g_s))));
  g_i8 %= (((NEG_A <= g_str[g_sz]) * 3) + ((g_pp->in.v << 63) / 3));
  g_u16 = g_st.bs12 ^ 8;
  g_ul = ({ intptr_t t_ = g_sa[2].m_s; (t_ & 0xff); });
  g_i = true + 1;
  for (uint8_t i = 0; i < g_sz; i++) g_us = i << 1;
  char16_t v1935 = g_l;
  g_u <<= ((g_puc[g_i] |= (g_c++)) != (g_ps->m_i <= g_sz));
  float v1937[] = { ((((*g_pu == g_st.bs12) - 1) - (1 << 8)) & (g_st.m_sz ? (((CHAR_BIT == g_st.bu3) << 8) ? (g_ps->in.arr[g_uc] / sizeof(int)) : __builtin_clz(g_st.bs1 | 1)) : ((g_st.bu16 * 255u) ? offsetof(struct Big, tail) : ((int64_t)(U'\x10000'))))), 0xffffffffffffffff, [3] = (g_st.bs12 &= g_ps->m_c) };
  g_st.bs5 = g_st.bw40 * g_u8;
  g_st.bu31 = g_st.bw40 << g_st.bw40;
  ssize_t v1941 = g_ssz;
  return 0;
}
__attribute__((unused)) static unsigned v1946_fn(double x) { return x - '0'; }
__attribute__((unused)) static unsigned v1947_fn(char x) { return x - '0'; }
__attribute__((unused)) static size_t v1949_fn(long x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static long long v1958_fn(char x) { return 300; }
__attribute__((unused)) static unsigned v1960_fn(int x) { return x * 2; }
__attribute__((unused)) static enum Neg v1965_fn(int64_t x) { return x; }
__attribute__((unused)) static char v1972_fn(unsigned x) { return x - '0'; }
__attribute__((unused)) static int v1977_fn(unsigned x) { return x & 0xff; }
__attribute__((unused)) static int v1983_fn(long x) { return SYS_MIN(x, 10); }
unsigned char fn_33(void) {
  long double v1942 = -0.0;
  unsigned long long v1944 = g_u128;
  g_i = true + 1;
  g_st.bw40 /= (g_i64 ? (0xffffffffffffffff ? g_ps->m_s : UINT8_MAX) : (g_sa[g_i].m_uc ? 64 : g_st.bs1));
  g_u16 = g_b / 2;
  g_st.m_c = g_sc >> g_b;
  (*g_fp_v)(offsetof(struct Big, tail));
  double v1948 = -1;
  g_i16 = ((1000 / (g_i | 1)) > (g_wc--)) ^ ((++g_c16) != g_ps->m_u);
  g_u = g_i32 / 256;
  g_ps->m_f = g_d;
  wchar_t v1952 = g_c32;
  uint16_t v1954[] = { g_st.m_s, (-1 >> 1), [3] = __builtin_fabs(g_ps->m_f) };
  int16_t v1959 = (int16_t)(__builtin_fabs(g_ps->m_f)) / SYS_NUL;
  int v1961 = g_p1 - g_p2;
  for (ptrdiff_t i = 0; i < g_i; i++) g_us = i << 1;
  if (g_d > 16777217) g_i++;
  g_i = g_c16 / g_uc;
  for (short i = g_us - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  g_b = g_u16 % g_st.bu8;
  int8_t v1964 = g_sz - 1;
  g_st.m_uc = g_st.bu1;
  unsigned __int128 v1966 = (unsigned __int128)UINT64_MAX + 1;
  long long v1967 = true;
  g_ps->m_uc = g_ps->in.arr[1];
  *g_puc += g_sz;
  long v1968 = WCHAR_MAX;
  if (g_f < UINT64_MAX) g_i++;
  g_uc = g_b ? 255 : 256;
  g_ull = g_i128 % 256;
  wchar_t v1973 = g_sz;
  for (unsigned i = 10 - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  float v1974 = sys_strlen(g_str);
  g_st.bw40 /= (-g_ld);
  unsigned long long v1975 = g_u128 & 0xffffffff;
  _Bool v1976 = -1;
  double v1978 = g_i;
  long long v1979 = g_u128;
  int v1980 = g_i;
  int32_t v1981 = UINT_MAX;
  uintptr_t v1982 = (g_u32 >> 16);
  g_st.bu16 = g_us - 1;
  g_st.m_uc += (g_ps->in.arr[g_uc] + 31);
  long long v1985 = 0x1.000002p0;
  enum E1 v1986 = g_len;
  int v1987 = INT8_MIN;
  { unsigned i = g_us; while (i--) g_buf[i] = i; }
  size_t v1989 = g_e1;
  struct St *v1994 = &(struct St){ .m_s = (-g_f), .bs5 = g_i };
  g_ps->m_f = g_u;
  g_i = 1e10;
  return 0;
}
__attribute__((unused)) static char v2010_fn(long x) { if (x) return x; return 0; }
__attribute__((unused)) static uint16_t v2015_fn(size_t x) { return x & 0xff; }
__attribute__((unused)) static int v2026_fn(long x) { return x - '0'; }
__attribute__((unused)) static _Bool v2030_fn(size_t x) { return x - '0'; }
__attribute__((unused)) static short v2031_fn(char x) { return x + 1; }
__attribute__((unused)) static size_t v2047_fn(long x) { return x & 0xff; }
short fn_34(void) {
  g_i64 = g_l % 0x10000;
  g_ps->m_uc = (-g_ld);
  g_i16 = __builtin_object_size(g_buf, 0);
  *g_pi >>= ((+(128) + g_c) != INT_MIN);
  g_st.m_us = g_d;
  for (size_t i = 0; i < g_u; i++) g_sz = i;
  g_i16 = g_sc * g_st.bu8;
  uint32_t v1999 = g_pend - g_p1;
  double v2000 = (((wchar_t)(31)) < g_st.m_c);
  uint16_t v2002 = (uint16_t)((0 != g_st.bs12)) * (FLT_EPSILON + (SYS_MIN(g_ps->in.arr[g_uc], g_buf[g_i]) ? (g_ps->in.arr[1] ? ~(0xff) : _Alignof(long double)) : ((1 >> 33) ? ({ _Bool t_ = 0x80000000; t_; }) : g_i16)));
  *g_puc += 256;
  float v2003 = ((((char16_t)(-(g_eneg))) < g_sc) << 8);
  g_fp_v(((((g_st.bs12 == UCHAR_MAX) | 8) ^ (g_sa[2].m_s ? (g_i16 ? g_ssz : g_st.bs5) : (g_u32 ? g_i128 : g_st.bu16))) ? (15 ? (((*g_ps16 > g_b) <= 1u) + 2) : ((g_pi - g_arr) & g_ps->m_i)) : ((--g_i16) ? ((g_sa[g_sz].m_i != (INT_MAX ^ g_u8)) - 256) : g_st.m_s)));
  g_pd *= g_sc;
  int16_t v2005 = g_ssz;
  for (ptrdiff_t i = g_i - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  unsigned char v2006 = L'\xffff';
  unsigned long long v2007 = (unsigned __int128)UINT64_MAX + 1;
  ssize_t v2008 = g_len;
  unsigned long long v2009 = g_i128 + g_u;
  g_u = __builtin_offsetof(struct Big, tail);
  g_c16 = g_ull % g_uc;
  for (unsigned char i = g_sz - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  g_d = g_f * 2.0;
  *g_puc += g_uc;
  { uint32_t i = 0; do { g_s = i * 2; } while (++i < g_ps->m_sz); }
  float v2013 = u'x';
  long long v2016 = (unsigned __int128)UINT64_MAX + 1;
  uint32_t v2017 = &g_buf[8] - &g_buf[0];
  wchar_t v2018 = g_c;
  for (unsigned char i = 0; i < g_ps->m_sz; i++) g_us = i << 1;
  g_i = 1e10;
  uintptr_t v2021 = g_i ? (1 ? (g_i ? g_i16 : g_i16) : g_uc) : (0 ? g_ll : (g_l < 0 ? g_u64 : g_u32));
  int8_t v2022 = g_u64;
  unsigned long long v2023 = g_i128 >> 64;
  long double v2024 = (((g_f * HUGE_VALF) + g_ld) + -2147483649.0);
  g_pd = (((g_pi - g_arr) ? (sys_getc() ? (g_puc[g_i] ? (64 ? (0xff * g_ps->m_i) : !(g_ps->m_u)) : (((ptrdiff_t)((1u << 31))) ? -(200) : (g_pi - g_arr))) : ((g_st.m_s + g_st.m_l) ? ((g_i16 ? ('\x80' ? INT16_C(-1) : g_ul) : (*g_puc ? g_b : g_u32)) ? !(*g_puc) : (g_buf[g_sz] ? (g_ps->bs5 ? g_st.m_i : INT64_MIN) : (UINT8_C(300) ? 0 : g_ps->m_u))) : ((g_e1 * g_pp->in.v) ? ({ int t_ = g_sa[2].m_s; t_ + 1; }) : (g_st.m_us * 0xffffffff)))) : (+((g_ps->in.arr[1] & g_st.m_c)) ? g_st.m_sz : (g_i8 << 3))) == (1u << 31)) ^ (((ptrdiff_t)((g_pi[-1] < (INT8_MIN ? (g_ul ? g_sa[1].bu8 : g_st.m_s) : (0xffffffffffffffff ? INT64_C(1) : 0))))) <= (((wchar_t)(sizeof(g_arr) / sizeof(g_arr[0]))) & E1_A));
  ptrdiff_t v2027 = 1 ? (g_l < 0 ? (0 ? g_c16 : 1u) : g_eneg) : (g_i ? 0 : (1 ? g_ul : 300));
  uint64_t v2029 = g_f;
  g_ps->bs5 = ((g_l <<= 1ULL) % 7);
  int v2032 = sizeof(g_i) * CHAR_BIT;
  ssize_t v2033 = SYS_HTONS(g_i);
  long long v2034 = (g_u > 3) ? (g_l < 0 ? (0 ? g_u16 : g_i32) : g_u32) : (g_b ? g_c : (0 ? g_i64 : g_ul));
  short v2035 = sizeof(struct Big) * 1000;
  uint32_t v2036 = g_p1 - g_p2;
  int v2037 = (int)((++g_b)) - ({ int t_ = (0x1ff | ((255 & -1) | g_ll)); t_ + 1; });
  g_buf[g_i] = ((((0xffff ^ g_c32) == g_i128) + 3) ? (g_c16 ? g_c : (++g_st.bs5)) : (200 ? (((100 * INT8_MIN) < ((_Bool)(-128))) - 2) : (((INT64_MIN > g_st.bs1) << 1) == USHRT_MAX)));
  g_ps->bs5 -= ((g_f + g_st.m_l) / (-(g_i64 ? g_ps->m_d : sizeof(struct Big))));
  g_i = g_c16++;
  uint32_t v2038 = (uint32_t)((--g_st.bs1)) + (__builtin_abs(g_i8) << 0);
  g_st.m_l = (g_sc |= ({ int t_ = (g_pi[-1] |= g_st.m_s); t_ + 1; }));
  g_i = g_d;
  short v2041 = g_i + sizeof(int);
  union Un v2045 = { .c = g_st.bu3 };
  return 0;
}
__attribute__((unused)) static _Bool v2075_fn(int x) { return x - '0'; }
short fn_35(void) {
  g_st.m_s = g_sc & g_uc;
  g_i128 = g_b * 256;
  g_i64 = (300 > (-128 < g_st.m_sz)) ^ (g_st.bw40 >= ((UINT16_MAX ? (g_st.bu8 ? g_sc : g_u64) : (4294967296 ? g_c32 : 300)) + __builtin_clz(INT_MIN | 1)));
  g_c32 = g_us << g_uc;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] * 1;
  uint64_t v2050 = g_f + 0.5f;
  wchar_t v2051 = g_pd;
  uint8_t v2052 = EOF;
  wchar_t v2053 = 0x10000;
  int v2054 = g_p1 - g_p2;
  g_uc = g_u16--;
  g_i32 = (((+(g_st.bu8) == 0xfff) - 2) <= (g_st.m_c &= ((1u >= g_u128) - 3))) | ((g_u16--) > g_sc);
  unsigned long v2055 = PTRDIFF_MIN;
  char v2056 = U'\x10ffff';
  __int128 v2057 = g_ll;
  struct Pair v2060 = { g_ps->m_f, { g_arr[-1 + 2] } };
  g_sc = g_b - g_i;
  _Bool v2064 = '0' + g_i % 10;
  short v2065 = sizeof(struct Big);
  char v2066 = g_wc + 1;
  int8_t v2067 = (int8_t)(((UINT8_C(300) << 3) << 24)) * (-g_ps->m_f);
  __int128 v2068 = g_ll * g_ll;
  g_st.bu1 = g_c16 % g_us;
  uint8_t v2069 = 'x';
  g_s = ({ signed char t_ = (UINT64_MAX * g_u128); t_ + 1; });
  unsigned __int128 v2070 = g_u128 & 0xffffffff;
  g_us >>= g_ps->bu16;
  g_b = g_st.bw40 | g_st.bs1;
  g_ps->m_i >>= g_ps->m_sz;
  _Complex float v2071 = 2.0i;
  g_i = g_uc++;
  g_ul = ({ __int128 t_ = ((g_ps->m_uc != g_buf[g_sz]) ? (-g_ps->m_d) : (1000 + g_ull)); t_ * 2; });
  if (g_ps->m_f < UINT64_MAX) g_i++;
  unsigned long v2074 = (unsigned long)((g_st.m_us * ((g_ll > 1) << 1))) - ((char16_t)((g_st.m_sz ? (g_ps->m_uc ? offsetof(struct Big, tail) : INT8_MAX) : (0xfff ? false : L'\xffff'))));
  g_st.bu8 %= (UINT64_MAX / (g_i | 1));
  g_wc = g_ull >> g_uc;
  unsigned v2076 = -sizeof(int);
  { uint8_t i = 0; do { g_uc = i; } while (++i < g_sz); }
  g_st.bu1 -= UINT64_MAX;
  g_u = g_b >> 0;
  g_u64 = ({ __int128 t_ = (g_ll ? HUGE_VALF : g_st.bs1); t_; });
  enum Neg v2077 = g_e1;
  g_f = g_d * 2;
  g_ps->m_c = ((g_f - g_buf[g_i]) / g_ps->m_d);
  float v2081 = (_Complex float)1.5;
  size_t v2083 = -NEG_A;
  g_i32 = ({ uint16_t t_ = __builtin_bswap32((g_c16 / -4)); t_ * 2; });
  char16_t v2084 = WCHAR_MIN;
  short v2085 = 'z' - 'a';
  g_c16 = g_st.m_uc--;
  int v2086 = g_i128 + g_u;
  __int128 v2087 = g_ll * g_ll;
  g_wc = g_wc / 10;
  uintptr_t v2088 = (g_u64 >> 32);
  int32_t v2089 = g_sz / 2;
  short v2090 = g_p2 - g_p1 + 1;
  int32_t v2091 = sys_bswap16(g_u);
  _Bool v2092 = !g_i;
  unsigned __int128 v2093 = (unsigned __int128)(((g_sa[g_i].m_uc >= -(63)) | 1)) + DBL_MIN;
  return 0;
}
