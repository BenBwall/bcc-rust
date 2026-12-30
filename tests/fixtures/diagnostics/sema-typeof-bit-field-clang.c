// `typeof` of a bit-field is refused in every mode (C23 §6.7.3.6p3); after
// the error Clang reports dead code's warnings, as does bcc.
struct B { unsigned u3 : 3; int s : 4; } bf;
float g_f; double g_d; unsigned char g_auc; unsigned short g_us; int r;
#define SMALL 100
void e(void) {
  __typeof__(bf.u3) x = 0;
  __typeof__((bf.s)) y = 0;
  __typeof__(bf.u3 + 0) z = 0;
  (void)x; (void)y; (void)z;
}
void f(void) {
  r = 1.0L || (g_f, g_auc);
  r = 1.0 || (g_f, g_auc);
}
// A comma's left operand that begins in a macro expansion is not reported,
// even after the error.
void g(void) {
  __typeof__(bf.u3) w = 0;
  (void)w;
  g_us += (((SMALL ? g_f : g_d), (bf.u3 & 1)) / 100);
  g_us += ((g_d, (bf.u3 & 1)) / 100);
}
