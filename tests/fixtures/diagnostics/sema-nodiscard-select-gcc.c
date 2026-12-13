/* A discarded call a selection or a constant condition chooses, and a
   comma's left operand where nothing runs. */
[[nodiscard]] int f(void);
[[nodiscard]] void v(void);
__attribute__((warn_unused_result)) void w(void);
void g(int n) {
  _Generic(n, int: f(), default: 0);
  __builtin_choose_expr(1, f(), 0);
  0 ? 1 : f();
  (void)(0 && (f(), 0));
  (void)_Generic(0, int: 1, default: (f(), 0));
  (void)sizeof((f(), 0));
}
