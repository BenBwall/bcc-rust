// An initializer list's conversions are checked where the subobjects its
// expressions initialize are known; where they are not, every expression is
// checked once, in written order, and none is lost. Clang 23.1.5 gives these
// lines (-fsyntax-only -Wall -Wextra), apart from the `[-Winitializer-overrides]`
// tag bcc leaves off, except that it checks the long range's expression once
// for each of its 65536 surviving elements.
typedef int V __attribute__((vector_size(16)));
struct W { V x; };

int ranges(unsigned u, int i) {
    int a[2][1] = { [0 ... 1][0 ... 0] = u < i, [1][0] = 0 };
    int b[65537] = { [0 ... 65536] = i < u, [65536] = 0 };
    return a[0][0] + b[0];
}

int vectors(unsigned u, int i, V a, V b) {
    V x = { u < i ? a : b };
    struct W w = { { i < u ? a : b } };
    return x[0] + w.x[0];
}

int strings(unsigned u, int i) {
    char s[4] = { "abc", u < i };
    int t[2] = { [1] = u < i, [0] = i < u };
    return s[0] + t[0];
}
