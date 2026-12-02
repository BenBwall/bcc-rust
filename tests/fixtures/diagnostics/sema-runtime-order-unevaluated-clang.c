// Clang drops a warning about code that runs, or about an unused result, in
// an operand it parses unevaluated: of sizeof, __alignof__ or __typeof__, a
// type name's bound included, and a _Generic's controlling operand, with
// the statement expressions inside them. The association a _Generic does
// not select and the operand __builtin_choose_expr does not select are
// potentially evaluated, and warn (Clang 23.1.5, -fsyntax-only -Wall
// -Wextra).
int callee(void *) __attribute__((nonnull));

int unevaluated(unsigned u, int i, int n) {
    __typeof__(callee((void *)0)) x = 1;
    __typeof__(({ callee((void *)0); })) y = 1;
    return sizeof(callee((void *)0))
        + __alignof__(callee((void *)0))
        + _Generic(callee((void *)0), int: 1)
        + sizeof(({ callee((void *)0); }))
        + _Generic(({ u < i; }), int: 1)
        + _Generic(({ i + 1; 0; }), int: 1)
        + sizeof(int[n][callee((void *)0)])
        + __alignof__(int[callee((void *)0)])
        + x + y;
}

int unselected(unsigned u, int i) {
    return _Generic(0, int: 0, default: callee((void *)0))
        + __builtin_choose_expr(1, 0, callee((void *)0))
        + _Generic(0, int: 0, default: ({ u < i; }))
        + callee((void *)0);
}

int file_scope = sizeof(callee((void *)0));
