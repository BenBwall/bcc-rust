//! GNU assembly statements inside functions, compiled and run on the host
//! through LLVM and the native back end: `rdtsc`, `cpuid`, register,
//! memory, immediate, matching and flag operands, aggregates in registers,
//! clobbers, x87 stack operands, a memory barrier and `asm goto`. Direct native
//! objects and the interpreter refuse assembly.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output and temporary files."
)]
mod tests {
    use std::{
        path::PathBuf,
        process::{
            Command,
            Output,
        },
        sync::atomic::{
            AtomicU32,
            Ordering,
        },
    };

    use crate::native::run_native;

    /// Exits with 0, or with the number of the first check that fails. The
    /// 64-bit operands are `long long`, which `long` is not on Windows.
    const PROGRAM: &str = r#"
/* GCC and Clang announce the `=@ccCOND` outputs `equal` uses. */
#ifndef __GCC_ASM_FLAG_OUTPUTS__
#error "no flag outputs"
#endif
static unsigned long long rdtsc(void) {
    unsigned lo, hi;
    __asm__ __volatile__("rdtsc" : "=a"(lo), "=d"(hi));
    return ((unsigned long long)hi << 32) | lo;
}
static void cpuid(unsigned leaf, unsigned *a, unsigned *b, unsigned *c, unsigned *d) {
    __asm__ volatile("cpuid" : "=a"(*a), "=b"(*b), "=c"(*c), "=d"(*d) : "a"(leaf), "c"(0));
}
static int add(int x, int y) { __asm__("addl %1, %0" : "+r"(x) : "g"(y)); return x; }
static int add_immediate(int x) {
    __asm__("addl %[imm], %[x]" : [x] "+r"(x) : [imm] "i"(42) : "cc");
    return x;
}
static int in_memory(void) { int m = 5; __asm__("addl $10, %0" : "+m"(m)); return m; }
static int load(const int *p) { int r; __asm__("movl %1, %0" : "=r"(r) : "m"(*p)); return r; }
static int matching(int a) { int r; __asm__("leal 7(%1), %0" : "=r"(r) : "0"(a), "r"(a)); return r; }
static long widened(short s) { long r; __asm__("" : "=r"(r) : "0"(s)); return r; }
static int equal(int a, int b) { int eq; __asm__("cmpl %2, %1" : "=@ccz"(eq) : "r"(a), "r"(b)); return eq; }
static double fadd(double a, double b) { __asm__("addsd %1, %0" : "+x"(a) : "x"(b)); return a; }
static long long swapped(long long v) { __asm__("bswap %0" : "+r"(v)); return v; }
static unsigned char high(unsigned v) { unsigned char r; __asm__("movb %h1, %0" : "=q"(r) : "Q"(v)); return r; }
static int doubled(int x) {
    int r;
    __asm__("movl %1, %%ecx\n\taddl %%ecx, %%ecx\n\tmovl %%ecx, %0" : "=r"(r) : "r"(x) : "ecx");
    return r;
}
static int early(int x) {
    int r;
    __asm__("movl $1, %0\n\taddl %1, %0" : "=&r"(r) : "r"(x));
    return r;
}
static int counter;
static void increment(void) { __asm__("incl %0" : "+m"(counter)); }
static int flag;
static int barrier(void) { flag = 1; __asm__ volatile("" ::: "memory"); return flag; }
static int sign(int x) {
    __asm__ goto("testl %0, %0\n\tjz %l[zero]\n\tjs %l[negative]" :: "r"(x) : "cc" : zero, negative);
    return 1;
zero:
    return 0;
negative:
    return -1;
}
static int all_clobbered(int x) {
    if (x)
        __asm__ goto("jmp %l[taken]" ::: "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "r8", "r9",
                     "r10", "r11", "r12", "r13", "r14", "r15", "cc" : taken);
    return 0;
taken:
    return 1;
}
static int internal_target;
static int dialect(void) { int r; __asm__("{movl $1, %0|mov %0, 2}" : "=r"(r)); return r; }
static int dialect_add(int x) { __asm__("{addl %1, %0|add %0, %z1%1}" : "+r"(x) : "i"(1)); return x; }
static int bare(void) { int r; __asm__("movl $%c1, %0" : "=r"(r) : "i"(42)); return r; }
static int *symbol(void) {
    int *p;
    __asm__("leaq %P1(%%rip), %0" : "=r"(p) : "i"(&internal_target));
    return p;
}
static int alternatives(void) {
    int x, y;
    __asm__("movl $1, %%eax\n\tmovl $2, %%ebx\n\tmovl %%eax, %0\n\tmovl %%ebx, %1"
            : "=a,b"(x), "=b,a"(y));
    return x * 10 + y;
}
static int wide_match(long long x, long long *result) {
    int out;
    __asm__("movq %q2, %1; movl $1, %0" : "=a"(out), "=&r"(*result) : "0"(x));
    return out;
}
static int wide_flag(int a) {
    __int128 eq = -1;
    __asm__("testl %1, %1" : "=@ccz"(eq) : "r"(a));
    return eq == 1;
}
static int sse_high(long long x) {
    int y;
    __asm__("psrlq $32, %0" : "=x"(y) : "0"(x));
    return y;
}
static int suffix(long long x) {
    int y;
    __asm__("mov%z0 $1, %0" : "=a"(y) : "0"(x));
    return y;
}
static double x87_copy(double in) {
    double out;
    __asm__("fld%z1 %1\n\tfstp%z0 %0" : "=m"(out) : "m"(in));
    return out;
}
static float x87_copy_float(float in) {
    float out;
    __asm__("fld%z1 %1\n\tfstp%z0 %0" : "=m"(out) : "m"(in));
    return out;
}
struct counter { int value; };
static int increment_struct(void) {
    struct counter c = {41};
    __asm__("inc%z0 %0" : "+m"(c));
    return c.value;
}
static int unique(void) {
    int r;
    __asm__("jmp 1f\n1:\tmovl $%=, %0" : "=r"(r));
    return r >= 0;
}
int main(void) {
    unsigned long long t0 = rdtsc(), t1 = rdtsc();
    unsigned a, b, c, d;
    int value = 99;
    if (t1 < t0) return 1;
    cpuid(0, &a, &b, &c, &d);
    if (b == 0 && c == 0 && d == 0) return 2;
    if (add(3, 4) != 7) return 3;
    if (add_immediate(1) != 43) return 4;
    if (in_memory() != 15) return 5;
    if (load(&value) != 99) return 6;
    if (matching(10) != 17) return 7;
    if (widened(-3) != -3) return 8;
    if (equal(3, 3) != 1 || equal(3, 4) != 0) return 9;
    if (fadd(1.5, 2.25) != 3.75) return 10;
    if (swapped(0x0102030405060708LL) != 0x0807060504030201LL) return 11;
    if (high(0x1234) != 0x12) return 12;
    if (doubled(21) != 42) return 13;
    if (early(41) != 42) return 14;
    increment(); increment();
    if (counter != 2) return 15;
    if (barrier() != 1) return 16;
    if (sign(0) != 0 || sign(5) != 1 || sign(-5) != -1) return 17;
    if (!unique()) return 18;
    if (all_clobbered(1) != 1 || all_clobbered(0) != 0) return 19;
    if (dialect() != 1 || dialect_add(41) != 42) return 20;
    if (bare() != 42) return 21;
    if (symbol() != &internal_target) return 22;
    if (alternatives() != 12) return 23;
    long long whole = 0;
    if (wide_match(0x100000002LL, &whole) != 1 || whole != 0x100000002LL) return 24;
    if (!wide_flag(0) || wide_flag(1)) return 25;
    if (sse_high(0x500000007LL) != 5) return 26;
    if (suffix(0x700000000LL) != 1) return 27;
    if (x87_copy(2.5) != 2.5 || x87_copy_float(1.25f) != 1.25f) return 28;
    if (increment_struct() != 42) return 29;
    return 0;
}
"#;

