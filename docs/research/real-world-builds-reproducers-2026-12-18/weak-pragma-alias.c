/* `#pragma weak NAME = TARGET` makes NAME a weak alias of TARGET (nm: `W a`
   beside `T b` with Clang 23 and GCC 13). bcc used to accept the pragma and
   emit no alias; it now refuses it by name ("not yet supported by lowering").

   bcc --clang-mode -c weak-pragma-alias.c */
void b(void) {}
#pragma weak a = b
