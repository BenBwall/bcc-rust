/* The stream and `va_list` output functions as builtins: `__builtin_fprintf`
 * and the `v*printf` family, which GCC and Clang both have, and GCC's
 * `__builtin_fputs`, `__builtin_fputc`, `__builtin_putc`,
 * `__builtin_fwrite`, `__builtin_imaxabs` and glibc's `_unlocked` forms,
 * which Clang rejects as unknown builtins. Each is the library function of
 * its name; GCC's take the stream as a `void *`. */
#define _GNU_SOURCE
#include <inttypes.h>
#include <stdarg.h>
#include <stdio.h>

static int calls;
static FILE *out(void) { ++calls; return stdout; }

static int formatted(const char *format, ...) {
    char buffer[32];
    va_list list;
    int total;
    va_start(list, format);
    total = __builtin_vsnprintf(buffer, 4, format, list);
    va_end(list);
    printf("vsnprintf: %d [%s]\n", total, buffer);
    va_start(list, format);
    total = __builtin_vsprintf(buffer, format, list);
    va_end(list);
    printf("vsprintf: %d [%s]\n", total, buffer);
    va_start(list, format);
    total = __builtin_vprintf(format, list);
    va_end(list);
    va_start(list, format);
    total += __builtin_vfprintf(out(), format, list);
    va_end(list);
    return total;
}

int main(void) {
    volatile intmax_t most = INTMAX_MIN + 1, small = -5;
    int written = __builtin_fprintf(out(), "%s %d %5.2f\n", "fprintf", 1, 2.5);
    printf("fprintf: %d\n", written);
    printf("v: %d\n", formatted("%d-%s|%c\n", 7, "seven", '7'));
#ifndef __clang__
    printf("fputs: %d\n", __builtin_fputs("fputs\n", out()) >= 0);
    printf("fputc: %d\n", __builtin_fputc('c', out()));
    printf("putc: %d\n", __builtin_putc('\n', out()));
    printf("fwrite: %d\n", (int)__builtin_fwrite("fwrite\nunseen", 1, 7, out()));
    printf("fputs_unlocked: %d\n", __builtin_fputs_unlocked("unlocked\n", out()) >= 0);
    printf("fputc_unlocked: %d\n", __builtin_fputc_unlocked('u', out()));
    printf("putc_unlocked: %d\n", __builtin_putc_unlocked('\n', out()));
    printf("putchar_unlocked: %d\n", __builtin_putchar_unlocked('p'));
    printf("fwrite_unlocked: %d\n", (int)__builtin_fwrite_unlocked("\nfw\n", 2, 2, out()));
    printf("imaxabs: %jd %jd %d\n", __builtin_imaxabs(most), __builtin_imaxabs(small),
           __builtin_imaxabs(-3) == 3);
    /* A constant operand folds, so the call initializes a static object. */
    static intmax_t folded = __builtin_imaxabs(-7);
    static char sized[__builtin_imaxabs(-3)];
    printf("folded: %jd %d\n", folded, (int)sizeof sized);
    /* The aliases are functions; GCC's stream parameter is a `void *`, so
       GCC 14 refuses `int (*)(const char *, FILE *)` here. */
    int (*put)(const char *, void *) = __builtin_fputs;
    intmax_t (*magnitude)(intmax_t) = __builtin_imaxabs;
    printf("pointers: %d %jd\n", put("pointer\n", out()) >= 0, magnitude(-9));
#endif
    printf("calls: %d\n", calls);
    return 0;
}
