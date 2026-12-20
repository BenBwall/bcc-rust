typedef int V __attribute__((vector_size(64)));
static V f(V x) { return x + 1; }
V u(V x){ return f(x); }
__asm__(".globl ey\n .set ey, \"f\"");
