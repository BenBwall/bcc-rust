typedef int V __attribute__((vector_size(64)));
static V f(V x) { return x + 1; }
static V (*const pf)(V) = f;
V u(V x) { return pf(x); }
