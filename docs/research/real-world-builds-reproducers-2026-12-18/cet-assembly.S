/* An assembly source that marks itself for Control-flow Enforcement through
   <cet.h>, as libsodium's do. With Clang 23:

     clang -fcf-protection -c cet-assembly.S && readelf -n cet-assembly.o

   lists `x86 feature: IBT, SHSTK`: Clang defines __CET__ while
   preprocessing the file. bcc --clang-mode -fcf-protection hands the file to
   the bundled assembler without the option, so __CET__ is undefined, the
   macro below is empty, and the object has no such note (the same on main). */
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
