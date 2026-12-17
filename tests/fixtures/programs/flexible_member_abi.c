/* Records with a flexible array member passed between separately compiled
 * halves: the definitions (CALLEE_ONLY) and the calls that check them
 * (CALLER_ONLY), each built by bcc or by the compiler its identity claims.
 * Clang passes and returns them in memory; GCC (since 4.4) classifies
 * their other members, so `struct F` travels in %xmm0 and `struct G` in
 * two general registers. */
#include <stdarg.h>
#include <stdio.h>

struct F { float f; double tail[]; };
struct G { long a; int b; char tail[]; };
struct H { double d; long l; int tail[]; };
/* Zero bytes: Clang passes it byval, which LLVM gives an eight-byte stack
 * slot, so the memory record after it is eight bytes further on; GCC
 * passes nothing for it. */
struct E { union {} u; double tail[]; };
struct M { long a, b, c; };

void take_f(struct F x, int k);
void take_g(struct G x);
struct G make_g(long a, int b);
struct H swap_h(struct H x);
double sum_variadic(int n, ...);
long after_empty(struct E e, struct M m);

#ifndef CALLER_ONLY
long after_empty(struct E e, struct M m) { (void)e; return m.a * 100 + m.b * 10 + m.c; }
void take_f(struct F x, int k) { printf("take_f %g %d\n", x.f, k); }
void take_g(struct G x) { printf("take_g %ld %d\n", x.a, x.b); }
struct G make_g(long a, int b) { struct G r; r.a = a; r.b = b; return r; }
struct H swap_h(struct H x) { struct H r; r.d = (double)x.l; r.l = (long)x.d; return r; }
double sum_variadic(int n, ...) {
    va_list ap;
    va_start(ap, n);
    double sum = 0;
    for (int i = 0; i < n; i++) {
        struct F f = va_arg(ap, struct F);
        struct G g = va_arg(ap, struct G);
        sum = sum * 10 + f.f + (double)g.a + g.b;
    }
    va_end(ap);
    return sum;
}
#endif

#ifndef CALLEE_ONLY
int main(void) {
    struct F f;
    f.f = 1.5f;
    take_f(f, 7);
    struct G g;
    g.a = 3;
    g.b = 4;
    take_g(g);
    struct G m = make_g(5, 6);
    printf("make_g %ld %d\n", m.a, m.b);
    struct H h;
    h.d = 2.0;
    h.l = 9;
    struct H s = swap_h(h);
    printf("swap_h %g %ld\n", s.d, s.l);
    printf("sum_variadic %g\n", sum_variadic(2, f, g, f, g));
    struct E e;
    struct M three = {1, 2, 3};
    printf("after_empty %ld\n", after_empty(e, three));
    return 0;
}
#endif
