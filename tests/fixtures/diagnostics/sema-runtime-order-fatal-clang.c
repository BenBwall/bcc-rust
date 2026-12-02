// A queued warning -Werror makes an error ends the output where Clang reports
// it, at the end of its function, after what Clang reported at once in the
// function (Clang 23.1.5, -fsyntax-only -Wall -Wextra -Werror=shift-count-overflow
// -Wfatal-errors -Wno-error=incompatible-pointer-types).
int first(int i) {
    int r = i << 40;
    long *wrong = &r;
    return r + (int)*wrong;
}

int second(int i) {
    long *wrong = &i;
    return (int)*wrong;
}
