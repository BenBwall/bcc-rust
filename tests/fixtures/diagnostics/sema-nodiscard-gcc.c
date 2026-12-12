/* Discarded calls to functions and of types marked nodiscard or
   warn_unused_result. */
[[nodiscard]] int f(void);
[[nodiscard("check it")]] int g(void);
__attribute__((warn_unused_result)) int h(void);
[[gnu::warn_unused_result]] int h2(void);
struct [[nodiscard]] R { int a; };
struct R mk(void);
enum [[nodiscard("an enum")]] E { E0 };
enum E me(void);
struct R (*mkp)(void);
int plain(void);
#define CALL f()

int k(int c) {
  f();
  g();
  h();
  h2();
  mk();
  me();
  (void)f();
  (void)h();
  f(), g();
  (f());
  (*f)();
  (&f)();
  (int)f();
  mkp();
  (*mkp)();
  (c ? mk : *mkp)();
  ((int (*)(void))f)();
  CALL;
  for (f(); c; f()) ;
  ({ f(); });
  ({ plain(); f(); });
  int x = ({ f(); 1; });
  if (0) f();
  return x;
  f();
}
