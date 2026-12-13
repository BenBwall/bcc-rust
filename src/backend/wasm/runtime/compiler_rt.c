/* The compiler-rt routines the WebAssembly back end calls: 128-bit integer
   multiplication, division and shifts, conversions between __int128 and
   the floating types, binary128 arithmetic, the powers __builtin_powi
   computes, the __fp16 conversions, and complex multiplication and
   division, written on 64-bit halves so that none of them calls itself. Their names
   and signatures are compiler-rt's, as Clang calls them on wasm32 (an
   __int128 result is returned through a pointer passed first). */
#include <stdint.h>

typedef __int128 ti_int;
typedef unsigned __int128 tu_int;

typedef union {
    tu_int all;
    struct {
        uint64_t low, high;
    } s;
} twords;

static tu_int make(uint64_t high, uint64_t low) {
    twords r;
    r.s.low = low;
    r.s.high = high;
    return r.all;
}

static uint64_t low_of(tu_int a) {
    twords w;
    w.all = a;
    return w.s.low;
}

static uint64_t high_of(tu_int a) {
    twords w;
    w.all = a;
    return w.s.high;
}

/* The 128-bit product of two 64-bit values. */
static void multiply64(uint64_t a, uint64_t b, uint64_t *high, uint64_t *low) {
    uint64_t a0 = (uint32_t)a, a1 = a >> 32, b0 = (uint32_t)b, b1 = b >> 32;
    uint64_t p00 = a0 * b0, p01 = a0 * b1, p10 = a1 * b0, p11 = a1 * b1;
    uint64_t middle = (p00 >> 32) + (uint32_t)p01 + (uint32_t)p10;
    *low = (middle << 32) | (uint32_t)p00;
    *high = p11 + (p01 >> 32) + (p10 >> 32) + (middle >> 32);
}

ti_int __multi3(ti_int a, ti_int b) {
    uint64_t al = low_of((tu_int)a), ah = high_of((tu_int)a);
    uint64_t bl = low_of((tu_int)b), bh = high_of((tu_int)b);
    uint64_t high, low;
    multiply64(al, bl, &high, &low);
    high += al * bh + ah * bl;
    return (ti_int)make(high, low);
}

ti_int __ashlti3(ti_int a, int b) {
    uint64_t low = low_of((tu_int)a), high = high_of((tu_int)a);
    b &= 127;
    if (b == 0)
        return a;
    if (b >= 64)
        return (ti_int)make(low << (b - 64), 0);
    return (ti_int)make((high << b) | (low >> (64 - b)), low << b);
}

tu_int __lshrti3(tu_int a, int b) {
    uint64_t low = low_of(a), high = high_of(a);
    b &= 127;
    if (b == 0)
        return a;
    if (b >= 64)
        return make(0, high >> (b - 64));
    return make(high >> b, (low >> b) | (high << (64 - b)));
}

ti_int __ashrti3(ti_int a, int b) {
    uint64_t low = low_of((tu_int)a), high = high_of((tu_int)a);
    int64_t signed_high = (int64_t)high;
    b &= 127;
    if (b == 0)
        return a;
    if (b >= 64)
        return (ti_int)make((uint64_t)(signed_high >> 63), (uint64_t)(signed_high >> (b - 64)));
    return (ti_int)make((uint64_t)(signed_high >> b), (low >> b) | (high << (64 - b)));
}

/* Unsigned division with remainder by shift and subtract. */
static tu_int divide(tu_int n, tu_int d, tu_int *remainder) {
    uint64_t nh = high_of(n), nl = low_of(n), dh = high_of(d), dl = low_of(d);
    if (dh == 0 && nh == 0) {
        if (remainder)
            *remainder = make(0, nl % dl);
        return make(0, nl / dl);
    }
    uint64_t qh = 0, ql = 0, rh = 0, rl = 0;
    for (int i = 127; i >= 0; i--) {
        /* r = (r << 1) | bit i of n */
        rh = (rh << 1) | (rl >> 63);
        rl = (rl << 1) | ((i >= 64 ? nh >> (i - 64) : nl >> i) & 1);
        if (rh > dh || (rh == dh && rl >= dl)) {
            uint64_t borrow = rl < dl;
            rl -= dl;
            rh -= dh + borrow;
            if (i >= 64)
                qh |= 1ull << (i - 64);
            else
                ql |= 1ull << i;
        }
    }
    if (remainder)
        *remainder = make(rh, rl);
    return make(qh, ql);
}

static tu_int negate(tu_int a) {
    uint64_t low = low_of(a), high = high_of(a);
    return make(~high + (low == 0), ~low + 1);
}

static int negative(ti_int a) { return (int64_t)high_of((tu_int)a) < 0; }

tu_int __udivti3(tu_int a, tu_int b) { return divide(a, b, 0); }

tu_int __umodti3(tu_int a, tu_int b) {
    tu_int r;
    divide(a, b, &r);
    return r;
}

ti_int __divti3(ti_int a, ti_int b) {
    int sign = negative(a) != negative(b);
    tu_int ua = negative(a) ? negate((tu_int)a) : (tu_int)a;
    tu_int ub = negative(b) ? negate((tu_int)b) : (tu_int)b;
    tu_int q = divide(ua, ub, 0);
    return (ti_int)(sign ? negate(q) : q);
}

ti_int __modti3(ti_int a, ti_int b) {
    tu_int ua = negative(a) ? negate((tu_int)a) : (tu_int)a;
    tu_int ub = negative(b) ? negate((tu_int)b) : (tu_int)b;
    tu_int r;
    divide(ua, ub, &r);
    return (ti_int)(negative(a) ? negate(r) : r);
}

