typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
static V f2(); V call2(V x) { return f2(x); } static V f2(V x) { return x; } void *esc2(void) { return (void*)f2; }
