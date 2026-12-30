// Fourth review: a `case` value and a shift count Clang evaluates in a
// constant context, and out-of-range floating constants in static
// initializers.
extern int g_i, g_k; extern unsigned g_u;
void counts(void) {
  g_k = g_u >> (__builtin_constant_p(g_i) ? g_i : 1);
  switch (g_u) { case __builtin_constant_p(g_i): break; }
  g_k = g_u >> __builtin_object_size(&g_i, 0);
}
static int a = 2.0 * 3;
static int f = (double)1e300;
static char g = (float)1e10f;
void statics(void) {
  static int s2 = (double)1e300;
  int l2 = (double)1e300;
  (void)s2; (void)l2;
}
int use(void) { return a + f + g; }
