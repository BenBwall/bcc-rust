/* A `__builtin_` library alias names the symbol of its library function, so
 * where the unit keeps an internal function of that spelling the call
 * reaches it: the assembler binds GCC's and Clang's `call strlen` to the
 * local symbol. glibc has no `fprintf_unlocked`, `printf_unlocked` or
 * `puts_unlocked`, so GCC's aliases of those link only this way. The
 * operands are not constants, which the compilers would fold. */
int printf(const char *, ...);

static const char *volatile text = "hi";
static void *volatile stream;

static __attribute__((used)) unsigned long strlen(const char *s) { return 70 + (s[0] == 'h'); }
static __attribute__((used)) int vprintf(const char *s, __builtin_va_list list) {
    return 60 + __builtin_va_arg(list, int) + (s[0] == 'h');
}
#ifndef __clang__
static __attribute__((used)) int puts(const char *s) { return 40 + (s[1] == 'i'); }
static __attribute__((used)) int fputs(const char *s, void *file) { return 50 + (file == 0) + (s[0] == 'h'); }
static __attribute__((used)) int fprintf_unlocked(void *file, const char *s, ...) { return s[0] + (file == 0); }
static __attribute__((used)) int printf_unlocked(const char *s, ...) { return s[1]; }
static __attribute__((used)) int puts_unlocked(const char *s) { return s[0] + s[1]; }
#endif

static int formatted(const char *format, ...) {
    __builtin_va_list list;
    int result;
    __builtin_va_start(list, format);
    result = __builtin_vprintf(format, list);
    __builtin_va_end(list);
    return result;
}

int main(void) {
    printf("strlen: %d\n", (int)__builtin_strlen(text));
    printf("vprintf: %d\n", formatted(text, 5));
#ifndef __clang__
    printf("puts: %d\n", __builtin_puts(text));
    printf("fputs: %d\n", __builtin_fputs(text, stream));
    printf("fprintf_unlocked: %d\n", __builtin_fprintf_unlocked(stream, text, 1));
    printf("printf_unlocked: %d\n", __builtin_printf_unlocked(text, 1));
    printf("puts_unlocked: %d\n", __builtin_puts_unlocked(text));
#endif
    return 0;
}
