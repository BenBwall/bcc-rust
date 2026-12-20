typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
void z(void) { void *p = __builtin_extract_return_addr((void*)f); (void)p; }
