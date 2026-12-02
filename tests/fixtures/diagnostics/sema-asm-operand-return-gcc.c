// GCC's return-flow analysis does not read an asm statement's operands, so
// the `return` in the statement expression does not count and the function
// is said to fall off its end. Only Clang's identities read the operands,
// as Clang's graph holds them. GCC 14.2 says nothing here; that parity gap
// predates the Clang walk and this pins that the walk leaves it alone.
static int f(void) {
    __asm__ ("" : : "r" (({ return 1; 0; })));
}
int g(void) { return f(); }