    /// The host target the program runs on, if any.
    fn host() -> Option<&'static str> {
        if !cfg!(target_arch = "x86_64") {
            return None;
        }
        if cfg!(all(windows, target_env = "gnu")) {
            Some("--target=x86_64-w64-windows-gnu")
        } else if cfg!(all(windows, target_env = "msvc")) {
            Some("--target=x86_64-pc-windows-msvc")
        } else if cfg!(all(target_os = "linux", target_env = "musl")) {
            Some("--target=x86_64-unknown-linux-musl")
        } else if cfg!(target_os = "linux") {
            Some("--target=x86_64-unknown-linux-gnu")
        } else {
            None
        }
    }

    #[test]
    fn programs_run_every_operand_kind_on_both_back_ends() {
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        for flags in [
            &["--backend=llvm"][..],
            &["--backend=llvm", "-O2"][..],
            &["--backend=llvm", "--opt=bcc"][..],
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"][..],
        ] {
            let executable = temporary("inline-asm.exe");
            let built = bcc(
                PROGRAM,
                &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
            );
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// A string literal, and any array of static storage duration, decays
    /// to an address constant (C99 6.6p9), which `i` takes as a symbolic
    /// immediate, as GCC and Clang take it: TCC's `tests/tcctest.c` names
    /// one in `%c0`.
    #[test]
    fn static_arrays_are_symbolic_immediates() {
        let source = "static const char table[] = \"table\";\nconst char *literal(void) { const \
                      char *r; __asm__(\"leaq %c1(%%rip), %0\" : \"=r\"(r) : \"i\"(\"A \
                      string\")); return r; }\nconst char *array(void) { const char *r; \
                      __asm__(\"leaq %c1(%%rip), %0\" : \"=r\"(r) : \"i\"(table)); return r; \
                      }\nint main(void) { const char *l = literal(); return l[0] != 'A' || l[7] \
                      != 'g' || l[8] != 0 || array() != table; }\n";
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        for flags in [
            &["--backend=llvm"][..],
            &["--backend=llvm", "-O2"][..],
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"][..],
        ] {
            for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
                let executable = temporary("inline-asm-static-array.exe");
                let built = bcc(
                    source,
                    &[
                        &[target, identity, "-o", executable.to_str().unwrap()][..],
                        flags,
                    ]
                    .concat(),
                );
                assert!(
                    built.status.success(),
                    "{identity} {flags:?}: {}",
                    text(&built.stderr)
                );
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{identity} {flags:?}");
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// musl's x86-64 `long double` math: `t` (the x87 stack top) written and
    /// read, `u` (`%st(1)`), `f` (any x87 register), a `"st"` clobber that
    /// says the template pops the input, and `double` and `float` operands.
    /// GNU extension: GCC manual, "Machine Constraints", x86 family.
    const X87_PROGRAM: &str = r#"
static long double fabs_x87(long double x) { __asm__ ("fabs" : "+t"(x)); return x; }
static long double sqrt_x87(long double x) { __asm__ ("fsqrt" : "+t"(x)); return x; }
static long double fmod_x87(long double x, long double y) {
    unsigned short status;
    do __asm__ ("fprem; fnstsw %%ax" : "+t"(x), "=a"(status) : "u"(y)); while (status & 0x400);
    return x;
}
static long long llrint_x87(long double x) {
    long long r; __asm__ ("fistpll %0" : "=m"(r) : "t"(x) : "st"); return r;
}
static long double add_x87(long double a, long double b) {
    __asm__ ("fadd %1, %0" : "+t"(a) : "f"(b)); return a;
}
static double sqrt_double(double x) { __asm__ ("fsqrt" : "+t"(x)); return x; }
static float fabs_float(float x) { __asm__ ("fabs" : "+t"(x)); return x; }
int main(void) {
    if (fabs_x87(-2.5L) != 2.5L) return 1;
    long double root = sqrt_x87(2.0L);
    if (root * root < 1.999999999L || root * root > 2.000000001L) return 2;
    if (fmod_x87(10.5L, 3.0L) != 1.5L) return 3;
    if (llrint_x87(-7.5L) != -8 || llrint_x87(1e15L + 0.5L) != 1000000000000000LL) return 4;
    if (add_x87(1.25L, 2.5L) != 3.75L) return 5;
    if (sqrt_double(9.0) != 3.0 || fabs_float(-1.25f) != 1.25f) return 6;
    return 0;
}
"#;

    /// GCC's register-stack rules, one function each: which inputs the
    /// template pops, `f` inputs, outputs in `%st` and `%st(1)`, operands of
    /// the three floating types, scratch clobbers, and `asm goto`. Each
    /// check passes under GCC 13.3 at `-O0` to `-O3` (with
    /// `-DGCC_LEAKS_ON_THE_JUMP_PATH`). Exits with 0, or with the number of
    /// the first check that fails.
    /// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
    const X87_RULES_PROGRAM: &str = r#"
#define NI __attribute__ ((noinline))
/* A tied input is popped and its output pushed. */
NI static double sqrt_d (double x) { double r; __asm__ ("fsqrt" : "=t" (r) : "0" (x)); return r; }
NI static float sqrt_f (float x) { float r; __asm__ ("fsqrt" : "=t" (r) : "0" (x)); return r; }
NI static long double sqrt_l (long double x) { long double r; __asm__ ("fsqrt" : "=t" (r) : "0" (x)); return r; }
/* glibc's shape: both inputs popped, one by its tie and one by the clobber. */
NI static long double atan2_l (long double y, long double x)
{ long double r; __asm__ __volatile__ ("fpatan" : "=t" (r) : "0" (x), "u" (y) : "st(1)"); return r; }
NI static double div_d (double a, double b)
{ double r; __asm__ ("fdivrp %[top], %[next]" : [res] "=t" (r) : [top] "0" (a), [next] "u" (b) : "st(1)"); return r; }
/* One input popped by the template, the other by the compiler. */
NI static int above_pop1 (double a, double b)
{ unsigned char r; __asm__ ("fucomip %%st(1), %%st\n\tseta %0" : "=q" (r) : "t" (a), "u" (b) : "st", "cc"); return r; }
/* No input popped by the template; operands of three types. */
NI static int above_pop0 (long double a, float b)
{ unsigned char r; __asm__ ("fucomi %%st(1), %%st\n\tseta %0" : "=q" (r) : "t" (a), "u" (b) : "cc"); return r; }
NI static int above_flag (double a, double b)
{ int r; __asm__ ("fucomi %2, %1" : "=@cca" (r) : "t" (a), "u" (b)); return r; }
/* `f` inputs lie below the others; the template names each by `%N`. */
NI static double f_in (double x)
{ double r; __asm__ ("fld %1\n\tfsqrt" : "=&t" (r) : "f" (x)); return r; }
NI static double f_add (double a, float b)
{ double r; __asm__ ("fadd %2, %0" : "=t" (r) : "0" (a), "f" (b)); return r; }
NI static double f_pick (double a, float b, long double c, int which)
{
  double r;
  if (which == 0) __asm__ ("fld %1" : "=&t" (r) : "f" (a), "f" (b), "f" (c));
  else if (which == 1) __asm__ ("fld %2" : "=&t" (r) : "f" (a), "f" (b), "f" (c));
  else __asm__ ("fld %3" : "=&t" (r) : "f" (a), "f" (b), "f" (c));
  return r;
}
NI static double f_below (double a, double b, double c, double d, int which)
{
  double r;
  if (which == 0) __asm__ ("fld %3\n\tfstpl %0" : "=m" (r) : "f" (a), "u" (b), "f" (c), "t" (d));
  else __asm__ ("fld %1\n\tfstpl %0" : "=m" (r) : "f" (a), "u" (b), "f" (c), "t" (d));
  return r;
}
/* Two outputs: the second is in %st(1) after the statement. */
NI static void xtract (double x, double *m, double *e)
{ double mm, ee; __asm__ ("fxtract" : "=t" (mm), "=u" (ee) : "0" (x)); *m = mm; *e = ee; }
NI static void swap (double a, long double b, double *x, long double *y)
{ double xx; long double yy; __asm__ ("fxch" : "=t" (xx), "=u" (yy) : "0" (a), "1" (b)); *x = xx; *y = yy; }
/* Outputs without inputs are pushed by the statement. */
NI static void consts (float *a, double *b)
{ float aa; double bb; __asm__ ("fld1\n\tfldz" : "=t" (bb), "=u" (aa)); *a = aa; *b = bb; }
NI static double store_pop (long double x)
{ double d; __asm__ ("fstpl %0" : "=m" (d) : "t" (x) : "st"); return d; }
NI static double store_keep (long double x)
{ double d; __asm__ ("fstl %0" : "=m" (d) : "t" (x)); return d; }
NI static int to_int (double x)
{ int i; __asm__ ("fistpl %0" : "=m" (i) : "t" (x) : "st"); return i; }
NI static int status (double x)
{ unsigned short sw; __asm__ ("fxam\n\tfnstsw %0" : "=a" (sw) : "t" (x)); return sw & 0x4500; }
/* Clobbers below the operands are scratch registers. */
NI static double scratch (double x)
{ double r; __asm__ ("fld1\n\tfaddp\n\tfsqrt" : "=t" (r) : "0" (x) : "st(7)", "st(6)"); return r; }
NI static double scale (double x, double n)
{ double r; __asm__ ("fscale" : "=t" (r) : "0" (x), "u" (n)); return r; }
NI static double three (double a, double b, double c)
{ double r; __asm__ ("faddp\n\tfmul %%st(1), %%st" : "=t" (r) : "0" (a), "u" (b), "f" (c) : "st(1)"); return r; }
NI static long double update (long double a, long double b)
{ __asm__ ("fadd %1, %0" : "+t" (a) : "f" (b)); return a; }
/* Every path of an `asm goto` leaves the stack as the statement found it. */
NI static int is_nan (double x)
{
  __asm__ goto ("fucomi %%st, %%st\n\tjp %l1" : : "t" (x) : "cc" : nan);
  return 0;
 nan:
  return 1;
}
int main (void)
{
  double m, e, x; long double y; float a; double b; int i;
  /* An unbalanced stack overflows within eight statements. */
  for (i = 0; i < 20; i++)
    {
      if (sqrt_d (4.0) != 2.0 || sqrt_f (9.0f) != 3.0f || sqrt_l (16.0L) != 4.0L) return 1;
      if (atan2_l (0.0L, 1.0L) != 0.0L || atan2_l (1.0L, 1.0L) * 4 < 3.14159L
          || atan2_l (1.0L, 1.0L) * 4 > 3.1416L) return 2;
      if (div_d (2.0, 8.0) != 4.0) return 3;
      if (above_pop1 (2.0, 1.0) != 1 || above_pop1 (1.0, 2.0) != 0) return 4;
      if (above_pop0 (2.0L, 1.0f) != 1 || above_pop0 (1.0L, 2.0f) != 0) return 5;
      if (above_flag (2.0, 1.0) != 1 || above_flag (1.0, 2.0) != 0) return 6;
      if (f_in (9.0) != 3.0 || f_add (1.5, 2.25f) != 3.75) return 7;
      if (f_pick (1, 2, 3, 0) != 1 || f_pick (1, 2, 3, 1) != 2 || f_pick (1, 2, 3, 2) != 3) return 8;
      if (f_below (1, 2, 3, 4, 0) != 3 || f_below (1, 2, 3, 4, 1) != 1) return 9;
      xtract (10.0, &m, &e);
      if (m != 1.25 || e != 3.0) return 10;
      swap (1.0, 2.0L, &x, &y);
      if (x != 2.0 || y != 1.0L) return 11;
      consts (&a, &b);
      if (a != 1.0f || b != 0.0) return 12;
      if (store_pop (0.5L) != 0.5 || store_keep (0.25L) != 0.25) return 13;
      if (to_int (41.7) != 42) return 14;
      if (status (1.0) != 0x400 || status (0.0) != 0x4000) return 15;
      if (scratch (8.0) != 3.0 || scale (3.0, 4.0) != 48.0) return 16;
      if (three (2.0, 3.0, 4.0) != 20.0) return 17;
      if (update (1.25L, 2.5L) != 3.75L) return 18;
      if (is_nan (1.0)) return 19;
    }
  /* GCC 13 pops the input on the fall-through path only, so its stack
     overflows here; bcc pops it on both paths. */
#ifndef GCC_LEAKS_ON_THE_JUMP_PATH
  for (i = 0; i < 20; i++)
    if (!is_nan (__builtin_nan ("")) || sqrt_d (4.0) != 2.0) return 20;
#endif
  return 0;
}
"#;

    /// LLVM gets Clang's x87 constraints, with the clobbers register by
    /// register; the native back end pushes the inputs, names each operand
    /// by its stack position and pops what the template leaves.
    #[test]
    fn x87_stack_operands_run_on_both_back_ends() {
        let output = bcc(
            "long double f(long double x, long double y) { __asm__(\"fprem\" : \"+t\"(x) : \
             \"u\"(y), \"f\"(y)); return x; }",
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let llvm = text(&output.stdout);
        assert!(llvm.contains("\"={st},{st(1)},f,0,~{dirflag}"), "{llvm}");
        // A clobbered register that holds an input is popped by the
        // assembly; only the named register is clobbered.
        let output = bcc(
            "int f(double a, double b) { int r; __asm__(\"fucomip %%st(1), %%st\" : \"=@cca\"(r) \
             : \"t\"(a), \"u\"(b) : \"st\"); return r; }",
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let llvm = text(&output.stdout);
        assert!(
            llvm.contains("~{st(0)}") && !llvm.contains("~{st(1)}"),
            "{llvm}"
        );
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        for program in [X87_PROGRAM, X87_RULES_PROGRAM] {
            for flags in [
                &["--backend=llvm"][..],
                &["--backend=llvm", "-O2"][..],
                &["--backend=llvm", "--opt=bcc"][..],
                &["--backend=native"][..],
                &["--backend=native", "--opt=bcc"][..],
                &["--backend=native", "--compiler-identity=gcc"][..],
            ] {
                let executable = temporary("x87-asm.exe");
                let built = bcc(
                    program,
                    &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
                );
                assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{flags:?}");
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// Statements whose x87 stack was left unbalanced, or which GCC takes
    /// and bcc refused. Each runs 10,000 times, since a register leaked or
    /// popped twice shows only once the eight are used up, and prints its
    /// sum and the invalid-operation and stack-fault bits of the x87
    /// status word (Intel SDM Vol. 1, 8.1.3: IE is bit 0, SF bit 6).
    ///
    /// - `alt_store`: the first alternative would put the output in the
    ///   clobbered `%st`; GCC 13.3 and Clang 23 take the memory output.
    /// - `duplicate`: one value in `%st` twice, which GCC 13.3 accepts at `-O2`
    ///   (not at `-O0`) and Clang 23 always.
    /// - `scratch`: a scratch clobber below two inputs the template leaves,
    ///   which LLVM takes only with all eight registers clobbered.
    /// - `scratch_equal`: the same clobber below one value in `%st` twice.
    /// - `pushed`: `asm goto` whose output is on the stack on every path and
    ///   read at the label, as GCC 13.3 compiles it.
    const X87_BALANCE_PROGRAM: &str = r##"
#include <stdio.h>
#define NI __attribute__ ((noinline))
NI static double alt_store (double a)
{ double s; __asm__ volatile ("fstpl %0" : "=t,m" (s) : "t,t" (a) : "st"); return s; }
NI static double duplicate (double a)
{ double s; __asm__ volatile ("# %2\n\tfstl %0" : "=m" (s) : "t" (a), "t" (a)); return s; }
NI static double scratch (double a, double b)
{ double s; __asm__ volatile ("fld1; faddp; fstl %0" : "=m" (s) : "t" (a), "u" (b) : "st(7)"); return s; }
NI static double scratch_equal (double a)
{ double s; __asm__ volatile ("# %2\n\tfld1; faddp; fstl %0" : "=m" (s) : "t" (a), "t" (a) : "st(7)"); return s; }
NI static double pushed (int take)
{
  double x;
  __asm__ goto ("fld1; test %1,%1; jne %l[skip]" : "=t" (x) : "r" (take) : "cc" : skip);
  return x;
 skip:
  return x + 1;
}
static int status (void)
{ unsigned short sw; __asm__ volatile ("fnstsw %0" : "=a" (sw)); return sw & 0x41; }
int main (void)
{
  double sums[5] = { 0, 0, 0, 0, 0 };
  int i;
  __asm__ volatile ("fnclex");
  for (i = 0; i < 10000; i++)
    {
      sums[0] += alt_store (2);
      sums[1] += duplicate (2);
      sums[2] += scratch (2, 3);
      sums[3] += pushed (i & 1);
      sums[4] += scratch_equal (2);
    }
  printf ("%g %g %g %g %g %d\n", sums[0], sums[1], sums[2], sums[3], sums[4], status ());
  return 0;
}
"##;

    /// `asm goto` whose template jumps to its label before it pushes the
    /// output, which that path does not read (GCC manual, "Goto Labels":
    /// "If you don't set up the output on given path and never use it on
    /// this path, it is okay"). GCC 13.3 and the LLVM back end pop the
    /// output on that path too, from an empty stack; the native back end
    /// pops it only when `%st` holds a value. Prints the fall-through
    /// count and the sum of the status bits seen at the label.
    const X87_GOTO_PROGRAM: &str = r#"
#include <stdio.h>
__attribute__ ((noinline)) static int check (int take)
{
  double x;
  unsigned short status;
  __asm__ volatile ("fnclex");
  __asm__ goto ("test %1,%1; jne %l[skip]; fld1" : "=t" (x) : "r" (take) : "cc" : skip);
  return x == 1.0 ? 1 : -1;
 skip:
  __asm__ volatile ("fnstsw %0" : "=a" (status));
  return status & 0x41;
}
int main (void)
{
  int fall = 0, taken = 0, i;
  for (i = 0; i < 10000; i++) { fall += check (0); taken += check (1); }
  printf ("%d %d\n", fall, taken);
  return 0;
}
"#;

    /// 10,000 runs of each statement leave the x87 stack balanced and the
    /// status word clean, under both identities.
    #[test]
    fn x87_stacks_stay_balanced_over_many_statements() {
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        let llvm: &[&[&str]] = &[
            &["--backend=llvm"],
            &["--backend=llvm", "-O2"],
            &["--backend=llvm", "--opt=bcc"],
            &["--backend=llvm", "-O2", "--compiler-identity=gcc"],
        ];
        let native: &[&[&str]] = &[
            &["--backend=native"],
            &["--backend=native", "--opt=bcc"],
            &["--backend=native", "--compiler-identity=gcc"],
        ];
        for (program, expected, arms) in [
            (
                X87_BALANCE_PROGRAM,
                "20000 20000 30000 15000 30000 0\n",
                [llvm, native].concat(),
            ),
            (X87_GOTO_PROGRAM, "10000 0\n", native.to_vec()),
        ] {
            for flags in arms {
                let executable = temporary("x87-balance.exe");
                let built = bcc(
                    program,
                    &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
                );
                assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(text(&run.stdout).replace('\r', ""), expected, "{flags:?}");
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// Under the GCC identity a statement that breaks a register-stack
    /// rule is an error with GCC's message; under Clang's, whose front end
    /// takes it, the native back end refuses it by name.
    #[test]
    fn x87_stack_rules_are_diagnosed_or_refused() {
        let source =
            "double f(double a) { double r; __asm__(\"fsqrt\" : \"=t\"(r) : \"t\"(a)); return r; }";
        let target = "--target=x86_64-unknown-linux-gnu";
        let gcc = bcc(
            source,
            &[
                target,
                "--compiler-identity=gcc",
                "--backend=native",
                "-S",
                "-o",
                "-",
            ],
        );
        assert_eq!(gcc.status.code(), Some(1));
        assert!(
            text(&gcc.stderr).contains("output operand must use '&' constraint"),
            "{}",
            text(&gcc.stderr)
        );
        let clang = bcc(source, &[target, "--backend=native", "-S", "-o", "-"]);
        assert_eq!(clang.status.code(), Some(1));
        assert!(
            text(&clang.stderr).contains(
                "not yet supported by the native back end: inline assembly with an x87 output in \
                 the register of an input not tied to it"
            ),
            "{}",
            text(&clang.stderr)
        );
    }

    /// Statements whose x87 stack after the template bcc cannot know are
    /// refused by name rather than compiled (before 2026-12-10 the first
    /// returned NaN from its eighth call through LLVM, where GCC 13.3 at
    /// `-O2` returns 3; the second read an unset output and leaked a
    /// register on the native back end):
    ///
    /// - LLVM, a scratch clobber below two `%st` inputs of different values:
    ///   GCC gives them one register only where it proves them equal, so the
    ///   inputs the template leaves are not known.
    /// - native, `asm goto` with two x87 outputs: a path may push either one,
    ///   and the test of `%st` covers one output.
    /// - native, `asm goto` with an x87 output beside a tied x87 input
    ///   (`fsincos`) or a flag output.
    #[test]
    fn x87_stacks_of_unknown_depth_are_refused() {
        let target = "--target=x86_64-unknown-linux-gnu";
        let shared = r#"
double f (double a)
{
  double s;
  __asm__ volatile ("fld1; faddp; fstl %0 # %2" : "=m" (s) : "t" (a), "t" (a * 1.0) : "st(7)");
  return s;
}
"#;
        for flags in [
            &["--emit=llvm"][..],
            &["--emit=llvm", "-O2"][..],
            &["--emit=llvm", "--compiler-identity=gcc"][..],
        ] {
            let output = bcc(shared, &[&[target][..], flags].concat());
            assert_eq!(output.status.code(), Some(1), "{flags:?}");
            assert!(
                text(&output.stderr).contains(
                    "not yet supported by the LLVM back end: inline assembly with an x87 scratch \
                     clobber and x87 inputs of different values in one register"
                ),
                "{flags:?}: {}",
                text(&output.stderr)
            );
        }
        for (source, reason) in [
            (
                r#"
double f (int take)
{
  double a, b;
  __asm__ goto ("fld1; fldz; test %2,%2; jz 1f; ffree %%st(0); jmp %l[here]; 1:"
                : "=t" (a), "=u" (b) : "r" (take) : : here);
  return a + 10 * b;
 here:
  return b;
}
"#,
                "more than one x87 output in a statement with goto labels",
            ),
            (
                r#"
int f (int take)
{
  double a, b;
  __asm__ goto ("test %2,%2; jnz 1f; fldz; fld1; jmp 2f; 1: fld1; jmp %l[here]; 2:"
                : "=t" (a), "=u" (b) : "r" (take) : : here);
  return a == 1 && b == 0;
 here:
  return a == 1;
}
"#,
                "more than one x87 output in a statement with goto labels",
            ),
            (
                r#"
double f (int a, double v)
{
  double c, s;
  __asm__ goto ("fsincos; test %3,%3; jnz %l[other]"
                : "=t" (c), "=u" (s) : "0" (v), "r" (a) : "cc" : other);
  return c + s;
 other:
  return c + s + 10;
}
"#,
                "x87 outputs beside x87 inputs in a statement with goto labels",
            ),
            (
                r#"
double f (int a)
{
  double x;
  unsigned z;
  __asm__ goto ("fld1; test %[a],%[a]; jnz %l[nonzero]"
                : "=t" (x), "=@ccz" (z) : [a] "r" (a) : : nonzero);
  return x + z;
 nonzero:
  return x + 10;
}
"#,
                "x87 outputs beside flag outputs in a statement with goto labels",
            ),
        ] {
            for flags in [
                &[][..],
                &["--opt=bcc"][..],
                &["--compiler-identity=gcc"][..],
            ] {
                let output = bcc(
                    source,
                    &[&[target, "--backend=native", "-S", "-o", "-"][..], flags].concat(),
                );
                assert_eq!(output.status.code(), Some(1), "{flags:?}\n{source}");
                assert!(
                    text(&output.stderr).contains(&format!(
                        "not yet supported by the native back end: inline assembly with {reason}"
                    )),
                    "{flags:?}: {}",
                    text(&output.stderr)
                );
            }
        }
    }

    /// A GNU local register variable is an ordinary object whose register
    /// places it when it is an `asm` operand, under both identities: the
    /// templates name the registers themselves.
    #[test]
    fn local_register_variables_pin_their_operands() {
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        // `long long`, 64 bits on LP64 and LLP64 alike: on Windows a `long`
        // is 32 bits, which the 64-bit templates could not take.
        let source = "#include <stdio.h>\nint main(void) {\nregister long long a __asm__(\"rdi\") \
                      = 42;\nregister long long b __asm__(\"%rsi\") = 7;\nregister long long c \
                      __asm__(\"r9\") = 5;\nlong long sum;\n__asm__(\"lea (%%rdi,%%rsi), \
                      %0\\n\\tadd %%r9, %0\" : \"=r\"(sum) : \"r\"(a), \"r\"(b), \
                      \"r\"(c));\nregister long long d __asm__(\"rcx\");\n__asm__(\"mov $11, \
                      %%ecx\" : \"=r\"(d));\na = a + 1;\nprintf(\"%lld %lld %lld\\n\", sum, d, \
                      a);\nreturn 0;\n}\n";
        for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
            for flags in [
                &["--backend=llvm"][..],
                &["--backend=llvm", "-O2"][..],
                &["--backend=native"][..],
            ] {
                let executable = temporary("register-variables.exe");
                let built = bcc(
                    source,
                    &[
                        &[identity, target, "-o", executable.to_str().unwrap()][..],
                        flags,
                    ]
                    .concat(),
                );
                assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
                let run = run_native(&mut Command::new(&executable)).unwrap();
                assert_eq!(run.status.code(), Some(0), "{identity} {flags:?}");
                assert_eq!(text(&run.stdout), "54 11 43\n", "{identity} {flags:?}");
                std::fs::remove_file(executable).unwrap();
            }
        }
    }

    /// The template reaches LLVM with Clang's constraints: results for
    /// register outputs, `elementtype` memory operands with a `+m` one also
    /// read, and the flags every x86 statement clobbers.
    #[test]
    fn llvm_inline_asm_uses_clangs_constraints() {
        let source = "int f(int x, int *p) { int r; __asm__(\"op %0, %1, %2\" : \"=&r\"(r), \
                      \"+m\"(*p) : \"a\"(x) : \"memory\", \"rcx\"); return r; }";
        let output = bcc(
            source,
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let llvm = text(&output.stdout);
        assert!(
            llvm.contains(
                "call i32 asm \"op $0, $1, $2\", \
                 \"=&r,=*m,{ax},*m,~{dirflag},~{fpsr},~{flags},~{memory},~{cx}\"(ptr \
                 elementtype(i32)"
            ),
            "{llvm}"
        );
    }

    /// LLVM gets exactly the registers a constraint allows: `Q` and one
    /// register have LLVM constraints, a set like `ab` has none and is
    /// refused rather than widened.
    #[test]
    fn llvm_register_sets_are_exact_or_refused() {
        let output = bcc(
            "int f(void) { int x, y; __asm__(\"\" : \"=Q\"(x), \"=D\"(y)); return x + y; }",
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stdout).contains("\"=Q,={di},"),
            "{}",
            text(&output.stdout)
        );
        let output = bcc(
            "int f(void) { int x; __asm__(\"\" : \"=ab\"(x)); return x; }",
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(
            text(&output.stderr)
                .contains("inline assembly operand restricted to the general registers {rax,rbx}"),
            "{}",
            text(&output.stderr)
        );
    }

    /// An initialized local incremented through `+m` is read by the
    /// statement (Clang's `=*m,*m`), so optimization keeps its initial
    /// value: the program returns 15 through LLVM at O2 and the native
    /// back end, with and without bcc's optimizer.
    #[test]
    fn optimized_update_memory_operands_are_read() {
        let source = "__attribute__((noinline)) int f(void) { int m = 5; __asm__(\"addl $10, %0\" \
                      : \"+m\"(m)); return m; }\nint main(void) { return f() != 15; }\n";
        let output = bcc(
            source,
            &["--target=x86_64-unknown-linux-gnu", "--emit=llvm"],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let llvm = text(&output.stdout);
        assert!(
            llvm.contains(
                "\"=*m,*m,~{dirflag},~{fpsr},~{flags}\"(ptr elementtype(i32) %slot0, ptr \
                 elementtype(i32) %slot0)"
            ),
            "{llvm}"
        );
        let Some(target) = host() else {
            return;
        };
        for flags in [
            &["-O2"][..],
            &["-O2", "--opt=bcc"][..],
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"][..],
        ] {
            let executable = temporary("inline-asm-update.exe");
            let built = bcc(
                source,
                &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
            );
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// The native listing writes the substituted template between `#APP`
    /// and `#NO_APP`; direct objects cannot encode it, so they are refused
    /// on request and the listing is assembled otherwise.
    #[test]
    fn native_listings_carry_the_template_and_direct_objects_refuse_it() {
        let source = "int f(int x) { __asm__(\"addl $1, %0\" : \"+r\"(x)); return x; }";
        let output = bcc(
            source,
            &[
                "--target=x86_64-unknown-linux-gnu",
                "--backend=native",
                "--emit=asm",
            ],
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        let listing = text(&output.stdout);
        assert!(listing.contains("#APP\n\taddl $1, %"), "{listing}");
        for target in [
            "--target=x86_64-unknown-linux-gnu",
            "--target=x86_64-w64-windows-gnu",
        ] {
            let object = temporary("inline-asm-direct.o");
            let refused = bcc(
                source,
                &[
                    target,
                    "--backend=native",
                    "--native-object",
                    "-c",
                    "-o",
                    object.to_str().unwrap(),
                ],
            );
            assert_eq!(refused.status.code(), Some(1), "{target}");
            assert!(
                text(&refused.stderr).contains("--native-object cannot encode inline assembly"),
                "{target}: {}",
                text(&refused.stderr)
            );
            assert!(!object.exists(), "{target}");
        }
    }

    /// The native back end assigns the most constrained operand first: the
    /// `Q` input takes `%rax`, which the unrestricted early-clobber output
    /// leaves to it, as GCC does. LLVM's fast register allocator, which
    /// Clang uses at O0 too, reports "inline assembly requires more
    /// registers than available" for this statement, so LLVM runs it at O2.
    #[test]
    fn constrained_operands_find_registers() {
        let source = "__attribute__((noinline)) int constrained(int x) { int out; __asm__(\"movl \
                      %1, %0\" : \"=&r\"(out) : \"Q\"(x) : \"rcx\", \"rdx\", \"rbx\"); return \
                      out; }\nint main(void) { return constrained(7) != 7; }\n";
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        for flags in [
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"][..],
            &["--backend=llvm", "-O2"][..],
        ] {
            let executable = temporary("inline-asm-constrained.exe");
            let built = bcc(
                source,
                &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
            );
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// An array, structure or union of a register's size moves through it
    /// as the integer of that size, as GCC and Clang move it: the outputs
    /// store the register's bytes into the object, the inputs and `+`
    /// operands load them. The interpreter refuses the statement as it
    /// refuses all assembly.
    #[test]
    fn aggregates_move_through_registers_as_their_bytes() {
        let source =
            "int printf(const char *, ...);\nstruct pair { int x, y; };\nstruct halves { short \
             s[2]; };\nint main(void) {\nint a[2] = {0, 0};\n__asm__(\"movabsq \
             $0x0000000200000001, %0\" : \"=r\"(a));\nstruct pair p = {0, 0};\n__asm__(\"movabsq \
             $0x0000000400000003, %0\" : \"=r\"(p));\nint u[2] = {5, 6};\n__asm__(\"rolq $32, \
             %0\" : \"+r\"(u));\nstruct pair q = {7, 8};\nlong long bits;\n__asm__(\"movq %1, \
             %0\" : \"=r\"(bits) : \"r\"(q));\nstruct halves h = {{0, 0}};\n__asm__(\"movl \
             $0x00090008, %0\" : \"=r\"(h));\nstruct pair x = {0, 0};\n__asm__(\"movq %1, %0\" : \
             \"=x\"(x) : \"x\"(q));\nvolatile char c[1];\n__asm__(\"movb $65, %0\" : \
             \"=q\"(c));\nstruct pair t;\n__asm__(\"\" : \"=r\"(t) : \"0\"(q));\nprintf(\"%d %d \
             %d %d %d %d %llx %d %d %d %d %c %d %d\\n\", a[0], a[1], p.x, p.y, u[0], u[1], bits, \
             h.s[0], h.s[1], x.x, x.y, c[0], t.x, t.y);\nreturn 0;\n}\n";
        let interpreted = bcc(
            source,
            &["--target=x86_64-unknown-linux-gnu", "--interpret"],
        );
        assert_eq!(
            interpreted.status.code(),
            Some(70),
            "{}",
            text(&interpreted.stderr)
        );
        assert!(
            text(&interpreted.stderr).contains("unsupported by the interpreter: inline assembly"),
            "{}",
            text(&interpreted.stderr)
        );
        let Some(target) = host() else {
            eprintln!("skipping: the host is not an x86-64 target bcc supports");
            return;
        };
        for flags in [
            &["--backend=llvm"][..],
            &["--backend=llvm", "-O2"][..],
            &["--backend=llvm", "--opt=bcc"][..],
            &["--backend=native"][..],
            &["--backend=native", "--opt=bcc"][..],
        ] {
            let executable = temporary("inline-asm-aggregates.exe");
            let built = bcc(
                source,
                &[&[target, "-o", executable.to_str().unwrap()][..], flags].concat(),
            );
            assert!(built.status.success(), "{flags:?}: {}", text(&built.stderr));
            let run = run_native(&mut Command::new(&executable)).unwrap();
            assert_eq!(run.status.code(), Some(0), "{flags:?}");
            assert_eq!(
                text(&run.stdout),
                "1 2 3 4 6 5 800000007 8 9 7 8 A 7 8\n",
                "{flags:?}"
            );
            std::fs::remove_file(executable).unwrap();
        }
    }

    /// Which aggregate operands each compiler takes in a register, and its
    /// words for those it refuses, as GCC 13.3 and Clang 23.1.1 print them
    /// when they generate code: 1, 2, 4 and 8 bytes fit a register, other
    /// sizes are an impossible constraint, and a const variable is
    /// read-only. Memory takes any size.
    #[test]
    fn aggregate_operands_follow_each_compiler() {
        /// The declaration of `a`, the operands, and GCC's and Clang's
        /// words when they refuse the statement.
        type Row = (
            &'static str,
            &'static str,
            Option<(&'static str, &'static str)>,
        );
        const IMPOSSIBLE_GCC: &str = "error: impossible constraint in 'asm'";
        const IMPOSSIBLE_CLANG: &str =
            "error: impossible constraint in asm: cannot store value into a register";
        const READ_ONLY_GCC: &str = "error: read-only variable 'a' used as 'asm' output";
        const READ_ONLY_CLANG: &str = "error: invalid lvalue in asm output";
        let rows: &[Row] = &[
            (
                "char a[3]",
                ": \"=r\"(a)",
                Some((IMPOSSIBLE_GCC, IMPOSSIBLE_CLANG)),
            ),
            (
                "char a[3]",
                ": \"+r\"(a)",
                Some((IMPOSSIBLE_GCC, IMPOSSIBLE_CLANG)),
            ),
            (
                "char a[3]",
                ": \"=x\"(a)",
                Some((IMPOSSIBLE_GCC, IMPOSSIBLE_CLANG)),
            ),
            (
                "int a[0]",
                ": \"=r\"(a)",
                Some((IMPOSSIBLE_GCC, IMPOSSIBLE_CLANG)),
            ),
            (
                "char a[32]",
                ": \"=r\"(a)",
                Some((IMPOSSIBLE_GCC, IMPOSSIBLE_CLANG)),
            ),
            ("char a[3]", ": \"=m\"(a)", None),
            ("char a[3]", ": \"=rm\"(a)", None),
            ("char a[3]", ":: \"r\"(a)", None),
            ("char a[4]", ": \"=r\"(a)", None),
            ("char a[4]", ": \"+r\"(a)", None),
            ("char a[4]", ": \"=x\"(a)", None),
            ("int a[2]", ": \"=r\"(a)", None),
            ("int a[2]", ": \"+r\"(a)", None),
            ("int a[2]", ": \"=x\"(a)", None),
            ("int a[2][1]", ": \"=r\"(a)", None),
            ("int a[2][1]", ": \"+x\"(a)", None),
            ("int a[2]", ":: \"r\"(a)", None),
            ("int a[2]", ":: \"x\"(a)", None),
            (
                "const int a[2]",
                ": \"=r\"(a)",
                Some((READ_ONLY_GCC, READ_ONLY_CLANG)),
            ),
            (
                "const int a[2]",
                ": \"+r\"(a)",
                Some((READ_ONLY_GCC, READ_ONLY_CLANG)),
            ),
            (
                "const int a[2]",
                ": \"=m\"(a)",
                Some((READ_ONLY_GCC, READ_ONLY_CLANG)),
            ),
            ("const int a[2]", ":: \"r\"(a)", None),
            (
                "struct { const int x, y; } a",
                ": \"=r\"(a)",
                Some((READ_ONLY_GCC, READ_ONLY_CLANG)),
            ),
            ("struct { int x, y; } a", ": \"=r\"(a)", None),
            ("struct { int x, y; } a", ": \"+r\"(a)", None),
            ("struct { int x, y; } a", ": \"=x\"(a)", None),
            ("struct { int x, y; } a", ":: \"r\"(a)", None),
            ("struct { int x, y; } a", ":: \"x\"(a)", None),
            ("struct { int x, y; } a", ":: \"g\"(a)", None),
            ("union { int x; float f; } a", ": \"+x\"(a)", None),
            (
                "struct { char c[3]; } a",
                ":: \"r\"(a)",
                Some((IMPOSSIBLE_GCC, IMPOSSIBLE_GCC)),
            ),
            ("struct { char c[3]; } a", ":: \"rm\"(a)", None),
        ];
        for &(declaration, operands, refused) in rows {
            let source = format!("void f(void) {{ {declaration}; __asm__(\"\" {operands}); }}");
            for (compiler, format) in [
                ("gcc", "--diagnostic-format=gcc"),
                ("clang", "--diagnostic-format=clang"),
            ] {
                let output = bcc(
                    &source,
                    &[
                        "--target=x86_64-unknown-linux-gnu",
                        &format!("--compiler-identity={compiler}"),
                        format,
                    ],
                );
                let stderr = text(&output.stderr);
                match refused {
                    | None => assert!(output.status.success(), "{compiler} {source}: {stderr}"),
                    | Some((gcc, clang)) => {
                        let words = if compiler == "gcc" { gcc } else { clang };
                        assert_eq!(output.status.code(), Some(1), "{compiler} {source}");
                        assert!(stderr.contains(words), "{compiler} {source}: {stderr}");
                    },
                }
            }
        }
    }

    #[test]
    fn the_interpreter_refuses_inline_assembly() {
        let output = bcc(
            "int main(void) { __asm__(\"nop\"); return 0; }",
            &["--target=x86_64-unknown-linux-gnu", "--interpret"],
        );
        assert_eq!(output.status.code(), Some(70));
        assert!(
            text(&output.stderr).contains(
                "unsupported by the interpreter: inline assembly, which only compiled code can \
                 run; compile it with -o instead"
            ),
            "{}",
            text(&output.stderr)
        );
    }

    fn bcc(source: &str, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap()
    }

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }

    /// A fresh path in the system temporary directory.
    fn temporary(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "bcc-inline-asm-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }
}
