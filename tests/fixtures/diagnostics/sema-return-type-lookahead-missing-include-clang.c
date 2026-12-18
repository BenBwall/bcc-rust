/* Clang reads the token after a function's closing brace before it asks
   whether an error stops its -Wreturn-type: a missing include there does. */
int f(void) {}
#include "missing-header.h"
