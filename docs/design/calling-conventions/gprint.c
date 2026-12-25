int __attribute__((ms_abi)) conv(int); int (__attribute__((ms_abi)) **cpp)(int); struct S { int x; } s1; void u(void) { s1 = conv; s1 = cpp; int *ip = conv; }
