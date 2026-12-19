// A prototype a redeclaration without one keeps: no missing prototype.
int f(void);
int f();
int f() { return 0; }
int g(void);
int g();
int g(void) { return 0; }
#warning end
