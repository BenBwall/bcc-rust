// Clang checks a compound literal's conversions with the full expression
// around it, after what that expression's operators queued, and an
// initializer list's in the order of the subobjects its elements initialize,
// last first: an element a later designator overrides, or an excess one, is
// not checked, and one a range designator writes is checked for each element
// (Clang 23.1.5, -fsyntax-only -Wall -Wextra).
struct P { int x, y; };
struct Q { struct P p; int z; };
union V { struct P p; int w; };

int literal(unsigned u, int i) {
    return ((int[]){u < i})[0] + (i << 40);
}

int designated(unsigned u, int i, struct P q) {
    int a[2] = { [1] = u < i, [0] = i < u };
    int b[3] = { [0] = u < i, [0] = i < u, 4 };
    int c[3] = { [0 ... 2] = u < i };
    int d[1] = { 1, u < i };
    char e[3] = { [2] = 300, [0] = 400, 500 };
    struct P s = { .y = u < i, .x = i < u };
    struct Q n = { .z = u < i, .p.y = i < u, .p = { .x = u < i } };
    struct Q m = { .p = q, .p.y = u < i, .p.x = i < u };
    union V v = { .w = u < i, .p.y = i < u };
    struct Q r[2] = { [1].z = u < i, [0] = { { i < u, u < i }, 0 }, [1].p = { 1, i < u } };
    int t = ((int[]){ [1] = u < i, [0] = i < u })[0] + ((int[]){ i < u, u < i })[1];
    return a[0] + b[0] + c[0] + d[0] + e[0] + s.x + n.z + m.z + v.w + r[0].z + t;
}
