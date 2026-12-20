typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
void h(void) { __asm__ volatile("call f" ::: "memory"); }
