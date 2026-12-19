typedef int V __attribute__((vector_size(64)));
static V f(V);
extern V ga(V) __attribute__((alias("f")));
static V f(V x) { return x + 1; }
