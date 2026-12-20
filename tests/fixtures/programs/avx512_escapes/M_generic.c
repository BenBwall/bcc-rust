typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
V (*gs(void))(V) { return _Generic(0, int: f); }
