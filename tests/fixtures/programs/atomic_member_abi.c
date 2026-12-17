/* Records with _Atomic members, and atomic complex values, passed between
 * separately compiled halves: the definitions (CALLEE_ONLY) and the calls
 * that check them (CALLER_ONLY), each built by bcc or by the compiler its
 * identity claims. Without either macro the program is whole. Clang passes
 * and returns all of these in memory and GCC in registers, so a half that
 * classifies them like the other compiler reads its arguments and results
 * from the wrong places. */
#include <stdarg.h>
#include <stdio.h>

struct A { _Atomic(int) v; };
struct N { struct A a; int b; };
struct AR { _Atomic(int) v[2]; };
struct D { _Atomic(double) d; };
union U { _Atomic(int) a; int b; };
struct M { long x; _Atomic(char) c; };

struct A add_a(struct A x, int k);
struct N swap_n(struct N x);
struct AR rotate_ar(int k, struct AR x);
struct D twice_d(struct D x);
union U next_u(union U x);
struct M bump_m(double f, struct M x);
_Atomic(_Complex float) shift_cf(_Atomic(_Complex float) z, float k);
int scalars(_Atomic(int) i, _Atomic(double) d);
int sum_variadic(int n, ...);

#ifndef CALLER_ONLY
struct A add_a(struct A x, int k) { struct A r; r.v = x.v + k; return r; }
struct N swap_n(struct N x) { struct N r; r.a.v = x.b; r.b = x.a.v; return r; }
struct AR rotate_ar(int k, struct AR x) {
    struct AR r;
    r.v[0] = x.v[1] + k;
    r.v[1] = x.v[0];
    return r;
}
struct D twice_d(struct D x) { struct D r; r.d = x.d * 2; return r; }
union U next_u(union U x) { union U r; r.a = x.a + 1; return r; }
struct M bump_m(double f, struct M x) {
    struct M r;
    r.x = x.x + (long)f;
    r.c = x.c + 1;
    return r;
}
_Atomic(_Complex float) shift_cf(_Atomic(_Complex float) z, float k) { return z + k; }
int scalars(_Atomic(int) i, _Atomic(double) d) { return i + (int)d; }
int sum_variadic(int n, ...) {
    va_list ap;
    va_start(ap, n);
    int sum = 0;
    for (int i = 0; i < n; i++) {
        struct A a = va_arg(ap, struct A);
        struct N b = va_arg(ap, struct N);
        sum = sum * 1000 + a.v * 100 + b.a.v * 10 + b.b;
    }
    va_end(ap);
    return sum;
}
#endif

#ifndef CALLEE_ONLY
int main(void) {
    struct A a;
    a.v = 40;
    printf("add_a %d\n", add_a(a, 2).v);
    struct N n;
    n.a.v = 3;
    n.b = 4;
    struct N m = swap_n(n);
    printf("swap_n %d %d\n", m.a.v, m.b);
    struct AR r;
    r.v[0] = 5;
    r.v[1] = 6;
    struct AR s = rotate_ar(10, r);
    printf("rotate_ar %d %d\n", s.v[0], s.v[1]);
    struct D d;
    d.d = 1.25;
    printf("twice_d %g\n", twice_d(d).d);
    union U u;
    u.a = 8;
    printf("next_u %d\n", next_u(u).a);
    struct M x;
    x.x = 1000;
    x.c = 'a';
    struct M y = bump_m(7.0, x);
    printf("bump_m %ld %c\n", y.x, y.c);
    _Atomic(_Complex float) z = 0.5f;
    _Atomic(_Complex float) result = shift_cf(z, 1.0f);
    _Complex float w = result;
    printf("shift_cf %g %g\n", __real__ w, __imag__ w);
    printf("scalars %d\n", scalars(7, 3.0));
    struct A b;
    b.v = 2;
    printf("sum_variadic %d\n", sum_variadic(2, a, n, b, n));
    return 0;
}
#endif
