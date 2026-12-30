"""Second-round generator for PR 572: real-code conversion shapes, one probe per line.

Written by the second review of PR 572 (26 December 2026) as `gen2.py`;
`shapes_corpus` gives the same files for the same seed, for
`scripts/conversion_probes.py`.
Shapes: member/array/pointer lvalues, promoted narrow arithmetic in every operator,
compound assignment with every operator, ++/-- on narrow and bit-field lvalues,
?: three deep, comparisons feeding arithmetic, loops with size_t/int, typedefs,
char/wchar_t/char16_t/char32_t, enums (negative, fixed), bool arithmetic, pointer
difference, sizeof/offsetof, negative indices, shifts, / and %, floating in both
directions, NAN/INFINITY, hex floats, _BitInt, __int128, complex, initializers,
string/char literals, calls through pointers, variadic, K&R, narrow returns,
statement expressions, builtins, system macros and system inline functions.
"""
import random


def shapes_corpus(std, tk, nfiles, nlines, seed):
    """The corpus for language mode `std` and target kind `tk` (`x86`, `win`
    or `wasm`): file name to source, `sys2.h` included."""
    files = {}
    c23 = std in ("c23", "gnu23")
    R = random.Random(seed)
    pick = R.choice

    NARROW = ["g_c", "g_sc", "g_uc", "g_s", "g_us", "g_b", "g_u8", "g_i8", "g_u16", "g_i16", "g_wc", "g_c16"]
    WIDE = ["g_i", "g_u", "g_l", "g_ul", "g_ll", "g_ull", "g_sz", "g_pd", "g_ssz", "g_u32", "g_i32", "g_u64", "g_i64", "g_c32",
            "g_eneg", "g_e1"]
    if tk != "wasm":
        WIDE += ["g_i128", "g_u128"]
    if c23:
        WIDE += ["g_bi12", "g_ubi65", "g_efix", "g_efs"]
    BF = ["g_st.bu3", "g_st.bs5", "g_st.bu1", "g_st.bs1", "g_st.bu8", "g_st.bu16", "g_st.bs12", "g_st.bw40", "g_st.bu31"]
    MEMBER = ["g_st.m_c", "g_st.m_uc", "g_st.m_s", "g_st.m_us", "g_st.m_i", "g_st.m_u", "g_st.m_l", "g_st.m_sz",
              "g_ps->m_c", "g_ps->m_uc", "g_ps->m_s", "g_ps->m_i", "g_ps->m_u", "g_ps->m_sz",
              "g_sa[g_i].m_uc", "g_sa[2].m_s", "g_sa[g_sz].m_i", "g_ps->in.arr[1]", "g_ps->in.arr[g_uc]", "g_pp->in.v",
              "g_ps->bu3", "g_ps->bs5", "g_sa[1].bu8", "g_ps->bu16", "*g_puc", "*g_ps16", "*g_pi", "*g_pu", "g_puc[g_i]",
              "g_pi[-1]", "g_arr[-1 + 2]", "g_buf[g_sz]", "g_buf[g_i]", "g_ps->in.arr[-1 + g_i]"]
    FLOATV = ["g_f", "g_d", "g_ld", "g_ps->m_f", "g_ps->m_d"]
    if tk == "x86":
        FLOATV.append("g_h")
    INTV = NARROW + WIDE + BF + MEMBER
    LV_INT = [v for v in INTV if not v.startswith("g_pi[-1]")] + ["g_pi[-1]"]
    CONST = ["0", "1", "-1", "2", "7", "8", "15", "16", "31", "32", "63", "64", "100", "127", "128", "200", "255", "256", "-128",
             "-129", "300", "1000", "32767", "32768", "65535", "65536", "-32769", "0x7fffffff", "0x80000000", "0xffffffff",
             "4294967296", "0xffffffffffffffff", "0x7f", "0xff", "0xfff", "0xffff", "0x1ff", "1u", "255u", "-1u", "1L", "1ULL",
             "'a'", "'\\xff'", "'\\x80'", "'\\0'", "L'\\xffff'", "u'x'", "U'\\x10000'", "INT_MAX", "INT_MIN", "UINT_MAX",
             "UCHAR_MAX", "SCHAR_MIN", "CHAR_MAX", "SHRT_MAX", "USHRT_MAX", "LONG_MAX", "LLONG_MIN", "SIZE_MAX", "PTRDIFF_MAX",
             "INT8_MIN", "INT8_MAX", "UINT8_MAX", "INT16_MIN", "UINT16_MAX", "INT32_MAX", "UINT32_MAX", "INT64_MIN",
             "UINT64_MAX", "UINT8_C(300)", "UINT8_C(255)", "INT16_C(-1)", "UINT32_C(1)", "INT64_C(1)", "UINT64_C(0xffffffffff)",
             "true", "false", "EOF", "SYS_NUL", "NEG_A", "NEG_B", "POS_C", "E1_A", "E1_B", "sizeof(int)", "sizeof(struct Big)",
             "sizeof g_buf", "sizeof(g_arr) / sizeof(g_arr[0])", "offsetof(struct St, m_l)", "offsetof(struct Big, tail)",
             "_Alignof(long double)", "CHAR_BIT", "(1 << 7)", "(1 << 8)", "(1 << 15)", "(1u << 31)", "(1ULL << 40)", "~0", "~0u",
             "(-1 >> 1)", "(255 & -1)"]
    if c23:
        CONST += ["0b1111", "1wb", "-1wb", "255uwb", "FIX_A", "FIX_B", "FS_N", "u8'a'"]
    FCONST = ["0.0", "1.0", "0.5", "0.1", "1.5", "-2.5", "1e10", "1e40", "1e-50", "3.4e38", "3.5e38", "16777216.0",
              "16777217.0", "0x1p24", "0x1.000002p0", "0x1.0000001p0", "0x1p-150", "0x1.fffffep127", "0x1p128", "0x1p63",
              "0x1p64", "2147483647.0", "2147483648.0", "-2147483649.0", "4294967295.0", "255.0", "256.0", "-0.0", "1.0f",
              "0.1f", "1e40f", "1.0L", "0.1L", "0x1p-1074", "1e308", "NAN", "INFINITY", "-INFINITY", "HUGE_VALF", "FLT_MAX",
              "DBL_MAX", "FLT_EPSILON", "DBL_MIN", "(float)0.1", "(double)0.1f", "65504.0"]
    TYPES_INT = ["_Bool", "char", "signed char", "unsigned char", "short", "unsigned short", "int", "unsigned", "long",
                 "unsigned long", "long long", "unsigned long long", "size_t", "ptrdiff_t", "ssize_t", "int8_t", "uint8_t",
                 "int16_t", "uint16_t", "int32_t", "uint32_t", "int64_t", "uint64_t", "wchar_t", "char16_t", "char32_t",
                 "enum Neg", "enum E1", "intptr_t", "uintptr_t"]
    if tk != "wasm":
        TYPES_INT += ["__int128", "unsigned __int128"]
    if c23:
        TYPES_INT += ["_BitInt(12)", "unsigned _BitInt(65)", "_BitInt(3)", "unsigned _BitInt(1)", "enum Fix", "enum Fs",
                      "_BitInt(128)", "unsigned _BitInt(200)"]
    TYPES_FLOAT = ["float", "double", "long double", "_Complex float", "_Complex double"]
    if tk == "x86":
        TYPES_FLOAT.append("_Float16")
    TYPES = TYPES_INT + TYPES_FLOAT
    ARITH = ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"]
    COMPOUND = ["+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>="]
    CMP = ["<", "<=", ">", ">=", "==", "!="]


    def iv():
        return pick(INTV)


    def ileaf():
        r = R.random()
        if r < 0.6:
            return iv()
        return pick(CONST)


    def fleaf():
        return pick(FLOATV) if R.random() < 0.6 else pick(FCONST)


    def iexpr(d):
        if d <= 0 or R.random() < 0.3:
            return ileaf()
        k = R.randrange(14)
        a = lambda: iexpr(d - 1)
        if k < 4:
            op = pick(ARITH)
            if op in ("/", "%"):
                return f"({a()} {op} {pick(['2', '3', '7', '10', '16', '256', '-4', '0x1000000', 'g_i', 'g_uc', 'g_sz', 'sizeof(int)', '(g_i | 1)'])})"
            if op in ("<<", ">>"):
                return f"({a()} {op} {pick(['0', '1', '3', '4', '7', '8', '15', '16', '24', '31', '32', '33', '63', '64', 'g_i', 'g_uc', '(g_u & 7)', 'g_st.bu3', '-1'])})"
            return f"({a()} {op} {a()})"
        if k == 4:
            return f"({a()} {pick(CMP)} {a()})"
        if k == 5:
            return f"(({a()} {pick(CMP)} {a()}) {pick(['+', '*', '<<', '|', '-'])} {pick(['1', '2', '3', '8', '255', '256', g_any()])})"
        if k == 6:
            return f"({a()} ? ({a()} ? {a()} : {a()}) : ({a()} ? {a()} : {a()}))"
        if k == 7:
            return f"(({pick(TYPES_INT)})({a()}))"
        if k == 8:
            return f"{pick(['-', '~', '!', '+'])}({a()})"
        if k == 9:
            return f"({pick(LV_INT)} {pick(['=', '+=', '|=', '&=', '<<='])} {a()})"
        if k == 10:
            return f"({pick(['++', '--'])}{pick(NARROW + BF)})" if R.random() < 0.5 else f"({pick(NARROW + BF)}{pick(['++', '--'])})"
        if k == 11:
            return pick([f"__builtin_popcount({a()})", f"__builtin_clz({a()} | 1)", f"__builtin_ctzll({a()} | 1)",
                         f"__builtin_bswap16({a()})", f"__builtin_bswap32({a()})", f"__builtin_bswap64({a()})",
                         f"__builtin_expect({a()}, 0)", f"__builtin_abs({a()})", f"__builtin_labs({a()})",
                         f"__builtin_choose_expr(1, {a()}, 0)", f"__builtin_constant_p({a()})", f"__builtin_parity({a()})",
                         f"__builtin_ffsll({a()})", f"__builtin_clrsb({a()})"])
        if k == 12:
            return pick([f"({{ int t_ = {a()}; t_ + 1; }})", f"({{ {pick(TYPES_INT)} t_ = {a()}; t_; }})", f"({{ {a()}; }})"])
        return pick([f"sys_bswap16({a()})", f"sys_lo8({a()})", f"sys_strlen(g_str)", f"SYS_HI({a()})", f"SYS_MIN({a()}, {a()})",
                     f"(g_p1 - g_p2)", f"(&g_buf[8] - &g_buf[1])", f"(g_pi - g_arr)", f"g_fp_uc({a()})", f"(*g_fp_s)({a()})",
                     f"g_ps->cb({a()})", f"rf_uc({a()})", f"rf_s16({a()})", "sys_getc()", "sys_tolower(g_c)",
                     f"(int)sizeof({a()})", f"sizeof(g_arr) - {a()}", f"(\"abc\"[{pick(['0', '1', 'g_i'])}])",
                     "g_str[g_sz]", "g_wstr[g_i]"])


    def g_any():
        return pick(NARROW + WIDE)


    def fexpr(d):
        if d <= 0 or R.random() < 0.3:
            return fleaf()
        k = R.randrange(8)
        a = lambda: fexpr(d - 1)
        if k < 3:
            return f"({a()} {pick(['+', '-', '*', '/'])} {pick([a(), iexpr(d - 1), fleaf()])})"
        if k == 3:
            return f"({iexpr(d - 1)} ? {a()} : {pick([a(), iexpr(d - 1)])})"
        if k == 4:
            return f"(({pick(TYPES_FLOAT[:3])})({pick([a(), iexpr(d - 1)])}))"
        if k == 5:
            return pick([f"__builtin_fabs({a()})", f"__builtin_sqrtf({a()})", f"__builtin_floor({a()})", f"sys_fabsf({a()})",
                         f"__builtin_nanf(\"\")", f"__builtin_inff()", f"__builtin_huge_val()"])
        if k == 6:
            return pick(["g_cf", "g_cd", "(g_cd * 2)", "(g_cf + 1.0)", "__real__ g_cd", "__imag__ g_cf"])
        return f"(-{a()})"


    def anyexpr(d):
        return iexpr(d) if R.random() < 0.7 else fexpr(d)


    class Em:
        n = 0

        def uid(self):
            self.n += 1
            return f"v{self.n}"


    def probe(em, d, ret):
        k = R.randrange(46)
        t = pick(TYPES)
        ti = pick(TYPES_INT)
        E = lambda: anyexpr(d)
        EI = lambda: iexpr(d)
        if k < 3:  # member / array / pointer lvalues
            return f"{pick(MEMBER)} = {E()};"
        if k < 5:
            lv = pick(MEMBER + BF)
            op = pick(COMPOUND) if "m_f" not in lv and "m_d" not in lv else pick(["+=", "-=", "*=", "/="])
            return f"{lv} {op} {EI() if op in ('%=', '&=', '|=', '^=', '<<=', '>>=') else E()};"
        if k == 5:
            return pick([f"g_ps->bu16 |= {pick(['MASK8', '0x100', '1u << 15', '1 << 16', 'g_u', 'g_uc', '(uint16_t)g_u', '0x8000'])};",
                         f"*g_puc += {pick(['g_i', '1', '256', 'g_uc', 'g_sz'])};", f"*g_ps16 -= {EI()};",
                         f"g_sa[g_i].m_uc ^= {pick(['0xff', '0x100', 'g_c', 'g_i', '~g_uc'])};",
                         f"g_pp->in.arr[g_uc] = g_pp->in.arr[g_uc + 1] {pick(ARITH)} {pick(['1', '2', 'g_uc', 'g_i'])};"])
        if k < 8:  # promoted narrow arithmetic, every operator
            a, b = pick(NARROW + BF), pick(NARROW + BF + ["1", "2", "0x7f", "0xff", "255", "-1", "8", "4"])
            op = pick(ARITH)
            return f"{pick(NARROW + BF + MEMBER[:6])} = {a} {op} {b};"
        if k < 10:  # compound assignment, every operator, mixed types
            lv = pick(NARROW + WIDE + BF + FLOATV)
            flt = lv in FLOATV
            op = pick(["+=", "-=", "*=", "/="]) if flt else pick(COMPOUND)
            rhs = EI() if op in ("%=", "&=", "|=", "^=", "<<=", ">>=") else E()
            return f"{lv} {op} {rhs};"
        if k == 10:  # ++/--
            v = pick(NARROW + BF + MEMBER[:12])
            return pick([f"{v}++;", f"--{v};", f"g_i = {v}++;", f"g_uc = ++{v};", f"{pick(NARROW)} = {v}--;"])
        if k == 11:  # nested ?: three deep, mixed signedness
            c = lambda: pick(["g_i", "g_b", "(g_u > 3)", "g_c", "1", "0", "g_sz", "g_l < 0"])
            o = lambda: pick(NARROW + WIDE + ["-1", "1u", "0", "255", "300", "-129", "g_f", "1.5", "UINT_MAX"])
            return f"{t} {em.uid()} = {c()} ? ({c()} ? ({c()} ? {o()} : {o()}) : {o()}) : ({c()} ? {o()} : ({c()} ? {o()} : {o()}));"
        if k == 12:  # comparisons feeding arithmetic
            return f"{pick(NARROW + WIDE)} = ({EI()} {pick(CMP)} {EI()}) {pick(['+', '-', '*', '<<', '|', '&', '^'])} ({EI()} {pick(CMP)} {EI()});"
        if k < 16:  # loops
            n = pick(["g_sz", "g_i", "g_u", "g_len", "sys_strlen(g_str)", "sizeof g_buf", "g_ps->m_sz", "g_us", "10", "g_l"])
            iv_t = pick(["int", "unsigned", "size_t", "unsigned char", "short", "long", "ssize_t", "uint8_t", "uint32_t", "ptrdiff_t"])
            body = pick(["g_buf[i] = i;", "g_uc = i;", "g_i += i;", "g_s = i * 2;", "g_arr[i % 10] = g_sz - i;",
                         "g_sz = i;", "g_u = i;", "g_c = g_str[i];", "g_len = i + 1;",
                         "g_us = i << 1;", "g_ps->in.arr[i & 3] = i;", "g_f += i;"])
            return pick([f"for ({iv_t} i = 0; i < {n}; i++) {body}",
                         f"for ({iv_t} i = {n}; i > 0; --i) {body}",
                         f"for ({iv_t} i = {n} - 1; i >= 0; i--) {{ {body} if (g_b) break; }}",
                         f"{{ {iv_t} i = {n}; while (i--) {body} }}",
                         f"{{ {iv_t} i = 0; do {{ {body} }} while (++i < {n}); }}"])
        if k < 19:  # typedef mixes
            a = pick(TYPES_INT[12:30])
            src = pick(["g_sz", "g_pd", "g_ssz", "g_i", "g_u", "g_l", "g_u8", "g_u16", "g_u32", "g_u64", "g_i64", "g_i8",
                        "g_len", "(g_u16 << 8 | g_u8)", "(g_u8 << 8)", "(g_u16 >> 8)", "(g_u32 >> 16)", "(g_u64 >> 32)",
                        "(g_u32 & 0xffff)", "(g_u64 & 0xffffffffu)", "sys_strlen(g_str)", "(g_p1 - g_p2)", "g_sz - 1",
                        "g_sz * 2", "g_i * g_sz", "(int)g_sz - g_i", "g_sz / 2", "g_i % 10", "g_u % 256", "g_i % 256",
                        "g_sz + g_i", "-g_sz", "g_ssz < 0 ? 0 : g_ssz", "sizeof g_buf - g_len", "g_len - sizeof(int)"])
            return f"{a} {em.uid()} = {src};"
        if k == 19:  # wide characters
            return f"{pick(['char', 'wchar_t', 'char16_t', 'char32_t', 'unsigned char', 'short', 'int'])} {em.uid()} = {pick(['L\'x\'', 'L\'\\xffff\'', 'u\'\\xffff\'', 'U\'\\x10ffff\'', 'U\'\\x10000\'', 'g_wc', 'g_c16', 'g_c32', '-1', '0x10000', 'g_wstr[0]', 'g_c', 'u\'a\' + 1', 'g_wc + 1', 'WCHAR_MAX', 'WCHAR_MIN', 'L\'a\' - 1'])};"
        if k == 20:  # enums
            return pick([f"enum Neg {em.uid()} = {pick(['g_i', 'g_u', '-5', '3', 'NEG_A', 'POS_C', 'E1_B', 'g_e1', 'g_uc'])};",
                         f"{pick(['unsigned', 'unsigned char', 'int', 'short', 'size_t'])} {em.uid()} = {pick(['NEG_A', 'NEG_B', 'POS_C', 'g_eneg', 'g_eneg + 1', 'g_e1', 'E1_B', 'g_eneg * 2', '-NEG_A'])};",
                         f"g_eneg = {pick(['g_eneg + 1', 'NEG_A | POS_C', 'g_e1', 'E1_A', 'g_i', 'POS_C', '-1'])};",
                         f"g_i = g_eneg {pick(['+', '|', '==', '<', '*'])} {pick(['E1_A', 'g_e1', 'NEG_B', '1', 'g_u'])};"]
                        + ([f"enum Fix {em.uid()} = {pick(['300', '255', '-1', 'g_i', 'FIX_A', 'g_uc', 'FIX_B + 1', 'NEG_A'])};",
                            f"enum Fs {em.uid()} = {pick(['40000', '-1', 'g_i', 'FS_N', 'g_s', '32767'])};",
                            f"g_efix = {pick(['g_efix + 1', 'FIX_A', '256', 'g_uc', 'g_i'])};"] if c23 else []))
        if k == 21:  # bool arithmetic
            return pick([f"_Bool {em.uid()} = {pick(['g_b + g_b', 'g_i', '2', '-1', 'g_f', 'g_p1', '0.5', 'g_b * 3', '!g_i', 'g_sz'])};",
                         f"g_b {pick(['+=', '-=', '|=', '&=', '^=', '*='])} {pick(['1', '2', 'g_i', 'g_b', 'g_uc'])};",
                         f"{pick(NARROW + WIDE)} = g_b {pick(ARITH[:4] + ['<<'])} {pick(['1', '255', '256', 'g_b', 'g_i', '7'])};",
                         "g_b++;", "g_uc = g_b ? 255 : 256;", f"g_i = true + {pick(['1', 'g_b', 'INT_MAX'])};"])
        if k == 22:  # pointer difference
            return f"{pick(['int', 'unsigned', 'short', 'long', 'size_t', 'ptrdiff_t', 'uint32_t', 'unsigned char'])} {em.uid()} = {pick(['g_p1 - g_p2', 'g_pi - g_arr', '&g_buf[8] - &g_buf[0]', '(g_p1 - g_p2) / 2', 'g_p2 - g_p1 + 1', '(char *)g_ps - (char *)g_sa', 'g_pend - g_p1'])};"
        if k == 23:  # sizeof / offsetof
            return f"{pick(['int', 'unsigned char', 'short', 'unsigned', 'long', 'char', 'uint8_t', 'int16_t'])} {em.uid()} = {pick(['sizeof(struct Big)', 'sizeof g_arr / sizeof g_arr[0]', 'sizeof(long) * g_i', 'sizeof(int) - 8', 'sizeof g_buf - 1', 'offsetof(struct St, m_sz)', 'offsetof(struct Big, tail)', 'sizeof(g_i) * CHAR_BIT', '-sizeof(int)', 'g_i + sizeof(int)', 'sizeof(int) * 100', 'sizeof(struct Big) * 1000', '(int)sizeof(struct Big)', '_Alignof(struct Big)'])};"
        if k == 24:  # shifts
            return f"{pick(NARROW + WIDE)} = {pick(NARROW + WIDE + ['1', '1u', '0xff', '-1'])} {pick(['<<', '>>'])} {pick(['0', '1', '4', '7', '8', '15', '16', '24', '31', '32', '40', '63', '64', '-1', 'g_i', 'g_uc', '(g_u & 31)', 'g_st.bu3', 'sizeof(int)'])};"
        if k == 25:  # / and %
            return f"{pick(NARROW + WIDE)} = {pick(NARROW + WIDE)} {pick(['/', '%'])} {pick(['2', '3', '10', '16', '100', '255', '256', '257', '0x10000', '-2', '-256', 'g_i', 'g_uc', 'g_u', 'sizeof(long)', '7u', '(g_u | 1)'])};"
        if k < 30:  # floating
            return pick([f"{pick(['float', 'double', 'long double', '_Float16' if tk == 'x86' else 'float'])} {em.uid()} = {pick([fexpr(d), iexpr(d), pick(FCONST), pick(CONST)])};",
                         f"{pick(['g_f', 'g_d', 'g_ps->m_f'])} = {pick([fexpr(d), 'g_d * 2', 'g_f * 2.0', 'g_f + 1', 'g_d', 'g_ld', 'g_i', 'g_ll', 'g_u', 'g_sz', pick(FCONST)])};",
                         f"{pick(['int', 'unsigned', 'short', 'unsigned char', 'long long', 'char', 'size_t', '_Bool', 'uint64_t'])} {em.uid()} = {pick([fexpr(d), pick(FCONST), 'g_f', 'g_d * 100', 'g_f + 0.5f'])};",
                         f"if ({pick(['g_f', 'g_d', 'g_ps->m_f'])} {pick(CMP)} {pick(['16777217', '16777216', '0', '1', 'INT_MAX', 'g_i', 'g_ll', '0x7fffffff', 'UINT64_MAX', '2147483647', '1e10'])}) g_i++;",
                         f"g_i = {pick(['g_f', 'g_d', '1.5', '3.0', '1e10', 'NAN', 'INFINITY', '-0.5', '2.5f', 'g_f * g_i'])};"])
        if k == 30 and c23:  # _BitInt
            return pick([f"{pick(['_BitInt(12)', 'unsigned _BitInt(65)', '_BitInt(3)', 'unsigned _BitInt(1)', '_BitInt(128)', 'unsigned _BitInt(200)', 'int', 'unsigned char', 'long long'])} {em.uid()} = {pick(['g_i', 'g_bi12', 'g_ubi65', '4', '-1', '2048', '2047wb', '-4wb', '3uwb', 'g_ubi65 >> 60', 'g_bi12 + 1', 'g_bi12 * g_bi12', 'g_ull', '(_BitInt(12))g_i', '0xffffffffffffffffffuwb', 'g_bi12 & 7', 'g_ubi65 % 256'])};"])
        if k <= 31 and tk != "wasm":  # __int128
            return f"{pick(['__int128', 'unsigned __int128', 'long long', 'unsigned long long', 'int', 'double', 'float'])} {em.uid()} = {pick(['g_i128', 'g_u128', 'g_ll * g_ll', 'g_i128 >> 64', 'g_u128 >> 100', '-1', '(__int128)1 << 100', 'g_u128 & 0xffffffff', 'g_i128 + g_u', 'g_u128 * 2', '(unsigned __int128)UINT64_MAX + 1', 'g_ll'])};"
        if k == 32:  # complex
            return f"{pick(['_Complex float', '_Complex double', 'float', 'double', 'int', '_Bool'])} {em.uid()} = {pick(['g_cd', 'g_cf', 'g_cd * 2', 'g_cf * g_d', '1.0', 'g_d', 'g_i', '__real__ g_cd', '(_Complex float)1.5', '2.0i' if tk else '1'])};"
        if k == 33:  # block-scope initializers
            return pick([f"struct St {em.uid()} = {{ .m_c = {E()}, .m_uc = {E()}, .in = {{ .arr = {{ {E()}, {E()} }} }}, .bu3 = {E()} }};",
                         f"{pick(['unsigned char', 'short', 'char', 'uint16_t', 'float', 'int'])} {em.uid()}[] = {{ {E()}, {pick(CONST)}, [3] = {E()} }};",
                         f"struct Pair {em.uid()} = {{ {E()}, {{ {E()} }} }};",
                         f"union Un {em.uid()} = {{ .{pick(['c', 'f', 'l'])} = {E()} }};",
                         f"struct St *{em.uid()} = &(struct St){{ .m_s = {E()}, .bs5 = {E()} }};"])
        if k == 34:  # string / char literals
            return f"{pick(['char', 'unsigned char', 'signed char', 'short', '_Bool', 'int', 'uint8_t', 'wchar_t'])} {em.uid()} = {pick(['\'a\'', '\'\\xff\'', '\'\\377\'', '\'\\x80\'', '\"abc\"[1]', '\"\\xff\"[0]', '\'ab\'', 'L\'\\xff\'', 'u\'\\xff\'', '\'\\0\'', '\'a\' + 200', '\'z\' - \'a\'', '\'0\' + g_i', '\'0\' + g_i % 10', 'g_c - \'0\'', '\"x\"' if R.random() < 0.3 else '\'x\''])};"
        if k == 35:  # calls through pointers, variadic, K&R
            return pick([f"g_fp_v({E()});", f"(*g_fp_v)({E()});", f"g_ps->cbv({E()});", f"vari(0, {E()}, {E()});",
                         f"vari(0, g_c, g_s, g_f, g_b, g_uc);", f"take_{pick(['uc', 's', 'i', 'u', 'f', 'sz', 'u16', 'b', 'c', 'll'])}({E()});"]
                        + ([f"knr({E()});", f"knr_def({E()});"] if not c23 else []))
        if k == 36:  # statement expressions
            return f"{pick(NARROW + WIDE)} = ({{ {pick(TYPES_INT)} t_ = {E()}; {pick(['t_', 't_ + 1', 't_ * 2', '(t_ & 0xff)'])}; }});"
        if k == 37:  # builtins
            return f"{pick(NARROW + WIDE)} = {pick(['__builtin_popcount(g_u)', '__builtin_clz(g_u | 1)', '__builtin_ctzll(g_ull | 1)', '__builtin_bswap16(g_us)', '__builtin_bswap32(g_u)', '__builtin_bswap64(g_ull)', '__builtin_expect(g_l, 0)', '__builtin_strlen(g_str)', '__builtin_offsetof(struct Big, tail)', '__builtin_choose_expr(1, 300, 2)', '__builtin_constant_p(g_i)', '__builtin_abs(g_i)', '__builtin_ffs(g_i)', '__builtin_types_compatible_p(int, long)', '__builtin_object_size(g_buf, 0)', '__builtin_classify_type(g_i)', '__builtin_isnan(g_d)', '__builtin_signbit(g_f)'])};"
        if k < 41:  # system macros and system inline functions
            return f"{pick(TYPES_INT[:20] + ['float'])} {em.uid()} = {pick(['INT_MAX', 'UINT8_C(300)', 'UINT8_C(255)', 'true', 'EOF', 'SIZE_MAX', 'INT_MIN', 'UINT_MAX', 'SYS_NUL', 'CHAR_MAX', 'INT8_MIN', 'UINT16_MAX', 'INT64_MAX', 'PTRDIFF_MIN', 'WCHAR_MAX', 'sys_tolower(g_c)', 'sys_getc()', 'sys_bswap16(g_u)', 'sys_lo8(g_i)', 'sys_strlen(g_str)', 'SYS_HI(g_u)', 'SYS_MIN(g_i, g_sz)', 'SYS_MIN(g_uc, 300)', 'SYS_HTONS(g_u)', 'SYS_HTONS(g_i)', 'EOF + g_i', 'g_c == EOF', 'SYS_ABS(g_i)', 'SYS_ABS(-300)', 'SYS_MAX(g_i, 255)'])};"
        if k < 44:  # returns from narrow functions (one function per line)
            rt = pick(["unsigned char", "short", "char", "uint16_t", "int", "unsigned", "float", "_Bool", "int8_t", "size_t", "long long", "enum Neg"])
            pt = pick(["int", "long", "size_t", "unsigned", "double", "float", "unsigned char", "int64_t", "char"])
            body = pick(["return x;", "return x + 1;", "return x & 0xff;", "return x >> 8;", "return (x > 0) ? x : -x;",
                         "return x * 2;", "return 300;", "return -1;", "return 1.5;", "return x % 10;", "return x - '0';",
                         "if (x) return x; return 0;", "return x ? 255 : 256;", "return SYS_MIN(x, 10);"])
            return f"__attribute__((unused)) static {rt} {em.uid()}_fn({pt} x) {{ {body} }}"
        return f"{ti} {em.uid()} = ({ti})({E()}) {pick(ARITH[:4])} {E()};"


    def sysheader():
        s = ['#pragma GCC system_header\n']
        if tk == "x86":
            s.append('#include <stdio.h>\n#include <math.h>\n#include <wchar.h>\n#include <uchar.h>\n#include <sys/types.h>\n#include <float.h>\n#include <arpa/inet.h>\n')
            s.append('#define SYS_HTONS(x) htons(x)\n')
        else:
            s.append('#include <float.h>\n#define EOF (-1)\n#define NAN __builtin_nanf("")\n#define INFINITY __builtin_inff()\n#define HUGE_VALF __builtin_huge_valf()\n')
            s.append('typedef __CHAR16_TYPE__ char16_t;\ntypedef __CHAR32_TYPE__ char32_t;\n')
            s.append('typedef long ssize_t;\n' if tk == "wasm" else 'typedef long long ssize_t;\n')
            s.append('static inline unsigned short sys_htons_fn(unsigned short x) { return (unsigned short)(x << 8 | x >> 8); }\n#define SYS_HTONS(x) sys_htons_fn(x)\n')
        s.append('''#define SYS_NUL 0
#define SYS_HI(x) ((x) >> 8)
#define SYS_MIN(a, b) ((a) < (b) ? (a) : (b))
#define SYS_MAX(a, b) ((a) > (b) ? (a) : (b))
#define SYS_ABS(x) ((x) < 0 ? -(x) : (x))
static inline unsigned short sys_bswap16(unsigned short x) { return (unsigned short)(x << 8 | x >> 8); }
static inline unsigned char sys_lo8(unsigned x) { return (unsigned char)x; }
static inline int sys_tolower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static inline int sys_getc(void) { return -1; }
static inline __SIZE_TYPE__ sys_strlen(const char *s) { __SIZE_TYPE__ n = 0; while (s[n]) n++; return n; }
static inline float sys_fabsf(float x) { return x < 0 ? -x : x; }
''')
        return "".join(s)


    HEADER = '''#include <limits.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include "sys2.h"
enum Neg { NEG_A = -5, NEG_B = -1, POS_C = 7 };
enum E1 { E1_A, E1_B, E1_C };
struct Inner { short arr[4]; int v; };
struct St { char m_c; unsigned char m_uc; short m_s; unsigned short m_us; int m_i; unsigned m_u; long m_l; size_t m_sz;
  float m_f; double m_d; struct Inner in; unsigned bu3 : 3; int bs5 : 5; unsigned bu1 : 1; int bs1 : 1; unsigned bu8 : 8;
  unsigned bu16 : 16; int bs12 : 12; unsigned long long bw40 : 40; unsigned bu31 : 31;
  unsigned char (*cb)(int); void (*cbv)(short); };
struct Big { char pad[300]; int tail; };
struct Pair { unsigned char a; struct { short b; } in; };
union Un { char c; float f; long l; };
extern struct St g_st, *g_ps, *g_pp, g_sa[8];
extern _Bool g_b; extern char g_c; extern signed char g_sc; extern unsigned char g_uc; extern short g_s; extern unsigned short g_us;
extern int g_i; extern unsigned g_u; extern long g_l; extern unsigned long g_ul; extern long long g_ll; extern unsigned long long g_ull;
extern size_t g_sz, g_len; extern ptrdiff_t g_pd; extern ssize_t g_ssz; extern uint8_t g_u8; extern int8_t g_i8; extern uint16_t g_u16;
extern int16_t g_i16; extern uint32_t g_u32; extern int32_t g_i32; extern uint64_t g_u64; extern int64_t g_i64;
extern wchar_t g_wc; extern char16_t g_c16; extern char32_t g_c32; extern enum Neg g_eneg; extern enum E1 g_e1;
extern float g_f; extern double g_d; extern long double g_ld; extern _Complex float g_cf; extern _Complex double g_cd;
extern unsigned char *g_puc; extern int16_t *g_ps16; extern int *g_pi; extern unsigned *g_pu; extern int g_arr[10];
extern char g_buf[64]; extern const char *g_str; extern const wchar_t *g_wstr; extern char *g_p1, *g_p2, *g_pend;
extern unsigned char (*g_fp_uc)(int); extern short (*g_fp_s)(long); extern void (*g_fp_v)(unsigned char);
unsigned char rf_uc(int); int16_t rf_s16(int);
void vari(int, ...);
void take_uc(unsigned char); void take_s(short); void take_i(int); void take_u(unsigned); void take_f(float);
void take_sz(size_t); void take_u16(uint16_t); void take_b(_Bool); void take_c(char); void take_ll(long long);
#define MASK8 0xffu
'''
    H_C23 = '''enum Fix : unsigned char { FIX_A, FIX_B = 200 };
enum Fs : short { FS_N = -3 };
extern _BitInt(12) g_bi12; extern unsigned _BitInt(65) g_ubi65; extern enum Fix g_efix; extern enum Fs g_efs;
'''


    def fileconst(em):
        t = pick(TYPES_INT + ["float", "double"])
        c = lambda: pick(CONST + (FCONST[:20] if t in ("float", "double") else []))
        return pick([f"static {t} {em.uid()} = {c()};",
                     f"static {pick(['unsigned char', 'short', 'char', 'int8_t', 'uint16_t'])} {em.uid()}[] = {{ {c()}, {c()}, {c()} }};",
                     f"static struct Pair {em.uid()} = {{ .a = {c()}, .in = {{ .b = {c()} }} }};",
                     f"static struct St {em.uid()} = {{ .m_uc = {c()}, .bu3 = {c()}, .bs5 = {c()}, .in.arr = {{ [1] = {c()} }} }};",
                     f"static {t} {em.uid()} = {c()} {pick(ARITH[:4])} {c()};",
                     f"static {t} {em.uid()} = {pick(['1', '0', 'sizeof(int)'])} ? {c()} : {c()};"])


    def main():
        files["sys2.h"] = sysheader()
        for fi in range(nfiles):
            em = Em()
            L = [HEADER]
            if c23:
                L.append(H_C23)
            if tk != "wasm":
                L.append("extern __int128 g_i128; extern unsigned __int128 g_u128;\n")
            if tk == "x86":
                L.append("extern _Float16 g_h;\n")
            if not c23:
                L.append("int knr();\nint knr_def(a) short a; { return a; }\n")
            for _ in range(60):
                L.append(fileconst(em) + "\n")
            lines = sum(x.count("\n") for x in L)
            fn = 0
            while lines < nlines:
                ret = pick(["void", "int", "unsigned char", "short"])
                head = f"{ret} fn_{fn}(void) {{\n"
                fn += 1
                d = pick([1, 1, 2, 2, 3])
                body = []
                for _ in range(60):
                    p = probe(em, d, ret)
                    if "_fn(" in p and "static" in p:
                        L.append(p + "\n")  # file-scope function before this one
                        lines += 1
                    else:
                        body.append("  " + p + "\n")
                L.append(head)
                L.extend(body)
                L.append("  return" + ("" if ret == "void" else " 0") + ";\n}\n")
                lines += len(body) + 3
            files[f"{std}-{tk}-s{fi:02d}.c"] = "".join(L)
    main()
    return files
