/* Clang reads the token after a function's closing brace before it asks
   whether an error stops its -Wreturn-type: an #error after a later declaration does not. */
int f(void) {}
int x;
#error late
