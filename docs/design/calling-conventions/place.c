int __attribute__((vectorcall)) (*f(void))(int);
int (__attribute__((vectorcall)) *g(void))(int);
int (*h(void))(int) __attribute__((vectorcall));
struct S { int x; } s;
void u(void) { s = f; s = g; s = h; }
