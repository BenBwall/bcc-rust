/* -finstrument-functions: each function a unit defines calls
   __cyg_profile_func_enter on entry and __cyg_profile_func_exit before it
   returns, with its own address and its call site; no_instrument_function
   leaves a function out, and so does an inline definition that supplies no
   external definition (GNU extern inline, C99 inline), as in GCC and
   Clang, which neither reports nor needs the external symbol. A static
   inline function reports itself wherever its body is expanded. The
   routines log each call, and main checks the log: main exits 0, or the
   number of the first check that failed. */

#define NOCHK __attribute__((no_instrument_function))

enum { ENTER = 1, EXIT = 2, CLEANUP = 3 };

struct event {
    int kind;
    void *fn;
    void *site;
};

static struct event log_[64];
static int logged;

NOCHK void __cyg_profile_func_enter(void *fn, void *site) {
    if (logged < 64)
        log_[logged++] = (struct event){ENTER, fn, site};
}

NOCHK void __cyg_profile_func_exit(void *fn, void *site) {
    if (logged < 64)
        log_[logged++] = (struct event){EXIT, fn, site};
}

NOCHK static void cleaned(int *p) {
    if (logged < 64)
        log_[logged++] = (struct event){CLEANUP, p, 0};
}

struct pair {
    long a, b, c;
};

__attribute__((noinline)) int leaf(int x) { return x + 1; }

__attribute__((noinline)) static void nothing(void) {}

__attribute__((noinline)) static struct pair record(long a) {
    struct pair p = {a, a + 1, a + 2};
    return p;
}

__attribute__((noinline)) int early(int x) {
    if (x > 0)
        return leaf(x);
    return 0;
}

__attribute__((noinline)) int scoped(int x) {
    int guard __attribute__((cleanup(cleaned))) = x;
    return guard * 2;
}

__attribute__((noinline)) NOCHK int quiet(int x) { return leaf(x); }

__attribute__((noinline)) int implicit(int x) {
    if (x)
        logged += 0;
}

/* Inline definitions without an external definition: none is defined in
   any other unit, so the program links only if every call expands them. */
extern inline __attribute__((gnu_inline, always_inline)) int gnu_inline_only(int x) {
    return x + 1;
}

inline __attribute__((always_inline)) int c99_inline_only(int x) { return x + 2; }

static inline int static_inline(int x) { return x + 3; }

static inline __attribute__((always_inline)) int static_always(int x) { return x + 4; }

static int expect(int at, int kind, void *fn) {
    return at < logged && log_[at].kind == kind && log_[at].fn == fn
        && (kind == CLEANUP || log_[at].site != 0);
}

NOCHK int main(void) {
    logged = 0;
    if (leaf(1) != 2 || logged != 2)
        return 1;
    if (!expect(0, ENTER, (void *)leaf) || !expect(1, EXIT, (void *)leaf))
        return 2;
    if (log_[0].site != log_[1].site)
        return 3;

    logged = 0;
    nothing();
    if (logged != 2 || !expect(0, ENTER, (void *)nothing) || !expect(1, EXIT, (void *)nothing))
        return 4;

    logged = 0;
    if (record(5).c != 7 || logged != 2 || !expect(0, ENTER, (void *)record)
        || !expect(1, EXIT, (void *)record))
        return 5;

    logged = 0;
    if (early(3) != 4 || logged != 4)
        return 6;
    if (!expect(0, ENTER, (void *)early) || !expect(1, ENTER, (void *)leaf)
        || !expect(2, EXIT, (void *)leaf) || !expect(3, EXIT, (void *)early))
        return 7;
    if (log_[1].site == log_[0].site)
        return 8;

    logged = 0;
    if (early(0) != 0 || logged != 2 || !expect(1, EXIT, (void *)early))
        return 9;

    /* The cleanup runs before the function exits. */
    logged = 0;
    if (scoped(4) != 8 || logged != 3 || !expect(0, ENTER, (void *)scoped)
        || log_[1].kind != CLEANUP || !expect(2, EXIT, (void *)scoped))
        return 10;

    /* no_instrument_function: only the callee it calls reports. */
    logged = 0;
    if (quiet(1) != 2 || logged != 2 || !expect(0, ENTER, (void *)leaf))
        return 11;

    /* The closing brace returns too. */
    logged = 0;
    implicit(1);
    if (logged != 2 || !expect(1, EXIT, (void *)implicit))
        return 12;
    /* Inline-only bodies report nothing; static inline ones report
       themselves, inlined or not. */
    logged = 0;
    if (gnu_inline_only(1) != 2 || c99_inline_only(1) != 3 || logged != 0)
        return 13;
    if (static_inline(1) != 4 || logged != 2 || !expect(0, ENTER, (void *)static_inline)
        || !expect(1, EXIT, (void *)static_inline))
        return 14;
    logged = 0;
    if (static_always(1) != 5 || logged != 2 || !expect(0, ENTER, (void *)static_always))
        return 15;
    return 0;
}
