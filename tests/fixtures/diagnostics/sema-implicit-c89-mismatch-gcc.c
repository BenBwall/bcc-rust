/* Under C89 the mismatch is -Wbuiltin-declaration-mismatch's, which
   -Werror= makes an error. */
void foo(void) { malloc(1); }
