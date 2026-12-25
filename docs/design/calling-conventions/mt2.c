int __attribute__((vectorcall)) v1(int, ...);
int t1(int a) { [[clang::musttail]] return v1(a, 1); }
int __attribute__((vectorcall)) v2(long);
int t2(int a) { [[clang::musttail]] return v2(a); }
int __attribute__((vectorcall)) v3();
int t3(int a) { [[clang::musttail]] return v3(a); }