static int leading_zeros64(uint64_t x) {
    int n = 0;
    if (!x)
        return 64;
    while (!(x >> 63)) {
        x <<= 1;
        n++;
    }
    return n;
}

/* An unsigned 128-bit value as a double, correctly rounded: the top 64
   bits with the rest folded into the last bit, which only breaks ties. */
static double unsigned_to_double(uint64_t high, uint64_t low) {
    if (high == 0)
        return (double)low;
    int shift = leading_zeros64(high);
    uint64_t top = shift ? (high << shift) | (low >> (64 - shift)) : high;
    uint64_t rest = shift ? low << shift : low;
    top |= rest != 0;
    double scale = 1.0;
    for (int i = 0; i < 64 - shift; i++)
        scale *= 2.0;
    return (double)top * scale;
}

static float unsigned_to_float(uint64_t high, uint64_t low) {
    if (high == 0)
        return (float)low;
    int shift = leading_zeros64(high);
    uint64_t top = shift ? (high << shift) | (low >> (64 - shift)) : high;
    uint64_t rest = shift ? low << shift : low;
    top |= rest != 0;
    float scale = 1.0f;
    for (int i = 0; i < 64 - shift; i++)
        scale *= 2.0f;
    return (float)top * scale;
}

double __floatuntidf(tu_int a) { return unsigned_to_double(high_of(a), low_of(a)); }
float __floatuntisf(tu_int a) { return unsigned_to_float(high_of(a), low_of(a)); }

double __floattidf(ti_int a) {
    if (negative(a)) {
        tu_int m = negate((tu_int)a);
        return -unsigned_to_double(high_of(m), low_of(m));
    }
    return unsigned_to_double(high_of((tu_int)a), low_of((tu_int)a));
}

float __floattisf(ti_int a) {
    if (negative(a)) {
        tu_int m = negate((tu_int)a);
        return -unsigned_to_float(high_of(m), low_of(m));
    }
    return unsigned_to_float(high_of((tu_int)a), low_of((tu_int)a));
}

/* Floating to integer conversions, exactly as compiler-rt's fp_fixint
   and fp_fixuint compute them from the sign, the unbiased exponent and
   the significand with its implicit bit: zero below 1 (and for any
   negative value when unsigned), the integer's maximum or minimum once
   the exponent reaches its width, and the shifted significand, wrapping
   to the width, otherwise. */
static tu_int fix_unsigned(int negative, int exponent, tu_int significand, int significand_bits, int width) {
    if (negative || exponent < 0)
        return 0;
    if (exponent >= width)
        return width == 128 ? make(~0ull, ~0ull) : ((tu_int)1 << width) - 1;
    return exponent < significand_bits ? significand >> (significand_bits - exponent)
                                       : significand << (exponent - significand_bits);
}

static tu_int fix_signed(int negative, int exponent, tu_int significand, int significand_bits, int width) {
    if (exponent < 0)
        return 0;
    tu_int max = width == 128 ? make(~0ull >> 1, ~0ull) : ((tu_int)1 << (width - 1)) - 1;
    if (exponent >= width)
        return negative ? negate(max) - 1 : max;
    tu_int r = exponent < significand_bits ? significand >> (significand_bits - exponent)
                                           : significand << (exponent - significand_bits);
    return negative ? negate(r) : r;
}

/* A double's sign, unbiased exponent and significand. */
static void double_parts(double x, int *negative, int *exponent, tu_int *significand) {
    union {
        double d;
        uint64_t u;
    } v = {x};
    *negative = (int)(v.u >> 63);
    *exponent = (int)((v.u >> 52) & 0x7FF) - 1023;
    *significand = make(0, (v.u & ((1ull << 52) - 1)) | (1ull << 52));
}

tu_int __fixunsdfti(double x) {
    int negative, exponent;
    tu_int significand;
    double_parts(x, &negative, &exponent, &significand);
    return fix_unsigned(negative, exponent, significand, 52, 128);
}

ti_int __fixdfti(double x) {
    int negative, exponent;
    tu_int significand;
    double_parts(x, &negative, &exponent, &significand);
    return (ti_int)fix_signed(negative, exponent, significand, 52, 128);
}

/* Every float is exactly a double, NaNs and infinities included. */
tu_int __fixunssfti(float x) { return __fixunsdfti(x); }
ti_int __fixsfti(float x) { return __fixdfti(x); }

/* IEEE binary128, which long double is on wasm32: arithmetic, comparisons
   and conversions as compiler-rt's soft-float routines compute them,
   rounding to nearest with ties to even. The significand has 112 stored
   bits, the exponent 15 with a bias of 16383. */

#define Q_SIGNIFICAND_BITS 112
#define Q_EXPONENT_MAX 0x7FFF
#define Q_BIAS 16383

typedef union {
    long double f;
    tu_int u;
} qbits;

static tu_int q_bits(long double x) {
    qbits v;
    v.f = x;
    return v.u;
}

static long double q_value(tu_int u) {
    qbits v;
    v.u = u;
    return v.f;
}

static tu_int q_sign_bit(void) { return make(1ull << 63, 0); }
static tu_int q_implicit(void) { return make(1ull << 48, 0); }
static tu_int q_significand_mask(void) { return make((1ull << 48) - 1, ~0ull); }
static tu_int q_infinity(void) { return make(0x7FFFull << 48, 0); }
static tu_int q_quiet_bit(void) { return make(1ull << 47, 0); }

static int leading_zeros128(tu_int a) {
    uint64_t high = high_of(a);
    return high ? leading_zeros64(high) : 64 + leading_zeros64(low_of(a));
}

