/* -Werror= and -Wno- of the groups: Clang's -Wunused-value holds
   -Wunused-result, GCC's does not. */
__attribute__((deprecated)) int old(void);
[[nodiscard]] int checked(void);
struct [[nodiscard]] R { int a; };
struct R mk(void);
int f(void) {
  checked();
  mk();
  return old();
}
