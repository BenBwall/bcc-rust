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
extern __int128 g_i128; extern unsigned __int128 g_u128;
static uintptr_t v6 = 0 ? 100 : 4294967296;
static short v8[] = { UINT16_MAX, L'\xffff', UINT16_MAX };
static intptr_t v17 = 64 + sizeof(int);
static struct St v22 = { .m_uc = 4294967296, .bu3 = EOF, .bs5 = USHRT_MAX, .in.arr = { [1] = UINT64_MAX } };
static struct Pair v27 = { .a = 255uwb, .in = { .b = (1 << 7) } };
static struct St v34 = { .m_uc = 32767, .bu3 = 32767, .bs5 = U'\x10000', .in.arr = { [1] = L'\xffff' } };
static float v42 = sizeof(int) ? PTRDIFF_MAX : offsetof(struct St, m_l);
static size_t v48 = 0 ? UINT32_MAX : UINT8_C(300);
static uint16_t v50[] = { UINT8_C(300), CHAR_MAX, UCHAR_MAX };
static intptr_t v59 = (1u << 31) / '\x80';
static __int128 v65 = INT8_MIN - (1u << 31);
static ptrdiff_t v71 = (1 << 15) + 1;
static char v74[] = { '\0', USHRT_MAX, INT8_MIN };
static float v83 = EOF * 65535;
static unsigned long v85 = 'a';
static struct St v94 = { .m_uc = (1ULL << 40), .bu3 = 0b1111, .bs5 = FS_N, .in.arr = { [1] = ~0 } };
static uintptr_t v97 = -128;
static unsigned short v103 = FIX_B;
static unsigned long v114 = 0 ? 0x7fffffff : FIX_B;
static short v116[] = { '\xff', 128, 128 };
static struct St v124 = { .m_uc = 'a', .bu3 = 1L, .bs5 = 128, .in.arr = { [1] = -128 } };
static struct Pair v129 = { .a = UINT32_C(1), .in = { .b = INT64_C(1) } };
static char v138 = 1 ? INT16_C(-1) : 100;
static struct St v142 = { .m_uc = 0xffffffff, .bu3 = 65535, .bs5 = 0xffffffffffffffff, .in.arr = { [1] = 65535 } };
static enum Neg v149 = '\x80' + 64;
static unsigned _BitInt(200) v151 = (1u << 31);
static uintptr_t v161 = SYS_NUL - LONG_MAX;
static double v168 = 1 ? (1u << 31) : 1ULL;
static struct Pair v171 = { .a = sizeof(int), .in = { .b = (1u << 31) } };
static enum Neg v180 = 0 ? true : sizeof(struct Big);
static struct Pair v183 = { .a = (1 << 8), .in = { .b = 127 } };
static struct St v190 = { .m_uc = offsetof(struct St, m_l), .bu3 = 'a', .bs5 = (1u << 31), .in.arr = { [1] = E1_A } };
static int8_t v194[] = { E1_A, 1, POS_C };
static char v200[] = { offsetof(struct St, m_l), UINT8_C(255), 300 };
static uint16_t v205 = L'\xffff';
static struct Pair v213 = { .a = sizeof(struct Big), .in = { .b = 1ULL } };
static unsigned _BitInt(200) v217 = -1u;
static unsigned short v223 = 1000;
static struct Pair v231 = { .a = (1 << 8), .in = { .b = 16 } };
static unsigned char v236[] = { '\xff', 0x1ff, -1 };
static uint64_t v241 = INT16_MIN;
static struct St v250 = { .m_uc = 0xffff, .bu3 = NEG_A, .bs5 = 2, .in.arr = { [1] = 0x7fffffff } };
static enum Neg v258 = sizeof(int) ? FS_N : 1wb;
static unsigned char v264 = 1 ? 0x1ff : offsetof(struct St, m_l);
static unsigned _BitInt(200) v269 = 15 / (1 << 7);
static char v272[] = { INT32_MAX, 'a', 0xfff };
static uint16_t v282 = 1 ? UINT64_C(0xffffffffff) : u'x';
static long v283 = 1u;
static struct Pair v291 = { .a = CHAR_MAX, .in = { .b = 1L } };
static char v296[] = { 'a', 0x7f, (1ULL << 40) };
static _BitInt(128) v306 = 1 ? 1 : 0xfff;
static struct Pair v309 = { .a = INT16_MIN, .in = { .b = -32769 } };
static int8_t v314[] = { 'a', offsetof(struct Big, tail), FS_N };
static struct St v322 = { .m_uc = INT16_MIN, .bu3 = UINT32_MAX, .bs5 = 1ULL, .in.arr = { [1] = INT8_MIN } };
static enum Fix v325 = FS_N;
static _BitInt(12) v335 = PTRDIFF_MAX + UINT32_C(1);
static unsigned _BitInt(200) v342 = 0 ? 256 : -1wb;
static struct St v346 = { .m_uc = true, .bu3 = E1_B, .bs5 = E1_B, .in.arr = { [1] = INT8_MAX } };
static enum Fs v349 = 1000;
static int8_t v356[] = { E1_B, SCHAR_MIN, UINT64_MAX };
__attribute__((unused)) static uint16_t v384_fn(size_t x) { return x >> 8; }
__attribute__((unused)) static enum Neg v389_fn(long x) { return x - '0'; }
__attribute__((unused)) static _Bool v403_fn(char x) { return 300; }
int fn_0(void) {
  { ptrdiff_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_l); }
  g_st.bs1 <<= (((g_st.m_c + E1_A) < (*g_pi >> 15)) << 3);
  g_ps->in.arr[g_uc] = ((-g_ps->m_d) - ((double)(*g_pi)));
  long long v361 = SYS_NUL;
  --g_st.bu3;
  (*g_fp_v)(FLT_MAX);
  _Bool v363 = g_d * 100;
  g_l /= ((long double)(g_uc));
  g_i = 1e10;
  if (g_ps->m_f > g_ll) g_i++;
  if (g_f <= 0x7fffffff) g_i++;
  g_ps->m_f = g_i;
  g_st.bs12 |= (g_wc <<= ((g_s < 0) + 2));
  g_sa[g_i].m_uc >>= __builtin_labs(~(g_c));
  float v372 = g_u128 >> 100;
  g_ll = __builtin_popcount(g_u);
  g_sa[g_sz].m_i >>= (g_ps->m_s + UINT64_MAX);
  if (g_d != 0) g_i++;
  g_st.bu31 <<= (({ int t_ = g_st.m_c; t_ + 1; }) ^ (++g_st.bu3));
  short v376[] = { (g_st.bu8--), INT64_MIN, [3] = __builtin_nanf("") };
  long v380 = SYS_ABS(g_i);
  float v381 = '\x80';
  ptrdiff_t v383 = (ptrdiff_t)(__imag__ g_cf) - sys_fabsf((g_st.bw40 ? g_ps->m_d : L'\xffff'));
  g_st.m_l = g_st.m_uc;
  g_st.m_us = (1.0f - __builtin_expect(g_uc, 0));
  short v385 = &g_buf[8] - &g_buf[0];
  double v386 = g_cf * g_d;
  { uint8_t i = 0; do { g_c = g_str[i]; } while (++i < g_len); }
  g_i128 = ({ unsigned long long t_ = *g_puc; t_; });
  for (unsigned char i = g_us; i > 0; --i) g_s = i * 2;
  g_uc = g_c16 + g_st.bu8;
  long long v387 = g_c == EOF;
  g_st.m_uc = g_st.bu3 - g_s;
  g_i32 = g_ull % 256;
  unsigned v388 = sizeof(struct Big);
  unsigned long v390 = 1 ? (g_l < 0 ? (g_b ? g_i64 : g_bi12) : g_ul) : (g_sz ? g_pd : (g_c ? g_ul : g_ull));
  int v391 = (char *)g_ps - (char *)g_sa;
  union Un v395 = { .c = (({ g_st.bs1; }) ? (g_e1 ? ((*g_ps16 >= INT8_MIN) << 255) : _Alignof(long double)) : ((UINT64_MAX / 3) ? (g_pi - g_arr) : g_ssz)) };
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] ^ g_uc;
  g_sz = g_e1 << 8;
  g_eneg = ({ intptr_t t_ = (g_ull <= g_st.bu3); t_ * 2; });
  ptrdiff_t v397 = (g_u64 >> 32);
  g_st.m_l -= (g_st.bu16--);
  unsigned v398 = 1 ? (0 ? (0 ? g_i32 : 300) : g_ssz) : (g_sz ? 255 : (g_b ? g_i16 : 0));
  int8_t v399 = (int8_t)(((g_p1 - g_p2) * +(g_st.m_s))) * (++g_st.bs5);
  _Bool v400 = g_b * 3;
  int v401 = (char *)g_ps - (char *)g_sa;
  for (ptrdiff_t i = g_l; i > 0; --i) g_f += i;
  g_i128 = ((g_ssz <<= g_s) == g_us) & (g_s > sys_strlen(g_str));
  g_b++;
  g_e1 = __builtin_expect(g_l, 0);
  g_ps->bs5 <<= 64;
  g_i = g_f;
  g_ps->m_c = ((g_st.bs1 = g_st.bs12) ? ((float)(INT8_MAX)) : (0x1.000002p0 / g_st.bs12));
  _Complex float v406 = g_cf * g_d;
  long double v407 = (g_u > 3) ? (1 ? (g_l < 0 ? g_pd : g_c16) : g_efs) : (g_i ? g_s : (g_c ? -129 : g_u32));
  g_ubi65 = (-((g_puc[g_i] % 3)) != (-1 ^ 1ULL)) * (__builtin_labs(~(g_i32)) == __builtin_bswap64(rf_s16(*g_pu)));
  return 0;
}
__attribute__((unused)) static int v410_fn(int64_t x) { return x + 1; }
__attribute__((unused)) static _Bool v423_fn(size_t x) { return x & 0xff; }
__attribute__((unused)) static unsigned char v443_fn(int x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned v454_fn(float x) { return x ? 255 : 256; }
void fn_1(void) {
  g_u8 = __builtin_choose_expr(1, 300, 2);
  short v408 = g_pend - g_p1;
  *g_pu = __imag__ g_cf;
  g_buf[g_i] = (g_sz += (SYS_MIN(g_st.m_sz, g_arr[-1 + 2]) + (g_uc &= g_buf[g_i])));
  { ssize_t i = 0; do { g_i += i; } while (++i < g_len); }
  unsigned long long v409 = SYS_ABS(g_i);
  g_l = g_u32 << 0;
  char v411 = u'a' + 1;
  for (uint32_t i = 0; i < g_i; i++) g_us = i << 1;
  g_ps->m_uc = (--g_wc);
  for (long i = sys_strlen(g_str); i > 0; --i) g_uc = i;
  ssize_t v412 = (ssize_t)(u8'a') * (g_ps->m_c / 0x1000000);
  { ptrdiff_t i = g_u; while (i--) g_ps->in.arr[i & 3] = i; }
  g_st.bu16 = g_i8 * g_sc;
  take_b(INT64_MIN);
  take_s((g_st.bu3 % -4));
  g_uc = ++g_c;
  enum Fs v416 = 40000;
  { int i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_l); }
  _Bool v417 = g_c - '0';
  enum Fs v418 = (enum Fs)((FIX_A & (g_pd - (g_c16 |= 7)))) - (((((g_ps->m_uc > 0x7fffffff) << 255) < ((LLONG_MIN > 63) | 8)) | 255) + ({ rf_uc(65535); }));
  if (g_f == 16777217) g_i++;
  double v421 = g_i128 >> 64;
  long v422 = SYS_MAX(g_i, 255);
  g_ps->in.arr[-1 + g_i] ^= ((uint32_t)(((g_s / g_uc) % -4)));
  g_ps->m_f = g_sz;
  uint64_t v426 = g_ssz;
  struct St v427 = { .m_c = ((((*g_fp_s)(1u) > (++g_st.bs12)) < (((int32_t)(g_sa[g_i].m_uc)) << 0)) + 1), .m_uc = (rf_s16((1u << 31)) ? g_d : g_ps->in.arr[-1 + g_i]), .in = { .arr = { __builtin_ctzll(__builtin_parity((g_u16 - L'\xffff')) | 1), ((g_ssz ? (0x80000000 ? sys_lo8(g_st.m_i) : (0xffffffffffffffff <= g_st.m_uc)) : ((0xffffffff | g_bi12) ? (&g_buf[8] - &g_buf[1]) : g_st.bu8)) << 16) } }, .bu3 = (((LONG_MAX & g_c16) ? (g_i32 ? ((g_st.m_sz > g_ps->bu3) + 2) : 1u) : (g_b ? ({ unsigned long long t_ = g_st.bs1; t_; }) : 8)) >= !(~(g_st.m_sz))) };
  int v432 = g_ll;
  g_st.m_i = g_i16 | 2;
  unsigned char v433 = '\0';
  int64_t v434 = g_u8;
  g_ul = __builtin_classify_type(g_i);
  int v435 = UINT16_MAX;
  ptrdiff_t v436 = (char *)g_ps - (char *)g_sa;
  *g_puc += g_sz;
  _BitInt(128) v437 = (_BitInt(128))(UINT_MAX) * ((_BitInt(12))(((long long)(NEG_B))));
  uintptr_t v438 = g_u16;
  uint8_t v439 = g_sz / 2;
  g_st.m_s = g_c16 << g_uc;
  double v440 = g_cd * 2;
  char32_t v441 = g_u8;
  char16_t v442 = g_c32;
  g_uc = g_l % 256;
  unsigned long long v444 = (unsigned long long)(g_d) / ({ int t_ = _Alignof(long double); t_ + 1; });
  g_b++;
  struct Pair v448 = { __builtin_fabs(g_ps->m_f), { (((g_c ? g_ps->m_f : (double)0.1f) * g_d) * (double)0.1f) } };
  _BitInt(3) v451 = 1 ? (g_b ? (0 ? g_u : g_sc) : g_ssz) : (g_sz ? g_ull : (g_i ? 1.5 : g_f));
  take_ll(__real__ g_cd);
  char32_t v452 = (char32_t)(((((g_ps->in.arr[-1 + g_i] ? (NEG_A ? offsetof(struct St, m_l) : g_efs) : (g_st.bs5 ? USHRT_MAX : g_st.m_i)) << 3) == ((__int128)(g_bi12))) * 255)) + g_d;
  long long v453 = g_ll;
  *g_ps16 -= 0x1ff;
  g_sa[1].bu8 = ((g_ps->in.arr[-1 + g_i] |= g_ps->bu3) ? (g_str[g_sz] ? g_st.m_s : (g_i16 + g_st.m_sz)) : ((--g_st.bu1) ? (NEG_A > (--g_st.bw40)) : (__builtin_abs(g_st.bu16) / 7)));
  *g_pu = __builtin_floor(g_ps->m_f);
  g_u128 = g_c16 % (g_u | 1);
  _Bool v456 = 2147483647.0;
  return;
}
__attribute__((unused)) static size_t v482_fn(double x) { return x >> 8; }
__attribute__((unused)) static short v495_fn(double x) { return x ? 255 : 256; }
__attribute__((unused)) static long long v503_fn(double x) { return x >> 8; }
short fn_2(void) {
  int v457 = '0' + g_i % 10;
  g_ps->m_uc &= -1;
  g_uc = g_b ? 255 : 256;
  unsigned char v459 = 4;
  g_i = 2.5f;
  intptr_t v462 = (intptr_t)((1e308 + g_d)) * __builtin_abs(g_st.m_sz);
  g_ps->m_c = (LLONG_MIN ? g_ld : g_sa[g_sz].m_i);
  struct St *v467 = &(struct St){ .m_s = g_ps->m_u, .bs5 = (0x1p-150 * g_f) };
  { short i = g_ps->m_sz; while (i--) g_us = i << 1; }
  int16_t v468 = true;
  double v469 = g_cd * 2;
  { int i = 0; do { g_uc = i; } while (++i < 10); }
  unsigned short v470 = sys_strlen(g_str);
  g_us = g_b * 255;
  g_sa[g_i].m_uc ^= 0x100;
  enum E1 v472 = (g_u16 << 8 | g_u8);
  size_t v473 = (size_t)((g_s |= 32768)) + sys_fabsf(-0.0);
  int32_t v474 = CHAR_MAX;
  unsigned v475 = sizeof(struct Big);
  g_uc = g_b ? 255 : 256;
  uint16_t v477 = (uint16_t)(+(1)) - __real__ g_cd;
  g_st.bu1 >>= 65536;
  size_t v479 = g_f + 0.5f;
  g_pp->in.v = g_ul;
  unsigned _BitInt(1) v480 = 2048;
  unsigned long v481 = SYS_MIN(g_uc, 300);
  for (long i = 10 - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  float v483 = g_u128 * 2;
  enum E1 v484 = (enum E1)((++g_u16)) + (INFINITY - g_ld);
  uint16_t v485 = EOF + g_i;
  g_sa[g_i].m_uc ^= g_c;
  uint64_t v486 = (g_u32 & 0xffff);
  int8_t v487 = (int8_t)(-((1u << 31))) * ({ g_c; });
  unsigned __int128 v488 = (unsigned __int128)((g_buf[g_sz] >> 32)) * ((unsigned _BitInt(65))(1000));
  struct Pair v491 = { (g_ps->in.arr[-1 + g_i] |= UCHAR_MAX), { (int)sizeof(g_uc) } };
  ssize_t v494 = g_sz * 2;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  char16_t v496 = u'\xffff';
  double v497 = g_i8;
  if (g_f >= 16777216) g_i++;
  for (uint8_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  g_st.bu8 /= g_pi[-1];
  g_i = true + g_b;
  int v502 = 4;
  g_ps->m_u |= (g_ul += g_i64);
  char v504 = g_wc;
  *g_puc += 1;
  { ptrdiff_t i = g_u; while (i--) g_u = i; }
  unsigned _BitInt(1) v505 = -1;
  g_sa[g_sz].m_i *= (g_st.bu8 ? (g_sa[1].bu8 ? g_u : 0b1111) : (g_st.m_u ? g_pi[-1] : 1wb));
  g_u128 = 0xff >> 1;
  uint32_t v506 = g_pi - g_arr;
  wchar_t v507 = "\xff"[0];
  g_i = ({ char16_t t_ = sys_fabsf(0.5); t_ * 2; });
  _Complex double v508 = g_cf;
  g_f = g_ld;
  g_b = __builtin_choose_expr(1, 300, 2);
  return 0;
}
__attribute__((unused)) static int8_t v524_fn(double x) { return x + 1; }
__attribute__((unused)) static float v569_fn(size_t x) { return x - '0'; }
short fn_3(void) {
  int16_t v511 = sizeof(struct Big) * 1000;
  if (g_f <= 16777216) g_i++;
  unsigned _BitInt(1) v514 = g_bi12 * g_bi12;
  char v515 = UINT8_C(300);
  g_sa[1].bu8 = (((1ULL == 0x7fffffff) >= (g_st.bs5--)) << 255);
  char v516 = g_sz ? (g_sz ? (g_b ? g_pd : g_eneg) : g_i128) : (g_b ? g_u16 : (0 ? g_pd : g_i32));
  g_d = DBL_MAX;
  g_f = g_u;
  g_i -= (((uint32_t)(100)) * __builtin_choose_expr(1, g_sc, 0));
  double v521 = g_d;
  g_ubi65 = __builtin_choose_expr(1, 300, 2);
  char16_t v523 = g_sz * 2;
  char32_t v525 = g_c16;
  char v526 = INT64_MAX;
  g_efix = g_efix + 1;
  struct St *v535 = &(struct St){ .m_s = ((UCHAR_MAX - g_ps->m_i) ? (g_ps->m_i ? PTRDIFF_MAX : ((int8_t)(USHRT_MAX))) : ((g_st.m_l * g_s) ? ({ unsigned t_ = g_i32; t_; }) : g_ps->m_uc)), .bs5 = g_ps->bu3 };
  uintptr_t v536 = g_i * g_sz;
  g_f = g_d;
  unsigned long v539 = SYS_MIN(g_i, g_sz);
  unsigned short v540 = INT8_MIN;
  g_eneg = __builtin_choose_expr(1, 300, 2);
  g_ps->in.arr[1] = g_sa[g_i].m_uc;
  _Complex float v541 = g_d;
  g_ubi65 = __builtin_ffs(g_i);
  enum Fs v545 = 32767;
  size_t v546 = g_p2 - g_p1 + 1;
  g_sa[g_sz].m_i = __builtin_expect(g_uc, 0);
  if (g_d > 2147483647) g_i++;
  g_st.bs12 = g_st.bu3 << g_st.bu8;
  unsigned short v549 = g_c == EOF;
  g_st.bs12 += 1;
  { uint8_t i = 0; do { g_sz = i; } while (++i < g_sz); }
  unsigned _BitInt(1) v550 = (unsigned _BitInt(1))(g_i64) * (1 << 7);
  int8_t v551 = g_len;
  for (uint8_t i = g_l; i > 0; --i) g_us = i << 1;
  ptrdiff_t v552 = g_i ? ((g_u > 3) ? (g_c ? g_i16 : g_ubi65) : g_us) : (g_sz ? 1.5 : (g_sz ? g_eneg : g_us));
  g_eneg = g_i16 % 16;
  g_ps->in.arr[-1 + g_i] -= ((unsigned short)(__builtin_labs(g_c)));
  unsigned long long v553 = (unsigned long long)(g_ps->m_u) - 4294967295.0;
  int v554 = (int)((++g_sc)) / ((INT64_C(1) | g_st.bs1) ? ((UINT8_C(300) ? (g_st.m_s ? ~0 : 100) : (g_st.bu1 ? INT8_MAX : g_us)) ? (UCHAR_MAX % -4) : g_i8) : (true ? g_ps->bs5 : (g_pp->in.v = g_ps->m_i)));
  unsigned _BitInt(65) v555 = -4wb;
  g_f -= (((g_ul % 10) >= ((int)(INT8_MIN))) << 2);
  g_b += ({ (255uwb << 64); });
  unsigned _BitInt(65) v556 = (_BitInt(12))g_i;
  g_d = g_i;
  if (g_ps->m_f >= 1e10) g_i++;
  *g_puc += g_uc;
  unsigned long long v561 = g_ll * g_ll;
  char16_t v562 = U'\x10000';
  union Un v566 = { .f = (g_f - g_ps->m_f) };
  for (unsigned char i = 0; i < g_us; i++) g_ps->in.arr[i & 3] = i;
  g_i32 -= ((float)0.1 * g_ps->m_f);
  g_ps->m_u ^= g_us;
  int16_t v568 = SYS_ABS(g_i);
  g_pd = ((((-1 >> 1) & CHAR_BIT) << 3) <= ((enum Neg)((g_us++)))) | ((((++g_u8) >= (g_u16 & g_st.bs5)) - 256) <= (g_st.bs1++));
  unsigned v570 = offsetof(struct St, m_sz);
  g_i = g_eneg * 1;
  for (ssize_t i = 0; i < g_l; i++) g_i += i;
  return 0;
}
__attribute__((unused)) static _Bool v583_fn(unsigned x) { return x % 10; }
__attribute__((unused)) static uint16_t v584_fn(long x) { return x + 1; }
__attribute__((unused)) static long long v587_fn(unsigned x) { return x + 1; }
__attribute__((unused)) static _Bool v597_fn(char x) { return -1; }
__attribute__((unused)) static char v625_fn(int x) { return x * 2; }
__attribute__((unused)) static long long v628_fn(double x) { return x * 2; }
void fn_4(void) {
  short v575 = sys_lo8(g_i);
  _BitInt(128) v576 = 2048;
  struct Pair v579 = { LLONG_MIN, { UINT8_C(255) } };
  g_ps->m_i <<= g_i;
  for (short i = 0; i < g_l; i++) g_len = i + 1;
  g_arr[-1 + 2] = g_st.m_uc;
  char32_t v582 = (char32_t)(((unsigned _BitInt(65))(-1wb))) * E1_A;
  { ssize_t i = 0; do { g_uc = i; } while (++i < g_sz); }
  *g_puc += g_sz;
  g_st.bu1 = g_u16 | g_c;
  g_ps->cbv(g_ps->m_c);
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  int32_t v585 = g_u64;
  g_i = g_st.bs5++;
  _Complex double v586 = g_d;
  ptrdiff_t v588 = INT64_MAX;
  { ssize_t i = 0; do { g_c = g_str[i]; } while (++i < g_len); }
  g_st.m_us <<= -129;
  _Bool v589 = UINT8_C(300);
  if (g_f != INT_MAX) g_i++;
  g_i = 1.5;
  size_t v595 = g_f;
  char32_t v596 = g_u8;
  { long i = 0; do { g_buf[i] = i; } while (++i < g_us); }
  g_ps->in.arr[g_uc] = (SHRT_MAX ? (g_ps->m_sz ? g_ull : 256) : (g_ps->in.arr[g_uc] ? INT_MAX : CHAR_MAX));
  long double v598 = 0x1p-150;
  int v600 = 'ab';
  wchar_t v601 = g_c;
  struct Pair v604 = { ((long double)(g_ps->m_i)), { g_s } };
  g_ps->in.arr[-1 + g_i] = (0xffff - 1);
  int v607 = g_u128;
  size_t v609 = 1.0;
  float v610 = sys_fabsf(0.1L);
  --g_st.m_c;
  g_f = g_f + 1;
  g_i = g_eneg < g_e1;
  g_l = __builtin_expect(g_l, 0);
  g_c++;
  g_f = g_ps->m_d;
  g_st.m_sz ^= ((g_u < 1u) * 3);
  g_c16 <<= g_st.m_sz;
  long v620 = (g_p1 - g_p2) / 2;
  unsigned char v621 = 'a' + 200;
  double v622 = g_i;
  g_st.m_l = -(L'\xffff');
  { unsigned char i = 0; do { g_c = g_str[i]; } while (++i < g_l); }
  g_e1 = g_pd / 16;
  uint64_t v623 = (g_p1 - g_p2);
  g_st.bu3 = g_st.bu8 << g_st.bu1;
  ptrdiff_t v624 = (g_p1 - g_p2) / 2;
  for (ssize_t i = sizeof g_buf; i > 0; --i) g_buf[i] = i;
  for (uint8_t i = g_i; i > 0; --i) g_c = g_str[i];
  g_i = NAN;
  g_i128 += 0x1p-1074;
  return;
}
__attribute__((unused)) static size_t v631_fn(char x) { return 300; }
__attribute__((unused)) static int8_t v632_fn(double x) { return x - '0'; }
__attribute__((unused)) static unsigned char v634_fn(unsigned char x) { return x & 0xff; }
__attribute__((unused)) static unsigned char v643_fn(char x) { return x + 1; }
__attribute__((unused)) static float v674_fn(int64_t x) { return (x > 0) ? x : -x; }
void fn_5(void) {
  ssize_t v629 = g_c == EOF;
  char16_t v630 = L'\xffff';
  g_ubi65 = g_u >> 1;
  g_l = g_i16 % g_uc;
  ptrdiff_t v633 = (g_u64 & 0xffffffffu);
  g_ssz = __builtin_signbit(g_f);
  g_i = ({ unsigned _BitInt(65) t_ = 2147483648.0; (t_ & 0xff); });
  g_ps->bu16 = ((unsigned _BitInt(200))(g_l));
  char32_t v635 = (char32_t)((-(g_sa[2].m_s ? g_d : g_st.bs12))) * 0x1ff;
  g_b = g_u32 >> 40;
  signed char v636 = '0' + g_i;
  unsigned v637 = SYS_MIN(g_i, g_sz);
  g_st.bu3 += ((float)(((double)(SIZE_MAX))));
  g_ps->in.arr[g_uc] ^= __builtin_clz(-(-32769) | 1);
  g_st.bu31 = g_i8 * g_st.bu16;
  g_l = (g_buf[g_i] <= (((0x1ff & FIX_A) == (g_c16 << 33)) - 3)) + (g_eneg != g_ps->in.arr[-1 + g_i]);
  g_ps->m_s = (g_i128 | ({ FIX_A; }));
  g_sc = g_ps->m_uc--;
  g_i64 = ({ int16_t t_ = (g_st.m_i ? (g_bi12 ? ((char)(g_ull)) : g_ps->in.arr[g_uc]) : ((USHRT_MAX * UINT8_C(300)) ? (g_st.bu8 <<= 0x7f) : (g_sa[2].m_s ^ g_c))); (t_ & 0xff); });
  g_st.m_u = ((-1u & g_st.m_s) < *g_ps16);
  g_ps->cbv(200);
  struct Pair v640 = { ((unsigned)(g_pd)), { (-1 >> 1) } };
  g_ps->m_c %= g_buf[g_sz];
  int16_t v644 = sizeof g_buf - 1;
  g_st.bu16 -= (g_ps->m_i % 2);
  g_i = g_b << 255;
  long double v646 = ((2 & false) ? ((g_ps->bu16 > g_i16) ? (32767 + g_st.m_l) : ((1wb < 0) << 2)) : (g_ps->m_u ? g_st.bu8 : g_u32));
  uintptr_t v648 = (int)g_sz - g_i;
  for (unsigned char i = 0; i < sys_strlen(g_str); i++) g_len = i + 1;
  long v649 = UINT_MAX;
  int v650 = u'\xffff';
  int8_t v651 = (int8_t)((g_cd * 2)) / FIX_A;
  signed char v652 = INT8_MIN;
  char v653 = sizeof(int) - 8;
  g_sc = ({ unsigned __int128 t_ = ((32768 * g_c32) ? g_d : UINT8_MAX); t_ * 2; });
  g_c32 = (g_st.m_sz < (~(g_c32) >> 32)) << (*g_ps16 >= sizeof(struct Big));
  unsigned char v654 = SYS_NUL;
  char v655 = (int)sizeof(struct Big);
  g_ps->bu16 |= g_u;
  g_i128 -= ((double)(g_sa[1].bu8));
  long long v656 = -4wb;
  float v658[] = { (g_i128 >> 8), offsetof(struct Big, tail), [3] = ((((unsigned _BitInt(1))(FIX_A)) != g_st.bu1) * g_i8) };
  int8_t v662 = g_len;
  int32_t v663 = (g_u32 & 0xffff);
  g_efs = ({ long long t_ = 3.4e38; t_ + 1; });
  unsigned char v665 = g_d * 100;
  enum Neg v666 = NEG_A;
  enum Fix v672 = FIX_B + 1;
  g_st.bw40 += ((0xfff >> 4) | (g_ps->in.arr[1] ? (INT8_MIN ? g_b : FIX_B) : ((-1 >> 1) ? g_ubi65 : g_arr[-1 + 2])));
  g_st.bw40 <<= __builtin_ctzll(((UINT8_C(255) < g_st.m_uc) * 3) | 1);
  g_pp->in.v = ((g_efix & g_st.m_i) ? ((--g_st.bu1) ? (g_st.m_u & false) : (4294967296 > FIX_B)) : ((++g_u8) ? (--g_st.bs5) : (g_st.m_sz >> 8)));
  g_i128 = __builtin_types_compatible_p(int, long);
  g_ps->cbv(((uint16_t)(g_s)));
  short v675 = L'x';
  unsigned char v676 = g_wc + 1;
  return;
}
__attribute__((unused)) static unsigned v699_fn(unsigned char x) { return x >> 8; }
__attribute__((unused)) static uint16_t v708_fn(char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static unsigned char v719_fn(double x) { return 300; }
__attribute__((unused)) static long long v722_fn(double x) { return x & 0xff; }
short fn_6(void) {
  struct Pair v679 = { g_ps->m_f, { ((long double)((-g_ld))) } };
  ssize_t v682 = PTRDIFF_MIN;
  g_sc *= g_wc;
  size_t v683 = UINT16_MAX;
  g_sa[g_i].m_uc = (32 ? (g_f * 16777217.0) : (g_ld * g_ld));
  __int128 v684 = g_ll;
  float v685 = SYS_MIN(g_uc, 300);
  enum Neg v686 = (enum Neg)(g_ps->cb(g_ubi65)) - ((g_e1 <= NEG_A) >> g_uc);
  { size_t i = g_i; while (i--) g_s = i * 2; }
  for (int i = sys_strlen(g_str) - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  unsigned _BitInt(200) v687 = g_ull;
  g_i16++;
  if (g_ps->m_f >= 2147483647) g_i++;
  (*g_fp_v)(0.0);
  g_i128 = (g_u64 >= (*g_fp_s)(g_c32)) - (((unsigned)((g_ps->in.arr[1] |= U'\x10000'))) == (~(g_pi[-1]) >> 0));
  long long v690 = SYS_HI(g_u);
  g_efs = ((32 / 2) < ((g_u16++) <= u'x')) ^ (g_st.bs5 == 15);
  size_t v692 = (-__builtin_huge_val());
  enum Fix v695 = g_i;
  float v697 = (-0.1f);
  unsigned short v700 = SYS_HTONS(g_i);
  if (g_d >= INT_MAX) g_i++;
  unsigned char v703 = '0' + g_i;
  g_i = INFINITY;
  unsigned __int128 v706 = (unsigned __int128)(((((uint32_t)(7)) == (255 & -1)) - 3)) + NEG_B;
  __int128 v707 = (__int128)((((unsigned long long)(g_ps->m_u)) <= (g_b--))) + (g_st.bs5 += g_c16);
  *g_pi = __builtin_sqrtf(g_f);
  uint64_t v709 = (g_p1 - g_p2);
  g_sz = ({ int8_t t_ = (g_fp_uc(INT_MIN) <= (g_p1 - g_p2)); t_ + 1; });
  g_e1 *= (--g_c);
  char v710 = u'a' + 1;
  *g_pi %= ((((1u << 31) << g_uc) <= (++g_st.bu1)) * 1);
  double v711 = 63;
  g_ubi65 = g_pd << 4;
  float v713 = g_d;
  char32_t v714 = g_wc + 1;
  g_c32 = g_sz % 10;
  enum Neg v715 = 1 ? (1 ? (g_i ? g_efs : -1) : g_bi12) : ((g_u > 3) ? g_pd : (1 ? g_us : g_c32));
  { ptrdiff_t i = g_i; while (i--) g_uc = i; }
  uint16_t v716 = (uint16_t)((((uint8_t)(g_uc)) / (g_i | 1))) - ((g_st.bu3 ? g_ld : (float)0.1) / (g_ps->m_f + g_d));
  char32_t v717 = L'a' - 1;
  unsigned char v718 = 'ab';
  take_i(g_us);
  g_bi12 = __builtin_clz(g_u | 1);
  g_e1 += g_ld;
  uint64_t v720 = (g_p1 - g_p2);
  g_efs -= g_ll;
  g_s = __builtin_ffs(g_i);
  g_l = 1 << 63;
  g_pi[-1] = ((g_ps->m_uc <<= g_i16) * g_ssz);
  g_uc = g_b ? 255 : 256;
  g_u8 = ({ char16_t t_ = (double)0.1f; t_ + 1; });
  for (unsigned i = 0; i < g_u; i++) g_arr[i % 10] = g_sz - i;
  g_sa[g_sz].m_i *= ~((g_st.bs1 |= g_st.bw40));
  g_ps->cbv(((g_sa[2].m_s | g_ps->m_c) ? ((float)(-2147483649.0)) : (g_ssz ? (g_i128 ? g_ll : g_st.bs5) : (0xffff ? INT16_C(-1) : g_i64))));
  long double v723 = false;
  return 0;
}
__attribute__((unused)) static _Bool v736_fn(int x) { return x * 2; }
__attribute__((unused)) static int v755_fn(int x) { return x; }
__attribute__((unused)) static enum Neg v767_fn(int x) { return x - '0'; }
unsigned char fn_7(void) {
  g_bi12 = __builtin_ffs(g_i);
  for (uint8_t i = g_us; i > 0; --i) g_buf[i] = i;
  { uint32_t i = g_i; while (i--) g_len = i + 1; }
  g_u8 = g_sz / (g_u | 1);
  g_u64 = g_u64 % 256;
  g_i = INFINITY;
  g_i16 ^= ({ int t_ = ((-1u < U'\x10000') + 2); t_ + 1; });
  int v727 = g_ll;
  g_st.m_c += g_f;
  size_t v728 = sizeof g_buf - g_len;
  g_b++;
  float v730 = (g_pd ? ((g_pd | (255 & -1)) ? g_buf[g_i] : ((__int128)(g_e1))) : (__builtin_bswap16(g_st.bu31) ? U'\x10000' : ((int64_t)(g_puc[g_i]))));
  unsigned char v733 = g_f + 0.5f;
  unsigned char v734 = g_c == EOF;
  uint32_t v735 = (int)g_sz - g_i;
  double v737 = g_ll;
  { uint32_t i = g_l; while (i--) g_u = i; }
  { uint32_t i = 0; do { g_u = i; } while (++i < sys_strlen(g_str)); }
  g_fp_v(((unsigned long long)(L'\xffff')));
  signed char v738 = 'ab';
  g_ps->m_d -= ((g_pi[-1] &= g_efs) ? ((double)(g_i16)) : sys_getc());
  g_b &= 2;
  g_st.bu16 ^= (((signed char)(g_puc[g_i])) >> 0);
  unsigned short v740 = 0 ? (g_b ? (g_i ? g_ull : g_i64) : 1u) : (g_sz ? g_i32 : (1 ? -1 : 1u));
  g_u16 -= (sys_tolower(g_c) | ({ g_i32; }));
  struct Pair v743 = { g_ps->m_u, { g_uc } };
  g_ul = g_wc >> g_i;
  g_st.bu3 %= 8;
  g_u8 = g_st.bs12--;
  g_st.m_s = g_i8 ^ 4;
  unsigned long v746 = EOF;
  g_sa[g_sz].m_i *= (((0x80000000 != 300) >= U'\x10000') << 3);
  g_i128 = ({ _BitInt(128) t_ = (g_ps->in.arr[g_uc] ? (SCHAR_MIN ? SYS_HI(65536) : ({ int t_ = UINT64_C(0xffffffffff); t_ + 1; })) : ((++g_st.bu31) ? ((intptr_t)(g_ps->bu16)) : __builtin_constant_p(g_st.bs1))); (t_ & 0xff); });
  char32_t v747 = g_sz + g_i;
  for (short i = 0; i < g_sz; i++) g_ps->in.arr[i & 3] = i;
  g_i = g_s++;
  uintptr_t v748 = g_u64;
  g_sa[g_i].m_uc ^= ~g_uc;
  enum Neg v749 = g_e1;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] | 1;
  short v753 = (g_p1 - g_p2) / 2;
  long v754 = INT_MIN;
  g_i32 = (((g_buf[g_sz] <= 0xffffffffffffffff) >= (g_b >= FIX_B)) < (u'x' ? ((++g_sc) ? g_st.m_sz : g_wstr[g_i]) : ((g_b <= g_bi12) ? (0x1ff ? (g_st.m_c ? sizeof(g_arr) / sizeof(g_arr[0]) : INT_MIN) : (g_buf[g_sz] ? UCHAR_MAX : g_st.m_l)) : g_st.bs12))) - (0xfff > -1);
  uint64_t v757 = g_f;
  int v758 = (_Complex float)1.5;
  g_st.m_us = sizeof(g_arr) - 0x1ff;
  long long v759 = -1;
  g_wc = g_u / -256;
  int v760 = g_c - '0';
  for (unsigned i = g_ps->m_sz; i > 0; --i) g_us = i << 1;
  g_eneg = NEG_A | POS_C;
  g_buf[g_i] /= *g_ps16;
  short v766 = g_f;
  g_efs = g_uc % 256;
  g_st.m_uc = g_wc - g_uc;
  { ssize_t i = g_l; while (i--) g_uc = i; }
  g_efix = g_uc % 10;
  return 0;
}
__attribute__((unused)) static char v795_fn(char x) { return x ? 255 : 256; }
__attribute__((unused)) static unsigned v806_fn(unsigned char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static short v810_fn(unsigned char x) { return x; }
unsigned char fn_8(void) {
  long v768 = &g_buf[8] - &g_buf[0];
  if (g_ps->m_f < 16777216) g_i++;
  char v772 = g_cf;
  unsigned short v773 = INT_MIN;
  unsigned v774 = sizeof(int) * 100;
  unsigned short v775 = PTRDIFF_MIN;
  _Complex float v776 = g_i;
  unsigned short v777 = sys_lo8(g_i);
  g_i64 = (NEG_A >= (g_st.bs12--)) | ((g_ps->m_u >> 64) == (FIX_B | g_st.bu8));
  (*g_fp_v)(sys_tolower(g_c));
  g_c32 = g_eneg / 0x10000;
  float v778 = 2.0i;
  double v779 = ~(g_buf[g_sz]);
  uint8_t v781 = sizeof(struct Big);
  *g_pu = offsetof(struct Big, tail);
  unsigned short v782 = 0 ? (g_sz ? (g_sz ? g_sz : g_s) : g_b) : (g_i ? g_c32 : (g_c ? g_f : g_l));
  size_t v783 = g_pend - g_p1;
  g_sa[g_sz].m_i = g_sa[g_i].m_uc;
  enum Fs v787 = 32767;
  uint64_t v788 = g_pd;
  char v789 = INT_MIN;
  g_i32 = ({ long long t_ = g_ld; t_ + 1; });
  for (long i = g_l; i > 0; --i) g_sz = i;
  uint64_t v790 = g_i ? (g_i ? (0 ? g_wc : g_s) : g_sz) : (1 ? 300 : (g_b ? g_eneg : g_pd));
  enum Neg v791 = g_u64;
  g_i32 = g_b * g_i;
  g_ps->m_sz = (g_d * 4294967295.0);
  int v793 = g_ubi65;
  g_u8 = g_c % 16;
  char16_t v794 = g_c;
  g_i = true + 1;
  unsigned _BitInt(200) v797 = (unsigned _BitInt(200))(g_d) + !(*g_pu);
  uint64_t v798 = g_sz + g_i;
  g_i = g_st.bs12++;
  ptrdiff_t v799 = PTRDIFF_MIN;
  wchar_t v800 = WCHAR_MAX;
  { ssize_t i = sizeof g_buf; while (i--) g_us = i << 1; }
  g_st.bu1 = g_b | g_wc;
  unsigned char v801 = g_i ? (g_l < 0 ? (g_l < 0 ? g_efs : g_e1) : g_ull) : (1 ? g_ll : (g_i ? g_ssz : g_i8));
  g_st.bs12 = g_st.bu16 << g_st.bu1;
  g_wc = g_u8 / 0xff;
  signed char v802 = (signed char)((g_c16 <<= g_u)) + g_ps->m_d;
  int v803 = u'\xffff';
  ptrdiff_t v804 = (ptrdiff_t)(({ int t_ = g_ull; t_ + 1; })) - ((double)0.1f / g_d);
  short v805 = '0' + g_i % 10;
  g_s = g_c16 / g_u8;
  g_u32 ^= (LONG_MAX / -4);
  for (unsigned char i = g_l; i > 0; --i) g_f += i;
  g_i = g_ps->m_c++;
  if (g_ps->m_f != UINT64_MAX) g_i++;
  g_st.m_c = ((g_ps->m_uc != g_ps->m_uc) << g_ssz);
  g_st.m_us <<= ((g_sa[1].bu8 >= POS_C) | 256);
  unsigned v809 = (unsigned)(((__int128)(g_u8))) * ((double)(*g_ps16));
  unsigned _BitInt(200) v811 = g_ubi65 % 256;
  g_st.m_sz = rf_uc(_Alignof(long double));
  signed char v812 = sys_strlen(g_str);
  char v813 = (char)(g_f) / (-NAN);
  return 0;
}
__attribute__((unused)) static uint16_t v819_fn(int64_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static float v822_fn(int x) { return x ? 255 : 256; }
__attribute__((unused)) static enum Neg v831_fn(unsigned char x) { return 300; }
__attribute__((unused)) static int v841_fn(char x) { return x; }
__attribute__((unused)) static char v842_fn(int x) { return x >> 8; }
__attribute__((unused)) static unsigned char v844_fn(unsigned x) { return 1.5; }
__attribute__((unused)) static char v863_fn(int64_t x) { return x - '0'; }
int fn_9(void) {
  _BitInt(3) v814 = (_BitInt(12))g_i;
  enum Neg v815 = g_uc;
  for (uint8_t i = 0; i < g_len; i++) g_uc = i;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  unsigned short v820 = UINT8_C(255);
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  ptrdiff_t v821 = SIZE_MAX;
  for (size_t i = 0; i < g_sz; i++) g_c = g_str[i];
  g_u = g_u32 >> 15;
  enum E1 v823 = (int)g_sz - g_i;
  g_uc = ++g_st.bs12;
  g_sa[g_sz].m_i = __builtin_bswap32(g_u16);
  g_ps->bu16 = ({ int t_ = g_i; t_ + 1; });
  g_b = ({ uint8_t t_ = __builtin_sqrtf(0x1p64); (t_ & 0xff); });
  struct St *v828 = &(struct St){ .m_s = (g_ps->m_d + 1.5), .bs5 = (u8'a' ? g_ld : g_uc) };
  int v829 = (int)((g_us - NEG_B)) - g_f;
  g_pi[-1] = (g_st.bw40 ? (NEG_B ? 0xff : g_buf[g_i]) : (g_st.m_sz ? 'a' : g_i128));
  float v830 = g_i128 + g_u;
  g_pd = g_sz / 255;
  size_t v832 = g_p1 - g_p2;
  for (unsigned i = 0; i < g_i; i++) g_u = i;
  g_ll *= (g_st.bu3--);
  _Complex double v833 = (_Complex float)1.5;
  ssize_t v834 = SYS_MIN(g_uc, 300);
  g_f = 16777217.0;
  g_i = 3.0;
  long double v839 = 16777216.0;
  g_c = g_st.bs1--;
  g_st.bu1 <<= (g_p1 - g_p2);
  g_st.bu3 %= ((unsigned long long)(LLONG_MIN));
  for (ptrdiff_t i = 0; i < g_len; i++) g_c = g_str[i];
  g_sa[g_i].m_uc ^= 0xff;
  g_sc /= (0x1p64 * g_ld);
  float v843 = (_Complex float)1.5;
  g_ps->m_u -= (-g_d);
  g_pd = (UINT8_C(300) > ((uint64_t)(g_buf[g_i]))) + (0b1111 > (g_pd ^ UINT8_C(255)));
  int8_t v845 = g_ssz;
  g_st.bs1 <<= __builtin_ctzll(0 | 1);
  int v846 = INT8_MIN;
  g_f = (-2147483647.0);
  unsigned char v849 = INT64_MAX;
  g_u32 -= ((long double)(false));
  g_st.m_u = (*g_fp_s)(g_u16);
  unsigned _BitInt(65) v850 = 1 ? (g_sz ? (0 ? 0 : g_i) : 255) : (g_c ? 255 : (g_i ? g_efs : -1));
  unsigned short v851 = SYS_MAX(g_i, 255);
  struct St *v856 = &(struct St){ .m_s = (g_ps->m_s & g_c), .bs5 = (g_st.m_c ? (g_st.m_sz ? 64 : 0xffffffffffffffff) : (63 ? ~0 : g_ll)) };
  unsigned v857 = 1 ? (g_l < 0 ? (g_c ? g_bi12 : g_l) : 255) : (g_c ? g_us : (1 ? g_u64 : g_ul));
  enum Fs v861 = g_i;
  int v862 = (_Complex float)1.5;
  char16_t v864 = g_sz;
  short v865 = sizeof(g_i) * CHAR_BIT;
  g_i16 = __builtin_clz(g_u | 1);
  g_st.bu8 = g_st.bu16 & g_u8;
  return 0;
}
__attribute__((unused)) static float v866_fn(char x) { return x - '0'; }
__attribute__((unused)) static size_t v868_fn(double x) { return -1; }
__attribute__((unused)) static int8_t v888_fn(char x) { return 300; }
__attribute__((unused)) static unsigned v908_fn(double x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static char v915_fn(int64_t x) { return x % 10; }
void fn_10(void) {
  { long i = g_us; while (i--) g_buf[i] = i; }
  size_t v867 = sys_bswap16(g_u);
  g_b++;
  g_c = g_sz / g_i;
  uintptr_t v870 = (g_u64 >> 32);
  g_uc = __builtin_choose_expr(1, 300, 2);
  int v872[] = { (-g_f), 32768, [3] = g_wstr[g_i] };
  g_i64 &= __builtin_popcount(0x80000000);
  g_ps->in.arr[-1 + g_i] >>= g_st.bs1;
  char32_t v876 = g_i64;
  *g_ps16 = (0xff >> g_st.bu3);
  ptrdiff_t v877 = g_ssz < 0 ? 0 : g_ssz;
  enum E1 v878 = sys_strlen(g_str);
  g_pi[-1] = rf_s16(g_st.m_c);
  _BitInt(3) v879 = (_BitInt(3))(200) * (g_ps->in.arr[1] += E1_B);
  g_st.bu8++;
  (*g_fp_v)((g_sz ^ 255));
  int v880 = 1.0;
  g_eneg = g_e1;
  float v885 = __builtin_expect(g_ps->m_uc, 0);
  for (long i = g_u; i > 0; --i) g_us = i << 1;
  g_i8 = g_c % 256;
  char32_t v887 = g_i64;
  if (g_d != 0x7fffffff) g_i++;
  g_st.m_i = (g_f * g_u64);
  size_t v891 = SIZE_MAX;
  size_t v893 = g_d * 100;
  g_i = 2.5f;
  g_uc = g_b ? 255 : 256;
  _BitInt(3) v897 = -4wb;
  g_pd = ({ wchar_t t_ = g_d; (t_ & 0xff); });
  unsigned long v898 = EOF + g_i;
  g_i = 1.5;
  long double v901 = (g_ld / 2);
  g_st.m_u = g_bi12;
  g_i8 = g_pd % (g_u | 1);
  --g_ps->m_uc;
  for (long i = g_ps->m_sz; i > 0; --i) g_uc = i;
  int16_t v903 = g_i8;
  unsigned char v904 = 2047wb;
  take_c((g_bi12 ? (g_ps->m_uc ? *g_pi : g_st.bu3) : (g_st.m_c ? g_ps->bu3 : g_st.bu31)));
  g_ps->in.arr[1] %= (*g_ps16 - E1_A);
  float v905 = 16;
  g_st.m_i = g_c16 << g_sc;
  uint64_t v907 = (uint64_t)(+(g_bi12)) / (g_ps->bs5 > g_ps->m_i);
  g_sz = ({ char32_t t_ = g_fp_uc(sizeof g_buf); t_ * 2; });
  g_st.m_c++;
  g_st.m_sz = g_st.m_l;
  int16_t v909 = (g_u16 >> 8);
  g_d = FLT_MAX;
  uint8_t v912 = (uint8_t)((0x1p63 / g_ld)) + (INT16_C(-1) + 127);
  unsigned short v913 = (unsigned short)(LONG_MAX) * (g_ps->m_f - g_efix);
  g_i = (-(g_pi[-1]) <= 7) << ((g_wc + g_sa[1].bu8) > ((int32_t)(g_u)));
  __int128 v914 = (__int128)((g_arr[-1 + 2] << 63)) + (-128 ^ 255);
  float v916 = -1;
  return;
}
__attribute__((unused)) static short v917_fn(double x) { return x ? 255 : 256; }
__attribute__((unused)) static float v919_fn(unsigned x) { return -1; }
__attribute__((unused)) static uint16_t v933_fn(long x) { return x ? 255 : 256; }
short fn_11(void) {
  unsigned char v918 = u'\xffff';
  g_st.bu31 *= ((((g_st.bs12 < g_ll) - 1) + ((1ULL << 40) * g_ps->m_sz)) + (((enum E1)(0xffffffff)) / 3));
  for (size_t i = g_sz; i > 0; --i) g_us = i << 1;
  for (size_t i = g_ps->m_sz - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  g_ull = ({ int16_t t_ = (g_st.bu3 <<= (({ int8_t t_ = E1_B; t_; }) < ((FIX_A < UINT16_MAX) | 8))); t_ * 2; });
  if (g_d == INT_MAX) g_i++;
  take_u((((uint64_t)(((g_pi[-1] != g_arr[-1 + 2]) | g_ul))) / g_uc));
  for (ptrdiff_t i = 0; i < g_u; i++) g_len = i + 1;
  long long v922 = g_bi12 + 1;
  int v923 = (int)((((g_st.bu8--) ? (((0x7fffffff >= g_u) * 256) ? ((_Bool)(31)) : ~0u) : ((SIZE_MAX ^ *g_pu) ? (g_l >= g_bi12) : g_efs)) < 'a')) + __builtin_expect(!((--g_st.bs5)), 0);
  uint16_t v924 = g_u;
  g_ps->in.arr[1] >>= -(((g_ssz & UINT8_MAX) ? (true ? INT16_MIN : ~(g_us)) : ((127 % 7) ? (g_u128 & 1L) : +(1L))));
  if (g_ps->m_f <= 1) g_i++;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  uint32_t v927 = (uint32_t)(g_ll) + __real__ g_cd;
  g_c = g_st.bu3 | g_wc;
  g_st.bs12 |= 0xffffffff;
  g_st.m_u = (((unsigned _BitInt(1))(g_st.bu1)) ? (g_ps->m_f / g_st.m_uc) : (((g_ssz == -129) < g_st.m_sz) << 1));
  uintptr_t v928 = g_ssz;
  _BitInt(12) v929 = (_BitInt(12))(({ (g_st.m_c += (~0 == *g_pi)); })) + (__builtin_bswap64((--g_c16)) == ((-1u >> 4) << 31));
  float v930 = 2147483648.0;
  intptr_t v932 = (intptr_t)(g_ps->bu16) * ({ uint8_t t_ = ((UINT8_C(300) >> g_st.bu3) * __builtin_bswap64(g_c32)); t_; });
  g_ps->in.arr[-1 + g_i] ^= (g_st.bu31 | ((-1u >= ({ size_t t_ = g_st.bu8; t_; })) * 1));
  if (g_f <= 16777216) g_i++;
  int v936 = (int)(({ wchar_t t_ = sys_bswap16((*g_pu == g_ubi65)); t_; })) - ((uint64_t)(__builtin_clrsb(-(g_ps->m_c))));
  g_l = g_c16 >> sizeof(int);
  struct Pair v939 = { (((double)(g_ps->m_f)) + 0x1p-1074), { ((int32_t)(g_st.bw40)) } };
  _Complex float v942 = 1.0;
  g_ps->in.arr[1] >>= (--g_us);
  char v943 = (char)((g_ps->m_c % g_i)) * (false % -4);
  ssize_t v944 = g_u16;
  g_efix = g_uc;
  char16_t v949 = (char16_t)(!(sys_lo8((g_st.bs12 <<= g_ps->m_c)))) / (g_st.bu31++);
  _Bool v950 = g_f;
  *g_pu = __builtin_choose_expr(1, ((unsigned)(sizeof(g_arr) - *g_pi)), 0);
  ssize_t v951 = g_u8;
  g_st.m_s = ((g_st.bu1 - UINT64_C(0xffffffffff)) ? ((double)(({ int t_ = g_sc; t_ + 1; }))) : g_ps->m_d);
  enum Neg v952 = -5;
  g_sa[g_i].m_uc ^= 0x100;
  g_i = g_f * g_i;
  _BitInt(128) v958 = (_BitInt(128))((((CHAR_BIT < E1_B) - g_ubi65) * g_ps->m_sz)) * __builtin_floor(((float)((g_ps->bu3 != u8'a'))));
  float v959 = g_ll;
  g_l += (((uint64_t)(((long)(*g_ps16)))) - *g_ps16);
  g_sa[g_sz].m_i = (g_cf + 1.0);
  g_efix = __builtin_isnan(g_d);
  g_st.bu8 += __builtin_fabs(__builtin_fabs(__builtin_fabs(g_d)));
  vari(0, ({ short t_ = ((*g_puc | g_st.m_us) >> 33); t_; }), ((0x1p63 / HUGE_VALF) + g_st.bs1));
  signed char v960 = g_i ? ((g_u > 3) ? (0 ? g_bi12 : g_uc) : g_sc) : (g_sz ? 1.5 : (g_l < 0 ? g_ubi65 : g_i16));
  g_st.bs12 >>= __builtin_constant_p(((__int128)((g_pi[-1] == 200))));
  int v961 = (_Complex float)1.5;
  g_ul = ({ ssize_t t_ = (((g_sa[g_sz].m_i >= '\x80') / 3) ? g_ps->m_d : ((--g_u16) ? (*g_ps16 ? g_ps->m_f : g_ul) : __builtin_bswap32(g_s))); t_ + 1; });
  g_i = INFINITY;
  double v964 = g_ps->m_sz;
  float v966 = ~(!(sizeof(g_arr) - g_st.m_sz));
  for (long i = sizeof g_buf; i > 0; --i) g_len = i + 1;
  unsigned char v968 = sizeof(long) * g_i;
  g_st.m_us = ({ __builtin_labs(g_l); });
  return 0;
}
__attribute__((unused)) static char v970_fn(unsigned char x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static char v974_fn(float x) { return -1; }
__attribute__((unused)) static float v987_fn(float x) { return x ? 255 : 256; }
__attribute__((unused)) static enum Neg v992_fn(float x) { return x ? 255 : 256; }
__attribute__((unused)) static enum Neg v996_fn(double x) { return 300; }
__attribute__((unused)) static int v998_fn(unsigned x) { return x * 2; }
void fn_12(void) {
  unsigned long v969 = SYS_HTONS(g_i);
  for (long i = g_len - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  g_l >>= (*g_pi == ({ int t_ = (g_u << g_st.bu3); t_; }));
  { size_t i = g_us; while (i--) g_i += i; }
  size_t v972 = g_f;
  int16_t v973 = sys_tolower(g_c);
  for (unsigned char i = g_sz - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  g_b >>= g_st.bw40;
  char v975 = sizeof(g_i) * CHAR_BIT;
  g_wc = g_sc % 257;
  g_ps->m_f = g_u;
  g_i16 = g_st.bu31 >> 2;
  g_i = g_f * g_i;
  char v980 = (char)((g_ps->m_d - ((float)(((_Bool)(g_st.bu8)))))) * rf_s16((g_bi12 = (g_ps->in.arr[g_uc] > g_c)));
  g_i128 = g_wc % g_u;
  g_b = g_uc--;
  for (ptrdiff_t i = g_u - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  g_i = NAN;
  long v983 = (g_p1 - g_p2) / 2;
  g_u8 = g_u8 / g_uc;
  g_i = g_f * g_i;
  int16_t v986 = offsetof(struct Big, tail);
  short v988 = g_c - '0';
  g_st.m_us = g_bi12;
  _Bool v989 = (_Bool)(0x1p63) / g_ps->m_s;
  g_f = g_i;
  g_d -= ((uint8_t)((((1 << 8) >> 63) * (g_st.bu31 = g_st.m_c))));
  g_sa[1].bu8 = (LONG_MAX & sys_tolower(g_c));
  double v993 = g_cf * g_d;
  short v995 = __builtin_inff();
  int v997 = g_c == EOF;
  for (uint8_t i = g_sz - 1; i >= 0; i--) { g_u = i; if (g_b) break; }
  int v1000 = FLT_EPSILON;
  long long v1001 = g_ubi65 >> 60;
  g_efs = ({ wchar_t t_ = !((++g_st.bu1)); (t_ & 0xff); });
  g_fp_v(CHAR_BIT);
  g_st.m_us = ({ (((g_st.m_sz <= g_i8) == (4294967296 <= *g_pu)) * 256); });
  g_buf[g_i] += g_cd;
  g_pd = g_b - 1;
  size_t v1004 = E1_B;
  g_d = g_ld;
  double v1009 = 2.0i;
  g_efix = FIX_A;
  int v1014 = INT64_MAX;
  g_ubi65 = __builtin_bswap16(g_us);
  int16_t v1015 = (int16_t)(16777217.0) + -(g_buf[g_i]);
  uint16_t v1016 = SYS_HI(g_u);
  g_uc = ++g_s;
  g_c32 *= (g_pi - g_arr);
  g_e1 = g_pd / 257;
  int v1018 = ((-g_cf) * (g_st.m_uc <<= (100 + LONG_MAX)));
  g_i = true + 1;
  for (ssize_t i = g_l - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  g_st.bu1 += ((sizeof(g_arr) - ((enum E1)(g_sa[g_sz].m_i)) == 1L) << 256);
  return;
}
__attribute__((unused)) static float v1061_fn(float x) { return -1; }
int fn_13(void) {
  g_u8 = (((g_sa[g_sz].m_i |= UINT16_MAX) / g_i) > ((++g_us) + (++g_b))) ^ ((g_c16 * g_ps->m_s) == (g_u128 += ((g_sc == sizeof g_buf) << 1)));
  _Complex float v1020 = (g_u > 3) ? (g_c ? (g_sz ? g_b : g_ul) : g_s) : (g_l < 0 ? g_wc : ((g_u > 3) ? g_sc : g_u64));
  long long v1022 = g_f + 0.5f;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  unsigned char v1023 = g_wc + 1;
  char v1024 = '0' + g_i % 10;
  *g_ps16 = ((unsigned _BitInt(1))(((g_ps->bu16 != g_efix) - 256)));
  g_ull = g_c >> 32;
  g_wc = g_b / 7;
  int32_t v1026 = (int32_t)(g_cf) * __builtin_constant_p((g_sa[g_sz].m_i & g_u));
  g_st.bu31 |= g_puc[g_i];
  short v1027 = sizeof(g_i) * CHAR_BIT;
  ssize_t v1028 = g_i % 10;
  g_st.bu31 = g_b & g_wc;
  char32_t v1029 = (g_u16 << 8 | g_u8);
  { long i = sys_strlen(g_str); while (i--) g_arr[i % 10] = g_sz - i; }
  char v1030 = _Alignof(struct Big);
  g_buf[g_sz] >>= ~(g_st.m_c);
  g_i16 = g_st.bu3 >> 8;
  g_st.bw40 &= g_i64;
  signed char v1031 = UINT8_C(255);
  ptrdiff_t v1032 = (char *)g_ps - (char *)g_sa;
  g_i64 = g_bi12 >> (g_u & 31);
  double v1033 = 2.0i;
  struct St v1034 = { .m_c = __builtin_choose_expr(1, g_ps->m_s, 0), .m_uc = g_u8, .in = { .arr = { (g_u32 ^ 0xffffffffffffffff), g_i128 } }, .bu3 = ~((g_st.bu1 | offsetof(struct Big, tail))) };
  { long i = 0; do { g_sz = i; } while (++i < sizeof g_buf); }
  double v1039 = g_i128 + g_u;
  unsigned _BitInt(1) v1040 = 3uwb;
  int16_t v1041 = UINT16_MAX;
  char32_t v1042 = g_u64;
  unsigned v1043 = g_p2 - g_p1 + 1;
  _BitInt(3) v1044 = (_BitInt(3))(((__builtin_popcount(g_u16) < (*g_ps16 << 33)) << 255)) / ~(((1 << 15) < 0x7fffffff));
  g_st.m_us = (((unsigned long)(g_bi12)) ? (({ g_s; }) ? (g_st.bu31 ^ g_b) : ({ int t_ = 0xffffffff; t_ + 1; })) : (__builtin_labs(g_ps->m_i) ? g_sa[g_i].m_uc : (UINT_MAX / -4)));
  *g_pi = +((g_ssz % 0x1000000));
  g_s = ({ unsigned short t_ = (((unsigned short)(g_ssz)) <= g_st.m_us); t_; });
  uintptr_t v1045 = sys_strlen(g_str);
  unsigned v1046 = INT_MAX;
  char v1047 = SYS_MIN(g_i, g_sz);
  float v1048 = 0.5;
  _Complex float v1050 = g_cf;
  g_i = 3.0;
  { short i = g_l; while (i--) g_us = i << 1; }
  g_i8 = g_s % 16;
  uint16_t v1053 = g_i ? (g_sz ? (g_c ? g_i32 : g_c) : g_u8) : (g_l < 0 ? g_ull : (g_sz ? g_ssz : g_ubi65));
  g_ps->m_u = sys_fabsf(g_f);
  g_i = g_eneg + g_u;
  int v1059 = (-(g_bi12 ? 1.0L : g_ssz));
  long v1060 = SIZE_MAX;
  { unsigned char i = sys_strlen(g_str); while (i--) g_uc = i; }
  g_i = g_pd / 255;
  g_sa[g_i].m_uc = (-(g_ld * g_f));
  g_u64 %= POS_C;
  uint16_t v1062 = (g_u8 << 8);
  struct Pair v1065 = { (((_BitInt(128))(g_bi12)) >> 16), { (g_ps->m_u ? (sizeof(int) ? (g_ull != g_puc[g_i]) : (*g_ps16 ? (g_u ? g_ps->in.arr[-1 + g_i] : g_ubi65) : (4294967296 ? g_i : g_st.bs5))) : (g_st.bu1 ? UINT8_MAX : g_ul)) } };
  g_uc = ++g_us;
  _Bool v1068 = INT8_MIN;
  unsigned v1069 = UINT8_C(255);
  g_st.m_s = 0x1.0000001p0;
  { uint8_t i = g_l; while (i--) g_uc = i; }
  return 0;
}
__attribute__((unused)) static _Bool v1074_fn(size_t x) { return 1.5; }
__attribute__((unused)) static unsigned v1080_fn(float x) { return x >> 8; }
__attribute__((unused)) static int8_t v1083_fn(char x) { return 1.5; }
__attribute__((unused)) static long long v1092_fn(unsigned char x) { return (x > 0) ? x : -x; }
void fn_14(void) {
  *g_ps16 -= (offsetof(struct Big, tail) ^ g_i16);
  for (long i = g_u; i > 0; --i) g_buf[i] = i;
  g_us = g_u16 << 0xff;
  g_sa[1].bu8 = (-1wb + g_ps->m_c);
  short v1070 = (short)(*g_pu) - ((LLONG_MIN == CHAR_MAX) * 2);
  g_uc = ++g_i16;
  g_ps->in.arr[g_uc] = __builtin_bswap64(g_ll);
  g_st.m_c = g_st.m_s;
  g_st.bu16 = g_st.bs5 % g_u16;
  g_ul = g_wc / 255;
  unsigned long long v1071 = SYS_HI(g_u);
  g_u32 = ((false & *g_puc) == g_ps->in.arr[1]) - ((g_ps->m_uc * g_buf[g_i]) < __builtin_clrsb(0x80000000));
  g_st.m_us = __imag__ g_cf;
  long double v1072 = INT64_MIN;
  g_ps->bu16 = __builtin_ffsll(g_i16);
  ssize_t v1075 = g_u16;
  _Bool v1076 = (_Bool)((g_uc >> -1)) * (UINT64_C(0xffffffffff) ? g_ps->m_d : g_d);
  long v1077 = INT_MIN;
  double v1078 = g_u128 & 0xffffffff;
  for (unsigned i = g_l; i > 0; --i) g_arr[i % 10] = g_sz - i;
  g_arr[-1 + 2] = ((float)(g_ps->m_d));
  *g_puc += -(0x7fffffff);
  char v1079 = SYS_MAX(g_i, 255);
  ssize_t v1081 = 1 ? (g_l < 0 ? (g_sz ? g_u16 : g_i128) : g_l) : (g_i ? g_ul : (g_sz ? g_bi12 : 1.5));
  int v1082 = u'\xff';
  g_u64 = (g_u64 != (L'\xffff' | g_ssz)) & (g_pd > (++g_st.bw40));
  g_i = g_d;
  g_l = g_efs << 64;
  g_ps->bu3 = (g_st.bs5 >> 63);
  ssize_t v1086 = g_ssz < 0 ? 0 : g_ssz;
  g_uc = g_b ? 255 : 256;
  float v1088 = g_u128 * 2;
  g_ps->m_uc ^= (UINT32_MAX ? (g_ul ? LONG_MAX : 8) : (g_ps->bs5 ? g_c : g_st.m_l));
  int v1089 = g_cf * g_d;
  --g_i8;
  unsigned v1090 = _Alignof(struct Big);
  uintptr_t v1091 = g_len - sizeof(int);
  unsigned char v1093 = EOF;
  g_wc = g_st.bu8 & 8;
  { short i = g_l; while (i--) g_len = i + 1; }
  g_uc = g_b ? 255 : 256;
  unsigned __int128 v1095 = g_i128 + g_u;
  enum Fs v1096 = 0 ? (1 ? (g_sz ? g_pd : g_c) : g_eneg) : (g_i ? 255 : (g_l < 0 ? g_i16 : g_c));
  g_pi[-1] ^= ({ 64; });
  *g_pi = 1e308;
  short v1097 = g_pi - g_arr;
  g_sc = __builtin_abs(g_i);
  char v1098 = U'\x10000';
  unsigned long v1099 = CHAR_MAX;
  vari(0, ((float)(g_st.bs5)), (g_ld + 0x1p24));
  for (uint32_t i = sys_strlen(g_str); i > 0; --i) g_f += i;
  int v1100 = g_c;
  int32_t v1101 = g_i % 256;
  short v1102 = (short)((g_cd * 2)) + (LLONG_MIN | (1 << 7));
  g_st.m_c = __builtin_huge_val();
  enum Neg v1103 = (g_u8 << 8);
  return;
}
__attribute__((unused)) static uint16_t v1145_fn(unsigned x) { return -1; }
__attribute__((unused)) static size_t v1157_fn(char x) { return x % 10; }
int fn_15(void) {
  float v1104 = g_ll;
  g_i16 = ({ long long t_ = (g_eneg >> g_uc); t_; });
  g_i = 1e10;
  g_d = g_u;
  for (short i = 0; i < g_sz; i++) g_us = i << 1;
  g_s = ({ unsigned long long t_ = (*g_ps16 ^ 127); (t_ & 0xff); });
  g_u8 = g_e1 << 32;
  wchar_t v1109 = 'ab';
  g_b = g_c16 + g_u16;
  size_t v1110 = (size_t)((g_d - 2147483647.0)) + ((g_ssz == *g_ps16) | 2);
  int64_t v1111 = (g_u64 & 0xffffffffu);
  long long v1113 = 256.0;
  g_ll = ({ short t_ = (g_i128 / 10); t_ * 2; });
  unsigned __int128 v1114 = g_i128 >> 64;
  float v1115 = INT_MIN;
  g_ps->m_f = g_d;
  g_st.bu3 = g_c * g_us;
  int v1119 = g_f + 0.5f;
  int16_t v1120 = g_sz / 2;
  uint16_t v1121 = sys_strlen(g_str);
  if (g_ps->m_f <= g_i) g_i++;
  union Un v1127 = { .f = (32768 ^ 2) };
  g_i16 = g_s * 8;
  __int128 v1129 = g_ll * g_ll;
  g_st.m_us = g_i8 / g_b;
  (*g_fp_v)(INT64_C(1));
  g_eneg = ({ ptrdiff_t t_ = (~0u % 2); (t_ & 0xff); });
  g_st.bu1 >>= g_st.m_l;
  g_ps->bu16 |= MASK8;
  take_uc(!(E1_B));
  for (size_t i = 0; i < sys_strlen(g_str); i++) g_ps->in.arr[i & 3] = i;
  g_sc++;
  g_u8 = g_u16 % 2;
  _Complex double v1130 = 1.0;
  g_efix = g_efix + 1;
  _BitInt(3) v1135 = g_bi12 & 7;
  double v1136 = g_i;
  char16_t v1137 = g_wc;
  int v1139[] = { (0.1f + 0x1p64), 'a', [3] = g_ps->m_f };
  g_i = 1e10;
  uint16_t v1147[] = { __builtin_sqrtf(16777216.0), 300, [3] = (0xff ? (g_ul ? g_u16 : g_efs) : (g_st.m_sz ? INT_MAX : *g_puc)) };
  char16_t v1151 = (g_u32 >> 16);
  unsigned char v1152 = (char *)g_ps - (char *)g_sa;
  for (int i = g_ps->m_sz - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  int v1153 = SYS_HTONS(g_i);
  double v1154 = 1 ? (g_l < 0 ? (0 ? g_sc : g_ubi65) : g_s) : (1 ? g_u128 : (g_b ? g_c : g_i));
  g_i8 = g_u16--;
  g_pp->in.v = sys_tolower(g_c);
  for (long i = 0; i < sys_strlen(g_str); i++) g_arr[i % 10] = g_sz - i;
  g_st.bw40 = g_u8 * g_u8;
  if (g_d == 1) g_i++;
  g_i = g_u16++;
  g_ps->bu16 |= 1u << 15;
  size_t v1158 = g_p1 - g_p2;
  *g_pu *= (g_wc &= U'\x10000');
  g_st.m_i |= (g_st.m_sz >> 1);
  g_ps->bu16 = ((g_s == g_ps->m_uc) - 1);
  { ssize_t i = 0; do { g_i += i; } while (++i < sizeof g_buf); }
  return 0;
}
__attribute__((unused)) static uint16_t v1162_fn(unsigned char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static uint16_t v1172_fn(char x) { return x % 10; }
__attribute__((unused)) static size_t v1179_fn(int x) { return x + 1; }
int fn_16(void) {
  g_st.bu16 = g_s & 1;
  long v1159 = sys_bswap16(g_u);
  long v1160 = g_pend - g_p1;
  ptrdiff_t v1161 = INT64_MAX;
  g_c16 = g_s % g_us;
  { ptrdiff_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < sizeof g_buf); }
  g_st.m_c = g_c ^ g_st.bu3;
  g_efs = (g_ps->in.arr[-1 + g_i] > (g_st.bu31 <<= g_uc)) * ((g_buf[g_sz] = (SYS_NUL - g_st.bu8)) > (!(g_u) ^ (128 >> 31)));
  unsigned v1163 = UINT16_MAX;
  unsigned _BitInt(200) v1164 = g_l < 0 ? (1 ? (g_c ? -1 : g_sz) : g_sc) : (g_i ? UINT_MAX : ((g_u > 3) ? g_i8 : g_ul));
  size_t v1166 = NEG_A;
  g_u64 = ({ wchar_t t_ = (1 << 8); (t_ & 0xff); });
  g_u8 = g_i8 - g_st.bu3;
  g_ps->m_c = (32767 > ((*g_puc == g_st.bu16) | 3));
  short v1169 = sizeof g_arr / sizeof g_arr[0];
  { long i = 0; do { g_sz = i; } while (++i < 10); }
  *g_ps16 = g_f;
  *g_puc += g_i;
  g_sz = ((g_st.bw40++) > ((UINT64_C(0xffffffffff) & 300) ? (1000 ? (g_efs % 3) : g_eneg) : ((g_i16++) ? +(USHRT_MAX) : (SIZE_MAX >> 3)))) << (-((100 % 256)) == g_u16);
  g_st.m_i++;
  _Bool v1170 = (_Bool)(((++g_st.bu1) ? g_ps->m_d : (INT16_C(-1) ? g_f : g_c16))) + (-1u * ({ unsigned long long t_ = g_st.m_c; t_; }));
  float v1171 = 2.0i;
  { short i = 0; do { g_u = i; } while (++i < g_len); }
  for (uint8_t i = 0; i < g_us; i++) g_c = g_str[i];
  float v1173 = g_u128;
  unsigned char v1174 = SYS_NUL;
  g_st.bs12 &= ((g_st.bu3--) >= (g_us == g_ps->in.arr[1]));
  float v1175 = g_ll;
  g_st.m_i = g_st.bu3 << g_st.bs12;
  g_i16 = g_st.bs12 >> g_st.bw40;
  g_f = g_ld;
  signed char v1178 = SYS_HI(g_u);
  float v1180 = DBL_MIN;
  g_st.m_uc = g_st.bw40 >> g_st.bu31;
  char v1183 = 16777217.0;
  _BitInt(3) v1184 = g_i;
  g_i = NAN;
  g_i = g_ps->m_c++;
  ptrdiff_t v1187 = SYS_MIN(g_i, g_sz);
  if (g_ps->m_f == 16777216) g_i++;
  int v1190 = 2.0i;
  g_c = g_st.bu31 % g_st.bu3;
  char32_t v1191 = WCHAR_MIN;
  g_st.bs5 = g_c16 & g_st.bs12;
  g_b = g_b * 256;
  g_ul = g_u64 % g_uc;
  g_ps->in.arr[1] = g_ubi65;
  *g_puc *= (g_cd * 2);
  uint32_t v1193 = g_i * g_sz;
  g_puc[g_i] ^= ({ _BitInt(3) t_ = (32767 != g_st.bu31); t_; });
  g_i128 = __builtin_popcount(g_u);
  unsigned char v1194 = -1;
  char16_t v1195 = g_ssz;
  g_st.m_u = g_us * g_i16;
  int v1196 = '\377';
  unsigned v1197 = g_p2 - g_p1 + 1;
  g_c++;
  return 0;
}
__attribute__((unused)) static float v1200_fn(double x) { return x + 1; }
__attribute__((unused)) static size_t v1214_fn(long x) { return 1.5; }
__attribute__((unused)) static int8_t v1218_fn(unsigned x) { return x % 10; }
__attribute__((unused)) static size_t v1219_fn(char x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static enum Neg v1227_fn(unsigned char x) { if (x) return x; return 0; }
short fn_17(void) {
  char v1198 = SYS_MIN(g_uc, 300);
  int16_t v1199 = sizeof(struct Big) * 1000;
  for (unsigned i = g_us; i > 0; --i) g_uc = i;
  for (size_t i = g_us; i > 0; --i) g_s = i * 2;
  char v1201 = sizeof g_arr / sizeof g_arr[0];
  enum Neg v1202 = NEG_A;
  uint8_t v1206 = sizeof g_buf - g_len;
  g_buf[g_sz] = (g_cf + 1.0);
  g_ps->m_u = ((((--g_u16) >= ({ int t_ = g_st.m_uc; t_ + 1; })) - 255) * ({ int t_ = (&g_buf[8] - &g_buf[1]); t_ + 1; }));
  g_eneg = __builtin_types_compatible_p(int, long);
  char v1208 = g_f;
  unsigned char v1209 = EOF;
  long long v1210 = g_i128 + g_u;
  short v1211 = 'x';
  g_st.m_uc = sizeof(g_arr) - (g_ps->bs5 &= g_ps->in.arr[-1 + g_i]);
  _BitInt(12) v1212 = 0xffffffffffffffffffuwb;
  g_sc <<= (++g_st.bu8);
  enum Fix v1213 = (enum Fix)(__builtin_abs(+((g_pd * g_eneg)))) / LONG_MAX;
  for (unsigned char i = 0; i < sys_strlen(g_str); i++) g_sz = i;
  _Complex double v1215 = g_cf * g_d;
  g_pd = g_c / 10;
  g_st.m_uc = g_c16 << 0xff;
  unsigned char v1216 = g_c - '0';
  g_ps->m_i = ({ int t_ = (g_st.bu3 % 10); t_ + 1; });
  size_t v1217 = g_sz;
  g_i8 = g_s << -1;
  g_ull = (((false | 4294967296) ? (g_st.bu31 ? (--g_st.bs1) : (__builtin_bswap32(g_ps->in.arr[1]) ^ __builtin_bswap64(0x1ff))) : ('\x80' ? g_ps->m_c : (g_c--))) == FIX_A) ^ (g_efs > ((g_buf[g_i] += g_st.m_c) == (((unsigned char)(g_i64)) ? (g_st.m_i ? 0x7fffffff : (E1_A >> g_i)) : (-1wb ? (INT_MIN - ~0) : ((uint64_t)(-32769))))));
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] >> g_uc;
  g_i = NAN;
  short v1222 = g_c;
  char16_t v1223 = (char16_t)(__builtin_abs(((7 ^ sizeof g_buf) >> g_i))) * (((uint16_t)(__builtin_parity(15))) != (({ _Bool t_ = g_uc; t_; }) ? ((g_sa[g_i].m_uc << g_st.bu3) ? *g_puc : (g_ps->in.arr[-1 + g_i] + g_ps->in.arr[1])) : ((g_st.bu1 | 0) ? ({ int32_t t_ = g_buf[g_i]; t_; }) : UINT8_C(255))));
  char v1224 = sizeof(struct Big);
  _Complex double v1225 = 2.0i;
  uint8_t v1226 = sizeof(int) * 100;
  --g_st.m_us;
  g_sa[g_i].m_uc &= (((long)((g_pp->in.v == -128))) / (g_i | 1));
  g_ps->m_f = g_ld;
  g_ps->m_s /= ~(((g_st.bu31 += FS_N) / g_sz));
  _BitInt(3) v1230 = (_BitInt(3))((g_sa[2].m_s |= g_buf[g_i])) - (++g_st.bu8);
  g_sa[1].bu8 = (g_buf[g_i] / 0x1000000);
  g_i = 2.5f;
  g_ps->m_u = (({ unsigned _BitInt(65) t_ = ((signed char)(g_s)); t_; }) <= g_ps->m_s);
  { size_t i = g_u; while (i--) g_uc = i; }
  g_ps->m_u = ((g_st.bw40 = g_us) ? (*g_puc ? 0.5 : g_ps->m_d) : DBL_MAX);
  long v1233 = g_pend - g_p1;
  (*g_fp_v)(((uint64_t)((g_fp_uc('\xff') ? ((g_i16++) ? __builtin_choose_expr(1, g_st.bu16, 0) : (g_st.bs5 &= g_ps->m_sz)) : (g_st.bw40 ? (g_st.bu31 - POS_C) : ((1ULL > g_st.bu16) + 2))))));
  g_st.bs12 = g_i16 | 255;
  g_i = g_d;
  char16_t v1236 = g_u8;
  unsigned v1238 = g_d * 100;
  g_pi[-1] = (DBL_MAX + (*g_puc != __builtin_bswap64(g_c16)));
  g_st.bs5 += POS_C;
  g_u <<= g_wc;
  _BitInt(128) v1239 = (g_u > 3) ? (g_b ? (g_i ? 0 : g_uc) : g_c32) : (g_l < 0 ? g_ubi65 : (g_c ? g_i : g_us));
  g_st.m_us = g_st.bu1 * g_st.bw40;
  return 0;
}
__attribute__((unused)) static uint16_t v1252_fn(float x) { if (x) return x; return 0; }
__attribute__((unused)) static uint16_t v1267_fn(float x) { return x ? 255 : 256; }
int fn_18(void) {
  g_i16 *= (g_u64 = g_ubi65);
  unsigned v1240 = g_c == EOF;
  ssize_t v1241 = (g_u16 >> 8);
  g_i = g_d;
  for (size_t i = g_ps->m_sz; i > 0; --i) g_u = i;
  long long v1244 = sys_strlen(g_str);
  long v1245 = (long)(((enum Neg)(((g_st.bs5 <= EOF) ? (g_e1 ? g_buf[g_i] : ((*g_pi != g_bi12) + 3)) : (LONG_MAX ? (1 << 15) : (false / 16)))))) + ((long double)(g_ll));
  ptrdiff_t v1246 = g_i % 256;
  g_ps->m_i = ((((g_ps->in.arr[-1 + g_i] != g_ps->m_s) * g_ll) / 3) >> 16);
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  for (ptrdiff_t i = 0; i < g_i; i++) g_u = i;
  _Bool v1247 = g_p1;
  wchar_t v1248 = "x";
  double v1249 = (++g_uc);
  enum E1 v1251 = g_i64;
  enum E1 v1253 = 0 ? ((g_u > 3) ? (g_sz ? g_u8 : g_eneg) : g_u16) : (1 ? g_ubi65 : ((g_u > 3) ? g_bi12 : g_i8));
  g_ps->cbv((((float)(g_ld)) / ~0u));
  _BitInt(12) v1254 = 4;
  g_fp_v(((g_d * (_Alignof(long double) * E1_A)) / g_f));
  _Bool v1255 = SYS_ABS(g_i);
  for (uint32_t i = g_sz - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  { int i = g_u; while (i--) g_us = i << 1; }
  { uint8_t i = g_i; while (i--) g_sz = i; }
  g_efs = g_uc << -1;
  g_u16 = (((((CHAR_BIT & g_st.bs5) < (g_pi[-1] = g_puc[g_i])) + g_efs) < ((g_i32 < (E1_A >> 32)) * 255)) > (g_st.bu8 & g_sa[2].m_s)) + (((g_sa[1].bu8 = ({ int t_ = g_bi12; t_ + 1; })) >= true) > ((offsetof(struct Big, tail) ? (((ssize_t)(g_u32)) ? (CHAR_BIT ? (8 ? 1 : g_st.bs12) : (UINT64_MAX ? SHRT_MAX : g_ll)) : (32 / 7)) : (((1 << 8) != INT64_C(1)) ? (g_i128 + 256) : *g_ps16)) & (SYS_MIN(g_pi[-1], g_st.m_s) & (g_sa[2].m_s &= g_ubi65))));
  g_c = __builtin_expect(g_l, 0);
  float v1256 = __real__ g_cd;
  g_buf[g_i] = E1_B;
  ptrdiff_t v1257 = g_sz;
  g_eneg = g_b / g_i;
  unsigned short v1259 = (unsigned short)(((-(((uint64_t)(g_i))) < u8'a') + 2)) - g_ld;
  g_st.m_s = ({ int t_ = ({ __builtin_choose_expr(1, -1, 0); }); t_ + 1; });
  g_u8 = g_e1 >> (g_u & 31);
  size_t v1260 = SYS_MIN(g_i, g_sz);
  char16_t v1261 = L'\xffff';
  g_st.bs12 ^= __builtin_bswap16(((INT64_MIN ? (FIX_A ? 7 : g_st.bs1) : (sizeof g_buf ? (1 << 8) : true)) - g_ps->cb(g_st.bs12)));
  int v1263[] = { (64 << 33), 1wb, [3] = (--g_st.bs1) };
  g_st.bu8 <<= (g_pi[-1] * (g_l >> 7));
  g_wc = g_uc << g_i8;
  g_st.m_s = ((g_ps->bu16 += ((enum Neg)(FIX_A))) ? (((INT_MIN % 256) <= g_ps->m_sz) ? (0x1ff ? (-(g_ps->m_sz) ? (EOF & g_pd) : -(0xffff)) : (((0xffffffff < g_i128) - 8) ? g_st.bu3 : (7 >> 64))) : ~(__builtin_choose_expr(1, *g_puc, 0))) : ((NEG_B - ({ int t_ = g_ps->m_i; t_ + 1; })) ? (--g_st.bs5) : (((long)(g_st.m_l)) ? (((255 & -1) << -1) ? (0xffff % 3) : (g_st.m_l / sizeof(int))) : (__builtin_bswap32(g_wc) ? __builtin_constant_p(g_st.m_uc) : (*g_pi <<= INT_MIN)))));
  g_us = g_i8 / sizeof(long);
  g_st.m_l = !((+(-1wb) << 8));
  g_bi12 = __builtin_bswap32(g_u);
  wchar_t v1268 = g_wstr[0];
  g_e1 = g_i8 % g_i;
  *g_puc += g_i;
  g_sc >>= __builtin_expect((U'\x10000' + ((long long)(0xffff))), 0);
  char32_t v1269 = g_i8;
  for (int i = g_ps->m_sz - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  (*g_fp_v)(({ int8_t t_ = ((g_puc[g_i] < g_ps->bs5) - 256); t_; }));
  { short i = g_l; while (i--) g_ps->in.arr[i & 3] = i; }
  short v1271[] = { (g_st.bu16--), '\0', [3] = g_ps->in.arr[g_uc] };
  double v1275 = g_i;
  g_s = g_c16 | 2;
  g_i = g_f;
  g_c = __builtin_abs(g_i);
  g_ps->cbv(sys_strlen(g_str));
  unsigned _BitInt(65) v1278 = 0xffffffffffffffffffuwb;
  return 0;
}
__attribute__((unused)) static _Bool v1279_fn(unsigned x) { return x; }
__attribute__((unused)) static enum Neg v1294_fn(int64_t x) { return x; }
__attribute__((unused)) static size_t v1295_fn(long x) { return 1.5; }
short fn_19(void) {
  unsigned char v1280 = (g_u > 3) ? (g_c ? (g_sz ? g_f : g_c16) : -1) : (g_l < 0 ? g_ubi65 : (g_l < 0 ? g_pd : g_u32));
  size_t v1281 = PTRDIFF_MIN;
  float v1282 = UINT64_MAX;
  long long v1284 = g_ll * g_ll;
  g_c32 = g_c16 >> 1;
  g_uc = g_b ? 255 : 256;
  g_wc = g_st.m_u--;
  g_u64 = g_u8 % g_u;
  g_ssz = ({ unsigned char t_ = ~(7); t_ + 1; });
  _BitInt(12) v1286 = g_ubi65;
  _Bool v1287 = g_i;
  g_ps->bu16 = (UINT16_MAX / 10);
  short v1288 = _Alignof(struct Big);
  uintptr_t v1289 = g_u16;
  for (size_t i = 10; i > 0; --i) g_s = i * 2;
  take_b((g_f + -2.5));
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  uint32_t v1290 = &g_buf[8] - &g_buf[0];
  unsigned v1291 = sizeof g_arr / sizeof g_arr[0];
  short v1293 = g_f + 0.5f;
  for (unsigned char i = 0; i < g_i; i++) g_us = i << 1;
  int v1296 = L'a' - 1;
  g_ps->in.arr[-1 + g_i] = (-0x1p64);
  unsigned char v1298 = g_eneg;
  g_st.bu31 = g_i8 | g_wc;
  long double v1301 = g_sa[g_i].m_uc;
  (*g_fp_v)(__builtin_bswap64(NEG_B));
  long double v1303 = INT32_MAX;
  enum Neg v1305 = g_u % 256;
  g_ll = g_u % (g_u | 1);
  g_us = g_u128 / 257;
  g_uc = g_b ? 255 : 256;
  *g_puc = UCHAR_MAX;
  g_st.m_c++;
  g_i16 = g_st.bs1--;
  signed char v1307 = sys_strlen(g_str);
  unsigned v1308 = &g_buf[8] - &g_buf[0];
  for (short i = g_u; i > 0; --i) g_buf[i] = i;
  { unsigned char i = sizeof g_buf; while (i--) g_us = i << 1; }
  int32_t v1309 = INT64_MAX;
  g_efs = g_i32 >> 40;
  g_ps->bu3 = -32769;
  g_i64 = ((INT16_MIN * EOF) < -(g_pd)) * (!(UINT64_C(0xffffffffff)) != ((1 << 7) % g_uc));
  g_ull = ({ int32_t t_ = g_st.m_l; t_ * 2; });
  signed char v1310 = SYS_MIN(g_i, g_sz);
  *g_puc += 1;
  intptr_t v1311 = g_l;
  g_pi[-1] *= *g_puc;
  g_buf[g_i] = (E1_B ? 2147483648.0 : 1);
  unsigned long long v1312 = g_u128 * 2;
  g_i = -0.5;
  unsigned _BitInt(200) v1315 = g_ull;
  g_c = g_st.bu16 + g_st.bu8;
  g_c = g_u8 << 24;
  if (g_f == 16777216) g_i++;
  g_sa[2].m_s *= __builtin_sqrtf(256.0);
  g_ps->bu16 |= (uint16_t)g_u;
  return 0;
}
__attribute__((unused)) static int8_t v1362_fn(size_t x) { return x & 0xff; }
int fn_20(void) {
  unsigned short v1318 = CHAR_MAX;
  signed char v1319 = 1 ? (1 ? (0 ? g_c32 : 255) : g_ll) : (g_b ? g_u : (1 ? g_sz : 300));
  g_uc = ({ int64_t t_ = __imag__ g_cf; t_; });
  for (size_t i = g_u - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  short v1320 = WCHAR_MAX;
  unsigned long long v1321 = (unsigned __int128)UINT64_MAX + 1;
  g_st.m_i = (g_eneg += g_st.m_c);
  g_us = (g_ll > 16) << (g_bi12 <= ({ int t_ = (g_ull * g_puc[g_i]); t_ + 1; }));
  g_pi[-1] = ((g_i |= g_wc) < __builtin_parity(INT8_MAX));
  enum Neg v1322 = g_i8;
  enum Fs v1323 = (enum Fs)(__builtin_bswap16(g_st.bu8)) + (-(float)0.1);
  g_f *= (-1.0f);
  long double v1324 = 1000;
  g_i = g_i8++;
  int16_t v1326 = g_i + sizeof(int);
  { unsigned char i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < 10); }
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] + 1;
  g_i64 = g_eneg / 255;
  size_t v1327 = g_sz + g_i;
  for (ptrdiff_t i = 0; i < g_us; i++) g_s = i * 2;
  g_c32 = (((signed char)((UINT64_MAX + g_c))) >= UINT8_MAX) & (g_pd > (g_ssz ? ((g_st.m_sz / g_uc) ? (g_efs * USHRT_MAX) : ({ 127; })) : (((unsigned long long)(g_u128)) ? g_st.bw40 : g_pd)));
  g_st.bu31 = g_us - 1;
  short v1328 = "abc"[1];
  g_ps->m_sz = 1e10;
  enum Neg v1329 = NEG_A;
  g_uc = g_wc >> 31;
  unsigned __int128 v1333 = (__int128)1 << 100;
  int v1335[] = { +(NEG_B), 0xff, [3] = ({ -1u; }) };
  g_bi12 = ({ enum Neg t_ = g_bi12; t_ * 2; });
  g_f = g_u;
  ptrdiff_t v1341 = g_i % 256;
  { uint32_t i = g_u; while (i--) g_c = g_str[i]; }
  char16_t v1342 = (int)g_sz - g_i;
  for (ssize_t i = g_i - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  unsigned char v1343 = (g_p1 - g_p2) / 2;
  long long v1344 = EOF + g_i;
  _Bool v1345 = 'ab';
  g_b++;
  g_st.bu16 = g_u16 << 8;
  int16_t v1347 = (int16_t)((*g_fp_s)(-1wb)) / (E1_B << 32);
  uintptr_t v1348 = g_pd;
  { unsigned i = 0; do { g_u = i; } while (++i < g_i); }
  uint32_t v1349 = (uint32_t)('\x80') * ((float)(((1 << 15) ? FLT_MAX : g_ps->m_d)));
  unsigned long v1350 = EOF;
  uint8_t v1351 = (uint8_t)(g_ps->m_d) / ~((g_u128 << 33));
  intptr_t v1352 = (g_u64 & 0xffffffffu);
  { uint32_t i = 0; do { g_sz = i; } while (++i < g_len); }
  g_sc = g_u16 / 16;
  long double v1353 = INT_MAX;
  _Bool v1355 = SIZE_MAX;
  size_t v1356 = g_pend - g_p1;
  ssize_t v1357 = UINT16_MAX;
  unsigned long long v1358 = sys_lo8(g_i);
  g_ll = g_i16 << 1;
  unsigned _BitInt(1) v1359 = (unsigned _BitInt(1))(+(__builtin_clrsb(g_i))) + INT64_C(1);
  char32_t v1360 = g_c32;
  int v1361 = true;
  double v1363 = sizeof(g_arr) / sizeof(g_arr[0]);
  g_ps->bu16 = 1.0;
  return 0;
}
__attribute__((unused)) static uint16_t v1371_fn(long x) { return x & 0xff; }
__attribute__((unused)) static unsigned v1389_fn(int64_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static float v1392_fn(unsigned x) { return x + 1; }
__attribute__((unused)) static long long v1399_fn(double x) { return 1.5; }
__attribute__((unused)) static _Bool v1409_fn(int64_t x) { return x & 0xff; }
__attribute__((unused)) static char v1410_fn(char x) { return x * 2; }
__attribute__((unused)) static long long v1412_fn(float x) { return x * 2; }
void fn_21(void) {
  g_u8 = g_b - g_st.bu1;
  for (uint8_t i = 0; i < g_us; i++) g_c = g_str[i];
  size_t v1366 = g_f;
  *g_pi = g_f;
  short v1367 = g_pi - g_arr;
  short v1368 = L'a' - 1;
  unsigned __int128 v1369 = g_i128 + g_u;
  unsigned _BitInt(200) v1370 = g_bi12 & 7;
  g_i = true + g_b;
  ptrdiff_t v1373 = g_c ? (g_sz ? ((g_u > 3) ? g_ul : g_u128) : g_c32) : (g_b ? g_ubi65 : (g_b ? g_s : g_pd));
  g_sc = 1 >> -1;
  g_us++;
  *g_ps16 += ~((((1000 <= g_sz) + 2) & __builtin_bswap32(true)));
  long v1374 = EOF + g_i;
  unsigned __int128 v1375 = (unsigned __int128)(-(g_efix)) / ("abc"[g_i]);
  long long v1376 = INT_MIN;
  double v1377 = g_u128 >> 100;
  ssize_t v1378 = g_len - sizeof(int);
  g_eneg = __builtin_choose_expr(1, 300, 2);
  g_st.bu1 = g_wc >> g_st.bu1;
  ptrdiff_t v1379 = g_pi - g_arr;
  unsigned short v1380 = (unsigned short)(__real__ g_cd) - (-((0x1.000002p0 + 3.4e38) * (g_sa[g_i].m_uc >> 16)));
  g_i = NAN;
  ptrdiff_t v1383 = EOF + g_i;
  g_ps->m_uc = 0.1f;
  g_u8 = ({ enum Fix t_ = ((-((long double)(g_ld))) / ((g_i8 > (g_st.bu16 / -4)) << 3)); t_ * 2; });
  wchar_t v1384 = 0x10000;
  ptrdiff_t v1385 = SIZE_MAX;
  g_i = 1e10;
  g_ps->bs5 = 127;
  g_eneg = ({ wchar_t t_ = g_ll; (t_ & 0xff); });
  g_uc *= ~0;
  uint64_t v1388 = g_ssz < 0 ? 0 : g_ssz;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] & 1;
  int v1390 = g_c32;
  wchar_t v1391 = g_b ? (g_c ? (g_c ? g_eneg : g_s) : 0) : (1 ? g_sz : (g_sz ? g_f : g_ll));
  g_ps->m_c = ((double)((-g_ps->m_f)));
  for (int i = 0; i < g_ps->m_sz; i++) g_buf[i] = i;
  *g_ps16 -= ((((g_s--) <= ({ int t_ = g_wc; t_ + 1; })) << g_u64) % 256);
  char32_t v1393 = (char32_t)((((-FLT_EPSILON) * (-g_ps->m_f)) / ((32767 * EOF) ? 1.0 : (g_ps->in.arr[-1 + g_i] * g_ul)))) * (((g_c16 % g_i) == sys_getc()) + 8);
  int v1394 = -1;
  g_b += 2;
  _Complex float v1396 = g_cf * g_d;
  g_st.bu3++;
  if (g_d <= UINT64_MAX) g_i++;
  g_sc = g_st.m_l--;
  g_u128 = (g_ps->bs5 < (g_ps->m_uc += sizeof g_buf)) ^ (sizeof g_buf == ({ int t_ = g_u8; t_ + 1; }));
  g_u8 = (__builtin_parity(g_ubi65) > (((300 <= (g_ll % 256)) + g_ull) + '\x80')) ^ (g_pp->in.v <= (({ int32_t t_ = g_st.bu1; t_; }) - g_us));
  g_efix = g_i;
  enum Fs v1407 = -1;
  uintptr_t v1408 = g_u32;
  g_efix = g_u >> 40;
  short v1411 = g_c == EOF;
  return;
}
__attribute__((unused)) static size_t v1418_fn(double x) { return x % 10; }
__attribute__((unused)) static enum Neg v1421_fn(unsigned char x) { return x % 10; }
__attribute__((unused)) static float v1436_fn(int x) { return x; }
__attribute__((unused)) static _Bool v1452_fn(int64_t x) { return -1; }
void fn_22(void) {
  g_i8 = g_i64 / -256;
  g_st.bu1 -= SHRT_MAX;
  g_st.m_sz++;
  int32_t v1413 = (int32_t)(!(({ size_t t_ = g_i64; t_; }))) + (({ *g_puc; }) < __builtin_choose_expr(1, 300, 0));
  unsigned char v1414 = "\xff"[0];
  { long i = 0; do { g_sz = i; } while (++i < sizeof g_buf); }
  enum Fs v1415 = (enum Fs)(32767) - ((long double)((g_ubi65 ? g_f : UINT_MAX)));
  g_arr[-1 + 2] = (U'\x10000' ^ __builtin_bswap32(U'\x10000'));
  g_ps->bu16 |= 1u << 15;
  g_i = true + g_b;
  g_arr[-1 + 2] = (g_cf + 1.0);
  unsigned short v1417 = g_sz ? (g_sz ? ((g_u > 3) ? g_eneg : g_l) : g_u32) : (g_i ? 1u : (g_b ? g_sc : g_b));
  size_t v1419 = g_p2 - g_p1 + 1;
  { int i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_i); }
  ssize_t v1420 = SYS_MIN(g_uc, 300);
  int v1422 = g_bi12;
  vari(0, (--g_st.bs12), ((g_ps->m_c ? g_ps->m_d : g_f) / __builtin_sqrtf(NAN)));
  wchar_t v1423 = 'a' + 200;
  if (g_d <= 16777217) g_i++;
  g_ul = (g_ps->m_c >= g_st.bw40) + (({ short t_ = (g_st.bu3++); t_; }) < ({ uintptr_t t_ = (128 * g_u8); t_; }));
  _BitInt(12) v1426 = (_BitInt(12))((g_ps->m_d / g_ps->m_d)) / g_sa[g_sz].m_i;
  if (g_d != UINT64_MAX) g_i++;
  enum Fix v1431 = NEG_A;
  g_ps->m_c = g_st.m_c;
  unsigned long long v1433 = SYS_HTONS(g_u);
  double v1434 = g_u128 & 0xffffffff;
  g_ps->m_s = SYS_MIN(!(100), ({ int t_ = g_puc[g_i]; t_ + 1; }));
  g_c32 /= g_st.m_l;
  long long v1435 = CHAR_MAX;
  { uint32_t i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < sys_strlen(g_str)); }
  g_st.bu16 = g_u16 & g_st.bs5;
  g_ps->m_u &= __builtin_bswap64(!(300));
  g_i = 1e10;
  _BitInt(128) v1439 = -1;
  wchar_t v1440 = (wchar_t)(__builtin_sqrtf(__real__ g_cd)) / (--g_st.bu3);
  unsigned v1441 = (unsigned)((g_pi[-1] << g_st.bu3)) + (__builtin_bswap64(*g_pu) >> g_st.bu3);
  g_ps->m_f = g_d;
  g_st.m_sz |= +(g_i32);
  double v1444 = g_cd;
  wchar_t v1445 = g_sz;
  g_u128 = g_u128 / (g_u | 1);
  g_ps->m_c = g_ld;
  g_l = (__builtin_bswap16(g_ps->in.arr[1]) <= __builtin_ffsll((4294967296 >> 64))) * (g_st.bu31 < ((_BitInt(3))((g_st.m_l - g_ps->bs5))));
  wchar_t v1446 = '\x80';
  uint64_t v1448 = g_f;
  if (g_ps->m_f != 2147483647) g_i++;
  g_pp->in.v >>= INT64_C(1);
  int v1451 = g_c16;
  g_st.bs5 = g_st.bu1 - g_st.bs12;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] & g_i;
  g_ssz = __builtin_offsetof(struct Big, tail);
  for (uint32_t i = 0; i < sys_strlen(g_str); i++) g_len = i + 1;
  uintptr_t v1453 = (uintptr_t)(((enum Fix)((g_st.bu1++)))) + g_st.m_uc;
  char16_t v1454 = g_len - sizeof(int);
  { uint8_t i = 0; do { g_i += i; } while (++i < g_ps->m_sz); }
  int v1456 = g_f + 0.5f;
  return;
}
__attribute__((unused)) static short v1467_fn(long x) { if (x) return x; return 0; }
__attribute__((unused)) static int v1480_fn(unsigned x) { return x; }
__attribute__((unused)) static float v1493_fn(long x) { return x % 10; }
void fn_23(void) {
  char v1457 = PTRDIFF_MIN;
  unsigned char v1458 = INT_MAX;
  float v1460[] = { g_i8, INT64_C(1), [3] = g_f };
  g_ps->m_i = !(*g_puc);
  *g_pu <<= g_sa[2].m_s;
  uint16_t v1464 = g_sz;
  for (short i = 0; i < 10; i++) g_arr[i % 10] = g_sz - i;
  int16_t v1465 = sys_bswap16(g_u);
  _Complex double v1466 = g_cd;
  g_i64 = ((--g_st.bs12) != (SHRT_MAX ? (({ int t_ = 0x7f; t_ + 1; }) ? (g_u8 | 63) : *g_ps16) : ((g_u8 += 65535) ? 1ULL : !(g_u128)))) * (((g_u32 > ((false == sizeof(struct Big)) + 2)) - g_eneg) >= ((size_t)(g_sa[1].bu8)));
  int8_t v1468 = g_i % 256;
  *g_ps16 -= ((g_ps->bu3 ? (g_st.m_sz ? g_st.m_sz : g_ps->in.arr[-1 + g_i]) : (1000 ? g_ps->in.arr[-1 + g_i] : -1u)) + (--g_s));
  g_ssz = g_u16 << 0;
  --g_s;
  __int128 v1469 = g_l < 0 ? (g_i ? (g_b ? g_b : g_i) : g_u128) : (g_l < 0 ? 0 : ((g_u > 3) ? g_wc : g_u8));
  g_i = INFINITY;
  g_c = g_st.m_c--;
  _Complex double v1472 = g_i;
  __int128 v1473 = g_i128 + g_u;
  g_uc = ++g_uc;
  { uint8_t i = g_sz; while (i--) g_s = i * 2; }
  if (g_ps->m_f != INT_MAX) g_i++;
  uint32_t v1476 = (char *)g_ps - (char *)g_sa;
  g_i64 -= (g_bi12 ? (__builtin_bswap64(g_i8) ? (g_u16++) : (&g_buf[8] - &g_buf[1])) : (300 ? (g_pp->in.v >> 7) : g_st.bs5));
  { unsigned i = g_i; while (i--) g_c = g_str[i]; }
  g_ps->in.arr[-1 + g_i] >>= 1L;
  g_st.bu31 %= (++g_c);
  g_c16 = g_b + 7;
  *g_ps16 -= ({ _Bool t_ = UINT64_C(0xffffffffff); t_; });
  g_b = __builtin_constant_p(g_i);
  uint64_t v1478 = g_u64;
  g_i16 = __builtin_signbit(g_f);
  g_efix = g_ll >> 24;
  for (ptrdiff_t i = 0; i < 10; i++) g_us = i << 1;
  unsigned _BitInt(1) v1479 = 2047wb;
  *g_puc += g_sz;
  size_t v1481 = UINT_MAX;
  *g_puc = (g_puc[g_i] &= (g_st.m_s - g_ps->bu3));
  char32_t v1482 = g_u % 256;
  char v1483 = L'\xffff';
  uint16_t v1485[] = { FLT_EPSILON, 256, [3] = (g_bi12 <<= *g_pu) };
  g_i = g_eneg < g_u;
  g_b = g_s / g_b;
  g_f = 256.0;
  for (uint32_t i = 0; i < g_ps->m_sz; i++) g_us = i << 1;
  g_ps->bu16 ^= ((g_i128 != g_eneg) << 256);
  uintptr_t v1496 = g_u % 256;
  g_u16 = __builtin_clz(g_u | 1);
  _Bool v1497 = g_b + g_b;
  g_i8 = g_u64 / 2;
  unsigned long long v1498 = SYS_HI(g_u);
  float v1499 = (INT64_C(1) ? ((double)(1.0)) : ((long double)(g_i16)));
  g_efix = __builtin_offsetof(struct Big, tail);
  char v1501 = EOF + g_i;
  *g_pi >>= ((g_ssz ^ g_ll) == g_st.bs5);
  g_uc = g_b ? 255 : 256;
  g_u128 = (((g_ps->in.arr[1] >= +(UINT8_C(255))) + 2) <= +(SYS_MIN(g_sa[1].bu8, g_ps->bs5))) ^ (-32769 <= sizeof(g_arr) / sizeof(g_arr[0]));
  return;
}
__attribute__((unused)) static char v1505_fn(size_t x) { return x + 1; }
__attribute__((unused)) static int8_t v1518_fn(int64_t x) { return x ? 255 : 256; }
__attribute__((unused)) static float v1528_fn(double x) { return x >> 8; }
__attribute__((unused)) static int v1541_fn(int64_t x) { return x % 10; }
void fn_24(void) {
  g_us++;
  wchar_t v1503 = WCHAR_MAX;
  g_u16 %= sizeof(g_arr) - (g_ps->m_sz |= g_i32);
  short v1504 = '0' + g_i;
  int v1506 = true;
  enum Fs v1510 = g_s;
  g_i8 %= (g_buf[g_i] |= ((_BitInt(3))(g_c)));
  for (short i = sys_strlen(g_str); i > 0; --i) g_len = i + 1;
  _Bool v1511 = "\xff"[0];
  unsigned char v1512 = 'ab';
  int32_t v1513 = (int32_t)(g_ull) * ((unsigned short)((g_ps->bu16 += INT16_C(-1))));
  g_i128 ^= g_ps->m_sz;
  g_ps->m_f *= NEG_B;
  for (unsigned char i = g_l; i > 0; --i) g_sz = i;
  g_c16 = ({ unsigned long long t_ = (2147483648.0 * 32); t_; });
  g_ps->m_sz = rf_uc(-(g_wc));
  g_sa[g_i].m_uc ^= ~g_uc;
  enum Fs v1517 = 32767;
  int32_t v1519 = (g_u64 & 0xffffffffu);
  unsigned char v1520 = -1;
  double v1521 = g_cf;
  char v1522 = 0x10000;
  unsigned __int128 v1523 = g_ll;
  *g_puc = ((intptr_t)((g_st.m_us += g_i32)));
  g_sa[1].bu8 = (g_buf[g_i] |= (1 << 15));
  g_puc[g_i] = g_st.m_sz;
  g_eneg = -1;
  g_bi12 = ({ char32_t t_ = *g_pi; t_ * 2; });
  uintptr_t v1529 = (uintptr_t)(((++g_st.bu3) % -4)) - ((200 % -4) >> 7);
  g_puc[g_i] ^= 200;
  _BitInt(12) v1530 = g_bi12;
  g_sc = g_s / 3;
  g_c++;
  g_i = g_d;
  unsigned short v1533 = PTRDIFF_MIN;
  unsigned long v1534 = true;
  g_efs = g_s << 32;
  unsigned char v1535 = g_c;
  wchar_t v1536 = 'ab';
  g_i32 = g_ull / g_u;
  _BitInt(12) v1537 = (_BitInt(12))((g_ps->m_s = (SCHAR_MIN ^ g_ps->m_c))) / (*g_pu ? (0.1 - g_d) : rf_uc(UINT32_MAX));
  g_sa[g_sz].m_i /= (__builtin_clz(g_u128 | 1) << g_st.bu3);
  g_i = g_f * g_i;
  *g_pi <<= g_st.bs5;
  g_l ^= ((g_wc++) == (g_ps->in.arr[-1 + g_i] &= CHAR_BIT));
  *g_pu = E1_B;
  g_st.m_l++;
  unsigned __int128 v1540 = g_u128 & 0xffffffff;
  *g_puc = sizeof(g_arr) / sizeof(g_arr[0]);
  g_sz |= (*g_pu - (++g_c16));
  long double v1542 = (0.1 * 0x1p128);
  g_i = 1e10;
  long long v1547 = g_f + 0.5f;
  _Complex float v1548 = g_cd * 2;
  signed char v1549 = '0' + g_i;
  g_s = g_uc * g_b;
  return;
}
__attribute__((unused)) static unsigned v1556_fn(long x) { return 300; }
__attribute__((unused)) static unsigned v1565_fn(size_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static char v1590_fn(double x) { return x % 10; }
__attribute__((unused)) static unsigned char v1597_fn(unsigned x) { return x & 0xff; }
__attribute__((unused)) static unsigned v1600_fn(long x) { return 1.5; }
void fn_25(void) {
  _Bool v1550 = '\0';
  char16_t v1551 = sys_strlen(g_str);
  g_u16 = (1 != LONG_MAX) - (((g_ll >= g_i8) - 2) == 65536);
  unsigned char v1552 = (g_p1 - g_p2) / 2;
  g_ps->in.arr[1] = (++g_st.bs1);
  unsigned __int128 v1553 = (__int128)1 << 100;
  double v1554 = INT64_C(1);
  g_eneg = g_e1;
  for (size_t i = 0; i < g_us; i++) g_len = i + 1;
  if (g_ps->m_f != 0) g_i++;
  unsigned long v1563 = g_c ? (g_l < 0 ? (g_b ? g_ubi65 : g_efs) : 300) : (g_l < 0 ? g_i16 : (g_l < 0 ? g_i : 0));
  signed char v1564 = g_i ? (0 ? (g_c ? g_u128 : g_ll) : g_c32) : (g_l < 0 ? g_c32 : (g_i ? g_c32 : g_efs));
  g_ps->in.arr[g_uc] = g_efix;
  for (short i = g_u; i > 0; --i) g_sz = i;
  for (uint8_t i = 0; i < sizeof g_buf; i++) g_us = i << 1;
  char v1566 = U'\x10ffff';
  g_i = NAN;
  long v1569 = g_pi - g_arr;
  union Un v1573 = { .l = INT16_MIN };
  unsigned char v1575 = g_pend - g_p1;
  uint8_t v1576 = u'\xff';
  g_ps->m_i = (g_ull ? (g_st.bu1 ? g_ps->in.arr[g_uc] : E1_B) : (g_pp->in.v ? g_i32 : 0x80000000));
  g_l = ({ enum Fix t_ = (true % 10); t_; });
  short v1577 = sizeof g_arr / sizeof g_arr[0];
  unsigned short v1578 = SYS_HI(g_u);
  g_i = 2.5f;
  double v1581 = __real__ g_cd;
  ssize_t v1582 = g_len;
  unsigned long long v1583 = g_i128;
  int v1584 = WCHAR_MAX;
  uint16_t v1585 = g_i8;
  g_d = g_f * 2.0;
  g_i = true + INT_MAX;
  g_u128 = g_b << g_b;
  g_u64 = ({ size_t t_ = ((unsigned long)(NEG_A)); t_ + 1; });
  g_ps->m_d *= (g_ps->bs5 * g_st.bw40);
  for (size_t i = 10 - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  int64_t v1591 = g_i % 256;
  short v1592 = "\xff"[0];
  for (long i = 0; i < g_i; i++) g_us = i << 1;
  int v1593 = PTRDIFF_MIN;
  g_u64 = __builtin_bswap32(g_u);
  _Bool v1594 = g_sz;
  unsigned char v1595 = g_ubi65;
  long long v1596 = g_u128 * 2;
  *g_ps16 -= (++g_wc);
  if (g_f > 0x7fffffff) g_i++;
  g_ssz = g_u32 / 0x10000;
  _BitInt(12) v1601 = (_BitInt(12))((g_st.m_l ? g_ps->m_f : 16777217.0)) - g_st.m_u;
  char16_t v1602 = g_c;
  int16_t v1603 = sizeof(g_i) * CHAR_BIT;
  struct St v1604 = { .m_c = (g_i16 + g_pi[-1]), .m_uc = (g_sa[2].m_s << 4), .in = { .arr = { (g_ll >> 64), (g_efs << 64) } }, .bu3 = g_u64 };
  g_i = NAN;
  g_sa[g_i].m_uc ^= 0x100;
  char32_t v1611 = U'\x10ffff';
  return;
}
__attribute__((unused)) static int8_t v1621_fn(unsigned char x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int8_t v1637_fn(float x) { return x ? 255 : 256; }
unsigned char fn_26(void) {
  g_st.m_u = g_ps->in.arr[1];
  uint64_t v1613 = (31 ? __builtin_nanf("") : (16777216.0 * 1.0L));
  size_t v1614 = g_pi - g_arr;
  { unsigned i = g_l; while (i--) g_ps->in.arr[i & 3] = i; }
  g_b++;
  uint8_t v1616 = _Alignof(struct Big);
  g_i64 = g_u128 << (g_u & 31);
  size_t v1618 = 0x1p-150;
  take_u(((uint32_t)((g_ll &= (NEG_A ^ UINT_MAX)))));
  --g_st.m_l;
  g_us &= (g_b--);
  unsigned char v1619 = sys_getc();
  for (long i = 0; i < g_us; i++) g_ps->in.arr[i & 3] = i;
  unsigned short v1620 = 1 ? (g_l < 0 ? (g_sz ? g_wc : g_sz) : g_ll) : (g_l < 0 ? g_eneg : (1 ? g_u : 255));
  ssize_t v1622 = (g_u32 & 0xffff);
  g_i = ({ __int128 t_ = (((g_ps->m_d + '\0') + 1.0f) + ((g_c32 * g_pp->in.v) ? ((g_st.m_uc * g_ubi65) ? ('a' / 0x1000000) : 1ULL) : ((g_i32 - 1ULL) ? g_c16 : sys_strlen(g_str)))); t_ + 1; });
  for (ssize_t i = 10 - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  g_c = ({ unsigned __int128 t_ = (g_ssz = (((UINT64_C(0xffffffffff) < 200) * 256) ? ((g_e1 = g_puc[g_i]) ? __builtin_clz(true | 1) : -(1)) : (-(g_bi12) ? ({ E1_A; }) : (USHRT_MAX + g_st.bs12)))); t_ + 1; });
  g_u16 = ({ enum E1 t_ = ({ (__builtin_bswap64(128) - (g_st.bu1 << 15)); }); t_ + 1; });
  ssize_t v1623 = UINT8_C(300);
  char16_t v1624 = g_ssz;
  { size_t i = g_u; while (i--) g_f += i; }
  g_ul = (g_uc <= __builtin_clrsb(({ g_wstr[g_i]; }))) + (g_arr[-1 + 2] != g_u8);
  g_c32 = g_ubi65 << 1;
  short v1626[] = { ((g_st.bw40--) == (g_st.m_uc += g_fp_uc(g_c32))), 0xffff, [3] = g_f };
  g_arr[-1 + 2] = offsetof(struct St, m_l);
  enum Fix v1632 = -1;
  int v1634 = g_u128 & 0xffffffff;
  int32_t v1635 = sys_getc();
  g_i8 = __builtin_bswap16(g_us);
  short v1636 = offsetof(struct St, m_sz);
  g_sc = __builtin_abs(g_i);
  int32_t v1638 = WCHAR_MAX;
  g_us = g_i64 << 8;
  int v1640 = g_d * 100;
  g_wc = g_st.bu31 * g_uc;
  take_i((((g_ps->in.arr[1] >= g_ps->bu3) ? (g_ps->m_u ? (0x7f ^ g_u16) : *g_ps16) : (g_ps->m_u ? (g_ps->in.arr[-1 + g_i] += 255u) : (SYS_NUL / 3))) >= (--g_u8)));
  g_ps->cbv(g_ps->m_uc);
  unsigned v1641 = INT_MIN;
  _Bool v1642 = g_cf * g_d;
  g_ps->cbv(((int16_t)(((g_uc &= g_b) == ((unsigned _BitInt(65))(g_st.bu16))))));
  g_ps->m_f = g_ll;
  --g_us;
  g_i16 = __builtin_types_compatible_p(int, long);
  g_pp->in.v *= 3.4e38;
  double v1645 = g_str[g_sz];
  vari(0, (g_b += SYS_MIN(32767, ((g_ps->bu3 > g_ps->m_c) + 3))), (((g_pi - g_arr) ? (g_efix ? UINT8_C(300) : g_ps->m_uc) : (((__int128)(g_sa[g_i].m_uc)) ? ({ int t_ = _Alignof(long double); t_ + 1; }) : (g_ps->m_uc ? (g_ps->bs5 ? SHRT_MAX : UINT8_MAX) : (g_ubi65 ? g_ps->in.arr[g_uc] : g_i128)))) + (-(256) ? (__builtin_ffsll(-32769) ? (E1_A << 31) : ({ E1_B; })) : ((--g_st.bu31) ? (g_u >= g_eneg) : (0b1111 ? ((1ULL << 40) ? 'a' : (1u << 31)) : (0xfff ? ~0 : *g_ps16))))));
  g_i8 %= g_efs;
  g_ps->in.arr[g_uc] = ((intptr_t)(((uint32_t)(({ g_l; })))));
  g_wc = g_s << g_sc;
  g_b++;
  g_u = __builtin_abs(g_i);
  enum E1 v1648 = (g_p1 - g_p2);
  g_st.bu8 = g_st.bu31 % g_sc;
  g_u64 = g_u16 >> 8;
  g_us = g_c16 ^ g_st.bu31;
  g_us = __builtin_bswap64(g_ull);
  __int128 v1649 = (__int128)((--g_c16)) + g_wc;
  return 0;
}
__attribute__((unused)) static char v1654_fn(char x) { return x & 0xff; }
__attribute__((unused)) static unsigned v1683_fn(unsigned char x) { return x - '0'; }
__attribute__((unused)) static size_t v1691_fn(size_t x) { return x ? 255 : 256; }
__attribute__((unused)) static short v1693_fn(float x) { return x; }
__attribute__((unused)) static enum Neg v1703_fn(size_t x) { return x ? 255 : 256; }
int fn_27(void) {
  long double v1650 = g_ps->m_d;
  float v1652 = ({ g_arr[-1 + 2]; });
  { ptrdiff_t i = 0; do { g_i += i; } while (++i < sizeof g_buf); }
  char v1655 = L'a' - 1;
  g_wc = g_wc ^ -1;
  if (g_f != g_ll) g_i++;
  enum Neg v1658 = (enum Neg)(({ int t_ = false; t_ + 1; })) + (-4294967295.0);
  *g_ps16 -= !(INT8_MAX);
  g_ps->m_uc = (EOF - g_ssz);
  unsigned __int128 v1659 = g_i ? (g_i ? ((g_u > 3) ? g_eneg : g_pd) : g_u16) : ((g_u > 3) ? g_c32 : (g_c ? g_c16 : g_bi12));
  vari(0, (-16777217.0), (g_ld / 1e308));
  g_d = g_d;
  double v1662 = 1.0f;
  uint64_t v1664 = (g_u16 >> 8);
  size_t v1665 = g_l;
  for (uint8_t i = g_ps->m_sz; i > 0; --i) g_len = i + 1;
  g_i = g_d;
  g_ps->m_sz = g_e1;
  _Complex double v1668 = 1.0;
  g_u64 = g_b + 1;
  g_st.bu3 -= g_e1;
  { unsigned char i = 0; do { g_u = i; } while (++i < g_u); }
  g_st.m_i = ({ INT_MIN; });
  g_u64 = ({ ptrdiff_t t_ = ((g_sa[2].m_s > g_st.m_s) << 256); (t_ & 0xff); });
  int v1670 = (int)((FIX_B != SIZE_MAX)) - (FIX_B - -1u);
  enum Fs v1674 = -1;
  _Bool v1676 = ((float)(CHAR_MAX));
  unsigned char v1677 = g_c;
  g_i = 2.5f;
  g_st.m_sz = ((g_ssz > g_ps->m_u) | 3);
  g_u16 = g_sc >> 31;
  _Bool v1680 = g_b + g_b;
  unsigned short v1681 = (unsigned short)(~(g_sc)) + __builtin_labs(g_us);
  signed char v1682 = SYS_ABS(g_i);
  for (uint32_t i = 0; i < g_us; i++) g_s = i * 2;
  double v1684 = SYS_MIN(g_st.m_uc, g_l);
  struct Pair v1688 = { g_efix, { sys_fabsf(0.1L) } };
  vari(0, g_ps->in.arr[g_uc], (*g_pi ^ sizeof(g_arr) / sizeof(g_arr[0])));
  unsigned char v1692 = g_p2 - g_p1 + 1;
  g_us += g_f;
  g_ull -= (g_st.bu3++);
  signed char v1694 = '0' + g_i % 10;
  g_st.bs12 &= (g_c16 = 100);
  g_i = -0.5;
  g_st.bw40++;
  uintptr_t v1697 = g_sz;
  uint8_t v1698 = "abc"[1];
  uintptr_t v1699 = g_u8;
  unsigned short v1700 = sys_tolower(g_c);
  long v1701 = PTRDIFF_MIN;
  signed char v1702 = u'\xff';
  g_ps->m_f = g_i;
  unsigned char v1706 = g_p1 - g_p2;
  __int128 v1707 = (unsigned __int128)UINT64_MAX + 1;
  g_st.bu1 *= 0xffffffff;
  return 0;
}
__attribute__((unused)) static long long v1712_fn(float x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static short v1723_fn(char x) { return x % 10; }
__attribute__((unused)) static int v1728_fn(char x) { return 1.5; }
__attribute__((unused)) static int8_t v1729_fn(unsigned x) { return x; }
__attribute__((unused)) static _Bool v1741_fn(int64_t x) { return 1.5; }
unsigned char fn_28(void) {
  g_ps->bs5 = sizeof(struct Big);
  unsigned v1708 = &g_buf[8] - &g_buf[0];
  ptrdiff_t v1709 = g_ssz < 0 ? 0 : g_ssz;
  g_ps->m_c &= __builtin_popcount((++g_s));
  int8_t v1710 = (g_u32 & 0xffff);
  g_u64 = (({ unsigned long t_ = (g_eneg |= (g_eneg &= g_ps->m_u)); t_; }) == ((_BitInt(128))((((++g_st.bu16) == ((_BitInt(12))('\xff'))) - 2)))) & (+(g_ps->in.arr[1]) < ((int)(((g_buf[g_i] / g_i) ^ (U'\x10000' < g_st.bs12)))));
  g_sa[1].bu8 /= g_cf;
  g_sa[g_i].m_uc <<= (*g_puc << g_uc);
  int v1711 = (unsigned __int128)UINT64_MAX + 1;
  g_wc = ((*g_pu ^ ((long)(((ptrdiff_t)(INT8_MAX))))) != g_u32) + (-(4294967296) == *g_puc);
  g_st.bu16 &= ({ ({ int t_ = (--g_i16); t_ + 1; }); });
  unsigned char v1714 = ((g_ps->m_d * 65536) + (g_ps->in.arr[g_uc] ^ (g_ll ? (offsetof(struct St, m_l) ? g_puc[g_i] : g_arr[-1 + 2]) : (UINT32_C(1) ? 100 : g_sa[g_i].m_uc))));
  take_b((g_st.bu1 <<= ((g_st.bs12 > sys_tolower(g_c)) | 255)));
  char v1715 = INT_MAX;
  g_st.m_uc = g_u16 | 8;
  intptr_t v1716 = (g_u8 << 8);
  g_b++;
  g_uc = g_b ? 255 : 256;
  int v1718 = U'\x10ffff';
  g_b = g_u64 << 63;
  uint16_t v1719 = (g_u64 >> 32);
  for (long i = 0; i < sizeof g_buf; i++) g_buf[i] = i;
  int64_t v1720 = (int64_t)(g_st.m_i) * ((char32_t)(g_sz));
  char v1722 = g_f;
  g_uc = ++g_st.m_l;
  g_i64 = ({ enum Fs t_ = 1e10; t_ * 2; });
  g_u16 = g_st.bs5 - g_i8;
  unsigned long v1724 = (unsigned long)(g_pi[-1]) * 0x1p-150;
  g_ps->m_uc++;
  int v1725 = g_u128 & 0xffffffff;
  unsigned long long v1726 = g_l < 0 ? ((g_u > 3) ? (0 ? g_c16 : -1) : 1.5) : (g_c ? g_ul : (1 ? g_ul : UINT_MAX));
  g_e1 = ((g_ubi65 |= g_ps->m_i) == (g_u128 != ((g_sa[g_i].m_uc <<= *g_puc) % (g_i | 1)))) - (g_sc == g_wc);
  g_u16 = g_ps->m_uc--;
  wchar_t v1727 = u'\xff';
  for (short i = 0; i < g_sz; i++) g_buf[i] = i;
  g_sa[2].m_s = (({ int t_ = ((INT64_MIN <= g_st.bw40) + 2); t_ + 1; }) ? (-1wb ? sizeof(struct Big) : (('\x80' ? (0xffff ? 15 : g_c) : (g_pp->in.v ? g_st.bu1 : g_sa[g_i].m_uc)) ? (g_st.bs5 ? (int)sizeof(g_st.bw40) : g_e1) : (({ unsigned _BitInt(200) t_ = UINT16_MAX; t_; }) ? ((int16_t)(UINT32_MAX)) : INT8_MAX))) : (g_st.bs1 ? g_uc : g_ps->m_uc));
  g_fp_v(g_ps->m_uc);
  *g_ps16 -= UINT_MAX;
  g_ps->bs5 %= g_i64;
  g_st.m_uc = ((double)(__builtin_ctzll((*g_puc ^ (1 << 15)) | 1)));
  unsigned _BitInt(65) v1730 = (g_u > 3) ? ((g_u > 3) ? (g_sz ? g_pd : g_c32) : g_c32) : (0 ? g_u : (1 ? g_u : g_c));
  __int128 v1731 = g_l < 0 ? (g_i ? (g_sz ? g_sc : g_i32) : g_ssz) : (g_sz ? g_u128 : (g_c ? 255 : 0));
  unsigned char v1732 = g_i;
  int16_t v1733 = PTRDIFF_MIN;
  int v1734 = g_c - '0';
  g_i = g_eneg | NEG_B;
  g_u16 = ({ unsigned _BitInt(200) t_ = __builtin_labs((g_u128 &= (g_l | g_st.m_uc))); t_; });
  g_ps->m_uc = (g_eneg |= -((INT32_MAX + g_st.m_s)));
  g_u = __builtin_offsetof(struct Big, tail);
  g_l = (__builtin_clrsb((+(65535) - ((_BitInt(12))(8)))) == g_c32) * ((++g_i16) == (((({ unsigned _BitInt(65) t_ = u'x'; t_; }) != (g_ssz ? (g_st.m_sz ? g_st.m_sz : g_st.m_u) : (CHAR_MAX ? g_st.bu16 : g_puc[g_i]))) * 256) % 0x1000000));
  char16_t v1739 = g_wc + 1;
  g_u128 = ({ unsigned _BitInt(1) t_ = g_uc; t_ + 1; });
  int8_t v1740 = g_u;
  short v1742 = CHAR_MAX;
  g_pi[-1] = g_us;
  return 0;
}
__attribute__((unused)) static size_t v1769_fn(long x) { return x * 2; }
__attribute__((unused)) static size_t v1790_fn(float x) { return 300; }
void fn_29(void) {
  g_wc = g_ps->m_i--;
  g_c32 = g_eneg / 257;
  uint32_t v1743 = g_sz / 2;
  g_us = ({ enum Neg t_ = ((g_ps->in.arr[-1 + g_i] < sizeof(int)) | 2); t_; });
  g_i = true + 1;
  float v1745 = (256.0 / g_f);
  _Bool v1747 = '\xff';
  g_u8 = 1 >> g_st.bu3;
  uint16_t v1748 = sys_getc();
  unsigned __int128 v1749 = g_i128 >> 64;
  g_ps->cbv((g_u8 & g_i16));
  g_l = ((g_ps->in.arr[-1 + g_i] + g_eneg) != (*g_puc << g_uc)) ^ (((u'x' > g_st.m_s) << 256) >= (1wb - 16));
  short v1750 = 'x';
  _Bool v1751 = CHAR_MAX;
  uint8_t v1752 = SYS_MIN(g_uc, 300);
  enum Neg v1753 = g_u64;
  g_i = 3.0;
  g_c16 = g_u32 / g_u;
  *g_ps16 -= ((int64_t)(g_efs));
  g_u64 = __builtin_popcount(g_u);
  enum Neg v1756 = g_uc;
  unsigned _BitInt(1) v1760 = g_ubi65;
  g_i32 = g_ll >> 40;
  if (g_f == 1) g_i++;
  g_ps->m_u = ((short)(g_i));
  unsigned __int128 v1763 = g_i128;
  vari(0, INT64_MIN, (g_u16--));
  signed char v1764 = "abc"[1];
  _BitInt(128) v1765 = (_BitInt(128))(sys_bswap16(g_st.bs5)) + g_cf;
  int32_t v1766 = (int32_t)(sys_lo8(g_i)) * 1.0;
  uintptr_t v1767 = g_u8;
  unsigned char v1768 = (unsigned char)(SYS_NUL) + 4294967296;
  g_sa[g_i].m_uc ^= 0xff;
  uint8_t v1770 = g_sz ? (g_l < 0 ? (g_l < 0 ? g_u32 : g_e1) : 1.5) : (1 ? g_u : (g_b ? g_pd : g_u32));
  _BitInt(3) v1771 = (_BitInt(12))g_i;
  g_efix = g_wc >> 64;
  struct St *v1776 = &(struct St){ .m_s = ((float)(g_ps->m_f)), .bs5 = g_ps->in.arr[-1 + g_i] };
  int v1777 = sizeof(int) * 100;
  g_i = g_f;
  unsigned v1780 = EOF + g_i;
  g_st.m_sz >>= SYS_MIN(g_st.m_u, g_wc);
  __int128 v1781 = (__int128)((g_st.bu8--)) / g_d;
  uint64_t v1782 = g_pd;
  struct Pair v1785 = { __builtin_clz(g_sz | 1), { (L'\xffff' * g_ps->bu16) } };
  g_st.m_us = g_st.bs1 + g_c16;
  { short i = sys_strlen(g_str); while (i--) g_i += i; }
  char v1789 = 0x1p64;
  short v1791 = sys_getc();
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] & g_uc;
  g_ssz = ({ intptr_t t_ = ~(EOF); (t_ & 0xff); });
  g_fp_v(INT64_MIN);
  char v1792 = 'a' + 200;
  g_uc = g_st.m_us--;
  _Bool v1793 = '\xff';
  g_st.bu8 = g_st.bs12 * g_uc;
  g_c = g_u64 >> 15;
  int64_t v1794 = g_u64;
  g_ps->m_d *= 3.4e38;
  return;
}
int fn_30(void) {
  unsigned _BitInt(200) v1795 = (_BitInt(12))g_i;
  for (unsigned i = sys_strlen(g_str) - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_st.bu8 *= ((double)(g_f));
  g_st.bu1 &= ((g_ps->m_uc >> 63) ? (((int8_t)(g_st.bu8)) ? *g_pu : (++g_st.bs12)) : ((-1 | g_ps->in.arr[-1 + g_i]) ? ((g_sa[g_i].m_uc >= LONG_MAX) - g_u64) : sys_tolower(g_c)));
  _BitInt(3) v1796 = g_l < 0 ? (g_sz ? (1 ? -1 : g_eneg) : g_u) : (g_l < 0 ? g_bi12 : ((g_u > 3) ? g_i32 : g_c16));
  g_st.m_s *= __builtin_abs((1 >> g_st.bu3));
  g_ps->bu3 /= ((g_ld * 0x1p24) + HUGE_VALF);
  unsigned __int128 v1797 = g_i128 >> 64;
  double v1798 = 1.0;
  char v1799 = sys_lo8(g_i);
  g_b++;
  g_ps->m_s = g_ps->bu16;
  float v1801 = -0.0;
  g_pd /= (SYS_MIN(0xffff, UINT64_C(0xffffffffff)) + L'\xffff');
  g_f = g_sz;
  g_e1 = __builtin_types_compatible_p(int, long);
  unsigned long v1805 = SYS_HTONS(g_u);
  g_b++;
  g_u16 = (((long long)((-32769 - g_i))) > E1_B) & (PTRDIFF_MAX == sizeof g_buf);
  g_arr[-1 + 2] += (--g_st.bw40);
  g_arr[-1 + 2] = ((double)(g_ps->m_d));
  g_arr[-1 + 2] = '\xff';
  take_u((sys_fabsf(g_ld) + (-0.0 - 0.0)));
  *g_ps16 = g_ps->in.arr[g_uc];
  vari(0, g_ll, E1_B);
  _Complex double v1807 = g_cd * 2;
  uint8_t v1808 = '\x80';
  long v1809 = sys_bswap16(g_u);
  g_u32 = g_uc << 40;
  g_st.m_us = (g_eneg &= 2);
  g_st.m_sz |= g_st.m_l;
  int32_t v1810 = UINT8_C(300);
  uint64_t v1812 = g_f + 0.5f;
  uint8_t v1813 = '\x80';
  { unsigned i = 0; do { g_c = g_str[i]; } while (++i < g_sz); }
  unsigned _BitInt(65) v1814 = (unsigned _BitInt(65))(g_d) - g_ll;
  enum Fs v1818 = g_i;
  g_st.m_l = g_fp_uc(g_i64);
  g_ps->in.arr[-1 + g_i] %= g_u128;
  take_s((&g_buf[8] - &g_buf[1]));
  g_pd = ({ _Bool t_ = __builtin_fabs((255.0 / 16777216.0)); t_ + 1; });
  g_ubi65 = ({ enum Fix t_ = ((0x1.000002p0 * g_ps->m_d) * HUGE_VALF); t_ + 1; });
  char v1819 = INT64_MAX;
  g_ps->in.arr[1] += (__builtin_nanf("") * g_f);
  enum Fix v1820 = (enum Fix)((--g_st.bu16)) + (g_st.bu8++);
  char16_t v1821 = g_wc + 1;
  { int i = 0; do { g_i += i; } while (++i < 10); }
  double v1822 = 3.4e38;
  g_ps->in.arr[1] /= g_pi[-1];
  unsigned long long v1824 = sys_getc();
  g_pi[-1] = ((int)((g_st.bu31 - ~0u)));
  _Bool v1826 = (g_cd * 2);
  struct St *v1831 = &(struct St){ .m_s = ((g_wc << g_uc) ? __builtin_fabs(NAN) : g_wc), .bs5 = g_st.bu3 };
  g_st.bs5 *= (({ g_i16; }) ^ (g_ps->bu3 ^ '\0'));
  g_i = true + INT_MAX;
  (*g_fp_v)((g_ld + 0.5));
  wchar_t v1833 = (wchar_t)(+(0x80000000)) / __builtin_abs((g_buf[g_sz] += '\x80'));
  long double v1834 = 1 ? (g_l < 0 ? (g_l < 0 ? g_c : g_i16) : g_u) : (g_c ? g_uc : ((g_u > 3) ? g_ubi65 : g_i64));
  ptrdiff_t v1835 = &g_buf[8] - &g_buf[0];
  g_st.m_sz /= g_ps->m_d;
  return 0;
}
__attribute__((unused)) static short v1839_fn(unsigned char x) { return x + 1; }
__attribute__((unused)) static short v1860_fn(float x) { return x % 10; }
__attribute__((unused)) static size_t v1864_fn(unsigned char x) { return x % 10; }
__attribute__((unused)) static _Bool v1866_fn(size_t x) { return x ? 255 : 256; }
unsigned char fn_31(void) {
  ptrdiff_t v1836 = (g_u32 & 0xffff);
  g_b++;
  g_pp->in.v = ({ int t_ = ((g_arr[-1 + 2] < (g_u8 | g_ll)) + 1); t_ + 1; });
  { unsigned char i = 0; do { g_c = g_str[i]; } while (++i < sizeof g_buf); }
  uint16_t v1838 = SYS_MIN(g_uc, 300);
  g_ps->bs5 = __builtin_ctzll(u'x' | 1);
  g_i8 = g_st.bw40 * 0x7f;
  g_us = g_u64 << 1;
  unsigned _BitInt(65) v1840 = g_b ? (g_l < 0 ? (g_sz ? g_u : g_ul) : g_wc) : (g_sz ? g_i32 : ((g_u > 3) ? g_efs : g_sz));
  g_st.m_l = (g_st.bu8--);
  enum Neg v1841 = (enum Neg)(({ unsigned t_ = ((INT16_C(-1) ^ offsetof(struct Big, tail)) != (g_st.m_us ? (g_e1 ? INT16_C(-1) : g_ps->bs5) : (g_puc[g_i] ? FS_N : EOF))); t_; })) + g_cf;
  g_st.bu8 *= __builtin_popcount((g_u8++));
  vari(0, (((g_efix += g_eneg) < g_ll) << 1), (g_cf + 1.0));
  intptr_t v1842 = (intptr_t)(g_cd) - -(({ int t_ = g_arr[-1 + 2]; t_ + 1; }));
  int8_t v1843 = INT8_MIN;
  char v1845 = g_d * 100;
  g_ps->bu16 |= 0x100;
  int32_t v1846 = g_sz / 2;
  --g_st.m_us;
  _Bool v1847 = 2;
  if (g_f == 16777216) g_i++;
  struct St *v1854 = &(struct St){ .m_s = SYS_NUL, .bs5 = SYS_NUL };
  g_ps->m_i = (((--g_st.bu3) ? g_cd : (true ^ INT64_C(1))) / (({ g_ps->m_uc; }) % 16));
  *g_puc *= (1 ^ g_ps->m_s);
  g_ps->m_c %= sys_tolower(g_c);
  int16_t v1855 = sizeof g_buf - 1;
  __int128 v1856 = (__int128)(-(g_ps->in.arr[-1 + g_i])) + ({ ({ (-128 >= 63); }); });
  signed char v1857 = sys_lo8(g_i);
  g_ps->in.arr[g_uc] = (((0x7fffffff <= g_ul) + 2) <= ({ (g_eneg << 24); }));
  *g_puc += g_uc;
  g_ps->in.arr[g_uc] = ((-1.0f) - ((float)(((double)(g_u)))));
  g_fp_v((g_st.bu8--));
  int v1858 = '\x80';
  short v1859 = '0' + g_i % 10;
  g_ssz = g_u64 << 24;
  g_st.bw40 = g_st.bu31 + g_st.bu1;
  g_efs >>= (~((*g_puc - sizeof(int))) - g_us);
  g_u64 = g_sc / 16;
  g_i /= ((g_pp->in.v != 0b1111) << g_ll);
  *g_puc += 1;
  intptr_t v1861 = (g_u32 & 0xffff);
  float v1862 = UINT8_C(300);
  uint32_t v1863 = 1 ? (0 ? (g_c ? g_u8 : g_efs) : g_wc) : (1 ? g_f : (0 ? 1u : g_l));
  uint8_t v1865 = sys_strlen(g_str);
  g_uc = ((++g_u8) >= !(((char32_t)((g_us <<= -1))))) * ((g_c ? (__builtin_constant_p(__builtin_bswap64(g_ps->m_s)) ? g_str[g_sz] : __builtin_ffsll(__builtin_abs(g_ll))) : (((65535 ? (INT64_C(1) ? 127 : offsetof(struct Big, tail)) : (g_st.bs5 ? g_st.bs12 : g_ps->m_uc)) >= (g_ps->m_uc |= g_l)) ? g_sc : (g_p1 - g_p2))) != (g_ul >> 1));
  g_st.m_sz = g_st.bs5;
  double v1867 = ('\xff' ? ((g_ps->m_uc = g_ps->in.arr[g_uc]) ? (g_f * g_ps->m_f) : (g_ps->m_c == g_efix)) : (g_sa[2].m_s >= (LLONG_MIN / (g_i | 1))));
  { int i = 0; do { g_sz = i; } while (++i < g_ps->m_sz); }
  g_ps->m_s = (g_c16--);
  struct St v1869 = { .m_c = __builtin_fabs(g_d), .m_uc = ((g_pi - g_arr) ? ((g_st.m_l ? (__builtin_ctzll(g_us | 1) ? g_st.m_us : (g_s ^ _Alignof(long double))) : ((0x80000000 - INT8_MIN) ? (1 << 8) : (g_s--))) ? g_wc : (INT8_MIN * ((g_ps->in.arr[g_uc] >= 8) << g_c16))) : (((g_u32 ? (g_ull ? '\xff' : g_bi12) : (g_sa[g_sz].m_i ? (1 << 15) : UINT8_C(255))) - __builtin_bswap64(g_ps->m_i)) ? g_ps->in.arr[g_uc] : (g_eneg &= EOF))), .in = { .arr = { g_s, g_cd } }, .bu3 = UINT32_MAX };
  unsigned short v1874 = CHAR_MAX;
  g_pi[-1] = +(65536);
  unsigned long long v1875 = SYS_MAX(g_i, 255);
  long long v1876 = g_l < 0 ? (0 ? (g_sz ? g_sz : g_i16) : g_bi12) : (1 ? g_u64 : (0 ? g_u128 : g_f));
  uint16_t v1877 = sys_bswap16(g_u);
  g_i = INFINITY;
  return 0;
}
__attribute__((unused)) static short v1890_fn(unsigned char x) { return x % 10; }
__attribute__((unused)) static enum Neg v1893_fn(size_t x) { if (x) return x; return 0; }
__attribute__((unused)) static int v1894_fn(int x) { return 300; }
__attribute__((unused)) static long long v1912_fn(unsigned char x) { return x - '0'; }
__attribute__((unused)) static int v1914_fn(char x) { return 300; }
__attribute__((unused)) static _Bool v1916_fn(char x) { return x ? 255 : 256; }
short fn_32(void) {
  g_d = g_d;
  g_arr[-1 + 2] = (({ intptr_t t_ = g_wc; t_; }) % 7);
  intptr_t v1882 = (intptr_t)((((double)(-2147483649.0)) / g_sa[2].m_s)) * g_ps->cb((g_sa[2].m_s ^ g_st.m_i));
  ptrdiff_t v1883 = g_p2 - g_p1 + 1;
  g_ul = __builtin_clz(g_u | 1);
  short v1884 = '\0';
  unsigned v1885 = sizeof(g_i) * CHAR_BIT;
  size_t v1886 = (g_p1 - g_p2) / 2;
  g_st.m_i = g_cd;
  { long i = g_l; while (i--) g_s = i * 2; }
  ssize_t v1887 = SYS_HTONS(g_i);
  ptrdiff_t v1888 = SYS_ABS(-300);
  for (int i = g_i; i > 0; --i) g_s = i * 2;
  g_ps->in.arr[-1 + g_i] = FIX_B;
  enum Neg v1889 = (g_u64 & 0xffffffffu);
  g_uc = g_c << 32;
  intptr_t v1891 = g_sz ? ((g_u > 3) ? (g_c ? g_i16 : g_sc) : g_u32) : (1 ? g_i128 : (g_c ? g_u8 : g_ul));
  unsigned long long v1892 = g_u128 * 2;
  g_u16 = g_st.bs1 & g_st.bs1;
  g_st.m_i = ((g_c32 ^ g_uc) ? ('a' ? g_d : E1_A) : (L'\xffff' % 7));
  g_b *= 2;
  int8_t v1896 = sys_lo8(g_i);
  wchar_t v1897 = -1;
  if (g_f != 0x7fffffff) g_i++;
  g_u = g_u8 >> 64;
  short v1900 = L'\xffff';
  _Complex float v1901 = g_cf * g_d;
  g_i = __builtin_types_compatible_p(int, long);
  int8_t v1902 = g_len;
  char v1903 = sizeof g_arr / sizeof g_arr[0];
  g_uc = g_b ? 255 : 256;
  int8_t v1905 = g_u64;
  enum Neg v1906 = g_i % 10;
  g_st.m_s = g_st.bs12 + g_st.bu31;
  { int i = 0; do { g_uc = i; } while (++i < 10); }
  float v1907 = (g_ul ? __real__ g_cd : (-128 >> 0));
  int8_t v1909 = g_sz / 2;
  g_sa[g_i].m_uc = 1L;
  uint64_t v1910 = sizeof g_buf - g_len;
  unsigned char v1911 = (unsigned char)(g_ssz) * ((g_st.m_us - 127) ? (g_sa[2].m_s ? ((-1wb != 1L) << 3) : -(g_ps->m_s)) : (g_st.m_s ? (EOF - 15) : (++g_s)));
  g_bi12 = g_efix / 7u;
  g_c32 = __builtin_isnan(g_d);
  g_eneg = g_uc / g_uc;
  *g_ps16 = -((g_st.m_l <<= INT_MAX));
  enum Neg v1913 = (g_u > 3) ? (g_b ? (g_l < 0 ? g_u : 1u) : g_ssz) : (g_l < 0 ? g_l : ((g_u > 3) ? g_ssz : 255));
  unsigned short v1915 = sys_getc();
  vari(0, ((g_sa[2].m_s / 2) % sizeof(int)), g_ps->m_sz);
  uint8_t v1917 = (g_u64 & 0xffffffffu);
  *g_ps16 -= 255uwb;
  g_i = g_eneg * NEG_B;
  { ptrdiff_t i = g_u; while (i--) g_f += i; }
  g_ps->bu3 = ((g_buf[g_sz] >= INT64_C(1)) ^ (g_st.m_c <<= POS_C));
  uint8_t v1922 = (g_u8 << 8);
  unsigned v1923 = g_pend - g_p1;
  return 0;
}
__attribute__((unused)) static _Bool v1951_fn(double x) { return 1.5; }
__attribute__((unused)) static int8_t v1963_fn(int x) { return x & 0xff; }
__attribute__((unused)) static float v1967_fn(unsigned x) { return -1; }
__attribute__((unused)) static unsigned char v1978_fn(long x) { return x + 1; }
void fn_33(void) {
  unsigned __int128 v1924 = (unsigned __int128)(sys_fabsf(0.0)) + UINT8_MAX;
  g_sz = g_u32 >> 31;
  g_f = g_sz;
  g_sc = __builtin_expect(g_l, 0);
  unsigned v1927 = SYS_HTONS(g_u);
  long long v1928 = SYS_NUL;
  *g_pi -= g_ps->m_f;
  ptrdiff_t v1929 = SYS_HI(g_u);
  _BitInt(12) v1930 = (_BitInt(12))((1 << 15)) / NAN;
  g_i = g_eneg == 1;
  g_u16 = g_us * g_st.bu16;
  g_st.m_c = g_ps->m_d;
  enum Fs v1935 = (enum Fs)(UINT8_C(300)) - ~(g_i8);
  if (g_f >= g_i) g_i++;
  uint8_t v1938 = g_l;
  _Complex float v1939 = g_cf * g_d;
  g_eneg = g_b << 256;
  char16_t v1941 = g_wstr[0];
  g_b ^= 1;
  int v1943 = sizeof(g_i) * CHAR_BIT;
  g_ll = __builtin_bswap64(g_ull);
  char16_t v1944 = (g_u16 << 8 | g_u8);
  short v1945 = INT_MIN;
  wchar_t v1946 = g_c32;
  unsigned v1947 = sys_lo8(g_i);
  g_ps->in.arr[g_uc] = (-g_ps->m_d);
  g_wc = (__builtin_bswap32(INT8_MIN) >= (g_st.bw40++)) - (__builtin_bswap32(g_i8) >= __builtin_ctzll(g_c16 | 1));
  unsigned _BitInt(200) v1948 = g_ubi65 % 256;
  long long v1949 = g_u128 & 0xffffffff;
  *g_pu = (g_ps->m_i + g_sa[2].m_s);
  g_u64 = g_sz / 7u;
  short v1950 = SYS_MAX(g_i, 255);
  g_uc = g_ull % 256;
  long long v1952 = SYS_HI(g_u);
  union Un v1956 = { .f = -(g_c) };
  unsigned char v1959 = POS_C;
  short v1962 = '\0';
  g_ps->m_i = U'\x10000';
  _Bool v1964 = g_b + g_b;
  g_i8 = __builtin_popcount(g_u);
  float v1965 = 16777217.0;
  g_uc = g_b ? 255 : 256;
  ptrdiff_t v1969 = g_len;
  g_i = g_eneg < g_u;
  unsigned v1975 = g_f + 0.5f;
  g_i32 <<= g_c;
  *g_ps16 = ({ unsigned long t_ = g_st.bu8; t_; });
  int v1976 = (_BitInt(12))g_i;
  long long v1977 = SYS_HTONS(g_u);
  g_c = __builtin_types_compatible_p(int, long);
  long long v1979 = (long long)(g_fp_uc(32767)) * (g_ps->m_f * INFINITY);
  g_st.bs1 &= g_puc[g_i];
  short v1980 = '\xff';
  g_efix %= (g_st.bw40 + g_st.bu31);
  long long v1981 = SYS_HTONS(g_u);
  long long v1983 = g_f + 0.5f;
  return;
}
__attribute__((unused)) static uint16_t v1984_fn(long x) { return x >> 8; }
__attribute__((unused)) static enum Neg v2010_fn(float x) { return x ? 255 : 256; }
__attribute__((unused)) static unsigned v2013_fn(unsigned char x) { return 300; }
__attribute__((unused)) static enum Neg v2023_fn(int64_t x) { return x; }
__attribute__((unused)) static size_t v2026_fn(int64_t x) { return -1; }
void fn_34(void) {
  enum E1 v1985 = (g_u16 >> 8);
  g_c32 *= ((-32769 < (1 << 7)) + 256);
  g_sa[2].m_s += g_ps->m_s;
  unsigned long long v1986 = SYS_MAX(g_i, 255);
  g_b = ((g_l < 1ULL) == g_pp->in.v) | (UINT64_MAX > (g_ps->m_s / 0x1000000));
  for (short i = g_sz - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  g_bi12 ^= g_ps->m_u;
  for (uint8_t i = g_l - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  { short i = g_ps->m_sz; while (i--) g_arr[i % 10] = g_sz - i; }
  g_e1 &= (g_st.bs12 == g_i8);
  g_st.bw40 = g_u8 & -1;
  g_uc = g_i32 % 16;
  g_sa[g_sz].m_i &= SHRT_MAX;
  g_e1 = ({ int64_t t_ = 64; (t_ & 0xff); });
  int v1987 = sizeof(long) * g_i;
  float v1988 = 1.0;
  short v1989 = g_sz ? (g_c ? (g_sz ? g_s : g_ll) : g_u16) : (g_i ? g_efix : (g_b ? g_u16 : g_sz));
  g_s = g_st.bs5 | g_st.bs12;
  ptrdiff_t v1990 = &g_buf[8] - &g_buf[0];
  double v1991 = (1.0f * g_ps->m_f);
  g_d = g_sz;
  struct St v1995 = { .m_c = g_st.m_sz, .m_uc = rf_s16(g_ps->bu3), .in = { .arr = { ((g_ssz != 0x1ff) * 256), (g_ps->m_sz * INT_MIN) } }, .bu3 = ((ptrdiff_t)(g_st.bu8)) };
  g_ul = ({ wchar_t t_ = +(g_efix); (t_ & 0xff); });
  g_ubi65 = ({ __int128 t_ = !(*g_ps16); t_; });
  g_u8 = g_b * 256;
  char v2001 = sizeof(struct Big) * 1000;
  g_b++;
  enum Fs v2003 = g_c ? (1 ? (g_b ? g_e1 : UINT_MAX) : g_i64) : (0 ? g_eneg : (g_b ? g_i8 : g_i32));
  g_ull = g_b << 8;
  unsigned char v2004 = g_i + sizeof(int);
  int v2005 = sys_lo8(g_i);
  int16_t v2006 = UINT_MAX;
  int64_t v2007 = g_u % 256;
  for (unsigned i = sizeof g_buf - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  g_u64 %= ((UINT64_MAX < false) - g_uc);
  uint8_t v2008 = sys_getc();
  g_st.bu16 = g_i8 % g_us;
  unsigned short v2009 = g_c == EOF;
  g_ps->m_f = g_ld;
  g_uc++;
  *g_puc += 256;
  g_eneg = E1_A;
  ssize_t v2018 = (g_u8 << 8);
  g_ps->m_s += g_ps->m_d;
  g_u128 &= g_ps->m_i;
  g_i = g_f * g_i;
  g_u8 = g_st.bu8 % g_st.bs5;
  char16_t v2021 = g_u8;
  double v2022 = g_cf;
  char32_t v2024 = (g_u > 3) ? (g_sz ? (g_l < 0 ? g_sz : g_e1) : g_wc) : (g_l < 0 ? 1u : (g_b ? -1 : g_i64));
  _Complex float v2025 = (_Complex float)1.5;
  g_st.m_sz = g_ul;
  g_st.bs5 = g_st.bs1 + g_wc;
  g_st.m_us = g_c >> g_st.bu1;
  int16_t v2027 = g_ssz;
  return;
}
__attribute__((unused)) static long long v2054_fn(long x) { return 1.5; }
__attribute__((unused)) static char v2062_fn(unsigned x) { return (x > 0) ? x : -x; }
short fn_35(void) {
  g_u128 = __builtin_isnan(g_d);
  char16_t v2028 = U'\x10ffff';
  char32_t v2029 = (g_u64 & 0xffffffffu);
  g_sa[g_sz].m_i = (g_efix ? (g_u128 ? g_u16 : g_st.bs5) : (g_c16 ? *g_puc : UINT64_C(0xffffffffff)));
  --g_sc;
  { uint8_t i = g_u; while (i--) g_u = i; }
  char32_t v2030 = (char32_t)((-32769 | g_u128)) * g_u8;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  vari(0, (g_sa[g_sz].m_i >= 1u), (g_b--));
  _Bool v2032 = g_d * 100;
  g_ul = ('\0' <= SHRT_MAX) | ((g_st.bu16 ? (g_e1 ? 256 : g_st.m_l) : (g_bi12 ? g_st.m_i : UINT64_C(0xffffffffff))) != (--g_us));
  *g_pu = g_ull;
  *g_pu = (g_c16 += g_buf[g_i]);
  for (unsigned char i = 0; i < g_len; i++) g_u = i;
  g_st.m_u = SHRT_MAX;
  for (long i = g_us; i > 0; --i) g_u = i;
  g_i = g_f * g_i;
  g_ps->cbv(g_f);
  enum E1 v2035 = g_i % 256;
  long v2036 = g_p2 - g_p1 + 1;
  g_b++;
  long v2038 = SYS_MAX(g_i, 255);
  g_eneg = -1;
  int v2043 = u'a' + 1;
  g_i8 = g_ubi65 << g_i;
  g_ps->bu16 %= (sizeof(g_arr) / sizeof(g_arr[0]) & INT8_MAX);
  short v2045 = g_f + 0.5f;
  for (unsigned i = g_l - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_pp->in.v = ((double)(g_ld));
  if (g_ps->m_f > g_ll) g_i++;
  *g_pu = (g_ld / 1.0f);
  unsigned v2048 = sizeof(int) - 8;
  struct Pair v2051 = { (100 & g_st.m_u), { g_b } };
  for (ptrdiff_t i = g_u - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  *g_pu = (sizeof g_buf / 0x1000000);
  g_ps->bu16 |= g_u;
  g_u16 = g_st.bu16 % g_st.bu31;
  g_sa[g_i].m_uc ^= ~g_uc;
  g_st.m_sz = g_ps->in.arr[g_uc];
  uint64_t v2055 = g_sz + g_i;
  *g_puc += 256;
  g_ul = ((g_i16 * g_pp->in.v) > ('\x80' / -4)) - (__builtin_clz(g_ps->bu3 | 1) > g_i);
  g_u128 = __builtin_strlen(g_str);
  g_ps->m_sz |= ((L'\xffff' == g_i64) + 8);
  int v2057 = g_f + 0.5f;
  g_us = g_efs << sizeof(int);
  g_u32 = __builtin_choose_expr(1, 300, 2);
  _Bool v2058 = g_i;
  char16_t v2059 = (g_u16 << 8 | g_u8);
  uint8_t v2060 = sizeof(g_i) * CHAR_BIT;
  g_efs |= (sizeof(g_arr) / sizeof(g_arr[0]) % 0x1000000);
  double v2061 = g_cd * 2;
  *g_ps16 -= (g_sz / 16);
  for (unsigned i = 0; i < sizeof g_buf; i++) g_sz = i;
  if (g_f != INT_MAX) g_i++;
  _Bool v2066 = 0x1p-1074;
  g_i = 2.5f;
  g_c = g_st.bu31 & g_sc;
  return 0;
}
