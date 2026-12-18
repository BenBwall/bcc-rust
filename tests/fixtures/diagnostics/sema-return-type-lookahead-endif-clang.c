/* Clang reads the token after a function's closing brace before it asks
   whether an error stops its -Wreturn-type: directives up to the end of input do. */
#if 1
int f(void) {}
#endif
#error late
