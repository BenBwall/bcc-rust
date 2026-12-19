// -Wstrict-prototypes and -Wmissing-prototypes: declarators without a
// prototype, and external definitions no earlier prototype declares.
int a();
int b(void);
int c() { return 0; }
int d(x) int x; { return x; }
static int e() { return 1; }
int (*fp)();
void g(int (*h)());
int b(void) { return e(); }
int main() { return a() + c(); }
inline int i(void) { return 0; }
int j(void) { extern int k(void); return 0; }
int k(void) { return 0; }
int l();
int l() { return 0; }
int m();
int m(int y) { return y; }
static int n(void);
static int n(void) { return 0; }
int o(int z) {
  int unused;
  return 1 << 40;
}
typedef int T();
T u;
struct s { int (*member)(); };
int cast(void *p) { return ((int (*)())p)(); }
extern int z(), w(void);
