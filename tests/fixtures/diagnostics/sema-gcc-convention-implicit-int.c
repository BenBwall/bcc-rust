/* A convention GCC does not know on a declaration with no type specifier
   (an implicit `int`, a K&R definition, one a macro writes, one cut off at
   the end of the file): GCC reports it at the declaration's first token,
   the declarator's where nothing precedes it. */
*__attribute__((swiftasynccall)) p;
f(__attribute__((swiftasynccall)) int a) { return a; }
#define KR(x) x
KR(*__attribute__((preserve_none)) q;)
__attribute__((preserve_most)) g(b) int b; { return b; }
**__attribute__((swiftasynccall)) r