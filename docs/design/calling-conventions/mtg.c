int __attribute__((ms_abi)) conv(int);
int t(int a) { __attribute__((musttail)) return conv(a); }
