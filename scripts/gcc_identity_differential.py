#!/usr/bin/env python3
"""Differential test of the optimizer under the GCC identity on generated C.

Each seed makes one small, deterministic C program without undefined
behaviour that folds what it computes into a checksum, prints it and returns
it as the exit status. The generator weights the constructs whose rules
differ under `--compiler-identity=gcc` and that the optimizer rewrites:

- floating comparisons of every relation, negated, commuted and repeated on
  one operand pair (the `gvn` and `combine` merge paths), with NaN,
  infinity, signed zero, constant, converted-integer and variable operands,
  in value, branch, `?:`, `&&`/`||`, loop-condition and `switch` contexts,
  under `-fno-trapping-math`, `-ffinite-math-only`, `#pragma STDC
  FENV_ACCESS ON` or none;
- `_Bool`, GCC `hardbool` and C23 fixed-underlying enum values through
  arithmetic, bit-fields, `switch` and comparisons;
- `_FloatN` constants and the builtins that fold on them;
- calls in tail position with integer, floating, variadic and by-value
  structure arguments, through pointers and after address-taken locals;
- `__builtin_object_size` and `__builtin_dynamic_object_size` of types 0-3
  beside ordinary pointer code;
- C2y `if`/`switch` declarations with variable length arrays, and named
  `break`/`continue` out of nested loops;
- integer code: overflow-free arithmetic, masked shifts, bit tricks, small
  loops and inlinable helpers.

The program prints `checksum <hex>` and, when it asks object sizes, an
`objsize <hex>` line of the exact answers. Every compiler must agree on the
checksum, which folds in only whether each answer is sound (at least the
bytes left for types 0 and 1, at most for 2 and 3); the exact answers are
compared between bcc's arms only.

The oracle is bcc's interpreter without the optimizer. For each identity
that accepts the program (GCC's always; Clang's unless it uses `hardbool`
or `_FloatN`), these arms must print and return the same:

    I1  --interpret --opt=bcc
    A0  --llvm-opt=O0
    A1  --opt=bcc --llvm-opt=O2 --llvm-codegen-only
    A2  --llvm-opt=O2
    A3  --opt=bcc --llvm-opt=O2
    B0  --backend=native
    B1  --opt=bcc --backend=native

plus `gcc -O0` and `-O2` (and GCC 14's `cc1` with `--gcc14`) where the
program uses only what that compiler has. A panic, an internal error, a
verifier failure or a disagreement is a finding; `--arms` narrows the set
and `--passes` adds an interpreter arm with an explicit pass list.

    python3 scripts/gcc_identity_differential.py --bcc <bcc-rust> \\
        --output <dir> --seed 1 --count 500 --jobs 2

Linux x86-64 only: the programs run on the host.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import random
import shutil
import subprocess
import sys

# The arms besides the reference, and their flags.
ARMS = {
    "I1": ["--interpret", "--opt=bcc"],
    "A0": ["--llvm-opt=O0"],
    "A1": ["--opt=bcc", "--llvm-opt=O2", "--llvm-codegen-only"],
    "A2": ["--llvm-opt=O2"],
    "A3": ["--opt=bcc", "--llvm-opt=O2"],
    "B0": ["--backend=native"],
    "B1": ["--opt=bcc", "--backend=native"],
}
REFERENCE = ["--interpret"]
IDENTITIES = {"gcc": ["--compiler-identity=gcc"], "clang": []}
# Features a compiler or identity lacks, by name.
GCC13_LACKS = {"hardbool", "c2y"}
GCC14_LACKS = {"c2y"}
CLANG_IDENTITY_LACKS = {"hardbool", "floatn"}
# Output that means the compiler itself failed, whatever the status.
CRASH_MARKERS = ("panicked", "internal error", "RUST_BACKTRACE", "verifier", "LLVM ERROR",
                 "Assertion", "Stack dump", "stack overflow")

PRELUDE = r"""
typedef __SIZE_TYPE__ size_t;
int printf (const char *, ...);
void *malloc (size_t);
void free (void *);
void *memset (void *, int, size_t);
#define NOINLINE __attribute__ ((noinline))
static unsigned long long h = 1469598103934665603ULL;
static unsigned long long hos = 7;
static unsigned unsound;
static void mix (unsigned long long v) { h = (h ^ v) * 1099511628211ULL; }
static void mixos (unsigned long long v) { hos = (hos ^ v) * 1099511628211ULL; }
"""


class Program:
    """One generated program: source text, features and options."""

    def __init__(self, seed, source, features, options):
        self.seed = seed
        self.source = source
        self.features = set(features)
        self.options = list(options)

    def bcc_options(self):
        std = ["-std=gnu2y"] if self.features & {"c2y", "fixed-enum"} else []
        return std + self.options

    def gcc_options(self):
        std = ["-std=gnu2x"] if "fixed-enum" in self.features else []
        return std + self.options

    def identities(self):
        return [i for i in IDENTITIES if i == "gcc" or not self.features & CLANG_IDENTITY_LACKS]


class Generator:
    """Builds one program from a seed; every choice comes from `self.r`."""

    def __init__(self, seed):
        self.seed = seed
        self.r = random.Random(seed)
        self.features = set()
        self.functions = []
        self.calls = []
        self.globals = []
        self.counter = 0
        self.link = []
        mode = self.r.choices(["default", "no-trapping", "finite", "fenv", "trapping",
                               "signaling-nans"], [5, 2, 2, 1, 1, 1])[0]
        self.mode = mode
        self.options = {"no-trapping": ["-fno-trapping-math"],
                        "finite": ["-ffinite-math-only"],
                        "trapping": ["-ftrapping-math"],
                        "signaling-nans": ["-fsignaling-nans"]}.get(mode, [])
        self.finite = mode == "finite"
        # Code generation options every compiler accepts.
        self.options += self.r.choices(
            [[], ["-fstack-protector-strong"], ["-fstack-protector-all"]], [6, 2, 1])[0]
        self.options += self.r.choices(
            [[], ["-foptimize-sibling-calls"], ["-fno-optimize-sibling-calls"]], [6, 2, 1])[0]
        self.options += self.r.choices([[], ["-fPIC"]], [9, 1])[0]

    def name(self, prefix):
        self.counter += 1
        return f"{prefix}{self.counter}"

    def attribute(self):
        return self.r.choice(["NOINLINE static", "static", "static inline", "NOINLINE"])

    # ---------------------------------------------------------------- program
    def program(self):
        sections = [self.float_section, self.bool_section, self.floatn_section,
                    self.tail_section, self.object_size_section, self.c2y_section,
                    self.integer_section]
        weights = [6, 3, 2, 3, 2, 2, 4]
        for _ in range(self.r.randint(2, 5)):
            self.r.choices(sections, weights)[0]()
        head = ["#pragma STDC FENV_ACCESS ON"] if self.mode == "fenv" else []
        self.features.add("mode-" + self.mode)
        mode = self.mode
        body = [PRELUDE] + head + self.globals + self.functions
        body.append("int main (void)\n{")
        body += ["  " + c for c in self.calls]
        body.append('  printf ("checksum %llx\\n", h);')
        if "objsize" in self.features:
            body.append('  printf ("objsize %llx %u\\n", hos, unsound);')
        if mode in ("fenv", "trapping", "signaling-nans"):
            # The floating environment is observable, so bcc runs every
            # comparison where and as often as the program does: each
            # compiled arm raises the same invalid exception. The
            # interpreter has no flags; only compiled arms define the macro.
            self.features.add("flags")
            body += ["#ifdef SWEEP_FLAGS", "  {",
                     "    unsigned mxcsr; unsigned short status;",
                     '    __asm__ volatile ("stmxcsr %0" : "=m" (mxcsr));',
                     '    __asm__ volatile ("fnstsw %0" : "=m" (status));',
                     '    printf ("flags %x\\n", (mxcsr | status) & 1);', "  }", "#endif"]
        body.append("  return (int) (h % 97);\n}")
        return Program(self.seed, "\n".join(body) + "\n", self.features,
                       self.options + self.link)

    # ---------------------------------------------------- floating comparisons
    FLOAT_TYPES = {
        "double": ("", "0.0", "1.5", "-2.25", "1e300", "0x1p-1074"),
        "float": ("f", "0.0f", "1.5f", "-2.25f", "3e38f", "0x1p-149f"),
        "long double": ("l", "0.0L", "1.5L", "-2.25L", "1e4000L", "0x1p-16445L"),
        "_Float16": ("f16", "0.0f16", "1.5f16", "-2.25f16", "65504.0f16", "0x1p-24f16"),
        "__float128": ("f128", "0.0Q", "1.5Q", "-2.25Q", "1e4000Q", "0x1p-16494Q"),
    }
    TAGS = {"double": "d", "float": "f", "long double": "l", "_Float16": "h", "__float128": "q"}
    # Constant suffixes of the volatile inputs, and what scales an operand
    # under -ffinite-math-only so that no sum or product overflows.
    SUFFIXES = {"double": "", "float": "f", "long double": "L", "_Float16": "f16",
                "__float128": "Q"}
    SCALES = {"double": "0x1p-970", "float": "0x1p-130f", "long double": "0x1p-10200L",
              "_Float16": "0x1p-17f16", "__float128": "0x1p-10200Q"}

    def float_constant(self, type_):
        suffix, *numbers = self.FLOAT_TYPES[type_]
        pool = numbers + ["-" + numbers[0]]
        if not self.finite:
            pool += [f"__builtin_inf{suffix} ()", f"-__builtin_inf{suffix} ()",
                     f'__builtin_nan{suffix} ("")', f'-__builtin_nan{suffix} ("")']
        return self.r.choice(pool)

    def float_operand(self, names, ints, depth=0):
        """An operand: a variable, a constant, a converted integer or a sum."""
        type_, *vars_ = names
        roll = self.r.random()
        if roll < 0.45:
            return self.r.choice(vars_)
        if roll < 0.7:
            return self.float_constant(type_)
        if roll < 0.8:
            return f"({type_}) {self.r.choice(ints)}"
        if depth < 1:
            op = self.r.choice(["+", "-", "*"])
            left = self.float_operand(names, ints, depth + 1)
            right = self.float_operand(names, ints, depth + 1)
            if self.finite:
                # Keep finite: scale the right operand down so that neither a
                # sum nor a product of the largest constants overflows.
                scale = self.SCALES[type_]
                return f"({left} {op} (({right}) * {scale}))"
            return f"({left} {op} {right})"
        return self.r.choice(vars_)

    RELATIONS = ["<", "<=", ">", ">=", "==", "!="]
    MACROS = ["isless", "islessequal", "isgreater", "isgreaterequal", "islessgreater",
              "isunordered"]
    COMMUTED = {"<": ">", "<=": ">=", ">": "<", ">=": "<=", "==": "==", "!=": "!="}

    def comparison(self, x, y):
        roll = self.r.random()
        if roll < 0.55:
            rel = self.r.choice(self.RELATIONS)
            if self.r.random() < 0.3:
                text = f"{y} {self.COMMUTED[rel]} {x}"
            else:
                text = f"{x} {rel} {y}"
        elif roll < 0.8:
            macro = self.r.choice(self.MACROS)
            text = f"__builtin_{macro} ({x}, {y})"
        else:
            text = f"{x} {self.r.choice(self.RELATIONS)} {x}" if self.r.random() < 0.3 \
                else f"{x} {self.r.choice(self.RELATIONS)} {y}"
        return f"!({text})" if self.r.random() < 0.25 else f"({text})"

    def condition(self, pairs):
        """One or more comparisons of the same pair, joined by && and ||."""
        x, y = self.r.choice(pairs)
        parts = [self.comparison(x, y) for _ in range(self.r.randint(1, 3))]
        text = parts[0]
        for part in parts[1:]:
            text = f"({text} {self.r.choice(['&&', '||'])} {part})"
        return text

    def float_section(self):
        self.features.add("fcmp")
        type_ = self.r.choices(list(self.FLOAT_TYPES), [5, 3, 2, 1, 1])[0]
        name = self.name("fp")
        params = ["a", "b", "c", "m"]
        # _Float16 cannot hold the product, which would be an infinity.
        ints = ["n", "(n - 3)"] + (["(n * 1000003)"] if type_ != "_Float16" else [])
        names = [type_] + params
        pairs = [(self.float_operand(names, ints), self.float_operand(names, ints))
                 for _ in range(self.r.randint(1, 3))]
        tag = self.TAGS[type_]
        self.add_global(f"static inline int lt_{tag} ({type_} x, {type_} y) {{ return x < y; }}\n"
                        f"static inline int ge_{tag} ({type_} x, {type_} y) {{ return x >= y; }}\n"
                        f"static inline int ne_{tag} ({type_} x, {type_} y) {{ return x != y; }}")
        lines = [f"{self.attribute()} unsigned {name} ({type_} a, {type_} b, {type_} c, int n)",
                 "{", "  unsigned r = 0;", f"  {type_} m = c;", "  _Bool c0 = 0, c1 = 0;"]
        for _ in range(self.r.randint(2, 7)):
            lines += ["  " + s for s in self.float_statement(pairs, type_, tag)]
        lines += ["  return r;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 3)):
            args = [self.float_argument(type_) for _ in range(3)]
            self.calls.append(f"mix ({name} ({', '.join(args)}, {self.r.randint(-5, 9)}));")

    def float_argument(self, type_):
        if self.r.random() < 0.5:
            return self.float_constant(type_)
        values = self.float_global(type_)
        return f"{values}[{self.r.randrange(len(self.float_global_values(type_)))}]"

    def float_global_values(self, type_):
        suffix = self.SUFFIXES[type_]
        function = self.FLOAT_TYPES[type_][0]
        values = [f"0.0{suffix}", f"-0.0{suffix}", f"1.5{suffix}", f"-2.25{suffix}",
                  f"1.5{suffix}", f"7.0{suffix}"]
        if not self.finite:
            values += [f"__builtin_inf{function} ()", f"-__builtin_inf{function} ()",
                       f'__builtin_nan{function} ("")']
        return values

    def float_global(self, type_):
        tag = "v" + self.TAGS[type_]
        declaration = f"static volatile {type_} {tag}[] = {{{', '.join(self.float_global_values(type_))}}};"
        if declaration not in self.globals:
            self.globals.append(declaration)
        return tag

    def float_statement(self, pairs, type_, tag, depth=0):
        kind = self.r.choice(["value", "branch", "ternary", "logic", "loop", "switch", "repeat",
                              "select", "bools", "helpers", "invariant", "nested"])
        k1, k2 = self.r.randint(1, 99), self.r.randint(1, 99)
        if kind == "nested" and depth < 2:
            # Comparisons below a dominating one of the same operands.
            x, y = self.r.choice(pairs)
            inner = [(x, y)] + pairs
            then = [s for _ in range(self.r.randint(1, 2))
                    for s in self.float_statement(inner, type_, tag, depth + 1)]
            other = self.float_statement(inner, type_, tag, depth + 1)
            return [f"if ({self.comparison(x, y)}) {{"] + ["  " + s for s in then] + \
                ["} else {"] + ["  " + s for s in other] + ["}"]
        if kind == "nested":
            kind = "value"
        if kind == "select":
            # A minimum or maximum, which LLVM may turn into minss/maxss.
            x, y = self.r.choice(pairs)
            rel = self.r.choice(self.RELATIONS[:4])
            arms = [x, y] if self.r.random() < 0.5 else [y, x]
            return [f"m = ({x} {rel} {y}) ? {arms[0]} : {arms[1]};",
                    f"r = r * 13 + {self.comparison('m', self.r.choice([x, y, 'c']))};"]
        if kind == "bools":
            return [f"c{self.r.randint(0, 1)} = {self.condition(pairs)};",
                    self.r.choice([f"r += c0 + c1 * 2;", f"if (c0 && !c1) r += {k1};",
                                   "r = r * 3 + (c0 == c1);", f"r += c0 ? {k1} : c1;"])]
        if kind == "helpers":
            x, y = self.r.choice(pairs)
            calls = [f"lt_{tag} ({x}, {y})", f"ge_{tag} ({x}, {y})", f"ne_{tag} ({x}, {y})",
                     f"lt_{tag} ({y}, {x})"]
            picked = [self.r.choice(calls) for _ in range(self.r.randint(2, 4))]
            return [f"r = r * 17 + {' * 2 + '.join(picked)};"]
        if kind == "invariant":
            # A comparison the loop does not change, in a loop that may not run.
            return [f"for (int i = 0; i < n; i++) {{",
                    f"  if ({self.condition(pairs)}) r += (unsigned) i; else r ^= {k1};", "}"]
        if kind == "value":
            return [f"r = r * 3 + {self.condition(pairs)};"]
        if kind == "branch":
            return [f"if ({self.condition(pairs)}) r += {k1}; else r ^= {k2};"]
        if kind == "ternary":
            return [f"r += {self.condition(pairs)} ? {k1} : {k2};"]
        if kind == "logic":
            return [f"if ({self.condition(pairs)} {self.r.choice(['&&', '||'])} "
                    f"{self.condition(pairs)}) r = r * 5 + {k1};"]
        if kind == "loop":
            x, y = self.r.choice(pairs)
            step = "1" if type_ != "float" else "1.0f"
            return ["{", f"  {type_} t = {x};", "  int i = 0;",
                    f"  while (i < 5 && {self.comparison('t', y)}) {{ t = t + {step}; i++; }}",
                    "  r = r * 7 + i;", "}"]
        if kind == "switch":
            c1, c2 = self.condition(pairs), self.condition(pairs)
            return [f"switch ({c1} + 2 * {c2}) {{",
                    f"case 0: r += {k1}; break;", f"case 1: r ^= {k2};",
                    f"case 2: r = r * 3 + 1; break;", "default: r -= 7;", "}"]
        # The same comparison twice, in two statements, then its negation.
        x, y = self.r.choice(pairs)
        rel = self.r.choice(self.RELATIONS)
        return [f"r += ({x} {rel} {y});", f"r = r * 11 + ({y} {self.COMMUTED[rel]} {x});",
                f"if (!({x} {rel} {y})) r += {k1};"]

    # ------------------------------------------------ _Bool, hardbool, enums
    def bool_section(self):
        self.features.add("bool")
        hardbool = self.r.random() < 0.5
        fixed = self.r.random() < 0.6
        name = self.name("bo")
        if hardbool:
            self.features.add("hardbool")
            self.add_global("typedef unsigned char __attribute__ ((hardbool (0x5a, 0xa5))) hb;")
        if fixed:
            self.features.add("fixed-enum")
            self.add_global("enum E : unsigned char { E0, E1, E7 = 7, E200 = 200 };")
            self.add_global("enum F : int { FM = -3, F5 = 5, F1000 = 1000 };")
        fields = ["_Bool b : 1;", "unsigned u : 5;", "int s : 7;"]
        if fixed:
            fields += ["enum E e : 8;", "enum F f;"]
        if hardbool:
            fields += ["hb x;"]
        self.add_global(f"struct BF{name} {{ {' '.join(fields)} }};")
        lines = [f"{self.attribute()} unsigned {name} (unsigned v, unsigned w)", "{",
                 f"  struct BF{name} s;", "  unsigned r = 0;", "  _Bool p = v & 4, q = w > v;",
                 "  s.b = v & 2;", "  s.u = v ^ w;", "  s.s = (int) (w % 64);"]
        if fixed:
            lines += ["  enum E e = (enum E) (v * 7);", "  s.e = (enum E) (w + 1);",
                      "  enum F f = (v & 1) ? FM : F1000;", "  s.f = (enum F) (int) (w % 2000);"]
        if hardbool:
            lines += ["  hb x = v > w;", "  s.x = !p;"]
        for _ in range(self.r.randint(3, 8)):
            lines.append("  " + self.bool_statement(fixed, hardbool))
        lines += ["  return r;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 3)):
            self.calls.append(f"mix ({name} ({self.integer_argument()}, {self.integer_argument()}));")

    def add_global(self, text):
        if text not in self.globals:
            self.globals.append(text)

    def bool_statement(self, fixed, hardbool):
        bools = ["p", "q", "s.b", "(v > w)", "!p"]
        ints = ["s.u", "s.s", "v", "w"]
        if fixed:
            bools += ["(e == E7)", "(s.e < E200)", "(f > F5)"]
            ints += ["e", "s.e", "f", "s.f"]
        if hardbool:
            bools += ["x", "s.x", "!x"]
        b = lambda: self.r.choice(bools)
        i = lambda: self.r.choice(ints)
        k = self.r.randint(1, 50)
        templates = [
            lambda: f"r = r * 3 + {b()} + {b()} * 2;",
            lambda: f"r += {b()} ? {i()} : {k};",
            lambda: f"if ({b()} && {i()} > {k}) r ^= {i()};",
            lambda: f"r += ({i()} == {i()}) + ({b()} != {b()});",
            lambda: f"p = {i()} - {k};",
            lambda: f"q = {b()} ^ {b()};",
            lambda: f"s.b = {i()};",
            lambda: f"s.u = {i()} + {b()};",
            lambda: f"r += {i()} * {b()};",
            lambda: f"switch ({i()} % 4) {{ case 0: r += {k}; break; case 1: r ^= 3; "
                    f"case 2: r = r * 3; break; default: r += {b()}; }}",
        ]
        if fixed:
            templates += [
                lambda: f"switch (e) {{ case E0: r += 1; break; case E7: r += 7; break; "
                        f"case E200: r += 2; break; default: r = r * 5 + e; }}",
                lambda: f"e = (enum E) ({i()} + {k});",
                lambda: f"s.e = {b()} ? E7 : E200;",
                lambda: f"f = (enum F) (int) ({i()} % 100);",
                lambda: f"r += (unsigned) (f < 0) + (unsigned) (e > E1) * 3;",
            ]
        if hardbool:
            templates += [
                lambda: f"{{ hb *px = {self.r.choice(['&x', '&s.x'])}; r += *px ? {k} : 1; "
                        f"*px = !*px; }}",
                lambda: f"x = {b()};",
                lambda: f"s.x = {i()} > {k};",
                lambda: f"r += x + s.x * 2;",
                lambda: f"if (x == s.x) r += {k}; else r ^= {k};",
                lambda: f"x = !s.x;",
            ]
        return self.r.choice(templates)()

    # ------------------------------------------------------------- _FloatN
    def floatn_section(self):
        self.features.add("floatn")
        name = self.name("fn")
        type_, suffix = self.r.choice([("_Float32", "f32"), ("_Float64", "f64"),
                                       ("_Float32x", "f32x"), ("_Float64x", "f64x")])
        consts = [f"1.5{suffix}", f"-0.0{suffix}", f"2.75{suffix}"]
        if not self.finite:
            consts += [f"__builtin_inf{suffix} ()", f'__builtin_nan{suffix} ("")',
                       f"__builtin_huge_val{suffix} ()", f"-__builtin_inf{suffix} ()"]
        leaves = ["x", "y"] + consts
        leaf = lambda: self.r.choice(leaves)
        terms = [
            lambda: f"__builtin_fabs{suffix} ({leaf()})",
            lambda: f"__builtin_copysign{suffix} ({leaf()}, {leaf()})",
            lambda: leaf(),
            lambda: f"({leaf()} + {leaf()})" if not self.finite else leaf(),
        ]
        # Correctly rounded library functions, which bcc folds for
        # constant arguments (#506) and calls for others.
        exact = ["fmax", "fmin", "fdim"]
        unary = ["sqrt", "floor", "ceil", "trunc", "round"]
        terms += [
            lambda: f"__builtin_{self.r.choice(exact)}{suffix} ({leaf()}, {leaf()})",
            lambda: f"__builtin_{self.r.choice(unary)}{suffix} ({leaf()})",
        ]
        self.link = ["-lm"]
        term = lambda: self.r.choice(terms)()
        lines = [f"{self.attribute()} unsigned {name} ({type_} x, {type_} y)", "{",
                 "  unsigned r = 0;"]
        for _ in range(self.r.randint(3, 7)):
            roll = self.r.random()
            if roll < 0.5:
                rel = self.r.choice(self.RELATIONS)
                lines.append(f"  r = r * 3 + ({term()} {rel} {term()});")
            elif roll < 0.7:
                lines.append(f"  r = r * 5 + (__builtin_signbit ({leaf()}) != 0);")
            elif roll < 0.85:
                macro = self.r.choice(["isnan", "isinf", "isfinite", "isnormal"])
                lines.append(f"  r = r * 7 + (__builtin_{macro} ({term()}) != 0);")
            else:
                lines.append(f"  if (__builtin_isgreater ({term()}, {term()})) r += 9; "
                             f"else r ^= 5;")
        lines += ["  return r;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 2)):
            self.calls.append(f"mix ({name} ({self.r.choice(consts)}, "
                              f"({type_}) vfn[{self.r.randrange(3 if self.finite else 5)}]));")
        values = "1.5, -0.0, 7.25" + ("" if self.finite else ", __builtin_inf (), __builtin_nan (\"\")")
        self.add_global(f"static volatile double vfn[] = {{{values}}};")

    # ----------------------------------------------------------- tail calls
    def tail_section(self):
        self.features.add("tail")
        self.add_global("struct S2 { long a; int b; };")
        self.add_global("struct S5 { long a, b, c, d, e; };")
        self.add_global(
            "NOINLINE static long tv (int n, ...)\n{\n  __builtin_va_list ap;\n"
            "  __builtin_va_start (ap, n);\n  long s = 0;\n"
            "  for (int i = 0; i < n; i++) s = s * 31 + __builtin_va_arg (ap, long);\n"
            "  __builtin_va_end (ap);\n  return s;\n}")
        self.add_global(
            "NOINLINE static long tp (long *p, int n)\n{\n  long s = 0;\n"
            "  for (int i = 0; i < n; i++) s = s * 7 + p[i];\n  return s;\n}")
        self.add_global(
            "NOINLINE static long trec (int n, long acc)\n{\n  if (n <= 0)\n    return acc;\n"
            "  return trec (n - 1, acc * 3 + n);\n}")
        chain = [self.name("tc") for _ in range(self.r.randint(2, 4))]
        signatures = {}
        for callee in chain:
            params = self.r.sample(
                ["long a", "int b", "double c", "struct S2 s", "struct S5 t", "long d",
                 "int e", "float f", "long g", "long k"], self.r.randint(1, 8))
            signatures[callee] = params
        # Return types whose extensions differ, so that a `return` of a
        # call converts its result (no sibling call) or keeps it (one).
        returns = {callee: self.r.choices(
            ["long", "int", "short", "unsigned short", "signed char", "unsigned char", "_Bool"],
            [4, 2, 1, 1, 1, 1, 1])[0] for callee in chain}
        # Define in reverse so each function is declared before its caller.
        for index in reversed(range(len(chain))):
            name = chain[index]
            params = signatures[name]
            fold = []
            for param in params:
                var = param.split()[-1]
                if param.startswith("struct S2"):
                    fold.append(f"{var}.a * 3 + {var}.b")
                elif param.startswith("struct S5"):
                    fold.append(f"{var}.a + {var}.c * 5 + {var}.e")
                elif param.startswith(("double", "float")):
                    fold.append(f"(long) ({var} * 4)")
                else:
                    fold.append(var)
            lines = [f"{self.attribute()} {returns[name]} {name} ({', '.join(params)})", "{",
                     f"  long acc = {' * 31 + '.join(fold)};"]
            if index + 1 < len(chain):
                callee = chain[index + 1]
                lines += self.tail_body(callee, signatures[callee], returns[callee])
            else:
                lines.append(self.r.choice([
                    "  return acc;", "  return trec ((int) (acc & 15), acc);",
                    "  return tv (3, acc, acc + 1, acc * 2);"]))
            lines.append("}")
            self.functions.append("\n".join(lines))
        args = self.tail_arguments(signatures[chain[0]], literal=True)
        self.calls.append(f"mix ((unsigned long long) {chain[0]} ({args}));")

    def tail_arguments(self, params, literal=False):
        args = []
        for param in params:
            small = self.r.randint(-50, 50) if literal else None
            value = f"{small}" if literal else f"((acc + {self.r.randint(0, 9)}) & 0xffffff)"
            if param.startswith("struct S2"):
                args.append(f"(struct S2) {{ {value}, 3 }}")
            elif param.startswith("struct S5"):
                args.append(f"(struct S5) {{ {value}, 2, 3, 4, 5 }}")
            elif param.startswith(("double", "float")):
                args.append(f"{self.r.randint(-8, 8)}.25" if literal else "1.25")
            elif param.startswith("int"):
                args.append(f"(int) {value}" if literal else f"(int) ({value} & 0xffff)")
            else:
                args.append(value)
        return ", ".join(args)

    def tail_body(self, callee, params, result):
        """Work, then a return of a call: direct, through a pointer, after an escape."""
        args = self.tail_arguments(params)
        kind = self.r.choice(["direct", "pointer", "escape", "vla", "variadic", "branch"])
        if kind == "pointer":
            types = ", ".join(" ".join(p.split()[:-1]) for p in params)
            return [f"  {result} (*volatile fp) ({types}) = {callee};",
                    f"  return fp ({args});"]
        if kind == "escape":
            return ["  long buf[3] = { acc, acc + 1, acc + 2 };",
                    "  acc += tp (buf, 3);", f"  return {callee} ({args});"]
        if kind == "vla":
            return ["  int m = (int) (acc & 3) + 1;", "  long v[m];",
                    "  for (int i = 0; i < m; i++) v[i] = acc + i;",
                    "  acc = tp (v, m);", f"  return {callee} ({args});"]
        if kind == "variadic":
            return ["  acc = acc & 0xffffff;",
                    f"  return tv (2, acc, (long) {callee} ({args}));"]
        if kind == "branch":
            return ["  acc &= 0xffffff;", "  if (acc & 1)",
                    f"    return {callee} ({args});", "  long w = acc;",
                    "  return tp (&w, 1);"]
        return ["  acc &= 0xffffff;", f"  return {callee} ({args});"]

    # --------------------------------------------------------- object sizes
    def object_size_section(self):
        self.features.add("objsize")
        self.add_global("struct OS { char a[10]; int b; char c[6]; short z; };")
        self.add_global("static char gos[40];")
        name = self.name("os")
        lines = [f"{self.attribute()} void {name} (int i, int n)", "{",
                 "  struct OS s; char buf[32]; char *m = malloc ((size_t) n);",
                 "  memset (&s, 0, sizeof s); memset (buf, 0, sizeof buf); memset (m, 0, (size_t) n);",
                 "  char *p; size_t whole, sub;"]
        for _ in range(self.r.randint(2, 5)):
            # Each case: the pointer, and the bytes left in the whole object
            # and in the closest subobject, with 0 <= i < 6 and 16 <= n.
            case = self.r.choice([
                ("buf + i", "32 - i", "32 - i"),
                ("&s.a[i]", "sizeof s - i", "10 - i"),
                # `z` follows `c`, so that GCC's rules for a trailing array
                # do not widen it.
                ("&s.c[i % 6]", "sizeof s - 16 - i % 6", "6 - i % 6"),
                ("(char *) &s + i", "sizeof s - i", "sizeof s - i"),
                ("m + i", "(size_t) n - i", "(size_t) n - i"),
                ("gos + 2 * i", "40 - 2 * i", "40 - 2 * i"),
                ("(i & 1 ? buf + 3 : buf + 5)", "(i & 1 ? 29 : 27)", "(i & 1 ? 29 : 27)"),
                ("(i & 1 ? s.c : s.a + 2)", "(i & 1 ? sizeof s - 16 : sizeof s - 2)",
                 "(i & 1 ? 6 : 8)"),
            ])
            pointer, whole, sub = case
            builtin = self.r.choice(["__builtin_object_size", "__builtin_dynamic_object_size",
                                     "osh"])
            if builtin == "osh":
                for mode in range(4):
                    self.add_global(
                        f"static inline __attribute__ ((always_inline)) size_t osh{mode} "
                        f"(char *p) {{ return __builtin_object_size (p, {mode}); }}")
            lines += [f"  p = {pointer}; whole = {whole}; sub = {sub};",
                      f"  p[0] = (char) (i + 1); h += (unsigned char) p[sub - 1];"]
            for mode in range(4):
                bound = "whole" if mode in (0, 2) else "sub"
                if mode < 2:
                    check = f"mix (r == (size_t) -1 || r >= {bound});"
                else:
                    # GCC's own fewest bytes can exceed what is left (its
                    # dynamic mode 3 of a `?:`, its mode 3 after a variable
                    # index), so only bcc's are checked.
                    check = f"unsound += r > {bound};"
                query = f"osh{mode} (p)" if builtin == "osh" else f"{builtin} (p, {mode})"
                lines.append(f"  {{ size_t r = {query}; {check} mixos (r); }}")
        lines += ["  free (m);", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 2)):
            self.calls.append(f"{name} ({self.r.randint(0, 5)}, {self.r.choice([16, 24, 40])});")

    # ------------------------------------------------------------------ C2y
    def c2y_section(self):
        self.features.add("c2y")
        name = self.name("cy")
        lines = [f"{self.attribute()} unsigned long {name} (int n, int m)", "{",
                 "  unsigned long r = 0;"]
        for _ in range(self.r.randint(2, 4)):
            lines += ["  " + s for s in self.c2y_statement()]
        lines += ["  return r;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 2)):
            self.calls.append(f"mix ((unsigned long long) {name} ({self.integer_argument()} % 100, "
                              f"{self.r.randint(0, 9)}));")

    def c2y_statement(self):
        k = self.r.randint(1, 6)
        kind = self.r.choice(["if-vla", "if-decl", "switch-decl", "named", "named-while"])
        if kind == "if-vla":
            return [f"if (int k = n % {k} + 1, v[k]; k > 1) {{",
                    "  for (int i = 0; i < k; i++) v[i] = i * m + n;",
                    "  r += (unsigned long) v[k - 1] + sizeof v;", "} else {", "  r -= (unsigned long) k;", "}"]
        if kind == "if-decl":
            return [f"if (int k = (n ^ m) & 7; k) r = r * 3 + (unsigned long) k; else r += {k};"]
        if kind == "switch-decl":
            return [f"switch (int q = (n + m) % {k + 2}, w[q + 1]; q) {{",
                    "case 0: r += 1; break;",
                    "case 1: w[1] = m; r += (unsigned long) w[1]; break;",
                    "default: w[q] = q; r = r * 5 + (unsigned long) w[q] + sizeof w;", "}"]
        if kind == "named":
            outer, inner = self.name("outer"), self.name("inner")
            return [f"{outer}: for (int i = 0; i < 6; i++) {{",
                    f"  {inner}: for (int j = 0; j < 6; j++) {{",
                    f"    if ((i * j + n) % 7 == {k}) continue {outer};",
                    f"    if (j > m % 5) break {inner};",
                    f"    if (i + j > 8) break {outer};",
                    "    r = r * 3 + (unsigned long) (i * 5 + j);", "  }", "  r += 100;", "}"]
        loop = self.name("loop")
        return [f"{loop}: while (r < 1000) {{", "  r += (unsigned long) (n % 13 + 1);",
                "  for (int j = 0; j < 4; j++) {",
                f"    if (j == m % 4) continue {loop};", f"    if (r > 500) break {loop};",
                "    r += (unsigned long) j;", "  }", "}"]

    # -------------------------------------------------------------- integers
    def integer_argument(self):
        if self.r.random() < 0.5:
            return f"{self.r.choice([0, 1, 2, 3, 7, 31, 32, 255, 1000, 65535])}u"
        self.add_global("static volatile unsigned vu[] = {0u, 1u, 5u, 31u, 32u, 200u, "
                        "4096u, 0x80000000u, 0xffffffffu, 12345u};")
        return f"vu[{self.r.randrange(10)}]"

    def integer_section(self):
        self.features.add("integer")
        self.add_global("static inline unsigned rotl (unsigned x, unsigned k)\n{\n  k &= 31;\n"
                        "  return (x << k) | (x >> ((32 - k) & 31));\n}")
        self.add_global("static inline int clamp (int x, int lo, int hi)\n{\n"
                        "  return x < lo ? lo : x > hi ? hi : x;\n}")
        name = self.name("in")
        lines = [f"{self.attribute()} unsigned {name} (unsigned x, unsigned y)", "{",
                 "  unsigned r = x ^ 0x9e3779b9u;", "  int s = (int) (y & 0xffff) - 30000;"]
        for _ in range(self.r.randint(3, 8)):
            lines += ["  " + t for t in self.integer_statement()]
        lines += ["  return r + (unsigned) s;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 3)):
            self.calls.append(f"mix ({name} ({self.integer_argument()}, {self.integer_argument()}));")

    def integer_expression(self, depth=0):
        leaves = ["x", "y", "r", "(unsigned) s", f"{self.r.randint(0, 300)}u"]
        if depth > 2 or self.r.random() < 0.3:
            return self.r.choice(leaves)
        a = self.integer_expression(depth + 1)
        b = self.integer_expression(depth + 1)
        return self.r.choice([
            f"({a} + {b})", f"({a} - {b})", f"({a} * {b})", f"({a} ^ {b})", f"({a} & {b})",
            f"({a} | {b})", f"(~{a})", f"({a} << ({b} & 31))", f"({a} >> ({b} & 31))",
            f"({a} / ({b} | 1))", f"({a} % ({b} | 1))", f"rotl ({a}, {b})",
            f"(unsigned) __builtin_popcount ({a})", f"(unsigned) __builtin_clz ({a} | 1)",
            f"(unsigned) __builtin_ctz ({a} | 1)", f"__builtin_bswap32 ({a})",
            f"(({a} & 0xf0) >> 4)", f"({a} < {b})", f"({a} == {b} ? {a} : {b})",
            f"(unsigned) clamp ((int) ({a} & 0xfff), 10, 300)",
        ])

    def integer_statement(self):
        kind = self.r.choice(["assign", "assign", "signed", "if", "loop", "switch"])
        e = self.integer_expression
        if kind == "assign":
            return [f"r = {e()};"]
        if kind == "signed":
            return [self.r.choice([
                f"s = s / (int) (({e()} & 0xff) | 1);", f"s = s >> ({e()} & 15);",
                f"s = (s & 0xffff) - (int) ({e()} & 0x7fff);",
                f"r += (unsigned) (s < 0) * 3 + (unsigned) (s > -5);",
                f"s = s / {self.r.choice([2, 4, 8, 16])} + s % {self.r.choice([2, 4, 8])};",
                f"if (s >= 0) r += (unsigned) (s / 4) + (unsigned) (s % 8);",
                f"r += ({e()} >= 10u && {e()} <= 20u) + ((int) {e()} >= 0 && (int) r < 100);"])]
        if kind == "if":
            k = self.r.randint(0, 40)
            return [f"if (r < {k}u) r = r / 4 + {e()};", f"else if ((r & 7) == 3) r ^= {e()};"]
        if kind == "loop":
            return [f"for (unsigned i = 0; i < (({e()}) & 7); i++)",
                    f"  r = r * 33 + (i ^ {e()});"]
        return [f"switch ({e()} & 3) {{ case 0: r += 5; break; case 1: r = rotl (r, 7); "
                f"case 2: r ^= 0x55u; break; default: s += 3; }}"]


def generate(seed):
    """The program of `seed`; the same seed always gives the same program."""
    return Generator(seed).program()


# --------------------------------------------------------------------- runner
def run(command, timeout=60, cwd=None):
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=timeout,
                                cwd=cwd, errors="replace")
        return result.returncode, result.stdout, result.stderr
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def crashed(status, stderr):
    if status == "timeout":
        return True
    if isinstance(status, int) and status < 0:
        return True
    return any(marker in stderr for marker in CRASH_MARKERS)


def checksum_lines(stdout, keep_objsize):
    lines = [l for l in stdout.splitlines() if not l.startswith("flags ")]
    return "\n".join(l for l in lines if keep_objsize or not l.startswith("objsize "))


def flags_line(stdout):
    return next((l for l in stdout.splitlines() if l.startswith("flags ")), None)


class Runner:
    def __init__(self, bcc, output, arms, gcc, gcc14, passes, emit_ir, save_ir=None):
        self.bcc = bcc
        self.output = Path(output)
        self.arms = arms
        self.gcc = gcc
        self.gcc14 = gcc14
        self.passes = passes
        self.emit_ir = emit_ir
        self.save_ir = save_ir

    def compile_and_run(self, directory, tag, source, options, interpret):
        if interpret:
            status, stdout, stderr = run([self.bcc, str(source)] + options, timeout=120)
            return status, stdout, stderr, "run"
        exe = directory / f"{tag}.exe"
        status, stdout, stderr = run([self.bcc, str(source), "-o", str(exe)] + options,
                                     timeout=180)
        if status != 0:
            return status, stdout, stderr, "compile"
        status, stdout, run_err = run([str(exe)], timeout=60)
        exe.unlink(missing_ok=True)
        return status, stdout, stderr + run_err, "run"

    def gcc_arm(self, directory, tag, source, program, level, gcc14, extra=()):
        exe = directory / f"{tag}.exe"
        options = program.gcc_options() + [level, "-w", "-fno-builtin-printf"] + list(extra)
        if gcc14:
            asm = directory / f"{tag}.s"
            compile_options = [o for o in options if o != "-lm"]
            status, _, stderr = run([self.gcc14, str(source), "-S", "-o", str(asm)]
                                    + compile_options)
            if status != 0:
                return status, "", stderr, "compile"
            status, _, stderr = run([self.gcc, str(asm), "-o", str(exe)]
                                    + [o for o in options if o == "-lm"])
            asm.unlink(missing_ok=True)
        else:
            status, _, stderr = run([self.gcc, str(source), "-o", str(exe)] + options)
        if status != 0:
            return status, "", stderr, "compile"
        status, stdout, run_err = run([str(exe)], timeout=60)
        exe.unlink(missing_ok=True)
        return status, stdout, run_err, "run"

    def one(self, seed):
        program = generate(seed)
        directory = self.output / f"s{seed}"
        directory.mkdir(parents=True, exist_ok=True)
        source = directory / "p.c"
        source.write_text(program.source)
        record = {"seed": seed, "features": sorted(program.features), "arms": {},
                  "findings": [], "skipped": []}
        references = {}
        for identity in program.identities():
            base = IDENTITIES[identity] + program.bcc_options()
            ref = self.compile_and_run(directory, f"{identity}-ref", source,
                                       base + REFERENCE, True)
            status, stdout, stderr, stage = ref
            if crashed(status, stderr):
                record["findings"].append({"identity": identity, "arm": "ref", "kind": "crash",
                                           "status": str(status), "stderr": stderr[-2000:]})
                continue
            if "checksum" not in stdout or "interpreter stopped" in stderr:
                record["skipped"].append({"identity": identity, "status": str(status),
                                          "stderr": stderr[-600:]})
                continue
            if any(l.startswith("objsize ") and not l.endswith(" 0") for l in stdout.splitlines()):
                record["findings"].append({"identity": identity, "arm": "ref",
                                           "kind": "objsize-unsound", "status": str(status),
                                           "stdout": stdout[-400:], "expected": "",
                                           "stderr": ""})
            references[identity] = (status, stdout)
            record["arms"][f"{identity}-ref"] = [str(status), stdout]
            arms = dict((a, ARMS[a]) for a in self.arms)
            if self.passes:
                for index, passes in enumerate(self.passes):
                    arms[f"P{index}"] = ["--interpret", f"--passes={passes}"]
            raised = {}
            for arm, flags in arms.items():
                interpret = "--interpret" in flags
                extra = ["-DSWEEP_FLAGS"] if "flags" in program.features and not interpret else []
                got = self.compile_and_run(directory, f"{identity}-{arm}", source,
                                           base + flags + extra, interpret)
                self.compare(record, identity, arm, ref, got, keep_objsize=True)
                if extra and got[3] == "run":
                    raised[arm] = flags_line(got[1])
            record.setdefault("raised", {})[identity] = raised
            if len(set(raised.values())) > 1:
                record["findings"].append({"identity": identity, "arm": "flags",
                                           "kind": "flags", "status": "",
                                           "stdout": json.dumps(raised), "expected": "",
                                           "stderr": ""})
            if self.emit_ir:
                status, ir, stderr = run([self.bcc, str(source), "--emit=ir", "--opt=bcc"] + base,
                                         timeout=120)
                if self.save_ir and status == 0:
                    (Path(self.save_ir) / f"s{seed}-{identity}.ir").write_text(ir)
                if status != 0 or crashed(status, stderr):
                    record["findings"].append({"identity": identity, "arm": "emit-ir",
                                               "kind": "crash", "status": str(status),
                                               "stderr": stderr[-2000:]})
        reference = references.get("gcc")
        if reference and self.gcc:
            compilers = []
            if not program.features & GCC13_LACKS:
                compilers.append(("gcc13", False))
            if self.gcc14 and not program.features & GCC14_LACKS:
                compilers.append(("gcc14", True))
            for compiler, is14 in compilers:
                for level in ("-O0", "-O2"):
                    got = self.gcc_arm(directory, f"{compiler}{level}", source, program, level,
                                       is14)
                    self.compare(record, "gcc", f"{compiler}{level}",
                                 (reference[0], reference[1], "", "run"), got,
                                 keep_objsize=False, external=True)
            # Unoptimized, GCC runs every comparison as written, as bcc's
            # GCC identity does: `<` raises invalid for a NaN, `==` does not.
            # GCC still folds a condition that a NaN constant decides
            # (`(NaN >= b) && !(NaN != b)` is 0 at -O0, its comparison
            # gone), where bcc keeps an observable environment's, so only
            # programs whose NaNs all come from volatile objects compare.
            native = record.get("raised", {}).get("gcc", {}).get("B0")
            constant_nan = any("__builtin_nan" in line and "volatile" not in line
                               for line in program.source.splitlines())
            if native and not constant_nan and compilers and compilers[0][0] == "gcc13":
                got = self.gcc_arm(directory, "gcc13-flags", source, program, "-O0", False,
                                   ["-DSWEEP_FLAGS"])
                if got[3] == "run" and flags_line(got[1]) != native:
                    record["findings"].append({"identity": "gcc", "arm": "gcc13-O0-flags",
                                               "kind": "flags", "status": str(got[0]),
                                               "stdout": f"{flags_line(got[1])} vs B0 {native}",
                                               "expected": "", "stderr": ""})
        if not record["findings"]:
            source.unlink()
            directory.rmdir()
        return record

    def compare(self, record, identity, arm, ref, got, keep_objsize, external=False):
        status, stdout, stderr, stage = got
        record["arms"][f"{identity}-{arm}"] = [str(status), stdout[-200:]]
        if not external and crashed(status, stderr):
            kind = "crash"
        elif stage == "compile":
            kind = "external-compile" if external else "compile"
        elif (str(status), checksum_lines(stdout, keep_objsize)) != \
                (str(ref[0]), checksum_lines(ref[1], keep_objsize)):
            same = checksum_lines(stdout, False) == checksum_lines(ref[1], False)
            kind = "objsize-exact" if same and str(status) == str(ref[0]) else "mismatch"
        else:
            return
        record["findings"].append({"identity": identity, "arm": arm, "kind": kind,
                                   "status": str(status), "stdout": stdout[-400:],
                                   "expected": ref[1][-400:], "stderr": stderr[-2000:]})


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bcc", help="the bcc-rust binary")
    parser.add_argument("--output", help="directory for failing programs and results.jsonl")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--count", type=int, default=100)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--arms", default=",".join(ARMS),
                        help="comma-separated subset of " + ",".join(ARMS))
    parser.add_argument("--passes", action="append", default=[],
                        help="add an interpreter arm with this --passes list (repeatable)")
    parser.add_argument("--gcc", default=shutil.which("gcc"), help="system gcc ('' to skip)")
    parser.add_argument("--gcc14", default="", help="GCC 14 driver that accepts -S")
    parser.add_argument("--emit-ir", action="store_true",
                        help="also check that --emit=ir --opt=bcc succeeds")
    parser.add_argument("--save-ir", metavar="DIR",
                        help="with --emit-ir, write each program's optimized IR to DIR")
    parser.add_argument("--print", type=int, metavar="SEED",
                        help="print the program of SEED and exit")
    args = parser.parse_args()
    if args.print is not None:
        program = generate(args.print)
        sys.stdout.write(program.source)
        print(f"/* features: {' '.join(sorted(program.features))}; "
              f"bcc options: {' '.join(program.bcc_options())} */")
        return 0
    if not args.bcc or not args.output:
        parser.error("--bcc and --output are required unless --print is given")
    arms = [a for a in args.arms.split(",") if a]
    unknown = [a for a in arms if a not in ARMS]
    if unknown:
        parser.error(f"unknown arms {unknown}")
    output = Path(args.output)
    output.mkdir(parents=True, exist_ok=True)
    if args.save_ir:
        Path(args.save_ir).mkdir(parents=True, exist_ok=True)
    runner = Runner(os.path.abspath(args.bcc), output, arms, args.gcc, args.gcc14, args.passes,
                    args.emit_ir, args.save_ir)
    counts = Counter()
    seeds = range(args.seed, args.seed + args.count)
    with open(output / "results.jsonl", "a") as log, ThreadPoolExecutor(args.jobs) as pool:
        for record in pool.map(runner.one, seeds):
            counts["programs"] += 1
            counts["skipped"] += len(record["skipped"])
            for arm in record["arms"]:
                counts["arm " + arm] += 1
            for finding in record["findings"]:
                counts[f"finding {finding['kind']}"] += 1
                print(f"seed {record['seed']}: {finding['identity']} {finding['arm']} "
                      f"{finding['kind']} (status {finding['status']})", flush=True)
            if record["findings"] or record["skipped"]:
                log.write(json.dumps(record) + "\n")
                log.flush()
    for key in sorted(counts):
        print(f"{key}: {counts[key]}")
    return 1 if any(k.startswith("finding") for k in counts) else 0


if __name__ == "__main__":
    sys.exit(main())
