/* Library builtins called before any declaration (C89's implicit
 * declarations), then declared by their headers and defined inline-only
 * there: `<stdio.h>` defines `putchar` inline when optimizing, and the
 * program gives `fputs` and `strlen` GNU extern inline bodies. Each call
 * reaches the external function, called with the signature it is declared
 * with; `<stdio.h>` alone declares `fprintf`. */
void *out(void);
int later(void);

int main(void) {
    if (putchar('A') < 0 || putchar('\n') < 0)
        return 1;
    if (fputs("B\n", out()) < 0)
        return 2;
#ifndef __clang__
    /* GCC declares `fprintf` with its prototype; Clang, without `FILE`,
     * as `int ()`, through which calling it is undefined. */
    if (fprintf(out(), "%d\n", 3) < 0)
        return 3;
#endif
    if (strlen("four") != 4)
        return 4;
    return later();
}

#include <stdio.h>
#include <string.h>

extern __inline __attribute__((__gnu_inline__)) int fputs(const char *s, FILE *stream) {
    return fprintf(stream, "%s", s);
}

extern __inline __attribute__((__gnu_inline__)) size_t strlen(const char *s) {
    size_t length = 0;
    while (s[length])
        ++length;
    return length;
}

void *out(void) { return stdout; }

int later(void) {
    if (putchar('C') < 0 || fputs("\n", stdout) < 0 || fprintf(stdout, "%s\n", "D") < 0)
        return 5;
    return strlen("") != 0;
}
