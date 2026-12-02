// An initializer Clang rejects outright becomes a recovery expression, whose
// conversions Clang does not check; bcc reports them where they run, in
// written order, so code that does not run stays silent as in Clang. After a
// conversion error the list stays structured, and its checks keep their
// order (Clang 23.1.5, -fsyntax-only -Wall -Wextra, but for the reachable
// comparison in `live`, which Clang's recovery expression drops, and the
// wording and place of bcc's own errors).
struct F { int a; int flex[]; };

int pointers(unsigned u, int i) {
    int *a[2] = { [1] = (u < i) + 1, [0] = (i < u) + 1 };
    return !a[0];
}

int dead(unsigned u, int i, int n) {
    if (0) {
        struct F x = { 0, { u < i } };
        int v[n] = { i < u };
        int d[2] = { [5] = u < i };
        return x.a + v[0] + d[0];
    }
    return 0;
}

int live(unsigned u, int i) {
    struct F x = { 0, { u < i } };
    return x.a;
}
