// GCC reports a name's implicit declaration once in a unit; Clang reports
// every call of an ordinary name and a library function's first.
int a(void) { return lseek(1, 2, 3) + lseek(4, 5, 6); }
int b(void) { return lseek(1, 2, 3); }
int c(void) { { int r = qq(1); (void)r; } return qq(2) + abs(-1); }
int d(void) { return abs(-2) + (int)strlen("x"); }
int e(void) { return (int)strlen("y") + puts("z") + puts("w"); }
