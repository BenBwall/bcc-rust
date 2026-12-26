/* Attribute combinations Clang 23 refuses on one declaration. */
/* target_clones beside noinline or always_inline, at the function's name;
   on separate declarations Clang takes both. */
__attribute__((noinline, target_clones("default", "avx2"))) int f(int a) { return a; }
__attribute__((target_clones("default", "avx2"))) __attribute__((noinline)) int g(int a) { return a; }
__attribute__((always_inline, target_clones("default", "avx2"))) int i(int a) { return a; }
int __attribute__((noinline)) j(int) __attribute__((target_clones("default", "avx2")));
__attribute__((noinline)) int h(int);
__attribute__((target_clones("default", "avx2"))) int h(int a) { return a; }
__attribute__((target_clones("default", "avx2"))) int k(int);
__attribute__((noinline)) int k(int a) { return a; }
/* Two calling conventions: each later one that differs from the first. */
__attribute__((ms_abi, sysv_abi)) int c1(int);
int __attribute__((vectorcall)) c2(int) __attribute__((ms_abi));
__attribute__((cdecl, stdcall, vectorcall, regcall)) int c3(int);
[[clang::vectorcall, gnu::ms_abi]] int c4(int);
__attribute__((ms_abi, ms_abi, regparm(2), device_kernel)) int c5(int);
/* The member a counted_by names. */
struct S1 { int n; int a[] __attribute__((counted_by(m))); };
struct S2 { _Bool n; int a[] __attribute__((counted_by(n))); };
struct S3 { float n; int a[] __attribute__((counted_by(n))); };
struct S4 { int n; int a[] __attribute__((counted_by(n))); };
