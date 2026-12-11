// GNU global register variables under GCC's identity (GCC manual, "Global
// Register Variables"): GCC 13.3 takes any register a variable can live
// in, warns for one a call may change and for one two variables name,
// and refuses an initializer, an x87 stack register, a name that is no
// register and a declaration without one. Its carets and words differ:
// it points at the declaration for the initializer, the stack register
// and the address, names the variable in the shared-register warning
// with a note at the other one, and says "register name not specified"
// and "address of global register variable requested".
register long a __asm__("r15");
register long b __asm__("rax");
register long c __asm__("r15");
register long d __asm__("r14") = 3;
register long double e __asm__("st");
register long f __asm__("nope");
register long g __asm__("flags");
register long h;
register long i __asm__("rsp");
register long a;
long *address(void) { return &a; }
long value(void) { extern long a; return a + i; }
