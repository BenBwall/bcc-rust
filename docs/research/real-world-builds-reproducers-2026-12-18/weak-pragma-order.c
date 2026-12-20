/* `#pragma weak` after a function that already references the name: Clang 23
   has emitted the reference strong by then (nm: `U f`), GCC makes it weak
   (`w f`). bcc now follows each identity (L4).

   clang -c weak-pragma-order.c && nm weak-pragma-order.o */
extern void f(void);
void g(void) { f(); }
#pragma weak f
