typedef int V __attribute__((vector_size(64)));
static V f(V);
V (*early(void))(V) { return f; }
static V f(V x) { return x + 1; }
