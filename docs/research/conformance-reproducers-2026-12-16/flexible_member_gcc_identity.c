/* F4: a record with a flexible array member under the GCC identity. GCC
 * (since 4.4) passes `struct F` in %xmm0 by its float member; bcc passed
 * it on the stack, as Clang does:
 *   gcc -DCALLEE -c flexible_member_gcc_identity.c -o callee.o
 *   bcc-rust --compiler-identity=gcc -c flexible_member_gcc_identity.c -o caller.o
 *   gcc callee.o caller.o -o p && ./p      # GCC prints "1.5 2.5"; bcc's call gave garbage */
#include <stdio.h>
struct F { float f; double tail[]; };
void take(struct F x, double d);
#ifdef CALLEE
void take(struct F x, double d) { printf("%g %g\n", x.f, d); }
#else
int main(void) { struct F f; f.f = 1.5f; take(f, 2.5); return 0; }
#endif
