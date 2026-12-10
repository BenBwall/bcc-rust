/* GNU __builtin_return leaves the function as a return does: GCC's
   middle end reports it in a function declared noreturn, at the first
   call control reaches, and reports no missing return after it. */
static int f(int a) { return a + 1; }
static int forwards(int a) {
    __builtin_return(__builtin_apply((void (*)())f, __builtin_apply_args(), 0));
}
int sometimes(int a) {
    if (a)
        __builtin_return(__builtin_apply((void (*)())f, __builtin_apply_args(), 0));
}
int uses(int a) { return forwards(a); }
__attribute__((noreturn)) void only(void *p) { __builtin_return(p); }
__attribute__((noreturn)) void guarded(void *p, int c) {
    if (c)
        __builtin_return(p);
    for (;;) {}
}
__attribute__((noreturn)) void parenthesized(void *p, int c) {
    if (c)
        (__builtin_return)(p);
}
__attribute__((noreturn)) void after_return(void *p, int c) {
    if (c) return;
    __builtin_return(p);
}
__attribute__((noreturn)) void before_return(void *p, int c) {
    if (c) __builtin_return(p);
    return;
}
__attribute__((noreturn)) void twice(void *p, int c) {
    if (c) __builtin_return(p);
    __builtin_return(p);
}
__attribute__((noreturn)) void in_loop(void *p, int c) {
    while (c) { if (c == 3) __builtin_return(p); c++; }
}
__attribute__((noreturn)) void never(void *p) {
    if (0) __builtin_return(p);
    for (;;) {}
}
__attribute__((noreturn)) void unreached(void *p) {
    for (;;) {}
    __builtin_return(p);
}
