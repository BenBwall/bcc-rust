/* GNU vectors whose typedef lowers their alignment, passed between
 * separately compiled halves: the definitions (CALLEE_ONLY) and the calls
 * that check them (CALLER_ONLY), each built by bcc or by the compiler its
 * identity claims. A vector member at an offset that is not a multiple of
 * its size makes the record memory for both compilers, which judge the
 * offset by the vector type's own alignment, not the typedef's; a 32-byte
 * result comes back in %xmm0 and %xmm1 from Clang without AVX, and through
 * memory from GCC, whatever the typedef's alignment. */
#include <stdio.h>

typedef int v2i __attribute__((vector_size(8), aligned(4)));
typedef short v2s __attribute__((vector_size(4), aligned(2)));
typedef double v4d __attribute__((vector_size(32), aligned(8)));
struct after_int { int a; v2i v; };
struct after_char { char c; v2s v; };
struct at_start { v2i v; int a; };

int take_after_int(int k, struct after_int x);
int take_after_char(int k, struct after_char x);
int take_at_start(int k, struct at_start x);
v4d make_v4d(double base);

#ifndef CALLER_ONLY
int take_after_int(int k, struct after_int x) { return k * 1000 + x.a * 100 + x.v[0] * 10 + x.v[1]; }
int take_after_char(int k, struct after_char x) { return k * 1000 + x.c * 100 + x.v[0] * 10 + x.v[1]; }
int take_at_start(int k, struct at_start x) { return k * 1000 + x.v[0] * 100 + x.v[1] * 10 + x.a; }
v4d make_v4d(double base) {
    v4d r = {base, base + 1, base + 2, base + 3};
    return r;
}
#endif

#ifndef CALLEE_ONLY
int main(void) {
    struct after_int a = {3, {4, 5}};
    struct after_char b = {6, {7, 8}};
    struct at_start c = {{1, 2}, 9};
    printf("take_after_int %d\n", take_after_int(7, a));
    printf("take_after_char %d\n", take_after_char(7, b));
    printf("take_at_start %d\n", take_at_start(7, c));
    v4d d = make_v4d(0.5);
    printf("make_v4d %g %g %g %g\n", d[0], d[1], d[2], d[3]);
    return 0;
}
#endif
