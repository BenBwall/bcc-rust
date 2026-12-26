int __attribute__((CONV)) conv(int);
int plain(int);
int __attribute__((CONV)) t2(int a) { [[clang::musttail]] return plain(a); }
int __attribute__((CONV)) t3(int a) { [[clang::musttail]] return conv(a); }
int (*pp)(int);
int __attribute__((CONV)) (*cp)(int);
int t4(int a) { [[clang::musttail]] return cp(a); }
int t5(int a) { [[clang::musttail]] return pp(a); }
