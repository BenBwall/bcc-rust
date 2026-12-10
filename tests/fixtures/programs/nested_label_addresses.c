/* GNU labels as values across GNU nested functions: a nested function takes
   the address of a label its definer declares with `__label__`, and the
   definer's `goto *` jumps to it. Prints what GCC 13 prints at -O0 and -O2.
   Reduced from gcc.c-torture/execute/920415-1.c and 920721-4.c. */
#include <stdio.h>

static void *saved;

/* 920415-1.c: the nested function returns the address. */
static int returned(void)
{
    __label__ out;
    void *target(void) { return &&out; }
    goto *target();
    return 1;
out:
    return 42;
}

/* 920721-4.c: a switch in the nested function chooses among the labels. */
static int chosen(int n)
{
    __label__ one, two, three, other;
    void *choose(int n)
    {
        switch (n) {
        case 1: return &&one;
        case 2: return &&two;
        case 3: return &&three;
        default: return &&other;
        }
    }
    goto *choose(n);
one:
    return 10;
two:
    return 20;
three:
    return 30;
other:
    return -1;
}

/* The address stored in an object of the definer and in a global, and the
   same label named in both functions. */
static int stored(int n)
{
    __label__ a, b;
    void *p = &&a;
    void set(int n)
    {
        if (n & 1)
            p = &&b;
        saved = n & 2 ? &&b : &&a;
    }
    set(n);
    if (n & 4)
        goto *saved;
    goto *p;
a:
    return 1;
b:
    return 2;
}

/* Static tables in the nested function: addresses, and differences from
   one label of the definer to another. */
static int tables(int n)
{
    __label__ a, b, c;
    void *address(int n)
    {
        static void *const table[] = { &&a, &&b, &&c };
        return table[n];
    }
    int offset(int n)
    {
        static const int table[] = { &&a - &&a, &&b - &&a, &&c - &&a };
        return table[n];
    }
    int r = 0;
    static int pass;
    if (pass++ & 1)
        goto *address(n);
    goto *(&&a + offset(n));
a:
    r += 100;
b:
    r += 10;
c:
    return r + 1;
}

/* Two levels: the innermost function names a label of each function
   around it, and has a computed goto of its own. */
static int levels(int n)
{
    __label__ outer;
    int r = 0;
    void *middle(int n)
    {
        __label__ mid;
        void *got;
        void *inner(int n)
        {
            static void *const own[] = { &&x, &&y };
            goto *own[n & 1];
        x:
            return &&outer;
        y:
            return &&mid;
        }
        got = inner(n);
        if (got == 0)
            return 0;
        r += 5;
        if (n & 1)
            goto *got;
        return got;
    mid:
        r += 70;
        return &&outer;
    }
    goto *middle(n);
outer:
    return r + 1000;
}

/* A label of a block, a recursive definer and a call through a pointer:
   every activation's label has the one address. */
static int recursive(int depth)
{
    int r = depth;
    {
        __label__ done;
        void *target(void) { return &&done; }
        void *(*call)(void) = target;
        void *here = call();
        if (depth > 0) {
            r += recursive(depth - 1);
            if (saved != here)
                r += 1000;
        }
        saved = here;
        goto *here;
        r = -1;
    done:
        r += 100;
    }
    return r;
}

int main(void)
{
    printf("%d\n", returned());
    printf("%d %d %d %d %d\n", chosen(0), chosen(1), chosen(2), chosen(3), chosen(4));
    for (int i = 0; i < 8; i++)
        printf("%d%c", stored(i), i == 7 ? '\n' : ' ');
    for (int i = 0; i < 3; i++)
        printf("%d %d%c", tables(i), tables(i), i == 2 ? '\n' : ' ');
    printf("%d %d\n", levels(0), levels(1));
    printf("%d\n", recursive(3));
    return 0;
}
