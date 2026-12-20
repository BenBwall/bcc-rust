typedef int V __attribute__((vector_size(64)));
static V f(V);
V (*tbl[])(V) = { f };
static V f(V x) { return x + 1; }