/* Normalizes a subnormal significand, returning its exponent. */
static int q_normalize(tu_int *significand) {
    int shift = leading_zeros128(*significand) - leading_zeros128(q_implicit());
    *significand <<= shift;
    return 1 - shift;
}

/* Rounds and packs a result whose significand carries three extra low
   bits (guard, round, sticky) with the implicit bit at 115. */
static long double q_round_pack(tu_int sign, int exponent, tu_int significand) {
    if (exponent >= Q_EXPONENT_MAX)
        return q_value(q_infinity() | sign);
    if (exponent <= 0) {
        int shift = 1 - exponent;
        if (shift >= 128) {
            significand = significand != 0;
        } else {
            tu_int lost = significand << (128 - shift);
            significand = (significand >> shift) | (lost != 0);
        }
        exponent = 0;
    }
    int round = (int)(low_of(significand) & 7);
    tu_int result = (significand >> 3) & q_significand_mask();
    result |= (tu_int)exponent << Q_SIGNIFICAND_BITS;
    if (round > 4)
        result++;
    else if (round == 4)
        result += result & 1;
    return q_value(result | sign);
}

long double __addtf3(long double a, long double b) {
    tu_int A = q_bits(a), B = q_bits(b);
    tu_int absA = A & ~q_sign_bit(), absB = B & ~q_sign_bit();
    tu_int infinity = q_infinity();
    if (absA - 1 >= infinity - 1 || absB - 1 >= infinity - 1) {
        if (absA > infinity)
            return q_value(A | q_quiet_bit());
        if (absB > infinity)
            return q_value(B | q_quiet_bit());
        if (absA == infinity)
            return (A ^ B) == q_sign_bit() ? q_value(infinity | q_quiet_bit()) : a;
        if (absB == infinity)
            return b;
        if (absA == 0)
            return absB == 0 ? q_value(A & B) : b;
        if (absB == 0)
            return a;
    }
    if (absB > absA) {
        tu_int t = A;
        A = B;
        B = t;
        t = absA;
        absA = absB;
        absB = t;
    }
    int aExp = (int)(absA >> Q_SIGNIFICAND_BITS), bExp = (int)(absB >> Q_SIGNIFICAND_BITS);
    tu_int aSig = A & q_significand_mask(), bSig = B & q_significand_mask();
    if (aExp == 0)
        aExp = q_normalize(&aSig);
    if (bExp == 0)
        bExp = q_normalize(&bSig);
    tu_int sign = A & q_sign_bit();
    int subtract = ((A ^ B) & q_sign_bit()) != 0;
    aSig = (aSig | q_implicit()) << 3;
    bSig = (bSig | q_implicit()) << 3;
    int align = aExp - bExp;
    if (align) {
        if (align < 128) {
            int sticky = (bSig << (128 - align)) != 0;
            bSig = (bSig >> align) | (tu_int)sticky;
        } else {
            bSig = 1;
        }
    }
    if (subtract) {
        aSig -= bSig;
        if (aSig == 0)
            return q_value(0);
        if (aSig < q_implicit() << 3) {
            int shift = leading_zeros128(aSig) - leading_zeros128(q_implicit() << 3);
            aSig <<= shift;
            aExp -= shift;
        }
    } else {
        aSig += bSig;
        if (aSig & (q_implicit() << 4)) {
            int sticky = (int)(low_of(aSig) & 1);
            aSig = (aSig >> 1) | (tu_int)sticky;
            aExp++;
        }
    }
    return q_round_pack(sign, aExp, aSig);
}

long double __subtf3(long double a, long double b) {
    return __addtf3(a, q_value(q_bits(b) ^ q_sign_bit()));
}

/* The 256-bit product of two 128-bit values, as high and low halves. */
static void multiply128(tu_int a, tu_int b, tu_int *high, tu_int *low) {
    uint64_t a0 = low_of(a), a1 = high_of(a), b0 = low_of(b), b1 = high_of(b);
    uint64_t p00h, p00l, p01h, p01l, p10h, p10l, p11h, p11l;
    multiply64(a0, b0, &p00h, &p00l);
    multiply64(a0, b1, &p01h, &p01l);
    multiply64(a1, b0, &p10h, &p10l);
    multiply64(a1, b1, &p11h, &p11l);
    /* word 1 = p00h + p01l + p10l, with carries into word 2 */
    tu_int word1 = (tu_int)p00h + p01l + p10l;
    tu_int word2 = (tu_int)p01h + p10h + p11l + high_of(word1);
    uint64_t word3 = p11h + high_of(word2);
    *low = make(low_of(word1), p00l);
    *high = make(word3, low_of(word2));
}

