/* Each use of an unavailable declaration is an error, with the same
   exemptions as a deprecated one; a deprecated use inside an unavailable
   declaration is silent in Clang. */
int f(void) __attribute__((unavailable));
int g(void) __attribute__((unavailable("gone")));
__attribute__((unavailable)) int v;
typedef int T __attribute__((unavailable));
struct __attribute__((unavailable)) S { int a; };
struct P { int m __attribute__((unavailable)); };
enum E { A __attribute__((unavailable)), B };
__attribute__((deprecated)) int old;

int use(struct P *p) {
  T t = 0;
  struct S *s;
  return f() + g() + v + A + t + p->m;
}
int (*fp)(void) = f;
__attribute__((unavailable)) int h(void) { return v + f() + old; }
__attribute__((unavailable)) T tvar;
int both(void) __attribute__((deprecated, unavailable("both")));
int b(void) { return both(); }
