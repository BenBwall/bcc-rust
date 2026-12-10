/* GNU global register variables (GCC manual, "Global Register Variables"):
   each variable is its register in every function of the unit, the ones
   defined before the declaration included.  The registers are macros so
   that one run can take `%rbx`, which LLVM cannot reserve.  `main` saves
   and restores them, since its caller expects them preserved.  With
   -DOTHER_UNIT the functions of `global_register_other.c` update the
   variables from a second translation unit. */
#include <setjmp.h>

int printf(const char *, ...);
void qsort(void *, unsigned long, unsigned long,
           int (*)(const void *, const void *));

#ifndef R1
#define R1 "r12"
#endif
#ifndef R2
#define R2 "r13"
#endif
#ifndef R3
#define R3 "r14"
#endif
#ifndef R4
#define R4 "r15"
#endif

long bump(long);

/* Defined before the declarations: six values live across calls that
   assign the variable, which a callee-saved register would hold. */
long before(long a, long b, long c, long d, long e, long f) {
    long r = bump(a);
    r += bump(b);
    r += bump(c);
    r += bump(d);
    r += bump(e);
    r += bump(f);
    return r + a + b + c + d + e + f;
}

register long counter __asm__(R1);
register int *cursor __asm__(R2);
register unsigned char narrow __asm__(R3);
register signed char negative __asm__(R4);

long bump(long v) {
    counter += v;
    return v * 2;
}

/* A read before a call is the value before it, whatever the callee
   assigns: LLVM takes `llvm.read_register` from the register after the
   call at -O2. */
__attribute__((noinline)) static long around_call(void) {
    long first = counter;
    bump(3);
    long second = counter;
    return first * 100 + second;
}

/* `qsort` may keep a value of its own in the register, so the callback
   saves it, uses the variable and restores it. */
static long direction;
static int compare(const void *a, const void *b) {
    long saved = counter;
    counter = direction;
    int order = (*(const int *)a - *(const int *)b) * (int)counter;
    counter = saved;
    return order;
}

static jmp_buf environment;
__attribute__((noinline)) static void leave(void) {
    counter = 7;
    longjmp(environment, 1);
}

/* A jump to a label of an enclosing function keeps what the jumping
   function assigned (GCC PR rtl-optimization/51447). */
static long jump_out(void) {
    __label__ landed;
    __attribute__((noinline)) void inner(long v) {
        counter = v;
        goto landed;
    }
    counter = 1;
    inner(40);
    return -1;
landed:
    return counter + 2;
}

#ifdef OTHER_UNIT
void other_unit(long);
#endif

static int numbers[5] = {5, 3, 1, 4, 2};

int main(void) {
    long saved_counter = counter;
    int *saved_cursor = cursor;
    unsigned char saved_narrow = narrow;
    signed char saved_negative = negative;

    counter = 100;
    cursor = numbers;
    narrow = 250;
    narrow += 10;
    negative = -3;
    negative *= 2;
    long sum = before(1, 2, 3, 4, 5, 6);
    printf("%ld %ld %d %d %d\n", sum, counter, *cursor, narrow, negative);

    direction = -1;
    qsort(numbers, 5, sizeof(int), compare);
    printf("%d %d %ld\n", numbers[0], numbers[4], counter);
    cursor++;
    printf("%d %d\n", *cursor, cursor[2]);

    /* `longjmp` restores the value the variable had at the `setjmp`. */
    counter = 1;
    if (setjmp(environment) == 0) {
        counter = 2;
        leave();
    }
    printf("%ld\n", counter);

    for (int i = 0; i < 3; i++) {
        counter++;
        bump(i);
    }
    printf("%ld\n", counter);
    printf("%ld\n", around_call());
    printf("%ld\n", jump_out());

#ifdef OTHER_UNIT
    counter = 5;
    cursor = numbers;
    other_unit(3);
    printf("%ld %d\n", counter, *cursor);
#endif

    counter = saved_counter;
    cursor = saved_cursor;
    narrow = saved_narrow;
    negative = saved_negative;
    return 0;
}
