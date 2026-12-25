/* GCC 14's diagnostics for strub's argument: a mode it does not know, an
   argument where only a function takes one. */
__attribute__((strub(1))) int f1(int);
__attribute__((strub(-1))) int f2(int);
__attribute__((strub("bogus"))) int f3(int);
__attribute__((strub("at-calls"))) int v1;
__attribute__((strub("internal"))) int v2;
[[gnu::strub(1)]] int f4(int);
/* Accepted without a word. */
__attribute__((strub("internal"))) int f6(int);
__attribute__((strub)) int v3;
