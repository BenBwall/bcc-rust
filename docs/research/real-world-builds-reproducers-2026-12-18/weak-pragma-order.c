/* `#pragma weak` after a function that already references the name: Clang 23
   has emitted the reference strong by then (nm: `U f`), GCC makes it weak
   (`w f`). bcc now makes it weak under both identities; Clang's order matters
   only for such a use before the pragma.

   clang -c weak-pragma-order.c && nm weak-pragma-order.o */
extern void f(void);
void g(void) { f(); }
#pragma weak f
