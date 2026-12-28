/* The cast warning is a warning: the unused variable in the same function
   is still reported, as Clang does under -Wall. */
void f(void);
typedef void (__attribute__((preserve_most)) *P)(void);
P p(void) { int unused; return (P)f; }
