/* `aligned` after a vector member's declarator can only raise the member's
 * alignment, as for any member: a 32-byte vector under aligned(8) stays at
 * its 32-byte boundary. A typedef may lower a vector's alignment. GCC 13
 * gives a record with a 32-byte vector member an alignment of 16 without
 * AVX, so the alignments are printed under Clang only. */
#include <stddef.h>
#include <stdio.h>

typedef double V __attribute__((vector_size(32)));
typedef int W __attribute__((vector_size(16)));
typedef V L8 __attribute__((aligned(8)));

struct Q { char c; V v __attribute__((aligned(8))); };
struct R { char c; W v __attribute__((aligned(4))); };
struct T { char c; L8 v; };
struct N { char c; struct Q q; long tail; };

static double sum(struct Q q) { return q.v[0] + q.v[1] + q.v[2] + q.v[3] + q.c; }

int main(void) {
    printf("Q %zu %zu\n", sizeof(struct Q), offsetof(struct Q, v));
    printf("R %zu %zu\n", sizeof(struct R), offsetof(struct R, v));
    printf("T %zu %zu\n", sizeof(struct T), offsetof(struct T, v));
    printf("N %zu %zu %zu\n", sizeof(struct N), offsetof(struct N, q), offsetof(struct N, tail));
#ifdef __clang__
    printf("align %zu %zu %zu\n", _Alignof(struct Q), _Alignof(struct R), _Alignof(struct T));
#endif
    struct N n = { 1, { 2, { 0.5, 1.5, 2.5, 3.5 } }, 7 };
    printf("sum %g %ld\n", sum(n.q), n.tail);
    return 0;
}
