/* `-Werror` then each warning's `-Wno-error=` leaves the convention warnings
   warnings, as in Clang, where no pragma is in the file. */
void f(void);
typedef void (__attribute__((preserve_most)) *P)(void);
int __attribute__((preserve_most)) value;
P p(void) { return (P)f; }
