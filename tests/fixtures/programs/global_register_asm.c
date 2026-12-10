/* GNU global register variables in `asm` statements (GCC manual, "Global
   Register Variables"), as GCC 13.3 compiles them at -O0 and -O2.  A
   variable that is an operand is its register, so the template may name
   either; a local register variable in the register is the same register.
   With -DBORROW the variable is in `%rbx`, which the constraint `b` names
   for other values: GCC keeps the variable's value over such a statement.
   `main` saves and restores the register, since its caller expects it
   preserved. */
int printf(const char *, ...);

#ifdef BORROW
#define R1 "rbx"
#else
#define R1 "r12"
#endif

register long x asm(R1);
extern long x;

/* The variable as an in-out, an output and an input operand. */
__attribute__((noinline)) static void operands(void) {
  long out;
  x = 10;
  asm volatile("movq $11, %0; movq %%" R1 ", %1" : "+&r"(x), "=r"(out));
  printf("%ld %ld\n", x, out);
  asm volatile("movq $12, %0" : "=r"(x));
  asm volatile("leaq 1(%%" R1 "), %0" : "=r"(out) : "r"(x));
  printf("%ld %ld\n", x, out);
  asm volatile("leaq 3(%1), %0" : "=a"(x) : "0"(out));
  printf("%ld\n", x);
  asm volatile("incq %0" : "+r"((x)));
  printf("%ld\n", x);
  /* The tied input needs the output's register and the other input is
     the variable's, so the sum is formed elsewhere and then assigned. */
  out = 30;
  asm volatile("addq %1, %0" : "=r"(x) : "r"(x), "0"(out));
  printf("%ld\n", x);
}

/* A local register variable in the register shares it.  (What the global
   variable reads between the local one's assignment and the statement
   differs between GCC's -O0 and -O2, so that is not printed.) */
__attribute__((noinline)) static void shared(void) {
  register long t asm(R1);
  x = 10;
  t = 7;
  asm volatile("incq %0" : "+r"(t));
  printf("%ld %ld\n", x, t);
}

#ifdef BORROW
/* `b` takes `%rbx` for another value and gives it back. */
__attribute__((noinline)) static long borrowed_in_a_callee(long in) {
  long out;
  asm volatile("lea 1(%1), %0" : "=b"(out) : "b"(in));
  return out;
}

__attribute__((noinline)) static void borrowed(void) {
  long in = 5, out;
  x = 10;
  asm volatile("lea 1(%1), %0" : "=r"(out) : "b"(in));
  printf("%ld %ld\n", x, out);
  asm volatile("lea 1(%%rbx,%1), %0" : "=b"(out) : "r"(in));
  printf("%ld %ld\n", x, out);
  out = borrowed_in_a_callee(4);
  printf("%ld %ld\n", x, out);
  asm volatile("lea 2(%1), %0" : "=r"(x) : "b"(in));
  printf("%ld\n", x);
  asm volatile("incq %0" : "+b"(x));
  printf("%ld\n", x);
}
#endif

int main(void) {
  long saved = x;
  operands();
  shared();
#ifdef BORROW
  borrowed();
#endif
  x = saved;
  return 0;
}
