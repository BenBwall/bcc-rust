typedef int V __attribute__((vector_size(64)));
extern inline __attribute__((gnu_inline)) V f(V x) { return x + 1; }
V u(V x) { return f(x); }
