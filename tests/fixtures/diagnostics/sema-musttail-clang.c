/* Clang's checks of the musttail attribute (statements/musttail.rs). Its
   notes about the callee point at the callee's name, where Clang's point at
   the start of its declaration. */
int g1(int);
int g2(int, int);
long g3(int);
int gv(int, ...);
int knr();
void v0(void);
int dbl(double);
typedef int (*fp)(int);
int g11(const int *);
int g12(void (*)(void));

int ok1(int x) { [[clang::musttail]] return g1(x); }
void ok2(void) { __attribute__((musttail)) return v0(); }
int ok3(int *a) { __attribute__((__musttail__)) return (g11(a)); }
int ok4(x) int x; { __attribute__((musttail())) return g1(x); }
int count(int x) { [[clang::musttail]] return g2(x, x); }
int cast(int x) { [[clang::musttail]] return (int)g3(x); }
int variadic_callee(int x) { [[clang::musttail]] return gv(x, 1); }
int variadic_caller(int x, ...) { [[clang::musttail]] return variadic_caller(x); }
int unprototyped(int x) { __attribute__((musttail)) return knr(x); }
int statement(int x) { [[clang::musttail]] x++; return x; }
int value(int x) { [[clang::musttail]] return x; }
void nothing(void) { __attribute__((musttail)) return; }
int parameter(int x) { [[clang::musttail]] return dbl(x); }
int pointer(int x, fp f) { [[clang::musttail]] return f(x); }
unsigned result(int x) { [[clang::musttail]] return g1(x); }
int compound(int x) { [[clang::musttail]] { return g1(x); } }
int arguments(int x) { [[clang::musttail(1)]] return g1(x); }
int knr_prototype(void (*f)()) { __attribute__((musttail)) return g12(f); }
int labeled(int x) { [[clang::musttail]] here: return g1(x); }
int cased(int x) { switch (x) { [[clang::musttail]] case 1: return g1(x); } return 0; }
