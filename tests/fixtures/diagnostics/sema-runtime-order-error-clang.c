// After an error, Clang reports every queued warning without asking its
// graph, in this function and the ones after it; a warning -Werror makes an
// error does not count (Clang 23.1.5, -fsyntax-only -Wall -Wextra
// -Werror=division-by-zero).
int before(int i) {
    int r = i / 0;
    if (0)
        r += i << 40;
    return r;
}

int with_error(int i) {
    int r = 0;
    if (0)
        r += i << 41;
    int *p = r;
    return r + *p;
    r += i >> -1;
}

int after(int i, unsigned u) {
    int r = 0;
    while (0)
        r += u < i;
    return r;
}
