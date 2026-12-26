/* GCC refuses ms_abi with sysv_abi on one declaration, at its start. */
__attribute__((ms_abi, sysv_abi)) int f(int);
__attribute__((sysv_abi)) __attribute__((ms_abi)) int g(int);
int __attribute__((ms_abi)) h(int) __attribute__((sysv_abi));
