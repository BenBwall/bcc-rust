// GNU global register variables under Clang's identity: Clang 23.1.5
// takes only the registers x86-64 never allocates, the stack and frame
// pointers under their 64- and 32-bit names, for an integer or a pointer
// of the register's size, and ignores an initializer. Clang names the
// register in its errors, points at the type for an unsupported one, and
// says "illegal storage class on file-scoped variable" and "address of
// register variable requested".
register long a __asm__("rsp");
register int b __asm__("ebp");
register long *c __asm__("rbp") = 0;
register long d __asm__("r15");
register long e __asm__("rbx");
register long double f __asm__("st");
register long g __asm__("nope");
register int h __asm__("rsp");
register struct { long m; } i __asm__("rbp");
register long j;
long *address(void) { return &a; }
