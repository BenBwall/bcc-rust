// Fourth review on wasm32, whose `long double` is binary128: a loop on such
// a constant never ends, and its literal's value is exact.
extern long double g_ld; extern char g_c; extern unsigned char g_uc;
struct B { unsigned u31 : 31; } bf;
void loops(void) {
  do {} while (((long double)1e20));
  g_c = 256;
}
void loop2(void) {
  while (1.0L) {}
  g_c = 256;
}
char store(void) { return (bf.u31 = 1.25L); }
void casts(void) { g_uc = (int)2.0L; }
