// `typeof` of a bit-field is refused in every mode (C23 §6.7.3.6p3); after
// the error Clang reports dead code's warnings, as does bcc.
struct B { unsigned u3 : 3; int s : 4; } bf;
float g_f; unsigned char g_auc; int r;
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
