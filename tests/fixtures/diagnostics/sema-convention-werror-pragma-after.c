/* Plain `-Werror` makes both convention warnings errors, as in Clang, though
   the later `ignored` pragmas would silence them: none precedes them. */
void f(void);
typedef void (__attribute__((preserve_most)) *P)(void);
int __attribute__((preserve_most)) value;
P p(void) { return (P)f; }
#pragma clang diagnostic ignored "-Wignored-attributes"
#pragma clang diagnostic ignored "-Wcast-calling-convention"
