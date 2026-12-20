/* An assembly source that marks itself for Control-flow Enforcement through
   <cet.h>, as libsodium's do. With Clang 23:

     clang -fcf-protection -c cet-assembly.S && readelf -n cet-assembly.o

   lists `x86 feature: IBT, SHSTK`: Clang defines __CET__ while
   preprocessing the file. bcc --clang-mode -fcf-protection handed the file to
   the bundled assembler without the option, so __CET__ was undefined, the
   macro below empty, and the object had no such note; it now passes the
   option on (L7). */
#include <cet.h>
	.text
	.globl	answer
	.type	answer, @function
answer:
	_CET_ENDBR
	movl	$42, %eax
	ret
	.size	answer, .-answer
	.section	.note.GNU-stack,"",@progbits
