typedef int V __attribute__((vector_size(64)));
static V f(V) __attribute__((used));
static V f(V x) { return x + 1; }
V u(V x){ return f(x); }
