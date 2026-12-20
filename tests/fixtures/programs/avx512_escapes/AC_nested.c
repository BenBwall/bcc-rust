typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
V (*nest(void))(V) { V (*p)(V) = 0; { p = f; } return p; }
