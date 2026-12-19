typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
static void *resolve(void) { return (void *)f; } V g(V) __attribute__((ifunc("resolve")));
