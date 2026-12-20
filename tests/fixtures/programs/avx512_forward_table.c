/* A `static` function passing a 64-byte vector, called through a table
 * its forward declaration fills before its definition: the call through
 * the table and the definition must agree on the convention. Prints
 * "5 10", as the pinned Clang's build does. */
#include <stdio.h>
typedef int V __attribute__((vector_size(64)));
static V f(V);
static V (*volatile tbl[])(V) = { f };
static __attribute__((noinline)) V f(V x) { return x + 1; }
int main(void) {
    V a = {4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9};
    V r = tbl[0](a);
    printf("%d %d\n", r[0], r[15]);
    return 0;
}
