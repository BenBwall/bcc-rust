// Third review: case values from system macros, const aggregates, wide
// bit-precise constants, and a generic selection in a comparison.
#include <limits.h>
unsigned g_u; unsigned char g_uc; int g_i; unsigned long g_ul; long g_l;
struct KS { int m; unsigned u; };
static const struct KS kst = {70000, 255};
static const int karr[3] = {300, -1, 70000};
static const int fk = 300;
unsigned _BitInt(200) u200;
void cases(void) {
  switch (g_u) { case INT_MAX + 1: break; }
  switch (g_u) { case (INT_MIN): break; }
  switch (g_u) { case -1: break; }
}
void parts(int p) {
  g_uc = kst.m >> kst.u;
  g_uc = karr[0] >> fk;
  g_uc = p >> fk;
}
void wide(void) {
  u200 = 401734511064747568885490523085290650630550748445698208825344wb;
  u200 = 170141183460469231731687303715884105728wb;
}
void generic(void) {
  g_i = (g_ul <= _Generic(g_i, default: (1 ? __builtin_expect(-1, 0) : g_i)));
}
void pointer(unsigned *q) {
  unsigned *const x = q;
  g_i = x[0];
}
