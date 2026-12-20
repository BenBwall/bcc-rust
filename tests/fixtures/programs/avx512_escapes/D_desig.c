typedef int V __attribute__((vector_size(64)));
static __attribute__((noinline)) V f(V x) { return x + 1; }
struct ops { int x; V (*fn)(V); }; struct ops ops = { .fn = f, .x = 1 };
