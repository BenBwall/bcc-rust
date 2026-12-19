typedef int V __attribute__((vector_size(64)));
inline V f(V x) { return x + 1; }
V u(V x) { return f(x); }
