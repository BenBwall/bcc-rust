typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
__asm__(".symver f, f_v@VERS_1");