long double __multf3(long double a, long double b) {
    tu_int A = q_bits(a), B = q_bits(b);
    int aExp = (int)((A >> Q_SIGNIFICAND_BITS) & Q_EXPONENT_MAX);
    int bExp = (int)((B >> Q_SIGNIFICAND_BITS) & Q_EXPONENT_MAX);
    tu_int sign = (A ^ B) & q_sign_bit();
    tu_int aSig = A & q_significand_mask(), bSig = B & q_significand_mask();
    int scale = 0;
    tu_int infinity = q_infinity();
    if ((unsigned)aExp - 1 >= Q_EXPONENT_MAX - 1 || (unsigned)bExp - 1 >= Q_EXPONENT_MAX - 1) {
        tu_int absA = A & ~q_sign_bit(), absB = B & ~q_sign_bit();
        if (absA > infinity)
            return q_value(A | q_quiet_bit());
        if (absB > infinity)
            return q_value(B | q_quiet_bit());
        if (absA == infinity)
            return absB ? q_value(absA | sign) : q_value(infinity | q_quiet_bit());
        if (absB == infinity)
            return absA ? q_value(absB | sign) : q_value(infinity | q_quiet_bit());
        if (!absA || !absB)
            return q_value(sign);
        if (absA < q_implicit())
            scale += q_normalize(&aSig);
        if (absB < q_implicit())
            scale += q_normalize(&bSig);
    }
    aSig |= q_implicit();
    bSig |= q_implicit();
    tu_int high, low;
    multiply128(aSig, bSig << 15, &high, &low);
    int exponent = aExp + bExp - Q_BIAS + scale;
    if (high & q_implicit()) {
        exponent++;
    } else {
        high = (high << 1) | (low >> 127);
        low <<= 1;
    }
    if (exponent >= Q_EXPONENT_MAX)
        return q_value(infinity | sign);
    if (exponent <= 0) {
        int shift = 1 - exponent;
        if (shift >= 128)
            return q_value(sign);
        int sticky = (low << (128 - shift)) != 0;
        low = (high << (128 - shift)) | (low >> shift) | (tu_int)sticky;
        high >>= shift;
    } else {
        high &= q_significand_mask();
        high |= (tu_int)exponent << Q_SIGNIFICAND_BITS;
    }
    high |= sign;
    if (low > q_sign_bit())
        high++;
    else if (low == q_sign_bit())
        high += high & 1;
    return q_value(high);
}

long double __divtf3(long double a, long double b) {
    tu_int A = q_bits(a), B = q_bits(b);
    int aExp = (int)((A >> Q_SIGNIFICAND_BITS) & Q_EXPONENT_MAX);
    int bExp = (int)((B >> Q_SIGNIFICAND_BITS) & Q_EXPONENT_MAX);
    tu_int sign = (A ^ B) & q_sign_bit();
    tu_int aSig = A & q_significand_mask(), bSig = B & q_significand_mask();
    tu_int infinity = q_infinity();
    tu_int absA = A & ~q_sign_bit(), absB = B & ~q_sign_bit();
    if (absA > infinity)
        return q_value(A | q_quiet_bit());
    if (absB > infinity)
        return q_value(B | q_quiet_bit());
    if (absA == infinity)
        return absB == infinity ? q_value(infinity | q_quiet_bit()) : q_value(absA | sign);
    if (absB == infinity)
        return q_value(sign);
    if (!absA)
        return absB ? q_value(sign) : q_value(infinity | q_quiet_bit());
    if (!absB)
        return q_value(infinity | sign);
    if (aExp == 0)
        aExp = q_normalize(&aSig);
    if (bExp == 0)
        bExp = q_normalize(&bSig);
    aSig |= q_implicit();
    bSig |= q_implicit();
    int exponent = aExp - bExp + Q_BIAS;
    if (aSig < bSig) {
        aSig <<= 1;
        exponent--;
    }
    /* 116 quotient bits: the leading one, 112 more and three guard bits. */
    tu_int quotient = 0, remainder = aSig;
    for (int i = 0; i < 116; i++) {
        quotient <<= 1;
        if (remainder >= bSig) {
            remainder -= bSig;
            quotient |= 1;
        }
        remainder <<= 1;
    }
    quotient |= (tu_int)(remainder != 0);
    return q_round_pack(sign, exponent, quotient);
}

/* Comparisons: __letf2 returns -1, 0 or 1 for less, equal and greater, and
   1 when unordered; __getf2 returns -1 when unordered. */
static int q_compare(long double a, long double b, int unordered) {
    tu_int A = q_bits(a), B = q_bits(b);
    tu_int absA = A & ~q_sign_bit(), absB = B & ~q_sign_bit();
    if (absA > q_infinity() || absB > q_infinity())
        return unordered;
    if ((absA | absB) == 0)
        return 0;
    ti_int sa = (ti_int)A, sb = (ti_int)B;
    if ((sa & sb) >= 0) {
        if (sa < sb)
            return -1;
        return sa == sb ? 0 : 1;
    }
    if (sa > sb)
        return -1;
    return sa == sb ? 0 : 1;
}

int __letf2(long double a, long double b) { return q_compare(a, b, 1); }
int __lttf2(long double a, long double b) { return q_compare(a, b, 1); }
int __eqtf2(long double a, long double b) { return q_compare(a, b, 1); }
int __netf2(long double a, long double b) { return q_compare(a, b, 1); }
int __getf2(long double a, long double b) { return q_compare(a, b, -1); }
int __gttf2(long double a, long double b) { return q_compare(a, b, -1); }

int __unordtf2(long double a, long double b) {
    return (q_bits(a) & ~q_sign_bit()) > q_infinity() || (q_bits(b) & ~q_sign_bit()) > q_infinity();
}

long double __extenddftf2(double x) {
    union {
        double d;
        uint64_t u;
    } v = {x};
    tu_int sign = make(v.u & (1ull << 63), 0);
    int exponent = (int)((v.u >> 52) & 0x7FF);
    tu_int significand = make(0, v.u & ((1ull << 52) - 1));
    if (exponent == 0x7FF)
        return q_value(sign | q_infinity() | (significand << 60));
    if (exponent == 0) {
        if (significand == 0)
            return q_value(sign);
        /* Subnormal: shift its leading one to the implicit position. */
        int shift = leading_zeros128(significand) - leading_zeros128(make(0, 1ull << 52));
        significand <<= shift;
        exponent = 1 - shift;
        significand &= make(0, (1ull << 52) - 1);
    }
    return q_value(sign | ((tu_int)(exponent - 1023 + Q_BIAS) << Q_SIGNIFICAND_BITS) | (significand << 60));
}

