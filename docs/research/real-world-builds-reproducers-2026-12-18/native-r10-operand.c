/* musl 1.2.5's arch/x86_64/syscall_arch.h, reduced: a system call's fourth
   argument goes in %r10 through a local register variable. Clang 23, GCC 13
   and bcc's LLVM back end compile it; bcc's native back end refuses it
   ("inline assembly with operands that need the same register"), since it
   keeps %r10 and %r11 for reloading spilled values and lets no asm operand
   have them. Every musl unit that makes a system call of four or more
   arguments stops the native build; %rbx or %r8 in their place compile.

   bcc --clang-mode -Xbcc --backend=native -c native-r10-operand.c */
static inline long syscall4(long n, long a1, long a2, long a3, long a4) {
    unsigned long ret;
    register long r10 __asm__("r10") = a4;
    __asm__ __volatile__("syscall"
                         : "=a"(ret)
                         : "a"(n), "D"(a1), "S"(a2), "d"(a3), "r"(r10)
                         : "rcx", "r11", "memory");
    return ret;
}

long semctl_like(long a, long b, long c, long d) { return syscall4(66, a, b, c, d); }
