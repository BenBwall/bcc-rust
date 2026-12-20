typedef int V __attribute__((vector_size(64)));
static V f(V x) { return x + 1; }
V u(V x){ return f(x); }
void h(void) { __asm__ volatile("call %P0" :: "i"(0)); __asm__ volatile("jmp f@PLT"); }