long double __extendsftf2(float x) { return __extenddftf2((double)x); }

/* Rounds a binary128 value to a format with `bits` stored significand bits
   and an exponent of `exponent_bits`, returning its bits. */
static uint64_t q_truncate(long double a, int bits, int exponent_bits) {
    tu_int A = q_bits(a);
    uint64_t sign = (uint64_t)(high_of(A) >> 63) << (bits + exponent_bits);
    tu_int absA = A & ~q_sign_bit();
    int max = (1 << exponent_bits) - 1;
    int bias = max >> 1;
    uint64_t infinity = (uint64_t)max << bits;
    if (absA > q_infinity()) {
        uint64_t payload = (uint64_t)((absA & q_significand_mask()) >> (Q_SIGNIFICAND_BITS - bits));
        return sign | infinity | (1ull << (bits - 1)) | payload;
    }
    int exponent = (int)(absA >> Q_SIGNIFICAND_BITS) - Q_BIAS + bias;
    tu_int significand = (absA & q_significand_mask()) | (absA >> Q_SIGNIFICAND_BITS ? q_implicit() : 0);
    if (exponent >= max)
        return sign | infinity;
    int drop = Q_SIGNIFICAND_BITS - bits;
    if (exponent <= 0) {
        drop += 1 - exponent;
        exponent = 0;
        if (drop > 120)
            return sign;
    }
    tu_int kept = significand >> drop;
    tu_int rest = significand & (((tu_int)1 << drop) - 1);
    tu_int half = (tu_int)1 << (drop - 1);
    uint64_t result = (uint64_t)kept & ((1ull << bits) - 1);
    result |= (uint64_t)exponent << bits;
    if (exponent == 0 && ((uint64_t)kept >> bits))
        result |= 1ull << bits;
    if (rest > half || (rest == half && (result & 1)))
        result++;
    return sign | result;
}

double __trunctfdf2(long double a) {
    union {
        uint64_t u;
        double d;
    } v = {q_truncate(a, 52, 11)};
    return v.d;
}

float __trunctfsf2(long double a) {
    union {
        uint32_t u;
        float f;
    } v = {(uint32_t)q_truncate(a, 23, 8)};
    return v.f;
}

/* A binary128 value's sign, unbiased exponent and significand. */
static void quad_parts(long double a, int *negative, int *exponent, tu_int *significand) {
    tu_int A = q_bits(a);
    *negative = (int)(high_of(A) >> 63);
    *exponent = (int)((A & ~q_sign_bit()) >> Q_SIGNIFICAND_BITS) - Q_BIAS;
    *significand = (A & q_significand_mask()) | q_implicit();
}

#define QUAD_FIX(name, type, fix, width)                                            \
    type name(long double a) {                                                      \
        int negative, exponent;                                                     \
        tu_int significand;                                                         \
        quad_parts(a, &negative, &exponent, &significand);                          \
        return (type)fix(negative, exponent, significand, Q_SIGNIFICAND_BITS, width); \
    }

QUAD_FIX(__fixtfti, ti_int, fix_signed, 128)
QUAD_FIX(__fixunstfti, tu_int, fix_unsigned, 128)
QUAD_FIX(__fixtfdi, long long, fix_signed, 64)
QUAD_FIX(__fixunstfdi, unsigned long long, fix_unsigned, 64)
QUAD_FIX(__fixtfsi, int, fix_signed, 32)
QUAD_FIX(__fixunstfsi, unsigned, fix_unsigned, 32)

/* An unsigned 128-bit integer as binary128, rounded to nearest even. */
static long double q_from_unsigned(tu_int m, int negative) {
    if (m == 0)
        return q_value(0);
    tu_int sign = negative ? q_sign_bit() : 0;
    int top = 127 - leading_zeros128(m);
    int exponent = top + Q_BIAS;
    tu_int significand;
    if (top <= Q_SIGNIFICAND_BITS) {
        significand = m << (Q_SIGNIFICAND_BITS - top);
        return q_value(sign | ((tu_int)exponent << Q_SIGNIFICAND_BITS) | (significand & q_significand_mask()));
    }
    /* Keep three extra bits for rounding, folding the rest into sticky. */
    int drop = top - Q_SIGNIFICAND_BITS - 3;
    tu_int sticky = drop > 0 ? (m << (128 - drop)) != 0 : 0;
    significand = (drop > 0 ? m >> drop : m << -drop) | sticky;
    return q_round_pack(sign, exponent, significand);
}

long double __floatsitf(int a) { return q_from_unsigned(a < 0 ? 0u - (unsigned)a : (unsigned)a, a < 0); }
long double __floatunsitf(unsigned a) { return q_from_unsigned(a, 0); }
long double __floatditf(long long a) {
    return q_from_unsigned(a < 0 ? 0ull - (unsigned long long)a : (unsigned long long)a, a < 0);
}
long double __floatunditf(unsigned long long a) { return q_from_unsigned(a, 0); }
long double __floattitf(ti_int a) {
    return negative(a) ? q_from_unsigned(negate((tu_int)a), 1) : q_from_unsigned((tu_int)a, 0);
}
long double __floatuntitf(tu_int a) { return q_from_unsigned(a, 0); }

/* x raised to the power m by repeated squaring, the reciprocal for a
   negative m, as libgcc's __powidf2 and its relatives compute it: an odd m
   starts from x itself. */
