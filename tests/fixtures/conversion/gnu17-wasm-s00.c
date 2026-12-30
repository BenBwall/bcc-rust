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
int knr();
int knr_def(a) short a; { return a; }
static uintptr_t v5 = 1ULL / UINT64_C(0xffffffffff);
static struct Pair v9 = { .a = UINT64_C(0xffffffffff), .in = { .b = INT64_C(1) } };
static char16_t v13 = UINT64_C(0xffffffffff);
static struct St v22 = { .m_uc = INT8_MIN, .bu3 = EOF, .bs5 = -128, .in.arr = { [1] = E1_B } };
static uintptr_t v30 = 0 ? 128 : UINT32_C(1);
static intptr_t v31 = ~0u;
static struct St v40 = { .m_uc = offsetof(struct St, m_l), .bu3 = -1u, .bs5 = 0xffffffff, .in.arr = { [1] = 31 } };
static ptrdiff_t v48 = 1 ? ~0u : 100;
static char v50[] = { 0x7fffffff, 1u, SCHAR_MIN };
static float v55 = 8;
static char v62[] = { EOF, LONG_MAX, PTRDIFF_MAX };
static short v68[] = { 0x80000000, INT_MIN, -129 };
static struct St v76 = { .m_uc = 32768, .bu3 = UINT32_MAX, .bs5 = 7, .in.arr = { [1] = SCHAR_MIN } };
static struct Pair v81 = { .a = UINT32_C(1), .in = { .b = INT32_MAX } };
static struct St v88 = { .m_uc = 256, .bu3 = 31, .bs5 = (1ULL << 40), .in.arr = { [1] = UINT32_C(1) } };
static int8_t v92[] = { 1L, 100, true };
static uintptr_t v97 = UINT32_C(1);
static uint8_t v103 = _Alignof(long double);
static struct Pair v111 = { .a = 64, .in = { .b = 7 } };
static unsigned long v120 = sizeof(int) ? EOF : ~0;
static uint16_t v121 = 1ULL;
static struct St v130 = { .m_uc = 127, .bu3 = 0xffffffffffffffff, .bs5 = NEG_A, .in.arr = { [1] = 31 } };
static unsigned char v133 = SCHAR_MIN;
static unsigned char v144 = sizeof(int) ? sizeof(g_arr) / sizeof(g_arr[0]) : offsetof(struct St, m_l);
static unsigned long v150 = 0 ? UINT32_C(1) : 31;
static intptr_t v151 = offsetof(struct St, m_l);
static size_t v157 = INT64_C(1);
static char v168 = 0 ? -129 : 8;
static enum Neg v169 = 7;
static long v175 = 300;
static _Bool v181 = sizeof g_buf;
static wchar_t v191 = 255 * E1_B;
static unsigned char v197 = 100 - 0x1ff;
static char v200[] = { 65536, ~0u, CHAR_MAX };
static long v210 = 0 ? 0 : INT64_C(1);
static short v215 = 300 * LLONG_MIN;
static int64_t v222 = 0 ? CHAR_BIT : sizeof(struct Big);
static int8_t v224[] = { (1 << 15), NEG_A, UINT8_C(300) };
static uint16_t v230[] = { 16777216.0, 8, 0x1.0000001p0 };
static int v239 = 8 - 0x7f;
static int64_t v241 = INT32_MAX;
static char16_t v252 = sizeof(int) ? NEG_A : (-1 >> 1);
static short v254[] = { 255, 255u, 1L };
static uint16_t v260[] = { UINT32_MAX, UCHAR_MAX, -128 };
static struct St v268 = { .m_uc = -1u, .bu3 = SHRT_MAX, .bs5 = E1_A, .in.arr = { [1] = 0xffff } };
static char v276 = 0 ? UINT32_C(1) : 128;
static int64_t v282 = 0 ? CHAR_MAX : '\xff';
static struct Pair v285 = { .a = -128, .in = { .b = 65535 } };
static unsigned char v293 = 0x7fffffff - -1;
static uint32_t v295 = sizeof g_buf;
static float v301 = sizeof g_buf;
static signed char v307 = SIZE_MAX;
static unsigned long long v318 = 1 ? 0xfff : 'a';
static char v320[] = { '\xff', NEG_B, sizeof(struct Big) };
static enum Neg v325 = EOF;
static _Bool v335 = 1L + INT64_MIN;
static float v342 = sizeof(int) ? offsetof(struct Big, tail) : 300;
static wchar_t v348 = 1 ? INT8_MIN : L'\xffff';
static unsigned char v350[] = { '\x80', E1_B, sizeof(g_arr) / sizeof(g_arr[0]) };
static int8_t v355 = sizeof(g_arr) / sizeof(g_arr[0]);
int fn_0(void) {
  g_uc = __builtin_signbit(g_f);
  char v361 = g_c ? (0 ? (1 ? g_c16 : g_b) : g_i) : (0 ? 255 : (g_c ? g_wc : g_us));
  g_i = 1.5;
  g_ps->bu16 &= (g_u64 ? (g_c32 ? g_b : INT8_MAX) : (g_c ? g_st.bs1 : (255 & -1)));
  size_t v364 = g_l < 0 ? (g_sz ? (1 ? g_c16 : g_i16) : -1) : ((g_u > 3) ? g_s : (1 ? -129 : g_u8));
  g_ps->bs5 = 0x1.fffffep127;
  g_b = ({ char16_t t_ = (g_st.m_c % 7); t_ + 1; });
  int16_t v365 = g_i % 10;
  knr_def(((uint64_t)(g_st.bu3)));
  g_b++;
  short v367 = g_p1 - g_p2;
  { uint8_t i = sizeof g_buf; while (i--) g_s = i * 2; }
  struct St v368 = { .m_c = (g_ps->m_d * DBL_MIN), .m_uc = g_eneg, .in = { .arr = { (g_ps->m_u <<= 65535), (g_cd * 2) } }, .bu3 = offsetof(struct St, m_l) };
  size_t v373 = UINT_MAX;
  g_st.bu31 >>= (sizeof(struct Big) == 8);
  g_i16 = ({ int64_t t_ = (4294967295.0 * 1e40f); (t_ & 0xff); });
  g_ps->bs5 = (7 != g_ps->m_i);
  double v374 = g_cd;
  unsigned short v375 = SYS_HTONS(g_i);
  g_ps->m_sz = 0xffff;
  { unsigned i = g_l; while (i--) g_c = g_str[i]; }
  g_ps->bu16 = (g_ps->m_d * 1e308);
  { short i = g_ps->m_sz; while (i--) g_s = i * 2; }
  for (unsigned i = 0; i < g_sz; i++) g_i += i;
  ptrdiff_t v376 = g_ssz < 0 ? 0 : g_ssz;
  g_st.bs5 = g_c16 + g_u16;
  uint16_t v377 = INT_MIN;
  _Bool v379 = g_f + 0.5f;
  g_us = __builtin_clz(g_u | 1);
  g_ps->bs5 >>= (g_ps->m_sz != g_s);
  char16_t v380 = (char16_t)((100 >> 0)) / (0x1p24 * g_d);
  { unsigned i = 0; do { g_f += i; } while (++i < g_len); }
  g_ps->m_f = g_ll;
  g_b = g_c / -2;
  g_s ^= g_str[g_sz];
  uint64_t v383 = g_u32;
  g_pp->in.v = 16777216.0;
  g_fp_v((g_st.bw40++));
  g_us = ({ unsigned char t_ = '\xff'; t_ + 1; });
  float v384 = SIZE_MAX;
  g_u64 -= g_ps->m_uc;
  size_t v385 = (size_t)((2147483648.0 + g_ps->m_f)) * (g_u16 ? (g_st.bu1 ? ~0 : g_i8) : (PTRDIFF_MAX ? g_buf[g_i] : SHRT_MAX));
  unsigned char v386 = '0' + g_i % 10;
  g_ps->in.arr[-1 + g_i] &= (g_ull * g_buf[g_sz]);
  g_uc = g_b ? 255 : 256;
  g_ps->m_d += (++g_st.bs5);
  char v389 = 1.5;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  g_ps->in.arr[-1 + g_i] = (g_eneg <<= INT32_MAX);
  g_i = g_st.m_s++;
  unsigned char v391 = g_d * 100;
  _Complex double v392 = g_i;
  for (int i = sizeof g_buf - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  unsigned long v393 = sys_lo8(g_i);
  for (size_t i = 0; i < g_i; i++) g_ps->in.arr[i & 3] = i;
  struct St *v398 = &(struct St){ .m_s = __builtin_labs(8), .bs5 = (E1_A ^ g_st.bw40) };
  uint32_t v399 = g_p2 - g_p1 + 1;
  int v401 = g_eneg;
  unsigned long long v402 = WCHAR_MAX;
  char v403 = '\x80';
  return 0;
}
__attribute__((unused)) static int v409_fn(int x) { return 300; }
__attribute__((unused)) static int v444_fn(char x) { return -1; }
__attribute__((unused)) static _Bool v445_fn(size_t x) { return x - '0'; }
__attribute__((unused)) static _Bool v462_fn(float x) { return x + 1; }
void fn_1(void) {
  g_ps->in.arr[-1 + g_i] = (((signed char)(+(0x1ff))) - ((uintptr_t)(g_sa[1].bu8)));
  unsigned v404 = SYS_HTONS(g_i);
  g_i8 = g_st.bs5 - g_i8;
  ptrdiff_t v405 = sys_tolower(g_c);
  uint8_t v406 = CHAR_MAX;
  g_i = INFINITY;
  g_u64 = ((sys_tolower(g_c) < ({ (0xff ? (U'\x10000' ? g_b : 7) : (g_ps->m_i ? g_ul : g_st.m_u)); })) == ((g_st.m_us |= ({ int t_ = *g_ps16; t_ + 1; })) + g_ps->m_s)) * ((g_ssz - __builtin_labs(((g_i32 < *g_pi) * g_ssz))) != __builtin_parity(__builtin_clz((g_i16 != *g_pu) | 1)));
  uint8_t v410 = sizeof(g_i) * CHAR_BIT;
  if (g_ps->m_f >= 0x7fffffff) g_i++;
  enum E1 v413 = g_sz;
  g_i = g_st.bu3++;
  g_i = 2.5f;
  g_ps->cbv((((_Bool)(g_uc)) ? (g_s ? (((enum Neg)(0xffff)) >> g_i) : ({ (g_st.m_sz >> 64); })) : ((g_st.bu8 &= (g_buf[g_sz] &= g_st.m_c)) ? (--g_st.bu8) : ((((int8_t)(g_sz)) >= (g_ps->m_sz != (1ULL << 40))) - 255))));
  g_ps->bs5 = (((g_ps->in.arr[1] >> 15) ? (g_d / 200) : sizeof(struct Big)) * ((g_sa[g_i].m_uc <<= g_st.m_sz) ? (((long long)(0xff)) ? (g_st.bw40 += g_c32) : ({ USHRT_MAX; })) : (*g_puc ? 127 : 'a')));
  *g_puc += g_i;
  struct St v416 = { .m_c = 0x1p64, .m_uc = ({ size_t t_ = (__builtin_abs(0xfff) % g_sz); t_; }), .in = { .arr = { 4294967295.0, INT_MIN } }, .bu3 = __builtin_ffsll((sizeof(g_arr) - INT64_C(1) >> (g_u & 7))) };
  { ptrdiff_t i = g_us; while (i--) g_uc = i; }
  char v421 = u'\xffff';
  struct St *v426 = &(struct St){ .m_s = ((~0u - (g_b / g_sz)) ? g_ld : g_sa[2].m_s), .bs5 = ((({ LONG_MAX; }) ? (~(g_pp->in.v) ? g_sa[g_sz].m_i : (0x1ff >> 31)) : (SYS_MIN(g_i, 7) ? g_st.m_u : g_wstr[g_i])) & g_u32) };
  if (g_ps->m_f >= INT_MAX) g_i++;
  g_d = g_ld;
  ptrdiff_t v431 = (int)g_sz - g_i;
  int v432 = g_cd * 2;
  signed char v433 = SYS_HI(g_u);
  struct Pair v436 = { (__builtin_clz((g_pp->in.v / 2) | 1) ? __builtin_floor((g_ld - g_ps->m_f)) : __builtin_clz((32767 << 3) | 1)), { g_u } };
  unsigned char v439 = g_p1 - g_p2;
  g_ps->bs5 <<= (((g_st.bs5++) <= (g_st.bu1--)) & (g_i |= g_sa[2].m_s));
  g_i = g_d;
  { short i = g_l; while (i--) g_ps->in.arr[i & 3] = i; }
  float v442 = (g_u16 &= (((int16_t)(g_i8)) != 7));
  { ssize_t i = 0; do { g_c = g_str[i]; } while (++i < g_us); }
  g_ps->in.arr[-1 + g_i] = (((g_l | 32767) / 10) << 15);
  long v446 = (long)(g_pp->in.v) / (((double)((g_ll + g_ps->m_uc))) - g_f);
  knr(((__builtin_clz(SYS_NUL | 1) & 1L) * ({ int t_ = UINT8_C(255); t_ + 1; })));
  unsigned char v447 = (unsigned char)((((__builtin_clz(g_puc[g_i] | 1) / 10) != __builtin_clrsb((*g_pi + SCHAR_MIN))) - 3)) - SYS_NUL;
  ptrdiff_t v448 = (ptrdiff_t)((g_pi - g_arr)) * (E1_A << 24);
  g_c16 = g_i16 ^ g_st.bs5;
  wchar_t v449 = (wchar_t)((g_ssz != ((((1 << 8) & g_sa[2].m_s) <= 0x7f) + 8))) / g_ps->m_i;
  g_ps->m_c >>= (g_sz ^ PTRDIFF_MAX);
  float v450 = NEG_A;
  size_t v452 = EOF + g_i;
  (*g_fp_v)(g_st.m_sz);
  unsigned v454 = ((g_cd * 2) * g_ps->m_sz);
  g_st.m_u = (g_cd * 2);
  g_i = true + 1;
  long double v456 = 100;
  g_sa[g_sz].m_i = (g_sa[2].m_s - INT64_MIN);
  char32_t v458 = L'a' - 1;
  g_us = ((((NEG_A * g_ps->in.arr[1]) & g_buf[g_i]) / 0x1000000) != ((g_buf[g_sz] | g_sz) + (({ int t_ = UINT32_C(1); t_ + 1; }) % 16))) - ((SYS_HI(~0) << 1) == (g_wstr[g_i] + ({ (g_buf[g_i] <= INT_MAX); })));
  enum Neg v459 = NEG_A;
  uint32_t v461 = (g_u16 >> 8);
  g_b = __builtin_bswap64(g_ull);
  uint16_t v463 = g_i * g_sz;
  int16_t v464 = SYS_HI(g_u);
  g_u8 /= (((-0x1.000002p0) * !(0xfff)) - g_cd);
  g_pd = (g_wc == g_u) * (g_us >= (((((128 == g_ull) * g_e1) ^ __builtin_labs(g_ps->m_i)) >= g_st.m_c) | 2));
  return;
}
__attribute__((unused)) static long long v501_fn(unsigned char x) { return SYS_MIN(x, 10); }
void fn_2(void) {
  g_uc = ++g_ps->m_i;
  int v465 = g_pend - g_p1;
  g_i16 = g_st.m_us--;
  g_us = g_uc / -2;
  g_ps->in.arr[g_uc] = g_ps->m_d;
  g_st.m_i = g_st.bu8 >> 4;
  char v467 = g_ps->m_d;
  for (uint32_t i = g_len - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_uc = g_b ? 255 : 256;
  if (g_d < 0x7fffffff) g_i++;
  g_b *= 2;
  ptrdiff_t v472 = true;
  g_f = g_ld;
  ptrdiff_t v475 = sys_getc();
  g_c = __builtin_abs(g_i);
  g_u64 = g_c32 << 15;
  short v476 = -1;
  int16_t v477 = (g_u16 >> 8);
  g_ps->in.arr[-1 + g_i] = ((long double)((0xffff << g_uc)));
  g_ull %= __builtin_clrsb((g_ull ^ false));
  long double v478 = (-(g_i64 ? 4294967295.0 : 16777217.0));
  if (g_f != 1e10) g_i++;
  g_ps->cbv(0xffff);
  struct Pair v484 = { __builtin_labs(*g_pu), { (INT32_MAX - __builtin_bswap16(g_l)) } };
  if (g_d < 16777216) g_i++;
  uint8_t v489 = g_sz ? (g_sz ? ((g_u > 3) ? g_ul : g_u32) : g_f) : (g_l < 0 ? g_ull : (g_sz ? UINT_MAX : -129));
  for (ptrdiff_t i = 10 - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  int v490 = "abc"[1];
  if (g_ps->m_f == 16777217) g_i++;
  g_eneg = ((((g_ps->in.arr[-1 + g_i] <= INT8_MIN) != g_ps->m_s) + 8) != (g_wstr[g_i] ? (((unsigned long long)(-32769)) ? (EOF << 63) : 32768) : ((65536 ? (g_i64 ? 2 : UINT8_C(300)) : (g_st.bs12 ? ~0 : sizeof(g_arr) / sizeof(g_arr[0]))) ? 128 : ((g_eneg <= g_ll) << 1)))) ^ (g_i8 <= __builtin_labs(+(4294967296)));
  g_e1 &= (((g_e1 >> 4) < g_sc) << 2);
  g_ps->m_c = ({ (g_e1 ? (100 ? g_st.bu31 : (1 << 15)) : (g_i32 ? g_s : g_ps->m_i)); });
  g_ps->m_f = ((double)(sys_fabsf(g_ps->m_d)));
  uint8_t v495 = g_c - '0';
  g_uc++;
  size_t v496 = EOF;
  int v497 = sys_getc();
  int v498 = (g_p1 - g_p2) / 2;
  uint16_t v499 = (uint16_t)((__builtin_ctzll(0xffffffffffffffff | 1) << 7)) - g_ld;
  g_ll = g_pd / -256;
  double v500 = g_sz ? (g_i ? (0 ? g_ssz : g_s) : UINT_MAX) : ((g_u > 3) ? g_u32 : ((g_u > 3) ? g_e1 : g_ull));
  g_ull = g_c16 >> (g_u & 31);
  g_u8 = g_st.bw40 & 0x7f;
  int v502 = _Alignof(struct Big);
  short v504 = -INFINITY;
  struct St *v509 = &(struct St){ .m_s = 255u, .bs5 = ((g_i32 < (g_ps->in.arr[g_uc] < g_pi[-1])) - 1) };
  g_i = -0.5;
  double v512 = g_cd * 2;
  g_eneg = -1;
  unsigned long v515 = UINT_MAX;
  size_t v516 = g_ssz < 0 ? 0 : g_ssz;
  size_t v517 = g_c == EOF;
  uint8_t v518 = g_c == EOF;
  g_f = FLT_MAX;
  short v521 = g_p2 - g_p1 + 1;
  g_uc = g_b ? 255 : 256;
  int32_t v523 = (g_u64 & 0xffffffffu);
  g_ps->m_sz = (-0.1L);
  union Un v527 = { .c = g_u16 };
  return;
}
__attribute__((unused)) static uint16_t v559_fn(unsigned char x) { return x >> 8; }
void fn_3(void) {
  g_ps->in.arr[g_uc] = g_d;
  for (unsigned char i = g_l - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  g_st.m_i = g_s ^ 0x7f;
  g_d = g_f + 1;
  long v531 = sys_tolower(g_c);
  char v532 = g_c == EOF;
  uint8_t v533 = (g_u64 >> 32);
  for (short i = g_us; i > 0; --i) g_arr[i % 10] = g_sz - i;
  int8_t v534 = (g_u32 >> 16);
  long long v536 = g_d * 100;
  g_ul /= g_ps->cb(((g_wc != g_c) | g_ull));
  char v537 = SYS_MAX(g_i, 255);
  for (long i = g_ps->m_sz - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  take_f(~0u);
  char16_t v538 = WCHAR_MAX;
  g_ps->m_uc = (63 <= (g_st.bs5--));
  size_t v539 = g_i;
  g_i = ({ int32_t t_ = (((g_u16 + g_sz) != (g_u % (g_i | 1))) + 1); t_; });
  intptr_t v540 = (intptr_t)(((((g_sa[1].bu8 == g_sa[g_i].m_uc) * g_ul) != ((g_puc[g_i] > g_u) | 3)) * 255)) * (((g_st.m_l ^ CHAR_BIT) < (u'x' & g_c16)) << 2);
  size_t v541 = (size_t)(g_ps->m_d) + ('a' ? g_ld : __builtin_fabs(g_d));
  long long v542 = (long long)(((g_b * *g_pi) | 32767)) / (int)sizeof(~(63));
  g_pd = g_wc % 256;
  int32_t v543 = 0 ? (g_sz ? (g_sz ? g_pd : g_u) : g_b) : ((g_u > 3) ? g_i32 : (0 ? 1u : g_i));
  intptr_t v544 = (int)g_sz - g_i;
  *g_ps16 -= LONG_MAX;
  uint32_t v545 = (uint32_t)(1ULL) * (!(g_st.m_u) ? (g_ld / g_ps->bs5) : g_i);
  unsigned v547 = g_f;
  _Bool v548 = 'a';
  unsigned char v549 = SYS_HTONS(g_u);
  size_t v550 = (size_t)((--g_c16)) / (-(g_ld / g_d));
  _Complex float v551 = g_cf * g_d;
  uint64_t v553 = __builtin_huge_val();
  g_u64 = __builtin_object_size(g_buf, 0);
  float v554 = g_cd * 2;
  int32_t v555 = CHAR_MAX;
  g_st.m_s = g_st.bu16 * g_st.bs12;
  g_b = (((long)(!(0))) >= sys_strlen(g_str)) & ((g_pi - g_arr) != ~((-1 >> 1)));
  char v557 = g_d * 100;
  g_st.m_i = g_st.bu3 | g_s;
  g_uc = g_b ? 255 : 256;
  g_st.m_i = g_st.m_us;
  take_uc((1 << 7));
  unsigned v561 = (-(g_cf + 1.0));
  signed char v562 = g_c == EOF;
  int16_t v563 = sizeof(struct Big) * 1000;
  short v564 = true;
  g_i = true + INT_MAX;
  double v566 = g_cf * g_d;
  unsigned char v567 = UINT8_C(300);
  { unsigned i = 0; do { g_uc = i; } while (++i < g_ps->m_sz); }
  g_u = (((g_sz ? (g_i8 ? g_e1 : 8) : (g_st.bu1 ? g_u64 : g_st.m_uc)) << 33) > *g_puc) - (((unsigned)(g_ul)) != 255);
  g_ul |= sizeof(g_arr) / sizeof(g_arr[0]);
  char v568 = '\0';
  unsigned char v569 = g_pend - g_p1;
  for (size_t i = sizeof g_buf - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_ps->in.arr[-1 + g_i] <<= ({ int t_ = ({ g_i32; }); t_ + 1; });
  _Bool v570 = -1;
  uint32_t v571 = g_p2 - g_p1 + 1;
  short v572 = sizeof(struct Big);
  return;
}
__attribute__((unused)) static int8_t v579_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static int v584_fn(size_t x) { return x * 2; }
__attribute__((unused)) static uint16_t v600_fn(int64_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static unsigned v605_fn(unsigned char x) { return 300; }
__attribute__((unused)) static long long v611_fn(unsigned char x) { return x % 10; }
__attribute__((unused)) static int8_t v612_fn(size_t x) { return x; }
short fn_4(void) {
  short v573 = g_i + sizeof(int);
  int v574 = L'x';
  unsigned long v575 = SIZE_MAX;
  g_ps->in.arr[1] = g_st.bu3;
  g_wc = ({ uint64_t t_ = (g_c16--); t_ * 2; });
  char v577 = g_f;
  for (long i = 0; i < g_sz; i++) g_i += i;
  unsigned short v578 = g_b ? (g_sz ? (1 ? g_uc : UINT_MAX) : 300) : (g_b ? g_pd : (g_i ? g_ull : g_u));
  for (ptrdiff_t i = sys_strlen(g_str) - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  _Bool v580 = g_cd * 2;
  g_sc = g_st.bs1 / g_st.bu31;
  if (g_f <= 16777216) g_i++;
  g_ps->m_f /= rf_uc(g_i16);
  g_pp->in.v += g_st.bw40;
  g_ps->in.arr[g_uc] += ~(g_ps->m_i);
  g_b = ((sizeof(struct Big) < g_i16) != (--g_st.bs5)) & ((g_l |= g_st.m_uc) == __builtin_bswap16(PTRDIFF_MAX));
  take_c(g_ps->m_f);
  unsigned long long v583 = SYS_HTONS(g_u);
  int v585 = g_p2 - g_p1 + 1;
  _Bool v586 = UINT8_C(300);
  g_i16 = g_st.m_l--;
  g_c = (-(0) != (g_ssz & g_ps->m_i)) - ((NEG_B * INT64_MIN) == (g_ull ? ((255 & -1) ? g_c : sizeof(g_arr) / sizeof(g_arr[0])) : (g_c ? UINT64_MAX : u'x')));
  double v587 = g_cd;
  g_u16 = g_st.bu3--;
  size_t v588 = g_i64;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] / g_uc;
  g_wc = 1 << 1;
  char v589 = '\xff';
  g_i32 *= g_cd;
  g_c32 = __builtin_offsetof(struct Big, tail);
  struct St *v594 = &(struct St){ .m_s = ~(255), .bs5 = ((unsigned)(31)) };
  g_sa[1].bu8 = ((long double)(3.5e38));
  uint32_t v595 = (g_p1 - g_p2) / 2;
  g_ps->bu3 = HUGE_VALF;
  g_i = NAN;
  g_ps->bs5 = ((-128 > CHAR_MAX) + 2);
  enum Neg v598 = (g_p1 - g_p2);
  for (uint32_t i = 0; i < g_ps->m_sz; i++) g_len = i + 1;
  for (uint32_t i = 10 - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  for (ssize_t i = 0; i < g_u; i++) g_us = i << 1;
  int32_t v599 = (int32_t)(g_ld) / (g_d - 1.0);
  g_i = g_eneg < 1;
  g_b++;
  g_uc = ++g_ps->m_i;
  g_u64 = g_s / -2;
  g_u16 = g_uc << 16;
  int16_t v604 = SIZE_MAX;
  char16_t v606 = u'a' + 1;
  g_i = g_eneg * 1;
  g_st.bs12 -= g_st.bu1;
  ptrdiff_t v609 = &g_buf[8] - &g_buf[0];
  int32_t v610 = UINT8_C(255);
  g_uc = __builtin_choose_expr(1, 300, 2);
  unsigned short v613 = sys_strlen(g_str);
  return 0;
}
__attribute__((unused)) static float v627_fn(char x) { return x % 10; }
__attribute__((unused)) static uint16_t v636_fn(char x) { return x * 2; }
__attribute__((unused)) static enum Neg v647_fn(long x) { return x ? 255 : 256; }
unsigned char fn_5(void) {
  *g_ps16 -= SYS_HI(g_ssz);
  g_ps->m_s <<= CHAR_BIT;
  g_st.bs12 = g_c - g_st.bu1;
  g_u64 = ({ int8_t t_ = ({ int16_t t_ = (--g_c); t_; }); t_ * 2; });
  signed char v614 = UINT_MAX;
  unsigned long long v615 = INT_MAX;
  g_i = g_f * g_i;
  float v618 = 1.5;
  enum E1 v620 = g_l;
  *g_puc = (~(~(0xffffffff)) ? (g_cf + 1.0) : __builtin_floor((g_cf + 1.0)));
  g_uc = g_st.bs12 ^ 0xff;
  g_u &= __builtin_bswap64(g_s);
  g_st.bu31 = g_st.bu3 | g_st.bs5;
  g_i = NAN;
  uintptr_t v623 = g_u;
  g_sa[1].bu8 = (g_st.bs5--);
  g_eneg = g_b / 10;
  signed char v624 = u'\xff';
  g_wc = g_c16 % g_st.bu3;
  wchar_t v625 = L'\xff';
  uint32_t v626 = (g_u > 3) ? (g_l < 0 ? (g_sz ? g_ll : g_u) : g_c16) : (0 ? g_i64 : (g_b ? g_i64 : g_u64));
  g_c = 0xff >> 15;
  uint64_t v628 = g_c ? (0 ? (g_i ? g_b : g_u64) : g_e1) : ((g_u > 3) ? -129 : (g_i ? g_pd : g_i));
  unsigned char v629 = g_i + sizeof(int);
  g_c16 = g_st.m_i--;
  union Un v633 = { .l = (__builtin_constant_p(__builtin_clrsb(g_sz)) ? (g_wstr[g_i] ? ({ (1ULL ? (g_ps->m_u ? g_wc : g_st.m_s) : (UINT64_C(0xffffffffff) ? g_ps->bs5 : g_ps->m_i)); }) : (g_i >> 1)) : (((char32_t)(200)) ? ({ (SYS_NUL + g_ps->m_u); }) : ~0)) };
  _Complex double v635 = g_d;
  g_st.bs5 %= (g_st.bs1 |= g_ps->m_uc);
  g_d = 1.5;
  g_uc = __builtin_object_size(g_buf, 0);
  g_puc[g_i] = 64;
  g_u64 = g_c16 << 4;
  knr(({ int t_ = (1 << 15); t_ + 1; }));
  _Bool v639 = g_b * 3;
  g_ll = g_wc / 256;
  short v640 = 'a';
  size_t v641 = &g_buf[8] - &g_buf[0];
  g_eneg = NEG_A | POS_C;
  for (uint8_t i = g_u; i > 0; --i) g_i += i;
  uint16_t v644 = sys_bswap16(g_u);
  unsigned char v646 = g_f;
  g_i16 /= g_u32;
  double v648 = 1.0;
  _Complex float v650 = g_cd;
  unsigned short v651 = (unsigned short)(INT64_MIN) * g_ld;
  g_i = g_f;
  g_sc = g_sc / g_u;
  uint64_t v654 = -g_sz;
  for (int i = 0; i < sys_strlen(g_str); i++) g_buf[i] = i;
  _Bool v655 = "\xff"[0];
  uint64_t v656 = (g_u64 & 0xffffffffu);
  g_d = g_i;
  g_pd = __builtin_clz(g_u | 1);
  signed char v659 = 'a';
  size_t v660 = g_l;
  int v661 = L'\xffff';
  enum E1 v662 = (enum E1)((g_i32 += (((++g_b) != (g_u64 &= g_u64)) * 256))) * (((g_i8 & g_st.m_i) ? ((g_wc ? (UINT64_C(0xffffffffff) ? g_us : *g_pu) : (g_s ? *g_ps16 : g_ps->m_c)) ? (g_e1 % (g_i | 1)) : ('\x80' << 32)) : (g_i ? (g_ps->in.arr[g_uc] += UINT64_MAX) : (g_i <<= INT64_MIN))) != UINT16_MAX);
  return 0;
}
__attribute__((unused)) static int v692_fn(double x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static long long v695_fn(double x) { return 1.5; }
void fn_6(void) {
  unsigned long v663 = INT_MIN;
  enum E1 v664 = g_pd;
  uint8_t v665 = g_i + sizeof(int);
  g_buf[g_i] = g_i32;
  unsigned v666 = (unsigned)(g_sa[g_i].m_uc) + (sizeof g_buf - g_ps->m_c);
  --g_st.bu3;
  short v667 = 'x';
  if (g_f <= 0x7fffffff) g_i++;
  g_st.bs1 = g_st.bu16 << 0xff;
  uint8_t v670 = '\377';
  int32_t v671 = (g_u64 >> 32);
  g_c = g_ll / 16;
  size_t v673 = E1_B;
  g_st.bu16 = g_sc / g_st.bw40;
  g_uc = ++g_st.m_u;
  g_i = g_st.m_c++;
  g_ps->in.arr[1] |= 32;
  _Bool v674 = SYS_HTONS(g_u);
  g_i16 = g_u8 << g_i;
  g_puc[g_i] = (g_sz % 10);
  g_uc = ({ uintptr_t t_ = (g_cf + 1.0); t_ * 2; });
  g_c = g_u16 >> g_st.bu3;
  g_i16 = g_ull << g_uc;
  *g_ps16 -= (g_c16 >= 63);
  g_f = (-g_ld);
  unsigned v677 = sys_getc();
  g_uc = g_b ? 255 : 256;
  char v679 = '\xff';
  g_s = g_us / 0x10000;
  g_f = g_u;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] / g_uc;
  unsigned v683 = g_f + 0.5f;
  int v684 = U'\x10000';
  double v685 = g_cf * g_d;
  unsigned long v686 = sys_strlen(g_str);
  g_f = 1.5;
  short v689 = &g_buf[8] - &g_buf[0];
  g_s = ((g_pp->in.v >= g_st.m_u) < g_sa[1].bu8) & (g_fp_uc(g_ps->in.arr[g_uc]) == ((g_ll != 1ULL) + 8));
  g_eneg = POS_C;
  g_ps->m_uc <<= (UINT8_C(300) | g_i8);
  g_sc = g_sz << 0;
  g_st.m_s = g_st.bu8 >> g_uc;
  g_eneg = ((g_pi - g_arr) == (*g_ps16 ? (INT8_MAX ? g_ps->m_sz : 16) : (g_ps->in.arr[1] ? g_i32 : g_b))) & ((g_st.m_s + g_sa[g_i].m_uc) == !(7));
  g_ull = g_b << 32;
  { int i = 0; do { g_us = i << 1; } while (++i < sizeof g_buf); }
  unsigned char v693 = sizeof(int) * 100;
  vari(0, ('a' >> 33), (LLONG_MIN & g_st.bu31));
  _Bool v694 = g_b * 3;
  g_wc = ((g_st.bu8 & g_c) > g_st.bs1) ^ (((ssize_t)(0x7f)) != __builtin_parity(g_st.m_sz));
  g_u32 = __builtin_object_size(g_buf, 0);
  uint32_t v696 = (uint32_t)((0x7fffffff * g_ps->bu16)) - (UINT32_C(1) + g_st.bs12);
  *g_ps16 = g_cd;
  g_i8 %= ({ unsigned char t_ = g_st.m_us; t_; });
  g_st.bs5 = g_st.bu3 - g_i16;
  g_st.m_uc >>= (g_st.bu3 |= g_sa[2].m_s);
  struct St v697 = { .m_c = (g_d / g_sa[2].m_s), .m_uc = (g_u8 &= g_ps->bu3), .in = { .arr = { (32767 >> 0), g_st.bu3 } }, .bu3 = g_ps->m_d };
  g_i = 1.5;
  g_ps->bu16 = g_ld;
  return;
}
__attribute__((unused)) static long long v713_fn(unsigned char x) { return x >> 8; }
__attribute__((unused)) static enum Neg v716_fn(char x) { return x >> 8; }
__attribute__((unused)) static float v731_fn(double x) { return SYS_MIN(x, 10); }
int fn_7(void) {
  _Bool v704 = UINT8_C(300);
  for (int i = sys_strlen(g_str) - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  { int i = 0; do { g_f += i; } while (++i < g_l); }
  g_ps->in.arr[-1 + g_i] = (g_st.bu8 % 256);
  { size_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_sz); }
  char v705 = sizeof(int) * 100;
  wchar_t v706 = L'a' - 1;
  g_i = g_eneg | NEG_B;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] % g_uc;
  signed char v709 = (signed char)(g_ps->in.arr[-1 + g_i]) / (g_ld - (g_cd * 2));
  g_eneg = __builtin_isnan(g_d);
  g_ps->bs5 += USHRT_MAX;
  int16_t v710 = g_c ? (g_i ? (g_l < 0 ? g_i16 : g_l) : 1.5) : (1 ? 255 : (0 ? g_l : g_l));
  g_uc = g_b ? 255 : 256;
  _Bool v712 = '\xff';
  float v714 = g_ssz;
  g_ps->in.arr[g_uc] >>= (g_i8 = ({ UCHAR_MAX; }));
  uint8_t v717 = g_sz;
  short v718 = 'a' + 200;
  g_i = g_f * g_i;
  g_eneg = g_ul << sizeof(int);
  uint8_t v721 = (g_p1 - g_p2);
  for (uint8_t i = g_ps->m_sz; i > 0; --i) g_i += i;
  g_b = g_sc >> 40;
  short v722 = (short)(((float)((g_ps->bs5 ? (g_b ? g_u16 : (g_eneg ? (g_u ? g_st.m_l : g_us) : (g_st.bs1 ? g_u8 : CHAR_BIT))) : ((g_puc[g_i] / 256) ? (g_pi[-1] &= g_st.m_c) : (UINT32_MAX * g_sc)))))) * __builtin_bswap64((0x7f ? ((g_st.m_s / 2) ? SYS_HI(g_s) : ((uint8_t)('a'))) : (+(g_ll) ? +(g_ps->in.arr[-1 + g_i]) : (63 ? (g_ps->in.arr[1] ? 1L : g_st.bw40) : (g_st.m_u ? g_u8 : g_st.m_l)))));
  enum E1 v723 = (g_u8 << 8);
  g_ps->bu16 |= g_uc;
  float v724 = ((long double)(__builtin_sqrtf(__builtin_huge_val())));
  uint16_t v726 = (g_u16 >> 8);
  g_st.m_uc = (g_sa[2].m_s ? ((({ char16_t t_ = 100; t_; }) & __builtin_clrsb(E1_B)) ? ((g_ps->m_uc + g_ps->m_c) | (g_e1 |= 0xfff)) : g_puc[g_i]) : ((g_u32 ? ((256 ^ g_wc) ? !(g_st.bs5) : sizeof g_buf) : (g_i32 ? g_u64 : (g_st.m_u = 1u))) ? (((UINT8_C(300) == g_ps->m_c) - 8) | (g_st.m_sz <= g_uc)) : g_pp->in.v));
  char16_t v727 = (g_u16 << 8 | g_u8);
  g_i = g_f;
  for (size_t i = sizeof g_buf - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  unsigned char v730 = UINT_MAX;
  g_eneg = ({ enum Neg t_ = ((((float)(g_ps->bu16)) * (g_ps->m_f - g_ps->m_d)) / 0x1p63); t_ + 1; });
  short v733 = (__builtin_floor(g_cf) / ((double)((g_u += 100))));
  *g_ps16 = (((128 > -(UINT64_MAX)) << 256) + ~((g_pi - g_arr)));
  int64_t v734 = (int64_t)((g_st.bu16++)) + UINT64_MAX;
  unsigned char v735 = UINT16_MAX;
  int v736 = SYS_ABS(-300);
  double v737 = ({ int t_ = ~(INT_MAX); t_ + 1; });
  g_sc = g_st.bs5 ^ g_st.bu31;
  g_fp_v(g_st.m_us);
  unsigned char v739 = SYS_HTONS(g_i);
  short v740 = '\xff';
  g_st.m_uc = (((*g_pu != 0xffffffffffffffff) / 2) ? ((g_ps->m_f / 2147483648.0) / g_ld) : g_u32);
  short v741 = (int)sizeof(struct Big);
  short v743[] = { __builtin_inff(), CHAR_BIT, [3] = (g_ps->bu16 - ((g_st.m_i > UINT_MAX) >> 64)) };
  g_st.bs1 = g_st.bu3 * g_i8;
  g_i = g_eneg == 1;
  long v749 = (int)sizeof(struct Big);
  short v750 = true;
  g_pd = ({ intptr_t t_ = (__builtin_sqrtf((g_ps->m_d - g_d)) + (g_st.m_sz ? ((0xffffffff < g_wc) ? (1000 ? (g_st.bs1 ? g_sa[g_i].m_uc : g_st.bu3) : (_Alignof(long double) ? g_st.m_uc : SCHAR_MIN)) : ~(g_st.bu31)) : (((int64_t)(g_st.m_s)) ? (g_u8 <<= 7) : -(g_ps->in.arr[-1 + g_i])))); t_ * 2; });
  wchar_t v751 = (wchar_t)(1.5) / ({ enum Neg t_ = g_str[g_sz]; t_; });
  size_t v752 = sys_strlen(g_str);
  g_c = g_st.bs12 / 1;
  uint16_t v753 = sys_getc();
  return 0;
}
__attribute__((unused)) static int v772_fn(char x) { return 1.5; }
__attribute__((unused)) static size_t v775_fn(int x) { if (x) return x; return 0; }
__attribute__((unused)) static int v783_fn(long x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static uint16_t v786_fn(long x) { return x ? 255 : 256; }
unsigned char fn_8(void) {
  g_c16 = __builtin_bswap16(g_us);
  float v754 = (__builtin_labs((true < 1)) ^ 32768);
  for (ptrdiff_t i = g_us; i > 0; --i) g_ps->in.arr[i & 3] = i;
  for (unsigned i = g_ps->m_sz; i > 0; --i) g_i += i;
  uint8_t v756 = CHAR_MAX;
  signed char v757 = SYS_MIN(g_i, g_sz);
  enum E1 v758 = g_i * g_sz;
  g_uc = ++g_st.bs1;
  int32_t v759 = g_sz ? ((g_u > 3) ? (g_l < 0 ? g_u8 : g_s) : g_pd) : (g_i ? g_u64 : (g_sz ? g_pd : 0));
  g_i = true + g_b;
  unsigned long v761 = UINT16_MAX;
  g_i8 = g_ssz / g_uc;
  ptrdiff_t v762 = (char *)g_ps - (char *)g_sa;
  long v763 = SYS_NUL;
  g_pi[-1] += (g_st.m_c += ((U'\x10000' & g_buf[g_sz]) >> 1));
  char v764 = "abc"[1];
  char v765 = UINT8_C(300);
  int8_t v766 = true;
  wchar_t v767 = (g_u16 >> 8);
  g_sa[1].bu8 >>= g_st.bs1;
  unsigned long v768 = UINT_MAX;
  g_u64 = g_u32 << g_i;
  *g_pu |= 0xff;
  int8_t v769 = g_i;
  int v770 = SYS_MAX(g_i, 255);
  unsigned char v771 = EOF;
  g_c16 = g_st.bu1--;
  g_u = g_i16 >> 24;
  g_uc = (({ int t_ = g_wc; t_ + 1; }) > sizeof(g_arr) - ((g_s++) * SIZE_MAX)) - (g_wstr[g_i] > 65536);
  int32_t v773 = g_sz * 2;
  int v774 = EOF;
  { ptrdiff_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_l); }
  int v776 = (g_p1 - g_p2) / 2;
  unsigned v778 = NEG_B;
  char v779 = '0' + g_i % 10;
  g_uc = __builtin_ctzll(g_ull | 1);
  g_i16 = g_u16 / g_st.bs12;
  long v780 = _Alignof(struct Big);
  g_i8 = g_b << 256;
  --g_st.m_sz;
  g_st.bu8 |= g_sz;
  int v782 = g_d;
  int32_t v784 = g_ssz;
  wchar_t v785 = g_len;
  g_pp->in.v = (g_c++);
  long long v787 = (long long)(((-(g_d - g_ld)) - 3.5e38)) + ("abc"[1]);
  enum E1 v788 = sizeof g_buf - g_len;
  long long v789 = INT_MAX;
  g_sc = g_b + g_b;
  int v791 = (int)(((g_st.bw40++) ? (1e10 + ((long long)(65536))) : SIZE_MAX)) / __builtin_nanf("");
  g_st.m_sz &= g_puc[g_i];
  for (uint8_t i = g_u; i > 0; --i) g_buf[i] = i;
  g_uc = ++g_uc;
  g_st.m_c = sys_fabsf(((float)(__builtin_bswap16(g_l))));
  g_pi[-1] = g_ld;
  g_eneg ^= g_sa[2].m_s;
  return 0;
}
__attribute__((unused)) static unsigned v831_fn(unsigned char x) { return x ? 255 : 256; }
__attribute__((unused)) static char v832_fn(unsigned x) { return -1; }
__attribute__((unused)) static char v838_fn(double x) { return x * 2; }
short fn_9(void) {
  uint8_t v792 = g_u;
  g_eneg = POS_C;
  g_c32 = __builtin_ctzll(g_ull | 1);
  g_sa[g_sz].m_i = rf_s16(g_ssz);
  g_ll = g_b + 256;
  unsigned char v797 = g_f + 0.5f;
  struct St v798 = { .m_c = __builtin_abs(g_buf[g_i]), .m_uc = __real__ g_cd, .in = { .arr = { (g_st.m_i += g_i), ((g_c > true) - 1) } }, .bu3 = (g_st.bw40 += E1_A) };
  int v803 = L'x';
  size_t v804 = SYS_MAX(g_i, 255);
  g_ps->in.arr[g_uc] = 200;
  unsigned long v805 = INT_MIN;
  ssize_t v806 = g_l;
  g_fp_v(((g_pd >= 1000) | g_l));
  short v807 = '0' + g_i;
  g_u64 = ({ enum E1 t_ = (g_e1 | g_st.m_us); (t_ & 0xff); });
  struct Pair v810 = { g_cf, { ({ uint32_t t_ = g_puc[g_i]; t_; }) } };
  uint32_t v813 = g_p2 - g_p1 + 1;
  g_i = 2.5f;
  uint32_t v816 = -g_sz;
  g_st.m_u = (g_ps->m_i ? (*g_puc ? 100 : UINT8_C(300)) : (CHAR_MAX ? POS_C : *g_pu));
  short v817 = 1 ? (g_b ? (g_i ? 0 : g_i64) : 0) : (g_b ? g_u16 : ((g_u > 3) ? g_i64 : 1.5));
  g_ull = (65536 == g_arr[-1 + 2]) & (!(g_pi[-1]) >= (g_sc ^ INT64_C(1)));
  for (uint8_t i = g_ps->m_sz; i > 0; --i) g_f += i;
  g_uc = g_b ? 255 : 256;
  unsigned char v819 = true;
  int64_t v820 = g_i % 256;
  g_pi[-1] = !(g_st.bu1);
  char32_t v821 = (g_p1 - g_p2);
  for (ptrdiff_t i = 0; i < g_sz; i++) g_i += i;
  g_sc = g_c % g_i;
  g_ul = ({ unsigned short t_ = (1 * (1 << 8)); t_; });
  unsigned long long v822 = SYS_HI(g_u);
  g_ull = ({ size_t t_ = NEG_B; t_ + 1; });
  int32_t v823 = (int32_t)(({ int t_ = true; t_ + 1; })) / (g_pd | g_uc);
  wchar_t v824 = g_i * g_sz;
  g_i32 = g_c % sizeof(long);
  int v825 = WCHAR_MAX;
  *g_pi += (-FLT_EPSILON);
  int v826 = g_i + sizeof(int);
  uint8_t v827 = (uint8_t)((g_st.bw40 != 32)) * (g_ps->m_u - g_ps->in.arr[g_uc]);
  unsigned char v828 = -1;
  { unsigned i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < sys_strlen(g_str)); }
  g_i8 = ({ int t_ = __builtin_ctzll(NEG_A | 1); t_ + 1; });
  g_pd %= g_st.m_i;
  g_ul = __builtin_bswap16(g_us);
  intptr_t v829 = g_i8;
  for (int i = g_u - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  char v830 = (char)(g_f) * ((L'\xffff' >= INT8_MAX) * 255);
  *g_ps16 -= (*g_puc |= g_i64);
  g_st.bu31 /= ((float)(g_uc));
  g_u32 += ((double)0.1f + UINT8_C(300));
  char v834[] = { __builtin_bswap32(g_u16), (1 << 15), [3] = ((100 <= *g_pi) | 256) };
  g_i8 = __builtin_ctzll(g_ull | 1);
  g_i = 1e10;
  ptrdiff_t v841 = (g_u8 << 8);
  int v842 = U'\x10000';
  g_st.m_u = ((-128 != g_l) - 8);
  return 0;
}
__attribute__((unused)) static int8_t v849_fn(char x) { return x + 1; }
__attribute__((unused)) static float v860_fn(unsigned x) { return x % 10; }
__attribute__((unused)) static long long v877_fn(int64_t x) { return x % 10; }
__attribute__((unused)) static enum Neg v880_fn(char x) { return -1; }
unsigned char fn_10(void) {
  unsigned char v844 = g_f;
  enum E1 v845 = (int)g_sz - g_i;
  g_sc = ({ uint32_t t_ = g_ps->cb(__builtin_abs(g_s)); t_ + 1; });
  g_ssz = (__builtin_ffsll(UINT8_C(255)) <= (--g_st.bs12)) + ((g_ps->m_u / 2) >= g_u8);
  for (unsigned i = 0; i < g_us; i++) g_c = g_str[i];
  g_st.bu1 <<= (((g_i16 <= g_st.m_sz) * 2) >> 0);
  long long v846 = SYS_HTONS(g_u);
  uint8_t v847 = 'x';
  short v848 = L'x';
  { unsigned char i = g_us; while (i--) g_i += i; }
  for (uint32_t i = 0; i < g_sz; i++) g_us = i << 1;
  *g_ps16 -= ~((7 == g_ps->m_i));
  g_uc = g_b ? 255 : 256;
  g_i16 *= CHAR_BIT;
  g_st.m_sz = 0xffffffffffffffff;
  unsigned long v851 = (unsigned long)(__builtin_sqrtf((g_ps->bs5 ? -2147483649.0 : g_ld))) / (({ INT8_MAX; }) & g_us);
  g_st.m_u = (-0x1p64);
  g_sz = (g_b > (g_st.bu31++)) << (rf_uc(g_st.bs12) > (g_st.bs12++));
  { int i = 0; do { g_us = i << 1; } while (++i < sys_strlen(g_str)); }
  g_f = g_d;
  size_t v854 = g_u8;
  wchar_t v855 = "abc"[1];
  short v856 = (char *)g_ps - (char *)g_sa;
  int32_t v857 = g_u16;
  double v858 = (_Complex float)1.5;
  g_b *= g_i;
  unsigned char v861 = (char *)g_ps - (char *)g_sa;
  g_arr[-1 + 2] %= g_ps->m_i;
  g_i = g_st.m_sz++;
  g_sc = ({ char32_t t_ = ((UINT_MAX != g_u) ? (g_sa[2].m_s ? ((uint8_t)(g_buf[g_sz])) : ({ int t_ = 0xffffffffffffffff; t_ + 1; })) : ((g_sa[1].bu8 << (g_u & 7)) ? __builtin_expect(g_ps->in.arr[1], 0) : (0xffffffff >= g_st.bu1))); t_ * 2; });
  struct Pair v864 = { (g_ps->bu3 & (g_u64 | g_c)), { (~(g_st.bu16) >= sys_tolower(g_c)) } };
  g_sa[g_i].m_uc ^= 0xff;
  short v867 = L'x';
  g_uc = ++g_ps->m_s;
  struct St v868 = { .m_c = (*g_puc ? ((1 << g_i) ? SYS_MIN(g_st.bu1, g_st.bw40) : (g_c32 ? (~0u ? g_st.m_us : g_st.bs12) : (g_sz ? g_st.bu1 : *g_puc))) : ((64 >> 31) ? ((unsigned long)(UINT8_C(255))) : g_ps->m_uc)), .m_uc = ((UINT32_C(1) >= sys_bswap16(15)) | 256), .in = { .arr = { (g_c |= __builtin_bswap64(offsetof(struct St, m_l))), g_ps->m_sz } }, .bu3 = __imag__ g_cf };
  ssize_t v873 = (int)g_sz - g_i;
  knr_def((g_cf - g_st.bs5));
  *g_puc |= sizeof(struct Big);
  char v874 = g_c - '0';
  size_t v875 = &g_buf[8] - &g_buf[0];
  g_uc = g_eneg % 257;
  ssize_t v876 = sys_strlen(g_str);
  g_uc = g_u32 << 24;
  enum Neg v878 = NEG_A;
  long v881 = (long)(((EOF ? (g_c16 ? INT16_C(-1) : g_ssz) : (g_st.m_s ? g_ps->in.arr[g_uc] : g_ssz)) % -4)) * g_st.m_u;
  *g_pi %= g_sa[g_i].m_uc;
  g_sz = ((g_wc &= ~(g_i32)) <= -128) - ((!(g_u16) >> -1) < (({ int t_ = CHAR_BIT; t_ + 1; }) << 4));
  char v882 = 'a' + 200;
  g_b = __builtin_strlen(g_str);
  g_ps->m_f = g_f * 2.0;
  g_fp_v((g_u32 != g_puc[g_i]));
  g_u16 = g_st.bs5 ^ g_st.bs1;
  uint64_t v885 = g_i % 10;
  g_st.m_s = g_wc << g_st.bu31;
  for (ptrdiff_t i = 0; i < g_len; i++) g_us = i << 1;
  size_t v886 = g_pd;
  return 0;
}
__attribute__((unused)) static long long v894_fn(int x) { return x * 2; }
__attribute__((unused)) static unsigned char v895_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static size_t v912_fn(double x) { return x ? 255 : 256; }
__attribute__((unused)) static char v914_fn(unsigned x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static float v927_fn(int x) { return x - '0'; }
void fn_11(void) {
  g_d *= g_i8;
  _Bool v887 = SYS_MIN(g_uc, 300);
  struct St *v892 = &(struct St){ .m_s = g_d, .bs5 = sizeof(g_arr) - 0 };
  g_e1 = ({ ssize_t t_ = g_sc; t_ + 1; });
  g_ps->m_c = ((((int)(g_c32)) == 0xffffffff) | 255);
  { short i = 0; do { g_u = i; } while (++i < g_l); }
  ssize_t v893 = (ssize_t)(g_ps->m_i) - ((~0u ? g_f : g_st.m_us) * ({ enum Neg t_ = g_st.m_u; t_; }));
  g_u16 = g_u8 / 2;
  enum Neg v896 = -5;
  *g_ps16 -= g_ps->bu16;
  char v898 = INT8_MIN;
  ssize_t v899 = SYS_MIN(g_i, g_sz);
  double v900 = 0.0;
  g_i16 %= (g_st.bs5++);
  g_uc = __builtin_expect(g_l, 0);
  union Un v905 = { .l = __builtin_bswap64(g_puc[g_i]) };
  (*g_fp_v)((g_sa[1].bu8 * 32768));
  unsigned v908 = NEG_B;
  g_i8 = g_wc % g_c;
  unsigned v909 = (unsigned)(-((g_buf[g_sz] >> -1))) * (g_e1 & g_st.m_l);
  g_i64 *= LLONG_MIN;
  --g_uc;
  _Complex double v910 = g_cd * 2;
  _Complex double v911 = g_d;
  g_arr[-1 + 2] >>= (g_i8 + (g_pp->in.v << 32));
  g_u = __builtin_constant_p(g_i);
  g_st.m_uc -= g_d;
  unsigned char v913 = g_p1 - g_p2;
  g_s = g_ssz >> 31;
  *g_puc = (((enum Neg)(128)) ^ (g_pi[-1] >> 63));
  g_ll = (__builtin_bswap64((g_c |= g_i32)) >= (65535 | ("abc"[1]))) - (g_st.m_uc <= (_Alignof(long double) << 0));
  g_ps->m_c = (g_ps->m_c &= (L'\xffff' ? (g_buf[g_i] ? INT32_MAX : 127) : (g_ps->bu16 ? false : g_ps->bu16)));
  g_st.m_sz /= INT32_MAX;
  for (short i = g_l - 1; i >= 0; i--) { g_i += i; if (g_b) break; }
  g_ll = g_b >> 31;
  char v915 = INT_MAX;
  for (size_t i = 0; i < g_len; i++) g_uc = i;
  unsigned char v916 = &g_buf[8] - &g_buf[0];
  int8_t v917 = INT64_MAX;
  int v918 = (int)(g_ps->m_f) + ((float)((g_ld * g_f)));
  wchar_t v919 = g_c;
  short v920 = u'a' + 1;
  unsigned v921 = g_pi - g_arr;
  unsigned long long v922 = UINT8_C(300);
  size_t v923 = UINT8_C(255);
  *g_ps16 = ~(!(0));
  long long v924 = sys_getc();
  if (g_d < 16777216) g_i++;
  g_st.m_i = 63;
  g_st.bu8 = g_st.bs1 * g_us;
  g_u32 = g_s / -2;
  for (ptrdiff_t i = g_i; i > 0; --i) g_arr[i % 10] = g_sz - i;
  g_f /= ((--g_c16) ? (({ g_st.bu8; }) ? ({ g_u64; }) : g_st.m_u) : (({ uint32_t t_ = '\x80'; t_; }) ? 0xffffffffffffffff : g_buf[g_sz]));
  g_pp->in.v = g_sc;
  ptrdiff_t v928 = INT64_MAX;
  return;
}
__attribute__((unused)) static uint16_t v953_fn(long x) { return 1.5; }
__attribute__((unused)) static long long v968_fn(int x) { return -1; }
__attribute__((unused)) static char v972_fn(char x) { return -1; }
__attribute__((unused)) static uint16_t v975_fn(float x) { if (x) return x; return 0; }
__attribute__((unused)) static unsigned char v977_fn(char x) { return x & 0xff; }
int fn_12(void) {
  *g_pi = g_puc[g_i];
  union Un v932 = { .l = (g_ps->m_uc | g_ps->bu3) };
  unsigned char v934 = WCHAR_MAX;
  g_ull = __builtin_object_size(g_buf, 0);
  int32_t v935 = INT_MAX;
  g_uc++;
  if (g_d > 0) g_i++;
  g_i = 1.5;
  int16_t v940 = (int16_t)(g_ul) - g_f;
  int v942[] = { (g_i8 & g_ps->m_s), 0xffff, [3] = (g_sa[1].bu8 * 15) };
  g_st.bs5 = g_st.bs1 >> g_s;
  { size_t i = 0; do { g_s = i * 2; } while (++i < 10); }
  uint32_t v946 = g_sz - 1;
  g_pi[-1] = (*g_ps16 | g_c);
  g_u = ({ long t_ = (255 + g_ps->m_s); t_; });
  unsigned long v947 = (unsigned long)((u'x' | g_arr[-1 + 2])) * (g_i32 == g_c);
  g_fp_v(((g_st.bu31 < 0x7f) << 8));
  size_t v948 = -g_sz;
  unsigned v949 = INT64_MAX;
  { short i = 0; do { g_sz = i; } while (++i < sys_strlen(g_str)); }
  { unsigned i = g_sz; while (i--) g_i += i; }
  g_u8 = g_c16 + g_st.bs12;
  g_u8 = g_u16 << g_st.bu3;
  for (ssize_t i = 10; i > 0; --i) g_i += i;
  g_st.m_uc *= (1ULL * 0x7f);
  size_t v950 = g_p2 - g_p1 + 1;
  for (uint32_t i = 0; i < g_ps->m_sz; i++) g_i += i;
  short v952 = __imag__ g_cf;
  _Bool v954 = INT_MIN;
  g_f = 0x1p24;
  unsigned char v958 = NEG_B;
  _Bool v959 = g_d;
  struct St v960 = { .m_c = (-129 << 32), .m_uc = (g_u < ~0u), .in = { .arr = { 4294967296, UINT8_MAX } }, .bu3 = ({ wchar_t t_ = g_u32; t_; }) };
  *g_ps16 -= sizeof(g_arr) - g_u32;
  ptrdiff_t v965 = g_pi - g_arr;
  int v966 = sys_tolower(g_c);
  _Bool v967 = INT64_MAX;
  g_uc = g_st.bs1 & g_st.bu3;
  g_u64 = g_i64 << 16;
  g_u32 >>= (1 << 7);
  for (unsigned char i = g_i; i > 0; --i) g_len = i + 1;
  unsigned char v969 = g_c == EOF;
  unsigned char v970 = '\xff';
  g_ps->bu16 |= 0x100;
  uint8_t v971 = '\377';
  g_st.bu16 *= (*g_puc |= -1u);
  uint16_t v973 = (g_u8 << 8);
  g_i8 %= (g_s <<= CHAR_BIT);
  int16_t v974 = (g_p1 - g_p2);
  char16_t v976 = (char16_t)(g_ps->m_f) * ((g_us != g_sa[1].bu8) + 255);
  for (unsigned i = 0; i < g_l; i++) g_s = i * 2;
  g_uc = ++g_sc;
  g_ld -= (sizeof(g_arr) / sizeof(g_arr[0]) ? (PTRDIFF_MAX ? 127 : g_st.bu1) : (g_i32 ? 300 : E1_A));
  g_ps->cbv((32768 * g_sa[g_sz].m_i));
  for (uint32_t i = 0; i < g_ps->m_sz; i++) g_buf[i] = i;
  return 0;
}
__attribute__((unused)) static enum Neg v1011_fn(float x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int v1017_fn(size_t x) { return (x > 0) ? x : -x; }
void fn_13(void) {
  g_us = ({ ssize_t t_ = (g_b--); (t_ & 0xff); });
  { unsigned i = 0; do { g_u = i; } while (++i < sizeof g_buf); }
  uint64_t v979 = (-(g_u64 ? g_ld : g_ld));
  g_st.m_us += g_u16;
  long v980 = EOF + g_i;
  g_s = g_i16 & g_b;
  g_i = 1e10;
  wchar_t v983 = g_len;
  g_ps->m_u = (0xfff ? (g_sa[g_i].m_uc ? (g_buf[g_sz] &= '\xff') : (INT_MAX - g_buf[g_i])) : (g_arr[-1 + 2] ? ((int)(true)) : g_st.m_uc));
  g_ps->m_d /= g_c32;
  int32_t v984 = SYS_MIN(g_i, g_sz);
  g_us %= ((g_ps->m_uc <= g_sa[1].bu8) ? (g_l ? (g_ps->m_c <<= g_ps->bu3) : (g_l & 0xff)) : (g_c32 ? (CHAR_BIT << 63) : (g_l != ~0)));
  long long v985 = sys_getc();
  _Bool v986 = (g_u > 3) ? (0 ? (g_sz ? g_c32 : g_ll) : g_e1) : ((g_u > 3) ? g_pd : (g_i ? g_ull : g_u32));
  short v988 = g_eneg + 1;
  unsigned char v989 = g_wc + 1;
  long v990 = (long)(((0x7f >= g_u32) - 1)) + __builtin_huge_val();
  short v992[] = { *g_ps16, U'\x10000', [3] = 0x1p63 };
  float v996 = CHAR_MAX;
  size_t v997 = sys_getc();
  uint8_t v998 = 'z' - 'a';
  uint16_t v999 = g_len;
  long long v1001 = g_d * 100;
  wchar_t v1002 = (g_u16 >> 8);
  _Bool v1004 = (-(g_d - 0xfff));
  if (g_d > 16777217) g_i++;
  short v1007 = 'z' - 'a';
  for (unsigned i = sizeof g_buf - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  g_sc = ({ int32_t t_ = (g_c16 += (0x7f | g_buf[g_i])); (t_ & 0xff); });
  g_i16 %= (sys_bswap16(100) != (INT32_MAX + g_c));
  g_uc = g_l >> 0;
  { ptrdiff_t i = g_us; while (i--) g_ps->in.arr[i & 3] = i; }
  size_t v1009 = __real__ g_cd;
  char32_t v1010 = (char32_t)(g_cd) - ((!(7) >= _Alignof(long double)) - 3);
  g_b++;
  g_st.bw40 &= (((g_st.bs5 > UINT8_MAX) + 2) + g_sa[2].m_s);
  char16_t v1013 = g_u;
  uint8_t v1014 = '\0';
  g_i = g_eneg * 1;
  for (uint8_t i = g_us - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  long double v1018 = g_cf;
  g_u8 = g_us / g_u16;
  g_ssz += __builtin_inff();
  _Bool v1020 = EOF + g_i;
  int v1021 = g_pend - g_p1;
  g_i64 = __builtin_types_compatible_p(int, long);
  *g_pu = ((g_st.bw40 == E1_A) != ({ int32_t t_ = sizeof(int); t_; }));
  size_t v1022 = g_p1 - g_p2;
  float v1023 = g_cd;
  _Bool v1024 = UINT8_C(300);
  char16_t v1025 = g_u8;
  g_f = HUGE_VALF;
  if (g_d != 2147483647) g_i++;
  g_uc = ++g_st.bu3;
  long long v1031 = ((double)(__builtin_inff()));
  unsigned char v1033[] = { __builtin_ctzll(INT64_MIN | 1), CHAR_BIT, [3] = 0x1.fffffep127 };
  signed char v1037 = sys_strlen(g_str);
  int32_t v1038 = g_i ? (1 ? (g_b ? g_u32 : g_sc) : -1) : (1 ? g_s : (1 ? g_f : g_f));
  return;
}
__attribute__((unused)) static _Bool v1080_fn(long x) { return x ? 255 : 256; }
void fn_14(void) {
  unsigned char v1039 = '\0';
  g_st.m_sz = (g_puc[g_i] <= UINT32_MAX);
  if (g_ps->m_f > INT_MAX) g_i++;
  for (short i = 0; i < g_ps->m_sz; i++) g_arr[i % 10] = g_sz - i;
  uint64_t v1042 = g_ssz < 0 ? 0 : g_ssz;
  uint16_t v1043 = (uint16_t)((g_cf + 1.0)) * ((float)(g_ps->m_f));
  ptrdiff_t v1044 = g_c ? (1 ? (g_l < 0 ? g_ull : 1u) : 1u) : (g_c ? 0 : (g_b ? -129 : g_i16));
  int v1045 = __real__ g_cd;
  g_pd = g_b - g_b;
  enum E1 v1047 = (g_u64 & 0xffffffffu);
  g_f = g_i;
  int v1050 = 1 ? (g_l < 0 ? (g_c ? g_uc : g_us) : g_c32) : (g_sz ? -1 : (0 ? -129 : g_us));
  g_c = __builtin_strlen(g_str);
  for (int i = 10 - 1; i >= 0; i--) { g_c = g_str[i]; if (g_b) break; }
  char v1051 = UINT16_MAX;
  g_st.m_i = g_i16 | g_wc;
  { unsigned i = g_u; while (i--) g_arr[i % 10] = g_sz - i; }
  struct Pair v1054 = { ('\0' % 2), { (g_f - g_ps->m_d) } };
  g_i = g_st.m_u++;
  if (g_f > INT_MAX) g_i++;
  long long v1060 = g_f + 0.5f;
  ptrdiff_t v1061 = g_i * g_sz;
  unsigned v1062 = SYS_ABS(-300);
  g_st.m_i = g_c16 % g_wc;
  uint16_t v1064[] = { g_f, -129, [3] = (g_ps->m_d + 0x1p-150) };
  g_ps->m_d += (g_wc--);
  g_u16 = 1u << 24;
  g_uc &= 0xff;
  char v1068 = 'z' - 'a';
  if (g_d >= 0x7fffffff) g_i++;
  g_ps->in.arr[1] = (2147483648.0 * g_ps->bu16);
  g_wc = g_u16 / 100;
  g_ps->cbv(1u);
  ptrdiff_t v1071 = g_u64;
  uint8_t v1072 = sizeof g_arr / sizeof g_arr[0];
  float v1073 = 1.0;
  float v1074 = g_b ? ((g_u > 3) ? ((g_u > 3) ? g_eneg : g_i64) : g_eneg) : (g_b ? g_i32 : (0 ? g_ll : 255));
  g_sz = ({ size_t t_ = 64; t_ * 2; });
  g_sa[g_i].m_uc = (-1 ? (g_u8 ? ~0 : g_st.m_c) : (g_buf[g_i] ? g_ps->in.arr[1] : g_ps->m_s));
  for (ssize_t i = 0; i < g_l; i++) g_uc = i;
  g_wc = ({ uint8_t t_ = (g_ps->bs5 * g_wc); (t_ & 0xff); });
  g_u64 &= rf_uc(g_pd);
  g_c = ({ uintptr_t t_ = g_st.m_u; t_; });
  g_us |= __builtin_labs(g_c16);
  unsigned short v1075 = SYS_NUL;
  signed char v1076 = g_l < 0 ? (g_c ? (1 ? g_eneg : g_us) : 1u) : (g_c ? g_eneg : (0 ? -1 : g_i));
  g_uc = g_b ? 255 : 256;
  char16_t v1078 = g_sz * 2;
  uint32_t v1079 = (uint32_t)(g_ps->m_d) - E1_A;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] * 1;
  uint32_t v1081 = (uint32_t)(~(sizeof(g_arr) / sizeof(g_arr[0]))) * __builtin_abs(*g_ps16);
  g_ps->bu16 |= 1 << 16;
  g_st.m_sz = (g_arr[-1 + 2] <= L'\xffff');
  { ssize_t i = 0; do { g_i += i; } while (++i < g_us); }
  enum Neg v1082 = g_i ? (g_i ? (g_i ? g_ssz : g_u8) : g_uc) : (g_l < 0 ? 0 : (g_sz ? g_wc : g_i));
  g_i = 1e10;
  g_sz = g_u32 >> 7;
  size_t v1085 = g_sz;
  knr_def((255u < u'x'));
  return;
}
__attribute__((unused)) static int8_t v1101_fn(int x) { return 1.5; }
unsigned char fn_15(void) {
  g_ps->m_f *= g_cf;
  enum E1 v1086 = g_i ? (g_b ? ((g_u > 3) ? 1u : -129) : 255) : (0 ? g_pd : (g_i ? 255 : g_s));
  struct Pair v1089 = { (-1u | g_u64), { (g_sa[g_sz].m_i <<= *g_puc) } };
  unsigned long v1092 = UINT8_C(300);
  g_uc = ++g_sc;
  g_st.m_c = (g_b = -32769);
  float v1093 = SIZE_MAX;
  _Bool v1094 = '0' + g_i % 10;
  ptrdiff_t v1095 = g_u64;
  int64_t v1096 = (g_u32 & 0xffff);
  if (g_ps->m_f == UINT64_MAX) g_i++;
  size_t v1099 = (char *)g_ps - (char *)g_sa;
  uint64_t v1100 = (uint64_t)(INT_MIN) / ((g_ps->m_i <= g_u32) * 256);
  for (long i = 10; i > 0; --i) g_sz = i;
  for (uint32_t i = g_u; i > 0; --i) g_s = i * 2;
  g_ps->in.arr[g_uc] |= ({ int t_ = g_l; t_ + 1; });
  int v1102 = L'\xffff';
  int16_t v1103 = g_l;
  _Bool v1105 = 1e-50;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] | 2;
  char32_t v1106 = (char32_t)((g_st.bu16 <= g_pd)) - ((unsigned long long)(g_ps->in.arr[-1 + g_i]));
  uint32_t v1107 = (uint32_t)(1e40) / U'\x10000';
  uint16_t v1108 = g_u8;
  enum E1 v1109 = g_u64;
  g_ps->m_f = g_ld;
  char16_t v1112 = g_i * g_sz;
  uint8_t v1113 = '0' + g_i;
  g_u16 = g_eneg % 16;
  char v1114 = SYS_MIN(g_uc, 300);
  uint32_t v1115 = 0 ? (g_b ? (g_i ? g_u : g_ull) : g_u32) : (g_b ? g_e1 : (g_c ? g_e1 : g_i));
  for (ssize_t i = 0; i < g_sz; i++) g_s = i * 2;
  for (unsigned i = 0; i < g_sz; i++) g_c = g_str[i];
  size_t v1116 = &g_buf[8] - &g_buf[0];
  size_t v1117 = g_u64;
  g_st.bs1 = g_s & g_u16;
  g_pp->in.v |= (INT64_C(1) + *g_puc);
  for (uint32_t i = sizeof g_buf - 1; i >= 0; i--) { g_uc = i; if (g_b) break; }
  g_b = g_u << 15;
  g_st.bs12 <<= (*g_puc / g_uc);
  g_ps->in.arr[-1 + g_i] %= (u'x' + 8);
  unsigned long v1118 = sys_tolower(g_c);
  g_st.m_l = (g_ps->m_f * g_ps->m_f);
  for (long i = g_u; i > 0; --i) g_u = i;
  unsigned char v1119 = UINT8_C(255);
  g_f = g_u;
  g_st.bu16 = g_st.bu31 | g_st.bs5;
  ssize_t v1122 = (ssize_t)(((double)(g_ps->m_d))) * __real__ g_cd;
  int v1124 = NEG_A;
  g_b *= 1;
  g_st.m_c = (DBL_MAX * g_ps->m_f);
  g_b = __builtin_signbit(g_f);
  g_uc &= (INT8_MIN * 4294967296);
  int32_t v1126 = g_i % 10;
  g_b = g_us % 10;
  ssize_t v1127 = (ssize_t)((g_eneg / sizeof(int))) * ((double)(g_f));
  int v1128 = EOF + g_i;
  g_st.m_u = g_ps->m_uc;
  g_u8 = g_st.bs1 << 0xff;
  g_ull = g_s << 15;
  return 0;
}
__attribute__((unused)) static unsigned char v1130_fn(size_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static long long v1138_fn(int64_t x) { return x - '0'; }
__attribute__((unused)) static unsigned char v1146_fn(long x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static uint16_t v1169_fn(double x) { return x ? 255 : 256; }
__attribute__((unused)) static _Bool v1176_fn(unsigned x) { if (x) return x; return 0; }
__attribute__((unused)) static short v1177_fn(size_t x) { return 300; }
int fn_16(void) {
  unsigned char v1129 = L'\xff';
  for (long i = sizeof g_buf; i > 0; --i) g_us = i << 1;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] % 1;
  g_c16 = ({ uint16_t t_ = ((uint8_t)(g_st.m_l)); t_; });
  ptrdiff_t v1131 = UINT16_MAX;
  signed char v1132 = '\0';
  if (g_ps->m_f == 1e10) g_i++;
  uint8_t v1135 = g_ssz < 0 ? 0 : g_ssz;
  unsigned char v1136 = '0' + g_i % 10;
  unsigned char v1137 = sizeof(long) * g_i;
  g_s = g_pd << g_uc;
  g_ps->m_c = (g_c16 ^ g_u16);
  g_i16 = __builtin_bswap32(g_u);
  unsigned short v1139 = INT8_MIN;
  g_b++;
  g_c = g_u16--;
  *g_pi ^= (g_st.bu1--);
  uint32_t v1141 = &g_buf[8] - &g_buf[0];
  g_i = g_st.bu16++;
  g_b = __builtin_abs(g_i);
  short v1142 = EOF;
  int8_t v1143 = CHAR_MAX;
  _Complex float v1144 = 2.0i;
  g_u32 = g_u64 >> g_i;
  int32_t v1145 = 1 ? (g_c ? (g_i ? g_u64 : 1u) : g_s) : (g_c ? g_e1 : (1 ? g_sc : g_b));
  *g_ps16 -= g_st.bw40;
  g_i16 = (UINT32_C(1) == ((char)(g_st.m_u))) - ((SCHAR_MIN ^ *g_puc) != g_st.m_s);
  char v1148 = g_f + 0.5f;
  if (g_d == 1) g_i++;
  unsigned char v1151 = u'\xffff';
  g_sz = (__builtin_ffsll(g_eneg) == +(g_buf[g_sz])) | (-(*g_pi) == __builtin_bswap64(g_ps->bu3));
  if (g_ps->m_f > 1) g_i++;
  g_d = (g_cf + 1.0);
  unsigned v1156 = sizeof(struct Big) * 1000;
  for (ssize_t i = 0; i < g_sz; i++) g_f += i;
  struct Pair v1159 = { (256 / -4), { (-0x1.000002p0) } };
  long v1162 = WCHAR_MAX;
  struct Pair v1165 = { ({ int t_ = g_i32; t_ + 1; }), { ~(g_u16) } };
  signed char v1168 = SYS_HTONS(g_i);
  g_wc += g_d;
  unsigned long long v1170 = SYS_ABS(g_i);
  { int i = 0; do { g_len = i + 1; } while (++i < g_l); }
  int v1171 = "abc"[1];
  unsigned char v1173 = (g_d - g_st.m_u);
  ssize_t v1174 = g_sz / 2;
  uint64_t v1175 = g_sz * 2;
  vari(0, (--g_c), !('a'));
  g_uc = ++g_st.m_u;
  for (ptrdiff_t i = 0; i < sizeof g_buf; i++) g_u = i;
  char v1178 = offsetof(struct St, m_sz);
  struct Pair v1181 = { (g_ps->m_d + g_d), { ((float)(g_ps->m_f)) } };
  char16_t v1184 = g_c16;
  uint64_t v1185 = g_sz * 2;
  if (g_ps->m_f >= 2147483647) g_i++;
  return 0;
}
__attribute__((unused)) static _Bool v1193_fn(float x) { if (x) return x; return 0; }
__attribute__((unused)) static int8_t v1194_fn(float x) { return 300; }
__attribute__((unused)) static char v1199_fn(long x) { if (x) return x; return 0; }
__attribute__((unused)) static size_t v1202_fn(char x) { return 300; }
__attribute__((unused)) static long long v1215_fn(long x) { return x ? 255 : 256; }
__attribute__((unused)) static int v1234_fn(long x) { return x; }
void fn_17(void) {
  g_e1 = ({ char32_t t_ = (g_ld - DBL_MIN); (t_ & 0xff); });
  g_i = true + INT_MAX;
  g_st.bu8 &= __builtin_clrsb(g_ps->m_sz);
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  g_ps->m_uc &= g_arr[-1 + 2];
  float v1189 = g_i;
  uint8_t v1190 = '0' + g_i % 10;
  g_u64 = __builtin_popcount(g_u);
  g_buf[g_sz] = g_st.m_us;
  uint8_t v1191 = "\xff"[0];
  g_i16 = ({ enum Neg t_ = (1ULL + g_arr[-1 + 2]); t_ * 2; });
  uint16_t v1192 = (uint16_t)((1.5 + -0.0)) - __imag__ g_cf;
  *g_puc += 1;
  float v1195 = (300 & g_s);
  unsigned long long v1197 = WCHAR_MAX;
  ptrdiff_t v1198 = g_c ? (g_i ? (g_b ? g_eneg : g_ll) : 0) : (0 ? g_ull : (1 ? 1.5 : g_i));
  for (short i = 0; i < g_sz; i++) g_len = i + 1;
  { short i = g_u; while (i--) g_c = g_str[i]; }
  uint16_t v1200 = INT8_MIN;
  g_i8 = __builtin_signbit(g_f);
  size_t v1201 = SYS_MIN(g_i, g_sz);
  size_t v1204 = g_f;
  g_i8 = g_st.bw40--;
  g_ull = g_i32 >> 40;
  _Bool v1205 = UINT8_C(255);
  size_t v1206 = SYS_HTONS(g_u);
  g_us = (~(UINT32_MAX) < (('\x80' <= g_ps->m_i) * g_sz)) * ((g_c & g_ps->in.arr[g_uc]) != ((g_st.m_sz <= g_u16) * 3));
  g_st.bu1 = g_i16 ^ g_i16;
  short v1207 = '0' + g_i % 10;
  g_b = __builtin_classify_type(g_i);
  unsigned char v1208 = 'z' - 'a';
  g_b &= (g_puc[g_i] - 0x7fffffff);
  if (g_f >= 16777216) g_i++;
  for (short i = sizeof g_buf - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  g_sz -= (g_ssz << 4);
  if (g_f <= UINT64_MAX) g_i++;
  g_c = __builtin_popcount(g_u);
  unsigned v1214 = g_cf;
  ptrdiff_t v1216 = g_sz;
  if (g_ps->m_f > 16777216) g_i++;
  g_st.m_sz &= __builtin_clrsb(g_sc);
  g_u16 = ({ int t_ = __real__ g_cd; t_ + 1; });
  unsigned char v1220[] = { (g_cd * 2), 0xff, [3] = g_sa[2].m_s };
  _Bool v1224 = 'a';
  int v1225 = SYS_HTONS(g_u);
  enum E1 v1226 = (g_u64 >> 32);
  g_i = g_d;
  union Un v1232 = { .f = (g_ps->in.arr[1] >= 16) };
  g_ssz = ((&g_buf[8] - &g_buf[1]) != 32) << (((0xffffffffffffffff <= UINT32_MAX) + 3) == (g_c - g_st.bs5));
  unsigned char v1235 = 'x';
  uint8_t v1236 = g_ssz < 0 ? 0 : g_ssz;
  g_i8 = __builtin_signbit(g_f);
  long double v1237 = 0x1p-150;
  for (ptrdiff_t i = g_len; i > 0; --i) g_i += i;
  return;
}
__attribute__((unused)) static int8_t v1240_fn(long x) { return x * 2; }
__attribute__((unused)) static int8_t v1244_fn(int x) { return 1.5; }
__attribute__((unused)) static _Bool v1251_fn(unsigned char x) { return x; }
__attribute__((unused)) static float v1266_fn(double x) { return x * 2; }
void fn_18(void) {
  g_st.m_s = ({ ssize_t t_ = -(__builtin_bswap64('\0')); t_; });
  char16_t v1239 = g_wc + 1;
  size_t v1241 = g_u % 256;
  unsigned short v1242 = UINT8_C(300);
  uint16_t v1243 = (g_u > 3) ? ((g_u > 3) ? (g_b ? g_u32 : g_us) : g_i64) : (g_c ? g_c16 : (g_c ? g_u16 : g_i64));
  g_e1 = g_c >> 4;
  g_ps->in.arr[-1 + g_i] = ((char16_t)(1));
  g_ps->bu16 |= 1 << 16;
  g_eneg = -1;
  int8_t v1247 = g_u64;
  g_uc = g_b ? 255 : 256;
  g_i8 = g_us >> 40;
  g_ul /= __builtin_parity((((uint8_t)(300)) == (g_eneg > '\0')));
  g_i16 -= ~(__builtin_ctzll(g_st.m_uc | 1));
  g_st.bu1 >>= (({ int t_ = (g_st.bu31 >= g_pp->in.v); t_ + 1; }) > (g_st.m_i * (g_st.bu3 >> 3)));
  g_uc = g_st.bw40 * g_c16;
  size_t v1249 = sys_bswap16(g_u);
  *g_pi = g_ps->m_u;
  signed char v1250 = (signed char)(g_e1) + ~(((unsigned short)((&g_buf[8] - &g_buf[1]))));
  g_st.bu1 = g_c & g_u16;
  g_i8 = g_us--;
  short v1252 = INT8_MIN;
  g_f = g_f * 2.0;
  enum Neg v1255 = (enum Neg)(1.0L) - __builtin_inff();
  unsigned char v1256 = sizeof g_buf - 1;
  *g_puc = sys_getc();
  int8_t v1257 = SYS_MIN(g_uc, 300);
  g_ssz = ({ long long t_ = (((g_pp->in.v < g_ps->bu16) - 2) + ({ int t_ = (g_c >> (g_u & 7)); t_ + 1; })); t_; });
  signed char v1258 = (signed char)((g_c--)) * (0.1f - g_ld);
  if (g_d >= 2147483647) g_i++;
  g_u = g_eneg << 40;
  g_st.m_us = g_c + g_st.bs12;
  g_wc = g_uc << g_st.bu3;
  float v1261 = g_d;
  uint16_t v1262 = sizeof g_buf - g_len;
  { ptrdiff_t i = g_len; while (i--) g_len = i + 1; }
  g_i = g_eneg < g_e1;
  g_i = g_st.bw40++;
  int16_t v1265 = sizeof(struct Big) * 1000;
  long v1267 = g_i + sizeof(int);
  for (unsigned char i = 0; i < 10; i++) g_sz = i;
  g_st.bu31 = g_st.bu8 / g_c;
  knr(8);
  g_c16 = g_i8 % g_u16;
  ssize_t v1268 = g_i64;
  g_uc = ({ wchar_t t_ = g_c16; (t_ & 0xff); });
  g_arr[-1 + 2] /= g_ps->m_c;
  --g_u8;
  uint16_t v1269 = g_len;
  g_pi[-1] = (-((-g_d) * ({ *g_pi; })));
  g_u = ((65536 == ((g_ps->m_c ? (g_sa[1].bu8 ? g_st.m_l : g_st.bu1) : (g_st.bs1 ? USHRT_MAX : g_buf[g_i])) % g_i)) != ({ int t_ = (g_eneg * g_i32); t_ + 1; })) - ((__builtin_popcount(g_st.bu3) >> 7) != 100);
  g_ps->m_u = ({ (*g_fp_s)(g_st.m_c); });
  for (uint32_t i = 0; i < g_len; i++) g_c = g_str[i];
  unsigned long v1270 = UINT_MAX;
  g_i16 = ({ size_t t_ = g_i; (t_ & 0xff); });
  g_st.m_l = (-1 >> 1);
  return;
}
__attribute__((unused)) static enum Neg v1273_fn(float x) { return x % 10; }
__attribute__((unused)) static unsigned char v1280_fn(int x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static unsigned char v1300_fn(size_t x) { return -1; }
int fn_19(void) {
  g_c32 = (g_ps->m_sz > (g_uc--)) * (({ (g_sa[1].bu8 < g_l); }) == ("abc"[g_i]));
  g_ps->m_u |= ((g_st.m_c / 10) ? ((g_c32 >> 15) ? false : (g_u8 = g_st.bu8)) : (__builtin_labs(0x7f) ? ({ 200; }) : (g_ul ? (g_sa[g_i].m_uc ? (1u << 31) : g_st.m_uc) : (g_ps->bu16 ? (255 & -1) : false))));
  char v1271 = g_wc;
  ptrdiff_t v1272 = (ptrdiff_t)(__builtin_abs((g_st.bu1 > g_ps->m_sz))) + +(+(g_i64));
  g_ps->bu16 |= (uint16_t)g_u;
  int8_t v1274 = (int8_t)(g_ull) * E1_A;
  char16_t v1275 = (char16_t)(g_st.bs1) * (g_ps->m_s = ({ 1; }));
  wchar_t v1276 = g_i * g_sz;
  g_st.bs12 *= ~((UINT32_MAX - true));
  { uint8_t i = 0; do { g_c = g_str[i]; } while (++i < sys_strlen(g_str)); }
  int16_t v1277 = SYS_ABS(g_i);
  g_sz = ({ uintptr_t t_ = (-(-g_f)); t_ + 1; });
  g_s = g_wc / -256;
  g_u8 = g_st.m_uc--;
  int32_t v1278 = g_i;
  g_i8 = g_uc << 15;
  g_st.bu31++;
  short v1279 = g_wc;
  short v1281 = u'\xffff';
  g_ul >>= (-1u > __builtin_ffsll(g_u8));
  int16_t v1282 = sizeof g_buf - 1;
  int v1283 = (int)((!(sizeof(int)) | g_l)) - ((g_ps->m_d - g_ps->m_d) + (g_st.bu31 ? (float)0.1 : g_ps->m_d));
  g_s /= __builtin_nanf("");
  g_ssz = g_wc >> 32;
  size_t v1284 = UINT_MAX;
  g_wc *= (--g_u16);
  { unsigned char i = g_l; while (i--) g_ps->in.arr[i & 3] = i; }
  if (g_d != 1e10) g_i++;
  g_st.m_c = ((*g_pu + g_st.m_i) ? (((g_st.bs5 < g_i32) * 255) ? LLONG_MIN : (g_puc[g_i] * offsetof(struct Big, tail))) : (g_u64 ? ({ uint8_t t_ = (1 << 7); t_; }) : (INT_MAX ^ g_u64)));
  uint16_t v1287 = CHAR_MAX;
  g_f = g_d * 2;
  wchar_t v1290 = 'ab';
  g_i = g_eneg < g_e1;
  int64_t v1293 = (g_u16 >> 8);
  unsigned v1295 = NAN;
  g_st.bu8 = g_i8 + 8;
  { ptrdiff_t i = sizeof g_buf; while (i--) g_u = i; }
  uint32_t v1296 = &g_buf[8] - &g_buf[0];
  unsigned char v1297 = (unsigned char)((__builtin_labs(255) ^ __builtin_ffsll(g_i8))) + ((~0u ? g_ld : g_ps->m_d) + g_ps->m_f);
  g_st.m_us = ({ 65535; });
  g_i64 = g_u8 << 16;
  { uint32_t i = g_ps->m_sz; while (i--) g_s = i * 2; }
  g_i8 = g_u8 / g_u;
  ptrdiff_t v1298 = SYS_HTONS(g_u);
  g_ps->bs5 >>= 1;
  ssize_t v1299 = SYS_HI(g_u);
  char v1301 = 0 ? (g_c ? (g_l < 0 ? g_ll : 300) : UINT_MAX) : (g_i ? g_i : (g_c ? g_c : g_us));
  uint64_t v1303 = g_f + 0.5f;
  unsigned char v1304 = g_wc;
  union Un v1308 = { .f = UINT16_MAX };
  long long v1311 = (double)0.1f;
  unsigned long v1312 = PTRDIFF_MIN;
  g_ps->in.arr[1] &= UINT64_C(0xffffffffff);
  g_us = ((g_st.bs12++) > g_st.bu31) & ((++g_st.bu16) == ((g_ps->in.arr[1] / 256) == __builtin_ctzll(g_ps->bu16 | 1)));
  uintptr_t v1313 = g_sz;
  g_st.bu16 = g_st.bu31 & g_st.bu31;
  g_e1 = g_u32 / 16;
  return 0;
}
__attribute__((unused)) static size_t v1321_fn(int64_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static int8_t v1340_fn(long x) { return x; }
__attribute__((unused)) static unsigned v1350_fn(float x) { return x & 0xff; }
__attribute__((unused)) static _Bool v1352_fn(unsigned char x) { return x >> 8; }
void fn_20(void) {
  short v1315[] = { UINT8_MAX, L'\xffff', [3] = g_f };
  signed char v1319 = (signed char)(__builtin_nanf("")) / (g_st.bu1 = g_st.m_i);
  char v1320 = 'ab';
  uint8_t v1322 = sys_tolower(g_c);
  g_st.bw40 = g_wc | g_u16;
  g_st.m_c &= ('a' % (g_i | 1));
  *g_puc += g_i;
  g_e1 = __builtin_bswap32(g_u);
  --g_st.bu31;
  g_u64 = g_ull % 3;
  g_ld /= (g_st.bu3 &= INT8_MAX);
  take_b((-g_ps->m_f));
  g_ps->m_uc += ((float)(g_ps->m_f));
  uintptr_t v1323 = g_u16;
  int32_t v1324 = g_u;
  ptrdiff_t v1325 = g_len - sizeof(int);
  long v1326 = (long)(g_cd) / rf_uc(g_e1);
  int16_t v1327 = sys_bswap16(g_u);
  g_ps->m_c = g_st.bu1;
  double v1328 = __real__ g_cd;
  int8_t v1329 = sizeof g_buf - g_len;
  uint8_t v1330 = g_len;
  g_st.bu3 = g_st.bu16 / g_st.bu16;
  char v1331 = (char)(-1u) - (g_u16 >= CHAR_MAX);
  uint8_t v1332 = sys_tolower(g_c);
  if (g_f <= UINT64_MAX) g_i++;
  *g_ps16 -= ((g_sz == 63) << g_c16);
  double v1335 = 2.0i;
  g_u64 = g_us / 10;
  g_i16 = __builtin_expect(g_l, 0);
  short v1336 = (short)(!(g_st.m_u)) * (g_i == g_ps->bu16);
  int16_t v1337 = g_u32;
  unsigned char v1338 = -1;
  int v1339 = g_i;
  g_sa[g_i].m_uc ^= g_c;
  g_sz = g_u16 << 63;
  --g_st.bu16;
  float v1341 = ((float)(g_d));
  { ptrdiff_t i = 0; do { g_buf[i] = i; } while (++i < g_sz); }
  g_d = g_i;
  g_st.m_u = ((g_ps->m_c != *g_pu) + 1);
  g_eneg /= (g_st.m_s ^ g_l);
  struct Pair v1347 = { g_ps->m_d, { __builtin_expect(g_ps->in.arr[1], 0) } };
  g_wc = g_st.bw40 - g_wc;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] - g_uc;
  ssize_t v1351 = g_sz - 1;
  unsigned long v1353 = INT_MIN;
  g_ps->m_c &= (g_st.bw40 | g_ps->m_c);
  long v1354 = -sizeof(int);
  unsigned long v1355 = g_c ? (1 ? ((g_u > 3) ? g_s : g_uc) : -129) : (g_c ? g_i : (g_l < 0 ? 1u : 1u));
  int8_t v1356 = SYS_HTONS(g_u);
  size_t v1357 = g_c == EOF;
  for (ssize_t i = sizeof g_buf; i > 0; --i) g_len = i + 1;
  char32_t v1358 = g_b ? (1 ? (0 ? g_u32 : g_c16) : g_ull) : (0 ? -1 : (1 ? g_f : UINT_MAX));
  int v1359 = (int)(0.5) * (g_s == g_pp->in.v);
  unsigned char v1361 = g_f + 0.5f;
  return;
}
__attribute__((unused)) static char v1373_fn(unsigned char x) { return 1.5; }
__attribute__((unused)) static unsigned char v1374_fn(float x) { return x ? 255 : 256; }
__attribute__((unused)) static size_t v1387_fn(double x) { return x & 0xff; }
__attribute__((unused)) static enum Neg v1389_fn(unsigned x) { return x - '0'; }
__attribute__((unused)) static int8_t v1397_fn(float x) { if (x) return x; return 0; }
__attribute__((unused)) static _Bool v1406_fn(int x) { return x & 0xff; }
__attribute__((unused)) static int8_t v1409_fn(float x) { return -1; }
void fn_21(void) {
  { int i = 0; do { g_us = i << 1; } while (++i < g_len); }
  float v1362 = SYS_MIN(g_uc, 300);
  g_u = ((g_puc[g_i] & g_st.m_uc) > ~(g_st.m_s)) & ((g_buf[g_sz] - g_u16) != g_sa[1].bu8);
  unsigned v1364 = g_f + 0.5f;
  unsigned char v1366 = g_f + 0.5f;
  signed char v1367 = (signed char)(g_ld) * g_u64;
  int v1368 = offsetof(struct St, m_sz);
  float v1369 = g_i;
  unsigned v1371 = g_d * 100;
  g_ps->cbv(__builtin_fabs(0x1.fffffep127));
  int v1372 = (char *)g_ps - (char *)g_sa;
  { long i = g_u; while (i--) g_f += i; }
  uint8_t v1375 = SYS_HTONS(g_i);
  intptr_t v1376 = g_i % 256;
  g_u16 = g_sc >> g_i8;
  size_t v1378 = g_eneg * 2;
  g_us = ((g_st.m_us += g_ps->m_u) > (g_st.m_us <<= g_ll)) | (sys_tolower(g_c) != 0xff);
  if (g_d == 1e10) g_i++;
  unsigned v1381 = sizeof(int) * 100;
  _Bool v1382 = g_f;
  ssize_t v1383 = CHAR_MAX;
  g_ps->m_f = g_d * 2;
  wchar_t v1386 = g_i64;
  g_st.bs1 /= ((g_i32 == INT_MAX) - 2);
  knr_def(((float)(g_u16)));
  g_i = ((g_st.bu3 >> g_st.bu3) >= (g_ps->m_c + (1 << 8))) & (g_wstr[g_i] != __builtin_popcount(g_st.bu8));
  int8_t v1388 = g_sz * 2;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  for (short i = 0; i < sizeof g_buf; i++) g_arr[i % 10] = g_sz - i;
  g_u16 = g_st.bs5 | 1;
  g_d = g_i;
  g_ull = __builtin_ctzll(g_ull | 1);
  g_b = g_st.bs1 % g_st.bu16;
  g_ps->m_i = sys_fabsf(g_d);
  g_st.m_c = g_ps->in.arr[1];
  g_st.bu16++;
  signed char v1392 = SYS_MAX(g_i, 255);
  for (ptrdiff_t i = 0; i < g_i; i++) g_sz = i;
  float v1393 = INT_MAX;
  _Bool v1394 = SYS_HI(g_u);
  int16_t v1395 = sizeof(struct Big) * 1000;
  uint32_t v1396 = g_u % 256;
  g_st.bs12 = g_u16 >> g_sc;
  char v1399 = (4294967295.0 - g_ps->m_f);
  g_st.m_s = (g_st.bu31--);
  g_d = g_sz;
  for (unsigned i = g_u; i > 0; --i) g_len = i + 1;
  char v1402 = SYS_MAX(g_i, 255);
  short v1404 = g_f;
  ssize_t v1405 = (ssize_t)(g_uc) / (g_ps->in.arr[g_uc] == g_st.m_us);
  if (g_f > g_i) g_i++;
  g_pd *= g_u16;
  g_ps->m_c = (g_st.m_sz ^ PTRDIFF_MAX);
  return;
}
__attribute__((unused)) static float v1411_fn(float x) { return (x > 0) ? x : -x; }
void fn_22(void) {
  for (short i = sizeof g_buf - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  signed char v1410 = sys_lo8(g_i);
  unsigned v1412 = g_pend - g_p1;
  g_i8 = ((-1 >> 1) <= (UINT16_MAX == +(g_b))) * (g_c32 >= (g_ps->cb(offsetof(struct Big, tail)) | __builtin_constant_p(sizeof(int))));
  uint64_t v1413 = g_i8;
  char16_t v1414 = g_sz;
  for (unsigned char i = 0; i < sizeof g_buf; i++) g_us = i << 1;
  g_i = g_f;
  g_i8 = __builtin_bswap16(g_us);
  { long i = g_us; while (i--) g_len = i + 1; }
  wchar_t v1417 = g_wc + 1;
  enum Neg v1418 = g_i % 256;
  int16_t v1419 = sizeof g_buf - g_len;
  wchar_t v1420 = g_c16;
  ptrdiff_t v1421 = g_sz / 2;
  g_us ^= (((char16_t)(g_ps->in.arr[g_uc])) / 256);
  g_sa[g_i].m_uc ^= 0xff;
  unsigned long long v1422 = UINT8_C(300);
  g_st.m_i = ((float)((g_i16 ? (g_pd ? g_sa[g_i].m_uc : g_i32) : (32768 ? g_u32 : g_wc))));
  unsigned char v1423 = sys_tolower(g_c);
  float v1424 = (1u << 31);
  float v1426 = ((g_us ^ *g_pi) ? __real__ g_cd : (UINT8_C(255) ? (g_st.bw40 ? g_st.bw40 : *g_ps16) : (g_st.m_u ? 0 : 1)));
  ssize_t v1428 = g_sz;
  enum E1 v1429 = (enum E1)(__builtin_sqrtf(g_cd)) * g_ull;
  char16_t v1430 = (g_u16 >> 8);
  unsigned char v1431 = U'\x10ffff';
  int v1432 = offsetof(struct Big, tail);
  int v1433 = (int)((-(-2147483648.0))) / ((float)(g_st.bu8));
  char v1434 = g_c == EOF;
  g_sa[2].m_s %= (g_u += 8);
  g_puc[g_i] = ({ 1ULL; });
  *g_ps16 <<= ((g_i32 <= ((g_eneg != g_st.m_uc) | g_ssz)) | g_c);
  int8_t v1435 = g_u64;
  int32_t v1436 = (g_u32 & 0xffff);
  enum Neg v1437 = g_len - sizeof(int);
  unsigned v1438 = sys_tolower(g_c);
  size_t v1440 = g_eneg;
  for (int i = 10 - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  { long i = 0; do { g_c = g_str[i]; } while (++i < sizeof g_buf); }
  g_c16 = g_b << g_st.bu3;
  int32_t v1441 = g_len;
  g_eneg = __builtin_bswap64(g_ull);
  g_st.bs5 = g_st.bu31 / 0xff;
  g_pd = (g_st.m_c < ("abc"[0])) ^ (__builtin_clrsb(((E1_A == 1L) - g_u8)) >= ((g_l >= g_sc) % sizeof(int)));
  g_e1 >>= (({ g_ps->m_uc; }) > (NEG_A + (1 << 8)));
  g_i = 1e10;
  g_st.bu8 |= ((g_buf[g_i] = *g_pi) / g_sz);
  g_ps->m_u /= 0.1;
  unsigned long v1444 = (unsigned long)(2147483647.0) * (((g_c >= 15) * 256) < g_wc);
  g_st.m_us = g_st.bs5 >> g_c;
  struct Pair v1447 = { SYS_HI('a'), { g_e1 } };
  double v1450 = g_i;
  g_st.m_c = (g_st.bu3 >> 7);
  short v1451 = g_l < 0 ? (g_b ? (g_sz ? 0 : g_i) : g_l) : (g_l < 0 ? g_ul : (g_i ? -129 : g_ull));
  short v1452 = L'\xff';
  { long i = 0; do { g_c = g_str[i]; } while (++i < g_ps->m_sz); }
  (*g_fp_v)(((CHAR_BIT ^ 8) ^ g_ps->m_u));
  int16_t v1453 = EOF;
  g_buf[g_i] = ((g_f / g_st.m_u) / (g_d + 0x1p63));
  return;
}
__attribute__((unused)) static uint16_t v1481_fn(unsigned x) { return x * 2; }
__attribute__((unused)) static int8_t v1486_fn(float x) { return x; }
__attribute__((unused)) static short v1492_fn(size_t x) { return 300; }
unsigned char fn_23(void) {
  g_i = 1e10;
  g_st.m_us = g_st.bu8 | g_st.bs5;
  int64_t v1456 = g_l < 0 ? (g_b ? (g_l < 0 ? 255 : 300) : g_u) : (g_c ? g_sc : (g_sz ? -1 : g_c16));
  char v1457 = UINT16_MAX;
  g_eneg = g_sc << 64;
  *g_ps16 -= (g_pp->in.v ^ g_st.bs12);
  wchar_t v1458 = g_u64;
  *g_pu = (HUGE_VALF * g_c32);
  g_ps->bs5 = g_ps->m_f;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  short v1459 = sizeof(int) * 100;
  *g_puc += 1;
  g_u = g_s / 3;
  unsigned short v1460 = PTRDIFF_MIN;
  g_ps->bs5 >>= __builtin_popcount(L'\xffff');
  wchar_t v1461 = g_i % 256;
  long v1462 = (g_p1 - g_p2) / 2;
  int16_t v1463 = INT_MAX;
  g_b++;
  uint16_t v1465 = WCHAR_MAX;
  enum Neg v1466 = (enum Neg)((UINT64_MAX + g_us)) / (--g_wc);
  take_u(g_ps->m_f);
  ptrdiff_t v1467 = (char *)g_ps - (char *)g_sa;
  enum E1 v1468 = -g_sz;
  if (g_ps->m_f == 2147483647) g_i++;
  unsigned char v1471 = EOF;
  int v1472 = g_cf * g_d;
  int v1474[] = { ((char32_t)(g_sa[g_i].m_uc)), 200, [3] = 1e40f };
  g_ps->m_f = g_u;
  g_st.bs12 = g_u8 / 8;
  int v1480 = (_Complex float)1.5;
  g_st.m_c = (g_ps->bu16 & g_st.m_uc);
  g_ps->m_i = (g_st.bu1++);
  g_i32 = (g_pp->in.v >= 255u) - ((g_st.bu1 / 10) == (g_sa[2].m_s >> 32));
  long v1482 = offsetof(struct St, m_sz);
  float v1483 = (g_ps->in.arr[-1 + g_i] >> 64);
  { ssize_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_l); }
  g_u = ((sizeof(g_arr) / sizeof(g_arr[0]) | g_s) >= ((*g_ps16 < -128) + 255)) << (({ char16_t t_ = g_st.bu8; t_; }) <= g_i);
  g_ps->m_uc <<= ("abc"[g_i]);
  g_st.m_i = 3.5e38;
  g_ps->m_c = __builtin_expect(g_b, 0);
  int v1485 = g_i + sizeof(int);
  g_b = g_u8 & g_i8;
  if (g_f <= INT_MAX) g_i++;
  { unsigned i = g_l; while (i--) g_s = i * 2; }
  g_ps->bu3 = SYS_NUL;
  g_st.m_uc = g_u16 / 2;
  uint16_t v1489 = SYS_HI(g_u);
  g_b = g_s--;
  _Bool v1490 = sys_strlen(g_str);
  unsigned char v1491 = '\0';
  g_c16 = g_u16 * g_st.bu16;
  g_st.bs5 = g_st.bu31 * g_i8;
  for (ssize_t i = sizeof g_buf - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  g_st.m_uc *= (g_f - g_ld);
  signed char v1493 = 'x';
  short v1494 = '\377';
  return 0;
}
__attribute__((unused)) static size_t v1495_fn(int64_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static int8_t v1506_fn(size_t x) { return x >> 8; }
__attribute__((unused)) static int v1519_fn(unsigned char x) { return x + 1; }
__attribute__((unused)) static short v1522_fn(char x) { return x + 1; }
__attribute__((unused)) static int v1524_fn(unsigned x) { return 300; }
unsigned char fn_24(void) {
  { ssize_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_u); }
  g_st.bu1 = g_uc % g_b;
  g_u = ({ enum Neg t_ = ((g_st.m_c ? (g_sz ? INT8_MIN : UINT16_MAX) : (0xfff ? NEG_A : *g_pi)) ? (__builtin_clz(0x7fffffff | 1) ? (INT8_MAX << 1) : ({ int t_ = '\xff'; t_ + 1; })) : ((g_st.bs1--) ? (7 % 256) : (g_pi - g_arr))); t_ * 2; });
  g_i = g_st.m_i++;
  enum E1 v1496 = (g_u > 3) ? (1 ? (0 ? 255 : g_ull) : 1u) : (g_l < 0 ? g_i16 : (g_i ? g_f : g_b));
  ptrdiff_t v1497 = sys_getc();
  unsigned char v1498 = "x";
  ssize_t v1499 = CHAR_MAX;
  g_ps->m_uc = 0.1L;
  long double v1500 = (((g_c32 == CHAR_BIT) * 3) ? ((g_buf[g_i] < g_ps->in.arr[-1 + g_i]) ? ('\0' / sizeof(int)) : (USHRT_MAX / g_i)) : ((g_u16 + g_ps->in.arr[-1 + g_i]) ? (300 / -4) : (g_st.bs1 % 2)));
  _Bool v1503 = (g_cf + 1.0);
  enum Neg v1504 = (enum Neg)((((g_st.m_us < 0x7f) - 3) >> 0)) * (g_wc << g_st.bu3);
  g_sa[g_i].m_uc *= (g_i8 / -4);
  int v1505 = (int)((-2147483648.0)) + g_st.bu16;
  g_ps->m_u = INT_MAX;
  int16_t v1507 = g_c == EOF;
  float v1508 = ((int8_t)(*g_puc));
  g_st.m_us = (((long double)(g_pi[-1])) + g_ld);
  for (uint8_t i = 0; i < 10; i++) g_u = i;
  g_st.bu3 -= (g_st.m_sz += (g_c32 << 4));
  short v1511 = g_f + 0.5f;
  { size_t i = g_len; while (i--) g_i += i; }
  g_us = g_c - 255;
  g_b = __builtin_strlen(g_str);
  uint8_t v1512 = true;
  g_uc = g_b ? 255 : 256;
  if (g_d >= 0x7fffffff) g_i++;
  long v1516 = INT8_MIN;
  g_i8 = g_wc ^ g_wc;
  unsigned short v1517 = CHAR_MAX;
  uint8_t v1518 = (uint8_t)(+(__builtin_clrsb(g_st.m_i))) - __builtin_popcount((g_u32 & g_st.m_u));
  g_st.bu31 |= ((('\0' > 0x7f) - 1) - (g_c16 - g_wc));
  g_st.m_us = g_c16 * g_c16;
  g_st.m_c = (((g_wc &= g_u32) > ({ g_wc; })) + 255);
  g_pd = g_i32 / 0x10000;
  char16_t v1520 = g_c16;
  short v1521 = sizeof(int) * 100;
  g_u16 = (g_ll < (-(g_st.m_uc) - (65535 + ~0u))) | ((g_ps->m_u <<= (g_st.m_uc ? (g_wc ? g_ps->m_s : g_u) : (g_ps->m_u ? USHRT_MAX : g_u16))) < INT8_MIN);
  g_us = ({ char16_t t_ = INFINITY; t_ + 1; });
  char16_t v1523 = (g_u64 >> 32);
  g_st.bs12 = g_st.bw40 >> -1;
  for (int i = g_us; i > 0; --i) g_c = g_str[i];
  g_s = ({ enum Neg t_ = (g_cd * 2); t_; });
  { uint32_t i = 0; do { g_arr[i % 10] = g_sz - i; } while (++i < sizeof g_buf); }
  g_i16 = g_u8 | 2;
  char16_t v1525 = g_wc;
  int8_t v1526 = (g_u > 3) ? (0 ? (g_i ? g_u64 : g_u) : g_u8) : (g_i ? -1 : (g_sz ? g_ull : 255));
  long long v1527 = SYS_HTONS(g_i);
  unsigned short v1528 = (unsigned short)(((double)(g_f))) / g_pi[-1];
  for (size_t i = sizeof g_buf - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  int64_t v1529 = (int64_t)(g_ps->in.arr[-1 + g_i]) + g_st.m_us;
  g_u8 = g_sc >> 16;
  for (uint32_t i = g_u; i > 0; --i) g_i += i;
  g_ld -= (g_us--);
  g_ps->m_i ^= ((__builtin_parity(0x7fffffff) <= rf_uc(g_wc)) + g_wc);
  return 0;
}
__attribute__((unused)) static uint16_t v1539_fn(size_t x) { return x; }
__attribute__((unused)) static int v1546_fn(int64_t x) { return x ? 255 : 256; }
__attribute__((unused)) static size_t v1556_fn(int x) { return x * 2; }
__attribute__((unused)) static enum Neg v1557_fn(int64_t x) { return (x > 0) ? x : -x; }
int fn_25(void) {
  g_ps->bu3 = ((g_buf[g_i] % -4) << g_uc);
  g_i = 3.0;
  unsigned short v1532 = SYS_ABS(-300);
  g_ld -= ({ __builtin_ctzll(g_sc | 1); });
  size_t v1533 = g_l;
  unsigned v1535 = g_e1;
  for (uint8_t i = g_us; i > 0; --i) g_c = g_str[i];
  g_st.m_c = 16;
  ssize_t v1536 = SYS_NUL;
  if (g_ps->m_f <= 0) g_i++;
  g_eneg = g_e1;
  g_ps->m_f = g_d * 2;
  *g_pi = ((((char16_t)(LLONG_MIN)) == g_i8) - 8);
  if (g_d < g_i) g_i++;
  g_f *= ((*g_pi ^ sizeof(g_arr) / sizeof(g_arr[0])) | g_ps->m_s);
  short v1548 = POS_C;
  { uint8_t i = 0; do { g_sz = i; } while (++i < g_sz); }
  g_uc = g_c16 << g_uc;
  unsigned long v1549 = sys_getc();
  g_ull = g_i16 / -2;
  uint8_t v1550 = sizeof g_buf - g_len;
  int v1551 = (g_p1 - g_p2) / 2;
  g_st.m_l <<= 32768;
  short v1552 = PTRDIFF_MIN;
  g_c32 = ({ int8_t t_ = ((UINT32_MAX ? 1.0f : g_ps->m_d) / ((0x7fffffff > g_st.m_uc) << 2)); t_; });
  g_ul = __builtin_isnan(g_d);
  *g_ps16 = ((g_ps->bu16 <= (g_ps->m_i ? (15 ? g_eneg : g_ps->bs5) : (g_pp->in.v ? g_ull : g_sc))) * 1);
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] | g_i;
  long long v1553 = EOF;
  g_ps->m_i = g_ps->bs5;
  size_t v1554 = (size_t)((({ ~0u; }) * __builtin_bswap32(g_eneg))) / ((128 << 7) << 0);
  g_st.m_uc = g_uc ^ g_wc;
  for (int i = 10 - 1; i >= 0; i--) { g_s = i * 2; if (g_b) break; }
  int32_t v1555 = g_u % 256;
  enum Neg v1558 = (enum Neg)(((int)((++g_st.bu3)))) + (g_st.bs12++);
  g_uc = ++g_ps->m_i;
  float v1559 = g_cd * 2;
  int v1560 = g_p1 - g_p2;
  g_f = g_ld;
  g_ps->bu16 = (g_st.m_l |= (1 << 15));
  unsigned v1563 = sys_tolower(g_c);
  *g_pu %= (++g_st.bu16);
  g_sa[g_i].m_uc ^= 0x100;
  enum E1 v1564 = (enum E1)((++g_c16)) - g_ps->m_sz;
  size_t v1565 = 0 ? (g_sz ? (0 ? g_us : g_u16) : g_eneg) : (g_i ? 1u : ((g_u > 3) ? g_e1 : g_u16));
  wchar_t v1566 = 'z' - 'a';
  int32_t v1567 = sys_bswap16(g_u);
  char16_t v1568 = WCHAR_MIN;
  uint16_t v1570[] = { ((int32_t)((*g_ps16 - offsetof(struct Big, tail)))), 1u, [3] = (SHRT_MAX | !(g_c32)) };
  g_eneg = __builtin_bswap32(g_u);
  enum E1 v1574 = g_u;
  g_i16 = g_b - 7;
  unsigned v1576 = offsetof(struct Big, tail);
  int v1577 = UINT_MAX;
  int v1578 = g_pend - g_p1;
  g_ssz %= ((UINT64_MAX - '\x80') - UINT32_MAX);
  return 0;
}
__attribute__((unused)) static int v1582_fn(char x) { return 300; }
__attribute__((unused)) static _Bool v1583_fn(int x) { return x % 10; }
__attribute__((unused)) static short v1597_fn(float x) { return x % 10; }
__attribute__((unused)) static int v1612_fn(unsigned char x) { return x; }
__attribute__((unused)) static char v1621_fn(unsigned x) { return x * 2; }
__attribute__((unused)) static char v1622_fn(size_t x) { return x >> 8; }
void fn_26(void) {
  g_st.m_i = g_u8 & g_c;
  int v1580 = g_ld;
  long long v1581 = (long long)((1e10 / __builtin_bswap64(g_us))) / __imag__ g_cf;
  (*g_fp_v)(-(g_c32));
  g_sa[1].bu8 = ((((_Bool)(UCHAR_MAX)) ? ((g_puc[g_i] * 32767) ? g_u64 : (sizeof(int) << 1)) : (U'\x10000' ? (g_sa[2].m_s << -1) : g_ll)) ? (INT16_MIN ? -(16) : g_st.m_us) : (INT_MAX ? ({ (g_st.m_i < 0xffff); }) : ((g_c32 + CHAR_MAX) | (sizeof(g_arr) / sizeof(g_arr[0]) ? (L'\xffff' ? g_i16 : INT16_MIN) : (300 ? UINT64_MAX : g_st.m_l)))));
  *g_puc += 256;
  unsigned long v1584 = CHAR_MAX;
  int v1585 = sys_strlen(g_str);
  for (unsigned char i = 0; i < 10; i++) g_c = g_str[i];
  for (size_t i = g_l; i > 0; --i) g_sz = i;
  g_eneg = -1;
  g_ps->in.arr[-1 + g_i] /= ((0 | (g_buf[g_i] >> 31)) != (UCHAR_MAX ^ g_u));
  ssize_t v1588 = g_b ? (g_i ? (1 ? g_ul : UINT_MAX) : g_uc) : ((g_u > 3) ? g_c32 : (0 ? g_uc : g_ull));
  if (g_ps->m_f != INT_MAX) g_i++;
  g_ld *= (sys_bswap16(g_ps->cb(g_ssz)) >> g_i);
  int32_t v1591 = sys_getc();
  int8_t v1592 = SYS_NUL;
  int8_t v1593 = g_c == EOF;
  int16_t v1594 = SYS_HTONS(g_i);
  for (ssize_t i = g_ps->m_sz - 1; i >= 0; i--) { g_sz = i; if (g_b) break; }
  g_u = g_u64 % 2;
  { long i = 0; do { g_uc = i; } while (++i < sizeof g_buf); }
  g_u64 = ((((g_ps->bu3 < g_sa[g_sz].m_i) * g_l) & (g_ps->bu16 - 0xffffffff)) != (--g_s)) | (SHRT_MAX != g_u32);
  g_sc = g_c16 >> 64;
  ptrdiff_t v1595 = SYS_MIN(g_uc, 300);
  unsigned short v1596 = (unsigned short)(({ char32_t t_ = (g_ps->m_s & (UINT64_MAX > INT64_C(1))); t_; })) * (__builtin_labs((UINT16_MAX ^ g_u64)) <= (((NEG_A > g_wc) * 3) / g_sz));
  g_i64 = ({ char32_t t_ = g_sa[1].bu8; t_ * 2; });
  g_u32 = g_eneg / 7u;
  enum E1 v1598 = (enum E1)(sys_fabsf(g_ps->m_f)) * (--g_c16);
  *g_puc += 256;
  int v1599 = g_c32;
  for (uint8_t i = g_i; i > 0; --i) g_uc = i;
  g_f *= ((_Bool)(g_u8));
  g_st.m_i = g_u16 << 4;
  g_i = g_eneg * E1_A;
  for (ptrdiff_t i = 10 - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  short v1603[] = { (g_i &= (g_pi[-1] <<= g_pd)), L'\xffff', [3] = (g_ps->m_d / (32 <= (g_ps->in.arr[g_uc] / (g_i | 1)))) };
  size_t v1607 = g_len - sizeof(int);
  for (long i = 0; i < g_i; i++) g_buf[i] = i;
  for (ssize_t i = g_l; i > 0; --i) g_u = i;
  unsigned v1608 = offsetof(struct Big, tail);
  g_i16 = ({ char32_t t_ = g_st.bu3; t_ + 1; });
  if (g_f > g_i) g_i++;
  unsigned long v1611 = (unsigned long)((g_pi[-1] / 0x1000000)) / __builtin_sqrtf(__builtin_floor(((double)(g_u))));
  for (short i = g_i - 1; i >= 0; i--) { g_u = i; if (g_b) break; }
  for (unsigned char i = g_u - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  for (short i = 0; i < g_ps->m_sz; i++) g_ps->in.arr[i & 3] = i;
  g_eneg = E1_A;
  float v1615 = SYS_MAX(g_i, 255);
  struct St *v1620 = &(struct St){ .m_s = ((__builtin_nanf("") * (255u ? (INT8_MAX ? g_i8 : 0xffffffffffffffff) : (g_ps->m_i ? g_i16 : 0xffffffff))) + 2147483647.0), .bs5 = (g_sz ? ((((_Bool)(8)) ^ g_st.m_i) ? ((++g_st.bu3) ? ((g_sa[g_i].m_uc == offsetof(struct St, m_l)) ? sizeof(g_arr) - g_sz : sys_lo8(g_b)) : (~0 ? (g_u32 ^ NEG_A) : (1 << 7))) : g_fp_uc((g_c * 255u))) : (((g_sc != g_i) ? ((g_p1 - g_p2) ? false : (g_i16 |= g_u32)) : ((INT64_C(1) - g_st.m_l) ? (g_u16 - g_ps->bu3) : 65535)) ? (0xff ? (g_st.bs1 ? (-129 >> 8) : __builtin_ffsll(g_i16)) : (16 ? ((g_ps->m_s < g_us) + g_ll) : (g_pd % 10))) : ((g_wc <= g_st.bw40) ^ (g_st.bw40 >> 63)))) };
  if (g_ps->m_f >= g_i) g_i++;
  g_pd /= 0xff;
  g_ps->m_i = (((g_sc--) >> g_uc) & (g_i8 / g_sz));
  float v1625 = (1 << 15);
  return;
}
__attribute__((unused)) static int v1628_fn(int64_t x) { return 300; }
__attribute__((unused)) static long long v1636_fn(char x) { return x - '0'; }
__attribute__((unused)) static unsigned char v1637_fn(char x) { return x & 0xff; }
__attribute__((unused)) static int8_t v1640_fn(size_t x) { return 1.5; }
__attribute__((unused)) static int8_t v1656_fn(long x) { return 300; }
__attribute__((unused)) static long long v1657_fn(double x) { return x ? 255 : 256; }
__attribute__((unused)) static int8_t v1660_fn(size_t x) { return x ? 255 : 256; }
void fn_27(void) {
  _Bool v1627 = -1;
  if (g_f != INT_MAX) g_i++;
  wchar_t v1631 = u'\xff';
  g_i8 = ((65536 << 3) < (g_ssz / 0x1000000)) - (~(g_ps->in.arr[1]) <= ~(g_sa[g_i].m_uc));
  g_ul = ({ intptr_t t_ = 0; t_; });
  g_sa[g_i].m_uc ^= 0xff;
  g_st.bs1 &= ((g_ps->m_sz > g_eneg) << 3);
  g_f = g_i;
  g_st.m_sz = (0x1p63 + 1.0L);
  unsigned long long v1634 = true;
  g_st.m_sz = (1e40 + ~0);
  ssize_t v1635 = (g_p1 - g_p2);
  *g_pi = __builtin_constant_p(1u);
  unsigned long long v1638 = SYS_MAX(g_i, 255);
  g_ps->bu16 = (g_st.bs5 <<= INT_MIN);
  long long v1639 = (long long)(!(65535)) * ((255 & -1) * (1ULL << 40));
  double v1641 = 3.4e38;
  g_ps->bu16 |= 1u << 15;
  g_i = g_eneg + g_e1;
  int v1646 = g_f + 0.5f;
  unsigned long v1647 = sys_lo8(g_i);
  g_ps->m_f = g_sz;
  uint8_t v1650 = SYS_MAX(g_i, 255);
  uint8_t v1651 = (uint8_t)(__builtin_inff()) - (g_st.m_u ^ g_sc);
  uintptr_t v1652 = g_c ? (g_sz ? (g_l < 0 ? g_c16 : g_ull) : g_ull) : (g_i ? g_sc : (1 ? 300 : g_u8));
  int v1653 = &g_buf[8] - &g_buf[0];
  for (ptrdiff_t i = 0; i < g_u; i++) g_ps->in.arr[i & 3] = i;
  vari(0, g_c, g_s, g_f, g_b, g_uc);
  short v1654 = g_i ? (g_b ? (g_l < 0 ? g_us : g_u16) : g_i64) : (g_i ? g_i32 : (g_i ? g_ll : g_ll));
  uint8_t v1655 = SYS_ABS(-300);
  if (g_ps->m_f != g_i) g_i++;
  g_st.m_c = 15;
  g_buf[g_i] = __builtin_fabs(1.0f);
  g_st.m_l = ((float)(UINT64_C(0xffffffffff)));
  { uint8_t i = sizeof g_buf; while (i--) g_c = g_str[i]; }
  uint32_t v1661 = g_sz - 1;
  g_st.m_c = INT64_MIN;
  for (unsigned char i = g_sz; i > 0; --i) g_len = i + 1;
  char v1662 = SYS_ABS(g_i);
  g_u64 = ((SIZE_MAX >> 31) != (g_u16 & g_st.m_i)) << (g_str[g_sz] != (g_ps->bs5 += sizeof g_buf));
  char v1663 = -1;
  struct Pair v1666 = { _Alignof(long double), { (g_b ? (sizeof(int) ? g_pi[-1] : g_c32) : (u'x' ? g_st.m_u : 2)) } };
  uintptr_t v1669 = (uintptr_t)('\0') * (++g_st.bu16);
  g_st.bu1 ^= ((g_sa[2].m_s != g_ul) * g_u64);
  unsigned char v1670 = 'ab';
  g_i = INFINITY;
  int16_t v1673 = g_i % 10;
  { long i = sys_strlen(g_str); while (i--) g_f += i; }
  g_ps->bs5 <<= (g_st.bu8 + 255u);
  g_i = g_b++;
  long v1674 = (g_u > 3) ? (g_sz ? (0 ? g_sz : g_sz) : g_e1) : ((g_u > 3) ? g_u8 : (1 ? g_f : g_ull));
  g_b++;
  short v1676 = L'\xff';
  return;
}
__attribute__((unused)) static _Bool v1682_fn(unsigned x) { return x - '0'; }
__attribute__((unused)) static int8_t v1695_fn(unsigned char x) { return x * 2; }
__attribute__((unused)) static short v1699_fn(char x) { return x % 10; }
__attribute__((unused)) static int8_t v1707_fn(size_t x) { return (x > 0) ? x : -x; }
void fn_28(void) {
  g_st.bu16 = g_c16 & g_s;
  g_i = g_f;
  long long v1679 = WCHAR_MAX;
  g_st.m_sz = g_u16;
  uint8_t v1680 = offsetof(struct St, m_sz);
  long long v1681 = true;
  int16_t v1683 = PTRDIFF_MIN;
  g_i |= ({ g_pi[-1]; });
  g_sc = g_i64 << 16;
  { uint8_t i = 10; while (i--) g_len = i + 1; }
  g_ull = g_e1 % (g_u | 1);
  g_l = ({ int32_t t_ = ((unsigned short)(({ int8_t t_ = 100; t_; }))); t_ * 2; });
  g_c32 = __builtin_ctzll(g_ull | 1);
  for (ptrdiff_t i = sizeof g_buf - 1; i >= 0; i--) { g_f += i; if (g_b) break; }
  uint16_t v1684 = sizeof g_buf - g_len;
  g_d = g_u;
  g_i32 = g_u64 >> 15;
  long double v1687 = INT64_MIN;
  int v1689 = (int)sizeof(struct Big);
  uint32_t v1690 = g_pi - g_arr;
  unsigned long v1691 = (unsigned long)(32767) - (g_u &= +(256));
  short v1692 = g_p2 - g_p1 + 1;
  ptrdiff_t v1693 = (ptrdiff_t)((g_c16 ? (({ g_puc[g_i]; }) ? 0xfff : (g_ll - 65536)) : (((enum E1)(u'x')) ? __builtin_labs(g_ll) : ((unsigned char)(g_st.bu31))))) / __builtin_inff();
  for (unsigned char i = 10; i > 0; --i) g_s = i * 2;
  g_ps->bu3 = ((INT64_MIN <= sizeof(g_arr) / sizeof(g_arr[0])) ? ((g_arr[-1 + 2] << 0) ? (--g_s) : SYS_HI(8)) : ((g_st.m_c / 16) ? (*g_ps16 ? (g_sc ? ~0 : g_st.m_i) : ('\xff' ? g_arr[-1 + 2] : g_buf[g_i])) : (g_st.m_l ? (g_pp->in.v ? USHRT_MAX : g_u8) : (g_st.bu31 ? g_st.bw40 : *g_pu))));
  g_st.bu1 = g_sc << 8;
  g_uc |= ~(INT16_C(-1));
  uint16_t v1694 = g_sz + g_i;
  g_buf[g_i] *= (((g_st.bu8 >= g_uc) + 1) << 8);
  int v1696 = g_p1 - g_p2;
  g_i8 = (((uint8_t)(({ int t_ = g_ps->m_c; t_ + 1; }))) == (((-1 >> 1) ? (g_st.m_c ? g_ps->bu3 : *g_puc) : (g_u ? g_i16 : UINT32_MAX)) | ({ int t_ = g_arr[-1 + 2]; t_ + 1; }))) ^ (E1_A != g_st.m_us);
  g_sa[g_i].m_uc = (1.0L - g_st.bu3);
  g_i64 = g_e1 >> 32;
  double v1697 = 0.0;
  g_pd = g_us >> 31;
  unsigned long long v1700 = SYS_MAX(g_i, 255);
  uintptr_t v1701 = g_sz - 1;
  g_st.m_uc &= sys_lo8(({ int32_t t_ = g_i64; t_; }));
  uint16_t v1702 = UINT8_C(255);
  uint8_t v1703 = '\0';
  { size_t i = 0; do { g_us = i << 1; } while (++i < g_ps->m_sz); }
  g_ps->cbv(4294967296);
  int v1704 = (int)(sys_fabsf(g_f)) / 127;
  *g_ps16 -= (g_st.bs12--);
  for (uint8_t i = sizeof g_buf - 1; i >= 0; i--) { g_buf[i] = i; if (g_b) break; }
  short v1705 = g_wc + 1;
  g_st.m_s = g_st.bu16 | -1;
  ptrdiff_t v1706 = (g_u16 >> 8);
  g_ps->m_uc = 7;
  g_uc = g_b ? 255 : 256;
  char v1709 = INT_MAX;
  uint16_t v1710 = (uint16_t)((({ wchar_t t_ = g_ps->m_uc; t_; }) % 0x1000000)) - g_ps->m_f;
  g_st.m_s = g_st.bu31 - 255;
  g_d = g_i;
  g_ps->in.arr[1] = (-((float)(0)));
  g_i = g_eneg == g_e1;
  return;
}
__attribute__((unused)) static long long v1719_fn(float x) { return 1.5; }
__attribute__((unused)) static int v1736_fn(int64_t x) { return x & 0xff; }
__attribute__((unused)) static _Bool v1739_fn(size_t x) { return SYS_MIN(x, 10); }
__attribute__((unused)) static int v1740_fn(int64_t x) { return x & 0xff; }
__attribute__((unused)) static char v1741_fn(long x) { return 1.5; }
__attribute__((unused)) static short v1746_fn(long x) { return x >> 8; }
void fn_29(void) {
  g_s = g_sc--;
  int v1715 = g_cf * g_d;
  g_b += g_i;
  g_s = g_st.m_i--;
  char v1717 = g_c32;
  _Bool v1718 = g_cd * 2;
  uintptr_t v1720 = (uintptr_t)((g_i > offsetof(struct St, m_l))) + __builtin_popcount(g_arr[-1 + 2]);
  int32_t v1721 = g_sz - 1;
  g_ssz = g_i16 / 7u;
  _Bool v1722 = g_d;
  float v1723 = (g_pp->in.v <= (255 & -1));
  char v1725 = sys_bswap16(g_u);
  g_st.bw40 = g_st.bu16 | g_uc;
  signed char v1726 = SYS_HTONS(g_u);
  g_ps->cbv(("abc"[1]));
  short v1727 = (char *)g_ps - (char *)g_sa;
  g_i = 1e10;
  int32_t v1730 = g_i ? (1 ? (g_l < 0 ? g_sz : g_ul) : g_us) : (g_c ? g_b : (1 ? g_sc : g_u));
  intptr_t v1731 = g_sz * 2;
  g_u8 ^= ((g_ps->in.arr[g_uc] == sizeof g_buf) | 3);
  ptrdiff_t v1732 = (g_u64 & 0xffffffffu);
  if (g_d == 16777217) g_i++;
  short v1735 = 0x10000;
  for (uint8_t i = 0; i < g_i; i++) g_f += i;
  signed char v1737 = UINT8_C(255);
  wchar_t v1738 = g_c32;
  g_ps->bs5 = g_ld;
  g_s |= (g_st.bw40--);
  g_st.m_us = g_u16 + g_s;
  g_i32 = g_i16 % 257;
  g_i8 *= (2147483648.0 - g_f);
  g_ps->cbv((-g_ld));
  g_u16 = __builtin_clz(g_u | 1);
  g_i16 = g_u32 << g_st.bu3;
  ptrdiff_t v1742 = g_i8;
  g_ul = __builtin_object_size(g_buf, 0);
  g_d = g_d * 2;
  g_ps->m_sz = ((enum E1)(PTRDIFF_MAX));
  _Bool v1745 = "x";
  g_i = __builtin_types_compatible_p(int, long);
  g_s = ({ wchar_t t_ = ((double)(200)); t_ + 1; });
  g_i = g_st.bs12++;
  intptr_t v1747 = g_i % 10;
  unsigned long long v1748 = PTRDIFF_MIN;
  g_i = INFINITY;
  float v1751 = -32769;
  g_c16 -= (g_sa[1].bu8 <<= g_sz);
  g_i32 |= __builtin_constant_p((1u << 31));
  if (g_d == 2147483647) g_i++;
  g_ps->m_u = (g_p1 - g_p2);
  int v1755 = (int)sizeof(struct Big);
  uint8_t v1756 = (g_u8 << 8);
  g_i = g_f;
  g_pd = g_us >> 16;
  return;
}
void fn_30(void) {
  g_uc = ++g_st.bs12;
  unsigned v1760 = NEG_A;
  g_e1 = g_i64 >> sizeof(int);
  int8_t v1761 = UINT16_MAX;
  g_u16 = g_i64 / 256;
  g_u = (g_u8 > sys_getc()) | (((g_pi[-1] != (g_ul % 3)) + 2) != (sizeof(g_arr) - g_ul & __builtin_ffsll(g_ps->m_c)));
  g_u16 %= (g_ps->m_c % 3);
  g_ssz = g_c16 % 0x10000;
  g_u64 %= (++g_i16);
  intptr_t v1762 = g_i;
  char v1763 = '\377';
  char v1764 = 'a';
  g_f = g_d;
  g_i8 = g_st.bu31--;
  g_ull = 0xff << 0;
  { short i = g_len; while (i--) g_buf[i] = i; }
  g_st.bs5 = g_uc - g_i8;
  g_d = FLT_MAX;
  g_i = __builtin_choose_expr(1, 300, 2);
  g_b = g_st.bs1 / g_st.bs5;
  struct St *v1773 = &(struct St){ .m_s = __builtin_parity(((-1 >> 1) ^ g_l)), .bs5 = g_ps->m_d };
  g_wc = g_st.bu31 - g_b;
  g_sa[2].m_s <<= ({ '\x80'; });
  unsigned v1775 = g_eneg + 1;
  char v1776 = UINT_MAX;
  if (g_f < UINT64_MAX) g_i++;
  unsigned v1779 = sizeof(struct Big) * 1000;
  g_ps->in.arr[g_uc] /= (g_st.bu3 % (g_i | 1));
  int v1780 = -1;
  short v1781 = g_i ? (0 ? (g_sz ? g_s : g_b) : g_l) : (1 ? g_wc : (g_b ? g_i8 : g_i64));
  g_uc = ++g_st.m_c;
  uint64_t v1782 = g_u16;
  g_st.m_l = __builtin_clrsb((NEG_A != g_eneg));
  char v1783 = UINT8_C(300);
  g_i32 = (1000 != ({ uint32_t t_ = (g_ps->in.arr[-1 + g_i] ? (g_st.bs1 ? UINT16_MAX : EOF) : (g_st.bu16 ? INT8_MAX : g_st.bw40)); t_; })) + (g_st.m_c == ((signed char)(+(0x7f))));
  g_ps->in.arr[g_uc] = UINT8_C(300);
  double v1784 = 2147483647.0;
  double v1786 = 1e308;
  unsigned v1789 = E1_B;
  g_ll = g_i64 << g_uc;
  for (size_t i = 0; i < g_u; i++) g_arr[i % 10] = g_sz - i;
  if (g_f == 16777217) g_i++;
  g_st.bu1 = g_st.bs5 / g_st.bs12;
  _Bool v1792 = g_sz;
  long v1793 = g_l < 0 ? (g_c ? (g_l < 0 ? 300 : g_uc) : g_i32) : (g_sz ? 300 : ((g_u > 3) ? -1 : g_c));
  (*g_fp_v)(__builtin_inff());
  g_c32 = (g_ps->m_sz < ((255 & -1) / -4)) * ((*g_fp_s)(-1u) != g_st.m_us);
  unsigned long v1794 = 0 ? (g_c ? (g_l < 0 ? g_u16 : 1.5) : g_s) : (0 ? g_e1 : (g_sz ? g_i32 : g_u8));
  uint64_t v1796 = ((g_st.m_sz & 4294967296) ? g_ps->m_f : ((g_ull < 64) + 2));
  int16_t v1797 = SYS_HTONS(g_u);
  g_ll = g_c16 % 255;
  char v1798 = 'ab';
  char32_t v1799 = L'a' - 1;
  g_st.bs1 = g_sc << 0xff;
  int v1800 = u'\xff';
  char v1801 = g_b ? (g_i ? (g_b ? g_sz : g_ssz) : g_pd) : (0 ? g_i32 : (g_i ? g_ul : g_c32));
  unsigned char v1802 = SYS_ABS(-300);
  int v1803 = g_pi - g_arr;
  g_st.m_c = g_i8 / 0x7f;
  int v1804 = "abc"[1];
  return;
}
__attribute__((unused)) static uint16_t v1819_fn(unsigned x) { return -1; }
__attribute__((unused)) static unsigned v1829_fn(int x) { return x - '0'; }
short fn_31(void) {
  g_pd = g_i64 % 255;
  g_u &= E1_A;
  g_i8 = ({ unsigned long long t_ = (__builtin_inff() / (INT32_MAX ? INFINITY : g_buf[g_sz])); t_ * 2; });
  { unsigned i = g_len; while (i--) g_i += i; }
  int32_t v1805 = (int32_t)(sizeof(g_arr) - g_st.bu1) + ((int64_t)(__builtin_popcount(UINT64_MAX)));
  char32_t v1806 = sys_strlen(g_str);
  g_i32 = (({ *g_pi; }) == g_sc) | (sizeof(int) < ((enum E1)((g_sc & g_l))));
  g_st.bu8 = g_b ^ g_st.bs5;
  uint16_t v1807 = UINT_MAX;
  double v1808 = E1_A;
  g_u8 = g_c >> 31;
  struct St v1810 = { .m_c = (__builtin_clz(-128 | 1) * ({ ssize_t t_ = g_st.bu16; t_; })), .m_uc = ~(-(g_ps->m_c)), .in = { .arr = { (("abc"[0]) & (g_us / g_sz)), ((g_st.m_i % 256) >> 15) } }, .bu3 = +(__builtin_choose_expr(1, g_i64, 0)) };
  uint32_t v1815 = g_len;
  unsigned long long v1816 = (unsigned long long)(g_u32) - 0.5;
  if (g_f == g_ll) g_i++;
  unsigned long v1820 = sys_lo8(g_i);
  g_ul = g_b * g_i;
  struct Pair v1824 = { (((g_pi - g_arr) != (U'\x10000' ^ offsetof(struct Big, tail))) | g_l), { ((long double)((g_cf + 1.0))) } };
  short v1827 = SYS_ABS(g_i);
  g_b = __builtin_bswap32(g_u);
  g_uc = ++g_st.m_c;
  g_u16 = g_u16--;
  size_t v1828 = (size_t)((g_ll <<= g_ps->in.arr[g_uc])) / (__builtin_bswap16(g_ps->in.arr[-1 + g_i]) ? (1e-50 - g_f) : __builtin_ffsll(g_c32));
  long v1830 = _Alignof(struct Big);
  int64_t v1831 = (int64_t)((g_st.m_s += g_ps->m_u)) - g_us;
  g_c32 = ({ wchar_t t_ = ({ (INT32_MAX ? (g_st.bu8 ? g_st.bw40 : 2) : (offsetof(struct Big, tail) ? UINT64_C(0xffffffffff) : g_ps->m_c)); }); t_ * 2; });
  int v1832 = SYS_MIN(g_uc, 300);
  short v1833 = INT8_MIN;
  *g_puc += g_uc;
  g_eneg = g_ssz >> 31;
  g_e1 = __builtin_bswap16(g_us);
  long v1834 = g_p1 - g_p2;
  g_puc[g_i] = g_ul;
  for (uint8_t i = 0; i < g_l; i++) g_len = i + 1;
  g_sa[g_sz].m_i -= (({ int t_ = g_ps->bu3; t_ + 1; }) != g_puc[g_i]);
  long double v1835 = (-(g_sa[1].bu8 ? g_d : g_f));
  ssize_t v1837 = -g_sz;
  char v1838 = true;
  for (short i = sizeof g_buf - 1; i >= 0; i--) { g_arr[i % 10] = g_sz - i; if (g_b) break; }
  vari(0, __builtin_clrsb((g_st.bs12 = g_ps->in.arr[1])), NEG_A);
  ssize_t v1839 = INT_MIN;
  uint32_t v1840 = (uint32_t)(g_ps->m_i) * (g_sc++);
  if (g_f == g_ll) g_i++;
  wchar_t v1843 = (wchar_t)((32768 | (8 >> 0))) / (g_i32 += g_st.m_i);
  g_sa[2].m_s = (++g_u8);
  ptrdiff_t v1844 = g_i;
  long long v1846 = g_d * 100;
  int v1847 = g_wc;
  ptrdiff_t v1848 = sys_lo8(g_i);
  _Bool v1850 = g_f + 0.5f;
  g_i = g_eneg | g_u;
  long double v1853 = 0.5;
  g_st.m_s = g_st.bs12 / 0xff;
  g_u8 = ((g_st.bu8--) == g_ll) + (({ (1u << 31); }) != ((unsigned long)(__builtin_bswap16(32767))));
  char v1855 = SYS_HTONS(g_u);
  int v1856 = 'x';
  g_eneg = (((g_sa[g_i].m_uc % (g_i | 1)) ? (g_arr[-1 + 2] ? !(1u) : ((g_st.bs12 < CHAR_BIT) + 2)) : ((g_ll ^ offsetof(struct Big, tail)) ? (g_eneg += g_ps->m_i) : (g_ps->bs5 ? (E1_A ? g_sa[1].bu8 : g_wc) : (UINT_MAX ? g_u16 : 'a')))) < (((unsigned char)(g_st.bs1)) / 7)) - ((({ long long t_ = LLONG_MIN; t_; }) + (g_u16 << 1)) > ((wchar_t)((g_wc--))));
  int v1857 = '\0';
  return 0;
}
__attribute__((unused)) static size_t v1869_fn(long x) { return x * 2; }
__attribute__((unused)) static unsigned v1890_fn(int64_t x) { return -1; }
unsigned char fn_32(void) {
  g_ps->bu16 /= __builtin_constant_p((1u << 31));
  enum Neg v1858 = g_u64;
  g_d = g_ll;
  unsigned long long v1861 = g_c == EOF;
  unsigned char v1863 = g_f + 0.5f;
  g_ps->in.arr[1] %= -(0xff);
  g_f = __imag__ g_cf;
  wchar_t v1866 = U'\x10000';
  g_sa[g_sz].m_i = g_ps->in.arr[-1 + g_i];
  g_ps->m_sz /= (g_ps->m_f - g_ps->m_f);
  enum Neg v1867 = -5;
  g_st.m_u = (g_buf[g_i] += g_pp->in.v);
  g_ps->m_f = g_f + 1;
  g_u64 = g_sc % 16;
  g_ps->bu16 |= g_u;
  long long v1872 = EOF;
  for (size_t i = 0; i < g_us; i++) g_f += i;
  if (g_d <= INT_MAX) g_i++;
  g_st.m_uc = g_st.bw40 >> g_st.bs12;
  g_f -= g_st.bs1;
  g_sz = __builtin_expect(g_l, 0);
  g_i = 3.0;
  g_ps->bu16 |= g_u;
  char32_t v1877 = (char32_t)(INT_MIN) / (g_ld / g_ld);
  vari(0, g_u64, (g_ps->in.arr[g_uc] << 64));
  g_uc = ++g_st.bu8;
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] >> 2;
  unsigned char v1878 = (unsigned char)(g_ps->m_u) * 255u;
  unsigned v1879 = (unsigned)(__builtin_floor(g_d)) / g_ps->in.arr[g_uc];
  enum Neg v1880 = (g_u16 >> 8);
  unsigned v1881 = 0 ? (g_c ? (g_sz ? g_sc : g_ul) : 300) : (g_sz ? g_ul : (g_c ? g_c : 0));
  wchar_t v1882 = 0x10000;
  _Complex double v1883 = g_cf;
  _Bool v1884 = "\xff"[0];
  for (long i = sys_strlen(g_str) - 1; i >= 0; i--) { g_us = i << 1; if (g_b) break; }
  g_ps->in.arr[1] >>= -(g_u16);
  char v1886 = g_d * 100;
  g_i8 = ({ uint32_t t_ = ({ int32_t t_ = g_sc; t_; }); t_ * 2; });
  { int i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_ps->m_sz); }
  *g_puc = (HUGE_VALF + 0x1p64);
  if (g_f < UINT64_MAX) g_i++;
  for (short i = g_sz - 1; i >= 0; i--) { g_len = i + 1; if (g_b) break; }
  signed char v1889 = (signed char)((g_u64 >> g_i)) * !(LLONG_MIN);
  g_u8 |= g_st.bu1;
  { uint32_t i = 0; do { g_ps->in.arr[i & 3] = i; } while (++i < g_u); }
  uintptr_t v1891 = g_u;
  { int i = g_u; while (i--) g_f += i; }
  g_c16 = (((signed char)(g_ssz)) > (g_sa[1].bu8 + g_buf[g_i])) & (__builtin_labs(g_st.bu16) != (g_u16--));
  g_puc[g_i] <<= ((*g_puc == INT64_C(1)) + g_u8);
  g_ps->bu16 |= MASK8;
  size_t v1892 = SYS_MIN(g_i, g_sz);
  union Un v1896 = { .f = (g_uc - g_u16) };
  g_s = ({ signed char t_ = (INT32_MAX ? (*g_puc ? g_s : sizeof(struct Big)) : (g_ps->m_s ? sizeof(g_arr) / sizeof(g_arr[0]) : g_i)); t_ + 1; });
  int v1898 = __real__ g_cd;
  char v1899 = INT64_MAX;
  g_c = ((0xffff >= g_i64) == g_st.m_uc) & (g_st.m_l < ((g_b == *g_pi) << 3));
  char32_t v1900 = (char32_t)((g_ld / g_ld)) * !(g_st.bu31);
  g_pi[-1] >>= (*g_pu ^ g_st.m_i);
  return 0;
}
__attribute__((unused)) static size_t v1911_fn(double x) { return (x > 0) ? x : -x; }
unsigned char fn_33(void) {
  char v1901 = g_sz ? (1 ? (g_l < 0 ? g_c32 : g_i8) : g_u32) : (g_b ? g_f : (1 ? -1 : g_c16));
  enum E1 v1902 = (enum E1)(g_ps->m_f) + (!(-(g_i16)) % 3);
  g_u64 = g_wc << 0;
  int8_t v1903 = UINT8_C(255);
  g_pd = ({ unsigned short t_ = (-((double)(((ssize_t)(0x80000000))))); t_ + 1; });
  ssize_t v1904 = (g_u32 >> 16);
  g_eneg = g_i;
  g_st.bu1 -= ((double)(((g_sa[g_sz].m_i &= 15) % 0x1000000)));
  g_i = INFINITY;
  char16_t v1909 = g_c32;
  enum E1 v1910 = g_l;
  float v1912 = INT_MAX;
  g_st.bs12 -= (UINT8_C(255) & *g_puc);
  g_f = g_f * 2.0;
  int16_t v1915 = g_u % 256;
  g_l = g_sz % 16;
  g_st.bu3 = g_sc * g_st.bs12;
  wchar_t v1916 = g_i % 256;
  g_i64 = g_uc / 2;
  g_us = g_b + g_st.bs5;
  wchar_t v1917 = (wchar_t)((1 >> 1)) + (({ int32_t t_ = (g_ps->bu16 <= SCHAR_MIN); t_; }) % 7);
  unsigned v1918 = (unsigned)(sys_fabsf(((float)((-g_ld))))) * ((enum E1)((g_ull >> (g_u & 7))));
  { int i = g_i; while (i--) g_uc = i; }
  for (long i = sizeof g_buf - 1; i >= 0; i--) { g_ps->in.arr[i & 3] = i; if (g_b) break; }
  g_eneg = g_i >> 15;
  for (unsigned i = 0; i < g_ps->m_sz; i++) g_buf[i] = i;
  g_c += ((double)(__builtin_bswap16(g_pd)));
  g_ul = g_c32 >> -1;
  g_i32 ^= g_sa[2].m_s;
  *g_pu = 32767;
  for (short i = g_i - 1; i >= 0; i--) { g_u = i; if (g_b) break; }
  int v1919 = U'\x10ffff';
  int v1920 = __real__ g_cd;
  g_b += 1;
  short v1922 = (g_u > 3) ? ((g_u > 3) ? (g_sz ? g_u : g_i64) : g_wc) : (1 ? g_u8 : (0 ? 255 : g_i64));
  g_sa[2].m_s = (UINT16_MAX == (g_ps->m_u <<= ((_Alignof(long double) <= sizeof(int)) - 3)));
  unsigned long long v1923 = INT64_MAX;
  double v1924 = g_cd * 2;
  unsigned char v1925 = sizeof g_buf - 1;
  int v1926 = '\xff';
  enum Neg v1927 = g_i;
  if (g_f != 16777217) g_i++;
  long v1930 = g_pend - g_p1;
  unsigned long long v1931 = (unsigned long long)((sys_fabsf(sys_fabsf(g_ps->m_d)) / g_d)) / g_ps->m_u;
  g_st.bw40 <<= (((g_u - 4294967296) ? (g_sa[g_sz].m_i ? g_wc : (g_st.bu1 == g_ul)) : ((UINT64_MAX ? (g_u64 ? g_st.bs1 : g_puc[g_i]) : (g_sa[g_sz].m_i ? g_uc : u'x')) ? 0x80000000 : ((g_st.m_c > g_pd) + 1))) | g_pi[-1]);
  float v1932 = 0 ? (0 ? (g_c ? g_ll : g_i32) : 1.5) : (g_l < 0 ? g_ull : (g_c ? g_e1 : 1u));
  long double v1933 = ((double)(({ (g_st.bu31 <= g_i16); })));
  signed char v1935 = UINT8_C(255);
  g_s = g_s >> 0x7f;
  uint64_t v1937 = g_cf;
  g_st.m_l = +(0xff);
  char v1939 = g_f;
  g_st.bu3 = g_c16 | g_sc;
  unsigned char v1940 = SYS_MIN(g_i, g_sz);
  unsigned char v1941 = sizeof(struct Big);
  g_l = g_s % (g_u | 1);
  g_ull = (g_sa[g_sz].m_i != 127) - (g_ps->m_c < (g_sa[g_i].m_uc += (({ int t_ = g_ps->bu16; t_ + 1; }) ? ((g_ps->bu16 >= CHAR_BIT) ? !(256) : __builtin_parity(g_st.bu16)) : (INT32_MAX ? (g_i8 - g_st.bw40) : (200 ^ 0x1ff)))));
  g_st.bu8 = g_u16 << g_st.bu1;
  --g_c16;
  return 0;
}
__attribute__((unused)) static int8_t v1946_fn(float x) { return 1.5; }
__attribute__((unused)) static short v1958_fn(char x) { return x + 1; }
__attribute__((unused)) static _Bool v1960_fn(int x) { return x >> 8; }
__attribute__((unused)) static unsigned char v1961_fn(size_t x) { return 1.5; }
__attribute__((unused)) static float v1974_fn(char x) { return -1; }
unsigned char fn_34(void) {
  g_ssz = g_b - 256;
  g_i = 3.0;
  enum E1 v1945 = (enum E1)(g_st.bu3) - (((0xff ? -INFINITY : 0x1p24) + g_ld) + g_f);
  g_sa[2].m_s = __builtin_labs((((g_st.m_sz ? (g_ll ? g_l : g_st.bw40) : ('\x80' ? sizeof(struct Big) : g_i8)) <= ((g_buf[g_i] != g_st.m_u) * g_u64)) << 8));
  unsigned long v1947 = SYS_HTONS(g_i);
  g_buf[g_sz] = __builtin_choose_expr(1, ((g_puc[g_i] / (g_i | 1)) << 33), 0);
  unsigned char v1949[] = { 0, 2, [3] = __builtin_nanf("") };
  uint64_t v1953 = g_pd;
  char32_t v1954 = g_u % 256;
  char v1955 = u'\xff';
  float v1956 = (((double)((g_cd * 2))) * g_ps->in.arr[g_uc]);
  g_i32 = ((g_ps->bu3 << g_st.bu3) > *g_puc) + (__builtin_parity(L'\xffff') != (g_ps->in.arr[g_uc] += -((&g_buf[8] - &g_buf[1]))));
  g_i8 = ({ intptr_t t_ = (((g_i8++) != (g_p1 - g_p2)) + 8); t_ + 1; });
  g_c16 = g_c ^ g_sc;
  g_ull = ({ size_t t_ = ((-g_ps->m_d) + (g_ps->m_c ^ sizeof(struct Big))); (t_ & 0xff); });
  enum E1 v1959 = g_sz + g_i;
  g_uc = ++g_ps->m_uc;
  g_uc = g_b ? 255 : 256;
  size_t v1963 = g_c ? (g_c ? (0 ? g_sc : 255) : g_sc) : (1 ? g_c16 : (g_i ? 1u : g_us));
  g_c32 = g_sz / g_uc;
  g_i8 = g_b + 256;
  g_l /= !(((g_pp->in.v != 127) ? ((g_st.bu8 - g_buf[g_sz]) ? sys_getc() : ((g_u16 <= INT8_MAX) | 8)) : ((g_st.m_u * 64) ? (g_ps->bu3 += g_eneg) : 65535)));
  uint8_t v1965 = (int)g_sz - g_i;
  char v1966 = (char)((((g_u8 + g_st.bu3) & (g_p1 - g_p2)) ? ((&g_buf[8] - &g_buf[1]) ? (--g_st.bu8) : ((sizeof g_buf == g_st.bu16) ? (((g_buf[g_i] < g_buf[g_sz]) << 8) ? ({ g_b; }) : (UINT32_C(1) % 3)) : ((g_ps->in.arr[-1 + g_i] >> 1) ? (g_ps->bs5 * g_sc) : (g_wc | UINT8_C(300))))) : ((((g_ps->in.arr[1] != UINT64_C(0xffffffffff)) - 255) < g_ps->m_u) ? g_u64 : ((255 / g_uc) ? (g_i8 ? g_ssz : (++g_uc)) : (g_puc[g_i] ? 300 : (g_ps->bs5 <<= ~0u)))))) + (g_sa[1].bu8 + ({ g_st.m_sz; }));
  g_ps->m_uc ^= g_e1;
  g_ul *= U'\x10000';
  int v1967 = (int)sizeof(struct Big);
  uint16_t v1968 = g_sz - 1;
  g_ull -= (g_ps->in.arr[g_uc] = -((g_c--)));
  char v1970[] = { (__builtin_abs((g_i8 <<= ~0u)) ? __builtin_huge_val() : (g_pp->in.v = (g_e1 + 63))), -128, [3] = g_eneg };
  char16_t v1975 = g_len;
  unsigned v1976 = (int)sizeof(struct Big);
  g_ps->m_uc = (-g_ps->m_f);
  g_ps->bu16 <<= g_fp_uc(true);
  g_i = NAN;
  g_sc = g_i32 % 16;
  g_ssz ^= (((g_st.bu16--) > g_i32) + 255);
  enum E1 v1979 = (enum E1)(INT_MAX) / (-1e-50);
  g_i = g_pd % -2;
  g_st.bs12 = g_st.bw40 + -1;
  enum Neg v1980 = g_sz * 2;
  g_st.bs1 = g_b % g_st.bs12;
  g_st.m_l /= g_sc;
  int32_t v1981 = (g_u32 & 0xffff);
  g_st.m_c = ((ptrdiff_t)((--g_c)));
  struct St v1982 = { .m_c = __real__ g_cd, .m_uc = g_cd, .in = { .arr = { (__builtin_huge_val() + (g_st.bu3 ? (((unsigned)(g_uc)) ? __builtin_clrsb(L'\xffff') : __builtin_clrsb(g_st.bs12)) : (((1 << 7) < g_buf[g_sz]) ? ((uint16_t)(SCHAR_MIN)) : (g_sa[2].m_s >> 1)))), __builtin_sqrtf((__builtin_nanf("") + g_ps->m_d)) } }, .bu3 = (__builtin_labs((g_i8++)) >> 31) };
  enum Neg v1987 = -5;
  g_u16 = g_st.bu31 ^ g_us;
  g_b = g_ull % (g_u | 1);
  g_sc += -INFINITY;
  uint8_t v1989 = UINT16_MAX;
  g_ps->m_i = ((({ int t_ = SHRT_MAX; t_ + 1; }) >> 1) ? (((double)(2147483647.0)) / 255) : ((256.0 * g_d) * __builtin_inff()));
  g_wc = g_st.bs1 + g_i8;
  wchar_t v1990 = g_u;
  g_ps->bu3 = (g_pi[-1] ? (offsetof(struct Big, tail) ? g_ps->in.arr[g_uc] : ((g_u16 % -4) << 33)) : (({ g_u16; }) ? (g_st.m_sz += g_ps->bu3) : (sys_strlen(g_str) * E1_A)));
  return 0;
}
__attribute__((unused)) static unsigned char v1992_fn(double x) { return 300; }
__attribute__((unused)) static short v2008_fn(double x) { return x ? 255 : 256; }
__attribute__((unused)) static int v2020_fn(int x) { return -1; }
__attribute__((unused)) static unsigned v2025_fn(int64_t x) { return x ? 255 : 256; }
__attribute__((unused)) static char v2030_fn(unsigned x) { return -1; }
__attribute__((unused)) static short v2043_fn(size_t x) { return (x > 0) ? x : -x; }
__attribute__((unused)) static _Bool v2044_fn(unsigned x) { return x ? 255 : 256; }
__attribute__((unused)) static _Bool v2051_fn(double x) { return x * 2; }
short fn_35(void) {
  enum E1 v1991 = g_ssz < 0 ? 0 : g_ssz;
  short v1993 = &g_buf[8] - &g_buf[0];
  char v1994 = U'\x10000';
  g_buf[g_sz] = g_ld;
  uint8_t v1995 = g_c - '0';
  { unsigned i = 0; do { g_uc = i; } while (++i < g_u); }
  g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] + g_i;
  g_e1 = __builtin_bswap64(g_ull);
  g_i32 = g_u8 / 16;
  g_u = g_ul / g_uc;
  g_b++;
  g_st.m_c = (POS_C * g_ul);
  char16_t v1997 = (char16_t)(g_ssz) - __builtin_choose_expr(1, g_sc, 0);
  uint64_t v1999 = -0.0;
  g_sz = ({ ssize_t t_ = FLT_MAX; (t_ & 0xff); });
  struct St v2000 = { .m_c = g_b, .m_uc = (g_st.bs5 ? (8 ? 16 : false) : (g_s ? PTRDIFF_MAX : (1 << 15))), .in = { .arr = { (g_cf + 1.0), (g_sc + g_ps->m_sz) } }, .bu3 = POS_C };
  g_st.m_s = (g_ps->m_f + g_f);
  g_i16 = __builtin_bswap16(g_us);
  uint32_t v2005 = -g_sz;
  g_ps->m_u = (1e40 * g_buf[g_i]);
  size_t v2006 = g_pd;
  uint8_t v2007 = g_i % 256;
  g_ssz >>= ((g_st.bu16 <= g_pi[-1]) << 256);
  if (g_f == 16777216) g_i++;
  unsigned v2011 = EOF + g_i;
  if (g_ps->m_f == UINT64_MAX) g_i++;
  wchar_t v2014 = g_c32;
  struct Pair v2017 = { ((g_c16 >= g_ps->in.arr[g_uc]) * g_c), { (int)sizeof(g_ssz) } };
  g_u16 = g_ll % (g_u | 1);
  unsigned v2022 = g_eneg * 2;
  intptr_t v2023 = g_u64;
  g_i16 = g_c32 >> (g_u & 31);
  uint8_t v2024 = L'\xff';
  short v2026 = sizeof(long) * g_i;
  _Bool v2027 = g_cf;
  long double v2028 = (g_cd * 2);
  int8_t v2031 = g_u;
  g_i32 -= (g_uc--);
  struct Pair v2034 = { ((float)(0x1.0000001p0)), { g_u64 } };
  uint64_t v2037 = (g_u8 << 8);
  int8_t v2038 = (g_u16 << 8 | g_u8);
  unsigned long v2039 = (unsigned long)((g_ps->bu3 <= g_wc)) + ((int)(g_uc));
  short v2040 = WCHAR_MAX;
  g_i = 2.5f;
  g_b = __builtin_constant_p(g_i);
  g_uc = ++g_ps->m_i;
  g_ssz = ({ wchar_t t_ = (g_f + g_ld); (t_ & 0xff); });
  g_st.m_sz = __builtin_clz(g_c | 1);
  g_i *= (g_buf[g_sz] + g_ps->m_uc);
  g_ps->cbv(0.1f);
  int v2046[] = { (double)0.1f, 256, [3] = (sizeof(struct Big) > 65536) };
  unsigned v2050 = sizeof g_arr / sizeof g_arr[0];
  return 0;
}
