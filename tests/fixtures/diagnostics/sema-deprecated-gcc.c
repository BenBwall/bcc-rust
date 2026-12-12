/* Uses of deprecated functions, objects, typedefs, tags, members and
   enumerators, in every spelling, with and without a message. */
__attribute__((deprecated)) int f(void);
__attribute__((deprecated("use g2"))) int g(void);
[[deprecated]] int obj;
[[gnu::deprecated("old object")]] int scoped;
[[deprecated("old type")]] typedef int T;
struct [[deprecated]] S { int a; };
struct P { int m [[deprecated]]; int n; };
enum E { A [[deprecated]], B };
typedef int U __attribute__((deprecated));
/* GCC escapes a message's control characters; Clang writes them. */
[[deprecated("tab\there")]] int tabbed;

int use(void) {
  T t = 0;
  struct S s;
  struct P p;
  p.m = 1;
  return f() + g() + obj + A + t + sizeof(obj) + p.n
    + scoped
    + tabbed;
}

/* Each line's place, as each compiler finds it. */
int lines(int c) {
  int y = 1 +
     f();
  y += obj;
  if (c &&
      obj)
    y++;
  while (obj) break;
  switch (obj) { default: ; }
  return y +
    obj;
}

/* Declarations that are themselves deprecated, and uses in their own
   initializers, a deprecated function, `sizeof`, `typeof` and `_Generic`. */
__attribute__((deprecated)) int old(void) { return obj + f(); }
__attribute__((deprecated)) int self = sizeof self;
__attribute__((deprecated)) T tvar;
U a1 __attribute__((deprecated)), b1;
U c1, d1 __attribute__((deprecated));
int h(void) { return sizeof(obj) + _Generic(obj, int: 1); }
typeof(obj) tv;

/* A declaration that adds the attribute later, and one that leaves it
   out. */
int late(void);
int k(void) { return late(); }
int late(void) __attribute__((deprecated("late")));
int k2(void) { return late(); }
int f(void);
int k3(void) { return f(); }

/* Typedefs and tags in specifiers, parameters, members and type names. */
U fn(U x);
struct S *sp;
struct Q { U m; struct S *s; };
typedef U V;
int sz = sizeof(U);
int cs = (U)1;
struct R { U q __attribute__((deprecated)); U r; };
struct __attribute__((deprecated)) R2 { U m; };
