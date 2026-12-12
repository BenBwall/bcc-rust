/* GCC's hardbool types: every integer operand type, the default, a custom
   and a swapped representation, and each kind of operation that reads,
   writes or converts a value of such a type. The expected output is GCC
   14.2's (`hardbool.expected`). */

int printf(const char *, ...);
void *memcpy(void *, const void *, unsigned long);

/* The stored pattern of an object, as unsigned bytes from the lowest. */
static void bytes(const char *name, const void *object, unsigned long size) {
    const unsigned char *p = object;
    printf("%s =", name);
    for (unsigned long i = 0; i < size; i++)
        printf(" %02x", p[i]);
    printf("\n");
}
#define SHOW(x) bytes(#x, &(x), sizeof(x))

#define VARIANT(name, base, ...)                                               \
    typedef base __attribute__((hardbool(__VA_ARGS__))) name;                  \
    static name name##_static = 0, name##_true = 1;                            \
    static void name##_check(void) {                                           \
        name f = 0, t = 5;                                                     \
        printf(#name ": f=%d t=%d !f=%d !t=%d sizeof=%d\n", f, t, !f, !t,      \
               (int)sizeof(name));                                             \
        SHOW(f);                                                               \
        SHOW(t);                                                               \
        SHOW(name##_static);                                                   \
        SHOW(name##_true);                                                     \
        printf("  cast: %d %d %d\n", (int)(name)7, (int)(name)0,               \
               (int)(name)0.25);                                               \
    }

VARIANT(h_char, char)
VARIANT(h_schar, signed char, 0x5a)
VARIANT(h_uchar, unsigned char, 1, 0)
VARIANT(h_short, short, 0x5aa5)
VARIANT(h_ushort, unsigned short)
VARIANT(h_int, int, 0xa53cc35a)
VARIANT(h_uint, unsigned int, 7, 9)
VARIANT(h_long, long, -1)
VARIANT(h_ulong, unsigned long, 0xa53cc35a)
VARIANT(h_llong, long long, 0x781ee187a53cc35all)
VARIANT(h_ullong, unsigned long long, 0, 0x8000000000000000ull)
VARIANT(h_int128, __int128, 3)
VARIANT(h_uint128, unsigned __int128, ((unsigned __int128)1 << 127), 0)

typedef unsigned char __attribute__((hardbool(0x5a))) hb;
typedef unsigned char __attribute__((__hardbool__(1, 0))) zb;
typedef signed char __attribute__((hardbool(0x5a))) shb;

/* Static initializers fold the truth of their value. */
static hb s_int = 2, s_zero = 0, s_float = 0.5, s_address = (hb)&s_int;
static int s_back = (hb)3, s_back_zero = (hb)0;
static hb s_array[4] = {1, 0, 1};
static _Atomic hb s_atomic = 1;

struct record {
    hb a[2];
    hb x : 2;
    shb y : 5;
    zb z : 1;
    int after;
};
static struct record s_record = {{1, 0}, 1, 0, 1, 42};

union pun {
    hb value;
    unsigned char raw;
};

static int take(hb v) { return v ? 10 : 20; }
static struct record make(int x) {
    struct record r = {{1, 0}, 0, 0, 0, 0};
    r.x = x;
    return r;
}
static int vla(hb n) {
    int a[n + 1];
    return (int)sizeof a;
}
static hb give(int v) { return v; }
static hb pass(hb v) { return v; }
static int count(int n, ...);

static int count(int n, ...) {
    __builtin_va_list ap;
    __builtin_va_start(ap, n);
    int sum = 0;
    for (int i = 0; i < n; i++)
        sum = sum * 10 + __builtin_va_arg(ap, int);
    __builtin_va_end(ap);
    return sum;
}

int main(void) {
    h_char_check();
    h_schar_check();
    h_uchar_check();
    h_short_check();
    h_ushort_check();
    h_int_check();
    h_uint_check();
    h_long_check();
    h_ulong_check();
    h_llong_check();
    h_ullong_check();
    h_int128_check();
    h_uint128_check();

    SHOW(s_int);
    SHOW(s_zero);
    SHOW(s_float);
    SHOW(s_address);
    printf("s_back=%d s_back_zero=%d\n", s_back, s_back_zero);
    SHOW(s_array);
    SHOW(s_atomic);
    SHOW(s_record);

    /* Reads convert to _Bool: arithmetic, comparisons and promotions. */
    hb t = 1, f = 0;
    zb z = t;
    printf("arith: %d %d %d %d %d\n", t + t, t - f, t * 3, -t, ~f);
    printf("compare: %d %d %d %d %d\n", t == 1, f == 0, t == f, t > f,
           t == z);
    printf("logic: %d %d %d %d\n", t && f, t || f, !t, t ? 7 : 8);
    printf("comma: %d\n", (f, t));
    printf("shift: %d\n", t << 4);
    switch (t) {
    case 0: printf("switch 0\n"); break;
    case 1: printf("switch 1\n"); break;
    }
    printf("types: %d %d %d %d\n", (int)sizeof(t), (int)sizeof(+t),
           (int)sizeof(t + 0), (int)sizeof((f, t)));
    printf("generic: %d %d %d\n", _Generic(t, hb: 1, default: 0),
           _Generic(+t, int: 1, default: 0), _Generic((f, t), _Bool: 1, default: 0));
    __typeof__(t) same = 0;
    SHOW(same);
    __auto_type decayed = t;
    printf("auto: %d %d\n", (int)sizeof(decayed), _Generic(decayed, _Bool: 1, default: 0));
    SHOW(z);

    /* Writes convert as to _Bool and store the pattern. */
    hb w = 0;
    w = 5;
    SHOW(w);
    w = 0.0;
    SHOW(w);
    w = (hb)(void *)&w;
    SHOW(w);
    w = z;
    SHOW(w);
    w = (t = 0);
    SHOW(w);
    SHOW(t);
    t = 1;
    hb copy = t;
    SHOW(copy);
    double d = t;
    long double ld = f;
    printf("floating: %g %Lg\n", d, ld);
    void *p = (void *)t;
    printf("pointer: %d\n", p == (void *)1);

    /* Calls, returns and variadic arguments. */
    printf("calls: %d %d %d %d\n", take(t), take(f), take(3), give(9));
    hb r = pass(f);
    SHOW(r);
    r = give(0);
    SHOW(r);
    printf("varargs: %d\n", count(3, t, f, t));

    /* Bit-fields hold the patterns cut to their width. */
    struct record local = {{0, 1}, 0, 1, 0, 7};
    bytes("local", &local, 3); /* the padding after is unspecified */
    local.x = 9;
    local.y = 0;
    local.z = 0;
    printf("fields: %d %d %d %d\n", local.x, local.y, local.z, local.after);
    bytes("local", &local, 3); /* the padding after is unspecified */
    struct record copied = local;
    printf("copied: %d %d\n", copied.a[1], copied.x);

    /* Arrays, compound literals, unions and copies of valid patterns. */
    /* GCC 14 zero-fills the elements an initializer leaves out; reading
       one would trap, since zero is no pattern of `hb`. */
    hb array[3] = {1};
    SHOW(array);
    printf("array: %d\n", array[0]);
    printf("literal: %d\n", (hb){7} + (zb){0});
    union pun u;
    u.raw = 0xa5;
    printf("union: %d\n", u.value);
    u.value = 0;
    printf("union raw: %02x\n", u.raw);
    unsigned char raw = 0xa5;
    hb from_bytes;
    memcpy(&from_bytes, &raw, 1);
    printf("memcpy: %d\n", from_bytes);

    /* Qualified objects. */
    volatile hb v = 1;
    const hb c = 0;
    _Atomic hb a = 0;
    a = v;
    printf("qualified: %d %d %d\n", v, c, a);

    /* GNU `?:` converts its first operand once, as any read. */
    hb of = 0, ot = 1;
    printf("omitted: %d %d %d %d\n", of ?: 2, ot ?: 2, v ?: 3, a ?: 4);
    /* A variable length array's bound and a member of a structure value. */
    printf("vla: %d %d member: %d %d\n", vla(of), vla(ot), make(0).x, make(5).x);
    /* A narrower bit-field, and an assignment to one, have a type of their
       own width, which only `default` selects; a full-width one is `hb`. */
    struct { hb narrow : 3; hb full : 8; } bits = {0, 0};
    printf("generic: %d %d %d\n", _Generic(bits.narrow, hb: 1, default: 2),
           _Generic(bits.narrow = 1, hb: 1, default: 2), _Generic(bits.full, hb: 1, default: 2));
    printf("classify: %d\n", __builtin_classify_type(of));
    SHOW(a);
    return 0;
}
