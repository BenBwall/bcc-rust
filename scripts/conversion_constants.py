#!/usr/bin/env python3
"""Third review's generator for PR 572: shapes the third round's fixes touched.

Written by the third review of PR 572 (27 December 2026) as `gen3.py`;
`scripts/conversion_probes.py` runs it as a script (`constants_corpus`),
which keeps its output the same for the same seed.

(1) overflowing / oversized-shift / div-by-zero constants in every context, dead arms, file scope;
(2) builtin folding (ctz/clz/ffs/popcount/parity/bswap/expect/constant_p/choose_expr/
    types_compatible_p/offsetof/object_size) as shift counts, operands, initialisers;
(3) const objects of every kind; (4) nested _Generic; (5) bit-fields 1..128 of every type
with boundary constants, compound assignment, increments; (6) _Atomic, volatile, long double.
One probe per line.

usage: gen3.py OUTDIR STD TARGETKIND FILES LINES SEED   (TARGETKIND x86 | win | wasm)
"""
import os
import random
import sys

out, std, tk, nfiles, nlines, seed = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6])
c23 = std in ("c23", "gnu23")
gnu = std.startswith("gnu")
R = random.Random(seed)
pick = R.choice
has128 = tk != "wasm"

INT_T = ["_Bool", "char", "signed char", "unsigned char", "short", "unsigned short", "int", "unsigned",
         "long", "unsigned long", "long long", "unsigned long long", "enum E", "size_t"]
if has128:
    INT_T += ["__int128", "unsigned __int128"]
if c23:
    INT_T += ["_BitInt(7)", "unsigned _BitInt(9)", "_BitInt(65)", "unsigned _BitInt(128)", "_BitInt(200)", "enum EU"]
FLT_T = ["float", "double", "long double"] + (["_Float16"] if tk == "x86" else [])
ALL_T = INT_T + FLT_T
NAME = {t: "v_" + t.replace(" ", "_").replace("(", "").replace(")", "") for t in ALL_T}

OVF = ["(INT_MAX + 1)", "(INT_MIN - 1)", "(INT_MAX * 2)", "(-INT_MIN)", "(INT_MIN / -1)", "(INT_MIN % -1)",
       "(1 << 31)", "(1 << 32)", "(1 << 33)", "(1 << -1)", "(1 >> -1)", "(-1 >> 64)", "(1u << 32)", "(1u >> 40)",
       "(1 / 0)", "(1 % 0)", "(LLONG_MAX + 1)", "(LLONG_MIN / -1)", "(-LLONG_MIN)", "(LLONG_MAX * 2)",
       "(1LL << 63)", "(1LL << 64)", "(2 << 30)", "(3 << 30)", "(0x7fffffff + 0x7fffffff)", "(65536 * 65536)",
       "(-(-2147483647 - 1))", "(INT_MIN * -1)", "(SHRT_MAX * SHRT_MAX * 4)", "(1 << 31 >> 31)", "((1 << 31) - 1)",
       "(-1 << 1)", "(-1 << 31)", "(255 << 24)", "(256 << 24)", "(1L << 63)", "(1L << 31)", "(0u - 1)", "(0 - 1u)",
       "(UINT_MAX + 1)", "(ULLONG_MAX + 1)", "(~INT_MIN)", "(INT_MIN >> 32)", "(1 << 30 << 2)", "(1.0 / 0)",
       "(0.0 / 0)", "(1e308 * 10)", "(-1e308 * 10)", "(1 ? INT_MAX + 1 : 0)", "(0 ? 1 / 0 : 5)", "(1 || 1 / 0)",
       "(0 && 1 / 0)", "((char)300 + 0)", "((short)(1 << 20))", "(SYS_OVF)", "(U_OVF)", "SYS_ID(INT_MAX + 1)"]
if c23:
    OVF += ["(1wb << 1)", "(-1wb)", "((_BitInt(8))127 + 1)", "((unsigned _BitInt(8))255 + 1)", "(0x7fwb + 1)"]

