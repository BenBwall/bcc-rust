typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
V (*be(void))(V) { extern V f(V); return f; }
