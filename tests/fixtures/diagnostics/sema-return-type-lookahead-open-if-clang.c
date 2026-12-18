/* Clang reads the token after a function's closing brace before it asks
   whether an error stops its -Wreturn-type: the end of input inside #if does. */
int f(void) {}
#if 1