def bi_arg():
    return pick(["0", "1", "2", "8", "0x80", "0x80000000", "0xffffffff", "-1", "~0", "0x100", "255", "3", "g_u", "g_i",
                 "p", "cp", "kc", "kn", "(g_u | 1)", "(1u << 31)", "INT_MIN"])

def builtin():
    k = R.randrange(14)
    a = bi_arg()
    if k == 0:
        return f"__builtin_{pick(['ctz', 'clz', 'ffs', 'popcount', 'parity', 'clrsb'])}({a})"
    if k == 1:
        return f"__builtin_{pick(['ctzl', 'clzl', 'ffsl', 'popcountl', 'ctzll', 'clzll', 'ffsll', 'popcountll', 'parityll'])}({a})"
    if k == 2:
        return f"__builtin_bswap{pick(['16', '32', '64'])}({a})"
    if k == 3:
        return f"__builtin_expect({pick(['300', '70000', '-1', 'g_i', '1 << 31', 'INT_MAX + 1', '0x1ff'])}, {pick(['0', '1'])})"
    if k == 4:
        return f"(__builtin_constant_p({a}) ? {pick(['300', '70000', '-1', '255'])} : {pick(['0', '1', 'g_c', '-300'])})"
    if k == 5:
        return f"__builtin_constant_p({a})"
    if k == 6:
        return f"__builtin_choose_expr({pick(['0', '1'])}, {pick(['300', '70000', '1.5', 'g_i', '-1'])}, {pick(['300', '1e10', 'g_s', '-129'])})"
    if k == 7:
        return f"(__builtin_types_compatible_p({pick(['int', 'long', 'char'])}, {pick(['int', 'signed', 'unsigned', 'char'])}) {pick(['<<', '*', '+', '-'])} {pick(['31', '300', '-1', '8', '32'])})"
    if k == 8:
        return f"(offsetof(struct S, {pick(['a', 'b', 'c', 'arr[100]', 'arr[0x7fffffff]'])}) {pick(['*', '+', '<<'])} {pick(['1000', '1', '20', '-1'])})"
    if k == 9:
        return f"__builtin_object_size({pick(['g_p', 'g_arr', '&g_i', 'p_ptr'])}, {pick(['0', '1', '2', '3'])})"
    if k == 10:
        return f"__builtin_{pick(['ctz', 'clz', 'ffs', 'popcount'])}({pick(['0', '0u', '1', '0x10'])})"
    if k == 11:
        return f"(1 << __builtin_{pick(['ctz', 'clz', 'ffs', 'popcount', 'parity'])}({a}))"
    if k == 12:
        return f"({pick(['g_u', 'g_i', 'g_uc', 'g_ull', '1u', '-1', '0xff'])} {pick(['>>', '<<'])} __builtin_{pick(['ctz', 'clz', 'ffs', 'popcount', 'ctzll'])}({a}))"
    return f"__builtin_{pick(['abs', 'labs', 'llabs'])}({pick(['INT_MIN', '-300', 'g_i', '70000', 'LLONG_MIN'])})"

CONST_OBJ = ["cp", "cup", "cvp", "kc", "kn", "ks", "kv", "kneg", "kbig", "fk", "fku", "fkbig", "fkneg", "karr[0]", "karr[1]",
             "karr[2]", "fkarr[1]", "kst.m", "kst.u", "fkst.m", "*pc", "pc[1]", "E_BIG", "E_NEG", "E_ONE", "kcf", "kul",
             "kll", "ksc", "kuc", "kss", "kstat", "(kc + 1)", "(kbig * 2)", "(-kneg)", "(kc << 2)", "(kn & 0xff)"]
if c23:
    CONST_OBJ += ["cx", "cxbig", "cxneg", "cxu", "cxf", "cxll"]

LIT = ["0", "1", "-1", "127", "128", "255", "256", "-128", "-129", "300", "32767", "32768", "65535", "65536", "-32769",
       "2147483647", "2147483648", "4294967295", "4294967296", "-2147483648", "0xffffffffffffffff", "1.5", "-1.5", "1e10",
       "1e40", "3.5e38", "1e-50", "0.0", "-0.0", "1e309L", "1e4000L", "1e39L", "0x1p-150L", "1.0L", "2.5L", "1e30L",
       "0x1p64L", "0x1p127L", "0x1p128L", "16777217.0L", "(long double)1e300", "1e4932L", "'\\xff'", "L'\\xffff'", "1e-320",
       "SYS_BIGLD", "U_BIGLD"]

