#pragma GCC system_header
#include <float.h>
#define EOF (-1)
#define NAN __builtin_nanf("")
#define INFINITY __builtin_inff()
#define HUGE_VALF __builtin_huge_valf()
typedef __CHAR16_TYPE__ char16_t;
typedef __CHAR32_TYPE__ char32_t;
typedef long ssize_t;
static inline unsigned short sys_htons_fn(unsigned short x) { return (unsigned short)(x << 8 | x >> 8); }
#define SYS_HTONS(x) sys_htons_fn(x)
#define SYS_NUL 0
#define SYS_HI(x) ((x) >> 8)
#define SYS_MIN(a, b) ((a) < (b) ? (a) : (b))
#define SYS_MAX(a, b) ((a) > (b) ? (a) : (b))
#define SYS_ABS(x) ((x) < 0 ? -(x) : (x))
static inline unsigned short sys_bswap16(unsigned short x) { return (unsigned short)(x << 8 | x >> 8); }
static inline unsigned char sys_lo8(unsigned x) { return (unsigned char)x; }
static inline int sys_tolower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static inline int sys_getc(void) { return -1; }
static inline __SIZE_TYPE__ sys_strlen(const char *s) { __SIZE_TYPE__ n = 0; while (s[n]) n++; return n; }
static inline float sys_fabsf(float x) { return x < 0 ? -x : x; }
