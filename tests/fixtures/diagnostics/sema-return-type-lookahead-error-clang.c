/* Clang reads the token after a function's closing brace before it asks
   whether an error stops its -Wreturn-type: an #error there does. */
int f(void) {}
#error late
