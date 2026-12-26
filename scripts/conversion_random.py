"""Random conversion probes for scripts/conversion_probes.py: expression
trees aimed at Clang's range reasoning (masks, shifts, division, remainder,
comparisons, bit-fields, enumerations, conditionals, casts, compound
assignments, increments, commas, statement expressions, builtins, `sizeof`,
character literals, system and user macros) in many conversion contexts, one
statement a line, for x86-64 Linux, x86-64 Windows (MSVC) or wasm32. Written
by the review of 25 December 2026; `random_corpus` gives the same files for
the same seed.
"""

import random


def random_corpus(std, tk, nfiles, nlines, seed):
    """The corpus for language mode `std` and target kind `tk` (`x86`, `win`
    or `wasm`): file name to source, `sysmac.h` included."""
    c23 = std in ("c23", "gnu23")
    R = random.Random(seed)
    INT_VARS = [
        ("g_b", "_Bool"), ("g_c", "char"), ("g_sc", "signed char"), ("g_uc", "unsigned char"),
        ("g_s", "short"), ("g_us", "unsigned short"), ("g_i", "int"), ("g_u", "unsigned"),
        ("g_l", "long"), ("g_ul", "unsigned long"), ("g_ll", "long long"), ("g_ull", "unsigned long long"),
        ("g_e1", "enum E1"), ("g_e2", "enum E2"),
        ("bf.u3", None), ("bf.s5", None), ("bf.u1", None), ("bf.s1", None), ("bf.bb", None),
        ("bf.w40", None), ("bf.eb", None), ("bf.u31", None), ("bf.s16", None),
        ("g_vi", "volatile int"), ("g_ai", "_Atomic int"), ("g_auc", "_Atomic unsigned char"),
        ("g_wc", "wchar_t"), ("g_sz", "size_t"), ("g_pd", "ptrdiff_t"),
        ("*g_pi", None), ("g_arr[1]", None), ("ret_uc()", None), ("ret_s()", None),
        ("g_cs", "const short"),
    ]
    ASSIGNABLE_INT = [v for v, t in INT_VARS if v not in ("*g_pi", "ret_uc()", "ret_s()", "g_cs")]
    # Bit-fields of `__int128` and `_BitInt` types, wider than any standard
    # integer type.
    WIDE_FIELDS = []
    if tk != "wasm":
        INT_VARS += [("g_i128", "__int128"), ("g_u128", "unsigned __int128")]
        WIDE_FIELDS += ["w100", "s70"]
    if c23:
        WIDE_FIELDS += ["b40", "ub100"]
    INT_VARS += [(f"bf.{field}", None) for field in WIDE_FIELDS]
    if c23:
        INT_VARS += [("g_bi7", "_BitInt(7)"), ("g_ubi37", "unsigned _BitInt(37)"), ("g_ef", "enum EF"),
                     ("k_small", None), ("k_big", None), ("k_neg", None)]
    FLOAT_VARS = [("g_f", "float"), ("g_d", "double"), ("g_ld", "long double")]
    if tk == "x86":
        FLOAT_VARS.append(("g_h", "_Float16"))

    TYPES_INT = ["_Bool", "char", "signed char", "unsigned char", "short", "unsigned short", "int", "unsigned",
                 "long", "unsigned long", "long long", "unsigned long long", "enum E1", "enum E2", "size_t", "wchar_t"]
    if tk != "wasm":
        TYPES_INT += ["__int128", "unsigned __int128"]
    if c23:
        TYPES_INT += ["_BitInt(7)", "unsigned _BitInt(37)", "enum EF", "unsigned _BitInt(1)"]
    TYPES_FLOAT = ["float", "double", "long double"] + (["_Float16"] if tk == "x86" else [])
    TYPES = TYPES_INT + TYPES_FLOAT

    INT_CONSTS = ["0", "1", "-1", "2", "3", "7", "8", "15", "31", "32", "63", "127", "128", "255", "256", "-128", "-129",
                  "32767", "32768", "-32768", "-32769", "65535", "65536", "0x7fffffff", "0x80000000", "2147483647", "2147483648",
                  "-2147483648", "4294967295", "4294967296", "0xffffffffffffffff", "9223372036854775807", "1u", "255u", "-1u",
                  "0x100u", "'a'", "'\\xff'", "'\\377'", "'\\x80'", "L'\\xffff'", "L'a'", "u'x'", "U'\\x10000'", "1L", "-1L",
                  "0x7fL", "1LL", "0xffU", "1000", "-1000", "100000", "0x1ff", "0xff", "0xfff", "0xffff", "0xffffffffu",
                  "(1 << 7)", "(1 << 8)", "(1 << 15)", "(1 << 16)", "(1 << 31)", "(1u << 31)", "(1ULL << 40)",
                  "INT_MAX", "INT_MIN", "UINT_MAX", "CHAR_MAX", "SCHAR_MIN", "UCHAR_MAX", "SHRT_MAX", "SHRT_MIN",
                  "USHRT_MAX", "LONG_MAX", "LONG_MIN", "ULONG_MAX", "LLONG_MIN", "LLONG_MAX", "true", "false", "CHAR_BIT",
                  "sizeof(int)", "sizeof g_i", "sizeof(long double)", "_Alignof(double)", "SYS_BIG", "SYS_SMALL", "SYS_NEG",
                  "U_BIG", "U_SMALL", "U_NEG", "A2", "B1", "B0", "(-INT_MAX - 1)", "-(1)", "+300", "~0", "~0u", "!0",
                  "offsetof(struct S, b)", "(int)300", "(unsigned char)300", "(char)-1", "(short)70000"]
    if c23:
        INT_CONSTS += ["0b101", "1wb", "255uwb", "-1wb", "C3", "(nullptr == nullptr)"]
    FLOAT_CONSTS = ["1.5", "0.5", "1.0", "1e10", "1e40", "3.4e38f", "3.5e38", "0.1f", "0.1", "1e-50", "16777217.0", "16777216.0",
                    "2.0f", "1e300", "-0.0", "1.0L", "0x1p63", "0x1p64", "0x1.fffffep127f", "255.0", "256.0", "1e20", "-1.5",
                    "65504.0", "65536.0", "4294967296.0", "2147483647.0", "2147483648.0", "-2147483649.0", "1e-40f",
                    "SYS_FLT", "U_FLT", "(float)1e10", "0.0", "123.0f", "1.25L"]
    SHIFT_COUNTS = ["0", "1", "3", "4", "7", "8", "12", "15", "16", "24", "31", "32", "33", "40", "63", "64", "g_i", "g_uc", "g_u", "(g_i & 7)"]

    def pick(xs):
        return R.choice(xs)

    def int_leaf():
        r = R.random()
        if r < 0.5:
            return pick(INT_VARS)[0]
        return pick(INT_CONSTS)

    def float_leaf():
        if R.random() < 0.5:
            return pick(FLOAT_VARS)[0]
        return pick(FLOAT_CONSTS)

    def gen(cls, depth):
        """An expression of class 'i' (integer) or 'f' (floating)."""
        if depth <= 0 or R.random() < 0.25:
            return int_leaf() if cls == "i" else float_leaf()
        d = depth - 1
        if cls == "f":
            k = R.randrange(10)
            if k < 4:
                a = gen(pick("iff"), d); b = gen(pick("iff"), d)
                if "f" not in (a + b) and R.random() < 0.5:
                    b = gen("f", d)
                return f"({a} {pick(['+', '-', '*', '/'])} {b})"
            if k == 4:
                return f"(-({gen('f', d)}))"
            if k == 5:
                return f"({gen('i', d)} ? {gen('f', d)} : {gen(pick('if'), d)})"
            if k == 6:
                return f"(({pick(TYPES_FLOAT)}){gen(pick('if'), d)})"
            if k == 7:
                return f"({pick(FLOAT_VARS)[0]} {pick(['=', '+=', '*=', '-='])} {gen(pick('if'), d)})"
            if k == 8:
                return f"{pick(['SYS_ID', 'U_ID'])}({gen('f', d)})"
            return f"({gen('i', d)}, {gen('f', d)})" if R.random() < 0.3 else float_leaf()
        k = R.randrange(34)
        a = lambda: gen("i", d)
        if k < 4:
            return f"({a()} {pick(['+', '-', '*', '|', '^'])} {a()})"
        if k < 7:  # masks
            return f"({a()} & {pick(['0xff', '0x7f', '0xffff', '0x7fff', '1', '3', '0x1ff', '0xffffffff', '255u', 'MASK', 'SYS_MASKV', '(1 << 7) - 1', '((1 << g_uc) - 1)', '~0x80', '~(1 << 21)', '0x0f'])})" if R.random() < 0.7 else f"({a()} & {a()})"
        if k < 9:  # shifts
            return f"({a()} {pick(['>>', '<<'])} {pick(SHIFT_COUNTS)})"
        if k < 11:  # division, remainder
            return f"({a()} {pick(['/', '%'])} {pick(['2', '3', '10', '16', '100', '256', '1000', '-2', '7u', '65536', '0x100', 'g_i', 'g_uc', 'sizeof(int)'])})"
        if k < 13:  # comparisons, logical
            return f"({gen(pick('iif'), d)} {pick(['<', '<=', '>', '>=', '==', '!=', '&&', '||'])} {gen(pick('iif'), d)})"
        if k == 13:
            return f"(!{gen(pick('iif'), d)})"
        if k == 14:
            return f"({pick(['~', '-', '+'])}({a()}))"
        if k == 15:
            return f"({gen(pick('iif'), d)} ? {a()} : {a()})"
        if k == 16:
            return f"(({pick(TYPES_INT)}){gen(pick('iif'), d)})"
        if k == 17:
            op = pick(['=', '+=', '-=', '*=', '&=', '|=', '^=', '>>=', '<<=', '/=', '%='])
            return f"({pick(ASSIGNABLE_INT)} {op} {gen(pick('iif') if op in ('=', '+=', '-=', '*=', '/=') else 'i', d)})"
        if k == 18:
            v = pick(ASSIGNABLE_INT)
            if v.startswith("bf.") and R.random() < 0.5:
                v = "g_s"
            if "bb" in v or v == "g_b":
                v = "g_c"
            return pick([f"({v}++)", f"(++{v})", f"({v}--)", f"(--{v})"])
        if k == 19:
            return f"({gen(pick('if'), d)}, {a()})"
        if k == 20:
            t = pick(TYPES_INT)
            return f"({{ {t} t_ = {gen(pick('iif'), d)}; t_; }})"
        if k == 21:
            return f"__builtin_expect({a()}, {pick(['0', '1'])})"
        if k == 22:
            return pick([f"sizeof({a()} + 0)", f"sizeof({pick(TYPES)})", f"_Alignof({pick(TYPES)})"])
        if k == 23:
            return f"{pick(['SYS_ID', 'U_ID', 'SYS_MASK', 'U_MASK', 'SYS_LOW', 'U_LOW', 'SYS_NOT', 'SYS_SHR'])}({a()})"
        if k == 24:
            return f"_Generic({gen(pick('if'), d)}, int: {a()}, default: {a()})"
        if k == 25:
            return f"(({a()} {pick(['>>', '/'])} {pick(['1', '2', '8', '16', '24'])}) & {pick(['0xff', '0xf', '1'])})"
        if k == 26:
            return f"(({a()} % {pick(['2', '8', '10', '128', '256'])}) + {pick(['1', '0', '-1', '64', '128'])})"
        if k == 27:
            return f"(({a()} {pick(['<', '>', '==', '!='])} {a()}) {pick(['+', '*', '-', '|', '<<'])} {pick(['1', '2', '127', '128', '255', '256'])})"
        if k == 28:
            return f"__builtin_{pick(['popcount', 'clz', 'ctz', 'ffs', 'parity'])}({a()})"
        if k == 29:
            return f"({a()} ? {pick(INT_CONSTS)} : {pick(INT_CONSTS)})"
        if k == 30:
            return f"((unsigned char)({a()}) {pick(['+', '-', '*', '<<', '|'])} {pick(['1', '255', '256', 'g_uc', '(unsigned char)g_i'])})"
        if k == 31:
            return f"({pick(['g_uc', 'g_us', 'bf.u3', 'g_b', 'g_e1', 'g_c', 'g_sc'])} {pick(['+', '-', '*', '/', '%', '&', '|', '^', '>>'])} {pick(['g_uc', 'g_us', 'bf.u3', 'g_b', 'g_e1', '1', '2', '0x7f', 'g_sc'])})"
        if k == 32:
            return f"(int)({gen('f', d)})"
        return int_leaf()

    def const_gen(depth):
        """An integer constant expression without division by zero."""
        if depth <= 0 or R.random() < 0.3:
            return pick([c for c in INT_CONSTS if "g_" not in c and "sizeof g" not in c])
        d = depth - 1
        k = R.randrange(8)
        if k < 3:
            return f"({const_gen(d)} {pick(['+', '-', '*', '|', '^', '&'])} {const_gen(d)})"
        if k == 3:
            return f"({const_gen(d)} {pick(['<<', '>>'])} {pick(['0', '1', '4', '7', '8', '16', '24'])})"
        if k == 4:
            return f"({const_gen(d)} {pick(['/', '%'])} {pick(['2', '3', '16', '256', '-7'])})"
        if k == 5:
            return f"({pick(['~', '-', '!'])}({const_gen(d)}))"
        if k == 6:
            return f"(({pick(TYPES_INT)}){const_gen(d)})"
        return f"({const_gen(d)} ? {const_gen(d)} : {const_gen(d)})"

    def any_expr(depth):
        return gen(pick("iiif"), depth)

    PROTO = {t: "take_" + t.replace(" ", "_").replace("(", "").replace(")", "") for t in TYPES}

    class Emit:
        def __init__(self):
            self.lines = []
            self.n = 0

        def uid(self):
            self.n += 1
            return f"v_{self.n}"

    def probe(em, depth, fret):
        """One statement of a random context."""
        k = R.randrange(40)
        E = lambda: any_expr(depth)
        EI = lambda: gen("i", depth)
        t = pick(TYPES)
        if k < 6:
            return f"{t} {em.uid()} = {E()};"
        if k < 10:
            v = pick(ASSIGNABLE_INT + [x for x, _ in FLOAT_VARS])
            return f"{v} = {E()};"
        if k < 12:
            v = pick(ASSIGNABLE_INT + [x for x, _ in FLOAT_VARS])
            op = pick(['+=', '-=', '*=', '/=']) if v in [x for x, _ in FLOAT_VARS] else pick(['+=', '-=', '*=', '&=', '|=', '^=', '<<=', '>>=', '%=', '/='])
            ex = E() if op in ('+=', '-=', '*=', '/=') else EI()
            return f"{v} {op} {ex};"
        if k < 15:
            return f"{PROTO[t]}({E()});"
        if k == 15:
            if c23:
                return f"vari(0, {E()});"
            return f"{pick(['knr', 'knr_def'])}({E()});"
        if k == 16:
            return f"vari(0, {E()}, {E()});"
        if k < 20:
            return f"if (g_i == {em.n}) return {E()};" if fret != "void" else f"if (g_i) {{ g_i = {E()}; return; }}"
        if k == 20:
            return f"g_arr[{EI()}] = 0;"
        if k == 21:
            return f"g_i = g_{pick(['i', 'u', 'uc', 'll'])} {pick(['<<', '>>'])} {EI()};"
        if k == 22:
            return f"struct S {em.uid()} = {{ .a = {E()}, .b = {E()}, .c = {E()} }};"
        if k == 23:
            return f"union U {em.uid()} = {{ .{pick(['c', 'f', 'l'])} = {E()} }};"
        if k == 24:
            return f"{pick(['int', 'unsigned char', 'short', 'float', 'long long', '_Bool'])} {em.uid()}[3] = {{ {E()}, [2] = {E()} }};"
        if k == 25:
            return f"g_ps = &(struct S){{ {E()}, {E()} }};"
        if k == 26:
            return f"{t} {em.uid()} = {gen('i', 1)} ? {E()} : {E()};"
        if k == 27:
            return pick([f"if ({E()}) g_i++;", f"while ({E()}) break;", f"for (; {E()}; ) break;", f"do {{}} while ({E()});",
                         f"g_b = {E()};", f"g_p = {E()} ? g_p : 0;", f"if (g_p && {E()}) g_i++;", f"g_i = !{E()};"])
        if k == 28:
            st = pick(["g_c", "g_uc", "g_s", "g_us", "g_i", "g_u", "g_l", "g_ul", "g_ll", "g_e1", "g_e2", "g_b", "bf.u3", "g_sc"])
            return f"switch ({st}) {{ case {const_gen(2)}: g_i++; break; }}"
        if k == 29:
            return f"bf.{pick(['u3', 's5', 'u1', 's1', 'bb', 'w40', 'eb', 'u31', 's16'] + WIDE_FIELDS)} = {E()};"
        if k == 30:
            if c23:
                return pick([f"auto {em.uid()} = {E()};", f"typeof({E()}) {em.uid()} = {E()};",
                             f"typeof_unqual(g_cs) {em.uid()} = {E()};", f"constexpr {pick(['int', 'long', 'short'])} {em.uid()} = {pick(['0', '1', '100', '127', '-1', '255', 'k_small', 'k_neg', 'CHAR_BIT', '(int)sizeof(int)'])};", f"constexpr {pick(['unsigned char', 'unsigned'])} {em.uid()} = {pick(['0', '1', '100', '127', '255', 'k_small', 'CHAR_BIT'])};"])
            return f"__typeof__({E()}) {em.uid()} = {E()};"
        if k == 31:
            return pick([f"(void)sizeof(g_c = {E()});", f"(void)_Generic((g_c = {E()}), default: 0);",
                         f"(void)sizeof(char){{ {E()} }};", f"__typeof__(g_s = {E()}) {em.uid()} = 0;", f"(void)_Alignof(char[sizeof(g_uc = {EI()})]);"])
        if k == 32:
            return pick([f"g_ai = {E()};", f"g_ai += {E()};", f"g_auc = {E()};", f"g_vi = {E()};", f"g_vi -= {E()};", f"g_auc += {EI()};"])
        if k == 33:
            return f"{t} {em.uid()} = SYS_ID({E()});" if R.random() < 0.5 else f"{t} {em.uid()} = SYS_CALL_ID(U_ID({E()}));"
        if k == 34:
            return pick([f"SYS_ASSIGN(g_{pick(['c', 'uc', 's', 'i', 'f'])}, {E()});", f"U_ASSIGN(g_{pick(['c', 'uc', 's', 'i', 'f'])}, {E()});",
                         f"g_{pick(['c', 'uc', 's', 'us', 'f'])} = SYS_BIG;", f"g_{pick(['c', 'uc', 's', 'us', 'b'])} = SYS_MASK({EI()});",
                         f"g_{pick(['c', 'uc', 's', 'us'])} = SYS_PLUS({EI()}, {EI()});", f"g_uc = SYS_WIDE;"])
        if k == 35:
            return f"g_cd = {E()};" if R.random() < 0.5 else f"g_{pick(['f', 'd', 'i', 'l', 'b'])} = g_cd{pick(['', ' + 1', ' * 2.0'])};"
        if k == 36:
            vt = pick(["v4si", "v4sf", "v8hi", "v2di", "v16qi"])
            sc = {"v4si": ['1', 'g_i', 'g_c', 'g_s', 'g_uc', '(short)1', 'g_us', 'g_b', '70000'],
                  "v4sf": ['1', '1.5', 'g_f', '0.5f', '2', 'g_c', 'g_s'],
                  "v8hi": ['1', 'g_s', 'g_c', '300', '-1', '(short)1', 'g_b', 'g_sc'],
                  "v2di": ['1', 'g_i', 'g_l', 'g_ll', 'g_u', 'g_uc', '-1', 'g_s'],
                  "v16qi": ['1', 'g_c', 'g_sc', '127', '-1', 'g_b']}[vt]
            return pick([f"g_{vt} = g_{vt} + {pick(sc)};", f"g_{vt} = g_{vt} * {pick(sc)};", f"g_{vt} = {pick(sc)} - g_{vt};", f"g_{vt} += {pick(sc)};"])
        if k == 37:
            return f"{t} {em.uid()} = {pick(['U_ID', 'SYS_ID', 'SYS_LOW', 'U_LOW'])}({E()});"
        if k == 38:
            return f"g_i = {PROTO[t]}_ret({E()}) + {E()};"
        return f"{t} {em.uid()} = ({t})({E()}) + {E()};"

    HEADER = r'''#include <limits.h>
#include <stdbool.h>
#include <stddef.h>
#include "sysmac.h"
#define U_ID(x) (x)
#define U_MASK(x) ((x) & 0xff)
#define U_LOW(x) ((unsigned char)(x))
#define U_BIG 0x1ffff
#define U_SMALL 100
#define U_NEG (-5)
#define U_FLT 1.5
#define U_ASSIGN(a, b) ((a) = (b))
#define MASK 0x3f
enum E1 { A0, A1, A2 };
enum E2 { B0 = -1, B1 = 300 };
'''
    HEADER_C23 = r'''enum EF : unsigned char { C0, C3 = 3 };
constexpr int k_small = 100;
constexpr long k_big = 70000;
constexpr int k_neg = -3;
extern _BitInt(7) g_bi7; extern unsigned _BitInt(37) g_ubi37; extern enum EF g_ef;
'''
    WIDE_DECLS = ("unsigned __int128 w100 : 100; __int128 s70 : 70; " if tk != "wasm" else "") + (
        "_BitInt(65) b40 : 40; unsigned _BitInt(127) ub100 : 100; " if c23 else "")
    DECLS = r'''struct BF { unsigned u3 : 3; int s5 : 5; unsigned u1 : 1; int s1 : 1; _Bool bb : 1;
  unsigned long long w40 : 40; enum E1 eb : 2; unsigned u31 : 31; int s16 : 16; WIDE };
struct S { char a; short b; unsigned char c; };
union U { char c; float f; long l; };
typedef int v4si __attribute__((vector_size(16)));
typedef float v4sf __attribute__((vector_size(16)));
typedef short v8hi __attribute__((vector_size(16)));
typedef long long v2di __attribute__((vector_size(16)));
typedef char v16qi __attribute__((vector_size(16)));
extern v4si g_v4si; extern v4sf g_v4sf; extern v8hi g_v8hi; extern v2di g_v2di; extern v16qi g_v16qi;
extern struct BF bf; extern struct S *g_ps; extern void *g_p; extern int *g_pi; extern int g_arr[10];
extern _Bool g_b; extern char g_c; extern signed char g_sc; extern unsigned char g_uc; extern short g_s;
extern unsigned short g_us; extern int g_i; extern unsigned g_u; extern long g_l; extern unsigned long g_ul;
extern long long g_ll; extern unsigned long long g_ull; extern enum E1 g_e1; extern enum E2 g_e2;
extern volatile int g_vi; extern _Atomic int g_ai; extern _Atomic unsigned char g_auc; extern wchar_t g_wc;
extern size_t g_sz; extern ptrdiff_t g_pd; extern const short g_cs;
extern float g_f; extern double g_d; extern long double g_ld; extern _Complex double g_cd;
unsigned char ret_uc(void); short ret_s(void);
void vari(int, ...);
'''

    files = {}
    files["sysmac.h"] = ('''#pragma GCC system_header
#define SYS_ID(x) (x)
#define SYS_MASK(x) ((x) & 0xff)
#define SYS_LOW(x) ((unsigned char)(x))
#define SYS_NOT(x) (~(x))
#define SYS_SHR(x) ((x) >> 4)
#define SYS_BIG 0x1ffff
#define SYS_SMALL 100
#define SYS_NEG (-5)
#define SYS_FLT 1.5
#define SYS_MASKV 0xffu
#define SYS_WIDE 300
#define SYS_ASSIGN(a, b) ((a) = (b))
#define SYS_PLUS(a, b) ((a) + (b))
#define SYS_CALL_ID(x) sys_id_fn(x)
static inline long sys_id_fn(long x) { return x; }
''')
    for fi in range(nfiles):
        em = Emit()
        L = [HEADER]
        if c23:
            L.append(HEADER_C23)
        L.append(DECLS.replace("WIDE ", WIDE_DECLS))
        if tk != "wasm":
            L.append("extern __int128 g_i128; extern unsigned __int128 g_u128;\n")
        if tk == "x86":
            L.append("extern _Float16 g_h;\n")
        for t in TYPES:
            L.append(f"void {PROTO[t]}({t});\n{t} {PROTO[t]}_ret({t});\n")
        if not c23:
            L.append("int knr();\nint knr_def(a) short a; { return a; }\n")
        # File-scope constant initializers.
        for _ in range(40):
            L.append(f"static {pick(TYPES_INT + TYPES_FLOAT)} {em.uid()} = {const_gen(3)};\n")
        lines = sum(x.count("\n") for x in L)
        fn = 0
        while lines < nlines:
            fret = pick(TYPES + ["void"])
            L.append(f"{fret} fn_{fn}(void) {{\n")
            fn += 1
            depth = R.choice([1, 2, 2, 3, 3, 4])
            for _ in range(80):
                L.append("  " + probe(em, depth, fret) + "\n")
            L.append("  return" + ("" if fret == "void" else " 0") + ";\n}\n")
            lines += 83
        files[f"{std}-{tk}-p{fi:02d}.c"] = "".join(L)
    return files
