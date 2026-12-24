/* Calling conventions Clang 23 knows but x86-64 Linux does not support, and target_version's argument, under -Werror=ignored-attributes. */
__attribute__((stdcall)) int f1(int x) { return x; }
[[gnu::fastcall]] int f2(int x) { return x; }
__attribute__((pascal)) int f3(int x) { return x; }
[[clang::aarch64_vector_pcs]] int f4(int x) { return x; }
__attribute__((pcs("aapcs"))) int f5(int x) { return x; }
[[clang::riscv_vector_cc]] int f6(int x) { return x; }
__attribute__((target_version(1))) int f7(void) { return 1; }
__attribute__((target_version("default"))) int f8(void) { return 1; }
__attribute__((ms_abi)) int f9(int x) { return x; }
int (__attribute__((device_kernel)) *f10)(int);
typedef int __attribute__((device_kernel)) f11(int);
__attribute__((device_kernel)) int f12(int x) { return x; }
