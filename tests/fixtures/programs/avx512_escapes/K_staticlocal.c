typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
V (*q(void))(V) { static V (*p)(V) = f; return p; }
