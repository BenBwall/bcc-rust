typedef int V __attribute__((vector_size(64)));
static V f(V);
V u(V x){ return f(x); }
static V f(V x) { return x + 1; }
static V f(V);
__asm__(".globl ex\n ex = f");