#define POWI(type, name)                                                     \
    type name(type x, int m) {                                               \
        unsigned n = m < 0 ? 0u - (unsigned)m : (unsigned)m;                 \
        type y = n % 2 ? x : 1;                                              \
        while (n >>= 1) {                                                    \
            x = x * x;                                                       \
            if (n % 2)                                                       \
                y = y * x;                                                   \
        }                                                                    \
        return m < 0 ? 1 / y : y;                                            \
    }
POWI(float, __powisf2)
POWI(double, __powidf2)
POWI(long double, __powitf2)

/* fmodl, exactly, by aligned subtraction of the significands. */
long double fmodl(long double x, long double y) {
    tu_int X = q_bits(x), Y = q_bits(y);
    tu_int sign = X & q_sign_bit();
    tu_int absX = X & ~q_sign_bit(), absY = Y & ~q_sign_bit();
    if (absY == 0 || absX >= q_infinity() || absY > q_infinity())
        return q_value(q_infinity() | q_quiet_bit());
    if (absX < absY)
        return x;
    int ex = (int)(absX >> Q_SIGNIFICAND_BITS), ey = (int)(absY >> Q_SIGNIFICAND_BITS);
    tu_int mx = absX & q_significand_mask(), my = absY & q_significand_mask();
    if (ex == 0)
        ex = q_normalize(&mx);
    if (ey == 0)
        ey = q_normalize(&my);
    mx |= q_implicit();
    my |= q_implicit();
    for (; ex > ey; ex--) {
        if (mx >= my)
            mx -= my;
        mx <<= 1;
    }
    if (mx >= my)
        mx -= my;
    if (mx == 0)
        return q_value(sign);
    while (mx < q_implicit()) {
        mx <<= 1;
        ey--;
    }
    if (ey <= 0) {
        mx >>= 1 - ey;
        ey = 0;
        return q_value(sign | mx);
    }
    return q_value(sign | ((tu_int)ey << Q_SIGNIFICAND_BITS) | (mx & q_significand_mask()));
}

/* __fp16, IEEE binary16 stored in an unsigned short, as compiler-rt's
   conversions take and return it where the target has no _Float16. Every
   conversion to binary16 rounds once, to nearest with ties to even; a NaN
   keeps the top of its payload and becomes quiet. */
typedef unsigned short hf_bits;

/* The binary16 nearest to a finite nonzero value, negative or not, of
   significand * 2^(exponent - 63), significand having its top bit set and
   sticky saying whether nonzero bits were dropped below it. */
static hf_bits h_round(int negative, int exponent, uint64_t significand, int sticky) {
    hf_bits sign = negative ? 0x8000u : 0;
    /* The value is 1.f * 2^exponent; binary16 normals reach 2^-14 to
       2^15, and its subnormals step by 2^-24. */
    int shift = exponent >= -14 ? 53 : 39 - exponent;
    if (shift > 64)
        return sign;
    uint64_t kept = shift == 64 ? 0 : significand >> shift;
    uint64_t rest = shift == 64 ? significand : significand << (64 - shift);
    /* Up past the halfway point, and from it to an even result. */
    if (rest > 1ull << 63 || (rest == 1ull << 63 && (sticky || (kept & 1))))
        kept++;
    if (exponent < -14)
        /* A subnormal, or the least normal when rounding carried into
           bit 10: the encoding is the count of 2^-24 either way. */
        return (hf_bits)(sign | kept);
    if (kept == 1u << 11) {
        kept >>= 1;
        exponent++;
    }
    if (exponent > 15)
        return (hf_bits)(sign | 0x7C00u);
    return (hf_bits)(sign | (unsigned)(exponent + 15) << 10 | (kept & 0x3FFu));
}

/* A NaN of binary16 from the payload bits below a quiet bit, the top
   payload bits first. */
static hf_bits h_nan(int negative, uint64_t payload_top) {
    return (hf_bits)((negative ? 0x8000u : 0) | 0x7E00u | (unsigned)(payload_top & 0x1FFu));
}

hf_bits __truncdfhf2(double x) {
    union {
        double f;
        uint64_t u;
    } v = {x};
    int negative = (int)(v.u >> 63), field = (int)(v.u >> 52 & 0x7FF);
    uint64_t fraction = v.u & ((1ull << 52) - 1);
    if (field == 0x7FF)
        return fraction ? h_nan(negative, fraction >> 42) : (hf_bits)((negative ? 0x8000u : 0) | 0x7C00u);
    if (field == 0 && fraction == 0)
        return negative ? 0x8000u : 0;
    if (field == 0)
        /* Below 2^-1022, far below binary16's least subnormal. */
        return h_round(negative, -1023, 1ull << 63, 1);
    return h_round(negative, field - 1023, (1ull << 63) | fraction << 11, 0);
}

hf_bits __truncsfhf2(float x) {
    union {
        float f;
        uint32_t u;
    } v = {x};
    if ((v.u & 0x7F800000u) == 0x7F800000u && (v.u & 0x7FFFFFu))
        return h_nan((int)(v.u >> 31), (v.u & 0x3FFFFFu) >> 13);
    /* Every float is a double, so this rounds once. */
    return __truncdfhf2(x);
}

hf_bits __trunctfhf2(long double x) {
    tu_int bits = q_bits(x);
    uint64_t high = high_of(bits), low = low_of(bits);
    int negative = (int)(high >> 63), field = (int)(high >> 48 & 0x7FFF);
    uint64_t fraction_high = high & ((1ull << 48) - 1);
    if (field == 0x7FFF)
        return fraction_high | low ? h_nan(negative, fraction_high >> 38)
                                   : (hf_bits)((negative ? 0x8000u : 0) | 0x7C00u);
    if (field == 0 && (fraction_high | low) == 0)
        return negative ? 0x8000u : 0;
    if (field == 0)
        return h_round(negative, -Q_BIAS, 1ull << 63, 1);
    uint64_t significand = (1ull << 63) | fraction_high << 15 | low >> 49;
    return h_round(negative, field - Q_BIAS, significand, (low << 15) != 0);
}

