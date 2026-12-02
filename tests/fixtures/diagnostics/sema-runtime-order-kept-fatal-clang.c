// A comparison whose element a later designator overrides in one of a range's
// elements still initializes the others, so its promoted sign check stops the
// output (Clang 23.1.5, -fsyntax-only -Wall -Wextra -Werror=sign-compare
// -Wfatal-errors).
int ranges(unsigned u, int i) {
    int a[2][1] = { [0 ... 1][0 ... 0] = u < i, [1][0] = 0 };
    return a[0][0];
}
