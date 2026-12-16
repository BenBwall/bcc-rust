/* F2: bcc-rust -std=c89 -fsyntax-only c89_system_header_line_comment.c
 * failed in bcc's own bundled <tgmath.h> ("expected a declaration, found
 * `/`" at its `// promotion` comment) under both identities; GCC and Clang
 * accept it. Freestanding form: -std=c89 -ffreestanding -nostdlibinc with
 * <cpuid.h>. Under the GCC identity <x86intrin.h> then failed on
 * xmmintrin.h's hexadecimal floating constants (F2b). */
#include <tgmath.h>
int c89_system_header_line_comment;