/* A binary16's sign, unbiased exponent and 10-bit fraction, a subnormal
   normalized so that the fraction has its implicit bit dropped. */
static int h_parts(hf_bits h, int *exponent, unsigned *fraction) {
    int field = h >> 10 & 0x1F;
    unsigned f = h & 0x3FFu;
    if (field == 0 && f != 0) {
        field = 1;
        while (!(f & 0x400u)) {
            f <<= 1;
            field--;
        }
        f &= 0x3FFu;
    }
    *exponent = field - 15;
    *fraction = f;
    return field;
}

float __extendhfsf2(hf_bits h) {
    union {
        uint32_t u;
        float f;
    } v;
    uint32_t sign = (uint32_t)(h >> 15) << 31;
    int exponent;
    unsigned fraction;
    if ((h & 0x7FFFu) == 0) {
        v.u = sign;
    } else if ((h & 0x7C00u) == 0x7C00u) {
        v.u = sign | 0x7F800000u | (uint32_t)(h & 0x3FFu) << 13;
    } else {
        h_parts(h, &exponent, &fraction);
        v.u = sign | (uint32_t)(exponent + 127) << 23 | fraction << 13;
    }
    return v.f;
}

long double __extendhftf2(hf_bits h) {
    uint64_t sign = (uint64_t)(h >> 15) << 63;
    int exponent;
    unsigned fraction;
    if ((h & 0x7FFFu) == 0)
        return q_value(make(sign, 0));
    if ((h & 0x7C00u) == 0x7C00u)
        return q_value(make(sign | 0x7FFFull << 48 | (uint64_t)(h & 0x3FFu) << 38, 0));
    h_parts(h, &exponent, &fraction);
    return q_value(make(sign | (uint64_t)(exponent + Q_BIAS) << 48 | (uint64_t)fraction << 38, 0));
}

/* Complex multiplication and division, compiler-rt's __mulXc3 and __divXc3
   for float, double and binary128 long double: the textbook formulas, and
   where both parts of the result are NaN, the recovery of an infinite or
   zero result that the infinity properties ask for (C99 §G.5.1p4), as
   compiler-rt's code and the standard's EXAMPLEs (§G.5.1p6-p9) make it.
   Division first scales the divisor by a power of two, as compiler-rt does
   with logb and scalbn. Only arithmetic and the parts' bits are used, so
   no routine here calls the C library. */

#define C_ISNAN(x) ((x) != (x))
#define C_ISFINITE(x) (((x) - (x)) == ((x) - (x)))
#define C_ISINF(x) (!C_ISNAN(x) && !C_ISFINITE(x))

static float f_copysign(float x, float y) {
    union {
        float f;
        uint32_t u;
    } a, b;
    a.f = x;
    b.f = y;
    a.u = (a.u & 0x7FFFFFFFu) | (b.u & 0x80000000u);
    return a.f;
}

static double d_copysign(double x, double y) {
    union {
        double f;
        uint64_t u;
    } a, b;
    a.f = x;
    b.f = y;
    a.u = (a.u & ~(1ull << 63)) | (b.u & 1ull << 63);
    return a.f;
}

static long double q_copysign(long double x, long double y) {
    return q_value((q_bits(x) & ~q_sign_bit()) | (q_bits(y) & q_sign_bit()));
}

/* The unbiased exponent of a finite, nonzero value: logb's result. */
static int d_exponent(double x) {
    union {
        double f;
        uint64_t u;
    } v;
    v.f = x;
    int e = (int)(v.u >> 52 & 0x7FF);
    if (e == 0) {
        v.f = x * 0x1p64;
        return (int)(v.u >> 52 & 0x7FF) - 0x3FF - 64;
    }
    return e - 0x3FF;
}

static int f_exponent(float x) { return d_exponent(x); }

static int q_exponent(long double x) {
    int e = (int)(high_of(q_bits(x)) >> 48 & Q_EXPONENT_MAX);
    if (e == 0)
        return (int)(high_of(q_bits(x * 0x1p120L)) >> 48 & Q_EXPONENT_MAX) - Q_BIAS - 120;
    return e - Q_BIAS;
}

/* x * 2^n, rounded once, as musl's scalbn, scalbnf and scalbnl. */
static double d_scale(double x, int n) {
    union {
        double f;
        uint64_t u;
    } v;
    if (n > 1023) {
        x *= 0x1p1023;
        n -= 1023;
        if (n > 1023) {
            x *= 0x1p1023;
            n -= 1023;
            if (n > 1023)
                n = 1023;
        }
    } else if (n < -1022) {
        x *= 0x1p-1022 * 0x1p53;
        n += 1022 - 53;
        if (n < -1022) {
            x *= 0x1p-1022 * 0x1p53;
            n += 1022 - 53;
            if (n < -1022)
                n = -1022;
        }
    }
    v.u = (uint64_t)(0x3FF + n) << 52;
    return x * v.f;
}

static float f_scale(float x, int n) {
    union {
        float f;
        uint32_t u;
    } v;
    if (n > 127) {
        x *= 0x1p127f;
        n -= 127;
        if (n > 127) {
            x *= 0x1p127f;
            n -= 127;
            if (n > 127)
                n = 127;
        }
    } else if (n < -126) {
        x *= 0x1p-126f * 0x1p24f;
        n += 126 - 24;
        if (n < -126) {
            x *= 0x1p-126f * 0x1p24f;
            n += 126 - 24;
            if (n < -126)
                n = -126;
        }
    }
    v.u = (uint32_t)(0x7F + n) << 23;
    return x * v.f;
}

