// Fourth review: integer constant expressions through builtin calls that
// read `const` objects, `__builtin_constant_p` in a `?:` condition,
// `__builtin_object_size`, a statement expression in a selected
// association of a dead arm, and comparisons in a `_Generic` association.
extern _Float16 v_h; extern float v_f; extern int g_i, g_k; extern unsigned g_u;
extern unsigned long long g_ull; extern void *g_p;
static const int ks = 16777217;
void builtins(void) {
  const int kc = 300;
  const int k = 16777217;
  v_h = g_i ? __builtin_bswap16(kc) : 1;
  v_h = __builtin_bswap16(kc);
  v_f = __builtin_abs(k);
  v_f = __builtin_expect(k, 0);
  v_f = __builtin_abs(ks);
}
#define VAL(x) (__builtin_constant_p(x) ? (x) : -1)
void queries(unsigned n, int x) {
  g_k = (__builtin_constant_p(g_i) ? g_i : -1) >= g_u;
  g_k = (__builtin_constant_p(g_i) ? g_i : -1) < g_ull;
  g_k = n > VAL(x);
  g_k = (__builtin_constant_p(g_i) ? g_i : 1) >= g_u;
}
void sizes(int p) {
  g_k = __builtin_object_size(&g_i, 0) >= p;
  g_k = (-2147483647 - 1) == __builtin_object_size(g_p, 2);
}
void selections(void) {
  int v = (8 / sizeof(int)) ? 255 : _Generic(g_i, default: ({ char t_ = 1e40; t_; }));
  g_k = _Generic(1.0, default: g_i <= g_u);
  g_k = _Generic(1.0, int: g_i <= g_u, default: 0);
  (void)v;
}
