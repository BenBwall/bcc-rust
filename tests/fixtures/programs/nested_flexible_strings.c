/* A string that initializes the flexible array member of a structure
 * nested in a static object (GNU). GCC accepts it wherever no array holds
 * the structure and writes the string where the member begins: inside the
 * object where it fits (gcc.c-torture/execute/pr28865.c is `b` and `c`),
 * past its end where it does not. Clang refuses every such initializer, so
 * it builds only the common part. */
#include <stdio.h>
#include <string.h>

struct A { int a; char b[]; };
static struct A own = { 1, "own" };

#ifndef __clang__
union B { struct A a; char b[sizeof(struct A) + 31]; };
union B b = { { 1, "123456789012345678901234567890" } };
union B c = { { 2, "123456789012345678901234567890" } };
union C { struct A a; int x; };
union C past = { { 3, "0123456789" } };
int after_past = 0x55aa55aa;
union D { int x; struct A a; };
union D designated = { .a = { 4, "xyz" } };
struct N { int n; struct A a; };
struct N last = { 5, { 6, "nested" } };
struct W { int w; union B u; };
static struct W wrapped = { 7, { { 8, "wrapped-and-longer-than-the-union-member-of-36-bytes" } } };
union B elided = { 9, "elided" };
union B empty = { { 10, "" } };
union O { union B u; long l; };
union O unions = { { { 11, "union-in-union" } } };

static void nested(void) {
    static union C local = { { 12, "static-local" } };
    printf("b: %d %s\n", b.a.a, b.a.b);
    printf("c: %d %s %d\n", c.a.a, c.b + 4, (int)(c.b - (char *)&c));
    printf("past: %d %s %x\n", past.a.a, past.a.b, (unsigned)after_past);
    printf("designated: %d %s\n", designated.a.a, designated.a.b);
    printf("last: %d %d %s\n", last.n, last.a.a, last.a.b);
    printf("wrapped: %d %d %s\n", wrapped.w, wrapped.u.a.a, wrapped.u.a.b);
    printf("elided: %d %s\n", elided.a.a, elided.a.b);
    printf("empty: %d %d\n", empty.a.a, (int)strlen(empty.a.b));
    printf("unions: %d %s\n", unions.u.a.a, unions.u.a.b);
    printf("local: %d %s\n", local.a.a, local.a.b);
    printf("sizes: %d %d %d %d\n", (int)sizeof b, (int)sizeof past, (int)sizeof last,
           (int)sizeof wrapped);
}
#endif

int main(void) {
    printf("own: %d %s %d\n", own.a, own.b, (int)sizeof own);
#ifndef __clang__
    nested();
#endif
    return 0;
}