static long double q_scale(long double x, int n) {
    if (n > 16383) {
        x *= 0x1p16383L;
        n -= 16383;
        if (n > 16383) {
            x *= 0x1p16383L;
            n -= 16383;
            if (n > 16383)
                n = 16383;
        }
    } else if (n < -16382) {
        x *= 0x1p-16382L * 0x1p113L;
        n += 16382 - 113;
        if (n < -16382) {
            x *= 0x1p-16382L * 0x1p113L;
            n += 16382 - 113;
            if (n < -16382)
                n = -16382;
        }
    }
    return x * q_value(make((uint64_t)(Q_BIAS + n) << 48, 0));
}

/* A part that is infinite becomes 1 and a finite one 0, keeping its sign;
   with `nan_to_zero`, a NaN part becomes a signed zero instead. */
#define C_BOX(x, COPYSIGN) ((x) = COPYSIGN(C_ISINF(x) ? 1 : 0, (x)))
#define C_ZERO_NAN(x, COPYSIGN) \
    do { \
        if (C_ISNAN(x)) \
            (x) = COPYSIGN(0, (x)); \
    } while (0)

#define COMPLEX_MUL(NAME, T, COPYSIGN, INFINITY_) \
    T _Complex NAME(T a, T b, T c, T d) { \
        T ac = a * c, bd = b * d, ad = a * d, bc = b * c; \
        T re = ac - bd, im = ad + bc; \
        if (C_ISNAN(re) && C_ISNAN(im)) { \
            int recalc = 0; \
            if (C_ISINF(a) || C_ISINF(b)) { \
                C_BOX(a, COPYSIGN); \
                C_BOX(b, COPYSIGN); \
                C_ZERO_NAN(c, COPYSIGN); \
                C_ZERO_NAN(d, COPYSIGN); \
                recalc = 1; \
            } \
            if (C_ISINF(c) || C_ISINF(d)) { \
                C_BOX(c, COPYSIGN); \
                C_BOX(d, COPYSIGN); \
                C_ZERO_NAN(a, COPYSIGN); \
                C_ZERO_NAN(b, COPYSIGN); \
                recalc = 1; \
            } \
            if (!recalc && (C_ISINF(ac) || C_ISINF(bd) || C_ISINF(ad) || C_ISINF(bc))) { \
                C_ZERO_NAN(a, COPYSIGN); \
                C_ZERO_NAN(b, COPYSIGN); \
                C_ZERO_NAN(c, COPYSIGN); \
                C_ZERO_NAN(d, COPYSIGN); \
                recalc = 1; \
            } \
            if (recalc) { \
                re = (INFINITY_) * (a * c - b * d); \
                im = (INFINITY_) * (a * d + b * c); \
            } \
        } \
        T _Complex z; \
        __real__ z = re; \
        __imag__ z = im; \
        return z; \
    }

#define COMPLEX_DIV(NAME, T, COPYSIGN, INFINITY_, EXPONENT, SCALE) \
    T _Complex NAME(T a, T b, T c, T d) { \
        T abs_c = c < 0 ? -c : c, abs_d = d < 0 ? -d : d; \
        T w = C_ISNAN(abs_c) ? abs_d : C_ISNAN(abs_d) ? abs_c : abs_c > abs_d ? abs_c : abs_d; \
        int ilogbw = 0; \
        if (C_ISFINITE(w) && w != 0) { \
            ilogbw = EXPONENT(w); \
            c = SCALE(c, -ilogbw); \
            d = SCALE(d, -ilogbw); \
        } \
        T denom = c * c + d * d; \
        T re = SCALE((a * c + b * d) / denom, -ilogbw); \
        T im = SCALE((b * c - a * d) / denom, -ilogbw); \
        if (C_ISNAN(re) && C_ISNAN(im)) { \
            if (denom == 0 && (!C_ISNAN(a) || !C_ISNAN(b))) { \
                re = COPYSIGN(INFINITY_, c) * a; \
                im = COPYSIGN(INFINITY_, c) * b; \
            } else if ((C_ISINF(a) || C_ISINF(b)) && C_ISFINITE(c) && C_ISFINITE(d)) { \
                C_BOX(a, COPYSIGN); \
                C_BOX(b, COPYSIGN); \
                re = (INFINITY_) * (a * c + b * d); \
                im = (INFINITY_) * (b * c - a * d); \
            } else if (C_ISINF(w) && w > 0 && C_ISFINITE(a) && C_ISFINITE(b)) { \
                C_BOX(c, COPYSIGN); \
                C_BOX(d, COPYSIGN); \
                re = 0 * (a * c + b * d); \
                im = 0 * (b * c - a * d); \
            } \
        } \
        T _Complex z; \
        __real__ z = re; \
        __imag__ z = im; \
        return z; \
    }

COMPLEX_MUL(__mulsc3, float, f_copysign, __builtin_inff())
COMPLEX_MUL(__muldc3, double, d_copysign, __builtin_inf())
COMPLEX_MUL(__multc3, long double, q_copysign, q_value(q_infinity()))
COMPLEX_DIV(__divsc3, float, f_copysign, __builtin_inff(), f_exponent, f_scale)
COMPLEX_DIV(__divdc3, double, d_copysign, __builtin_inf(), d_exponent, d_scale)
COMPLEX_DIV(__divtc3, long double, q_copysign, q_value(q_infinity()), q_exponent, q_scale)