def generic(d):
    ctl = pick(["g_i", "g_c", "g_s", "g_u", "g_l", "g_f", "g_d", "1", "1u", "1.0", "'a'", "(short)1", "g_ld", "kc",
                "(char)0", "0L"])
    assoc = R.sample(["int", "char", "short", "unsigned", "long", "float", "double", "long double", "unsigned char"],
                     R.randrange(1, 4))
    parts = [f"{t}: {leaf(d - 1)}" for t in assoc]
    if R.random() < 0.85:
        parts.append(f"default: {leaf(d - 1)}")
    if not parts:
        parts = [f"default: {leaf(d - 1)}"]
    return f"_Generic({ctl}, {', '.join(parts)})"

def stmtexpr(d):
    t = pick(INT_T[:13] + FLT_T)
    return f"({{ {t} t_ = {leaf(d - 1)}; t_; }})" if gnu else leaf(d - 1)

def leaf(d=2):
    r = R.random()
    if d > 0 and r < 0.08:
        return generic(d)
    if d > 0 and r < 0.12:
        return stmtexpr(d)
    if d > 0 and r < 0.2:
        a, b = leaf(d - 1), leaf(d - 1)
        return f"({a} {pick(['+', '-', '*', '/', '%', '<<', '>>', '&', '|', '^', '<', '==', '&&', '||'])} {b})"
    if d > 0 and r < 0.25:
        return f"({leaf(d - 1)} ? {leaf(d - 1)} : {leaf(d - 1)})"
    if d > 0 and r < 0.28:
        return f"(({pick(ALL_T[:14])}){leaf(d - 1)})"
    if d > 0 and r < 0.31:
        return f"(-{leaf(d - 1)})"
    if r < 0.47:
        return pick(OVF)
    if r < 0.62:
        return builtin()
    if r < 0.8:
        return pick(CONST_OBJ)
    if r < 0.92:
        return pick(LIT)
    return pick(["g_i", "g_u", "g_c", "g_uc", "g_s", "g_l", "g_ull", "g_f", "g_d", "g_ld", "p", "g_ai", "g_vs", "g_e"])

def bf_const(w, signed):
    vals = [f"{(1 << (w - 1)) - 1}", f"{1 << (w - 1)}", f"{(1 << w) - 1}", f"{1 << w}", "-1",
            f"-{1 << (w - 1)}", f"-{(1 << (w - 1)) + 1}", "0", "1", "2", "-2"]
    v = pick(vals)
    n = int(v)
    if n >= 1 << 127 or n < -(1 << 127):
        return v + ("wb" if c23 else "")
    if n >= 1 << 63 or n < -(1 << 63):
        if has128:
            return f"((__int128){n >> 64} << 64 | {n & ((1 << 64) - 1)}ULL)" if n >= 0 else f"(-((__int128){(-n) >> 64} << 64 | {(-n) & ((1 << 64) - 1)}ULL))"
        return v + ("wb" if c23 else "")
    if n >= 1 << 31:
        return v + ("ULL" if n >= 1 << 63 else "LL")
    if n < -(1 << 31):
        return v + "LL"
    return v

def make_bitfields():
    decls, fields = [], []
    kinds = [("int", 32, True), ("unsigned", 32, False), ("signed char", 8, True), ("unsigned char", 8, False),
             ("short", 16, True), ("unsigned short", 16, False), ("long long", 64, True), ("unsigned long long", 64, False),
             ("_Bool", 1, False), ("enum E", 32, False), ("long", 32 if tk != "x86" else 64, True)]
    if has128:
        kinds += [("__int128", 128, True), ("unsigned __int128", 128, False)]
    if c23:
        kinds += [("_BitInt(12)", 12, True), ("unsigned _BitInt(12)", 12, False), ("_BitInt(100)", 100, True),
                  ("unsigned _BitInt(128)", 128, False), ("_BitInt(129)", 129, True), ("unsigned _BitInt(200)", 200, False),
                  ("enum EU", 8, False)]
    for i in range(24):
        t, tw, s = pick(kinds)
        w = R.randrange(1, tw + 1) if R.random() < 0.6 else pick([1, 2, tw, max(1, tw - 1), min(tw, 64), min(tw, 65), min(tw, 127)])
        w = min(w, tw)
        if t == "_Bool":
            w = 1
        decls.append(f"struct BF{i} {{ {t} f : {w}; int pad; }} bf{i};\n")
        fields.append((f"bf{i}.f", w, s and t not in ("enum E",)))
    return decls, fields

