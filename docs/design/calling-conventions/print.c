int __attribute__((pascal)) conv(int); int (__attribute__((pascal)) *cp)(int); struct S { int x; } s1 = { 0 }; void u(void) { s1 = conv; s1 = cp; }
