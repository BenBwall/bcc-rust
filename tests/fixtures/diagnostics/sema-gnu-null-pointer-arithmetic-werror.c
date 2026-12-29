/* `-Werror -Wno-error=gnu-null-pointer-arithmetic` keeps this report an error,
   as before: only the calling-convention warnings keep the severity their
   group gives them where they are written. Clang 23 reports nothing here
   (COVERAGE.md, "Remaining output issues"). */
int *f(void) { return (int *)0 + 1; }
