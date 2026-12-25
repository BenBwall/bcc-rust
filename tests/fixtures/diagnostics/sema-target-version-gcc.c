/* GCC 14 implements target_version on AArch64 and RISC-V only: on x86-64 it checks the one argument and ignores the attribute with a warning. */
__attribute__((target_version("default"))) int f1(void) { return 1; }
__attribute__((target_version)) int f2(void) { return 1; }
__attribute__((target_version("a", "b"))) int f3(void) { return 1; }
__attribute__((target_version(x))) int f4(void) { return 1; }
[[gnu::target_version("avx2")]] int f5(void) { return 1; }
