/* `-Werror=cast-calling-convention` makes Clang's cast warning an error. */
void f(void);
typedef void (__attribute__((preserve_most)) *P)(void);
P p(void) { return (P)f; }
