/* F1: a record with an _Atomic member, returned by value (System V,
 * Clang identity). Clang returns it through a hidden pointer (its
 * X86_64ABIInfo::classify has no case for an atomic type, so MEMORY);
 * before the fix bcc returned it in %eax. Build the two halves with
 * different compilers:
 *   clang -DCALLEE -c atomic_member_record_return.c -o callee.o
 *   bcc-rust -c atomic_member_record_return.c -o caller.o
 *   clang callee.o caller.o -o p && ./p      # Clang prints 77; bcc's caller crashed */
#include <stdio.h>
struct A { _Atomic(int) v; };
struct A make(void);
#ifdef CALLEE
struct A make(void) { struct A r; r.v = 77; return r; }
#else
int main(void) { struct A a = make(); printf("%d\n", a.v); return 0; }
#endif
