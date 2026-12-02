// A null argument in a __typeof__ operand whose type is not variably
// modified is no error under -Werror; in one whose type is, it stops the
// output (Clang 23.1.5, -fsyntax-only -Wall -Wextra -Werror=nonnull
// -Wfatal-errors).
int callee(void *) __attribute__((nonnull));

void control(int *p, __typeof__((callee((void *)0), p)) q);

void f(int n, int (*p)[n], __typeof__((callee((void *)0), p)) q);

void after(int n, int (*p)[n], __typeof__((callee((void *)0), p)) q);
