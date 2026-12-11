/* The second translation unit of `global_register.c`: it declares two of
   the variables in the same registers and assigns them, which the first
   unit reads after the call. */
#ifndef R1
#define R1 "r12"
#endif
#ifndef R2
#define R2 "r13"
#endif

register long counter __asm__(R1);
register int *cursor __asm__(R2);

static long triple(long v) { return v * 3; }

void other_unit(long steps) {
    for (long i = 0; i < steps; i++) {
        counter += triple(i + 1);
        cursor++;
    }
}