DECLS = r'''#include <limits.h>
#include <stddef.h>
#include "sys3.h"
#define U_OVF (INT_MAX + 1)
#define U_BIGLD 1e400L
#define U_ID(x) (x)
enum E { E_ONE = 1, E_BIG = 300, E_NEG = -5 };
struct S { char a; short b; unsigned char c; int arr[4]; };
struct KS { int m; unsigned char u; };
extern _Bool g_b; extern char g_c; extern signed char g_sc; extern unsigned char g_uc; extern short g_s;
extern unsigned short g_us; extern int g_i; extern unsigned g_u; extern long g_l; extern unsigned long g_ul;
extern long long g_ll; extern unsigned long long g_ull; extern size_t g_sz; extern enum E g_e;
extern float g_f; extern double g_d; extern long double g_ld; extern void *g_p; extern int g_arr[10];
extern _Atomic int g_ai; extern _Atomic char g_ac; extern _Atomic unsigned short g_aus; extern _Atomic float g_af;
extern volatile short g_vs; extern volatile unsigned char g_vuc; extern const volatile int g_cvi;
static const int fk = 300; static const unsigned fku = 4000000000u; static const long long fkbig = 0x123456789LL;
static const int fkneg = -7; static const int fkarr[3] = {300, -1, 70000}; static const struct KS fkst = {70000, 200};
extern const int fkext;
'''

