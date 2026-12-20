typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
__attribute__((constructor)) static void ctor(void) { V v = {0}; v = f(v); (void)v; }
