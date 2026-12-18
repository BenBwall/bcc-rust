/* Clang reads the token after a function's closing brace before it asks
   whether an error stops its -Wreturn-type: an unterminated comment there does. */
int f(void) {}
/* open