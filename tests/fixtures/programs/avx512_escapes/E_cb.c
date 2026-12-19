typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
void apply(V (*)(V)); void run(void) { apply(f); }
