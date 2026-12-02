// A null argument or a sign comparison in an unevaluated operand, which
// Clang drops, is no error under -Werror, and the evaluated call after it
// stops the output (Clang 23.1.5, -fsyntax-only -Wall -Wextra
// -Werror=nonnull -Werror=sign-compare -Wfatal-errors).
int callee(void *) __attribute__((nonnull));

int f(unsigned u, int i) {
    __asm__ ("" : : "r" (u < i));
    return sizeof(callee((void *)0))
        + _Generic(({ u < i; }), int: 1)
        + callee((void *)0);
}
