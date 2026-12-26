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
enum Fix : unsigned char { FIX_A, FIX_B = 200 };
enum Fs : short { FS_N = -3 };
extern _BitInt(12) g_bi12; extern unsigned _BitInt(65) g_ubi65; extern enum Fix g_efix; extern enum Fs g_efs;
static char16_t v5 = INT64_MIN / 127;
static struct Pair v9 = { .a = POS_C, .in = { .b = FIX_A } };
static struct Pair v15 = { .a = UINT8_C(255), .in = { .b = 'a' } };
static unsigned char v19 = EOF;
static int32_t v25 = 31;
static struct Pair v33 = { .a = 256, .in = { .b = 127 } };
static signed char v37 = INT16_MIN;
static struct St v46 = { .m_uc = 'a', .bu3 = u'x', .bs5 = SCHAR_MIN, .in.arr = { [1] = ~0u } };
static uintptr_t v49 = 1;
static struct St v58 = { .m_uc = FS_N, .bu3 = FIX_A, .bs5 = UINT8_C(300), .in.arr = { [1] = _Alignof(long double) } };
static enum Fix v66 = 1 ? 255u : 1000;
static char v71 = 255uwb / 1ULL;
static _BitInt(12) v73 = 255;
static uint32_t v79 = 0xffffffff;
static struct Pair v87 = { .a = 32, .in = { .b = INT16_C(-1) } };
static struct Pair v93 = { .a = 255, .in = { .b = FS_N } };
static _BitInt(12) v101 = 0b1111 / 65536;
static struct St v106 = { .m_uc = 128, .bu3 = _Alignof(long double), .bs5 = INT16_MIN, .in.arr = { [1] = UCHAR_MAX } };
static struct Pair v111 = { .a = E1_A, .in = { .b = (-1 >> 1) } };
static struct St v118 = { .m_uc = 100, .bu3 = -32769, .bs5 = -1, .in.arr = { [1] = 15 } };
static struct Pair v123 = { .a = sizeof(int), .in = { .b = UINT32_MAX } };
static struct St v130 = { .m_uc = 4294967296, .bu3 = 0xff, .bs5 = false, .in.arr = { [1] = '\0' } };
static int8_t v137 = '\x80' + UINT8_C(255);
static float v143 = 1.0 / 0x1ff;
static wchar_t v149 = 300 + (1 << 15);
static struct St v154 = { .m_uc = 0x80000000, .bu3 = 32, .bs5 = sizeof g_buf, .in.arr = { [1] = SCHAR_MIN } };
static _BitInt(128) v157 = (1 << 8);
static ssize_t v167 = sizeof g_buf * UINT8_C(300);
static uint16_t v170[] = { 1, INT16_MIN, 255 };
static int16_t v180 = sizeof(int) ? '\x80' : 0xffff;
static struct Pair v183 = { .a = 1, .in = { .b = 1000 } };
static unsigned _BitInt(1) v191 = UINT32_C(1) + UINT8_MAX;
static unsigned _BitInt(200) v193 = SYS_NUL;
static int8_t v200[] = { 128, offsetof(struct Big, tail), sizeof(g_arr) / sizeof(g_arr[0]) };
static struct Pair v207 = { .a = _Alignof(long double), .in = { .b = SHRT_MAX } };
static wchar_t v215 = u'x' * 8;
static intptr_t v222 = sizeof(int) ? NEG_A : UINT32_C(1);
static wchar_t v223 = _Alignof(long double);
static int32_t v229 = NEG_B;
static enum Fs v239 = USHRT_MAX - INT32_MAX;
static _Bool v241 = 255uwb;
static signed char v251 = SIZE_MAX / CHAR_BIT;
static short v254[] = { FIX_A, POS_C, 64 };
static unsigned char v260[] = { INT64_MIN, 0x7fffffff, FS_N };
static uint16_t v266[] = { CHAR_MAX, INT32_MAX, LLONG_MIN };
static struct St v274 = { .m_uc = '\0', .bu3 = 256, .bs5 = 65535, .in.arr = { [1] = CHAR_MAX } };
static int8_t v277 = 255uwb;
static struct Pair v285 = { .a = INT16_C(-1), .in = { .b = 255uwb } };
static short v293 = SHRT_MAX + -1u;
static unsigned char v296[] = { 0x80000000, -1u, 8 };
static ptrdiff_t v301 = 1000;
static uint16_t v308[] = { '\x80', 0xfff, UINT16_MAX };
static struct Pair v315 = { .a = true, .in = { .b = 0xffff } };
static char v320[] = { 15, 'a', 0 };
static struct St v328 = { .m_uc = LONG_MAX, .bu3 = 0xffffffff, .bs5 = 0b1111, .in.arr = { [1] = 255u } };
static uint16_t v332[] = { UINT64_C(0xffffffffff), U'\x10000', L'\xffff' };
static unsigned _BitInt(1) v337 = 7;
static struct St v346 = { .m_uc = 300, .bu3 = INT8_MAX, .bs5 = INT_MAX, .in.arr = { [1] = 0xffffffffffffffff } };
static struct Pair v351 = { .a = 2, .in = { .b = INT_MIN } };
static struct Pair v357 = { .a = INT8_MAX, .in = { .b = 64 } };
__attribute__((unused)) static char v384_fn(char x) { return x >> 8; }
__attribute__((unused)) static int v385_fn(long x) { return x + 1; }
__attribute__((unused)) static enum Neg v388_fn(float x) { return x >> 8; }
__attribute__((unused)) static _Bool v411_fn(size_t x) { return x + 1; }
void fn_0(void) {
  enum Fix v363 = g_i;
  ssize_t v365 = g_l < 0 ? (g_l < 0 ? (g_i ? g_b : g_c) : g_pd) : (g_b ? g_s : (g_sz ? -129 : g_ubi65));
  g_u32 = g_u % -256;
  ptrdiff_t v366 = g_p2 - g_p1 + 1;
  g_c %= ((((g_st.bu1 <<= g_puc[g_i]) - offsetof(struct Big, tail)) < *g_pu) | 2);
  if (g_ps->m_f > g_ll) g_i++;
  g_ps->m_f = sys_fabsf(((g_ld - 3.4e38) - 0x1p-150));
  { int i = 0; do { g_c = g_str[i]; } while (++i < 10); }
  g_pd = ({ int16_t t_ = (g_cf - (-(HUGE_VALF - 0x7fffffff))); t_; });
  char v372 = ((g_f * (g_ps->m_d / g_ps->m_d)) * 4294967295.0);
  _Bool v373 = g_i;
  int v374 = g_pi - g_arr;
  g_ps->in.arr[g_uc] *= 1.0;
  long v375 = g_pi - g_arr;
  _BitInt(128) v376 = g_ubi65 >> 60;
  g_st.m_uc = g_st.bu8 | g_st.bu3;
  g_uc = ++g_i16;
  g_i32 += ({ _Bool t_ = ((short)(SYS_HI((255 & -1)))); t_; });
  char32_t v377 = g_u % 256;
  int16_t v378 = UINT8_C(300);
  int8_t v379 = g_sz / 2;
  g_fp_v((g_pi[-1] += (g_c <<= g_sa[2].m_s)));
  --g_ps->m_i;
  int8_t v380 = INT_MIN;
  char16_t v381 = g_ssz < 0 ? 0 : g_ssz;
  unsigned _BitInt(1) v382 = (unsigned _BitInt(1))(PTRDIFF_MAX) * (g_u <<= (*g_pu &= EOF));
  g_st.m_uc = g_st.bu31 | g_u16;
  g_uc = g_b ? 255 : 256;
  g_wc = g_st.bs5 | 4;
  _Complex double v386 = __real__ g_cd;
  _Bool v387 = PTRDIFF_MIN;
  _BitInt(128) v389 = (_BitInt(128))(g_pi[-1]) / DBL_MIN;
  *g_puc += 1;
  enum Fs v393 = g_s;
  for (uint8_t i = g_u - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  g_ubi65 = g_eneg % -256;
  unsigned char v394 = g_c16;
  ptrdiff_t v395 = SYS_ABS(-300);
  g_d = g_i;
  signed char v398 = (signed char)((__builtin_bswap64(E1_A) & g_pp->in.v)) - g_ld;
  g_st.m_us = g_u8 & 0xff;
  uint8_t v399 = g_i % 256;
  { size_t i = 0; do { g_c = g_str[i]; } while (++i < sys_strlen(g_str)); }
  unsigned v400 = sys_getc();
  wchar_t v401 = U'\x10ffff';
  g_u16 &= 64;
  size_t v403 = g_f;
  unsigned char v404 = (char *)g_ps - (char *)g_sa;
  intptr_t v405 = (int)g_sz - g_i;
  _Bool v406 = !g_i;
  _BitInt(3) v407 = g_bi12;
  g_i = 3.0;
  for (short i = 0; i < sys_strlen(g_str); i++) g_buf[i] = i;
  g_u16 = g_st.bu31 | -1;
  uintptr_t v410 = g_sz + g_i;
  g_ul = g_sc << g_st.bu3;
  return;
}
__attribute__((unused)) static uint16_t v447_fn(double x) { if (x) return x; return 0; }
void fn_1(void) {
  g_e1 *= (g_u16--);
  g_st.bu8 <<= __builtin_bswap64(g_wc);
  g_f = g_ld;
  uint32_t v414 = (g_u8 << 8);
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] << g_i;
  g_pi[-1] &= (g_ps->m_c > -1wb);
  g_st.bu16 += FIX_A;
  unsigned _BitInt(65) v415 = 1 ? (1 ? (g_b ? 255 : g_ssz) : g_s) : (g_l < 0 ? g_i64 : (g_i ? g_us : g_l));
  unsigned long long v416 = SYS_ABS(g_i);
  float v417 = WCHAR_MAX;
  for (size_t i = g_ps->m_sz - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  unsigned char v418 = WCHAR_MIN;
  g_u = ({ size_t t_ = __builtin_sqrtf(g_ld); t_ * 2; });
  g_eneg = g_i % 0x10000;
  double v419 = (_Complex float)1.5;
  int8_t v420 = UINT8_C(300);
  g_ps->m_f = g_sz;
  int64_t v423 = g_sz * 2;
  g_bi12 = g_c16 >> 24;
  g_f = (g_d * -INFINITY);
  g_u8 &= +(g_ps->m_s);
  size_t v426 = g_sz + g_i;
  unsigned short v427 = (unsigned short)(g_ps->m_d) - (g_ps->m_d * 1.0f);
  g_d = g_ld;
  _Complex float v430 = g_i;
  g_ps->m_s = ((255 & -1) + g_ps->m_i);
  ssize_t v431 = -g_sz;
  g_ull = ({ uint64_t t_ = (g_st.bu8 + g_wc); t_ * 2; });
  g_bi12 = __builtin_bswap16(g_us);
  g_c16 = g_l / 7u;
  unsigned short v432 = UINT8_C(300);
  _BitInt(3) v433 = 4;
  unsigned long v434 = PTRDIFF_MIN;
  size_t v435 = g_ssz < 0 ? 0 : g_ssz;
  g_i = NAN;
  g_st.m_u = ({ _BitInt(128) t_ = INT16_MIN; t_; });
  g_ps->m_uc = (g_ld - g_ld);
  g_ssz = (({ char16_t t_ = g_u32; t_; }) <= ((g_i8 == g_st.bu3) + 256)) ^ (({ *g_puc; }) >= g_u32);
  unsigned _BitInt(65) v438 = 2048;
  g_st.bu16 ^= ((unsigned long long)(*g_pi));
  float v439 = SYS_HTONS(g_i);
  g_arr[-1 + 2] = ((int)(g_st.m_u));
  g_st.m_us = ((short)(g_sa[2].m_s));
  g_buf[g_i] /= (g_st.m_us ? (1 ? LONG_MAX : g_ssz) : (g_sa[2].m_s ? g_sa[g_sz].m_i : g_st.bs5));
  int16_t v440 = g_u32;
  g_c = g_i16 % g_i;
  g_st.m_uc = g_uc << g_b;
  g_i = 1e10;
  { uint32_t i = g_sz; while (i--) g_s = i * 2; }
  unsigned char v443 = g_i + sizeof(int);
  int8_t v444 = PTRDIFF_MIN;
  _Bool v445 = SYS_HTONS(g_u);
  wchar_t v446 = (g_u32 >> 16);
  unsigned _BitInt(200) v448 = (unsigned _BitInt(200))(({ enum Fix t_ = g_st.m_sz; t_; })) - g_st.m_l;
  char16_t v449 = g_wstr[0];
  g_fp_v((g_ll |= g_sa[1].bu8));
  unsigned char v451 = g_f + 0.5f;
  g_sz = __builtin_ctzll(g_ull | 1);
  g_eneg = g_b / g_uc;
  return;
}
__attribute__((unused)) static long long v461_fn(unsigned char x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static int8_t v483_fn(size_t x) { return x & 0xff; }
__attribute__((unused)) static unsigned char v488_fn(long x) { return x - '0'; }
__attribute__((unused)) static short v499_fn(char x) { return x & 0xff; }
int fn_2(void) {
  unsigned char v452 = 0 ? (g_sz ? (g_c ? g_wc : g_i8) : g_u) : (1 ? g_wc : (g_i ? g_u16 : g_u32));
  uint64_t v453 = g_sz / 2;
  g_i = true + 1;
  g_ps->in.arr[-1 + g_i] = (g_ul & CHAR_BIT);
  long v455 = UINT_MAX;
  int v456 = L'a' - 1;
  g_st.m_us = g_i16 ^ 0x7f;
  g_us = ({ unsigned _BitInt(65) t_ = ((++g_sc) - ((ptrdiff_t)(FIX_B))); (t_ & 0xff); });
  g_ps->m_uc = ((g_sc |= g_ps->m_sz) | (g_st.m_uc | g_ps->bu3));
  g_i8 = g_i16 << sizeof(int);
  unsigned _BitInt(200) v457 = (unsigned _BitInt(200))(__builtin_ctzll(g_ull | 1)) - (0xfff | 0x80000000);
  _Bool v458 = g_b + g_b;
  g_st.m_c = g_u16 << g_st.bu1;
  g_i = ({ long t_ = (g_ps->m_u & (g_st.bu3 & 0xfff)); t_ + 1; });
  g_ps->in.arr[g_uc] -= ((unsigned char)((g_st.m_s ^ g_sc)));
  g_i = ({ long long t_ = ({ long long t_ = (++g_uc); t_; }); (t_ & 0xff); });
  if (g_f != 0) g_i++;
  g_u16 = g_i16 / -256;
  g_ps->bu16 |= g_u;
  union Un v465 = { .l = ((-g_f) * (1.5 * g_ld)) };
  unsigned char v467 = offsetof(struct St, m_sz);
  int16_t v468 = (int16_t)(((double)((--2147483649.0)))) / __builtin_nanf("");
  g_ps->m_uc /= ((g_st.bu31 ? g_ps->m_f : g_d) * g_d);
  if (g_ps->m_f == g_i) g_i++;
  if (g_f == 0) g_i++;
  g_uc = g_b + 7;
  _BitInt(3) v474 = g_ubi65 >> 60;
  g_st.m_c = g_wc % g_c;
  ssize_t v475 = (g_u16 << 8 | g_u8);
  long double v476 = 1.0;
  for (uint32_t i = 10 - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  { ptrdiff_t i = g_i; while (i--) g_u = i; }
  int16_t v478 = (int16_t)(16777216.0) + __builtin_abs(sys_strlen(g_str));
  g_b++;
  char v480 = SIZE_MAX;
  ssize_t v481 = g_u64;
  { ssize_t i = g_l; while (i--) g_uc = i; }
  unsigned _BitInt(1) v482 = 3uwb;
  g_buf[g_sz] = g_ps->m_d;
  size_t v484 = g_ssz;
  unsigned _BitInt(1) v485 = (unsigned _BitInt(1))(g_ps->m_uc) + (g_buf[g_i] <<= __builtin_clz(g_st.m_s | 1));
  int v487 = g_f;
  float v489 = INT64_MAX;
  enum Neg v490 = g_ssz < 0 ? 0 : g_ssz;
  enum Neg v491 = -5;
  g_c16 = __builtin_constant_p(g_i);
  unsigned char v495 = g_bi12 + 1;
  uint16_t v496 = SYS_NUL;
  g_ps->cbv(g_ps->m_d);
  g_ps->in.arr[1] &= (g_st.m_u & (SHRT_MAX * sizeof(int)));
  for (uint32_t i = sys_strlen(g_str); i > 0; --i) g_us = i << 1;
  int64_t v497 = (g_u16 >> 8);
  int v498 = g_i;
  for (int i = g_len; i > 0; --i) g_s = i * 2;
  g_st.m_u = ({ (g_ps->m_c & 7); });
  g_u16 = g_u16 - g_st.bu31;
  return 0;
}
__attribute__((unused)) static enum Neg v508_fn(long x) { return x + 1; }
__attribute__((unused)) static size_t v514_fn(float x) { return x % 10; }
__attribute__((unused)) static int v525_fn(int x) { return x % 10; }
__attribute__((unused)) static char v526_fn(long x) { return x * 2; }
unsigned char fn_3(void) {
  { uint32_t i = 0; do { g_len = i + 1; } while (++i < g_u); }
  g_uc = g_b ? 255 : 256;
  struct St v501 = { .m_c = (SHRT_MAX ^ (1u << 31)), .m_uc = (-1 >> 1), .in = { .arr = { (g_ps->m_sz ? (0x7f ? *g_puc : g_us) : (g_u16 ? EOF : 0x80000000)), (g_ps->m_d * g_ps->in.arr[g_uc]) } }, .bu3 = (DBL_MAX - g_sa[g_i].m_uc) };
  g_eneg >>= ((unsigned long)(g_st.m_u));
  { ptrdiff_t i = g_sz; while (i--) g_u = i; }
  g_ps->bu3 = 255uwb;
  for (unsigned i = g_i - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  { uint32_t i = g_l; while (i--) g_u = i; }
  g_l = g_i8 >> 4;
  unsigned long long v506 = g_c ? (g_c ? (g_b ? 1u : g_s) : g_u) : (1 ? g_u8 : (g_i ? g_l : g_ul));
  g_s = __builtin_ctzll(g_ull | 1);
  g_u = g_bi12 >> 63;
  char32_t v507 = 0x10000;
  for (int i = g_ps->m_sz - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  g_st.bs12 = g_wc / g_c;
  int32_t v509 = g_ssz < 0 ? 0 : g_ssz;
  g_d -= __builtin_inff();
  g_st.bu1 = g_s << g_us;
  signed char v510 = EOF + g_i;
  uintptr_t v511 = (uintptr_t)((g_f + 65504.0)) / sys_fabsf(g_f);
  char v512 = WCHAR_MIN;
  uint64_t v513 = g_u;
  g_b = __builtin_bswap16(g_us);
  g_arr[-1 + 2] &= __builtin_popcount(FIX_A);
  double v515 = 2.0i;
  g_bi12 = __builtin_bswap32(g_u);
  g_ps->in.arr[1] *= '\xff';
  g_bi12 = ({ long long t_ = (g_s < g_pi[-1]); t_; });
  signed char v516 = L'\xff';
  { ptrdiff_t i = 10; while (i--) g_sz = i; }
  uint16_t v517 = (uint16_t)((g_sz == g_puc[g_i])) + (sizeof(int) / -4);
  for (short i = g_u; i > 0; --i) g_f += i;
  for (ptrdiff_t i = 0; i < g_i; i++) g_f += i;
  g_sa[g_i].m_uc ^= g_c;
  for (uint32_t i = 0; i < g_u; i++) g_ps->in.arr[i & 3] = i;
  g_i32 = (({ unsigned _BitInt(1) t_ = g_ps->m_sz; t_; }) != (g_ul <<= g_i64)) - ((&g_buf[8] - &g_buf[1]) < (g_u |= g_st.bu8));
  g_bi12 = (g_uc <= ((unsigned _BitInt(200))(g_sc))) | ((++g_st.bs5) < (g_st.m_us ? (g_uc ? SCHAR_MIN : 1) : (UINT8_C(300) ? offsetof(struct Big, tail) : g_uc)));
  int v518 = g_cf * g_d;
  char16_t v519 = g_u32;
  if (g_ps->m_f < 2147483647) g_i++;
  { size_t i = g_ps->m_sz; while (i--) g_ps->in.arr[i & 3] = i; }
  g_i = ({ uintptr_t t_ = 1.0f; t_; });
  int v522 = 'a';
  for (ptrdiff_t i = g_ps->m_sz - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  g_i8 = g_ubi65 % g_i;
  uint8_t v523 = EOF + g_i;
  (*g_fp_v)(((double)(0x1p-1074)));
  int v524 = sys_lo8(g_i);
  g_i = (INT8_MAX != u'x') + ((g_wc << g_uc) > ({ char16_t t_ = g_sc; t_; }));
  int v527 = g_pend - g_p1;
  g_i16 = ({ unsigned t_ = g_st.m_c; t_ * 2; });
  uint8_t v528 = 'a' + 200;
  (*g_fp_v)(g_fp_uc(-129));
  int16_t v529 = sys_bswap16(g_u);
  g_sa[g_sz].m_i = g_ps->m_f;
  uint32_t v530 = g_sz + g_i;
  return 0;
}
__attribute__((unused)) static short v555_fn(unsigned char x) { return (x > 0) ? x : -x; }
short fn_4(void) {
  uint16_t v531 = g_u % 256;
  long v532 = &g_buf[8] - &g_buf[0];
  g_bi12 = ({ _BitInt(3) t_ = (!(255) ? (UINT_MAX ? (g_ps->m_uc ? ((1 << 8) ? g_pi[-1] : U'\x10000') : (g_ps->m_u ? *g_pu : g_wc)) : g_l) : (__builtin_bswap32(g_st.bs1) ? g_u32 : (g_u8++))); t_ + 1; });
  g_st.bu31 *= g_st.bs1;
  wchar_t v533 = '\0';
  g_pi[-1] = __builtin_nanf("");
  g_uc = g_uc % g_u;
  g_st.bu31 = g_us ^ g_st.bw40;
  double v534 = ((g_ubi65 >> -1) + g_uc);
  *g_pi = ({ unsigned long long t_ = (CHAR_MAX >> 8); t_; });
  struct Pair v538 = { __builtin_expect(NEG_B, 0), { g_ps->m_f } };
  _BitInt(3) v541 = (_BitInt(3))(-((g_s << 0))) * ((double)((g_st.m_c = 0x7f)));
  ptrdiff_t v542 = (g_u16 >> 8);
  { ptrdiff_t i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < g_ps->m_sz); }
  if (g_d <= INT_MAX) g_i++;
  short v545 = SYS_MIN(g_i, g_sz);
  char16_t v546 = g_u16;
  if (g_f <= INT_MAX) g_i++;
  g_us = g_u16 % g_st.bu8;
  g_uc = ++g_st.m_i;
  int8_t v549 = SYS_HTONS(g_i);
  uint8_t v550 = 1 ? (g_sz ? (g_b ? g_e1 : g_u32) : -1) : (0 ? g_pd : (g_l < 0 ? g_wc : g_u));
  uint8_t v551 = offsetof(struct St, m_sz);
  g_uc = ++g_st.m_s;
  wchar_t v552 = '\xff';
  char32_t v553 = g_wc;
  char v554 = SYS_NUL;
  for (ptrdiff_t i = g_us; i > 0; --i) g_sz = i;
  char16_t v556 = L'x';
  uint8_t v557 = sizeof(struct Big);
  size_t v558 = g_i % 256;
  g_i = -0.5;
  long v561 = offsetof(struct St, m_sz);
  int v562 = g_ull;
  uintptr_t v563 = g_len;
  g_st.bu1++;
  wchar_t v564 = g_ssz < 0 ? 0 : g_ssz;
  g_uc = g_sc % g_uc;
  int v565 = -4wb;
  g_i = 3.0;
  unsigned v568 = UINT8_C(255);
  for (int i = sys_strlen(g_str) - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  uint64_t v569 = (uint64_t)((-((float)(0x80000000)))) * (-g_cd);
  g_s = g_ull >> sizeof(int);
  g_ll %= +((g_e1 += g_st.bs5));
  g_ps->bs5 = ({ (g_sa[g_i].m_uc | *g_ps16); });
  g_sa[g_i].m_uc ^= 0x100;
  g_i = g_f;
  g_uc = ++g_u16;
  g_c32 = g_s / -256;
  g_buf[g_i] = (g_ld - ((1 << 7) ? ((1u << 31) ? *g_pi : *g_puc) : (g_st.bu3 ? g_ps->bs5 : g_st.bs5)));
  enum Fix v574 = g_i;
  enum Neg v576 = g_l;
  unsigned long v577 = SYS_HI(g_u);
  g_ps->bu16 ^= (*g_puc |= (g_u32 % 16));
  g_sa[g_i].m_uc ^= ~g_uc;
  g_i = g_c16++;
  uint8_t v578 = 0 ? (1 ? (g_sz ? g_c16 : g_ll) : 255) : (1 ? g_ul : (g_c ? g_ssz : g_u));
  g_efs >>= (__builtin_constant_p(g_c) ^ g_str[g_sz]);
  return 0;
}
__attribute__((unused)) static unsigned v598_fn(int x) { return x ? 255 : 256; }
__attribute__((unused)) static _Bool v601_fn(long x) { return x ? 255 : 256; }
short fn_5(void) {
  vari(0, ((g_cd * 2) / !((g_st.m_c | g_ps->bu3))), ((({ int t_ = 255; t_ + 1; }) % 10) + ({ int t_ = (g_c16 / 256); t_ + 1; })));
  unsigned char v579 = offsetof(struct Big, tail);
  struct Pair v582 = { (128 / 10), { (((signed char)((g_c & *g_puc))) < (g_pp->in.v |= false)) } };
  g_ps->m_s /= (((-g_ps->m_f) / ((1u << 31) ^ g_ps->m_sz)) * g_ps->m_d);
  g_st.m_c >>= ~((*g_pu <<= __builtin_ctzll(g_pd | 1)));
  intptr_t v585 = (g_u32 >> 16);
  long long v587 = 256.0;
  signed char v588 = '0' + g_i % 10;
  g_i32 = ({ unsigned _BitInt(65) t_ = ((CHAR_MAX - ({ g_u; })) / 256); t_; });
  unsigned long v589 = sys_strlen(g_str);
  for (int i = g_l - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  enum Fs v590 = (enum Fs)(g_u) - (g_f / g_ps->m_f);
  g_uc = g_b ? 255 : 256;
  for (unsigned i = 0; i < 10; i++) g_buf[i] = i;
  size_t v593 = NEG_A;
  float v596 = 16777217.0;
  { ptrdiff_t i = g_ps->m_sz; while (i--) g_us = i << 1; }
  g_st.m_i = g_st.bw40 + g_st.bu3;
  { uint8_t i = g_ps->m_sz; while (i--) g_sz = i; }
  if (g_d > 16777216) g_i++;
  g_ps->cbv(*g_ps16);
  vari(0, ((({ int t_ = 255uwb; t_ + 1; }) % 10) >> 24), (g_sa[g_sz].m_i <<= (g_i64 & ((int)(g_c16)))));
  unsigned long long v602 = (unsigned long long)(((g_pi - g_arr) + (rf_uc(g_c) ? (g_c ? __builtin_ffsll(FIX_B) : g_st.m_s) : (7 ? g_u16 : (g_ul == g_ps->bu16))))) - ~(-1);
  g_st.m_u = g_wc << g_sc;
  g_i16 = g_st.bs12 & g_st.bu16;
  long v603 = sizeof(struct Big);
  for (long i = g_sz - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  g_ssz = ((g_pi - g_arr) == g_ps->in.arr[1]) & (g_sa[2].m_s > ((((++g_uc) < -32769) + 8) < g_ps->m_sz));
  g_c16 = g_b / g_uc;
  g_c %= ({ int t_ = g_st.bu16; t_; });
  unsigned long long v604 = g_i ? (g_i ? (g_b ? g_ul : g_i) : g_ssz) : (g_b ? g_uc : (g_l < 0 ? g_b : g_c32));
  *g_pu -= INFINITY;
  union Un v608 = { .f = E1_B };
  (*g_fp_v)((((g_u16 ? (INT8_MIN ? UINT16_MAX : _Alignof(long double)) : (g_st.bu8 ? g_ps->m_i : g_efix)) ? (__builtin_bswap32(g_sa[g_i].m_uc) ? (g_e1 * E1_B) : (g_st.bu8 >> 31)) : (sys_getc() ? -1 : g_l)) ? ((1wb ^ g_sa[1].bu8) ? (1u << 31) : (g_ps->in.arr[-1 + g_i] <<= g_fp_uc(g_ul))) : (({ char t_ = g_sz; t_; }) ? (({ int t_ = g_ps->bs5; t_ + 1; }) ^ (~0 + sizeof(struct Big))) : ~0u)));
  g_ps->m_c = ((++g_s) ? (__builtin_floor(g_ps->m_f) - (g_ld * 0x1.000002p0)) : ((long double)((-g_f))));
  unsigned v610 = sizeof(struct Big);
  g_d = g_ll;
  g_i = NAN;
  int v615 = CHAR_MAX;
  unsigned char v616 = sizeof(struct Big);
  uint32_t v617 = (g_p1 - g_p2) / 2;
  g_i = 1.5;
  short v620 = (short)(((double)((1 << 8)))) + g_wstr[g_i];
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] % 2;
  g_ps->m_sz |= offsetof(struct Big, tail);
  uint8_t v621 = (g_u64 & 0xffffffffu);
  g_f = g_f + 1;
  g_i = g_s++;
  g_ll = g_i32 >> (g_u & 31);
  unsigned char v624 = g_ull;
  g_ul = g_bi12 << 31;
  g_ps->in.arr[g_uc] >>= g_c16;
  for (unsigned char i = 0; i < g_ps->m_sz; i++) g_us = i << 1;
  int16_t v625 = sizeof(struct Big) * 1000;
  short v627 = 0.0;
  g_u32 = g_eneg << 1;
  g_buf[g_sz] ^= (-128 ^ (g_eneg |= (--g_c)));
  g_st.m_c = (g_d + (((unsigned long long)(g_u)) ? (((1 << 15) - g_i32) ? ((1u << 31) ? (g_st.m_l ? SCHAR_MIN : g_ubi65) : (g_st.bu31 ? g_ps->m_uc : g_st.bu8)) : g_ps->in.arr[1]) : ((g_ps->in.arr[g_uc] != SHRT_MAX) ? (sizeof(int) << g_i) : ({ g_st.bu16; }))));
  return 0;
}
__attribute__((unused)) static char v630_fn(int x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static unsigned v632_fn(double x) { return x * 2; }
__attribute__((unused)) static int v634_fn(size_t x) { return x % 10; }
__attribute__((unused)) static char v643_fn(double x) { return x % 10; }
int fn_6(void) {
  short v628 = EOF;
  uint64_t v629 = (uint64_t)(0xffffffffffffffff) * (((double)(g_f)) / g_f);
  --g_st.bs12;
  uint16_t v631 = true;
  g_st.m_u = g_st.bu8 % g_st.bs12;
  g_st.bs5 = g_sc ^ 255;
  char v633 = offsetof(struct St, m_sz);
  g_uc = ({ char16_t t_ = ((-1u << g_i) / sizeof(int)); t_ + 1; });
  g_u8 = g_b * g_i;
  g_ps->in.arr[1] = (g_c++);
  g_i = g_u8++;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  g_st.m_i = ((int32_t)((g_st.bs5++)));
  { size_t i = 0; do { g_sz = i; } while (++i < g_us); }
  short v636 = UINT8_C(255);
  uint16_t v637 = 1 ? (g_b ? ((g_u > 3) ? g_c16 : 1u) : g_us) : (g_l < 0 ? g_c16 : (g_sz ? g_bi12 : g_wc));
  vari(0, g_cf, ((65536 & g_arr[-1 + 2]) ? (__builtin_choose_expr(1, g_st.m_i, 0) ? (g_pi[-1] / 2) : (g_bi12 &= (1 << 7))) : (+(g_uc) ? 8 : (1L ^ g_efs))));
  g_f = g_d;
  take_b(((g_arr[-1 + 2] <= g_s) != ({ int t_ = UINT64_MAX; t_ + 1; })));
  ssize_t v640 = (g_u8 << 8);
  ptrdiff_t v641 = g_i * g_sz;
  enum E1 v642 = g_len - sizeof(int);
  _Bool v644 = SYS_HTONS(g_i);
  uint16_t v645 = 0 ? ((g_u > 3) ? (g_b ? g_u64 : g_pd) : g_ssz) : (g_sz ? g_ull : (g_i ? g_i64 : g_c32));
  g_efix = (__builtin_abs((g_sa[g_i].m_uc &= *g_ps16)) <= ((g_pp->in.v ? (g_st.bu8 ? g_b : E1_B) : (g_ps->m_uc ? g_st.bu16 : 128)) >> 33)) & (!((g_st.bu3 + (1ULL << 40))) >= ((g_pd ^ g_uc) | INT16_C(-1)));
  unsigned v646 = sizeof(struct Big);
  g_i -= (--g_u16);
  g_uc = g_b ? 255 : 256;
  long v648 = (long)(g_st.bu3) * __builtin_abs(g_ps->bu3);
  g_sa[g_sz].m_i *= (g_st.bu31 &= g_st.bw40);
  g_us = g_c32 << 63;
  if (g_d < g_i) g_i++;
  g_u = (g_us <= (--g_u16)) ^ (g_ps->m_c != sizeof(int));
  g_pd *= ((int)sizeof(g_ull) - (SCHAR_MIN ? (128 ? g_st.m_s : UINT64_MAX) : (g_st.bs12 ? g_pd : NEG_B)));
  g_ps->cbv((g_sz = ~(g_c32)));
  signed char v651 = SYS_MAX(g_i, 255);
  struct St v652 = { .m_c = g_ps->bs5, .m_uc = g_ul, .in = { .arr = { (g_ps->m_f + 2147483647.0), ({ int t_ = (g_sa[g_i].m_uc - g_sa[g_i].m_uc); t_ + 1; }) } }, .bu3 = g_st.bu31 };
  g_i64 |= 0;
  float v657 = sizeof g_buf;
  g_uc <<= ((_BitInt(12))(({ unsigned _BitInt(1) t_ = g_ps->m_i; t_; })));
  g_u = g_bi12 % 2;
  g_i = g_d;
  int v661 = sizeof g_arr / sizeof g_arr[0];
  g_efs = ({ char32_t t_ = __builtin_bswap16(g_efs); t_ + 1; });
  *g_pu = g_f;
  double v662 = (_Complex float)1.5;
  signed char v663 = '\0';
  g_st.bu3++;
  { uint8_t i = g_i; while (i--) g_sz = i; }
  for (unsigned i = g_us; i > 0; --i) g_c = g_str[i];
  g_i = g_i8++;
  g_i = true + INT_MAX;
  uintptr_t v665 = (uintptr_t)((((++g_i8) < ((unsigned short)(g_c16))) * g_c32)) + g_ps->m_f;
  g_st.m_u = g_st.bu3 % g_s;
  g_f = g_f * 2.0;
  g_i16 = ({ uintptr_t t_ = ((g_ps->m_f / 1e-50) + g_f); t_; });
  return 0;
}
__attribute__((unused)) static _Bool v673_fn(size_t x) { return x; }
__attribute__((unused)) static size_t v676_fn(long x) { return x % 10; }
__attribute__((unused)) static size_t v680_fn(float x) { return 1.5; }
__attribute__((unused)) static _Bool v681_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static enum Neg v699_fn(int64_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned v701_fn(float x) { return -1; }
unsigned char fn_7(void) {
  g_ps->in.arr[-1 + g_i] = (g_st.bs1--);
  float v668 = g_d;
  for (unsigned char i = 0; i < g_l; i++) g_us = i << 1;
  g_i = NAN;
  unsigned _BitInt(65) v671 = -1;
  char v672 = INT_MIN;
  unsigned v674 = UINT16_MAX;
  int v675 = 2047wb;
  _BitInt(12) v677 = 2048;
  g_b++;
  unsigned v679 = UINT_MAX;
  g_ps->bs5 = (-g_cd);
  g_efs ^= (+(65535) / 3);
  g_fp_v(((g_c + g_st.m_s) % 7));
  g_ll /= ((g_ps->m_d + 255u) + 300);
  g_ps->bs5 = (-g_ld);
  _Bool v682 = 1.0;
  g_i = INFINITY;
  enum Neg v685 = g_uc;
  int v689 = g_c16;
  g_s = g_b / 1;
  g_st.bs5 &= 0x1ff;
  int16_t v691 = g_i64;
  g_ps->m_u = (g_ubi65 << 3);
  int8_t v692 = (g_u16 << 8 | g_u8);
  _Complex double v693 = (_Complex float)1.5;
  g_c16 = g_us >> 7;
  long v694 = sys_strlen(g_str);
  { short i = g_l; while (i--) g_sz = i; }
  unsigned v695 = (unsigned)(-((4294967296 ? (true ? g_sa[g_sz].m_i : g_i) : (1000 ? 32768 : g_ps->in.arr[g_uc])))) - 1;
  uint64_t v697 = g_d * 100;
  _BitInt(128) v698 = (_BitInt(128))(g_bi12) + ((enum Fs)(g_st.bs5));
  g_sc = (g_st.m_uc != (g_s++)) * (g_st.bu8 > ((g_str[g_sz] <= (0x1ff << 3)) | 256));
  g_sa[g_sz].m_i &= ((g_us + 65536) / 16);
  for (long i = g_ps->m_sz - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  g_b++;
  g_ps->m_uc = (g_uc ? ((UINT_MAX ^ g_sc) ? -32769 : (1u >= g_i32)) : ((g_ps->m_c < g_uc) ? g_efs : (g_puc[g_i] + INT_MAX)));
  g_wc = g_c << (g_u & 31);
  g_sz = __builtin_strlen(g_str);
  _Bool v702 = g_cf * g_d;
  g_ps->bu16 |= MASK8;
  g_us = g_st.bu16 ^ g_uc;
  g_u = ({ int32_t t_ = __imag__ g_cf; t_ * 2; });
  g_i8 = g_ps->m_c--;
  size_t v703 = UINT8_C(255);
  uintptr_t v704 = (g_p1 - g_p2);
  g_u8 = g_u16 << g_wc;
  long double v705 = (0x1p128 / (g_st.bu1++));
  wchar_t v707 = g_len - sizeof(int);
  g_uc = ++g_c16;
  float v708 = SYS_ABS(-300);
  int32_t v709 = (g_u32 & 0xffff);
  enum E1 v710 = g_sz * 2;
  _Bool v711 = !g_i;
  return 0;
}
__attribute__((unused)) static uint16_t v712_fn(unsigned char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static uint16_t v732_fn(long x) { return x >> 8; }
int fn_8(void) {
  long v713 = sizeof(struct Big) * 1000;
  g_ssz = ({ size_t t_ = (-(g_st.bw40) - g_pd); (t_ & 0xff); });
  g_s = g_b << g_b;
  unsigned _BitInt(65) v715 = -4wb;
  g_sz *= ((g_sc ? -INFINITY : 1e308) + g_f);
  int v716 = CHAR_MAX;
  g_ps->in.arr[1] = -128;
  char v717 = EOF + g_i;
  g_sz = ((--g_st.bs5) != g_sa[g_i].m_uc) | ((((g_st.bu31 = g_efix) != g_st.bu3) - 256) >= sys_bswap16((E1_A + g_u)));
  long long v718 = (long long)(((wchar_t)(({ unsigned long long t_ = 1L; t_; })))) * ((2147483648.0 + g_f) * g_ld);
  g_s = __builtin_bswap32(g_u);
  signed char v719 = 'ab';
  g_ps->m_u &= (({ int t_ = g_c16; t_ + 1; }) & g_l);
  g_st.m_c += __builtin_abs(100);
  g_u32 = g_c16 / g_u;
  char32_t v720 = L'x';
  g_ps->bu3 *= ({ unsigned long long t_ = ({ INT8_MIN; }); t_; });
  g_ll &= ({ unsigned long long t_ = ((1u << 31) > g_ps->bu16); t_; });
  g_sc = g_c32 / 0x10000;
  short v721 = g_wc + 1;
  g_wc *= (--g_st.bu16);
  g_ps->m_u = g_b;
  (*g_fp_v)(1.5);
  uint16_t v722 = g_u8;
  unsigned _BitInt(200) v723 = g_ubi65 >> 60;
  union Un v727 = { .f = ((g_ps->m_u / g_i) != g_st.bu3) };
  g_sa[g_i].m_uc = ((g_st.m_uc ^ g_st.m_l) >> 15);
  uintptr_t v729 = g_sz;
  int64_t v730 = (int64_t)(FIX_B) + !(g_ul);
  g_i = true + g_b;
  char v733 = sizeof g_arr / sizeof g_arr[0];
  g_pp->in.v |= __builtin_bswap16((++g_uc));
  int8_t v734 = SYS_HI(g_u);
  _BitInt(12) v735 = -1;
  g_ps->m_uc = g_cf;
  if (g_f <= 0x7fffffff) g_i++;
  long v738 = (char *)g_ps - (char *)g_sa;
  _Bool v740 = 1e10;
  g_sa[g_sz].m_i = sys_strlen(g_str);
  unsigned char v741 = (unsigned char)(!(g_st.bu8)) * (INT8_MAX + ((1 << 8) / 7));
  take_f(__builtin_abs(-(g_sa[1].bu8)));
  g_st.m_us = g_st.bu8 % g_i8;
  for (ptrdiff_t i = sizeof g_buf; i > 0; --i) g_f += i;
  g_u8 = g_st.m_sz--;
  --g_st.bw40;
  int v743[] = { __builtin_floor((g_eneg ? g_ps->m_d : g_ld)), UINT32_C(1), [3] = (__builtin_nanf("") + (g_d + 0x1p24)) };
  if (g_ps->m_f > g_ll) g_i++;
  g_i = g_d;
  _Complex float v751 = g_i;
  signed char v752 = PTRDIFF_MIN;
  for (uint32_t i = 0; i < g_i; i++) g_sz = i;
  _BitInt(128) v753 = g_bi12 + 1;
  g_uc = ({ unsigned char t_ = __builtin_popcount(__builtin_labs(g_b)); t_ + 1; });
  int64_t v754 = g_l;
  unsigned _BitInt(65) v755 = 4;
  g_st.bu3 = g_st.bu8 ^ g_st.bu8;
  int v756 = g_p1 - g_p2;
  unsigned long long v757 = UINT_MAX;
  return 0;
}
__attribute__((unused)) static char v761_fn(long x) { return x; }
__attribute__((unused)) static size_t v771_fn(size_t x) { return x - '0'; }
__attribute__((unused)) static short v773_fn(unsigned char x) { if (x) return x; return 0; }
__attribute__((unused)) static int v779_fn(unsigned char x) { return x & 0xff; }
__attribute__((unused)) static _Bool v782_fn(int x) { return x & 0xff; }
__attribute__((unused)) static size_t v791_fn(int x) { return x - '0'; }
__attribute__((unused)) static int8_t v793_fn(double x) { return -1; }
void fn_9(void) {
  unsigned long v758 = g_c == EOF;
  g_ps->m_f = g_f * 2.0;
  --g_ps->m_s;
  long double v762 = 1e10;
  intptr_t v764 = g_i64;
  for (long i = sizeof g_buf - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  *g_pu = (g_st.m_l = g_bi12);
  ptrdiff_t v765 = (g_u16 << 8 | g_u8);
  g_i = g_u32 << 40;
  g_c16 = g_c16 / 4;
  g_st.m_s *= __builtin_ffsll(-(g_st.bs12));
  g_ps->cbv(((double)((*g_pi != g_st.m_s))));
  g_b -= 2;
  int32_t v767 = g_u64;
  size_t v768 = (size_t)(__builtin_huge_val()) / g_bi12;
  long double v769 = 65504.0;
  g_i16 = g_u64 / g_i;
  char v772 = u'a' + 1;
  g_ps->in.arr[-1 + g_i] &= ({ long t_ = (g_ps->m_i <= INT16_MIN); t_; });
  g_ps->m_uc = ((UINT_MAX ? (g_i16 ? g_st.m_u : g_i32) : (g_st.m_s ? g_s : *g_pu)) / g_i);
  unsigned _BitInt(1) v774 = 2047wb;
  char v775 = g_wc + 1;
  g_d = g_ll;
  g_sa[g_i].m_uc ^= 0xff;
  for (unsigned i = g_ps->m_sz; i > 0; --i) g_sz = i;
  uint16_t v778 = (g_p1 - g_p2);
  char v780 = (char)((g_u16 != ((int8_t)(g_u8)))) + g_d;
  uint16_t v781 = sys_lo8(g_i);
  g_sa[g_i].m_uc = ({ __builtin_bswap64(0b1111); });
  (*g_fp_v)(({ char16_t t_ = g_ps->m_sz; t_; }));
  g_wc = __builtin_bswap32(g_u);
  g_ps->cbv((g_us != __builtin_bswap16(g_st.bs5)));
  g_u32 = g_eneg << 15;
  vari(0, (((UINT64_MAX < g_bi12) + 1) >> 0), (((unsigned short)(g_eneg)) - *g_puc));
  g_ps->in.arr[g_uc] = UINT8_C(255);
  g_i = __builtin_bswap32(g_u);
  if (g_d < INT_MAX) g_i++;
  g_i = g_d;
  ssize_t v787 = sys_lo8(g_i);
  unsigned long v788 = SYS_MAX(g_i, 255);
  g_f = g_ld;
  g_ps->m_uc <<= (--g_sc);
  g_wc = ({ ptrdiff_t t_ = (((float)(g_ps->bu16)) - (1.0L + g_f)); (t_ & 0xff); });
  g_st.m_us = 0x1.fffffep127;
  take_u(((float)((UINT8_C(255) * g_i16))));
  g_sa[g_i].m_uc = ({ enum Fs t_ = (1L + g_ps->in.arr[1]); t_; });
  g_ps->bu16 |= (uint16_t)g_u;
  g_uc = ({ ssize_t t_ = (((double)(0.5)) / 0.1L); t_ + 1; });
  g_st.bs12 %= ((g_st.m_uc ? (g_ps->bu16 ? SYS_NUL : g_pd) : (g_sa[1].bu8 ? UINT8_C(300) : g_ul)) | PTRDIFF_MAX);
  for (unsigned i = 0; i < g_us; i++) g_s = i * 2;
  g_st.m_u = ((((64 != (1 << 15)) + 8) >= (300 >> 16)) + g_bi12);
  _BitInt(12) v792 = (_BitInt(12))(__builtin_nanf("")) + (g_pd += ~(g_c16));
  uint32_t v794 = (g_p1 - g_p2) / 2;
  return;
}
__attribute__((unused)) static float v799_fn(unsigned x) { return 300; }
__attribute__((unused)) static short v800_fn(double x) { return x % 10; }
__attribute__((unused)) static enum Neg v802_fn(float x) { return x + 1; }
__attribute__((unused)) static long long v803_fn(size_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static float v813_fn(unsigned x) { return x + 1; }
__attribute__((unused)) static uint16_t v821_fn(double x) { return 1.5; }
__attribute__((unused)) static int8_t v823_fn(char x) { return 300; }
__attribute__((unused)) static int v827_fn(size_t x) { if (x) return x; return 0; }
__attribute__((unused)) static char v828_fn(int x) { return x ? 255 : 256; }
__attribute__((unused)) static int8_t v831_fn(double x) { return x + 1; }
short fn_10(void) {
  g_c = g_sc * g_wc;
  g_uc = ++g_st.bs1;
  for (unsigned char i = g_len - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  { size_t i = g_len; while (i--) g_arr[i % 10] = g_sz - i; }
  for (size_t i = g_i; i > 0; --i) g_f += i;
  g_us = g_c >> g_us;
  unsigned char v795 = &g_buf[8] - &g_buf[0];
  g_ps->m_u = ((g_d - g_f) + ((g_sz <<= 4294967296) ? __builtin_sqrtf(g_ps->m_f) : ((-1u > g_sc) << 256)));
  unsigned v796 = SIZE_MAX;
  g_sa[g_i].m_uc ^= 0xff;
  signed char v797 = INT_MAX;
  ptrdiff_t v798 = INT64_MAX;
  for (unsigned i = g_ps->m_sz; i > 0; --i) g_i += i;
  g_st.m_i = g_st.bw40 + g_i16;
  g_pp->in.v = g_ssz;
  g_e1 %= ("abc"[g_i]);
  g_st.bs5 <<= g_pi[-1];
  g_buf[g_i] >>= g_ps->m_c;
  short v801 = (short)(g_cf) + ({ signed char t_ = ((g_i32 + g_buf[g_sz]) + (g_i + ~0u)); t_; });
  g_c = ({ unsigned char t_ = (rf_s16(+(UCHAR_MAX)) << g_st.bu3); (t_ & 0xff); });
  uint8_t v804 = g_len - sizeof(int);
  struct St v805 = { .m_c = g_ps->cb('\x80'), .m_uc = g_ps->in.arr[-1 + g_i], .in = { .arr = { 1e-50, (((g_st.m_s == g_st.m_uc) << 33) + g_c32) } }, .bu3 = ((_Bool)((g_st.m_u <<= 127))) };
  unsigned _BitInt(200) v810 = g_bi12 + 1;
  g_st.m_sz += (g_st.bs5++);
  g_c16 = g_st.bu3 % g_i16;
  intptr_t v811 = (intptr_t)(((double)(+(-(8))))) * __builtin_clz(({ int t_ = g_ps->in.arr[g_uc]; t_ + 1; }) | 1);
  g_i8 = g_uc & g_uc;
  g_i32 = g_u64 >> 31;
  _Bool v812 = g_cd * 2;
  if (g_f >= g_ll) g_i++;
  struct St v816 = { .m_c = g_u64, .m_uc = _Alignof(long double), .in = { .arr = { 0x1p-1074, ((SYS_NUL ? ((++g_st.bu31) ? (g_i = g_st.m_s) : -(g_ll)) : ((g_st.bw40++) ? g_ull : (g_pi - g_arr))) * (U'\x10000' * (0x80000000 ? (g_buf[g_i] ? g_i8 : ~0u) : (INT16_MIN ? (-1 >> 1) : 4294967296)))) } }, .bu3 = ((g_pp->in.v ? (({ char t_ = g_sa[1].bu8; t_; }) ? (g_st.m_u - g_ps->bu3) : ~(g_ul)) : ((g_c32 |= g_ps->m_i) ? ((g_ps->in.arr[g_uc] == INT16_MIN) | 255) : g_st.bu8)) ? (~0u ? g_ull : (-128 % 7)) : (({ (g_st.bu16 > 0b1111); }) ? *g_pi : ((g_c32 * INT8_MIN) ? (sys_getc() ? (g_i ^ -1wb) : ((uint8_t)(*g_ps16))) : (g_st.bu31 ? g_ll : g_st.m_i)))) };
  g_ull = g_c16 << -1;
  int16_t v822 = UINT8_C(300);
  for (size_t i = g_us - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  unsigned long v824 = (unsigned long)(INT_MAX) + (-(sizeof(g_arr) - g_pp->in.v) ^ g_st.m_uc);
  g_efs = g_efs % 257;
  g_st.m_u = g_st.bw40 >> g_st.bu8;
  g_i = true + 1;
  _BitInt(3) v826 = -1;
  g_i16 = g_st.bu16 | g_uc;
  g_i = 2.5f;
  g_ul = ({ uint16_t t_ = (&g_buf[8] - &g_buf[1]); t_; });
  g_c32 = ((FIX_A <= (g_ps->cb(g_pp->in.v) ? ((255uwb ? (g_st.m_c ? E1_A : FIX_B) : (0xffffffffffffffff ? g_st.m_uc : POS_C)) ? (g_st.bu1--) : '\0') : (((UINT16_MAX < *g_ps16) - 2) ? __builtin_clrsb(g_arr[-1 + 2]) : ((g_uc == offsetof(struct St, m_l)) << 2)))) >= (g_st.m_uc &= (g_st.bu3 |= (g_sa[1].bu8 > NEG_B)))) << ((g_puc[g_i] |= (__builtin_labs(INT_MAX) ? ((-1 >> 1) ? (--g_c16) : ((g_st.bu16 < UCHAR_MAX) + 8)) : ((*g_ps16 << 3) ? g_st.m_i : g_ps->in.arr[-1 + g_i]))) < g_st.m_i);
  size_t v832 = (size_t)(__builtin_fabs((HUGE_VALF + 0.1f))) + g_ps->in.arr[g_uc];
  g_pp->in.v = 0x1.000002p0;
  g_st.m_u = g_b << 0x7f;
  g_u8 = (((((g_uc--) * g_sa[g_i].m_uc) != ((((sizeof g_buf != g_l) - g_u8) >= ((char)(2))) - g_ssz)) - 2) > (1ULL << 40)) << (((g_ul * g_sa[g_sz].m_i) + ((g_puc[g_i] % -4) + (int)sizeof(FS_N))) >= -(~((g_st.bs5 ? (256 ? FIX_A : UINT_MAX) : ((1 << 7) ? g_u8 : sizeof(struct Big))))));
  int8_t v833 = sys_tolower(g_c);
  if (g_ps->m_f < 1e10) g_i++;
  g_i8 = g_b * 255;
  return 0;
}
__attribute__((unused)) static unsigned v839_fn(char x) { return x >> 8; }
__attribute__((unused)) static int v844_fn(int64_t x) { return 300; }
__attribute__((unused)) static unsigned char v845_fn(int x) { return 1.5; }
__attribute__((unused)) static unsigned char v853_fn(char x) { return x; }
__attribute__((unused)) static short v854_fn(unsigned char x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static unsigned v884_fn(float x) { return x % 10; }
short fn_11(void) {
  char32_t v837 = L'x';
  enum Fs v838 = (enum Fs)(g_cd) - g_ps->m_f;
  g_sa[1].bu8 += ((~(g_st.bw40) > (g_st.bu8 * UINT_MAX)) ^ 64);
  g_fp_v(g_ubi65);
  g_i = g_st.bs5++;
  char32_t v840 = g_wstr[0];
  g_c32 = ({ int32_t t_ = SHRT_MAX; t_ + 1; });
  double v841 = g_d;
  g_c = g_b + 0x7f;
  uint8_t v842 = g_c ? (g_l < 0 ? (g_b ? g_c32 : g_i16) : g_l) : (g_sz ? g_efix : (0 ? g_us : g_efix));
  int8_t v843 = (g_u > 3) ? (g_b ? (1 ? -129 : g_i8) : g_us) : (g_i ? g_i8 : (g_i ? g_s : g_b));
  g_u32 = ({ _BitInt(12) t_ = ((__builtin_constant_p(*g_pu) ? (sizeof(int) ? ({ int t_ = NEG_A; t_ + 1; }) : (g_i8 |= g_i)) : ((g_sa[g_sz].m_i ? (UINT8_C(255) ? -1u : g_ps->m_c) : (CHAR_BIT ? g_ubi65 : g_st.bs1)) ? (*g_puc ? (g_b ? 2 : 32767) : (g_st.m_c ? INT16_C(-1) : sizeof(g_arr) / sizeof(g_arr[0]))) : __builtin_abs(g_ps->m_uc))) * g_u); t_ + 1; });
  g_c32 &= ((((int)sizeof(g_l) == (g_s--)) << 8) << g_st.bu3);
  g_st.m_l = (~(g_b) ? ((-(g_ll) << (g_u & 7)) ? sys_tolower(g_c) : (g_arr[-1 + 2] % 0x1000000)) : (((-32769 / 2) % g_sz) ? ((g_sa[g_sz].m_i += g_st.bw40) + g_ps->m_c) : 1wb));
  g_c32 = ({ unsigned _BitInt(65) t_ = 0xffff; t_ + 1; });
  uint8_t v846 = g_i % 256;
  double v847 = (g_st.m_us = ((unsigned _BitInt(1))(g_st.m_l)));
  unsigned char v849 = SYS_MAX(g_i, 255);
  _Complex double v850 = 0 ? (g_c ? ((g_u > 3) ? g_ull : g_c) : -129) : (g_i ? 0 : (0 ? g_pd : g_u64));
  { int i = g_sz; while (i--) g_c = g_str[i]; }
  g_u = g_u32 << -1;
  g_fp_v((__builtin_sqrtf((-2147483647.0)) + ((g_c + 255uwb) / sizeof(int))));
  for (ptrdiff_t i = 0; i < 10; i++) g_arr[i % 10] = g_sz - i;
  g_i8 = g_st.bw40 / 4;
  g_puc[g_i] %= (--g_st.bu1);
  if (g_f == 0x7fffffff) g_i++;
  g_efs %= UINT64_MAX;
  g_ps->m_f = g_d * 2;
  unsigned long v857 = INT64_MAX;
  float v858 = 1ULL;
  g_ssz = g_c16 << sizeof(int);
  if (g_ps->m_f < UINT64_MAX) g_i++;
  _Complex float v862 = g_cf * g_d;
  short v863 = (char *)g_ps - (char *)g_sa;
  enum Neg v864 = (g_u > 3) ? (1 ? (g_c ? UINT_MAX : g_l) : g_bi12) : (g_l < 0 ? g_sc : (1 ? g_pd : -1));
  _Bool v865 = '\377';
  g_i8 = g_i16--;
  unsigned char v866 = sizeof g_arr / sizeof g_arr[0];
  char16_t v867 = -1;
  float v868 = 65536;
  { unsigned char i = 0; do { g_sz = i; } while (++i < g_u); }
  ssize_t v870 = (g_u64 & 0xffffffffu);
  if (g_d <= 0x7fffffff) g_i++;
  short v874 = g_f + 0.5f;
  _BitInt(3) v875 = 3uwb;
  struct Pair v878 = { -(+((g_st.m_uc = g_ps->bu3))), { g_wc } };
  long long v881 = WCHAR_MAX;
  _Bool v882 = g_d;
  ssize_t v883 = SYS_MIN(g_i, g_sz);
  g_ps->m_uc = (INT_MAX / (g_i | 1));
  g_ps->in.arr[1] = ((g_st.m_u <= __builtin_choose_expr(1, UCHAR_MAX, 0)) + 3);
  g_bi12 = ((g_i16 * (__builtin_clz(g_st.bu16 | 1) ^ (--g_st.bs12))) > ((g_ps->m_sz <= g_i8) << 1)) * ((g_st.m_i >= (((g_uc < USHRT_MAX) + 3) % 10)) >= ({ (*g_fp_s)((g_pi[-1] ^ 0x80000000)); }));
  g_pd = ((g_ps->m_sz >> 16) < g_wc) + (g_ps->bs5 != ({ int t_ = (((LLONG_MIN != g_us) | 256) >= g_st.m_sz); t_ + 1; }));
  g_buf[g_sz] = (0xffffffff * (~(g_buf[g_sz]) % sizeof(int)));
  return 0;
}
__attribute__((unused)) static long long v890_fn(unsigned x) { return x; }
__attribute__((unused)) static long long v893_fn(char x) { if (x) return x; return 0; }
__attribute__((unused)) static uint16_t v909_fn(char x) { if (x) return x; return 0; }
__attribute__((unused)) static int8_t v929_fn(char x) { return x + 1; }
__attribute__((unused)) static float v933_fn(long x) { return x ? 255 : 256; }
__attribute__((unused)) static float v934_fn(int64_t x) { return x; }
void fn_12(void) {
  g_u16 = g_c | g_u16;
  char16_t v885 = 0x10000;
  int16_t v886 = (g_u64 >> 32);
  g_ps->in.arr[-1 + g_i] = ((g_ps->bu3 | ((1u << 31) != g_sa[g_sz].m_i)) ? g_cf : (((g_ull < -1u) * g_ul) ^ +(0xffff)));
  g_ps->m_uc = UINT16_MAX;
  int16_t v887 = sys_strlen(g_str);
  unsigned v888 = (unsigned)((g_buf[g_sz] = UINT8_C(255))) - ((((g_u64 >> g_st.bu3) > g_pp->in.v) << 2) ? (({ int t_ = (*g_pi ? ((-1 >> 1) ? INT8_MIN : 32768) : (0xfff ? g_st.bu3 : g_st.bu1)); t_ + 1; }) ? ((g_st.bu3--) >> g_uc) : (g_ps->m_s |= ({ int t_ = (1 << 8); t_ + 1; }))) : (2 ? sizeof(int) : ((__builtin_expect(UINT8_C(300), 0) > g_wc) * 255)));
  g_us = ({ unsigned t_ = (__builtin_clz(g_us | 1) ? (((g_st.m_sz &= g_sa[g_sz].m_i) + (INT32_MAX % 3)) ? ({ 32768; }) : __builtin_choose_expr(1, __builtin_clrsb(128), 0)) : (g_eneg ? (__builtin_constant_p(UINT_MAX) <= g_st.bw40) : __builtin_bswap64(0x80000000))); (t_ & 0xff); });
  g_i = true + INT_MAX;
  g_pd = ((((g_pi - g_arr) | (--g_b)) * ({ NEG_A; })) == (((g_st.m_i <= LLONG_MIN) >> 1) ^ g_st.m_l)) << (({ ((_BitInt(128))(((enum Neg)(g_sz)))); }) == ((g_u / g_uc) + ((g_st.bu3 / 16) << 16)));
  long long v892 = g_d * 100;
  unsigned v895 = g_eneg;
  struct Pair v900 = { g_ld, { g_i64 } };
  unsigned long v903 = SYS_HI(g_u);
  ptrdiff_t v904 = (g_p1 - g_p2) / 2;
  _Bool v905 = g_i;
  int32_t v906 = SYS_ABS(g_i);
  g_i = 1.5;
  { size_t i = g_sz; while (i--) g_buf[i] = i; }
  g_i16 = g_pd << 24;
  g_st.m_i = ((++g_c) / (g_i | 1));
  uint32_t v910 = (uint32_t)(((g_eneg != g_ps->bs5) | g_b)) / (((UINT32_MAX >> 15) ? ((g_st.bs1 > 32767) ? (g_ssz * *g_pi) : (g_ubi65 ? (0xffff ? *g_pi : (1 << 8)) : (INT16_C(-1) ? g_st.bu8 : LONG_MAX))) : (((g_ps->m_uc != g_sa[1].bu8) - g_sz) ? g_st.bu3 : (g_uc &= 128))) < g_pp->in.v);
  enum Fs v914 = 32767;
  uint8_t v915 = sys_tolower(g_c);
  g_efix <<= (g_st.bs1 ? (((1 << 8) > g_wc) ? g_ull : ((_Bool)(g_sa[1].bu8))) : (0xffffffff ? ((g_ps->m_s - g_st.bs1) | (g_wc--)) : 1L));
  g_i32 &= ((uint64_t)(g_i8));
  g_b = __builtin_bswap32(g_u);
  unsigned long v916 = INT64_MAX;
  ssize_t v917 = g_sz * 2;
  g_i = g_f;
  for (long i = g_l - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  g_b++;
  g_st.m_u >>= ((((_BitInt(3))(g_st.bs12)) >> 0) % 10);
  g_ps->m_i = g_cd;
  int32_t v921 = g_u32;
  if (g_d != INT_MAX) g_i++;
  g_u8 = g_st.bu1--;
  unsigned char v925 = 0.1L;
  int v926 = (int)sizeof(struct Big);
  uint8_t v927 = SYS_ABS(-300);
  g_ps->m_sz /= __builtin_abs((*g_ps16 ? (({ size_t t_ = -1; t_; }) ? ((int16_t)(g_i32)) : ((-32769 > (1u << 31)) + 256)) : (SHRT_MAX ? FS_N : (*g_pu == g_sz))));
  int v928 = (g_p1 - g_p2) / 2;
  size_t v930 = g_pend - g_p1;
  g_i32 = __builtin_ffs(g_i);
  for (ptrdiff_t i = 0; i < g_len; i++) g_u = i;
  g_b = (({ int t_ = !((g_sa[g_sz].m_i ^ INT8_MIN)); t_ + 1; }) >= (g_pd / g_uc)) - (g_arr[-1 + 2] > rf_uc(g_st.m_us));
  g_d = g_d * 2;
  *g_ps16 -= g_st.bs1;
  g_st.m_l *= ((uint16_t)(-(g_pi[-1])));
  g_d = g_f + 1;
  _Bool v937 = '\xff';
  long v938 = sizeof g_arr / sizeof g_arr[0];
  g_i8 = (({ ((unsigned)(!(g_st.m_us))); }) < (g_st.m_i % 256)) | (-(g_ps->bs5) <= (g_ps->in.arr[1] << 3));
  int8_t v939 = g_sz / 2;
  return;
}
__attribute__((unused)) static _Bool v943_fn(unsigned char x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static size_t v972_fn(char x) { return 300; }
__attribute__((unused)) static unsigned v974_fn(char x) { return x; }
__attribute__((unused)) static int v979_fn(float x) { return x ? 255 : 256; }
__attribute__((unused)) static unsigned char v986_fn(int64_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static enum Neg v994_fn(int64_t x) { return x & 0xff; }
unsigned char fn_13(void) {
  g_sa[g_sz].m_i = g_d;
  g_i = g_st.m_uc++;
  uint32_t v940 = g_pi - g_arr;
  g_st.bu31 -= (-(g_f * (g_f * g_d)));
  g_ps->bs5 ^= ((({ uint32_t t_ = INT16_C(-1); t_; }) < SYS_HI(g_ps->m_sz)) / 0x1000000);
  g_ps->in.arr[-1 + g_i] = (g_bi12 << 1);
  g_ps->m_s = (g_b >> -1);
  ssize_t v941 = (ssize_t)(NEG_B) - g_str[g_sz];
  uint32_t v942 = g_l < 0 ? (g_sz ? (g_l < 0 ? g_u8 : g_b) : g_i32) : (g_c ? g_ssz : (g_b ? g_i64 : g_s));
  g_c16 = g_uc % 10;
  char16_t v944 = WCHAR_MIN;
  struct St v945 = { .m_c = 1e308, .m_uc = ((__builtin_nanf("") * g_d) - g_f), .in = { .arr = { NEG_B, g_ld } }, .bu3 = g_ps->m_uc };
  long v950 = SYS_ABS(g_i);
  struct St *v955 = &(struct St){ .m_s = g_st.m_c, .bs5 = (((uint32_t)((g_eneg >> 15))) < ((!(1wb) <= g_st.bu8) - 255)) };
  g_ps->in.arr[1] = ((g_st.m_u <<= *g_pi) - (g_bi12 += (g_buf[g_sz] ? (*g_ps16 ? g_ul : g_ps->in.arr[1]) : (65535 ? (-1 >> 1) : g_efix))));
  char v956 = u'\xffff';
  _BitInt(3) v957 = 4;
  int32_t v958 = g_c ? (1 ? (g_l < 0 ? g_s : -1) : -129) : (1 ? 1u : (g_l < 0 ? g_sc : g_bi12));
  g_st.m_i = 1.0;
  int64_t v959 = (g_u64 & 0xffffffffu);
  ssize_t v960 = g_pd;
  struct Pair v963 = { (g_ul |= g_b), { g_ps->m_sz } };
  union Un v969 = { .f = (((g_st.bs5 / 256) % 256) ? (g_u ? ((0 == ({ int t_ = INT_MIN; t_ + 1; })) + 1) : (g_s = (-1u == g_i64))) : (((g_st.bu1 << 3) / g_sz) ? (sys_getc() / g_uc) : ({ (g_st.bs12++); }))) };
  enum E1 v971 = (enum E1)(g_i16) + ((({ int t_ = SYS_HI((1u << 31)); t_ + 1; }) < (g_i += ((g_st.bu3 > g_st.bu3) - 256))) - g_ll);
  g_buf[g_sz] = SIZE_MAX;
  ssize_t v973 = g_i * g_sz;
  { uint32_t i = 0; do { g_c = g_str[i]; } while (++i < g_sz); }
  g_i = ({ enum Neg t_ = g_i8; (t_ & 0xff); });
  unsigned char v976 = g_d * 100;
  g_st.m_l >>= ((__builtin_clz(g_ps->in.arr[1] | 1) | (-1 >> 1)) * (g_st.bu31++));
  g_e1 = ({ unsigned char t_ = (g_i | '\xff'); t_; });
  long long v977 = (long long)((-g_ps->m_f)) * g_ps->m_d;
  ssize_t v978 = (ssize_t)(__builtin_bswap64(((300 ^ NEG_B) / 256))) + __builtin_huge_val();
  g_st.m_l = (g_ps->m_u &= __builtin_bswap64(((g_i <= g_st.m_l) - 255)));
  g_ps->bs5 %= ((g_i16++) < UINT16_MAX);
  g_b += 1;
  int v981 = sizeof g_arr / sizeof g_arr[0];
  for (uint8_t i = g_i; i > 0; --i) g_ps->in.arr[i & 3] = i;
  g_efix = g_efix + 1;
  g_uc = ++g_sc;
  for (ptrdiff_t i = g_u; i > 0; --i) g_s = i * 2;
  g_i8 <<= __builtin_parity((g_i32 * ({ int t_ = g_l; t_ + 1; })));
  char v987 = L'a' - 1;
  struct Pair v990 = { (g_pi[-1] |= (g_pi - g_arr)), { g_st.m_s } };
  ssize_t v993 = sys_lo8(g_i);
  g_ps->in.arr[g_uc] *= (((g_pi[-1] | 8) + +(g_sa[g_sz].m_i)) * 31);
  g_st.bs12 = g_i16 ^ g_s;
  g_uc = g_i64 >> -1;
  g_efix = 1 >> sizeof(int);
  for (unsigned i = g_i; i > 0; --i) g_ps->in.arr[i & 3] = i;
  g_st.bw40 = g_st.bs5 | g_s;
  int8_t v995 = SYS_MAX(g_i, 255);
  int16_t v996 = sizeof g_arr / sizeof g_arr[0];
  for (uint32_t i = sys_strlen(g_str); i > 0; --i) g_f += i;
  return 0;
}
__attribute__((unused)) static uint16_t v997_fn(size_t x) { return x % 10; }
__attribute__((unused)) static enum Neg v1004_fn(float x) { return 1.5; }
__attribute__((unused)) static int8_t v1027_fn(unsigned char x) { return -1; }
__attribute__((unused)) static short v1031_fn(char x) { return 1.5; }
short fn_14(void) {
  g_st.m_uc = g_c16 ^ g_st.bu31;
  g_us = g_i8 / g_i8;
  *g_puc = *g_pi;
  g_puc[g_i] /= (g_ld + g_d);
  g_ps->in.arr[-1 + g_i] = (u'x' - ((int64_t)(-1)));
  int v998 = offsetof(struct Big, tail);
  struct St *v1003 = &(struct St){ .m_s = SYS_MIN(g_buf[g_i], __builtin_bswap32(g_uc)), .bs5 = (g_u8 | ~(g_ps->in.arr[-1 + g_i])) };
  g_uc = g_b ? 255 : 256;
  g_pp->in.v /= (g_ps->cb(g_ps->m_sz) | (~0 & g_ps->in.arr[-1 + g_i]));
  g_i16 = g_us << 32;
  uintptr_t v1006 = g_i;
  unsigned long long v1007 = WCHAR_MAX;
  g_i8 = g_i >> 16;
  uint16_t v1008 = (g_u32 & 0xffff);
  g_u8 = g_st.m_c--;
  g_wc = ({ ptrdiff_t t_ = SHRT_MAX; t_ * 2; });
  g_uc = g_i32 % 16;
  g_i = g_eneg * E1_A;
  g_ps->m_f = g_u;
  g_st.bs12 = g_sc * g_c;
  g_pp->in.v = g_st.m_u;
  struct Pair v1017 = { g_ld, { g_uc } };
  --g_us;
  g_c32 = g_efix >> g_uc;
  unsigned _BitInt(65) v1020 = 1 ? (g_b ? ((g_u > 3) ? 1u : g_e1) : g_sc) : (g_b ? g_i8 : (g_l < 0 ? g_i8 : -1));
  g_efs = g_sz >> 31;
  g_st.bu1 = g_st.bu3 | g_u16;
  g_d = g_sz;
  size_t v1023 = g_p2 - g_p1 + 1;
  g_us = (((g_st.bu1 / (g_i | 1)) % (g_i | 1)) == g_b) - (!((g_st.m_uc ^ 255uwb)) == g_st.bu16);
  g_uc = ++g_st.bu16;
  char v1024 = '\x80';
  g_st.bu8 |= +((g_us ? (EOF ? 63 : INT64_C(1)) : (g_st.bw40 ? UINT8_MAX : g_ps->bu16)));
  uint16_t v1025 = sys_strlen(g_str);
  g_i16 = g_st.bu8 % g_c;
  g_st.bu31 = g_st.bu31 - g_st.bs12;
  int v1026 = g_c;
  ssize_t v1028 = g_len - sizeof(int);
  g_i = g_f;
  int8_t v1032 = g_u;
  *g_ps16 = ((SCHAR_MIN ? g_f : g_c32) + 0x1p64);
  g_i = 1e10;
  _Bool v1035 = !g_i;
  g_f *= (-(g_st.bu31) ? 2147483648.0 : __builtin_floor(65504.0));
  uint8_t v1036 = UINT8_C(255);
  *g_ps16 -= g_ps->m_i;
  char32_t v1037 = g_u % 256;
  unsigned v1038 = sizeof(long) * g_i;
  unsigned long v1039 = SYS_ABS(g_i);
  unsigned long v1040 = (unsigned long)(g_ld) + (g_st.bs1 & !(0x80000000));
  g_c16 &= (g_uc &= ({ int t_ = 100; t_ + 1; }));
  float v1041 = UINT16_MAX;
  g_sa[g_i].m_uc = ({ int t_ = (~0 ? (g_e1 ? g_st.m_c : INT8_MAX) : (g_st.m_l ? g_ps->in.arr[g_uc] : g_puc[g_i])); t_ + 1; });
  ssize_t v1042 = g_i8;
  g_st.bu16 = g_b + 2;
  ptrdiff_t v1043 = g_l;
  return 0;
}
__attribute__((unused)) static short v1051_fn(int x) { return 300; }
__attribute__((unused)) static enum Neg v1055_fn(char x) { return x * 2; }
__attribute__((unused)) static int v1072_fn(float x) { return x * 2; }
short fn_15(void) {
  g_u32 = __builtin_popcount(g_u);
  g_u = g_c32 % g_u;
  uint16_t v1044 = (int)g_sz - g_i;
  g_st.m_c = UINT32_MAX;
  g_u64 = ({ enum Fix t_ = (-0x1.0000001p0); t_; });
  g_i = __builtin_offsetof(struct Big, tail);
  g_ssz = g_c16 / 100;
  double v1045 = 1e40;
  unsigned v1047 = (unsigned)(UINT32_C(1)) - g_str[g_sz];
  if (g_d > 0) g_i++;
  g_buf[g_i] = g_fp_uc(g_ps->in.arr[g_uc]);
  unsigned v1050 = SYS_MAX(g_i, 255);
  g_st.bs1 *= (FS_N % g_sz);
  ssize_t v1052 = (ssize_t)((NEG_B ^ 256)) + ({ int t_ = g_st.m_us; t_ + 1; });
  g_st.m_uc /= (0.1f + NEG_A);
  g_i = (__builtin_bswap16(g_ps->m_u) != ((g_st.bu31 < g_us) << 1)) & ((~0 ^ g_sa[g_sz].m_i) >= (sizeof(int) / 256));
  ssize_t v1053 = (ssize_t)((CHAR_BIT << 15)) - (g_e1 % 0x1000000);
  g_uc = g_b ? 255 : 256;
  g_st.m_us = (-1u ? g_f : FIX_A);
  g_ps->m_uc = (g_ps->m_uc % (g_i | 1));
  g_us = ({ uint32_t t_ = g_st.m_s; (t_ & 0xff); });
  for (long i = 10 - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  g_s = ((SHRT_MAX != g_bi12) <= (++g_st.bu3)) * (g_bi12 < g_st.bu1);
  take_u16(g_l);
  ssize_t v1056 = EOF + g_i;
  g_e1 >>= g_efs;
  int16_t v1057 = offsetof(struct Big, tail);
  g_st.bs5 &= (g_eneg <<= (1u << 31));
  g_sa[g_sz].m_i = g_i8;
  intptr_t v1058 = g_len;
  if (g_ps->m_f != 16777217) g_i++;
  { long i = g_us; while (i--) g_f += i; }
  g_i16 = g_i16 / -1;
  g_pd = g_bi12 << 31;
  *g_pi |= (g_buf[g_sz] ^ g_eneg);
  int v1061 = sizeof(long) * g_i;
  enum Neg v1062 = g_l < 0 ? (1 ? (g_c ? 1u : g_e1) : g_u64) : (g_b ? g_efix : (g_c ? g_wc : 300));
  g_pi[-1] -= (g_c ? 1.5 : DBL_MAX);
  uint32_t v1063 = g_len - sizeof(int);
  enum E1 v1064 = (enum E1)(g_st.bs5) / 0.1;
  g_st.m_u = ((UINT32_C(1) < FIX_B) * 8);
  struct St *v1069 = &(struct St){ .m_s = g_ps->m_d, .bs5 = g_e1 };
  g_b = ((g_ull ^ UINT8_MAX) != +(~0)) & ((g_st.bu16 <<= g_ps->m_uc) <= (U'\x10000' | g_st.bs12));
  g_u64 = (({ enum E1 t_ = -1wb; t_; }) > (FIX_A < UINT32_C(1))) | (g_l < g_str[g_sz]);
  long v1070 = INT_MIN;
  g_u8 = g_b - 8;
  g_l %= __builtin_bswap16(UINT64_C(0xffffffffff));
  g_s = g_st.m_l--;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  g_ps->cbv(g_b);
  long v1071 = g_c ? (g_sz ? (g_b ? g_ul : g_l) : g_c32) : (g_i ? g_u64 : (g_c ? g_sc : 0));
  ptrdiff_t v1073 = (ptrdiff_t)(({ ptrdiff_t t_ = g_i16; t_; })) + (g_c++);
  take_c((g_u16 * 0xff));
  g_eneg = g_e1;
  unsigned v1078 = INT64_MAX;
  g_s = (({ uint16_t t_ = 1u; t_; }) >= ((uint16_t)(INT64_C(1)))) & (false == (*g_puc << 1));
  char v1079 = sizeof(g_i) * CHAR_BIT;
  return 0;
}
__attribute__((unused)) static _Bool v1081_fn(float x) { return x - '0'; }
__attribute__((unused)) static uint16_t v1118_fn(size_t x) { return x * 2; }
__attribute__((unused)) static uint16_t v1122_fn(float x) { return x; }
void fn_16(void) {
  for (ssize_t i = g_i; i > 0; --i) g_buf[i] = i;
  take_s(*g_puc);
  wchar_t v1080 = U'\x10ffff';
  g_u16 = (g_st.m_us >= ((long)(SHRT_MAX))) + (g_ps->m_c <= E1_A);
  for (uint32_t i = g_ps->m_sz - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  g_ps->bs5 <<= (sizeof(int) ? (0x1ff ? NEG_B : INT64_C(1)) : (g_st.m_l ? 0x80000000 : g_sa[g_i].m_uc));
  *g_ps16 -= ({ POS_C; });
  g_ul = ({ char32_t t_ = (++g_wc); t_ + 1; });
  g_ps->in.arr[g_uc] *= g_cd;
  g_i8 = g_wc >> -1;
  for (size_t i = g_us; i > 0; --i) g_us = i << 1;
  for (uint32_t i = g_us - 1; i >= 0; i--) { g_u = i; if (g_b) break; }
  *g_puc += 256;
  g_sa[2].m_s += (*g_pi ? (g_efs ? g_ssz : 0b1111) : (g_ll ? UCHAR_MAX : g_st.bu1));
  g_u8 <<= g_eneg;
  intptr_t v1082 = g_c ? ((g_u > 3) ? ((g_u > 3) ? g_u32 : 1.5) : g_ull) : (g_b ? g_bi12 : ((g_u > 3) ? 1.5 : 1.5));
  g_st.m_us += (0xffffffff ? g_ps->m_d : g_st.bu8);
  unsigned v1084 = g_f + 0.5f;
  g_bi12 = ({ unsigned char t_ = ~0; (t_ & 0xff); });
  int v1086[] = { (g_cd * 2), UINT32_MAX, [3] = -(g_ubi65) };
  g_i32 %= (++g_sc);
  size_t v1090 = SYS_MAX(g_i, 255);
  float v1091 = UINT8_C(300);
  g_ull |= sys_bswap16(g_i16);
  unsigned _BitInt(65) v1092 = g_ubi65 % 256;
  long v1093 = sizeof(struct Big) * 1000;
  --g_st.m_l;
  char32_t v1094 = (g_u64 & 0xffffffffu);
  g_efix = g_pd / 10;
  g_i = g_d;
  g_buf[g_sz] /= g_c16;
  uint16_t v1097 = g_u8;
  g_uc = g_c16 ^ g_b;
  long v1098 = g_pi - g_arr;
  unsigned char v1099 = WCHAR_MAX;
  g_c16 = ({ long long t_ = (g_d / g_ps->bu16); t_; });
  g_pd &= (g_bi12 ? (g_i64 ? offsetof(struct Big, tail) : 0xfff) : (INT_MAX ? UINT64_C(0xffffffffff) : 32));
  int v1100 = g_cd;
  struct Pair v1103 = { g_d, { CHAR_MAX } };
  g_b -= g_uc;
  uint64_t v1107 = sys_strlen(g_str);
  g_sc += g_st.m_u;
  _Bool v1108 = PTRDIFF_MIN;
  g_ps->in.arr[-1 + g_i] = (g_cf + 1.0);
  unsigned _BitInt(1) v1109 = -1;
  uint16_t v1110 = g_i;
  ssize_t v1111 = EOF;
  struct St v1112 = { .m_c = ({ int t_ = sizeof(g_arr) / sizeof(g_arr[0]); t_ + 1; }), .m_uc = ((1u << 31) ? g_ps->m_d : 3.4e38), .in = { .arr = { +(g_ssz), ((float)(g_i32)) } }, .bu3 = g_pp->in.v };
  unsigned v1117 = sizeof(int) * 100;
  g_pi[-1] = (-g_ps->m_f);
  g_c16 = __builtin_object_size(g_buf, 0);
  g_uc >>= ((31 == g_u16) | g_bi12);
  long long v1119 = SYS_HTONS(g_i);
  if (g_d >= g_ll) g_i++;
  for (ssize_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] & 1;
  g_ps->bu16 = (1 << 7);
  return;
}
__attribute__((unused)) static float v1128_fn(float x) { return 1.5; }
__attribute__((unused)) static int v1136_fn(int64_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static char v1153_fn(unsigned char x) { return 300; }
__attribute__((unused)) static int v1168_fn(double x) { return x >> 8; }
unsigned char fn_17(void) {
  int8_t v1123 = SYS_NUL;
  g_efs = g_efs >> (g_u & 31);
  unsigned char v1124 = INT_MIN;
  int v1125 = L'x';
  g_sa[g_sz].m_i ^= g_sa[g_sz].m_i;
  g_ps->bu16 |= (uint16_t)g_u;
  g_efix = g_ssz / 100;
  g_arr[-1 + 2] = (INT_MIN ? 3.4e38 : g_buf[g_i]);
  enum Neg v1126 = g_sz * 2;
  size_t v1127 = 0 ? (0 ? (g_l < 0 ? g_c : g_ull) : g_us) : (0 ? 300 : (g_i ? g_efs : g_pd));
  g_ps->m_u = (g_st.m_uc = ~0);
  g_b *= g_uc;
  _BitInt(12) v1130 = (_BitInt(12))((g_d / g_ps->m_f)) * (g_efix = SHRT_MAX);
  for (long i = 0; i < g_ps->m_sz; i++) g_ps->in.arr[i & 3] = i;
  --g_st.bu31;
  long long v1131 = sys_getc();
  uint8_t v1132 = sizeof g_buf - 1;
  wchar_t v1133 = L'\xff';
  g_i32 = g_wc << 31;
  int16_t v1134 = (int16_t)((1L ? g_ps->m_f : g_pp->in.v)) / (float)0.1;
  char v1135 = offsetof(struct Big, tail);
  g_c32 = ({ wchar_t t_ = rf_s16(g_u16); t_ * 2; });
  char v1138[] = { SHRT_MAX, 8, [3] = g_d };
  _BitInt(12) v1142 = g_i;
  g_ps->bu16 %= 32;
  g_ps->bu16 |= 0x8000;
  int64_t v1143 = (int64_t)((float)0.1) - (-1 & g_st.m_us);
  g_b += g_uc;
  g_pd = __builtin_ctzll(g_ull | 1);
  short v1145 = g_p2 - g_p1 + 1;
  g_i = g_eneg + g_e1;
  uint16_t v1150 = g_u % 256;
  int v1151 = sizeof(int) - 8;
  unsigned char v1152 = sizeof(struct Big);
  size_t v1154 = (size_t)(__builtin_bswap32(g_e1)) / g_ps->m_f;
  unsigned _BitInt(1) v1155 = (unsigned _BitInt(1))(("abc"[g_i])) / (-16777217.0);
  short v1156 = 0x10000;
  int16_t v1157 = (int16_t)(__builtin_parity(1L)) + (g_ps->in.arr[g_uc] & SHRT_MAX);
  uint32_t v1158 = (uint32_t)(g_efix) + g_ps->m_s;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] % g_uc;
  g_bi12 = g_u8 % sizeof(long);
  enum Neg v1159 = (enum Neg)(g_st.bu8) * (-g_f);
  _Bool v1160 = g_b + g_b;
  g_pd ^= (g_ps->m_uc ? (g_st.m_uc ? SYS_NUL : g_sz) : (g_u64 ? INT16_MIN : g_st.m_i));
  unsigned long v1161 = EOF + g_i;
  { ssize_t i = 0; do { g_us = i << 1; } while (++i < g_i); }
  char16_t v1162 = L'\xffff';
  int v1163 = g_cd * 2;
  g_st.m_s = 65536;
  if (g_ps->m_f != 0x7fffffff) g_i++;
  if (g_ps->m_f < 0) g_i++;
  g_st.bu31 >>= (g_arr[-1 + 2] <= NEG_B);
  g_c /= 32767;
  unsigned char v1169 = 'ab';
  _BitInt(3) v1170 = g_bi12 & 7;
  g_ps->m_uc |= *g_ps16;
  return 0;
}
__attribute__((unused)) static char v1195_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static size_t v1198_fn(size_t x) { if (x) return x; return 0; }
__attribute__((unused)) static char v1201_fn(unsigned x) { return x ? 255 : 256; }
int fn_18(void) {
  g_d /= ((double)((-g_d)));
  intptr_t v1171 = (intptr_t)((((_BitInt(128))(g_sa[1].bu8)) ^ (g_pi[-1] ? (E1_A ? g_buf[g_sz] : g_bi12) : (g_st.bs5 ? (-1 >> 1) : g_st.m_us)))) / g_i8;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] * g_uc;
  g_ubi65 ^= (--g_st.bu8);
  g_f = g_u;
  enum Neg v1174 = g_u;
  for (short i = g_sz - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  g_ps->m_f *= ({ uint8_t t_ = 0xffffffff; t_; });
  _Bool v1178 = g_cf;
  unsigned v1179 = SYS_HTONS(g_u);
  double v1180 = g_sa[g_i].m_uc;
  *g_puc = (((int64_t)('\0')) + INT8_MIN);
  unsigned _BitInt(200) v1182 = g_i ? (g_b ? (g_sz ? g_ul : g_ull) : g_ssz) : (g_sz ? g_i : (g_sz ? g_i16 : g_uc));
  g_d = 0.1L;
  g_st.m_us %= g_st.bw40;
  ptrdiff_t v1185 = UINT16_MAX;
  struct Pair v1188 = { g_e1, { !(g_puc[g_i]) } };
  g_d *= ((float)(((double)(g_d))));
  int v1191 = __real__ g_cd;
  int8_t v1192 = g_l < 0 ? (1 ? (g_l < 0 ? g_ll : g_e1) : g_efix) : (g_sz ? g_i8 : (g_l < 0 ? g_i64 : g_bi12));
  *g_pu = ((g_ld * (1 << 8)) / 0x1p63);
  for (int i = g_l - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  char16_t v1193 = g_i ? (g_sz ? (1 ? -129 : g_f) : g_u8) : (1 ? g_us : (g_sz ? g_c16 : g_sz));
  *g_ps16 -= g_b;
  *g_puc += 1;
  ssize_t v1194 = (ssize_t)(__builtin_bswap16(!(g_efs))) / ((float)(((1 << 7) % 2)));
  uintptr_t v1196 = g_u32;
  g_ps->m_s = __builtin_bswap16(g_st.bs1);
  int16_t v1197 = true;
  short v1199 = SYS_MAX(g_i, 255);
  int16_t v1200 = (int16_t)(1e308) + g_st.bu8;
  g_ps->m_i = ((enum Fix)(g_ps->in.arr[1]));
  g_ull = __builtin_constant_p(g_i);
  g_st.m_u = g_s - g_st.bs12;
  g_i8 = g_u16--;
  unsigned char v1202 = g_c == EOF;
  g_st.bs1 &= ({ 0x1ff; });
  for (size_t i = g_i - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  int16_t v1203 = (int16_t)(("abc"[g_i])) * ((g_ps->bs5 ? (0xffffffffffffffff ? 0xffff : g_st.bu3) : (g_st.bu3 ? INT32_MAX : g_st.bu8)) ? ((g_st.bu3++) ? (g_c16 ? (g_u16 ? 0 : g_pi[-1]) : (UINT8_C(255) ? g_bi12 : g_eneg)) : (g_st.bs1 ? (g_ps->m_u ? g_us : UINT8_MAX) : (g_sa[g_sz].m_i ? g_ubi65 : UINT64_C(0xffffffffff)))) : (__builtin_parity(0xff) ? g_c16 : g_ull));
  int v1204 = sizeof(long) * g_i;
  signed char v1205 = 'a';
  signed char v1206 = '\x80';
  g_f -= (g_efs + (g_sa[g_sz].m_i ? (g_ull ? 32768 : g_c32) : (g_pi[-1] ? u8'a' : g_st.bu1)));
  uint32_t v1207 = g_p1 - g_p2;
  unsigned long v1208 = 1 ? (g_i ? (1 ? g_u : g_ubi65) : g_u64) : (g_l < 0 ? 1u : (0 ? -129 : g_u));
  int16_t v1209 = PTRDIFF_MIN;
  g_e1 += ((unsigned char)(*g_ps16));
  g_ps->in.arr[g_uc] = g_st.bs12;
  size_t v1210 = g_i % 256;
  g_i = g_ps->m_i++;
  g_i = NAN;
  ssize_t v1213 = true;
  unsigned char v1214 = 0xffffffffffffffffffuwb;
  vari(0, ({ int t_ = 0b1111; t_ + 1; }), sys_getc());
  g_sa[g_i].m_uc = g_st.bu1;
  g_ps->in.arr[-1 + g_i] = (((_BitInt(3))(0x1ff)) + g_st.bs1);
  signed char v1215 = L'\xff';
  return 0;
}
__attribute__((unused)) static int8_t v1231_fn(int64_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static size_t v1248_fn(unsigned x) { return x * 2; }
__attribute__((unused)) static long long v1258_fn(float x) { return x * 2; }
__attribute__((unused)) static int v1270_fn(long x) { return x; }
__attribute__((unused)) static int v1271_fn(char x) { return x % 10; }
__attribute__((unused)) static long long v1274_fn(unsigned x) { if (x) return x; return 0; }
__attribute__((unused)) static short v1275_fn(double x) { return x & 0xff; }
unsigned char fn_19(void) {
  g_sz = (((255 & -1) == (g_st.bu16 & g_sz)) >= g_st.bs1) | (g_u8 >= g_pd);
  int v1217 = -2147483649.0;
  unsigned _BitInt(65) v1218 = g_bi12 & 7;
  g_f = g_ll;
  g_i32 = g_ull % g_i;
  uint16_t v1221 = g_u32;
  char16_t v1222 = WCHAR_MAX;
  g_u16 = __builtin_bswap16(g_us);
  unsigned char v1223 = (unsigned char)(((1u << 31) ^ (g_st.bw40 * g_ps->m_u))) / (g_ld / (g_d + 3.5e38));
  struct St v1224 = { .m_c = ((g_efs < g_st.bu31) + (g_sa[1].bu8 <<= INT16_C(-1))), .m_uc = (g_uc = g_u16), .in = { .arr = { UINT16_MAX, (-(g_cd * 2)) } }, .bu3 = g_efs };
  int64_t v1229 = g_ssz;
  ssize_t v1230 = sys_getc();
  g_eneg = g_eneg << 0;
  unsigned char v1232 = 'a';
  _BitInt(12) v1233 = (_BitInt(12))(((enum Fs)((g_ps->bs5 ? (UINT8_MAX ? g_st.bs5 : g_ps->m_s) : (L'\xffff' ? SHRT_MAX : g_ps->m_i))))) * !((g_u8 <<= UINT_MAX));
  g_i = g_st.bs1++;
  g_ubi65 = __builtin_types_compatible_p(int, long);
  long long v1234 = SYS_MAX(g_i, 255);
  struct St *v1239 = &(struct St){ .m_s = g_ps->bu16, .bs5 = g_ps->cb(g_c) };
  g_st.m_l = __builtin_clz(__builtin_labs(g_sa[1].bu8) | 1);
  g_d = g_d;
  long long v1242 = INT_MIN;
  g_d = g_d * 2;
  g_i8 = __builtin_clz(g_u | 1);
  ssize_t v1245 = (g_u32 >> 16);
  for (size_t i = g_i; i > 0; --i) g_sz = i;
  unsigned long v1246 = SYS_HTONS(g_i);
  unsigned short v1247 = UINT8_C(300);
  g_u8 = ({ intptr_t t_ = (((double)(g_c32)) + g_ld); (t_ & 0xff); });
  double v1249 = (_Complex float)1.5;
  long long v1250 = (long long)(((E1_A << 16) ? ((++g_b) ? (g_st.bu16--) : __builtin_bswap32(63)) : (({ int t_ = E1_A; t_ + 1; }) ? ((_BitInt(12))(g_st.m_u)) : g_u32))) * g_i64;
  for (uint32_t i = 0; i < sizeof g_buf; i++) g_i += i;
  struct St *v1255 = &(struct St){ .m_s = ((g_sa[g_sz].m_i <= 1u) ? ((1wb + offsetof(struct St, m_l)) ? (100 & g_us) : (*g_pu ? (g_efs ? g_ul : g_st.bu1) : (INT_MAX ? g_ul : INT32_MAX))) : ((g_ps->in.arr[g_uc] / 10) ? ((sizeof(g_arr) / sizeof(g_arr[0]) > *g_ps16) * 1) : !(g_st.m_i))), .bs5 = g_ubi65 };
  int32_t v1256 = SYS_HI(g_u);
  unsigned char v1257 = 'z' - 'a';
  g_fp_v((g_ps->m_u ? (~(g_bi12) ? (0b1111 & 0x1ff) : (g_st.bu31 + g_u32)) : ((64 & g_pp->in.v) ? g_i : (g_st.bs5++))));
  struct St v1259 = { .m_c = u8'a', .m_uc = __builtin_nanf(""), .in = { .arr = { -129, (__builtin_choose_expr(1, *g_puc, 0) ? (2147483648.0 - 31) : g_st.m_l) } }, .bu3 = ({ int t_ = (g_e1 | UINT_MAX); t_ + 1; }) };
  g_uc &= __builtin_clz(INT16_C(-1) | 1);
  size_t v1264 = g_p1 - g_p2;
  g_efix = g_i64 / 0x10000;
  ptrdiff_t v1265 = sys_strlen(g_str);
  _BitInt(3) v1266 = (_BitInt(3))(__builtin_constant_p(({ uint16_t t_ = g_ps->bs5; t_; }))) + ({ -(g_pp->in.v); });
  g_i8 = g_ubi65 << 40;
  g_sa[1].bu8 = ((g_st.bu16 >= ({ 31; })) << 2);
  long double v1267 = CHAR_MAX;
  g_ps->bu16 |= (__builtin_clrsb(UINT16_MAX) ? (1000 ? (g_sc += g_wc) : __builtin_ctzll(g_sa[g_i].m_uc | 1)) : ((g_sa[g_i].m_uc &= INT8_MAX) ? CHAR_MAX : -(g_st.bu3)));
  int v1269 = 0x10000;
  g_b = __builtin_ffs(g_i);
  short v1272 = sys_getc();
  g_uc ^= g_ps->m_i;
  uint8_t v1273 = g_i64;
  g_efix += (sys_bswap16(g_puc[g_i]) ? (g_u ? (g_uc - FIX_B) : g_sa[1].bu8) : ((g_bi12 <= g_ul) ? (g_st.m_sz & g_sa[g_sz].m_i) : (g_ps->m_u += 200)));
  *g_puc += g_uc;
  return 0;
}
__attribute__((unused)) static short v1286_fn(unsigned x) { return 1.5; }
__attribute__((unused)) static enum Neg v1295_fn(double x) { return 300; }
__attribute__((unused)) static size_t v1300_fn(char x) { return x - '0'; }
__attribute__((unused)) static unsigned char v1304_fn(long x) { return 1.5; }
__attribute__((unused)) static size_t v1306_fn(int64_t x) { return x >> 8; }
unsigned char fn_20(void) {
  int16_t v1276 = (int16_t)((({ int t_ = __builtin_constant_p(g_sa[g_i].m_uc); t_ + 1; }) ? (g_ps->in.arr[1] ? ((g_sa[g_sz].m_i ^ _Alignof(long double)) * *g_puc) : INT32_MAX) : (({ (g_st.bu8 |= g_st.m_us); }) ? (__builtin_labs(UINT32_C(1)) >> 1) : ((g_c32 + g_st.m_uc) * (--g_st.bu16))))) * ((enum Fix)(g_bi12));
  g_i8 ^= ((u8'a' != __builtin_parity((g_st.m_sz += (1 << 7)))) * 3);
  --g_st.m_u;
  uint16_t v1277 = g_sz;
  g_b = g_i8 / g_i;
  g_u16 = __builtin_types_compatible_p(int, long);
  char v1278 = sizeof(g_i) * CHAR_BIT;
  vari(0, ("abc"[g_i]), ((-g_d) - NAN));
  if (g_ps->m_f <= g_ll) g_i++;
  unsigned char v1281 = (_BitInt(12))g_i;
  ssize_t v1282 = sys_getc();
  unsigned v1283 = (g_p1 - g_p2) / 2;
  g_l = __builtin_ctzll(g_ull | 1);
  if (g_d < 16777217) g_i++;
  vari(0, __builtin_sqrtf(__imag__ g_cf), g_ps->m_f);
  g_ps->m_sz = ((double)((1.0f / 0x1.000002p0)));
  g_c16 = __builtin_abs(g_i);
  g_f = g_d;
  double v1289 = (-g_f);
  size_t v1291 = (g_u64 & 0xffffffffu);
  g_ps->m_f = g_ll;
  uint16_t v1294 = sys_bswap16(g_u);
  unsigned short v1296 = sys_lo8(g_i);
  g_pp->in.v &= UINT32_C(1);
  g_u8 = ({ size_t t_ = 32; t_; });
  g_u16 = ({ char32_t t_ = (g_sc++); t_ * 2; });
  g_sa[g_i].m_uc |= (g_ull |= (offsetof(struct Big, tail) ^ (g_u64 | UINT8_MAX)));
  g_i = 1e10;
  uint64_t v1299 = g_sz + g_i;
  g_ps->bu16 = (__builtin_choose_expr(1, g_u32, 0) - ((g_st.m_us - USHRT_MAX) < g_wstr[g_i]));
  g_ps->m_u = g_i64;
  g_i16 = ((128 << 16) == (g_st.bu31--)) * (-(__builtin_clz(__builtin_labs(g_ps->m_u) | 1)) < (!(g_c32) ? (SYS_NUL ? g_c32 : (*g_puc |= g_fp_uc(g_ubi65))) : (~(-(EOF)) ? ((++g_st.bs1) ? ((g_u8--) ? (g_ps->bu3 - g_st.m_c) : g_pp->in.v) : (g_sa[g_i].m_uc ? (g_ps->m_i | g_u32) : (0xffffffff != g_pp->in.v))) : (g_efs % 2))));
  g_ubi65 = ((g_arr[-1 + 2] == (g_bi12 |= (--g_s))) > +(g_ps->in.arr[-1 + g_i])) << (((g_e1 <<= (--g_st.bu16)) & g_ps->cb(FIX_A)) == ((g_ps->in.arr[g_uc] < (++g_st.bs1)) + 8));
  g_sa[2].m_s = ((((LLONG_MIN >= g_st.bs5) + g_i16) - ((long long)(g_st.m_us))) | (sys_getc() - (g_ps->in.arr[1] != *g_pu)));
  g_st.bu1 = g_wc >> g_u8;
  g_ps->bu16 |= (uint16_t)g_u;
  g_u32 &= ((g_s--) | ((g_puc[g_i] / 2) / 3));
  float v1301 = WCHAR_MAX;
  g_ps->bu3 *= 0x1p-150;
  g_st.bu16 += (((int8_t)((g_pi - g_arr))) + ~(~(USHRT_MAX)));
  signed char v1302 = "abc"[1];
  char16_t v1303 = 0 ? (g_c ? (0 ? g_ssz : g_efix) : g_i8) : (g_i ? g_i : (g_c ? g_us : 1.5));
  g_c16 = g_u16--;
  g_ll = __builtin_types_compatible_p(int, long);
  unsigned char v1305 = g_pi - g_arr;
  g_st.bs1 %= (g_wc--);
  int v1307 = sizeof g_arr / sizeof g_arr[0];
  g_st.m_i = g_st.bw40 << -1;
  double v1308 = g_ps->m_f;
  char v1310 = '\xff';
  g_ps->m_u = ((g_efs += ((1ULL << 40) - 32)) - g_u);
  g_ps->cbv(g_st.bu8);
  enum Fs v1314 = 32767;
  char v1315 = (char)((-g_ps->m_f)) / (+((g_u &= g_pd)) ? (SHRT_MAX ? (SYS_NUL ^ 65535) : g_arr[-1 + 2]) : (({ (g_st.bu31 << 33); }) ? g_ps->cb(((g_st.bu31 >= g_st.bu3) - 3)) : ((g_pi - g_arr) << 64)));
  g_arr[-1 + 2] = (1e40 * ({ g_u32; }));
  return 0;
}
__attribute__((unused)) static _Bool v1324_fn(unsigned x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int v1338_fn(int x) { return 1.5; }
__attribute__((unused)) static uint16_t v1341_fn(unsigned x) { return x - '0'; }
int fn_21(void) {
  int16_t v1316 = (g_u32 >> 16);
  g_b = g_us | g_st.bu31;
  long v1317 = sizeof(int) - 8;
  long long v1318 = -4wb;
  g_efs = ({ _BitInt(3) t_ = (g_d - g_ps->m_d); t_ + 1; });
  uint8_t v1319 = (g_u16 << 8 | g_u8);
  if (g_f == g_ll) g_i++;
  if (g_f >= 2147483647) g_i++;
  g_sa[g_i].m_uc = (g_p1 - g_p2);
  g_e1 *= (g_pi - g_arr);
  short v1325 = g_p1 - g_p2;
  g_efix = 1u >> -1;
  (*g_fp_v)((g_st.bu16 % g_i));
  for (ptrdiff_t i = g_i; i > 0; --i) g_u = i;
  g_uc = ++g_st.m_u;
  ssize_t v1326 = SYS_MIN(g_i, g_sz);
  g_l = ({ char t_ = ((g_i16 <= g_sa[g_i].m_uc) << g_ul); t_ + 1; });
  double v1327 = -1wb;
  g_sa[1].bu8 = g_fp_uc(g_u32);
  ptrdiff_t v1329 = -g_sz;
  g_i = NAN;
  uint8_t v1332 = g_u % 256;
  if (g_f == 1e10) g_i++;
  unsigned char v1336 = (1e40 + g_ps->m_u);
  g_sa[2].m_s += (g_c16 & *g_pi);
  unsigned char v1337 = INT_MAX;
  g_st.bu31 += (-0x1p63);
  for (uint8_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_u = i; if (g_b) break; }
  { long i = 0; do { g_buf[i] = i; } while (++i < sizeof g_buf); }
  g_pd = (+(g_arr[-1 + 2]) == ((g_st.m_u == g_ps->m_sz) - 256)) * ((g_uc & INT8_MAX) < g_c16);
  _Complex float v1339 = 2.0i;
  _Bool v1340 = '\xff';
  for (ssize_t i = 0; i < g_u; i++) g_u = i;
  { ssize_t i = g_sz; while (i--) g_sz = i; }
  g_ps->bu16 |= g_uc;
  uint16_t v1342 = 1 ? (g_i ? (g_sz ? g_u8 : 1.5) : 1u) : ((g_u > 3) ? g_l : (0 ? -1 : g_us));
  _BitInt(12) v1343 = -4wb;
  ssize_t v1344 = sizeof g_buf - g_len;
  *g_puc |= (g_pd % 16);
  g_i8 = ({ unsigned _BitInt(200) t_ = (-1e40f); t_ + 1; });
  unsigned _BitInt(65) v1345 = (unsigned _BitInt(65))(g_i64) + 0;
  if (g_ps->m_f != 0x7fffffff) g_i++;
  g_l = ((*g_pi += -1u) > g_c32) + (__builtin_clrsb(g_st.bu31) <= ((unsigned short)(g_pi[-1])));
  wchar_t v1348 = L'\xffff';
  g_ps->in.arr[1] = ({ int t_ = 32; t_ + 1; });
  signed char v1349 = UINT16_MAX;
  g_ps->bu3 = sys_tolower(g_c);
  g_i = g_f;
  (*g_fp_v)((g_pd + g_ps->in.arr[-1 + g_i]));
  int64_t v1352 = g_i % 10;
  g_c = g_c ^ g_b;
  g_u8 = ({ ptrdiff_t t_ = (-g_d); t_ + 1; });
  short v1353 = sizeof(long) * g_i;
  uint8_t v1354 = g_sz + g_i;
  long v1355 = (long)((g_ps->in.arr[-1 + g_i] < g_st.m_us)) - (g_f * 2147483647.0);
  g_i = g_d;
  float v1358 = __builtin_nanf("");
  return 0;
}
__attribute__((unused)) static int8_t v1370_fn(char x) { if (x) return x; return 0; }
__attribute__((unused)) static _Bool v1385_fn(unsigned char x) { return x + 1; }
__attribute__((unused)) static _Bool v1398_fn(float x) { return x * 2; }
__attribute__((unused)) static float v1400_fn(int64_t x) { return -1; }
void fn_22(void) {
  { unsigned i = g_ps->m_sz; while (i--) g_uc = i; }
  g_arr[-1 + 2] |= g_wc;
  g_ull = g_b - 256;
  g_u64 |= ((-1u < 0x80000000) | 255);
  unsigned long long v1361 = (unsigned long long)((0xffffffffffffffff / 16)) * ((double)(g_puc[g_i]));
  uint16_t v1362 = (uint16_t)((g_ps->m_d - g_d)) - ({ g_st.bs12; });
  g_ps->m_f = g_ll;
  g_f = HUGE_VALF;
  g_ps->m_f = g_f * 2.0;
  unsigned _BitInt(65) v1369 = 2047wb;
  g_ps->m_sz &= (g_ps->in.arr[-1 + g_i] &= 0xffffffffffffffff);
  { long i = g_us; while (i--) g_i += i; }
  g_i8 = g_efix << 0;
  g_c32 = ({ int32_t t_ = (-0.1); t_ + 1; });
  g_i16 = g_st.m_c--;
  g_ps->bu16 |= g_uc;
  g_st.m_sz = (-65504.0);
  short v1371 = offsetof(struct Big, tail);
  uint16_t v1372 = INT_MAX;
  ssize_t v1373 = SYS_NUL;
  g_pp->in.v = g_b;
  short v1374 = L'\xffff';
  long v1375 = UINT8_C(255);
  _BitInt(12) v1376 = g_ubi65 % 256;
  char v1377 = sys_lo8(g_i);
  for (short i = 0; i < g_len; i++) g_arr[i % 10] = g_sz - i;
  g_ps->in.arr[g_uc] = 0x1p128;
  uint16_t v1378 = SYS_HI(g_u);
  double v1379 = g_cf * g_d;
  *g_ps16 -= 127;
  size_t v1380 = SYS_ABS(-300);
  g_st.bs1 = g_b & g_c16;
  g_ps->in.arr[g_uc] = g_st.m_us;
  signed char v1381 = '0' + g_i % 10;
  g_c16 = g_u16 - 4;
  long long v1383 = g_d * 100;
  g_st.bw40 = g_s | 4;
  unsigned _BitInt(1) v1384 = g_bi12 + 1;
  g_c <<= (1 << 8);
  *g_ps16 -= ((unsigned _BitInt(1))(g_st.m_i));
  g_ll = ({ unsigned _BitInt(1) t_ = (255uwb != (1 << 8)); (t_ & 0xff); });
  short v1386 = INT_MAX;
  _Bool v1387 = (_Bool)((++g_st.bu1)) - g_ubi65;
  g_c16 = 0xff << g_st.bu3;
  struct St v1388 = { .m_c = g_sa[1].bu8, .m_uc = (0xffffffffffffffff << -1), .in = { .arr = { (127 ? (INT_MIN ? g_ps->in.arr[1] : (-1 >> 1)) : (INT8_MAX ? g_pi[-1] : INT64_MIN)), (UINT8_MAX << 64) } }, .bu3 = (-g_ps->m_d) };
  g_ps->m_f = g_f + 1;
  for (unsigned i = g_ps->m_sz; i > 0; --i) g_i += i;
  wchar_t v1395 = 0 ? (g_i ? (0 ? UINT_MAX : g_ull) : g_efix) : (g_i ? g_i : (1 ? g_eneg : g_s));
  uint16_t v1396 = g_sz - 1;
  double v1397 = g_d;
  short v1399 = UINT8_C(255);
  g_sc = g_st.bw40 + g_uc;
  g_u8 = g_wc ^ 8;
  g_d = g_ld;
  size_t v1404 = g_f;
  int64_t v1405 = sizeof g_buf - g_len;
  return;
}
__attribute__((unused)) static _Bool v1418_fn(char x) { return 1.5; }
__attribute__((unused)) static float v1422_fn(size_t x) { if (x) return x; return 0; }
__attribute__((unused)) static enum Neg v1435_fn(int x) { return x * 2; }
void fn_23(void) {
  _Bool v1407 = g_d * 100;
  g_i16 *= !(g_buf[g_i]);
  int v1408 = g_i;
  { unsigned i = 0; do { g_s = i * 2; } while (++i < g_sz); }
  g_ps->in.arr[g_uc] += g_sa[1].bu8;
  g_sa[g_sz].m_i = (((1 << 8) != 0xffffffff) * 256);
  g_sc = __builtin_bswap32(g_u);
  _Bool v1409 = UINT_MAX;
  g_ll = g_c16 << 15;
  g_i8 = g_wc ^ g_st.bu31;
  long v1410 = SYS_HI(g_u);
  g_u8 = ({ long t_ = SYS_NUL; t_ * 2; });
  enum Neg v1411 = g_i * g_sz;
  enum Fs v1415 = FS_N;
  g_e1 <<= (SCHAR_MIN ? (g_i16 ? g_ps->in.arr[-1 + g_i] : g_st.bw40) : (POS_C ? 0x80000000 : g_st.m_sz));
  g_st.bs12 ^= ((signed char)(g_pd));
  unsigned _BitInt(1) v1416 = (_BitInt(12))g_i;
  float v1417 = INT_MIN;
  unsigned char v1419 = sizeof(int) - 8;
  size_t v1420 = PTRDIFF_MIN;
  int8_t v1421 = (int8_t)((g_c16++)) * (4294967296 ? (E1_B ? g_st.m_sz : INT8_MIN) : (g_ubi65 ? g_st.m_i : g_u8));
  _BitInt(3) v1423 = (_BitInt(3))((g_ps->m_d * g_ld)) + (g_d / g_l);
  if (g_f > 16777216) g_i++;
  { ssize_t i = 0; do { g_c = g_str[i]; } while (++i < g_sz); }
  g_ps->m_u = (g_puc[g_i] << 1);
  char32_t v1426 = g_sz + g_i;
  for (uint8_t i = 0; i < g_len; i++) g_ps->in.arr[i & 3] = i;
  g_l -= g_ps->m_sz;
  unsigned char v1427 = g_c32;
  *g_pu = -(u8'a');
  g_st.m_s = g_buf[g_i];
  g_i = INFINITY;
  g_i = g_f;
  int16_t v1432 = (int16_t)(({ int t_ = g_ull; t_ + 1; })) + INT64_C(1);
  uint8_t v1433 = sys_lo8(g_i);
  g_st.m_sz = (++g_sc);
  enum E1 v1434 = (g_u16 >> 8);
  g_b = __builtin_ctzll(g_ull | 1);
  g_st.bu1 += (g_ps->bu16 ? g_ps->m_d : 0x1p24);
  g_puc[g_i] = ((long double)(2147483647.0));
  float v1436 = g_i;
  enum Neg v1437 = (g_u32 & 0xffff);
  unsigned char v1438 = g_wstr[0];
  g_sz = g_efs >> -1;
  for (short i = 0; i < g_ps->m_sz; i++) g_c = g_str[i];
  g_wc = g_st.bu16--;
  *g_puc >>= *g_pi;
  g_st.bs12 *= (g_ld / g_st.m_l);
  int16_t v1439 = g_u;
  g_c32 &= g_efs;
  long long v1440 = 1 ? ((g_u > 3) ? ((g_u > 3) ? g_u64 : 1.5) : g_s) : (g_i ? g_b : (g_l < 0 ? g_u : 1u));
  enum E1 v1441 = (g_u > 3) ? (g_b ? (g_c ? g_ubi65 : g_sz) : g_c32) : (g_i ? -129 : ((g_u > 3) ? 1u : g_s));
  g_i = -0.5;
  _Bool v1444 = '0' + g_i % 10;
  g_f = g_sz;
  _Bool v1447 = g_cf * g_d;
  g_eneg = POS_C;
  return;
}
__attribute__((unused)) static unsigned v1469_fn(unsigned x) { if (x) return x; return 0; }
__attribute__((unused)) static int v1478_fn(char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static short v1489_fn(int x) { return -1; }
__attribute__((unused)) static float v1493_fn(int64_t x) { return 300; }
__attribute__((unused)) static unsigned char v1494_fn(size_t x) { return x; }
short fn_24(void) {
  g_wc = g_pd % 255;
  int v1452 = "\xff"[0];
  g_u = __builtin_constant_p(g_i);
  uint64_t v1454 = __builtin_fabs(g_f);
  g_ps->m_uc = g_d;
  char16_t v1455 = g_sz;
  g_ps->in.arr[-1 + g_i] ^= g_e1;
  g_uc++;
  g_st.m_u = (128 ? (g_u8 ? g_wc : g_pi[-1]) : (g_ps->bs5 ? false : g_st.m_u));
  g_ull >>= g_sa[g_i].m_uc;
  _Bool v1456 = g_i;
  uint8_t v1457 = (g_u64 & 0xffffffffu);
  struct St v1458 = { .m_c = (--g_wc), .m_uc = (g_ps->in.arr[1] ? g_f : g_ps->m_d), .in = { .arr = { (g_ps->m_c = g_st.bu3), __builtin_sqrtf(FLT_EPSILON) } }, .bu3 = sizeof(g_arr) - g_st.bu1 };
  wchar_t v1463 = g_c16;
  g_ps->m_f = g_sz;
  g_e1 -= sizeof(struct Big);
  uintptr_t v1466 = (uintptr_t)((~0u ^ g_u16)) * E1_B;
  g_wc = g_u / 2;
  g_us <<= (g_st.bu31 & g_ssz);
  short v1468 = __builtin_sqrtf(1e10);
  long v1470 = &g_buf[8] - &g_buf[0];
  for (ptrdiff_t i = g_u; i > 0; --i) g_s = i * 2;
  g_i = g_d;
  uint8_t v1473 = g_u16;
  double v1474 = -2.5;
  g_sa[g_i].m_uc = g_ps->bu3;
  g_u64 = ({ unsigned long long t_ = (-g_ps->m_f); t_; });
  g_wc = ({ unsigned long long t_ = (true ? g_ps->m_d : 'a'); t_; });
  _Bool v1476 = g_b + g_b;
  *g_ps16 -= (*g_puc | g_st.m_us);
  short v1477 = g_c16;
  g_uc = ++g_st.m_uc;
  g_ps->m_sz >>= (255 & -1);
  g_u <<= UINT64_C(0xffffffffff);
  { ssize_t i = g_us; while (i--) g_sz = i; }
  g_i ^= ((255uwb > INT16_MIN) + 256);
  g_st.bu16 = g_s | -1;
  g_st.bu31 *= __builtin_nanf("");
  intptr_t v1479 = g_sz * 2;
  g_c32 = __builtin_choose_expr(1, 300, 2);
  long v1480 = g_pend - g_p1;
  short v1481 = (short)(__builtin_ffsll(g_bi12)) / (16777217.0 - g_ps->m_f);
  g_i ^= sizeof(g_arr) - g_puc[g_i];
  signed char v1482 = true;
  g_e1 %= 1000;
  for (unsigned i = g_u - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  int8_t v1483 = sys_strlen(g_str);
  struct St v1484 = { .m_c = (g_ul ? g_d : g_i16), .m_uc = (g_i64 != UINT_MAX), .in = { .arr = { __builtin_parity(false), (-g_f) } }, .bu3 = (g_cf + 1.0) };
  int32_t v1490 = g_i % 256;
  g_d = g_ll;
  g_i = 1.5;
  g_i = INFINITY;
  g_ll = g_i16 / sizeof(long);
  long v1499 = offsetof(struct Big, tail);
  short v1500 = g_c32;
  return 0;
}
__attribute__((unused)) static _Bool v1521_fn(float x) { return x; }
__attribute__((unused)) static char v1523_fn(unsigned char x) { return x; }
__attribute__((unused)) static char v1528_fn(double x) { return 1.5; }
__attribute__((unused)) static char v1532_fn(float x) { return 300; }
__attribute__((unused)) static char v1539_fn(int x) { return -1; }
__attribute__((unused)) static int v1541_fn(unsigned char x) { return -1; }
__attribute__((unused)) static long long v1551_fn(float x) { return x ? 255 : 256; }
unsigned char fn_25(void) {
  g_i = g_f * g_i;
  long v1503 = EOF + g_i;
  g_ps->bu16 |= 0x100;
  int v1504 = INT8_MIN;
  g_st.bw40 = g_st.bs12 >> g_st.bs5;
  g_c16 <<= (255 & -1);
  uint8_t v1505 = sys_lo8(g_i);
  g_c = 0xff >> 0;
  int8_t v1506 = (int8_t)((U'\x10000' ^ g_st.bs5)) * ~(g_s);
  g_i = g_d;
  { size_t i = g_sz; while (i--) g_arr[i % 10] = g_sz - i; }
  g_st.bu31 |= (g_u16++);
  int v1509 = g_pi - g_arr;
  unsigned _BitInt(200) v1510 = g_bi12 & 7;
  g_i32 = __builtin_bswap32(g_u);
  g_eneg = g_e1;
  enum Neg v1515 = g_e1;
  int v1519 = sizeof(struct Big);
  int v1520 = UINT_MAX;
  take_u16((g_f + g_pi[-1]));
  g_i = g_b++;
  g_ps->bu16 |= 0x8000;
  int64_t v1522 = (g_u64 & 0xffffffffu);
  g_i = 2.5f;
  g_f = g_ld;
  g_sa[1].bu8 = (g_ps->m_f + U'\x10000');
  for (short i = 0; i < g_u; i++) g_sz = i;
  g_ps->m_f = (DBL_MAX + E1_A);
  long long v1531 = WCHAR_MAX;
  long long v1534 = g_d * 100;
  enum Fix v1537 = 255;
  ssize_t v1540 = g_sz;
  g_i16 >>= g_i64;
  uint64_t v1542 = (uint64_t)(-(-1)) / __builtin_ffsll(g_us);
  _Bool v1543 = g_c ? (g_i ? (g_i ? g_ull : UINT_MAX) : -129) : (g_i ? g_u64 : (g_l < 0 ? g_bi12 : g_f));
  ptrdiff_t v1544 = -g_sz;
  for (unsigned char i = 0; i < g_u; i++) g_buf[i] = i;
  int v1546 = g_d * 100;
  g_i = true + 1;
  uint16_t v1548 = g_i64;
  g_sa[g_i].m_uc ^= 0xff;
  g_i = g_st.bu1++;
  unsigned v1550 = (g_bi12 ? 1e308 : g_ssz);
  g_ssz = g_c32 / 100;
  g_ull = g_ul >> 7;
  g_sa[1].bu8 = g_cf;
  intptr_t v1552 = g_sz ? (g_l < 0 ? (g_b ? g_c : g_e1) : g_bi12) : (0 ? g_f : (1 ? g_i32 : g_c32));
  for (ssize_t i = 10; i > 0; --i) g_arr[i % 10] = g_sz - i;
  long long v1553 = g_bi12;
  float v1554 = UINT8_C(300);
  int16_t v1556 = SYS_ABS(-300);
  float v1557 = __real__ g_cd;
  ssize_t v1558 = (ssize_t)((&g_buf[8] - &g_buf[1])) + (g_st.m_u > g_e1);
  return 0;
}
__attribute__((unused)) static char v1568_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static long long v1574_fn(long x) { return 1.5; }
__attribute__((unused)) static char v1578_fn(double x) { return x >> 8; }
__attribute__((unused)) static long long v1585_fn(double x) { return (x > 0) ? x : -x; }
void fn_26(void) {
  g_st.m_uc = __builtin_bswap64(g_st.bu16);
  if (g_ps->m_f >= UINT64_MAX) g_i++;
  g_buf[g_i] = (g_efs &= g_st.bw40);
  g_pd = 1u >> (g_u & 31);
  g_pd = (({ int t_ = 0; t_ + 1; }) == g_st.bs1) * ((g_st.m_i << -1) != ((1u << 31) - g_ssz));
  char32_t v1561 = g_i % 256;
  g_d = g_f + 1;
  g_i16 = g_ps->m_uc--;
  char16_t v1564 = (char16_t)((g_wc | g_ps->in.arr[-1 + g_i])) - (++g_sc);
  unsigned char v1565 = 3uwb;
  char32_t v1566 = (g_u16 << 8 | g_u8);
  g_st.bs5 *= 0.0;
  short v1567 = _Alignof(struct Big);
  wchar_t v1569 = (wchar_t)(((int64_t)(g_ps->m_s))) / g_st.m_i;
  for (uint8_t i = g_ps->m_sz; i > 0; --i) g_us = i << 1;
  g_u16 = g_st.bs12 >> g_st.bs5;
  short v1570 = U'\x10000';
  for (long i = g_us; i > 0; --i) g_arr[i % 10] = g_sz - i;
  double v1571 = 1.0;
  g_c = g_st.bu3 >> g_st.bu3;
  ssize_t v1572 = SYS_MIN(g_i, g_sz);
  ssize_t v1573 = SYS_MIN(g_i, g_sz);
  g_st.bu3 = g_st.bu8 >> 2;
  g_i16 = g_c / g_sc;
  for (unsigned i = 0; i < sizeof g_buf; i++) g_s = i * 2;
  g_st.m_u -= ((char16_t)(g_bi12));
  for (size_t i = sizeof g_buf; i > 0; --i) g_buf[i] = i;
  int16_t v1575 = (int16_t)((0.0 / 3.5e38)) / (0x1.0000001p0 / 65536);
  g_eneg = g_ul << 7;
  g_ps->m_uc = INT8_MAX;
  g_u16 >>= g_sa[1].bu8;
  _Bool v1576 = g_c - '0';
  g_efs = g_l >> 16;
  unsigned long long v1577 = (unsigned long long)((g_ld - HUGE_VALF)) / (g_ld * g_ld);
  for (ptrdiff_t i = sys_strlen(g_str); i > 0; --i) g_buf[i] = i;
  g_puc[g_i] = (*g_pu > g_ps->m_c);
  ssize_t v1579 = SYS_HTONS(g_u);
  struct Pair v1582 = { g_ps->m_d, { -128 } };
  g_b = g_st.bs5 - g_b;
  for (ptrdiff_t i = 0; i < g_u; i++) g_len = i + 1;
  g_ps->bu3 = (7 != -1);
  char32_t v1586 = WCHAR_MIN;
  g_us = (g_e1 < (200 ? (g_pp->in.v ? g_ps->bu3 : g_i8) : (g_st.bu1 ? g_ll : 4294967296))) - (('\x80' < g_u) > (g_ps->m_uc = *g_pi));
  g_uc = ++g_st.bu3;
  unsigned long v1587 = UINT_MAX;
  unsigned char v1588 = 0x10000;
  g_s = (255uwb > ((char16_t)(*g_pi))) + (g_ps->m_s > (255 - g_u64));
  g_pd = g_c % 7u;
  g_st.m_us |= (++g_i16);
  int64_t v1589 = g_sz - 1;
  *g_ps16 -= g_fp_uc('\0');
  struct Pair v1592 = { __builtin_nanf(""), { (g_i64 <= g_ul) } };
  size_t v1595 = (size_t)((true + INT8_MIN)) / (g_st.m_us - *g_pi);
  unsigned _BitInt(65) v1596 = g_ubi65 >> 60;
  intptr_t v1597 = g_sz * 2;
  long v1598 = INT8_MIN;
  return;
}
__attribute__((unused)) static long long v1603_fn(size_t x) { return x & 0xff; }
__attribute__((unused)) static short v1604_fn(float x) { return x - '0'; }
__attribute__((unused)) static int8_t v1623_fn(double x) { return x; }
__attribute__((unused)) static int8_t v1626_fn(size_t x) { return 1.5; }
__attribute__((unused)) static int8_t v1631_fn(long x) { return -1; }
__attribute__((unused)) static uint16_t v1633_fn(double x) { return x + 1; }
__attribute__((unused)) static unsigned char v1635_fn(char x) { return x >> 8; }
unsigned char fn_27(void) {
  short v1600 = g_eneg;
  g_efix /= (g_ps->m_uc &= g_ps->in.arr[1]);
  --g_ps->m_uc;
  { unsigned i = g_u; while (i--) g_arr[i % 10] = g_sz - i; }
  g_st.m_c = (g_ps->m_d * g_d);
  g_sc = g_sc % 256;
  g_i32 = __builtin_expect(g_l, 0);
  g_wc = g_st.bs1 ^ g_st.bs1;
  g_ps->bu3 ^= (g_us <<= INT64_C(1));
  g_c32 = __builtin_types_compatible_p(int, long);
  unsigned char v1606 = g_f;
  *g_pu = __builtin_choose_expr(1, L'\xffff', 0);
  short v1607 = L'a' - 1;
  int v1608 = -sizeof(int);
  *g_ps16 -= __builtin_parity(g_sa[g_sz].m_i);
  unsigned char v1609 = sys_getc();
  ssize_t v1610 = SYS_MAX(g_i, 255);
  (*g_fp_v)((g_ull % (g_i | 1)));
  g_f = g_d * 2;
  g_i = -0.5;
  float v1615 = INT_MIN;
  { int i = 0; do { g_f += i; } while (++i < g_us); }
  long v1617 = SYS_ABS(g_i);
  g_st.bu1 %= __builtin_bswap16(0x1ff);
  short v1618 = (char *)g_ps - (char *)g_sa;
  uint16_t v1619 = g_u32;
  for (unsigned char i = 0; i < g_us; i++) g_us = i << 1;
  g_u32 = ({ int16_t t_ = (1ULL >> 4); (t_ & 0xff); });
  size_t v1621 = (-g_ld);
  g_ul = (({ int t_ = (1 << 15); t_ + 1; }) != (g_c16 >= SIZE_MAX)) ^ (sys_getc() > SYS_HI(-129));
  uint16_t v1622 = SYS_MAX(g_i, 255);
  g_u16 %= (*g_pu &= g_l);
  uint32_t v1624 = g_sz;
  g_s = (16 != (++g_wc)) + (g_ps->bu16 < ~(g_e1));
  g_ssz = ({ enum Fs t_ = g_f; t_ * 2; });
  uint64_t v1625 = -g_sz;
  unsigned char v1627 = SYS_ABS(-300);
  size_t v1628 = g_pd;
  g_i = -0.5;
  g_ps->bu16 /= sys_fabsf(16777216.0);
  g_uc = g_sc / 100;
  _Bool v1632 = UINT8_C(255);
  g_c16 = g_us >> g_st.bu3;
  char32_t v1634 = g_c16;
  g_ps->m_c >>= ((uint32_t)(0xffff));
  for (short i = sizeof g_buf; i > 0; --i) g_ps->in.arr[i & 3] = i;
  g_ps->bs5 = __real__ g_cd;
  g_st.bs1 &= (CHAR_MAX % g_sz);
  _Complex float v1636 = g_cf * g_d;
  uint8_t v1637 = (uint8_t)(SYS_NUL) - (-g_f);
  int v1638 = sizeof g_buf - 1;
  long v1639 = SYS_NUL;
  unsigned _BitInt(1) v1640 = (unsigned _BitInt(1))(__builtin_floor(0x1.000002p0)) - (g_ull / 10);
  return 0;
}
__attribute__((unused)) static uint16_t v1641_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static size_t v1659_fn(unsigned x) { return x * 2; }
__attribute__((unused)) static unsigned v1660_fn(double x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned char v1664_fn(unsigned x) { return 1.5; }
__attribute__((unused)) static enum Neg v1669_fn(long x) { return -1; }
__attribute__((unused)) static int8_t v1670_fn(int64_t x) { return x ? 255 : 256; }
__attribute__((unused)) static short v1672_fn(char x) { return 300; }
int fn_28(void) {
  g_i16 = ((g_ps->in.arr[g_uc] ^ (g_i8--)) <= (++g_us)) - (((_BitInt(3))((g_st.bu1 | g_u))) != ({ (g_eneg |= g_ull); }));
  signed char v1642 = L'\xff';
  { uint32_t i = 0; do { g_sz = i; } while (++i < 10); }
  ssize_t v1643 = SYS_MAX(g_i, 255);
  g_puc[g_i] = g_efix;
  g_ubi65 = g_e1 << -1;
  { unsigned char i = sys_strlen(g_str); while (i--) g_arr[i % 10] = g_sz - i; }
  g_ps->bs5 = (({ -1u; }) ? (!(g_st.m_c) ? g_uc : (g_efs >= g_e1)) : (g_st.bu31 ? ((FIX_B != g_efs) << 1) : INT_MIN));
  g_us = ({ unsigned _BitInt(65) t_ = ((g_cd * 2) + __imag__ g_cf); (t_ & 0xff); });
  { ssize_t i = 0; do { g_f += i; } while (++i < sys_strlen(g_str)); }
  if (g_f == UINT64_MAX) g_i++;
  unsigned _BitInt(200) v1646 = (unsigned _BitInt(200))(g_st.m_u) / ({ ({ 65535; }); });
  g_e1 = __builtin_isnan(g_d);
  int32_t v1647 = g_i % 10;
  uint32_t v1648 = g_pi - g_arr;
  if (g_d == g_ll) g_i++;
  g_ps->m_s = g_st.bw40;
  unsigned v1651 = SYS_HTONS(g_i);
  g_i = -0.5;
  long v1654 = g_p1 - g_p2;
  g_us ^= ((((uint64_t)(65536)) <= g_ps->m_s) | 255);
  uint8_t v1655 = INT_MAX;
  g_us = ({ unsigned char t_ = __real__ g_cd; t_ * 2; });
  char v1656 = g_i + sizeof(int);
  uint64_t v1658 = 0.1f;
  g_pd = ({ unsigned long long t_ = ((++g_st.bs1) ? ((g_st.m_s = (1u << 31)) ? g_u : ((char)(0))) : (({ 7; }) ? (g_c16 & g_ps->in.arr[-1 + g_i]) : (128 & g_ps->bu3))); t_; });
  g_u /= (-__imag__ g_cf);
  g_l ^= g_st.bu8;
  *g_pi = (g_b &= ({ unsigned t_ = g_ubi65; t_; }));
  ptrdiff_t v1661 = &g_buf[8] - &g_buf[0];
  g_uc = ++g_i8;
  int16_t v1662 = (g_u32 >> 16);
  for (int i = g_len - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  enum Fs v1663 = (enum Fs)(((g_ul - g_uc) + ((g_puc[g_i] < sizeof(g_arr) / sizeof(g_arr[0])) * g_ll))) / (g_efs + (g_sa[g_i].m_uc * g_i64));
  g_i64 += (g_st.bs1++);
  g_i8 ^= ((unsigned short)((g_st.bu16 + g_ps->in.arr[g_uc])));
  g_i16 = ({ uintptr_t t_ = (((long double)(g_l)) / g_d); t_ + 1; });
  int v1666 = __builtin_huge_val();
  enum Neg v1667 = (g_u32 >> 16);
  _BitInt(12) v1668 = 3uwb;
  uint32_t v1671 = (g_u8 << 8);
  g_ul = (INT16_C(-1) <= ((g_st.m_l * g_st.bs1) - (g_st.bu3 = g_st.m_sz))) | ((((1 <= (1 << 15)) - g_wc) <= (g_ul ^ g_puc[g_i])) >= false);
  uint64_t v1673 = (g_u32 >> 16);
  g_efix /= (g_ps->bu16 &= *g_pu);
  *g_ps16 += sys_fabsf(g_ld);
  g_i = true + 1;
  enum Fs v1678 = g_i;
  struct St *v1683 = &(struct St){ .m_s = ({ int t_ = (g_st.m_sz < NEG_B); t_ + 1; }), .bs5 = (-__real__ g_cd) };
  for (int i = g_l - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  unsigned char v1684 = SYS_MAX(g_i, 255);
  ssize_t v1685 = UINT8_C(255);
  { uint8_t i = 0; do { g_i += i; } while (++i < g_us); }
  g_ps->in.arr[1] = ((enum Fix)((g_ps->m_c & 0b1111)));
  return 0;
}
__attribute__((unused)) static unsigned char v1688_fn(int64_t x) { return x ? 255 : 256; }
__attribute__((unused)) static short v1704_fn(int x) { return x >> 8; }
__attribute__((unused)) static unsigned char v1711_fn(unsigned x) { return x & 0xff; }
short fn_29(void) {
  g_u = (g_ssz <= (!(255) ? (g_ps->m_i ? g_buf[g_i] : (g_st.bs1 + *g_ps16)) : (g_buf[g_i] ? g_arr[-1 + 2] : UINT32_MAX))) + (g_s > !((g_ps->in.arr[1] << 32)));
  g_ps->m_c = ((int)((SHRT_MAX < g_st.bu8)));
  uint16_t v1686 = g_i8;
  enum Neg v1687 = 0 ? (g_sz ? ((g_u > 3) ? g_u32 : 255) : g_sz) : ((g_u > 3) ? g_s : (1 ? g_efs : g_uc));
  for (ssize_t i = g_u - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  *g_ps16 = -((++g_c));
  g_ps->m_d /= (((float)(1L)) / 1e10);
  g_sz = ({ uint8_t t_ = (g_ps->m_uc += (g_us % -4)); t_; });
  unsigned char v1689 = &g_buf[8] - &g_buf[0];
  g_u8 = g_s / 0x7f;
  g_b = __builtin_abs(g_i);
  int32_t v1690 = sys_lo8(g_i);
  int v1691 = (int)(g_i64) + 0x1.fffffep127;
  uint64_t v1692 = (int)g_sz - g_i;
  for (ptrdiff_t i = g_ps->m_sz - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_i8 <<= g_c16;
  for (long i = 10; i > 0; --i) g_sz = i;
  g_c16 = g_st.m_i--;
  int16_t v1693 = g_c == EOF;
  short v1694 = g_pi - g_arr;
  g_c32 <<= (g_c32 &= ((char)(g_st.m_uc)));
  int v1695 = L'\xffff';
  if (g_f >= 16777217) g_i++;
  g_ps->m_u = g_ps->m_f;
  { uint32_t i = sys_strlen(g_str); while (i--) g_f += i; }
  g_s = g_st.bw40 * g_c16;
  g_l = __builtin_types_compatible_p(int, long);
  g_sa[g_i].m_uc |= g_i8;
  { size_t i = g_ps->m_sz; while (i--) g_u = i; }
  struct St *v1702 = &(struct St){ .m_s = ((long double)((g_st.bu1 % 0x1000000))), .bs5 = g_ul };
  { unsigned i = 10; while (i--) g_c = g_str[i]; }
  short v1703 = &g_buf[8] - &g_buf[0];
  for (uint32_t i = 10 - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  long v1705 = sizeof g_arr / sizeof g_arr[0];
  uintptr_t v1706 = g_sz * 2;
  g_ps->m_u = g_i64;
  uint64_t v1707 = (int)g_sz - g_i;
  int v1708 = sys_lo8(g_i);
  g_b = (__builtin_ctzll((--g_st.bu8) | 1) == ((uintptr_t)(g_ps->in.arr[1]))) * (g_sc > ((INT_MAX ? (g_st.bs5 ? 1wb : UCHAR_MAX) : (g_st.bs5 ? g_st.m_u : (255 & -1))) / 10));
  unsigned char v1709 = -4wb;
  g_uc++;
  ssize_t v1710 = UINT_MAX;
  long v1712 = offsetof(struct St, m_sz);
  g_i8 = ({ _BitInt(128) t_ = g_b; t_ * 2; });
  g_ul = (sys_lo8((g_i8--)) < +((g_st.bu8++))) - (g_ps->in.arr[g_uc] < (g_s++));
  double v1713 = 128;
  g_st.bu8 >>= __builtin_bswap32(g_st.m_c);
  g_ps->m_i = (g_i16++);
  wchar_t v1715 = '\0';
  uint64_t v1716 = g_sz + g_i;
  size_t v1717 = (size_t)((&g_buf[8] - &g_buf[1])) / ((SHRT_MAX ? g_ps->m_f : 32767) - (g_f - g_ld));
  struct St *v1722 = &(struct St){ .m_s = 16777216.0, .bs5 = g_wc };
  g_efix = g_wc % 3;
  g_uc = g_b ? 255 : 256;
  uint8_t v1724 = sizeof(int) * 100;
  g_efs = (((INT_MIN <= g_efix) << 256) <= !(__builtin_choose_expr(1, g_u16, 0))) | (g_buf[g_i] == ({ int t_ = (g_ps->m_uc / 16); t_ + 1; }));
  int32_t v1725 = g_i64;
  return 0;
}
__attribute__((unused)) static size_t v1757_fn(unsigned x) { return x & 0xff; }
__attribute__((unused)) static size_t v1777_fn(int x) { return x * 2; }
void fn_30(void) {
  --g_u16;
  g_us = g_us - g_st.bs5;
  int32_t v1726 = INT64_MAX;
  g_u16 = g_uc + 1;
  uint64_t v1728 = (g_ps->m_d * g_i8);
  g_i = g_f * g_i;
  g_sa[1].bu8 = (g_cd * 2);
  if (g_d == g_i) g_i++;
  for (int i = 0; i < g_sz; i++) g_arr[i % 10] = g_sz - i;
  g_i8 = g_ll >> 15;
  g_sa[1].bu8 = (g_ps->m_f * -2.5);
  char v1733 = offsetof(struct St, m_sz);
  g_st.m_l <<= __builtin_bswap32((1u << 31));
  union Un v1737 = { .c = (-0x1p64) };
  g_ps->cbv(NEG_A);
  struct St *v1743 = &(struct St){ .m_s = ((unsigned _BitInt(1))(g_pi[-1])), .bs5 = ((g_st.bu16 >= L'\xffff') * 256) };
  long long v1744 = g_i ? (1 ? (0 ? g_i8 : g_s) : -1) : (0 ? 255 : (0 ? g_pd : g_ull));
  ptrdiff_t v1745 = (g_u64 & 0xffffffffu);
  g_buf[g_sz] = (g_i8++);
  unsigned v1746 = UINT_MAX;
  g_uc = __builtin_strlen(g_str);
  g_buf[g_i] = (65536 / 16);
  g_st.bu16 *= ({ int t_ = 300; t_ + 1; });
  size_t v1748 = E1_B;
  g_l = (!(1000) < g_st.m_uc) & (-(g_ps->in.arr[g_uc]) <= g_ps->m_sz);
  g_u32 = ({ wchar_t t_ = sys_fabsf(g_d); t_ * 2; });
  float v1751 = UINT8_C(300);
  _Complex float v1753 = __real__ g_cd;
  unsigned _BitInt(65) v1754 = (unsigned _BitInt(65))(__builtin_huge_val()) + (g_i8 ? g_ps->m_d : NEG_A);
  g_ps->m_uc = g_ps->m_s;
  _Bool v1755 = g_cf * g_d;
  int8_t v1756 = g_c ? (1 ? (1 ? g_i16 : g_sc) : UINT_MAX) : (1 ? g_ul : (g_i ? g_u32 : g_u64));
  long long v1759 = g_d * 100;
  g_u8 = g_st.bu31--;
  for (size_t i = g_u; i > 0; --i) g_c = g_str[i];
  union Un v1763 = { .l = g_ps->cb(g_i16) };
  *g_puc -= (8 * 65535);
  g_bi12 = __builtin_strlen(g_str);
  g_ll = ({ ptrdiff_t t_ = (g_ll / 3); (t_ & 0xff); });
  uint8_t v1765 = -sizeof(int);
  unsigned char v1766 = offsetof(struct Big, tail);
  short v1767 = (g_p1 - g_p2) / 2;
  size_t v1768 = SIZE_MAX;
  g_st.m_s /= (g_ps->m_u |= g_bi12);
  g_c = g_st.bs1 & 4;
  size_t v1769 = g_u32;
  float v1770 = (_Complex float)1.5;
  int v1771 = (g_p1 - g_p2) / 2;
  { unsigned i = 0; do { g_s = i * 2; } while (++i < g_l); }
  struct Pair v1774 = { (*g_puc |= g_st.bu16), { ((int32_t)(g_us)) } };
  *g_puc = (((1 << 8) < INT8_MIN) - 255);
  unsigned _BitInt(200) v1778 = g_bi12 & 7;
  struct St v1779 = { .m_c = (g_u32 ? g_f : g_c16), .m_uc = (g_cf + 1.0), .in = { .arr = { g_d, g_ps->bu16 } }, .bu3 = g_ps->m_d };
  _Bool v1785 = 2147483648.0;
  g_st.bw40 = g_u8 * 0x7f;
  unsigned _BitInt(1) v1786 = g_bi12 * g_bi12;
  int v1787 = "\xff"[0];
  _Bool v1789 = (g_ps->m_f * g_ld);
  return;
}
__attribute__((unused)) static size_t v1790_fn(int x) { return -1; }
__attribute__((unused)) static size_t v1793_fn(unsigned char x) { if (x) return x; return 0; }
__attribute__((unused)) static float v1796_fn(float x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned v1800_fn(double x) { return x + 1; }
__attribute__((unused)) static short v1815_fn(size_t x) { return x * 2; }
__attribute__((unused)) static short v1827_fn(size_t x) { return 1.5; }
unsigned char fn_31(void) {
  g_s = ({ uint8_t t_ = 1000; t_ + 1; });
  g_buf[g_i] = (g_st.m_l & g_ll);
  int16_t v1791 = (int16_t)((32768 - g_ps->bs5)) * !(LLONG_MIN);
  uintptr_t v1792 = (uintptr_t)((-g_f)) - (g_pd & 63);
  g_sa[1].bu8 &= (E1_A & g_pp->in.v);
  long v1794 = 0 ? (g_c ? (g_c ? g_eneg : g_efs) : g_us) : (g_i ? g_b : (g_b ? g_bi12 : -1));
  for (ssize_t i = g_i; i > 0; --i) g_u = i;
  g_eneg = g_b * 255;
  *g_puc += 1;
  g_fp_v(((long double)(g_ld)));
  for (uint8_t i = g_l; i > 0; --i) g_s = i * 2;
  g_st.m_c %= ((*g_ps16 == g_ps->in.arr[g_uc]) - 256);
  char v1798 = 0.1L;
  int v1799 = "abc"[1];
  g_pi[-1] -= (g_ps->m_d + g_ps->m_s);
  g_ll += -1;
  int8_t v1801 = (g_u32 >> 16);
  short v1803 = 0x1p-1074;
  struct St v1804 = { .m_c = sizeof(g_arr) - *g_pi, .m_uc = (g_ps->in.arr[-1 + g_i] - g_u16), .in = { .arr = { 0x1.fffffep127, ((char)(g_sa[g_sz].m_i)) } }, .bu3 = (g_st.bu16 = g_arr[-1 + 2]) };
  g_ps->m_c = 0x1.fffffep127;
  long v1809 = SYS_MIN(g_i, g_sz);
  int16_t v1810 = g_c == EOF;
  g_st.m_sz = (g_puc[g_i] ? (INT64_MIN ? g_pi[-1] : g_st.m_l) : (g_u16 ? SYS_NUL : ~0u));
  g_l = ({ char t_ = g_st.m_u; t_ + 1; });
  long long v1811 = g_bi12;
  wchar_t v1812 = 'z' - 'a';
  g_i16 /= !(*g_puc);
  wchar_t v1813 = g_c - '0';
  int16_t v1814 = UINT8_C(300);
  for (int i = 0; i < 10; i++) g_ps->in.arr[i & 3] = i;
  g_e1 = __builtin_clz(g_u | 1);
  g_st.bs12 &= UINT64_C(0xffffffffff);
  g_pd = g_efix << 63;
  double v1816 = g_d;
  g_c32 <<= ((1 << 15) ? (UINT64_MAX ? (1ULL << 40) : g_ps->m_i) : (g_u64 ? g_c32 : 31));
  (*g_fp_v)((sizeof(struct Big) << 3));
  uint32_t v1818 = (g_p1 - g_p2) / 2;
  enum Neg v1819 = E1_B;
  for (long i = g_ps->m_sz - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  g_ps->cbv((-1 >> 1));
  g_st.bu3 = g_st.bu1 ^ -1;
  g_uc = g_st.bs1 - g_c16;
  unsigned char v1823 = g_p1 - g_p2;
  g_wc = (g_sz < ((UINT32_C(1) < g_wc) | 255)) * ((g_puc[g_i] + g_i32) > g_ps->bu16);
  ssize_t v1824 = -g_sz;
  size_t v1825 = g_pend - g_p1;
  uint8_t v1826 = INT8_MIN;
  g_st.bu8 ^= g_s;
  for (ptrdiff_t i = 0; i < g_i; i++) g_us = i << 1;
  g_i64 = g_i32 << 7;
  size_t v1828 = (g_u64 >> 32);
  long long v1829 = UINT16_MAX;
  g_i64 &= (u'x' < g_i);
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  return 0;
}
__attribute__((unused)) static int8_t v1850_fn(double x) { return x & 0xff; }
__attribute__((unused)) static _Bool v1852_fn(float x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static size_t v1853_fn(double x) { return x; }
__attribute__((unused)) static int v1860_fn(unsigned x) { return x * 2; }
__attribute__((unused)) static char v1872_fn(long x) { return 300; }
void fn_32(void) {
  ssize_t v1830 = (ssize_t)((g_i16++)) + rf_s16((g_st.m_u <<= g_us));
  for (ssize_t i = g_i - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  g_st.m_c = ((*g_ps16 + g_st.bu1) < ({ unsigned long t_ = *g_pu; t_; }));
  g_u32 = __builtin_bswap16(g_us);
  g_sc = g_u32 % 7u;
  { short i = 0; do { g_f += i; } while (++i < g_sz); }
  uint8_t v1831 = INT_MIN;
  enum Fs v1835 = -1;
  for (uint8_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  g_st.m_sz = -(rf_s16(g_pp->in.v));
  if (g_f <= INT_MAX) g_i++;
  g_ps->m_s *= ((g_us--) < ({ int t_ = g_sa[2].m_s; t_ + 1; }));
  g_pi[-1] = g_ps->m_c;
  for (uint8_t i = g_i; i > 0; --i) g_sz = i;
  { unsigned char i = 10; while (i--) g_arr[i % 10] = g_sz - i; }
  g_i = 1.5;
  for (unsigned char i = 0; i < sizeof g_buf; i++) g_arr[i % 10] = g_sz - i;
  int64_t v1840 = (int64_t)((({ g_st.m_sz; }) ^ (g_st.bu31++))) / g_sa[g_sz].m_i;
  g_ubi65 = g_ll << 63;
  g_ubi65 -= ((g_ps->m_sz ? g_f : g_us) / (SIZE_MAX ? g_ld : *g_ps16));
  signed char v1841 = SYS_MIN(g_uc, 300);
  g_i32 /= g_d;
  g_ps->bu3 = !((--g_st.bu16));
  unsigned long v1842 = UINT8_C(255);
  size_t v1844 = 0x1p24;
  g_sc |= INT_MAX;
  g_f = g_i;
  enum Neg v1847 = (g_u8 << 8);
  g_ps->m_uc++;
  if (g_f >= 0) g_i++;
  g_st.m_uc = 0x1.000002p0;
  *g_ps16 = ((g_cf + 1.0) - (g_ps->m_i ? (g_i ? g_st.bs5 : 255) : (g_st.bu16 ? FS_N : g_arr[-1 + 2])));
  g_u64 = __builtin_ffs(g_i);
  int v1851 = __real__ g_cd;
  short v1854 = UINT_MAX;
  long long v1855 = -4wb;
  char16_t v1856 = g_l;
  wchar_t v1857 = g_wc + 1;
  size_t v1858 = &g_buf[8] - &g_buf[0];
  int8_t v1859 = g_i % 256;
  g_c16 = __builtin_ffs(g_i);
  g_c16 = g_st.bu31 ^ g_st.bu31;
  uint8_t v1861 = (uint8_t)(__builtin_bswap32(-1u)) + (g_i16 >> 1);
  union Un v1865 = { .c = g_sz };
  g_uc = 1 << g_st.bu3;
  for (ssize_t i = 0; i < g_i; i++) g_sz = i;
  g_u16 = g_st.bu3 - g_st.bs12;
  g_pp->in.v = g_fp_uc((g_st.bs1 * g_st.bu1));
  g_sa[g_i].m_uc ^= g_i;
  g_uc = ++g_st.bu31;
  struct St v1867 = { .m_c = g_l, .m_uc = ({ g_ubi65; }), .in = { .arr = { ((g_i8 >> 7) ? g_d : g_ld), ((long double)((g_ps->m_f - g_ld))) } }, .bu3 = ((float)(1e-50)) };
  g_u = g_c16 << -1;
  g_u64 = g_sz % sizeof(long);
  g_uc <<= 200;
  if (g_ps->m_f >= UINT64_MAX) g_i++;
  return;
}
__attribute__((unused)) static enum Neg v1877_fn(unsigned x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int8_t v1887_fn(char x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static int v1898_fn(int x) { return x + 1; }
__attribute__((unused)) static uint16_t v1900_fn(unsigned char x) { return x ? 255 : 256; }
__attribute__((unused)) static long long v1909_fn(int64_t x) { return (x > 0) ? x : -x; }
short fn_33(void) {
  g_ps->bs5 = !(__builtin_abs(g_i16));
  g_st.m_us = g_st.bs12 + g_c16;
  unsigned char v1876 = g_f;
  g_c16 = ({ _BitInt(3) t_ = g_efix; t_ * 2; });
  g_ps->bu3 &= ((g_wc ^ 0xffff) << g_i);
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] | 2;
  long v1878 = EOF;
  g_eneg += g_ps->bu3;
  long long v1879 = (long long)(((g_ps->m_f - 1e-50) + (g_st.bu3--))) / ({ size_t t_ = (g_efix - g_st.m_i); t_; });
  g_eneg <<= (((g_ps->in.arr[1] > g_i64) | 3) + ~(65536));
  int16_t v1880 = (int16_t)(({ char16_t t_ = (E1_A - -128); t_; })) + INT64_C(1);
  g_s = g_s % -256;
  g_us = g_u64 % 255;
  g_ssz *= g_st.m_us;
  take_u(((long double)(((double)(0.1L)))));
  _BitInt(12) v1881 = 3uwb;
  g_sa[1].bu8 = (((int)sizeof(POS_C) != 1) << 3);
  _Bool v1882 = CHAR_MAX;
  _Bool v1884 = g_f + 0.5f;
  _Complex double v1885 = __real__ g_cd;
  _BitInt(128) v1886 = 4;
  g_st.m_us |= ((g_st.m_i |= false) * g_efix);
  g_u8 = g_wc--;
  *g_puc = __builtin_sqrtf(sys_fabsf(g_ps->m_d));
  uint64_t v1888 = g_i64;
  wchar_t v1889 = g_i % 10;
  char v1890 = offsetof(struct St, m_sz);
  *g_ps16 = (200 | g_u32);
  _Bool v1891 = (_Bool)((((g_ps->in.arr[-1 + g_i] * g_pp->in.v) > (++g_uc)) << 3)) - (g_cf + 1.0);
  uint8_t v1892 = sizeof(struct Big);
  g_ull = __builtin_ffs(g_i);
  for (unsigned i = 0; i < g_ps->m_sz; i++) g_us = i << 1;
  int64_t v1893 = g_len;
  ssize_t v1894 = sys_bswap16(g_u);
  long v1895 = sys_bswap16(g_u);
  g_sa[1].bu8 = (++g_sc);
  g_ps->in.arr[-1 + g_i] >>= (({ _BitInt(3) t_ = g_pd; t_; }) <= (*g_pu ? (UINT64_C(0xffffffffff) ? g_st.m_uc : g_st.bu8) : (NEG_A ? g_ps->bu3 : (255 & -1))));
  long long v1896 = sys_strlen(g_str);
  g_st.m_l = __builtin_sqrtf(g_ps->m_d);
  g_i8 = g_u16 - g_s;
  signed char v1897 = (signed char)(g_i64) * g_i16;
  _BitInt(12) v1899 = (g_u > 3) ? (0 ? ((g_u > 3) ? 0 : g_s) : g_b) : (0 ? UINT_MAX : (1 ? g_eneg : g_u8));
  unsigned char v1901 = g_i;
  unsigned long v1902 = SYS_HI(g_u);
  unsigned _BitInt(1) v1903 = -4wb;
  g_ps->bu16 = ((long double)(g_u));
  g_i = g_d;
  _Complex double v1906 = __real__ g_cd;
  g_st.bw40 *= (g_st.bu8 << 24);
  g_l /= 300;
  float v1907 = SYS_MIN(g_uc, 300);
  g_s = g_b % -2;
  g_ps->in.arr[g_uc] = (__builtin_ctzll(*g_ps16 | 1) <= __builtin_parity(g_pp->in.v));
  unsigned char v1908 = SYS_HI(g_u);
  g_i = true + 1;
  return 0;
}
__attribute__((unused)) static unsigned v1912_fn(unsigned x) { return x ? 255 : 256; }
__attribute__((unused)) static long long v1921_fn(int64_t x) { return x >> 8; }
__attribute__((unused)) static _Bool v1926_fn(double x) { return 1.5; }
__attribute__((unused)) static enum Neg v1932_fn(size_t x) { return x >> 8; }
__attribute__((unused)) static int v1945_fn(int x) { return x; }
__attribute__((unused)) static long long v1949_fn(unsigned x) { return x; }
unsigned char fn_34(void) {
  char32_t v1911 = g_c32;
  for (size_t i = 0; i < g_l; i++) g_buf[i] = i;
  g_sa[2].m_s = ((g_f + g_st.m_us) + INFINITY);
  enum Fs v1916 = -1;
  if (g_d > 2147483647) g_i++;
  g_st.m_s = g_uc ^ g_st.bs12;
  if (g_f > 0) g_i++;
  g_st.bu8 = g_sc ^ g_sc;
  ssize_t v1922 = UINT_MAX;
  unsigned long v1923 = SYS_MAX(g_i, 255);
  char32_t v1924 = WCHAR_MAX;
  long long v1925 = g_bi12;
  g_ul |= g_ps->m_s;
  unsigned _BitInt(65) v1927 = (unsigned _BitInt(65))(HUGE_VALF) / INT_MIN;
  g_st.bs1 /= __builtin_labs(g_ps->m_i);
  g_e1 = g_u8 << 31;
  g_i16 = (g_ps->m_sz == UINT32_C(1)) - (~(SYS_MIN(g_sa[g_i].m_uc, g_c32)) <= +('\0'));
  g_ps->m_s = g_u64;
  int64_t v1928 = g_i * g_sz;
  char v1929 = WCHAR_MIN;
  unsigned _BitInt(65) v1930 = 3uwb;
  g_st.m_l ^= g_st.bu8;
  *g_ps16 = (__builtin_clrsb(32) + (UINT32_C(1) - g_sc));
  int64_t v1931 = g_i;
  g_c16 = g_b + g_b;
  *g_ps16 *= 1e-50;
  g_ps->cbv(SYS_MIN(+(g_ps->bu3), ({ int t_ = u8'a'; t_ + 1; })));
  for (ssize_t i = 0; i < 10; i++) g_arr[i % 10] = g_sz - i;
  char32_t v1934 = g_i * g_sz;
  float v1935 = UINT8_C(255);
  g_i8 = __builtin_expect(g_l, 0);
  g_pd = g_i8 / 256;
  _Complex double v1936 = g_cd * 2;
  size_t v1937 = sys_bswap16(g_u);
  enum Fs v1941 = 32767;
  g_us = g_st.bu1--;
  char32_t v1942 = 1 ? ((g_u > 3) ? (0 ? g_e1 : g_u16) : g_i64) : (g_l < 0 ? g_i32 : (g_sz ? 0 : g_ull));
  short v1943 = u'\xff';
  enum Neg v1944 = g_sz / 2;
  g_i16 = ((({ sizeof(g_arr) / sizeof(g_arr[0]); }) >> 0) >= ({ int t_ = ((g_st.m_sz < g_b) - 2); t_ + 1; })) - (({ g_str[g_sz]; }) <= g_i);
  g_bi12 ^= g_ps->m_s;
  float v1946 = g_i;
  g_sa[1].bu8 = ((uintptr_t)(15));
  g_i = 3.0;
  { unsigned char i = 0; do { g_uc = i; } while (++i < g_l); }
  g_bi12 = g_u32 >> sizeof(int);
  long v1950 = &g_buf[8] - &g_buf[0];
  ssize_t v1951 = g_i * g_sz;
  _Complex float v1952 = g_cd;
  uint16_t v1953 = UINT8_C(300);
  enum Fix v1956 = NEG_A;
  g_ps->bu16 = 0.5;
  uint16_t v1958 = g_i64;
  vari(0, g_ps->m_c, g_ps->bu3);
  return 0;
}
__attribute__((unused)) static long long v1997_fn(char x) { return (x > 0) ? x : -x; }
void fn_35(void) {
  g_st.m_i = ((g_i16 += -1u) ? g_f : *g_pi);
  long long v1959 = (_BitInt(12))g_i;
  for (unsigned char i = g_sz - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  g_wc = ((E1_B > (g_i8 |= g_ps->in.arr[g_uc])) > g_s) << (PTRDIFF_MAX == (*g_fp_s)(((g_ps->m_uc == g_st.bs5) + g_i8)));
  g_pi[-1] = (1 << 15);
  g_us = g_st.bs5 | g_b;
  g_i16 = g_st.bu1 / 4;
  g_eneg = -1;
  g_efix = g_i >> 15;
  size_t v1964 = (g_p1 - g_p2);
  short v1965 = WCHAR_MAX;
  union Un v1969 = { .l = g_ps->m_i };
  char v1972[] = { (g_ld - (g_u32 ? (g_ll ? '\x80' : INT64_MIN) : (g_sc ? g_ll : 2))), 300, [3] = (g_ps->m_sz &= (g_ps->in.arr[1] = g_sa[g_i].m_uc)) };
  enum E1 v1976 = g_l;
  enum Fs v1977 = (enum Fs)((0x1p63 * 0x1.000002p0)) + ((_BitInt(3))(g_ps->m_s));
  g_st.bu8 <<= ((UCHAR_MAX ^ 0xff) - (1000 + g_s));
  *g_puc = g_e1;
  int v1978 = (_BitInt(12))g_i;
  size_t v1979 = (char *)g_ps - (char *)g_sa;
  g_u64 = __builtin_choose_expr(1, 300, 2);
  if (g_d == 16777216) g_i++;
  uint8_t v1982 = true;
  int v1983 = (int)(((uintptr_t)(__builtin_constant_p(g_i64)))) + 32767;
  if (g_d <= g_ll) g_i++;
  if (g_f == 1e10) g_i++;
  int16_t v1988 = (g_p1 - g_p2);
  uint32_t v1989 = g_p1 - g_p2;
  uint16_t v1990 = g_sz / 2;
  long double v1991 = (-(g_sa[2].m_s ? g_ld : FIX_A));
  float v1993 = INT_MIN;
  unsigned v1994 = sizeof(long) * g_i;
  long double v1995 = 1.0L;
  g_sc = g_u16 >> 1;
  unsigned long long v1998 = (unsigned long long)(((255 & -1) ? (g_st.bu1 ? *g_puc : (PTRDIFF_MAX / -4)) : ((g_eneg >> 31) ? (g_wc++) : (g_st.bu31++)))) + ((uintptr_t)((g_l < g_puc[g_i])));
  g_st.bu3 = g_st.bu8 | g_s;
  unsigned _BitInt(1) v1999 = g_ubi65 >> 60;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] | 2;
  g_st.m_l = (g_st.m_c += g_st.m_c);
  for (int i = 0; i < sys_strlen(g_str); i++) g_s = i * 2;
  g_i = 3.0;
  unsigned short v2002 = SYS_ABS(-300);
  g_c16 = g_b - g_b;
  g_st.m_us ^= __builtin_bswap64((1 << 8));
  g_ps->m_i = __builtin_inff();
  float v2004 = INT16_MIN;
  g_st.m_u = -(g_u);
  g_ps->m_f = g_ld;
  { short i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < sys_strlen(g_str)); }
  uint8_t v2008 = '\0';
  g_b &= 0x7f;
  --g_st.m_s;
  _Bool v2009 = g_cd * 2;
  short v2010 = true;
  unsigned char v2012 = 65504.0;
  g_efs = __builtin_bswap32(g_u);
  *g_puc += g_uc;
  short v2013 = 1 ? (g_i ? (g_b ? g_us : g_ssz) : g_i16) : (g_l < 0 ? g_l : (g_i ? g_ubi65 : g_c16));
  char v2015[] = { 0x80000000, 32768, [3] = g_d };
  g_bi12 = (g_ps->m_sz <= ((INT_MIN >= g_ps->in.arr[-1 + g_i]) ? (((unsigned _BitInt(65))(g_u16)) ? (g_us ? (*g_puc ? g_ps->m_sz : sizeof(int)) : (INT64_MIN ? g_pp->in.v : g_u)) : (--g_i16)) : (g_ps->bu3 ? (g_bi12 & *g_pi) : ((unsigned long)(g_b))))) * (((g_st.m_us == (g_i32 ? (INT16_MIN ? g_l : sizeof(g_arr) / sizeof(g_arr[0])) : (g_puc[g_i] ? 64 : offsetof(struct Big, tail)))) << 255) == ((((char32_t)(u8'a')) == g_sc) << g_ul));
  return;
}
