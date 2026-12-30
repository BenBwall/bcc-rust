// Third review of the conversion warnings: overflow under assignments of
// every type, a comma's conditional, and -Wsign-compare against constants
// whose value is undefined.
#include <limits.h>
long long g; double d; float f; _Bool b; int i; int *p; int arr[4];
_Atomic int ai; enum E { A } en;
unsigned long g_ul; unsigned cup; unsigned long g_sz; unsigned long long g_ull;
short g_s; unsigned g_u; unsigned char g_uc;
void use(double);
void overflow(void) {
  d = (8LL * 9223372036854775807) ? 1.0 : 2.0;
  i = (8LL * 9223372036854775807) ? 1 : 2;
  d = 8LL * 9223372036854775807;
  b = 8LL * 9223372036854775807;
  d += 8LL * 9223372036854775807;
  p = arr + 8LL * 9223372036854775807;
  ai = 8LL * 9223372036854775807;
  en = 8LL * 9223372036854775807;
  i = (d = 8LL * 9223372036854775807, 1);
  d * (8LL * 9223372036854775807);
  use((4LL * 4611686018427387904LL) ? 0.5 : 1.5);
}
float comma(void) { return (g_s, (i ? g_u : 16777217)); }
void commas(void) {
  f = (0, i ? 1 : 16777217);
  f = (g_s, 16777217);
  d = (g_s, i ? 1 : 9007199254740993LL);
  g_uc = (g_s, 300);
}
void undefined_constants(void) {
  i = __builtin_abs(INT_MIN) != g_ul;
  i = __builtin_clz(0) != cup;
  i = (INT_MIN >> 32) >= g_sz;
  i = __builtin_llabs(LLONG_MIN) == g_ull;
  i = __builtin_abs(i) != g_ul;
}
