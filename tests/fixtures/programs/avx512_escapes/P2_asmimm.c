typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
void ai(void) { __asm__ volatile("# %0" :: "i"(f)); }
