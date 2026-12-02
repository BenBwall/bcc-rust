// Clang queues the warnings it gives about code that runs
// (`DiagRuntimeBehavior`) and reports them as the function ends, after what
// it reports at once, in the order it queued them, and only for what its
// control-flow graph reaches or does not hold (Clang 23.1.5, -fsyntax-only
// -Wall -Wextra -Wno-error=incompatible-pointer-types).
void take(int *) __attribute__((nonnull));

int body(int i, unsigned u) {
    int r = 0;
    if (0)
        r += i << 40;
    r += i / 0;
    long *wrong = &r;
    // Built operators queue first, then the checks of the finished full
    // expression.
    r += (u < i) + (i << 41);
    take(0);
    return r + (int)*wrong;
    r += i % 0;
}

// What a selection drops is not in the graph, so it is taken as reachable,
// in code that does not run too; what it selects is not.
int selections(int i, unsigned u) {
    int r = 0;
    r += _Generic(0, int: 1, long: i << 42);
    r += __builtin_choose_expr(1, 2, i << 43);
    if (0)
        r += __builtin_choose_expr(1, i << 44, i << 45);
    r += _Generic(0, int: 1, long: ({ r += u < i; r; }));
    r += ({ int t = i >> -1; t; });
    r += 0 ? i << 46 : 0;
    long *wrong = &r;
    return r + (int)*wrong;
}

// Outside a function, Clang reports them once the declaration is complete.
int file_scope = (1 << 47) + (0 ? 1 / 0 : 0);
