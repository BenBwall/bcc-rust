/* L1 (left): `#pragma ms_struct on` is accepted and ignored, so the record
 * keeps System V bit-field layout. Clang applies Microsoft layout on every
 * target and prints 4; bcc prints 3 (from llvm-test-suite
 * UnitTests/ms_struct-bitfield-init-1.c). The `ms_struct` attribute works. */
#include <stdio.h>
#pragma ms_struct on
struct S { char foo : 4; short : 0; char bar; };
#pragma ms_struct off
int main(void) { printf("%zu\n", sizeof(struct S)); return 0; }
