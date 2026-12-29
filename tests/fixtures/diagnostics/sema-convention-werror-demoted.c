/* `-Werror -Wno-error=ignored-attributes -Wno-error=cast-calling-convention`
   leaves both convention warnings warnings, as in Clang, though no pragma
   precedes them: the later `ignored` pragmas change nothing before them. */
void f(void);
typedef void (__attribute__((preserve_most)) *P)(void);
int __attribute__((preserve_most)) value;
P p(void) { return (P)f; }
#pragma clang diagnostic ignored "-Wignored-attributes"
#pragma clang diagnostic ignored "-Wcast-calling-convention"
