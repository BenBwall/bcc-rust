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

/* A later initializer that replaces the structure, or selects another
 * union member, discards the string; one written after it stands where
 * its own member begins. Optional braces may enclose the string. */
union V { struct A a; unsigned char bytes[16]; };
union P { struct A a; struct { int pad; struct A a; } b; };
union C other = { .a = { 1, "abcdef" }, .x = 2 };
union V again = { .a = { 1, "abcdef" }, .a = { 2 } };
union C back = { .a = { 1, "abcdef" }, .x = 2, .a = { 3, "xy" } };
union P moved = { .a = { 1, "abcdef" }, .b = { 2, { 3, "x" } } };
union C shorter = { .a.b = "abcdef", .a.b = "x" };
union C kept = { .a = { 1, "abcdef" }, .a.a = 9 };
union V braced = { { 4, { "abc" } } };
union C braced_designated = { .a.b = { "abcdef" } };

/* A copy leaves its union with the member its value selects; selecting
 * another replaces the union's bytes, the same one keeps them. */
union Q { struct A a; int n; char reserve[16]; };
struct R { union Q i; };
struct R copied = { .i = (union Q){ .n = 11 }, .i.a.b = "abc" };
struct R copied_same = { .i = (union Q){ .a = { 5 } }, .i.a.b = "abc" };
struct R copied_cast = { .i = (union Q)11, .i.a.b = "abc" };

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
    printf("other: %d\n", other.x);
    printf("again: %d %u %u\n", again.a.a, again.bytes[4], again.bytes[9]);
    printf("back: %d %s\n", back.a.a, back.a.b);
    printf("moved: %d %d %s\n", moved.b.pad, moved.b.a.a, moved.b.a.b);
    printf("shorter: %d %s\n", shorter.a.a, shorter.a.b);
    printf("kept: %d %s\n", kept.a.a, kept.a.b);
    printf("braced: %d %s\n", braced.a.a, braced.a.b);
    printf("braced_designated: %d %s\n", braced_designated.a.a, braced_designated.a.b);
    printf("sizes: %d %d %d %d\n", (int)sizeof b, (int)sizeof past, (int)sizeof last,
           (int)sizeof wrapped);
    printf("copied: %d %s %d %s %d %s\n", copied.i.a.a, copied.i.a.b, copied_same.i.a.a,
           copied_same.i.a.b, copied_cast.i.a.a, copied_cast.i.a.b);
    /* A nested member is bounded by the object's type, past which GCC
     * emits a longer string. */
    printf("object sizes: %d %d %d %d | %d %d | %d %d\n", (int)__builtin_object_size(b.a.b, 0),
           (int)__builtin_object_size(b.a.b, 1), (int)__builtin_object_size(&b.a.b[2], 2),
           (int)__builtin_object_size(b.a.b, 3), (int)__builtin_object_size(past.a.b, 1),
           (int)__builtin_dynamic_object_size(past.a.b, 3),
           (int)__builtin_object_size(last.a.b, 1), (int)__builtin_object_size(&last.a, 1));
}
#endif

int main(void) {
    printf("own: %d %s %d\n", own.a, own.b, (int)sizeof own);
    /* The object's own member is bounded by its storage through the
     * string, in every mode but Clang's mode 3. */
    printf("own sizes: %d %d %d %d %d %d\n", (int)__builtin_object_size(own.b, 0),
           (int)__builtin_object_size(own.b, 1), (int)__builtin_object_size(&own.b[1], 2),
           (int)__builtin_object_size(own.b, 3), (int)__builtin_dynamic_object_size(own.b, 1),
           (int)__builtin_object_size(&own, 1));
#ifndef __clang__
    nested();
#endif
    return 0;
}
