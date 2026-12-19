typedef int V __attribute__((vector_size(64)));
static V f(V x) { return x + 1; }
V u(V x) { return f(x); }
void tr(void) { __builtin___clear_cache((char*)f, (char*)f + 1); }
