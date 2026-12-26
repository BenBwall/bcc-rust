int f(int);
int __attribute__((sysv_abi)) f(int);
int __attribute__((cdecl)) f(int);
int __attribute__((ms_abi)) w(int);
int w(int);
int __attribute__((stdcall)) w(int);
