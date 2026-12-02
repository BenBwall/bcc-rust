// Clang queues no warning about code that runs in an operand it parses
// unevaluated, which its control-flow graph does not hold either; what a
// selection drops outside one is taken as reachable (Clang 23.1.5,
// -fsyntax-only -Wall -Wextra).
void take(int *) __attribute__((nonnull));
int give(int *) __attribute__((nonnull));

int unevaluated(int i, unsigned u) {
    int r = sizeof(give(0)) + __alignof__(give(0));
    __typeof__(give(0)) t = 0;
    r += _Generic(give(0), int: 1);
    r += sizeof(({ take(0); 1; }));
    r += __builtin_choose_expr(1, 2, sizeof(give(0)));
    r += _Generic(0, int: 1, long: sizeof(give(0)));
    r += _Generic(0, int: 1, long: give(0));
    r += __builtin_choose_expr(1, 3, give(0));
    r += __builtin_choose_expr(1, 4, ({ take(0); 1; }));
    return r + t + (u < i);
}

// After an error, Clang reports each warning it queued without asking its
// graph: what the dropped selection holds, but nothing from sizeof.
int after_error(int i) {
    missing = i;
    if (0)
        take(0);
    return sizeof(give(0)) + _Generic(0, int: i, long: give(0));
}
