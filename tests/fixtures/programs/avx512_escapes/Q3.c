typedef int V __attribute__((vector_size(64)));
static V f(V x) { return x + 1; }
V (*late(void))(V) { extern V f(V); return &f; }
V call(V x){ return f(x); }
