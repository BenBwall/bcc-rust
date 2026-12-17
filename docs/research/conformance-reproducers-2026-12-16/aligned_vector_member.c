/* F3: `aligned` after a vector member's declarator lowered the vector's
 * alignment. Clang and GCC print "64 32"; bcc printed "40 8", so the
 * record's size, its later members and how it is passed all differed. */
#include <stdio.h>
#include <stddef.h>
typedef double V __attribute__((vector_size(32)));
struct Q { char c; V v __attribute__((aligned(8))); };
int main(void) { printf("%zu %zu\n", sizeof(struct Q), offsetof(struct Q, v)); return 0; }
