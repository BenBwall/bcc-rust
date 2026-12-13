/* Block-scope declarations, enumerations and their bodies. */
int f(void);
int h(void);
void g(void) {
  { int f(void) __attribute__((deprecated)); f(); }
  f();
  { int h(void) __attribute__((deprecated("in a block"))); }
}
int h(void);
int k(void) { return h(); }

int old(void) __attribute__((deprecated));
enum __attribute__((deprecated)) E { A = sizeof(old()), B };
enum __attribute__((deprecated("whole"))) W { W0 };
int n(void) { return A + W0; }
struct __attribute__((deprecated)) R { int m : sizeof(old()); };
