/* -fshort-enums: an enumeration without a fixed underlying type takes the
   smallest integer type its range fits, unsigned for a nonnegative range
   (gcc.dg/torture/pr71598-2.c). An object of that type is accessed as its
   compatible type, here through pointers of that type. */

extern int printf(const char *, ...);

enum e1 { c1 = -__INT_MAX__ };
enum e2 { c2 = __SHRT_MAX__ + 1 };
enum e3 { c3 = __SCHAR_MAX__ };
enum e4 { c4 = -1 };
enum e5 { c5 = 0x10000 };
enum e6 { c6 = 0x100000000 };

struct holder {
    char c;
    enum e3 small;
    enum e2 medium;
};

__attribute__((noinline)) int f(enum e1 *p, signed int *q) {
    *p = c1;
    *q = 2;
    return *p;
}

__attribute__((noinline)) int g(enum e2 *p, unsigned short *q) {
    *p = c2;
    *q = 2;
    return *p;
}

__attribute__((noinline)) int h(enum e3 *p, unsigned char *q) {
    *p = c3;
    *q = 2;
    return *p;
}

int main(void) {
    signed x;
    unsigned short y;
    unsigned char z;
    enum e3 three = c3;
    enum e4 four = c4;
    printf("%d %d %d %d %d %d %d\n", (int)sizeof(enum e1), (int)sizeof(enum e2),
           (int)sizeof(enum e3), (int)sizeof(enum e4), (int)sizeof(enum e5),
           (int)sizeof(enum e6), (int)sizeof(struct holder));
    printf("%d %d %d %d\n", f(&x, &x), g(&y, &y), h(&z, &z), (three - 200 < 0) + (four < 0));
    return 0;
}
