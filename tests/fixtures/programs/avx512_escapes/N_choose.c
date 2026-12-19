typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
V (*gc(void))(V) { return __builtin_choose_expr(1, f, 0); }
