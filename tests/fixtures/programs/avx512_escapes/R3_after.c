typedef int V __attribute__((vector_size(64)));
static V f(V x) { return x + 1; }
V (*late(void))(V) { return f; }