def main():
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "sys3.h"), "w") as f:
        f.write("#pragma GCC system_header\n#define SYS_ID(x) (x)\n#define SYS_OVF (INT_MAX + 1)\n#define SYS_BIGLD 1e400L\n")
    for fi in range(nfiles):
        L = [DECLS]
        if c23:
            L.append("enum EU : unsigned char { EU_A = 1, EU_B = 200 };\n")
            L.append("constexpr int fcx = 300; constexpr long long fcxl = 0x100000000LL;\n")
        for t in ALL_T:
            L.append(f"void s_{NAME[t]}({t}); extern {t} {NAME[t]};\n")
        bfd, bff = make_bitfields()
        L += bfd
        n = sum(x.count("\n") for x in L)
        fnum = 0
        # file scope probes
        for _ in range(nlines // 12):
            t = pick(ALL_T)
            e = leaf(2).replace("p_ptr", "g_p")
            for loc in ("cp", "cup", "cvp", "kc", "kn", "ks", "kv", "kneg", "kbig", "karr", "kst", "pc", "kcf", "kul", "kll",
                        "ksc", "kuc", "kss", "kstat", "cx", "g_ai", "g_vs", "g_i", "g_u", "g_c", "g_uc", "g_s", "g_l",
                        "g_ull", "g_f", "g_d", "g_ld", "p"):
                if loc in e.replace("fk", "").replace("cxl", ""):
                    e = pick(OVF)
                    break
            form = R.randrange(5)
            if form == 0:
                L.append(f"static {t} fs{n} = {e};\n")
            elif form == 1:
                L.append(f"static {t} fs{n} = 1 ? 0 : {e};\n")
            elif form == 2:
                L.append(f"static int fs{n} = 0 && ({e});\n")
            elif form == 3:
                L.append(f"static {t} fs{n} = 0 ? {e} : 1;\n")
            else:
                L.append(f"enum {{ FE{n} = (int){e} }};\n" if R.random() < 0.3 else f"static {t} fs{n}[2] = {{ 1, {e} }};\n")
            n += 1
        lines_left = nlines
        while lines_left > 0:
            fnum += 1
            hdr = (f"void fn{fnum}(const int cp, const unsigned cup, const volatile int cvp, int p, const int *pc, "
                   f"void *p_ptr) {{\n")
            loc = ("  const int kc = 300; const int kn = p; static const int ks = 70000; const volatile int kv = 5;"
                   " const int kneg = -9; const long long kbig = 5000000000LL; const int karr[3] = {300, -1, p};"
                   " const struct KS kst = {70000, 255}; const float kcf = 1e10f; const unsigned long kul = 0xfffffffful;"
                   " const long long kll = LLONG_MIN; const signed char ksc = -128; const unsigned char kuc = 255;"
                   " const short kss = 32767; static const int kstat = -1;")
            if c23:
                loc += (" constexpr int cx = 300; constexpr long long cxbig = 0x7fffffffffffLL; constexpr int cxneg = -1;"
                        " constexpr unsigned cxu = 4294967295u; constexpr double cxf = 1.5; constexpr long long cxll = -1;")
            L.append(hdr)
            L.append(loc + "\n")
            n += 2
            for _ in range(R.randrange(20, 60)):
                L.append("  " + stmt(bff) + "\n")
                n += 1
                lines_left -= 1
            L.append("  (void)cp; (void)cup; (void)cvp; (void)p; (void)pc; (void)p_ptr;}\n")
            n += 1
        with open(os.path.join(out, f"p{fi:02d}.c"), "w") as f:
            f.write("".join(L))

def stmt(bff):
    k = R.randrange(20)
    t = pick(ALL_T)
    v = NAME[t]
    e = leaf(2)
    if k < 3:
        return f"{v} = {e};"
    if k < 5:
        return f"{{ {t} l_ = {e}; (void)l_; }}"
    if k < 7:
        f, w, s = pick(bff)
        c = bf_const(w, s) if R.random() < 0.75 else e
        op = pick(["=", "=", "=", "+=", "-=", "|=", "&=", "^=", "<<=", "*="])
        return f"{f} {op} {c};"
    if k == 7:
        f, w, s = pick(bff)
        return pick([f"{f}++;", f"--{f};", f"{f} = ~{f};", f"{f} = -{f};", f"g_i = {f} + 1;", f"g_uc = {f};",
                     f"{f} = {f} << 1;", f"g_b = {f} == {bf_const(w, s)};", f"g_i = {f} < {bf_const(w, s)};"])
    if k == 8:
        return f"s_{v}({e});"
    if k == 9:
        return f"g_i = {e} {pick(['<', '>=', '==', '!='])} {pick(['g_u', 'g_ul', 'cup', 'g_i', 'kc', 'p', 'g_ull', 'g_sz'])};"
    if k == 10:
        return f"{v} = g_i ? {e} : {leaf(1)};"
    if k == 11:
        return f"{v} = {pick(['0', '1'])} ? {e} : {leaf(1)};"
    if k == 12:
        return f"g_i = {pick(['0 &&', '1 ||', '0 ||', '1 &&'])} ({v} = {e});"
    if k == 13:
        return f"{v} {pick(['+=', '-=', '*=', '/=', '<<=', '|='])} {e};" if t not in FLT_T else f"{v} += {e};"
    if k == 14:
        a = pick(["g_ac", "g_aus", "g_ai", "g_af", "g_vs", "g_vuc"])
        return f"{a} {pick(['=', '=', '+=', '-='])} {e};"
    if k == 15:
        return f"switch (g_{pick(['c', 'uc', 's', 'i', 'u'])}) {{ case {pick(OVF + ['300', '-1', '70000', '(kc)', 'E_BIG'])}: break; default: break; }}"
    if k == 16:
        return f"g_uc = {pick(CONST_OBJ)} {pick(['+', '-', '*', '<<', '&', '|', '>>'])} {pick(CONST_OBJ + ['1', '8', '300'])};"
    if k == 17:
        return f"{v} = (({pick(['long double', 'double', 'float'])}){pick(LIT)});"
    if k == 18:
        return f"g_i = (int)sizeof({e}) + ({pick(['int', 'short', 'char'])})_Alignof({t});"
    return f"{v} = {generic(3)};"

main()
