// Clang parses a __typeof__'s expression operand unevaluated, which drops
// its warnings about code that runs, but builds an operand of variably
// modified type again where the __typeof__ is, which gives them: in a
// prototype's or a definition's parameters, in a function, and in a
// _Generic's controlling operand inside it. A sizeof inside the operand or
// around the __typeof__, a __typeof__ inside it whose type is not variably
// modified, and an operand whose type is not stay silent (Clang 23.1.5,
// -fsyntax-only -Wall -Wextra).
int callee(void *) __attribute__((nonnull));

void prototype(int n, int (*p)[n], __typeof__((callee((void *)0), p)) q);

void definition(int n, int (*p)[n], __typeof__((callee((void *)0), p)) q) {
    __typeof__((callee((void *)0), q)) r = q;
    __typeof__(_Generic(callee((void *)0), default: q)) s = r;
    (void)s;
}

void nested(int n, int (*p)[n],
            __typeof__((callee((void *)0), (__typeof__((callee((void *)0), p)))p)) q);

void inner(int n, int (*p)[n],
           __typeof__((callee((void *)0), (__typeof__((callee((void *)0), 1)) (*)[n])p)) q);

void unevaluated(int n, int (*p)[n],
                 __typeof__(p[sizeof(callee((void *)0))]) q,
                 int r[sizeof(__typeof__((callee((void *)0), p)))]);

void control(int *p, __typeof__((callee((void *)0), p)) q);
