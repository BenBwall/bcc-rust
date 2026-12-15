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

With `--shapes r2` the generator writes the second round's programs
instead (the `ShapeGenerator` sections): structures and unions by value,
in variadic calls and with bit-fields, packed and over-aligned layouts and
designated initializers; complex, `_BitInt`, `__int128`, decimal floating,
GNU vector and atomic values; `setjmp`, computed `goto`, case ranges,
deep, mutual (`musttail`) and nested-function recursion, statement
expressions, `_Generic` and variable length arrays; exact conversions
between the integer and floating types; and structures taken apart and
put together and loop nests for the optimizer. Those programs run under the
default (Clang) identity first, compare the two identities' references
with each other and with Clang (`--clang`) besides GCC; `--matrix-every`
adds each LLVM level with and without `--opt=bcc`, and `--wasm` the
WebAssembly back end under Node. Where the interpreter refuses a program
by name, LLVM at O0 is the reference and the refusal is counted.

With `--shapes r3` it composes the features the earlier rounds and the
feature generators test alone (`ComposeGenerator`): floating code in
`FENV_ACCESS` blocks and `FENV_ROUND` scopes with `fesetround` and the
flags, cleanup scopes under `-fexceptions` unwound by
`_Unwind_ForcedUnwind` to a guard, calls in tail position (`musttail`
under Clang), object sizes of allocations, `alloc_size` results, VLAs and
members, atomic scalars, packed members and complex values, and the
second round's sections, nested inside one another through cleanup
scopes, rounding scopes, `static inline` functions, loops with named
`break` and `continue`, and tail calls. The rounded results and flags (the
`fenv` line) and the object sizes (`objsize` lines, checked against the
bytes left) are compared among bcc's arms under one identity only; the
GCC identity, which ignores `FENV_ACCESS` as GCC does, gets
`-frounding-math`. The native back end refuses a program with landing
pads by name; such refusals are counted.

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
    # The native back end's direct object writer (`--arms` adds them).
    "B2": ["--backend=native", "--native-object"],
    "B3": ["--opt=bcc", "--backend=native", "--native-object"],
}
DEFAULT_ARMS = ["I1", "A0", "A1", "A2", "A3", "B0", "B1"]
REFERENCE = ["--interpret"]
# The options matrix, on every --matrix-every'th program: each LLVM
# pipeline level bcc exposes, with and without bcc's optimizer.
MATRIX = {f"L{level}{'b' if bcc else ''}": (["--opt=bcc"] if bcc else []) + [f"--llvm-opt={level}"]
          for level in ("O1", "O3", "Os", "Oz", "Og") for bcc in (False, True)}
# The WebAssembly back end, run under Node's WASI (scripts/wasm/run.mjs).
WASM_ARMS = {"W0": ["--target=wasm32-wasip1"], "W1": ["--target=wasm32-wasip1", "--opt=bcc"]}
IDENTITIES = {"gcc": ["--compiler-identity=gcc"], "clang": []}
# Features a compiler or identity lacks, by name.
GCC13_LACKS = {"hardbool", "c2y"}
GCC14_LACKS = {"c2y"}
CLANG_IDENTITY_LACKS = {"hardbool", "floatn"}
# Compile errors that refuse a program by name: counted, not findings.
REFUSALS = ("does not support", "does not emit landing pads", "not yet supported by",
            "-fnon-call-exceptions needs")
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
        self.round = 1
        # Libraries only the reference compilers link.
        self.external_link = []

    def bcc_options(self):
        if self.round >= 2:
            return self.options
        std = ["-std=gnu2y"] if self.features & {"c2y", "fixed-enum"} else []
        return std + self.options

    def identity_options(self, identity):
        """bcc's options under `identity`: the GCC identity ignores `FENV_ACCESS`,
        as GCC does, so a third-round program that changes the mode makes the
        environment accessible with `-frounding-math` there."""
        extra = ["-frounding-math"] if self.round == 3 and identity == "gcc" \
            and "fenv" in self.features else []
        # GCC's -fnon-call-exceptions, which Clang's driver ignores; programs
        # it refuses by name are counted.
        if self.round == 3 and identity == "gcc" and "non-call" in self.features:
            extra.append("-fnon-call-exceptions")
        return self.bcc_options() + extra

    def gcc_options(self):
        if self.round >= 2:
            return [o.replace("gnu23", "gnu2x") for o in self.options]
        std = ["-std=gnu2x"] if "fixed-enum" in self.features else []
        return std + self.options

    def identities(self):
        if self.round == 3:
            return ["clang", "gcc"]
        lacks = R2_CLANG_IDENTITY_LACKS if self.round == 2 else CLANG_IDENTITY_LACKS
        # The default identity first: it is what users get.
        return [i for i in ("clang", "gcc") if i == "gcc" or not self.features & lacks]

    def external_compilers(self, gcc14, clang):
        """(name, kind) of the reference compilers that have every feature used."""
        if self.round == 3:
            lacks = {"gcc13": R3_GCC13_LACKS, "gcc14": R3_GCC14_LACKS, "clang": R3_CLANG_LACKS}
        else:
            lacks = {"gcc13": R2_GCC13_LACKS if self.round == 2 else GCC13_LACKS,
                     "gcc14": R2_GCC14_LACKS if self.round == 2 else GCC14_LACKS,
                     "clang": R2_CLANG_LACKS if self.round == 2 else CLANG_IDENTITY_LACKS}
        names = ["gcc13"] + (["gcc14"] if gcc14 else []) + (["clang"] if clang else [])
        return [n for n in names if not self.features & lacks[n]]

    def wasm(self):
        """None, "self" (the two wasm arms compare with each other) or "ref"."""
        if self.round != 2 or self.features & R2_WASM_LACKS:
            return None
        if any(o.startswith("-fstack-protector") for o in self.options):
            return None  # refused by name: bcc guards frames only on Linux targets
        return "self" if self.features & R2_WASM_DIFFERS else "ref"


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


# ===================================================================== round 2
# The second round's shapes: aggregates and the calling convention, the
# scalar kinds the first round skipped, control flow and exact conversions.
# Each section is a method of `ShapeGenerator` that adds functions, globals
# and calls in `main`, as the first round's do; `--shapes` picks the round.
# Integer and vector expressions are generated with their values: every
# input is a volatile object whose value the generator chose, so it
# evaluates each operation as C does and rewrites one whose result a signed
# type cannot hold (undefined) into the unsigned type, and one whose divisor
# is zero or whose shift count is out of range into a defined one.

PRELUDE2 = r"""
typedef __SIZE_TYPE__ size_t;
int printf (const char *, ...);
void *malloc (size_t);
void free (void *);
void *memset (void *, int, size_t);
void *memcpy (void *, const void *, size_t);
#define NOINLINE __attribute__ ((noinline))
static unsigned long long h = 1469598103934665603ULL;
static void mix (unsigned long long v) { h = (h ^ v) * 1099511628211ULL; }
static void mixf (float x) { unsigned u; memcpy (&u, &x, sizeof u); mix (u); }
static void mixd (double x) { unsigned long long u; memcpy (&u, &x, sizeof u); mix (u); }
static void mixq (unsigned __int128 v) { mix ((unsigned long long) v); mix ((unsigned long long) (v >> 64)); }
"""
# x86's long double: the 80-bit value without its padding.
MIXLD = ("static void mixld (long double x) { unsigned long long u = 0; unsigned short e = 0; "
         "memcpy (&u, &x, 8); memcpy (&e, (char *) &x + 8, 2); mix (u); mix (e); }")
MIXF128 = ("static void mixf128 (__float128 x) { unsigned long long u[2]; memcpy (u, &x, 16); "
           "mix (u[0]); mix (u[1]); }")

# Features each compiler or identity lacks. A program with "x86" uses a
# value whose bits differ on wasm32 (long double, __float128, `long`), and
# one with "nowasm" something the WebAssembly back end refuses.
R2_GCC13_LACKS = {"bitint", "c23"}
R2_GCC14_LACKS = set()
R2_CLANG_LACKS = {"decimal"}
R2_CLANG_IDENTITY_LACKS = {"decimal"}
# What the WebAssembly back end refuses, and what makes its output differ.
# Complex multiplication and division did not link there (fixed on this
# branch; the sweep's binary is main's).
R2_WASM_LACKS = {"setjmp", "decimal", "float128", "recursion", "complex"}
R2_WASM_DIFFERS = {"x87", "lp64"}


class IntType:
    """A C integer type: its spelling, width, signedness and kind (std, ext, bitint)."""

    def __init__(self, name, bits, signed, kind):
        self.name, self.bits, self.signed, self.kind = name, bits, signed, kind

    def __repr__(self):
        return self.name

    def __eq__(self, other):
        return isinstance(other, IntType) and self.name == other.name

    def __hash__(self):
        return hash(self.name)

    @property
    def lo(self):
        return -(1 << (self.bits - 1)) if self.signed else 0

    @property
    def hi(self):
        return (1 << (self.bits - (1 if self.signed else 0))) - 1

    def fits(self, value):
        return self.lo <= value <= self.hi

    def wrap(self, value):
        """The value converted to this type (modulo, as GCC and Clang define it)."""
        if self.name == "_Bool":
            return int(value != 0)
        value &= (1 << self.bits) - 1
        if self.signed and value >> (self.bits - 1):
            value -= 1 << self.bits
        return value

    def rank(self):
        # C23 6.3.1.1: by width; a standard type outranks a _BitInt of its width.
        return (self.bits, {"std": 2, "ext": 1, "bitint": 0}[self.kind])

    def unsigned(self):
        if not self.signed:
            return self
        if self.kind == "bitint":
            return bitint(self.bits, False)
        return STD_UNSIGNED[self.name]


def bitint(bits, signed):
    return IntType(f"{'' if signed else 'unsigned '}_BitInt({bits})", bits, signed, "bitint")


BOOL = IntType("_Bool", 1, False, "std")
SCHAR = IntType("signed char", 8, True, "std")
UCHAR = IntType("unsigned char", 8, False, "std")
SHORT = IntType("short", 16, True, "std")
USHORT = IntType("unsigned short", 16, False, "std")
INT = IntType("int", 32, True, "std")
UINT = IntType("unsigned", 32, False, "std")
LLONG = IntType("long long", 64, True, "std")
ULLONG = IntType("unsigned long long", 64, False, "std")
I128 = IntType("__int128", 128, True, "ext")
U128 = IntType("unsigned __int128", 128, False, "ext")
STD_UNSIGNED = {"signed char": UCHAR, "short": USHORT, "int": UINT, "long long": ULLONG,
                "__int128": U128}
STD_INTS = [SCHAR, UCHAR, SHORT, USHORT, INT, UINT, LLONG, ULLONG]


def promote(t):
    """C 6.3.1.1p2: narrower standard types become int; _BitInt does not promote."""
    return INT if t.kind == "std" and t.bits < 32 else t


def common(a, b):
    """C 6.3.1.8's usual arithmetic conversions of two promoted integer types."""
    if a == b:
        return a
    if a.signed == b.signed:
        return a if a.rank() >= b.rank() else b
    u, s = (a, b) if not a.signed else (b, a)
    if u.rank() >= s.rank():
        return u
    if s.bits > u.bits:
        return s
    return s.unsigned()


def c_div(a, b):
    """C's division, which truncates towards zero."""
    q = abs(a) // abs(b)
    return q if (a >= 0) == (b >= 0) else -q


def int_literal(t, value):
    """A constant of type `t` with `value`, spelled without depending on the target."""
    if t.kind == "bitint":
        if t.signed:
            # -2^127 written as -(2^127)wb needs _BitInt(129), more than
            # BITINT_MAXWIDTH on wasm32 (128); one less does not.
            return f"(({t.name}) {value}wb)" if value >= 0 else f"(({t.name}) (-{-value - 1}wb - 1))"
        return f"(({t.name}) {value}uwb)"
    if t.bits > 64:
        u = value & ((1 << 128) - 1)
        return (f"(({t.name}) (((unsigned __int128) {u >> 64:#x}ULL << 64) | "
                f"{u & ((1 << 64) - 1):#x}ULL))")
    if value < 0:
        return f"(({t.name}) ({value + 1}LL - 1))" if t.bits == 64 else f"(({t.name}) {value})"
    return f"(({t.name}) {value:#x}ULL)" if t.bits == 64 else f"(({t.name}) {value})"


class IntExprs:
    """Typed integer expressions whose values the generator knows."""

    def __init__(self, gen, variables):
        self.gen = gen
        self.r = gen.r
        self.vars = variables  # name -> (type, value)

    def leaf(self, types):
        roll = self.r.random()
        if roll < 0.75 and self.vars:
            name = self.r.choice(sorted(self.vars))
            t, v = self.vars[name]
            return name, t, v
        t = self.r.choice(types)
        value = self.gen.interesting(t)
        return int_literal(t, value), t, value

    def expr(self, types, depth=0):
        if depth >= 3 or self.r.random() < 0.3:
            return self.leaf(types)
        roll = self.r.random()
        if roll < 0.12:
            text, t, v = self.expr(types, depth + 1)
            target = self.r.choice(types + [BOOL])
            return f"(({target.name}) {text})", target, target.wrap(v)
        if roll < 0.2:
            text, t, v = self.expr(types, depth + 1)
            return self.unary(self.r.choice(["-", "~", "!"]), text, t, v)
        if roll < 0.27:
            c = self.expr(types, depth + 1)
            a = self.expr(types, depth + 1)
            b = self.expr(types, depth + 1)
            return self.ternary(c, a, b)
        op = self.r.choice(["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "<", "<=", "==",
                            "!=", ">", ">=", "+", "*", "-", "^"])
        return self.binary(op, self.expr(types, depth + 1), self.expr(types, depth + 1))

    def unary(self, op, text, t, v):
        p = promote(t)
        v = p.wrap(v)
        if op == "!":
            return f"(!{text})", INT, int(v == 0)
        if op == "~":
            return f"(~{text})", p, p.wrap(~v)
        if p.fits(-v):
            return f"(-{text})", p, -v
        u = p.unsigned()
        return f"(-({u.name}) {text})", u, u.wrap(-v)

    def balance(self, a, b):
        """Cast `b` to `a`'s type where C23 leaves their common type unclear."""
        (ta, va), (tb, vb) = (promote(a[1]), a[2]), (promote(b[1]), b[2])
        if ta.bits == tb.bits and {ta.kind, tb.kind} == {"ext", "bitint"}:
            return (f"(({ta.name}) {b[0]})", ta, ta.wrap(vb))
        return b

    def ternary(self, c, a, b):
        b = self.balance(a, b)
        t = common(promote(a[1]), promote(b[1]))
        value = t.wrap(a[2]) if c[2] else t.wrap(b[2])
        return f"({c[0]} ? {a[0]} : {b[0]})", t, value

    def binary(self, op, a, b):
        b = self.balance(a, b)
        if op in ("<<", ">>"):
            return self.shift(op, a, b)
        ta, tb = promote(a[1]), promote(b[1])
        t = common(ta, tb)
        x, y = t.wrap(a[2]), t.wrap(b[2])
        if op in ("/", "%") and y == 0:
            one = ("1", INT, 1)
            b = self.binary("|", b, one)
            return self.binary(op, a, b)
        exact = {"+": lambda: x + y, "-": lambda: x - y, "*": lambda: x * y,
                 "/": lambda: c_div(x, y), "%": lambda: x - y * c_div(x, y),
                 "&": lambda: x & y, "|": lambda: x | y, "^": lambda: x ^ y,
                 "<": lambda: int(x < y), "<=": lambda: int(x <= y), "==": lambda: int(x == y),
                 "!=": lambda: int(x != y), ">": lambda: int(x > y),
                 ">=": lambda: int(x >= y)}[op]()
        if op in ("<", "<=", "==", "!=", ">", ">="):
            return f"({a[0]} {op} {b[0]})", INT, exact
        if t.fits(exact):
            return f"({a[0]} {op} {b[0]})", t, exact
        # A signed result out of range is undefined: compute it unsigned.
        u = t.unsigned()
        ux, uy = u.wrap(x), u.wrap(y)
        value = {"+": ux + uy, "-": ux - uy, "*": ux * uy,
                 "/": ux // uy if uy else 0, "%": ux % uy if uy else 0}[op]
        return f"(({u.name}) {a[0]} {op} ({u.name}) {b[0]})", u, u.wrap(value)

    def shift(self, op, a, b):
        t = promote(a[1])
        x = t.wrap(a[2])
        count = self.r.randrange(t.bits)
        if self.r.random() < 0.5:
            self.gen.need_counts()
            amount = f"vsh[{count}]"
        else:
            amount = str(count)
        if op == ">>":
            return f"({a[0]} >> {amount})", t, x >> count
        if t.signed and (x < 0 or not t.fits(x << count)):
            u = t.unsigned()
            return f"(({u.name}) {a[0]} << {amount})", u, u.wrap(x << count)
        return f"({a[0]} << {amount})", t, t.wrap(x << count)


class ShapeGenerator(Generator):
    """The second round's program shapes, in the same program frame."""

    SECTIONS = ["aggregate", "union", "bitfield", "initializer", "complex", "wideint", "decimal",
                "vector", "atomic", "setjmp", "goto_switch", "recursion", "misc", "conversion",
                "memory", "loops"]
    WEIGHTS = [4, 3, 3, 3, 3, 4, 1, 3, 2, 2, 3, 2, 3, 3, 4, 4]

    def __init__(self, seed, only=None):
        super().__init__(seed)
        # The floating mode of the first round's comparisons does not apply;
        # code generation options come from the options matrix instead.
        self.r = random.Random(seed * 7919 + 17)
        self.mode = "default"
        self.finite = False
        self.options = self.r.choices(
            # bcc does not accept -fno-strict-aliasing.
            [[], ["-fstack-protector-strong"], ["-fPIC"], ["-fpie"],
             ["-fno-optimize-sibling-calls"], ["-fwrapv"], ["-g"], ["-fwrapv", "-g"],
             ["-g", "-fPIC"]],
            [10, 2, 1, 1, 1, 2, 1, 1, 1])[0]
        self.includes = []
        self.only = only
        self.inputs = None
        self.counts_added = False
        self.std = None

    def include(self, header):
        if header not in self.includes:
            self.includes.append(header)

    def program(self):
        names = self.SECTIONS if not self.only else self.only
        weights = [self.WEIGHTS[self.SECTIONS.index(n)] for n in names]
        for _ in range(self.r.randint(2, 4)):
            getattr(self, self.r.choices(names, weights)[0] + "_section")()
        body = [f"#include <{h}>" for h in self.includes] + [PRELUDE2] + self.globals \
            + self.functions
        body.append("int main (void)\n{")
        body += ["  " + c for c in self.calls]
        body.append('  printf ("checksum %llx\\n", h);')
        body.append("  return (int) (h % 97);\n}")
        options = list(self.options) + (["-std=gnu23"] if "c23" in self.features else [])
        program = Program(self.seed, "\n".join(body) + "\n", self.features, options)
        program.round = 2
        return program

    # ------------------------------------------------------------- helpers
    def need(self, *features):
        self.features.update(features)

    def need_ld(self):
        self.need("x87")
        self.add_global(MIXLD)

    def need_counts(self):
        if not self.counts_added:
            self.counts_added = True
            values = ", ".join(str(i) for i in range(128))
            self.add_global(f"static volatile int vsh[128] = {{{values}}};")

    def interesting(self, t):
        """A value of `t` near the edges that matter for its arithmetic."""
        pick = self.r.random()
        if pick < 0.3:
            value = self.r.randint(-20, 20)
        elif pick < 0.5:
            value = self.r.choice([t.lo, t.hi, t.lo + 1, t.hi - 1, 0, -1, 1])
        elif pick < 0.7:
            k = self.r.randrange(t.bits)
            value = self.r.choice([1 << k, (1 << k) - 1, -(1 << k)])
        else:
            value = self.r.randint(t.lo, t.hi)
        return t.wrap(value) if t.name != "_Bool" else value & 1

    def input_words(self):
        """The program's volatile 64-bit inputs, which every section may read."""
        if self.inputs is None:
            words = []
            for _ in range(24):
                k = self.r.randrange(64)
                words.append(self.r.choice([
                    self.r.getrandbits(64), self.r.randint(0, 40), (1 << 64) - 1 - self.r.randint(0, 5),
                    1 << k, (1 << k) - 1, (1 << 63) + self.r.randint(-3, 3),
                    ((1 << 64) - (1 << k)) & ((1 << 64) - 1)]))
            self.inputs = words
            self.add_global("static volatile unsigned long long vin[24] = {"
                            + ", ".join(f"{w:#x}ULL" for w in words) + "};")
        return self.inputs

    def read_input(self, t):
        """An expression reading the inputs as `t`, and its value."""
        words = self.input_words()
        i = self.r.randrange(len(words) - 1)
        if t.bits > 64:
            raw = (words[i + 1] << 64) | words[i]
            return (f"(({t.name}) (((unsigned __int128) vin[{i + 1}] << 64) | vin[{i}]))",
                    t.wrap(raw))
        return f"(({t.name}) vin[{i}])", t.wrap(words[i])

    def mix_int(self, text, t):
        if t.bits > 64:
            return f"mixq ((unsigned __int128) ({text}));"
        return f"mix ((unsigned long long) ({text}));"

    def int_types(self, wide):
        types = list(STD_INTS)
        if wide in ("int128", "both"):
            types += [I128, U128]
            self.need("int128")
        if wide in ("bitint", "both"):
            self.need("bitint", "c23")
            for _ in range(self.r.randint(2, 4)):
                signed = self.r.random() < 0.5
                bits = self.r.randint(2 if signed else 1, 128)
                if self.r.random() < 0.3:
                    bits = self.r.choice([7, 8, 15, 16, 31, 32, 33, 63, 64, 65, 127, 128])
                types.append(bitint(bits, signed))
        return types

    # ------------------------------------------------- wide integers, _BitInt
    def wideint_section(self):
        wide = self.r.choice(["int128", "bitint", "both", "bitint"])
        types = self.int_types(wide)
        if self.r.random() < 0.6:
            types = [t for t in types if t.bits > 32 or t.kind != "std"] or types
        name = self.name("wi")
        lines = [f"{self.attribute()} void {name} (void)", "{"]
        variables = {}
        for index in range(self.r.randint(2, 4)):
            t = self.r.choice(types)
            text, value = self.read_input(t)
            var = f"x{index}"
            lines.append(f"  {t.name} {var} = {text};")
            variables[var] = (t, value)
        exprs = IntExprs(self, variables)
        bitfield = None
        if "bitint" in self.features and self.r.random() < 0.4:
            fields = []
            for index in range(self.r.randint(1, 3)):
                signed = self.r.random() < 0.5
                bits = self.r.randint(2, 128)
                width = self.r.randint(2 if signed else 1, bits)
                fields.append((f"f{index}", bitint(bits, signed), width))
            bitfield = f"BW{name}"
            decl = " ".join(f"{t.name} {f} : {w};" for f, t, w in fields)
            self.add_global(f"struct {bitfield} {{ {decl} unsigned char tail; }};")
            lines.append(f"  struct {bitfield} bw;")
            lines.append("  memset (&bw, 0, sizeof bw);")
        for index in range(self.r.randint(3, 8)):
            text, t, value = exprs.expr(types)
            roll = self.r.random()
            if bitfield and roll < 0.25:
                field, ft, width = self.r.choice(fields)
                lines.append(f"  bw.{field} = {text};")
                lines.append("  " + self.mix_int(f"({ft.name}) bw.{field}", ft))
                lines.append(f"  bw.tail = (unsigned char) bw.{field};")
                continue
            if roll < 0.6 or not variables:
                target = self.r.choice(types)
                var = f"y{index}"
                lines.append(f"  {target.name} {var} = {text};")
                variables[var] = (target, target.wrap(value))
                lines.append("  " + self.mix_int(var, target))
            else:
                var = self.r.choice(sorted(variables))
                vt, vv = variables[var]
                op = self.r.choice(["+", "-", "*", "&", "|", "^", "/", "%"])
                result = exprs.binary(op, (var, vt, vv), (text, t, value))
                if result[0] == f"({var} {op} {text})":
                    lines.append(f"  {var} {op}= {text};")
                else:
                    lines.append(f"  {var} = ({vt.name}) {result[0]};")
                variables[var] = (vt, vt.wrap(result[2]))
                lines.append("  " + self.mix_int(var, vt))
        if bitfield:
            lines.append("  mix (bw.tail);")
        lines.append("}")
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ();")

    # ----------------------------------------------------- floating helpers
    FLOAT_KINDS = {"float": (24, -149, 127, "f", "mixf"), "double": (53, -1074, 1023, "", "mixd"),
                   "long double": (64, -16445, 16383, "L", "mixld"),
                   "__float128": (113, -16494, 16383, "Q", "mixf128")}

    def need_float(self, type_):
        if type_ == "long double":
            self.need_ld()
        elif type_ == "__float128":
            self.need("float128", "x87")
            self.add_global(MIXF128)

    def mix_float(self, text, type_):
        self.need_float(type_)
        return f"{self.FLOAT_KINDS[type_][4]} ({text});"

    @staticmethod
    def hex_float(value, suffix):
        """An exact hexadecimal constant for the dyadic rational `value`."""
        from fractions import Fraction
        value = Fraction(value)
        if value == 0:
            return f"0x0p+0{suffix}"
        sign = "-" if value < 0 else ""
        value = abs(value)
        exponent = 0
        while value.denominator != 1:
            value *= 2
            exponent -= 1
        mantissa = int(value)
        while mantissa % 2 == 0:
            mantissa //= 2
            exponent += 1
        return f"{sign}{mantissa:#x}p{exponent:+d}{suffix}"

    def representable(self, value, type_):
        """Whether the dyadic rational `value` is exact in the floating type."""
        from fractions import Fraction
        precision, emin, emax, _, _ = self.FLOAT_KINDS[type_]
        value = abs(Fraction(value))
        if value == 0:
            return True
        if value.denominator & (value.denominator - 1):
            return False
        m, e = value.numerator, -(value.denominator.bit_length() - 1)
        while m % 2 == 0:
            m //= 2
            e += 1
        top = e + m.bit_length() - 1
        return m.bit_length() <= precision and e >= emin and top <= emax

    # ------------------------------------------------------- conversions
    def conversion_section(self):
        """Floating to integer in range, integer to floating, floating to floating."""
        from fractions import Fraction
        name = self.name("cv")
        lines = [f"{self.attribute()} void {name} (void)", "{"]
        wide = self.r.choice(["none", "int128", "bitint"])
        types = self.int_types(wide) if wide != "none" else list(STD_INTS)
        floats = ["float", "double", "double", "long double", "__float128"]
        for index in range(self.r.randint(3, 8)):
            kind = self.r.choice(["f2i", "f2i", "i2f", "i2f", "f2f"])
            ftype = self.r.choice(floats)
            suffix = self.FLOAT_KINDS[ftype][3]
            self.need_float(ftype)
            volatile = self.r.random() < 0.7
            if kind == "f2i":
                t = self.r.choice(types)
                # An integral part in range, and a fraction that truncates.
                base = self.r.choice([t.lo, t.hi, 0, self.r.randint(t.lo, t.hi),
                                      self.r.randint(-100, 100) if t.signed else self.r.randint(0, 100)])
                base = max(t.lo, min(t.hi, base))
                denominator = self.r.choice([2, 4, 8])
                frac = Fraction(self.r.randrange(denominator), denominator)
                value = Fraction(base) + (frac if base >= 0 else -frac)
                if t.lo == 0 and base == 0 and self.r.random() < 0.3:
                    value = -frac  # (unsigned) -0.75 is 0
                if not self.representable(value, ftype):
                    # Round the integer to the floating precision first.
                    precision = self.FLOAT_KINDS[ftype][0]
                    b = abs(base)
                    shift = max(0, b.bit_length() - precision)
                    b = (b >> shift) << shift
                    value = Fraction(b if base >= 0 else -b)
                    if not t.fits(int(value)):
                        continue
                literal = self.hex_float(value, suffix)
                source = f"vf{index}"
                decl = f"  {'volatile ' if volatile else ''}{ftype} {source} = {literal};"
                lines += [decl, "  " + self.mix_int(f"({t.name}) {source}", t)]
            elif kind == "i2f":
                t = self.r.choice(types)
                text, value = self.read_input(t)
                if self.r.random() < 0.4:
                    value = self.interesting(t)
                    text = int_literal(t, value)
                source = f"vi{index}"
                lines += [f"  {'volatile ' if volatile else ''}{t.name} {source} = {text};",
                          "  " + self.mix_float(f"({ftype}) {source}", ftype)]
            else:
                target = self.r.choice(floats)
                self.need_float(target)
                precision = self.FLOAT_KINDS[ftype][0]
                bits = self.r.randint(1, precision)
                top = 120 if "float" in (ftype, target) else 1000
                exponent = self.r.randint(-150 - bits, top - bits)
                if self.r.random() < 0.5:
                    exponent = self.r.randint(-bits - 30, 30)
                mantissa = self.r.getrandbits(bits) | 1 | (1 << (bits - 1))
                value = Fraction(mantissa) * Fraction(2) ** exponent
                if self.r.random() < 0.5:
                    value = -value
                if not self.representable(value, ftype):
                    continue
                literal = self.hex_float(value, suffix)
                source = f"vg{index}"
                lines += [f"  {'volatile ' if volatile else ''}{ftype} {source} = {literal};",
                          "  " + self.mix_float(f"({target}) {source}", target)]
        lines.append("}")
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ();")

    # ------------------------------------------- aggregates and the ABI
    # Field kinds: spelling, how to fill it from an int k, how to mix it,
    # and features. Floating fills are small dyadic values, so exact.
    FIELD_KINDS = [
        ("char", "(char) (k * 3 + {j})", "mix ((unsigned long long) {v});", ()),
        ("short", "(short) (k * 1001 - {j})", "mix ((unsigned long long) {v});", ()),
        ("int", "k * 100003 + {j}", "mix ((unsigned long long) {v});", ()),
        ("long long", "(long long) k * 0x100000001LL - {j}", "mix ((unsigned long long) {v});", ()),
        ("unsigned char", "(unsigned char) (k + {j})", "mix ({v});", ()),
        ("float", "(float) k * 0.25f + {j}", "mixf ({v});", ()),
        ("double", "(double) k * 0.125 - {j}", "mixd ({v});", ()),
        ("long double", "(long double) k * 0.5L + {j}", "mixld ({v});", ("x87",)),
        ("__int128", "(__int128) ((unsigned __int128) k << 70) + {j}", "mixq ((unsigned __int128) {v});", ("int128",)),
        ("float _Complex", "__builtin_complex ((float) k, (float) {j} * 0.5f)",
         "mixf (__real__ {v}); mixf (__imag__ {v});", ()),
        ("double _Complex", "__builtin_complex ((double) {j}, (double) k * 0.25)",
         "mixd (__real__ {v}); mixd (__imag__ {v});", ()),
        ("long double _Complex", "__builtin_complex ((long double) k, (long double) {j})",
         "mixld (__real__ {v}); mixld (__imag__ {v});", ("x87",)),
        ("void *", "(void *) 0", "mix ({v} == 0);", ()),
    ]
    FIELD_WEIGHTS = [3, 2, 4, 3, 2, 3, 4, 1, 1, 1, 2, 1, 1]

    def record_type(self, depth=0, nested=None):
        """A structure of random fields; its name, fields and attributes."""
        name = self.name("S")
        fields = []
        attr = self.r.choices(["", " __attribute__ ((packed))", " __attribute__ ((aligned (32)))",
                               " __attribute__ ((aligned (16)))"], [10, 2, 1, 1])[0]
        for index in range(self.r.randint(1, 6)):
            # A packed structure's members may be misaligned, so no member's
            # address is passed on.
            if nested and "packed" not in attr and self.r.random() < 0.2:
                inner = self.r.choice(nested)
                fields.append((f"m{index}", ("struct", inner), self.r.choice([0, 0, 2])))
                continue
            kind = self.r.choices(self.FIELD_KINDS, self.FIELD_WEIGHTS)[0]
            count = self.r.choice([0, 0, 0, 0, 2, 3])
            fields.append((f"m{index}", kind, count))
        decl = []
        for field, kind, count in fields:
            spelled = f"struct {kind[1]}" if kind[0] == "struct" else kind[0]
            decl.append(f"{spelled} {field}{f'[{count}]' if count else ''};")
            if kind[0] != "struct":
                self.need(*kind[3])
        if "x87" in self.features:
            self.add_global(MIXLD)
        self.add_global(f"struct{attr} {name} {{ {' '.join(decl)} }};")
        # fill_S (p, k) and mix_S (s)
        fill, mixes = [], []
        for j, (field, kind, count) in enumerate(fields):
            targets = [f"{field}[{i}]" for i in range(count)] if count else [field]
            for i, target in enumerate(targets):
                if kind[0] == "struct":
                    fill.append(f"fill_{kind[1]} (&p->{target}, k + {j + i});")
                    mixes.append(f"mix_{kind[1]} (s.{target});")
                else:
                    fill.append(f"p->{target} = {kind[1].format(j=j + i)};")
                    mixes.append(kind[2].format(v=f"s.{target}"))
        self.add_global(f"static void fill_{name} (struct {name} *p, int k)\n{{\n  "
                        f"memset (p, 0, sizeof *p);\n  " + "\n  ".join(fill) + "\n}")
        self.add_global(f"static void mix_{name} (struct {name} s)\n{{\n  " + "\n  ".join(mixes)
                        + "\n}")
        return name, fields

    def arithmetic_field(self, fields):
        """An integer field to change, or None."""
        for field, kind, count in fields:
            if kind[0] in ("int", "long long", "short", "char") and not count:
                return field
        return None

    def aggregate_section(self):
        """By-value structures in calls, returns and variadic arguments."""
        self.need("aggregate")
        records = []
        for _ in range(self.r.randint(1, 3)):
            records.append(self.record_type(nested=[r[0] for r in records] or None))
        name = self.name("ag")
        # A by-value pass-and-return function per structure.
        for record, fields in records:
            field = self.arithmetic_field(fields)
            change = f"  s.{field} += (__typeof__ (s.{field})) k;" if field else ""
            self.add_global(
                f"NOINLINE static struct {record} pass_{record} (int k, struct {record} s, double d, "
                f"struct {record} t)\n{{\n  mix_{record} (t);\n  mixd (d);\n{change}\n  return s;\n}}")
        # A variadic consumer: the argument kinds come from a format string.
        self.add_global(
            "typedef __builtin_va_list va_list_;")
        kinds = []
        for _ in range(self.r.randint(2, 6)):
            roll = self.r.random()
            if roll < 0.4:
                index = self.r.randrange(len(records))
                kinds.append(("S", records[index][0], index))
            else:
                kinds.append(self.r.choice([("int", "int", 0), ("double", "double", 0),
                                            ("long long", "long long", 0),
                                            ("int128", "__int128", 0), ("ld", "long double", 0),
                                            ("cd", "double _Complex", 0),
                                            ("cf", "float _Complex", 0)]))
        reads, args = [], []
        for i, (kind, spelled, index) in enumerate(kinds):
            if kind == "S":
                reads.append(f"{{ struct {spelled} v = __builtin_va_arg (ap, struct {spelled}); "
                             f"mix_{spelled} (v); }}")
                args.append(f"r{index}")
            elif kind in ("int", "long long"):
                reads.append(f"mix ((unsigned long long) __builtin_va_arg (ap, {spelled}));")
                args.append(f"({spelled}) {self.r.randint(-1000, 1000)}")
            elif kind == "double":
                reads.append("mixd (__builtin_va_arg (ap, double));")
                args.append(self.r.choice(["1.5", "-0.25", "3.0f", "1e10"]))
            elif kind == "int128":
                self.need("int128")
                reads.append("mixq ((unsigned __int128) __builtin_va_arg (ap, __int128));")
                args.append(f"((__int128) {self.r.randint(-9, 9)} * ((__int128) 1 << 80))")
            elif kind == "ld":
                self.need_ld()
                reads.append("mixld (__builtin_va_arg (ap, long double));")
                args.append(f"{self.r.randint(-9, 9)}.5L")
            elif kind == "cd":
                reads.append("{ double _Complex z = __builtin_va_arg (ap, double _Complex); "
                             "mixd (__real__ z); mixd (__imag__ z); }")
                args.append(f"__builtin_complex ({self.r.randint(-9, 9)}.0, 0.5)")
            else:
                reads.append("{ float _Complex z = __builtin_va_arg (ap, float _Complex); "
                             "mixf (__real__ z); mixf (__imag__ z); }")
                args.append(f"__builtin_complex (1.5f, {self.r.randint(-9, 9)}.0f)")
        self.add_global(
            f"NOINLINE static void vread_{name} (int n, va_list_ ap)\n{{\n  mix ((unsigned) n);\n  "
            + "\n  ".join(reads) + "\n}")
        forward = self.r.choice(["direct", "copy"])
        body = ["  va_list_ ap;", "  __builtin_va_start (ap, n);"]
        if forward == "copy":
            body += ["  va_list_ aq;", "  __builtin_va_copy (aq, ap);",
                     f"  vread_{name} (n, aq);", "  __builtin_va_end (aq);"]
        body += [f"  vread_{name} (n + 1, ap);", "  __builtin_va_end (ap);"]
        self.add_global(f"NOINLINE static void var_{name} (int n, ...)\n{{\n" + "\n".join(body)
                        + "\n}")
        lines = [f"{self.attribute()} void {name} (int k)", "{"]
        for i, (record, _) in enumerate(records):
            lines += [f"  struct {record} r{i}, a{i}[3];", f"  fill_{record} (&r{i}, k + {i});"]
        for i, (record, fields) in enumerate(records):
            lines += [f"  for (int i = 0; i < 3; i++) fill_{record} (&a{i}[i], k * 3 + i);",
                      f"  a{i}[1] = r{i};",
                      f"  r{i} = pass_{record} (k, a{i}[{self.r.randrange(3)}], (double) k, r{i});",
                      f"  a{i}[2] = pass_{record} (k + 1, pass_{record} (2, r{i}, 0.5, a{i}[0]), "
                      f"-1.0, a{i}[1]);",
                      f"  mix_{record} (r{i}); mix_{record} (a{i}[2]);",
                      f"  {{ struct {record} *p = &a{i}[0]; *p = a{i}[2]; mix_{record} (*p); }}"]
        call_args = ", ".join(args)
        lines.append(f"  var_{name} ({len(kinds)}, {call_args});")
        lines.append("}")
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(-20, 20)});")

    # ------------------------------------------------------- unions, nesting
    def union_section(self):
        """Union members, punning through memcpy, nested arrays, flexible array members."""
        self.need("union")
        name = self.name("un")
        self.add_global(
            f"union U{name} {{ unsigned char b[16]; unsigned short s[8]; unsigned u[4]; "
            f"unsigned long long q[2]; float f[4]; double d[2]; }};")
        self.add_global(
            f"struct N{name} {{ struct {{ short a; char c[3]; }} in[3]; union U{name} u; "
            f"int last; }};")
        self.add_global(f"struct F{name} {{ int n; short tag; long long v[]; }};")
        lines = [f"{self.attribute()} void {name} (int k)", "{",
                 f"  union U{name} u;", "  memset (&u, 0, sizeof u);"]
        for _ in range(self.r.randint(3, 7)):
            member, count, mixer = self.r.choice([("b", 16, "mix"), ("s", 8, "mix"),
                                                  ("u", 4, "mix"), ("q", 2, "mix")])
            i = self.r.randrange(count)
            value = self.r.getrandbits({"b": 8, "s": 16, "u": 32, "q": 64}[member])
            lines.append(f"  u.{member}[{i}] = {value:#x}ULL + (unsigned) k;")
            read = self.r.choice(["u", "f", "d", "q"])
            if read in ("f", "d"):
                # Punning floating values through memcpy only.
                width = "float" if read == "f" else "double"
                n = 4 if read == "f" else 8
                j = self.r.randrange(16 // n)
                lines.append(f"  {{ {width} x; memcpy (&x, u.b + {j * n}, {n}); "
                             f"unsigned char w[{n}]; memcpy (w, &x, {n}); "
                             f"for (int i = 0; i < {n}; i++) mix (w[i]); }}")
            else:
                j = self.r.randrange({"u": 4, "q": 2}[read])
                lines.append(f"  {{ unsigned long long t = 0; memcpy (&t, &u.{read}[{j}], "
                             f"sizeof u.{read}[{j}]); mix (t); }}")
        lines += [f"  struct N{name} n[2];", "  memset (n, 0, sizeof n);",
                  "  for (int i = 0; i < 2; i++)", "    for (int j = 0; j < 3; j++) {",
                  "      n[i].in[j].a = (short) (k * j - i);",
                  "      n[i].in[j].c[j % 3] = (char) (i + j + k);", "    }",
                  "  n[1].u = u;", "  n[0].last = n[1].in[2].a + n[0].in[1].c[1];",
                  f"  struct N{name} m = n[{self.r.randrange(2)}];",
                  "  n[0] = n[1];", "  n[1] = m;",
                  "  for (int i = 0; i < 2; i++) { mix ((unsigned) n[i].last); "
                  "mix (n[i].u.q[0] ^ n[i].u.q[1]); "
                  "for (int j = 0; j < 3; j++) mix ((unsigned) n[i].in[j].a + (unsigned) n[i].in[j].c[j % 3]); }"]
        count = self.r.randint(1, 9)
        lines += [f"  int count = k < 0 ? {count} : {count} + (k & 3);",
                  f"  struct F{name} *f = malloc (sizeof *f + (size_t) count * sizeof f->v[0]);",
                  "  f->n = count; f->tag = (short) -k;",
                  "  for (int i = 0; i < count; i++) f->v[i] = (long long) i * k - 3;",
                  f"  struct F{name} g = *f;",
                  "  long long s = g.n + g.tag;",
                  "  for (int i = 0; i < f->n; i++) s = s * 3 + f->v[i];",
                  "  mix ((unsigned long long) s);", "  free (f);", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(-50, 50)});")

    # ------------------------------------------------------------ bit-fields
    def bitfield_section(self):
        """Bit-fields of every width and signedness, _Bool and enum, zero-width separators."""
        self.need("bitfield")
        name = self.name("bf")
        self.add_global(f"enum EB{name} {{ EB{name}_A = -3, EB{name}_B = 0, EB{name}_C = 5 }};")
        self.add_global(f"enum EU{name} {{ EU{name}_A, EU{name}_B = 6, EU{name}_C = 9 }};")
        fields = []
        for index in range(self.r.randint(2, 9)):
            roll = self.r.random()
            if roll < 0.1:
                fields.append((None, self.r.choice(["int", "unsigned", "long long", "char"]), 0))
                continue
            if roll < 0.2:
                fields.append((f"b{index}", "_Bool", 1))
                continue
            if roll < 0.3:
                fields.append((f"e{index}", self.r.choice([f"enum EB{name}", f"enum EU{name}"]),
                               self.r.randint(4, 8)))
                continue
            base = self.r.choice(["int", "unsigned", "signed char", "unsigned char", "short",
                                  "unsigned short", "long long", "unsigned long long",
                                  "signed int"])
            limit = {"int": 32, "unsigned": 32, "signed int": 32, "signed char": 8,
                     "unsigned char": 8, "short": 16, "unsigned short": 16, "long long": 64,
                     "unsigned long long": 64}[base]
            fields.append((f"f{index}", base, self.r.randint(1, limit)))
        if not any(f for f, _, _ in fields):
            fields.append(("fz", "unsigned", 7))
        packed = self.r.random() < 0.2
        decl = " ".join(f"{base} {field or ''} : {width};" for field, base, width in fields)
        self.add_global(f"struct{' __attribute__ ((packed))' if packed else ''} B{name} "
                        f"{{ {decl} }};")
        named = [(f, b, w) for f, b, w in fields if f]
        lines = [f"{self.attribute()} void {name} (unsigned long long v, int k)", "{",
                 f"  struct B{name} s;", "  memset (&s, 0, sizeof s);"]
        for _ in range(self.r.randint(4, 12)):
            field, base, width = self.r.choice(named)
            # Reads go through a cast to the declared type, because GCC types
            # a bit-field wider than int by its width and Clang by its type.
            read = f"(({base}) s.{field})"
            if base == "_Bool":
                lines.append(self.r.choice([f"  s.{field} = (v >> {self.r.randrange(64)}) & 1;",
                                            f"  s.{field} = !s.{field};",
                                            f"  s.{field} = k > {self.r.randint(-5, 5)};"]))
            elif base.startswith("enum"):
                constants = [f"{base[5:]}_A", f"{base[5:]}_B", f"{base[5:]}_C"]
                lines.append(f"  s.{field} = {self.r.choice(constants)};")
            else:
                signed = not base.startswith("unsigned")
                # A field narrower than int promotes to int, where adding 9
                # to an unsigned 31-bit value overflows; a signed field wider
                # than int is arithmetic in its own width under GCC.
                promotes = width < 32
                safe = (promotes and (signed or width < 31)) or (not signed and not promotes)
                multiply = (not signed and (not promotes or width <= 27))
                choice = self.r.random()
                if choice < 0.4:
                    lines.append(f"  s.{field} = ({base}) (v >> {self.r.randrange(64)});")
                elif choice < 0.6 and safe:
                    op = self.r.choice(["+=", "-=", "^=", "|=", "&="] + (["*="] if multiply else []))
                    lines.append(f"  s.{field} {op} {self.r.randint(1, 9)};")
                elif choice < 0.75 and safe:
                    lines.append(f"  s.{field}{self.r.choice(['++', '--'])};")
                else:
                    lines.append(f"  s.{field} = ({base}) (k * {self.r.randint(1, 99)});")
            lines.append(f"  mix ((unsigned long long) {read});")
        lines += ["  { unsigned char w[sizeof s]; memcpy (w, &s, sizeof s); "
                  "for (size_t i = 0; i < sizeof s; i++) mix (w[i]); }",
                  f"  mix (sizeof (struct B{name}));", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 2)):
            self.calls.append(f"{name} ({self.r.getrandbits(64):#x}ULL, {self.r.randint(-100, 100)});")

    # --------------------------------------- initializers, compound literals
    def initializer_section(self):
        """Designated initializers with overrides and GNU ranges, compound literals, layout."""
        self.need("initializer")
        name = self.name("di")
        size = self.r.randint(4, 16)
        parts = []
        for _ in range(self.r.randint(2, 6)):
            lo = self.r.randrange(size)
            hi = lo
            if self.r.random() < 0.5:
                hi = self.r.randint(lo, size - 1)
                parts.append(f"[{lo} ... {hi}] = {self.r.randint(-99, 99)}")
            else:
                parts.append(f"[{lo}] = {self.r.randint(-99, 99)}")
            if hi + 1 < size and self.r.random() < 0.3:
                parts.append(str(self.r.randint(-9, 9)))  # positional: element hi + 1
        array = ", ".join(parts)
        self.add_global(f"struct I{name} {{ int a; short b[4]; struct {{ char x; double y; }} c[2]; "
                        f"unsigned long long z; }};")
        designators = []
        for _ in range(self.r.randint(2, 7)):
            designators.append(self.r.choice([
                f".a = {self.r.randint(-50, 50)}", f".b = {{ {self.r.randint(0, 9)}, {self.r.randint(0, 9)} }}",
                f".b[{self.r.randrange(4)}] = {self.r.randint(-9, 9)}",
                f".b[1 ... 3] = {self.r.randint(-9, 9)}",
                f".c[{self.r.randrange(2)}].x = {self.r.randint(0, 99)}",
                f".c[{self.r.randrange(2)}] = {{ {self.r.randint(0, 9)}, {self.r.randint(0, 9)}.5 }}",
                f".c[1].y = -{self.r.randint(0, 9)}.25", f".z = {self.r.getrandbits(64):#x}ULL"]))
        # A braced list after a designator of one of its elements would
        # reset the element (C 6.7.9p19), a point compilers have read
        # differently; so the braced lists come first.
        designators.sort(key=lambda d: "{" not in d)
        record = ", ".join(designators)
        static = self.r.choice(["static ", ""])
        lines = [f"{self.attribute()} void {name} (int k)", "{",
                 f"  {static}int arr[{size}] = {{ {array} }};",
                 f"  {static}struct I{name} s = {{ {record} }};",
                 f"  for (int i = 0; i < {size}; i++) mix ((unsigned) arr[i]);",
                 "  mix ((unsigned) s.a); for (int i = 0; i < 4; i++) mix ((unsigned) s.b[i]);",
                 "  for (int i = 0; i < 2; i++) { mix ((unsigned char) s.c[i].x); mixd (s.c[i].y); }",
                 "  mix (s.z);",
                 # Compound literals: an lvalue array, a structure, in a loop.
                 f"  int *p = (int []) {{ [2] = k, [0] = 1, k + 1 }};",
                 "  mix ((unsigned) (p[0] + p[1] * 3 + p[2] * 5));",
                 f"  for (int i = 0; i < 3; i++) {{ struct I{name} t = (struct I{name}) {{ .a = i * k, "
                 f".b[1] = (short) k, .z = (unsigned long long) i }}; mix ((unsigned) t.a + "
                 f"(unsigned) t.b[i] + (unsigned) t.z); s = t; }}",
                 "  mix ((unsigned) s.a);"]
        # Packed and over-aligned layouts, read through offsetof and sizeof.
        packed, aligned = f"P{name}", f"A{name}"
        self.add_global(f"struct __attribute__ ((packed)) {packed} {{ char c; int i; long long l; "
                        f"short s; double d; }};")
        self.add_global(f"struct {aligned} {{ char c; _Alignas ({self.r.choice([8, 16, 32, 64])}) "
                        f"int i; char tail; }};")
        lines += [f"  struct {packed} pk[3];", "  memset (pk, 0, sizeof pk);",
                  "  for (int i = 0; i < 3; i++) { pk[i].c = (char) i; pk[i].i = k * i; "
                  "pk[i].l = (long long) ((unsigned long long) k << 40); pk[i].s = (short) (k - i); pk[i].d = i * 0.5; }",
                  f"  struct {packed} *pp = &pk[1]; pp->i += 3; pp->l -= pp->i;",
                  "  { unsigned char w[sizeof pk]; memcpy (w, pk, sizeof pk); "
                  "for (size_t i = 0; i < sizeof pk; i++) mix (w[i]); }",
                  f"  struct {aligned} al[2] = {{ {{ 1, k, 2 }}, {{ .i = -k }} }};",
                  f"  mix (sizeof al); mix (_Alignof (struct {aligned})); "
                  f"mix (__builtin_offsetof (struct {aligned}, tail));",
                  f"  mix (((unsigned long long) (size_t) &al[1].i) % _Alignof (struct {aligned}));",
                  "  mix ((unsigned) (al[0].i + al[1].i + al[0].tail));", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(-30, 30)});")

    # --------------------------------------------------------------- complex
    def complex_section(self):
        """_Complex arithmetic on small dyadic values, which every step keeps exact.

        The generator follows each value, and drops a step whose result, or
        a product or sum that any evaluation of it forms, would round: so
        the libgcc routines, inline expansions and the interpreter agree."""
        from fractions import Fraction as Q
        self.need("complex")
        type_ = self.r.choice(["float", "double", "double", "long double"])
        if type_ == "long double":
            self.need_ld()
        precision = {"float": 24, "double": 53, "long double": 64}[type_]
        mixer = {"float": "mixf", "double": "mixd", "long double": "mixld"}[type_]
        c = f"{type_} _Complex"
        name = self.name("cx")
        self.add_global(f"NOINLINE static {c} cpass_{name} ({c} a, {c} b, int k)\n{{\n"
                        f"  return a * b + ({type_}) k;\n}}")
        self.add_global(f"struct CS{name} {{ char tag; {c} z; }};")

        def ok(*values, bits=precision - 2):
            for v in values:
                if v == 0:
                    continue
                if abs(v) > 2 ** 20 or abs(v) < Q(1, 2 ** 40):
                    return False
                m = abs(v)
                while m.denominator != 1:
                    m *= 2
                n = int(m)
                while n % 2 == 0:
                    n //= 2
                if n.bit_length() > bits:
                    return False
            return True

        def mul(p, q):
            parts = [p[0] * q[0], p[1] * q[1], p[0] * q[1], p[1] * q[0]]
            result = (parts[0] - parts[1], parts[2] + parts[3])
            return result if ok(*parts, *result) else None

        def div(p, q):
            if q[1] == 0:
                result = (p[0] / q[0], p[1] / q[0])
                return result if ok(*result) else None
            norm = q[0] * q[0] + q[1] * q[1]
            result = ((p[0] * q[0] + p[1] * q[1]) / norm, (p[1] * q[0] - p[0] * q[1]) / norm)
            sums = [p[0] + p[1], p[0] - p[1], p[0] * 2, p[1] * 2]
            return result if ok(*result, *sums) else None

        x, y = Q(self.r.randint(-24, 24), 4), Q(self.r.randint(-12, 12), 2)
        a, b, cur, n = (x, y), (y, Q(1, 2)), (x, y), 0
        lines = [f"{self.attribute()} void {name} ({type_} x, {type_} y)", "{",
                 f"  {c} a = __builtin_complex (x, y), b = __builtin_complex (y, ({type_}) 0.5);",
                 f"  {c} c = a;", "  int n = 0;"]
        divisors = {"2": (Q(2), Q(0)), "-4": (Q(-4), Q(0)), "0.5": (Q(1, 2), Q(0)),
                    f"__builtin_complex (({type_}) 0, ({type_}) 2)": (Q(0), Q(2)),
                    f"__builtin_complex (({type_}) 2, ({type_}) -2)": (Q(2), Q(-2)),
                    f"__builtin_complex (({type_}) -1, ({type_}) 1)": (Q(-1), Q(1))}
        for _ in range(self.r.randint(4, 12)):
            kind = self.r.choice(["add", "sub", "mulsub", "square", "div", "conj", "real", "imag",
                                  "pass", "eq", "ne", "bool", "scale", "shift", "struct", "float",
                                  "int"])
            new, text = None, None
            if kind == "add":
                product = mul(a, b)
                if product:
                    new, text = (cur[0] + product[0], cur[1] + product[1]), "c = c + a * b;"
            elif kind == "sub":
                new, text = (cur[0] - b[0], cur[1] - b[1]), "c = c - b;"
            elif kind == "mulsub":
                product = mul(a, b)
                if product:
                    new, text = (product[0] - cur[0], product[1] - cur[1]), "c = a * b - c;"
            elif kind == "square":
                new, text = mul(cur, cur), "c = c * c;"
            elif kind == "div":
                spelled = self.r.choice(sorted(divisors))
                new, text = div(cur, divisors[spelled]), f"c = c / {spelled};"
            elif kind == "conj":
                new, text = (cur[0] + a[0], -cur[1] + a[1]), "c = __builtin_conj (c) + a;"
            elif kind == "real":
                new, text = (a[1], cur[1]), "__real__ c = __imag__ a;"
            elif kind == "imag":
                new, text = (cur[0], cur[1] + 1), "__imag__ c += 1;"
            elif kind == "pass":
                product = mul(cur, b)
                if product:
                    new, text = (product[0] + n, product[1]), f"c = cpass_{name} (c, b, n++);"
                    n += 1
            elif kind in ("eq", "ne", "bool"):
                n += {"eq": cur == a, "ne": a != b, "bool": cur != (0, 0)}[kind]
                lines.append("  " + {"eq": "n += c == a;", "ne": "n += a != b;",
                                     "bool": "n += (_Bool) c;"}[kind])
                continue
            elif kind == "scale":
                k = self.r.randint(-3, 3)
                new, text = (cur[0] * k, cur[1] * k), f"c *= {k};"
            elif kind == "shift":
                k = Q(self.r.randint(-3, 3) * 4 + 1, 4)
                new, text = (cur[0] + k, cur[1]), f"c += {float(k)};"
            elif kind == "struct":
                new, text = mul(cur, a), (f"{{ struct CS{name} s = {{ 1, c }}; struct CS{name} t = s; "
                                         f"c = t.z * a; }}")
            elif kind == "float":
                if ok(*cur, bits=22):
                    new, text = (cur[0] * 2, cur[1] * 2), \
                        "{ float _Complex f = (float _Complex) c; c = f * 2; }"
            else:
                trunc = tuple(Q(int(v)) for v in cur)
                new = (trunc[0] * 3 + 1, trunc[1] * 3)
                text = "{ int _Complex ic = (int _Complex) c; ic = ic * 3 + 1; c = ic; }"
            if new is None or not ok(*new):
                continue
            cur = new
            lines.append("  " + text)
            # The sign of a zero part depends on the formula a compiler
            # uses (GCC's inline division and libgcc's __divdc3 differ),
            # which C leaves open; adding zero folds -0 into +0.
            lines.append(f"  {mixer} (__real__ c + 0); {mixer} (__imag__ c + 0);")
        lines += ["  mix ((unsigned) n);", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({float(x)}, {float(y)});")

    # ------------------------------------------------- decimal floating point
    def decimal_section(self):
        """_Decimal32/64/128 operations whose results are exact."""
        from decimal import Decimal
        self.need("decimal")
        types = {"_Decimal32": ("DF", 7, 4), "_Decimal64": ("DD", 16, 8),
                 "_Decimal128": ("DL", 34, 16)}
        type_ = self.r.choice(list(types))
        suffix, digits, size = types[type_]
        name = self.name("dc")
        values = {}
        lines = [f"{self.attribute()} void {name} (void)", "{"]
        inputs = []
        for i in range(self.r.randint(2, 4)):
            value = Decimal(self.r.randint(-999, 999)).scaleb(-self.r.randint(0, 2))
            values[f"d{i}"] = value
            spelled = str(value) if "." in str(value) else f"{value}."
            self.add_global(f"static volatile {type_} vdc{name}{i} = {spelled}{suffix};")
            lines.append(f"  {type_} d{i} = vdc{name}{i};")

        for step in range(self.r.randint(3, 8)):
            a, b = self.r.choice(sorted(values)), self.r.choice(sorted(values))
            op = self.r.choice(["+", "-", "*", "/", "cmp", "int", "conv"])
            target = f"t{step}"
            if op in ("+", "-", "*"):
                result = {"+": values[a] + values[b], "-": values[a] - values[b],
                          "*": values[a] * values[b]}[op]
                if len(result.as_tuple().digits) > digits - 1 or abs(result) > 10 ** 12:
                    continue
                lines.append(f"  {type_} {target} = {a} {op} {b};")
                values[target] = result
            elif op == "/":
                divisor = self.r.choice([2, 4, 5, 8, 10, 20, 25])
                result = values[a] / divisor
                if len(result.normalize().as_tuple().digits) > digits - 2:
                    continue
                lines.append(f"  {type_} {target} = {a} / {divisor};")
                values[target] = result
            elif op == "cmp":
                lines.append(f"  mix (({a} < {b}) + ({a} == {b}) * 2 + ({a} >= {b} + 1) * 4);")
                continue
            elif op == "int":
                if abs(values[a]) * 100 >= 2 ** 31:
                    continue
                lines.append(f"  mix ((unsigned long long) (long long) {a}); "
                             f"mix ((unsigned) (int) ({a} * 100));")
                continue
            else:
                other = self.r.choice([t for t in types if t != type_])
                lines.append(f"  {{ {other} w = {a}; {type_} back = w; mix (back == {a}); "
                             f"mix ((unsigned long long) (long long) (w * 1000)); }}")
                continue
            lines.append(f"  {{ unsigned char w[{size}]; memcpy (w, &{target}, {size}); "
                         f"for (int i = 0; i < {size}; i++) mix (w[i]); }}")
        lines.append("}")
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ();")

    # --------------------------------------------------------- GNU vectors
    VECTOR_ELEMENTS = [SCHAR, UCHAR, SHORT, USHORT, INT, UINT, LLONG, ULLONG, "float", "double"]

    def vector_section(self):
        """vector_size 8/16/32: lane arithmetic, comparisons, shuffles, conversions."""
        import struct as packing
        self.need("vector")
        size = self.r.choice([8, 16, 16, 32])
        element = self.r.choice(self.VECTOR_ELEMENTS)
        floating = isinstance(element, str)
        width = (4 if element == "float" else 8) if floating else element.bits // 8
        lanes = size // width
        if lanes < 2:
            size, lanes = 16, 16 // width
        spelled = element if floating else element.name
        name = self.name("vc")
        vt, mt = f"V{name}", f"M{name}"
        mask_element = {1: "signed char", 2: "short", 4: "int", 8: "long long"}[width]
        self.add_global(f"typedef {spelled} {vt} __attribute__ ((vector_size ({size})));")
        self.add_global(f"typedef {mask_element} {mt} __attribute__ ((vector_size ({size})));")
        ut = vt
        if not floating and element.signed:
            ut = f"U{name}"
            self.add_global(f"typedef {element.unsigned().name} {ut} __attribute__ ((vector_size ({size})));")
        mask_type = IntType(mask_element, width * 8, True, "std")

        def to_float(x):
            if element == "float":
                return packing.unpack("f", packing.pack("f", x))[0]
            return float(x)

        def lane_value():
            if floating:
                return to_float(self.r.randint(-64, 64) / 4)
            return self.interesting(element)

        def literal(values):
            if floating:
                return "{ " + ", ".join(repr(v) + ("f" if element == "float" else "")
                                        for v in values) + " }"
            return "{ " + ", ".join(int_literal(element, v) for v in values) + " }"

        variables = {}
        lines = [f"{self.attribute()} void {name} (int k)", "{"]
        for i in range(self.r.randint(2, 3)):
            values = [lane_value() for _ in range(lanes)]
            self.add_global(f"static volatile {vt} vv{name}{i} = {literal(values)};")
            lines.append(f"  {vt} v{i} = vv{name}{i};")
            variables[f"v{i}"] = values
        self.add_global(f"NOINLINE static {vt} vpass_{name} ({vt} a, {vt} b) {{ return a - b; }}")

        def mix_vector(var):
            if floating:
                mixer = "mixf" if element == "float" else "mixd"
                return f"  for (int i = 0; i < {lanes}; i++) {mixer} ({var}[i]);"
            return f"  for (int i = 0; i < {lanes}; i++) mix ((unsigned long long) {var}[i]);"

        for step in range(self.r.randint(3, 8)):
            a, b = self.r.choice(sorted(variables)), self.r.choice(sorted(variables))
            x, y = variables[a], variables[b]
            target = f"w{step}"
            op = self.r.choice(["+", "-", "*", "/", "&", "|", "^", "<<", ">>", "cmp", "shuffle",
                                "scalar", "lane", "pass", "convert", "neg"])
            if floating and op in ("&", "|", "^", "<<", ">>", "%"):
                op = "+"
            if op in ("+", "-", "*"):
                if floating:
                    values = [to_float({"+": p + q, "-": p - q, "*": p * q}[op]) for p, q in zip(x, y)]
                    if any(abs(v) > 2 ** 40 for v in values):
                        continue
                    lines.append(f"  {vt} {target} = {a} {op} {b};")
                else:
                    exact = [{"+": p + q, "-": p - q, "*": p * q}[op] for p, q in zip(x, y)]
                    if all(element.fits(v) for v in exact):
                        lines.append(f"  {vt} {target} = {a} {op} {b};")
                        values = exact
                    else:
                        lines.append(f"  {vt} {target} = ({vt}) (({ut}) {a} {op} ({ut}) {b});")
                        values = [element.wrap(v) for v in exact]
            elif op == "/":
                if floating:
                    divisor = self.r.choice([2.0, 4.0, 0.5, -8.0])
                    values = [to_float(p / divisor) for p in x]
                    spelled_divisor = repr(divisor) + ("f" if element == "float" else "")
                    lines.append(f"  {vt} {target} = {a} / {spelled_divisor};")
                else:
                    if any(q == 0 for q in y) or any(not element.fits(c_div(p, q)) for p, q in zip(x, y)):
                        continue
                    lines.append(f"  {vt} {target} = {a} / {b};")
                    values = [c_div(p, q) for p, q in zip(x, y)]
            elif op in ("&", "|", "^"):
                lines.append(f"  {vt} {target} = {a} {op} {b};")
                values = [element.wrap({"&": p & q, "|": p | q, "^": p ^ q}[op]) for p, q in zip(x, y)]
            elif op in ("<<", ">>"):
                counts = [self.r.randrange(element.bits) for _ in range(lanes)]
                self.add_global(f"static volatile {vt} vs{name}{step} = {literal(counts)};")
                if op == ">>":
                    lines.append(f"  {vt} {target} = {a} >> vs{name}{step};")
                    values = [p >> c for p, c in zip(x, counts)]
                elif element.signed:
                    lines.append(f"  {vt} {target} = ({vt}) (({ut}) {a} << ({ut}) vs{name}{step});")
                    values = [element.wrap(p << c) for p, c in zip(x, counts)]
                else:
                    lines.append(f"  {vt} {target} = {a} << vs{name}{step};")
                    values = [element.wrap(p << c) for p, c in zip(x, counts)]
            elif op == "cmp":
                rel = self.r.choice(["<", "<=", ">", ">=", "==", "!="])
                result = [-1 if {"<": p < q, "<=": p <= q, ">": p > q, ">=": p >= q,
                                 "==": p == q, "!=": p != q}[rel] else 0 for p, q in zip(x, y)]
                lines.append(f"  {mt} m{step} = {a} {rel} {b};")
                lines.append(mix_vector(f"m{step}"))
                continue
            elif op == "shuffle":
                indices = [self.r.randrange(2 * lanes) for _ in range(lanes)]
                joined = ", ".join(str(i) for i in indices)
                lines += ["#ifdef __clang__",
                          f"  {vt} {target} = __builtin_shufflevector ({a}, {b}, {joined});",
                          "#else",
                          f"  {vt} {target} = __builtin_shuffle ({a}, {b}, ({mt}) {{ {joined} }});",
                          "#endif"]
                both = x + y
                values = [both[i] for i in indices]
            elif op == "scalar":
                k = self.r.randint(1, 100)
                if floating:
                    values = [to_float(p * k) for p in x]
                    lines.append(f"  {vt} {target} = {a} * {k};")
                else:
                    exact = [p + k for p in x]
                    if all(element.fits(v) for v in exact):
                        lines.append(f"  {vt} {target} = {a} + {k};")
                        values = exact
                    else:
                        lines.append(f"  {vt} {target} = ({vt}) (({ut}) {a} + {k});")
                        values = [element.wrap(v) for v in exact]
            elif op == "lane":
                i = self.r.randrange(lanes)
                lines += [f"  {vt} {target} = {a};", f"  {target}[{i}] = {b}[{(i + 1) % lanes}];",
                          f"  {target}[k & {lanes - 1}] = {target}[{i}];"]
                values = list(x)
                values[i] = y[(i + 1) % lanes]
                # k & (lanes - 1) is not known here; keep the vector unread.
                lines.append(mix_vector(target))
                continue
            elif op == "pass":
                if floating:
                    values = [to_float(p - q) for p, q in zip(x, y)]
                    lines.append(f"  {vt} {target} = vpass_{name} ({a}, {b});")
                else:
                    exact = [p - q for p, q in zip(x, y)]
                    if not all(element.fits(v) for v in exact):
                        continue
                    lines.append(f"  {vt} {target} = vpass_{name} ({a}, {b});")
                    values = exact
            elif op == "convert":
                if floating:
                    if any(abs(v) >= 2 ** (width * 8 - 2) for v in x):
                        continue
                    lines.append(f"  {mt} c{step} = __builtin_convertvector ({a}, {mt});")
                else:
                    other = "float" if width == 4 else "double" if width == 8 else None
                    if other is None:
                        continue
                    self.add_global(f"typedef {other} F{name} __attribute__ ((vector_size ({size})));")
                    lines.append(f"  F{name} c{step} = __builtin_convertvector ({a}, F{name});")
                    self.need("convertvector")
                    lines.append(f"  for (int i = 0; i < {lanes}; i++) "
                                 f"{'mixf' if other == 'float' else 'mixd'} (c{step}[i]);")
                    continue
                lines.append(mix_vector(f"c{step}"))
                continue
            else:
                if floating:
                    values = [-p for p in x]
                    lines.append(f"  {vt} {target} = -{a};")
                elif all(element.fits(-p) for p in x):
                    values = [-p for p in x]
                    lines.append(f"  {vt} {target} = -{a};")
                else:
                    lines.append(f"  {vt} {target} = ~{a};")
                    values = [element.wrap(~p) for p in x]
            variables[target] = values
            lines.append(mix_vector(target))
        lines.append("}")
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(0, 50)});")

    # --------------------------------------------------------------- atomics
    def atomic_section(self):
        """_Atomic scalars and a small structure, single-threaded."""
        self.need("atomic")
        self.include("stdatomic.h")
        name = self.name("at")
        self.add_global(f"struct AP{name} {{ int a; short b; char c, d; }};")
        type_ = self.r.choice(["int", "long long", "unsigned char", "short", "unsigned"])
        lines = [f"{self.attribute()} void {name} (int k)", "{",
                 f"  _Atomic {type_} x = ({type_}) k;", "  _Atomic double d = 1.5;",
                 "  _Atomic _Bool flag = 0;", f"  struct AP{name} e = {{ 1, 2, 3, 4 }}, n = {{ k, 5, 6, 7 }};",
                 f"  _Atomic struct AP{name} s = e;",
                 f"  {type_} expected = ({type_}) k;", "  atomic_flag f = ATOMIC_FLAG_INIT;"]
        for _ in range(self.r.randint(4, 10)):
            lines.append("  " + self.r.choice([
                f"x += {self.r.randint(1, 5)};", f"x -= {self.r.randint(1, 5)};", "x++;", "--x;",
                f"x |= {self.r.randint(1, 15)};", f"x &= {self.r.randint(16, 255)};",
                f"x ^= {self.r.randint(1, 15)};",
                f"mix ((unsigned long long) atomic_fetch_add (&x, {self.r.randint(1, 9)}));",
                f"mix ((unsigned long long) atomic_fetch_sub_explicit (&x, 2, memory_order_relaxed));",
                f"mix ((unsigned long long) atomic_fetch_or (&x, {self.r.randint(1, 9)}));",
                f"mix ((unsigned long long) atomic_fetch_and (&x, 0x3f));",
                f"mix ((unsigned long long) atomic_exchange (&x, ({type_}) {self.r.randint(0, 99)}));",
                "mix (atomic_compare_exchange_strong (&x, &expected, (__typeof__ (expected)) 7)); "
                "mix ((unsigned long long) expected);",
                "while (!atomic_compare_exchange_weak (&x, &expected, (__typeof__ (expected)) (expected + 1)));",
                "d += 0.25;", "d = d * 2;", "mixd (atomic_load (&d));",
                "flag = !flag;", "mix (atomic_load_explicit (&flag, memory_order_acquire));",
                "mix (atomic_flag_test_and_set (&f)); atomic_flag_clear (&f);",
                "{ struct AP" + name + " t = atomic_load (&s); mix ((unsigned) t.a + (unsigned) t.b); }",
                "atomic_store (&s, n); n.a++;",
                "mix (atomic_compare_exchange_strong (&s, &e, n)); mix ((unsigned) e.a);",
                "{ struct AP" + name + " t = atomic_exchange (&s, e); mix ((unsigned) t.c); }",
                f"mix ((unsigned long long) __atomic_add_fetch (&expected, 3, __ATOMIC_SEQ_CST));",
                "mix (atomic_is_lock_free (&x));",
            ]))
            lines.append("  mix ((unsigned long long) x);")
        lines += ["  mixd (d);", "  mix (flag);", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(0, 60)});")

    # --------------------------------------------------------- setjmp/longjmp
    def setjmp_section(self):
        """setjmp/longjmp through calls, with volatile and unchanged locals."""
        self.need("setjmp")
        self.include("setjmp.h")
        name = self.name("sj")
        rounds = self.r.randint(1, 5)
        self.add_global(f"static jmp_buf jb{name};")
        self.add_global(f"NOINLINE static void throw_{name} (int depth, int value)\n{{\n"
                        f"  if (depth <= 0)\n    longjmp (jb{name}, value);\n"
                        f"  throw_{name} (depth - 1, value);\n  mix (0xdead);\n}}")
        value = self.r.choice(["round", "0", "round * 3 + 1", "-round"])
        lines = [f"{self.attribute()} void {name} (int k)", "{",
                 "  volatile int round = 0;", "  volatile unsigned long long acc = 1;",
                 "  unsigned long long fixed = (unsigned long long) k * 77;",
                 f"  switch (setjmp (jb{name})) {{",
                 "  case 0:", "    acc = acc * 3 + fixed;", "    break;",
                 "  case 1:", "    acc += 11;", "    /* fallthrough */",
                 "  default:", "    acc = acc * 5 + (unsigned) round;", "    break;", "  }",
                 f"  if (round < {rounds}) {{", "    round++;",
                 f"    throw_{name} (round % 3, {value});", "  }",
                 "  if (setjmp (jb" + name + ") == 0)", f"    throw_{name} (0, 9);",
                 "  else", "    acc ^= 0x55;",
                 "  mix (acc); mix (fixed); mix ((unsigned) round);", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(0, 40)});")

    # ----------------------------------------------- computed goto and switch
    def goto_switch_section(self):
        """Labels as values in a dispatch loop, and switch with ranges and fallthrough."""
        self.need("goto")
        name = self.name("gs")
        ops = self.r.randint(3, 6)
        code = [self.r.randrange(ops) for _ in range(self.r.randint(5, 30))] + [ops]
        self.add_global(f"static const unsigned char code{name}[] = {{{', '.join(map(str, code))}}};")
        form = self.r.choice(["table", "offsets", "local"])
        labels = [f"op{i}" for i in range(ops)] + ["halt"]
        lines = [f"{self.attribute()} unsigned {name} (unsigned x, int sel)", "{",
                 "  unsigned acc = x; int pc = 0;"]
        if form == "table":
            lines.append(f"  static const void *const tab[] = {{ {', '.join('&&' + l for l in labels)} }};")
            dispatch = "goto *tab[code{0}[pc++]];".format(name)
        elif form == "offsets":
            lines.append(f"  static const int off[] = {{ {', '.join('&&' + l + ' - &&op0' for l in labels)} }};")
            dispatch = f"goto *(&&op0 + off[code{name}[pc++]]);"
        else:
            lines.append(f"  const void *tab[{len(labels)}];")
            lines += [f"  tab[{i}] = &&{l};" for i, l in enumerate(labels)]
            dispatch = f"goto *tab[code{name}[pc++]];"
        lines.append("  " + dispatch)
        for i in range(ops):
            body = self.r.choice(["acc = acc * 3 + 1;", "acc ^= acc >> 3;", "acc += (unsigned) pc;",
                                  "acc = (acc << 5) | (acc >> 27);", "acc -= 7;",
                                  "if (acc & 1) acc += 100;"])
            lines += [f" op{i}:", f"  {body}", f"  {dispatch}"]
        lines += [" halt:", "  mix (acc);"]
        # A switch: dense, sparse and range cases with fallthrough.
        type_ = self.r.choice(["int", "unsigned char", "long long", "short", "unsigned"])
        used, cases = set(), []
        for _ in range(self.r.randint(3, 12)):
            roll = self.r.random()
            if roll < 0.3:
                lo = self.r.randint(-20, 60)
                hi = lo + self.r.randint(1, 10)
            elif roll < 0.5:
                lo = hi = self.r.choice([-1000000, 1000000, 0x7fffffff, -2147483647, 255, 256, 1 << 20])
            else:
                lo = hi = self.r.randint(-10, 70)
            t = {"int": INT, "unsigned char": UCHAR, "long long": LLONG, "short": SHORT,
                 "unsigned": UINT}[type_]
            if not (t.fits(lo) and t.fits(hi)):
                continue
            if any(v in used for v in range(lo, hi + 1)) if hi - lo < 100 else False:
                continue
            used.update(range(lo, hi + 1))
            cases.append((lo, hi))
        lines += [f"  for (int i = -3; i < 40; i += 1 + (sel & 3)) {{",
                  f"    {type_} v = ({type_}) (i * {self.r.choice([1, 2, 7, 1000003])} + sel);",
                  "    switch (v) {"]
        default_at = self.r.randrange(len(cases) + 1)
        for index, (lo, hi) in enumerate(cases):
            if index == default_at and self.r.random() < 0.8:
                lines.append("    default: acc = acc * 7 + 1;")
            label = f"case {lo} ... {hi}:" if hi != lo else f"case {lo}:"
            lines.append(f"    {label} acc += {self.r.randint(1, 99)}u * (unsigned) i;")
            if self.r.random() < 0.6:
                lines.append("      break;")
        lines += ["    }", "  }", "  mix (acc);", "  return acc;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 2)):
            self.calls.append(f"mix ({name} ({self.r.getrandbits(32)}u, {self.r.randint(-5, 5)}));")

    # ------------------------------------------------------------- recursion
    def recursion_section(self):
        """Deep bounded recursion, mutual tail calls with musttail, nested functions."""
        self.need("recursion")
        name = self.name("rc")
        depth = self.r.choice([100, 1000, 5000, 20000])
        self.add_global(
            f"NOINLINE static unsigned long long deep_{name} (int n, unsigned long long a)\n{{\n"
            f"  if (n == 0)\n    return a;\n  return deep_{name} (n - 1, a * 3 + (unsigned) n) * 5 + 1;\n}}")
        musttail = "#ifdef __clang__\n  __attribute__ ((musttail))\n#endif\n"
        self.need("musttail")
        self.add_global(f"static unsigned long long odd_{name} (unsigned n, unsigned long long a);")
        self.add_global(
            f"NOINLINE static unsigned long long even_{name} (unsigned n, unsigned long long a)\n{{\n"
            f"  if (n == 0)\n    return a;\n{musttail}  return odd_{name} (n - 1, a * 7 + n);\n}}")
        self.add_global(
            f"NOINLINE static unsigned long long odd_{name} (unsigned n, unsigned long long a)\n{{\n"
            f"  if (n == 0)\n    return a ^ 1;\n{musttail}  return even_{name} (n - 1, a + 3);\n}}")
        self.add_global(
            f"static unsigned ack_{name} (unsigned m, unsigned n)\n{{\n"
            f"  return m == 0 ? n + 1 : n == 0 ? ack_{name} (m - 1, 1) : "
            f"ack_{name} (m - 1, ack_{name} (m, n - 1));\n}}")
        # A nested function under GCC's identity, the same computation as a
        # static function with the enclosing locals by address otherwise.
        body = "K += x; return x * K + M;"
        self.need("nested")
        nested = [
            "#ifndef __clang__",
            f"  unsigned nest_{name} (unsigned x) {{ {body.replace('K', 'k').replace('M', 'm')} }}",
            f"#define CALL_{name}(x) nest_{name} (x)",
            "#else",
            f"#define CALL_{name}(x) flat_{name} (&k, m, x)",
            "#endif"]
        self.add_global(
            f"static unsigned flat_{name} (unsigned *kp, unsigned m, unsigned x)\n{{\n  "
            + body.replace("K", "*kp").replace("M", "m") + "\n}")
        tail_depth = self.r.choice([10, 1000, 30000, 100000])
        lines = [f"{self.attribute()} void {name} (unsigned seed)", "{",
                 f"  mix (deep_{name} ({depth}, seed));",
                 f"  mix (even_{name} ({tail_depth}u + (seed & 1), seed));",
                 f"  mix (ack_{name} (2, {self.r.randint(0, 12)}));",
                 "  unsigned k = seed, m = seed * 3;"] + nested + [
                 "  for (unsigned i = 0; i < 5; i++)",
                 f"    mix (CALL_{name} (i));",
                 "  mix (k);", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(0, 1000)}u);")

    # ------------------------------------------- memory: sroa, gvn, partial copies
    def memory_section(self):
        """Structures taken apart and put together: member and partial copies, selects,
        arrays of structures updated in loops, addresses of members, memcpy and memmove
        within and between members."""
        self.need("memory")
        name = self.name("mm")
        self.add_global(f"struct MA{name} {{ int a; short b[3]; unsigned char c; long long d; "
                        f"unsigned e[2]; }};")
        self.add_global(f"struct MB{name} {{ struct MA{name} in; int tail[3]; }};")
        self.add_global("void *memmove (void *, const void *, size_t);")
        fields = ["a", "b[0]", "b[1]", "b[2]", "c", "d", "e[0]", "e[1]"]
        lines = [f"{self.attribute()} void {name} (int k, int n)", "{",
                 f"  struct MA{name} x, y, arr[4];",
                 f"  struct MB{name} big;",
                 "  memset (&x, 0, sizeof x); memset (&y, 0, sizeof y); memset (arr, 0, sizeof arr);",
                 "  memset (&big, 0, sizeof big);",
                 "  x.a = k; x.b[0] = (short) (k * 3); x.b[2] = -7; x.c = (unsigned char) k; "
                 "x.d = (long long) k * 1000003; x.e[1] = 0xdeadbeefu;",
                 "  y.a = -k; y.b[1] = 11; y.c = 200; y.d = -1; y.e[0] = (unsigned) n;"]

        def member():
            return self.r.choice(fields)

        for _ in range(self.r.randint(5, 12)):
            a, b = member(), member()
            lines.append("  " + self.r.choice([
                f"x.{a} = (__typeof__ (x.{a})) ((unsigned long long) y.{b} + {self.r.randint(0, 5)});",
                f"y = (k & {self.r.randint(1, 7)}) ? x : y;",
                f"arr[{self.r.randrange(4)}] = x;",
                f"{{ struct MA{name} t = arr[n & 3]; t.{a} = (__typeof__ (t.{a})) {self.r.randint(0, 99)}; arr[(n + 1) & 3] = t; }}",
                f"for (int i = 0; i < 4; i++) {{ arr[i].{a} = (__typeof__ (arr[i].{a})) ((unsigned long long) arr[i].{a} + (unsigned) i); "
                f"arr[i].b[i % 3] = (short) (arr[i].b[i % 3] ^ i); }}",
                f"for (int i = 0; i < n % 9; i++) {{ x.e[i & 1] += (unsigned) i; y.d = (long long) ((unsigned long long) y.d + (unsigned long long) x.a); }}",
                "memcpy (x.b, y.b + 1, 2 * sizeof (short));",
                "memcpy (&x.d, &y.d, 4);",
                "memmove (x.b, x.b + 1, 2 * sizeof (short));",
                "memmove (x.e + 1, x.e, sizeof (unsigned));",
                "memcpy (&big.in, &y, sizeof y);",
                f"big.tail[{self.r.randrange(3)}] = big.in.{a};",
                f"{{ int *p = &x.a; *p = (int) ((unsigned) *p + y.c); short *q = &y.b[{self.r.randrange(3)}]; *q = (short) (*q * 3); }}",
                f"{{ unsigned char w[sizeof (long long)]; memcpy (w, &x.d, sizeof w); w[{self.r.randrange(8)}] ^= 0x5a; memcpy (&x.d, w, sizeof w); }}",
                f"{{ struct MA{name} *p = n & 1 ? &x : &y; p->c += 3; p->e[0] ^= p->e[1]; }}",
                f"{{ struct MB{name} t = big; t.in.a = x.a; big = t; }}",
                "x = y; y.a += 1;",
            ]))
        mixes = [f"mix ((unsigned long long) s.{f});" for f in fields]
        self.add_global(f"static void mixma_{name} (struct MA{name} s)\n{{\n  " + " ".join(mixes)
                        + "\n}")
        lines += [f"  mixma_{name} (x); mixma_{name} (y); mixma_{name} (big.in);",
                  f"  for (int i = 0; i < 4; i++) mixma_{name} (arr[i]);",
                  "  for (int i = 0; i < 3; i++) mix ((unsigned) big.tail[i]);", "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(-40, 40)}, {self.r.randint(0, 40)});")

    # --------------------------------------------------------------- loop nests
    def loops_section(self):
        """Nested loops with invariants, early exits, strided and wrapping counters."""
        self.need("loops")
        name = self.name("lp")
        self.add_global(f"static unsigned la{name}[16] = {{{', '.join(str(self.r.getrandbits(16)) for _ in range(16))}}};")
        lines = [f"{self.attribute()} unsigned {name} (unsigned n, unsigned m)", "{",
                 "  unsigned acc = m, t = m ^ 0x9e37u, local[16];",
                 f"  for (unsigned i = 0; i < 16; i++) local[i] = la{name}[i] ^ i;"]
        depth = 0

        def statement():
            return self.r.choice([
                "acc += local[(i + j) & 15] * inv;", "acc ^= j << (i & 7);",
                "if (acc & 0x100) continue;", "if (j == 37) break;", "t = t * 31 + j;",
                "local[j & 15] += acc >> 3;", "acc = (acc >> 1) | (acc << 31);",
                "if (t > 100000u) t -= acc & 0xff;", "acc += (unsigned) (j < m) * 5;",
                f"acc -= la{name}[i & 15];", "inv += 1;",
            ])

        for _ in range(self.r.randint(1, 3)):
            bound = self.r.choice(["n", "n + 3", "(m & 31)", "16"])
            step = self.r.choice(["1", "2", "1 + (m & 3)"])
            start = self.r.choice(["0", "i", "i / 2"])
            body = [statement() for _ in range(self.r.randint(1, 5))]
            lines += [f"  for (unsigned i = 0; i < {bound}; i++) {{",
                      "    unsigned inv = m * 7 + 3;",
                      f"    for (unsigned j = {start}; j < {bound}; j += {step}) {{"]
            lines += ["      " + b for b in body]
            lines += ["    }", self.r.choice([
                "    while (t > 1000u) t /= 3;",
                "    do { acc ^= t; t >>= 1; } while (t & 1);",
                "    for (unsigned w = i; w != 0; w >>= 1) acc += w;",
                "    local[i & 15] = acc + inv;"]), "  }"]
        lines += [self.r.choice([
            "  for (unsigned c = n; c-- > 0;) acc += c;",
            "  for (unsigned char c = 250; c != 4; c++) acc += c;",
            "  for (int c = 10; c >= 0; c -= 3) acc += (unsigned) c;",
            "  unsigned c = 0; while (c < 64 && local[c & 15] != acc) c += 5; acc += c;"])]
        lines += ["  for (unsigned i = 0; i < 16; i++) acc = acc * 3 + local[i];",
                  "  return acc + t;", "}"]
        self.functions.append("\n".join(lines))
        for _ in range(self.r.randint(1, 3)):
            self.calls.append(f"mix ({name} ({self.r.randint(0, 40)}u, {self.r.getrandbits(32)}u));")

    # ------------------------------------- statement expressions, _Generic, VLAs
    GENERIC_EXPRESSIONS = ["(char) 0", "'a'", "(short) 1 + (short) 2", "(unsigned char) 1 + 1u",
                           "1ll + 1u", "(_Bool) 1", "1 ? 1 : 2.0f", "arr", "\"str\"", "+(char) 0",
                           "cvar", "1.0f * 2", "0x7fffffff + 0u", "-1 < 0u", "(unsigned short) 3 * (unsigned short) 3",
                           "1u + 1ll", "2147483648", "4294967296", "0x80000000", "~(unsigned char) 0",
                           "(float) 1 + (double) 1", "1.0L", "&cvar", "fn", "&arr", "arr[0]",
                           "(long long) 1 << 3", "(unsigned short) 1 << 3"]

    def misc_section(self):
        """Statement expressions, _Generic, VLAs and alloca in loops."""
        # `long` and the types of large constants differ on wasm32.
        self.need("misc", "lp64")
        name = self.name("ms")
        self.add_global(f"NOINLINE static long long vlasum_{name} (int n, int m, int (*a)[m])\n{{\n"
                        f"  long long s = 0;\n  for (int i = 0; i < n; i++)\n"
                        f"    for (int j = 0; j < m; j++)\n      s = s * 3 + a[i][j];\n  return s;\n}}")
        self.add_global(f"static int fn_{name} (int x) {{ return x; }}")
        generic = []
        for expr in self.r.sample(self.GENERIC_EXPRESSIONS, self.r.randint(3, 8)):
            expr = expr.replace("fn", f"fn_{name}")
            generic.append(
                f"  mix (_Generic ({expr}, char: 1, signed char: 2, unsigned char: 3, short: 4, "
                f"unsigned short: 5, int: 6, unsigned: 7, long: 8, unsigned long: 9, long long: 10, "
                f"unsigned long long: 11, float: 12, double: 13, long double: 14, _Bool: 15, "
                f"char *: 16, int *: 17, const int *: 18, int (*)[4]: 19, int (*)(int): 20, "
                f"default: 99));")
        lines = [f"{self.attribute()} void {name} (int n)", "{",
                 "  int arr[4] = { 1, 2, 3, 4 }; const int cvar = 5; (void) cvar; (void) arr;"]
        lines += generic
        lines += [
            "  int a = n, b = n * 2;",
            "  int c = ({ int t = a; a = b; b = t; a * 10 + b; });",
            "  mix ((unsigned) c);",
            "  mix ((unsigned) ({ int s = 0; for (int i = 0; i < n % 7; i++) s += ({ i * i; }); s; }));",
            f"  for (int i = 1; i <= {self.r.randint(2, 9)}; i++) {{",
            "    int v[i]; double w[i][i + 1];",
            "    for (int j = 0; j < i; j++) { v[j] = j * n; for (int l = 0; l <= i; l++) w[j][l] = j + l * 0.5; }",
            "    mix (sizeof v + sizeof w); mix ((unsigned) v[i - 1]); mixd (w[i - 1][i]);",
            "    char *p = __builtin_alloca ((size_t) i * 8 + 1);",
            "    memset (p, i, (size_t) i * 8 + 1); mix ((unsigned char) p[i * 8]);",
            "  }",
            f"  int rows = n % 4 + 1, cols = n % 3 + 2;",
            "  int grid[rows][cols];",
            "  for (int i = 0; i < rows; i++) for (int j = 0; j < cols; j++) grid[i][j] = i * cols + j + n;",
            f"  mix ((unsigned long long) vlasum_{name} (rows, cols, grid));",
            "  typedef int row[cols]; row *rp = grid; mix ((unsigned) rp[rows - 1][cols - 1]); mix (sizeof (row));",
            "}"]
        self.functions.append("\n".join(lines))
        self.calls.append(f"{name} ({self.r.randint(0, 30)});")

# ===================================================================== round 3
# The third round composes what the earlier rounds and the feature
# generators test one at a time: dynamic and constant rounding modes,
# cleanups unwound by `_Unwind_ForcedUnwind`, calls in tail position,
# object sizes, atomics and the second round's shapes. A program is a few
# blocks; each block is a tree whose leaves are fragments and whose inner
# nodes wrap the statements below them: a cleanup scope, a `FENV_ROUND` or
# `FENV_ACCESS` block, a cleanup that restores the dynamic mode, a
# `static inline` function, a loop left by a named `break` or `continue`, a
# function reached by a tail call, and a guard that a forced unwind may
# return to.
#
# Three hashes keep the comparisons apart. `h` (the `checksum` line) holds
# only what every compiler computes alike; `hr` (the `fenv` line) the
# results computed in a mode other than the default and the flags, which
# only bcc's arms under one identity must agree on (Clang does not switch
# modes for `FENV_ROUND`, GCC ignores `FENV_ACCESS` and the GCC identity
# ignores `FENV_ROUND`); and each `objsize` line an object size beside the
# bytes really left, which the runner checks against the contract and
# compares among bcc's arms.
#
# Code that runs while the dynamic mode may be another than to nearest, or
# in a constant mode's scope, computes no floating value outside the `fenv`
# fragments, so no fold an arm makes or skips can change `h`.

PRELUDE3_EXTRA = r"""
static unsigned long long hr = 7;
static void mixr (unsigned long long v) { hr = (hr ^ v) * 1099511628211ULL; }
static void mixrf (float x) { unsigned u; memcpy (&u, &x, sizeof u); mixr (u); }
static void mixrd (double x) { unsigned long long u; memcpy (&u, &x, sizeof u); mixr (u); }
static void mixrld (long double x) { unsigned long long u = 0; unsigned short e = 0; memcpy (&u, &x, 8); memcpy (&e, (char *) &x + 8, 2); mixr (u); mixr (e); }
static void cl_log (int *p) { mix (0xc1000000u ^ (unsigned) *p); }
struct CP { int x; short y; };
static void cl_pair (struct CP *p) { mix (0xc2000000u ^ (unsigned) (p->x * 3 + p->y)); }
static void cl_free (char **p) { mix (0xc3000000u ^ (unsigned) (*p != 0)); free (*p); }
"""

# The C library's floating environment, declared rather than included: in a
# unit that includes glibc's <fenv.h> the directions are numbers, which
# `#pragma STDC FENV_ROUND` does not take. The values are glibc's x86-64.
FENV_DECLS = r"""
int fesetround (int);
int fegetround (void);
int feclearexcept (int);
int fetestexcept (int);
double sqrt (double);
double rint (double);
double nearbyint (double);
double fma (double, double, double);
float sqrtf (float);
float rintf (float);
enum { M_NEAREST = 0, M_DOWN = 0x400, M_UP = 0x800, M_ZERO = 0xc00, M_ALL = 0x3d };
static void cl_round (int *p)
{
#pragma STDC FENV_ACCESS ON
  mix (0xc4000000u ^ (unsigned) (fegetround () == *p));
  fesetround (*p);
}
"""

UNWIND_DECLS = r"""
struct catcher { jmp_buf env; int armed; struct catcher *prev; };
static struct catcher *ctop;
static void cl_barrier (int *p) { mix (0xba000000u ^ (unsigned) *p); ctop->armed = 1; }
static _Unwind_Reason_Code ustop (int version, _Unwind_Action actions,
                                  _Unwind_Exception_Class cls, struct _Unwind_Exception *e,
                                  struct _Unwind_Context *context, void *arg)
{
  (void) version; (void) cls; (void) e; (void) context; (void) arg;
  if (actions & _UA_END_OF_STACK)
    {
      printf ("end of stack\n");
      exit (2);
    }
  if (ctop && ctop->armed)
    longjmp (ctop->env, 1);
  return _URC_NO_REASON;
}
static unsigned unwinds;
NOINLINE static void thrower (int tag)
{
  struct _Unwind_Exception *e = malloc (sizeof *e);
  unwinds++;
  memset (e, 0, sizeof *e);
  mix (0x7e000000u ^ (unsigned) tag);
  _Unwind_ForcedUnwind (e, ustop, 0);
  printf ("forced unwind returned\n");
  exit (3);
}
"""

ROUND_DIRECTIONS3 = ("FE_UPWARD", "FE_DOWNWARD", "FE_TOWARDZERO", "FE_TONEAREST", "FE_DYNAMIC")
DYNAMIC_MODES = ("M_UP", "M_DOWN", "M_ZERO", "M_NEAREST")
# The second round's sections a composed program may call. In code that
# runs in another mode only those that compute no floating value.
R3_SECTIONS = ["aggregate", "union", "bitfield", "initializer", "complex", "wideint", "vector",
               "atomic", "setjmp", "goto_switch", "recursion", "misc", "memory", "loops",
               "conversion"]
R3_MODE_SAFE_SECTIONS = ["bitfield", "wideint", "goto_switch", "loops", "setjmp"]
R3_GCC13_LACKS = {"bitint", "c23", "c2y"}
R3_GCC14_LACKS = {"c2y"}
R3_CLANG_LACKS = set()
# Prefixes of output lines that only bcc's arms under one identity compare.
R3_PRIVATE = ("objsize ", "fenv ")


class Context:
    """Where a fragment stands: what encloses it decides what it may do."""

    def __init__(self, **values):
        self.depth = 0
        self.guard = False        # inside a guard a forced unwind returns to
        self.loops = []           # labels of enclosing loops (named under C2y)
        self.named = False        # those labels may be named in break/continue
        self.mode_safe = False    # the mode may be other than to nearest
        self.round = None         # the enclosing FENV_ROUND direction
        self.access = False       # FENV_ACCESS is on
        self.setjmp_ok = True     # a guard (setjmp) may stand here
        self.__dict__.update(values)

    def but(self, **changes):
        copy = Context(**self.__dict__)
        copy.__dict__.update(changes)
        copy.depth = self.depth + 1
        return copy


class ComposeGenerator(ShapeGenerator):
    """The third round's composed programs."""

    LEAVES = ["fenv", "objsize", "atomic", "tail", "section", "throw", "jump"]
    LEAF_WEIGHTS = [5, 3, 3, 3, 3, 4, 2]
    WRAPPERS = ["cleanup", "round", "access", "restore", "inline", "loop", "tail", "guard"]
    WRAPPER_WEIGHTS = [4, 3, 2, 2, 3, 2, 2, 3]

    def __init__(self, seed, only=None):
        super().__init__(seed)
        self.r = random.Random(seed * 104729 + 3)
        self.only = only
        self.exceptions = self.r.random() < 0.55
        # The unwind-table options (exceptions keep every table whatever they
        # say) and -funsigned-bitfields, which only GCC's identity honours.
        self.options = self.r.choices(
            [[], ["-fstack-protector-strong"], ["-fPIC"], ["-fno-optimize-sibling-calls"],
             ["-fwrapv"], ["-g"], ["-fno-asynchronous-unwind-tables"],
             ["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"],
             ["-funwind-tables", "-fno-asynchronous-unwind-tables"], ["-funsigned-bitfields"]],
            [10, 2, 1, 2, 1, 1, 1, 1, 1, 1])[0]
        if self.r.random() < 0.15:
            self.options = self.options + ["-fstack-protector-all"]
        if "-funsigned-bitfields" in self.options:
            self.need("unsigned-bitfields")
        self.objsize_id = 0
        self.throws = 0
        self.guards = 0
        self.fenv_used = False
        self.unwind_used = False

    # ------------------------------------------------------------ program
    def program(self):
        self.include("setjmp.h")
        blocks = []
        for _ in range(self.r.randint(2, 4)):
            ctx = Context(named=self.r.random() < 0.5)
            lines = self.body(ctx, self.r.randint(1, 3))
            name = self.name("blk")
            self.functions.append("\n".join([f"NOINLINE static void {name} (void)", "{"]
                                             + ["  " + l for l in lines] + ["}"]))
            blocks.append(f"{name} ();")
        if self.unwind_used:
            self.include("unwind.h")
            self.need("unwind")
        if self.exceptions:
            self.need("exceptions")
            if self.r.random() < 0.25:
                self.need("non-call")
        heads = [f"#include <{h}>" for h in self.includes] + [PRELUDE2, PRELUDE3_EXTRA]
        if self.fenv_used:
            self.need("fenv")
            heads.append(FENV_DECLS)
        if self.unwind_used:
            heads.append("void exit (int);")
            heads.append(UNWIND_DECLS)
        body = heads + self.globals + self.functions
        body.append("int main (void)\n{")
        body += ["  " + c for c in self.calls + blocks]
        body.append('  printf ("checksum %llx\\n", h);')
        body.append('  printf ("fenv %llx\\n", hr);')
        if self.unwind_used:
            body.append('  printf ("unwinds %u\\n", unwinds);')
        body.append("  return (int) (h % 97);\n}")
        options = list(self.options)
        if "c2y" in self.features:
            options.append("-std=gnu2y")
        elif "c23" in self.features:
            options.append("-std=gnu23")
        if self.exceptions:
            options.append("-fexceptions")
        program = Program(self.seed, "\n".join(body) + "\n", self.features, options)
        program.round = 3
        # bcc links the math library itself; GCC and Clang need it named.
        # (Naming it made bcc's native back end leave out libatomic, a
        # finding of this round's, so bcc's arms do not get it.)
        program.external_link = ["-lm"] if self.fenv_used else []
        return program

    # ------------------------------------------------------------- the tree
    def body(self, ctx, count):
        lines = []
        for _ in range(count):
            lines += self.node(ctx)
        return lines

    def node(self, ctx):
        if ctx.depth >= 4 or self.r.random() < 0.35 + 0.12 * ctx.depth:
            return self.leaf(ctx)
        names, weights = [], []
        for name, weight in zip(self.WRAPPERS, self.WRAPPER_WEIGHTS):
            if name == "guard" and not (self.exceptions and ctx.setjmp_ok):
                continue
            names.append(name)
            weights.append(weight)
        wrapper = self.r.choices(names, weights)[0]
        return getattr(self, "wrap_" + wrapper)(ctx)

    def leaf(self, ctx):
        names, weights = [], []
        for name, weight in zip(self.LEAVES, self.LEAF_WEIGHTS):
            if name == "throw" and not ctx.guard:
                continue
            if name == "jump" and not ctx.loops:
                continue
            names.append(name)
            weights.append(weight)
        return getattr(self, "leaf_" + self.r.choices(names, weights)[0])(ctx)

    def condition(self):
        """A run-time condition on the volatile inputs, and its value."""
        words = self.input_words()
        i = self.r.randrange(len(words))
        bit = self.r.randrange(64)
        return f"((vin[{i}] >> {bit}) & 1)", (words[i] >> bit) & 1

    # ------------------------------------------------------------ wrappers
    def wrap_cleanup(self, ctx):
        self.need("cleanup")
        tag = self.r.randint(1, 999)
        kind = self.r.choice(["int", "int", "pair", "free"])
        if kind == "int":
            decl = f"int cv{self.counter} __attribute__ ((cleanup (cl_log))) = {tag};"
        elif kind == "pair":
            decl = (f"struct CP cv{self.counter} __attribute__ ((cleanup (cl_pair))) = "
                    f"{{ {tag}, {self.r.randint(0, 99)} }};")
        else:
            decl = (f"char *cv{self.counter} __attribute__ ((cleanup (cl_free))) = "
                    f"malloc ({self.r.randint(1, 64)});")
        self.counter += 1
        inner = self.body(ctx.but(), self.r.randint(1, 2))
        return ["{", "  " + decl] + ["  " + l for l in inner] + ["}"]

    def wrap_round(self, ctx):
        self.need("fenv-round")
        self.fenv_used = True
        direction = self.r.choice(ROUND_DIRECTIONS3)
        inner = self.body(ctx.but(mode_safe=True, round=direction), self.r.randint(1, 2))
        return ["{", f"#pragma STDC FENV_ROUND {direction}"] + ["  " + l for l in inner] + ["}"]

    def wrap_access(self, ctx):
        self.need("fenv-access")
        self.fenv_used = True
        state = self.r.choice(["ON", "ON", "OFF"])
        pragmas = [f"#pragma STDC FENV_ACCESS {state}"]
        round_ = ctx.round
        if self.r.random() < 0.3:
            round_ = self.r.choice(ROUND_DIRECTIONS3)
            pragmas.append(f"#pragma STDC FENV_ROUND {round_}")
            self.need("fenv-round")
        inner = self.body(ctx.but(access=state == "ON", round=round_,
                                  mode_safe=ctx.mode_safe or round_ is not None),
                          self.r.randint(1, 2))
        return ["{"] + pragmas + ["  " + l for l in inner] + ["}"]

    def wrap_restore(self, ctx):
        """A cleanup that gives the dynamic mode back, around code run in another."""
        self.need("cleanup", "fenv-restore")
        self.fenv_used = True
        mode = self.r.choice(DYNAMIC_MODES)
        name = f"rm{self.counter}"
        self.counter += 1
        inner = self.body(ctx.but(mode_safe=True), self.r.randint(1, 2))
        return ["{", "#pragma STDC FENV_ACCESS ON",
                f"  int {name} __attribute__ ((cleanup (cl_round))) = fegetround ();",
                f"  fesetround ({mode});"] + ["  " + l for l in inner] + ["}"]

    def wrap_inline(self, ctx):
        """The statements in a `static inline` function, called (maybe in a cleanup scope)."""
        self.need("inline")
        name = self.name("in")
        attribute = self.r.choice(["static inline", "static inline",
                                   "static inline __attribute__ ((always_inline))", "static"])
        inner_ctx = ctx.but(loops=[], setjmp_ok="always_inline" not in attribute
                            and ctx.setjmp_ok, access=False, round=None)
        pragmas = []
        if ctx.access and self.r.random() < 0.7:
            pragmas.append("#pragma STDC FENV_ACCESS ON")
            inner_ctx.access = True
        if self.r.random() < 0.25:
            direction = self.r.choice(ROUND_DIRECTIONS3)
            pragmas.append(f"#pragma STDC FENV_ROUND {direction}")
            inner_ctx.round = direction
            inner_ctx.mode_safe = True
            self.need("fenv-round")
            self.fenv_used = True
        inner = self.body(inner_ctx, self.r.randint(1, 2))
        self.functions.append("\n".join([f"{attribute} void {name} (int k)", "{"] + pragmas
                                        + ["  (void) k;"] + ["  " + l for l in inner] + ["}"]))
        call = f"{name} ({self.r.randint(0, 9)});"
        if self.r.random() < 0.5:
            # A call a cleanup scope guards under -fexceptions.
            self.need("cleanup")
            tag = self.r.randint(1, 999)
            return ["{", f"  int gc{self.counter} __attribute__ ((cleanup (cl_log))) = {tag};",
                    "  " + call, "}"]
        return [call]

    def wrap_loop(self, ctx):
        label = f"L{self.counter}"
        self.counter += 1
        named = ctx.named and self.r.random() < 0.8
        if named:
            self.need("c2y")
        bound = self.r.randint(1, 4)
        inner = self.body(ctx.but(loops=ctx.loops + [(label, named)]), self.r.randint(1, 2))
        head = f"{label}: " if named else ""
        cond, _ = self.condition()
        lines = [f"{head}for (int i{label} = 0; i{label} < {bound}; i{label}++)", "  {",
                 f"    mix ((unsigned) i{label});"]
        lines += ["    " + l for l in inner]
        lines += [f"    if ({cond} && i{label} == {bound - 1}) break;", "  }"]
        return lines

    def wrap_tail(self, ctx):
        """The statements in a function that a caller reaches by a tail call."""
        self.need("tail")
        callee, caller = self.name("tf"), self.name("tc")
        kind = self.r.choice(["int", "struct", "big", "variadic"])
        inner = self.body(ctx.but(loops=[], access=False, round=None), self.r.randint(1, 2))
        musttail = kind != "variadic" and self.r.random() < 0.6
        prefix = "#ifdef __clang__\n  [[clang::musttail]]\n#endif\n  " if musttail else "  "
        if musttail:
            self.need("musttail")
        caller_pragma = []
        if self.r.random() < 0.25:
            caller_pragma = [f"#pragma STDC FENV_ROUND {self.r.choice(ROUND_DIRECTIONS3)}"]
            self.need("fenv-round")
            self.fenv_used = True
        if kind == "int":
            self.functions.append("\n".join(
                [f"NOINLINE static unsigned {callee} (unsigned a, long long b, double d)", "{",
                 "  mixd (d);"] + ["  " + l for l in inner] + ["  return a * 3u + (unsigned) b;", "}"]))
            self.functions.append("\n".join(
                [f"NOINLINE static unsigned {caller} (unsigned a, long long b, double d)", "{"]
                + caller_pragma
                + [f"{prefix}return {callee} (a + 1u, b - 2, d * 0.5);", "}"]))
            return [f"mix ({caller} ({self.r.randint(0, 99)}u, {self.r.randint(-50, 50)}, "
                    f"{self.r.randint(-8, 8)}.25));"]
        if kind in ("struct", "big"):
            record = self.name("TR")
            members = "int a; short b; char c;" if kind == "struct" else \
                "long long a; long long b; int c; double d;"
            self.add_global(f"struct {record} {{ {members} }};")
            self.functions.append("\n".join(
                [f"NOINLINE static struct {record} {callee} (struct {record} s, int k)", "{"]
                + ["  " + l for l in inner]
                + ["  s.a += k; s.c = (__typeof__ (s.c)) (s.c ^ k);", "  return s;", "}"]))
            forward = self.r.choice(["direct", "paren", "pointer"])
            call = {"direct": f"{callee} (s, k + 1)", "paren": f"({callee} (s, k + 1))",
                    "pointer": f"fp (s, k + 1)"}[forward]
            pointer = [f"  struct {record} (*volatile fp) (struct {record}, int) = {callee};"] \
                if forward == "pointer" else []
            if forward == "pointer":
                prefix = "  "
            self.functions.append("\n".join(
                [f"NOINLINE static struct {record} {caller} (struct {record} s, int k)", "{"]
                + caller_pragma + pointer + [f"{prefix}return {call};", "}"]))
            init = "{ 3, 4, 5 }" if kind == "struct" else "{ 3, 4, 5, 1.5 }"
            return ["{", f"  struct {record} s = {init};",
                    f"  struct {record} t = {caller} (s, {self.r.randint(0, 9)});",
                    "  mix ((unsigned long long) t.a); mix ((unsigned long long) t.b); "
                    "mix ((unsigned long long) t.c);", "}"]
        self.functions.append("\n".join(
            [f"NOINLINE static unsigned {callee} (int n, ...)", "{",
             "  __builtin_va_list ap;", "  unsigned t = 0;", "  __builtin_va_start (ap, n);",
             "  for (int i = 0; i < n; i++) t = t * 31u + (unsigned) __builtin_va_arg (ap, int);",
             "  __builtin_va_end (ap);"] + ["  " + l for l in inner] + ["  return t;", "}"]))
        self.functions.append("\n".join(
            [f"NOINLINE static unsigned {caller} (int a)", "{"] + caller_pragma
            + [f"  return {callee} (4, a, a + 1, 7, a * 2);", "}"]))
        return [f"mix ({caller} ({self.r.randint(0, 99)}));"]

    def wrap_guard(self, ctx):
        """A guard a forced unwind returns to by `longjmp`: the statements run in
        a function whose cleanup arms it."""
        self.need("guard", "cleanup")
        self.unwind_used = True
        self.guards += 1
        name = self.name("gb")
        inner_ctx = ctx.but(guard=True, loops=[], access=False, round=None)
        inner = self.body(inner_ctx, self.r.randint(1, 3))
        if self.r.random() < 0.7:
            # Most guards see an unwind, from somewhere in what they run.
            inner += self.leaf_throw(inner_ctx)
        self.functions.append("\n".join(
            [f"NOINLINE static void {name} (void)", "{",
             f"  int b __attribute__ ((cleanup (cl_barrier))) = {self.guards};"]
            + ["  " + l for l in inner] + ["}"]))
        catcher = f"c{name}"
        return ["{", f"  static struct catcher {catcher};",
                f"  {catcher}.prev = ctop; {catcher}.armed = 0; ctop = &{catcher};",
                f"  if (setjmp ({catcher}.env) == 0)", f"    {name} ();", "  else",
                f"    mix (0x1a000000u + {self.guards});",
                f"  ctop = {catcher}.prev;", "}"]

    # -------------------------------------------------------------- leaves
    def leaf_jump(self, ctx):
        label, named = self.r.choice(ctx.loops)
        cond, _ = self.condition()
        what = self.r.choice(["break", "continue"])
        if named:
            return [f"if ({cond}) {what} {label};"]
        if (label, named) != ctx.loops[-1]:
            return []
        return [f"if ({cond}) {what};"]

    def leaf_section(self, ctx):
        names = R3_MODE_SAFE_SECTIONS if ctx.mode_safe else R3_SECTIONS
        if not ctx.setjmp_ok:
            names = [n for n in names if n != "setjmp"]
        if self.only:
            names = [n for n in names if n in self.only] or names
        before = len(self.calls)
        getattr(self, self.r.choice(names) + "_section")()
        calls = self.calls[before:]
        del self.calls[before:]
        return calls

    def leaf_throw(self, ctx):
        """A chain of functions with cleanups, ending in a call that may unwind."""
        self.need("throw")
        self.throws += 1
        depth = self.r.randint(0, 3)
        cond, _ = self.condition()
        tag = self.throws
        callee = None
        for level in range(depth, -1, -1):
            name = self.name("uw")
            attribute = self.r.choice(["NOINLINE static", "static", "static inline",
                                       "static inline __attribute__ ((always_inline))"])
            variadic = self.r.random() < 0.2 and "always_inline" not in attribute
            params = "int a, struct CP p" + (", ..." if variadic else "")
            lines = [f"{attribute} int {name} ({params})", "{"]
            if self.r.random() < 0.3:
                lines.append(f"#pragma STDC FENV_ROUND {self.r.choice(ROUND_DIRECTIONS3)}")
                self.need("fenv-round")
                self.fenv_used = True
            if variadic:
                lines += ["  __builtin_va_list ap;", "  __builtin_va_start (ap, p);",
                          "  a += __builtin_va_arg (ap, int);", "  __builtin_va_end (ap);"]
            lines.append(f"  int u __attribute__ ((cleanup (cl_log))) = a + {level * 1000};")
            if self.r.random() < 0.4:
                lines.append("  struct CP q __attribute__ ((cleanup (cl_pair))) = p;")
            if self.r.random() < 0.3:
                lines.append("  char *m __attribute__ ((cleanup (cl_free))) = malloc (16);")
            if self.r.random() < 0.3:
                lines += ["  char vla[(a & 7) + 1];", "  vla[0] = (char) a;", "  mix ((unsigned) vla[0]);"]
            if callee is None:
                call = f"if ({cond}) thrower ({tag});"
            else:
                extra = ", 5" if callee[1] else ""
                call = f"a += {callee[0]} (a + 1, p{extra});"
            if self.r.random() < 0.4:
                lines += ["  for (int i = 0; i < 2; i++)", "    {",
                          f"      int w __attribute__ ((cleanup (cl_log))) = i + {level * 10};",
                          "      if (i == 0) continue;", f"      {call}", "    }"]
            else:
                lines.append("  " + call)
            lines += ["  mix ((unsigned) a);", "  return a;", "}"]
            self.functions.append("\n".join(lines))
            callee = (name, variadic)
        extra = ", 5" if callee[1] else ""
        return [f"mix ((unsigned) {callee[0]} ({self.r.randint(0, 50)}, "
                f"(struct CP) {{ {self.r.randint(0, 9)}, {self.r.randint(0, 9)} }}{extra}));"]

    def leaf_tail(self, ctx):
        return self.wrap_tail(ctx.but(depth=9))

    def leaf_atomic(self, ctx):
        self.need("atomic", "r3-atomic")
        self.include("stdatomic.h")
        # The interpreter computes complex products only to nearest, and an
        # exact sum of opposite signs is -0 rounding downward.
        kind = self.r.choice(["scalar", "packed", "packed"] + ([] if ctx.mode_safe else ["complex"]))
        lines = ["{"]
        if kind == "scalar":
            t = self.r.choice(["unsigned", "unsigned long long", "unsigned char", "unsigned short"])
            lines.append(f"  static _Atomic {t} ax = {self.r.randint(0, 200)};")
            lines.append(f"  static {t} ap = {self.r.randint(0, 200)};")
            target, plain = "ax", "ap"
        elif kind == "packed":
            record = self.name("PK")
            t = self.r.choice(["unsigned", "unsigned long long", "unsigned short"])
            self.add_global(f"struct __attribute__ ((packed)) {record} {{ char c; _Atomic {t} a; "
                            f"char d; _Atomic (float _Complex) z; char e; {t} p; }};")
            lines.append(f"  static struct {record} pk = {{ 1, {self.r.randint(0, 200)}, 2 }};")
            target, plain = "pk.a", "pk.p"
            self.need("packed-atomic")
        else:
            lines.append("  static _Atomic (double _Complex) az;")
            lines.append(f"  az = __builtin_complex ({self.r.randint(-4, 4)}.5, "
                         f"{self.r.randint(-4, 4)}.25);")
            for _ in range(self.r.randint(2, 4)):
                lines.append("  " + self.r.choice(["az += 1.0;", "az -= __builtin_complex (0.5, 0.25);",
                                                   "az *= 2.0;", "az = az * __builtin_complex (0.0, 1.0);",
                                                   "az++;"]))
            lines += ["  { double _Complex v = az; mixd (__real__ v); mixd (__imag__ v); }", "}"]
            self.need("complex")
            return lines
        for _ in range(self.r.randint(3, 7)):
            k = self.r.randint(1, 15)
            lines.append("  " + self.r.choice([
                f"{target} += {k};", f"{target} -= {k};", f"{target}++;", f"--{target};",
                f"{target} |= {k};", f"{target} &= {k + 200};", f"{target} ^= {k};",
                f"{target} *= {k % 3 + 1};",
                f"mix ((unsigned long long) atomic_fetch_add (&{target}, {k}));",
                f"mix ((unsigned long long) atomic_fetch_xor_explicit (&{target}, {k}, memory_order_relaxed));",
                f"mix ((unsigned long long) atomic_fetch_and (&{target}, {k + 100}));",
                f"mix ((unsigned long long) atomic_fetch_or_explicit (&{target}, {k}, memory_order_seq_cst));",
                f"mix ((unsigned long long) atomic_fetch_sub_explicit (&{target}, {k}, memory_order_acq_rel));",
                f"mix ((unsigned long long) __atomic_fetch_or (&{plain}, {k}, __ATOMIC_SEQ_CST));",
                f"mix ((unsigned long long) __atomic_sub_fetch (&{plain}, {k}, __ATOMIC_ACQ_REL));",
                f"mix ((unsigned long long) __atomic_exchange_n (&{plain}, {k}, __ATOMIC_RELAXED));",
                f"mix ((unsigned long long) __sync_fetch_and_add (&{plain}, {k}));",
                f"mix ((unsigned long long) __sync_nand_and_fetch (&{plain}, {k}));",
                f"mix ((unsigned long long) __sync_bool_compare_and_swap (&{plain}, {plain}, {k}));",
                f"mix ((unsigned long long) __sync_bool_compare_and_swap (&{plain}, {k}, {k + 1}));",
                f"mix ((unsigned long long) __sync_val_compare_and_swap (&{plain}, {k}, {k + 2}));",
                f"mix ((unsigned long long) __sync_lock_test_and_set (&{plain}, {k}));",
                f"mix ((unsigned long long) atomic_exchange (&{target}, {k}));",
            ]))
            lines.append(f"  mix ((unsigned long long) {target});")
        if kind == "packed" and not ctx.mode_safe and self.r.random() < 0.5:
            self.need("complex")
            # A 16-byte one would crash GCC's code: libatomic's cmpxchg16b
            # needs the alignment the packed member lacks.
            lines += ["  pk.z = __builtin_complex (1.5f, -2.0f);", "  pk.z += 0.25f;", "  pk.z *= 2.0f;",
                      "  { float _Complex v = pk.z; mixf (__real__ v); mixf (__imag__ v); }"]
        lines.append(f"  mix ((unsigned long long) {plain});")
        lines.append("}")
        return lines

    def leaf_objsize(self, ctx):
        """Object sizes of an allocation, an `alloc_size` result, a VLA or a member,
        each printed beside the bytes really left in the object and subobject."""
        self.need("objsize")
        self.objsize_id += 1
        oid = self.objsize_id
        words = self.input_words()
        i = self.r.randrange(len(words))
        n = words[i] % 61 + 8
        offset = self.r.randint(0, n - 1)
        kind = self.r.choice(["malloc", "alloc_size", "alloc_size2", "vla", "member", "constant"])
        lines = ["{", f"  size_t n = (size_t) (vin[{i}] % 61) + 8;"]
        cleanup = self.r.random() < 0.4
        if cleanup:
            self.need("cleanup")
        holder = "__attribute__ ((cleanup (cl_free))) " if cleanup else ""
        whole, sub = n, n
        if kind == "malloc":
            lines.append(f"  char *{holder}base = malloc (n);")
            ptr = f"base + {offset}"
        elif kind in ("alloc_size", "alloc_size2"):
            if kind == "alloc_size":
                self.add_global("NOINLINE static void *osalloc (size_t n) __attribute__ ((alloc_size (1)));\n"
                                "NOINLINE static void *osalloc (size_t n) { return malloc (n); }")
                lines.append(f"  char *{holder}base = osalloc (n);")
            else:
                self.add_global("NOINLINE static void *osalloc2 (size_t a, size_t b) "
                                "__attribute__ ((alloc_size (1, 2)));\n"
                                "NOINLINE static void *osalloc2 (size_t a, size_t b) "
                                "{ return malloc (a * b); }")
                lines.append(f"  char *{holder}base = osalloc2 (n, 1);")
            ptr = f"base + {offset}"
        elif kind == "constant":
            n = self.r.randint(8, 64)
            offset = self.r.randint(0, n - 1)
            whole = sub = n
            self.add_global("NOINLINE static void *osalloc (size_t n) __attribute__ ((alloc_size (1)));\n"
                            "NOINLINE static void *osalloc (size_t n) { return malloc (n); }")
            lines.append(f"  char *{holder}base = osalloc ({n});")
            ptr = f"base + {offset}"
        elif kind == "vla":
            lines += ["  char base[n];", "  memset (base, 1, n);"]
            ptr = f"base + {offset}"
        else:
            record = self.name("OS")
            length = self.r.randint(4, 24)
            index = self.r.randint(0, length - 1)
            self.add_global(f"struct {record} {{ int head; char arr[{length}]; int tail; }};")
            lines.append(f"  struct {record} s; memset (&s, 0, sizeof s);")
            ptr = f"&s.arr[{index}]"
            lines.append(f"  size_t whole = sizeof s - __builtin_offsetof (struct {record}, arr) - {index};")
            lines.append(f"  size_t sub = {length - index};")
        if kind != "member":
            if kind == "constant":
                lines.append(f"  size_t whole = {n - offset}, sub = whole; (void) n;")
            else:
                lines.append(f"  size_t whole = n - {offset}, sub = whole;")
        lines.append(f"  char *p = {ptr};")
        lines.append("  mix ((unsigned) *p);" if kind in ("vla", "member") else "  p[0] = 1; mix ((unsigned) p[0]);")
        for mode in range(4):
            for builtin in ("__builtin_object_size", "__builtin_dynamic_object_size"):
                lines.append(f'  printf ("objsize {oid} {mode}{builtin[10]} %zu %zu %zu\\n", '
                             f"(size_t) {builtin} (p, {mode}), whole, sub);")
        if kind in ("malloc", "alloc_size", "alloc_size2", "constant") and not cleanup:
            lines.append("  free (base);")
        lines.append("}")
        return lines

    def leaf_fenv(self, ctx):
        """Floating operations in a mode, their bits and their flags into `hr`."""
        self.need("fenv")
        self.fenv_used = True
        lines = ["{"]
        if not ctx.access:
            lines.append("#pragma STDC FENV_ACCESS ON")
        if self.r.random() < 0.25 and ctx.round is None:
            direction = self.r.choice(ROUND_DIRECTIONS3)
            lines.append(f"#pragma STDC FENV_ROUND {direction}")
            self.need("fenv-round")
        change = self.r.random() < 0.6
        if change:
            lines += ["  int saved = fegetround ();",
                      f"  fesetround ({self.r.choice(DYNAMIC_MODES)});"]
        for _ in range(self.r.randint(1, 4)):
            lines += ["  " + l for l in self.fenv_operation()]
        lines.append("  mixr ((unsigned) fegetround ());")
        if change:
            lines.append("  fesetround (saved);")
        lines.append("}")
        return lines

    def float_value(self, t, allow_nan=False):
        r = self.r
        kind = r.choice(["exact", "inexact", "inexact", "tiny", "huge", "zero"]
                        + (["nan", "inf"] if allow_nan else []))
        sign = "-" if r.random() < 0.3 else ""
        if kind == "exact":
            return f"{sign}{r.randint(0, 64)}.{r.choice(['0', '5', '25', '75'])}"
        if kind == "inexact":
            return sign + r.choice(["0.1", "0.2", "1.0 / 3.0", "2.0 / 3.0", "1.1", "3.14159",
                                    "1e10 / 7.0", "0x1.fffffffffffffp-1", "16777217.0"])
        if kind == "tiny":
            limit = {"float": -126, "double": -1022, "long double": -16382}[t]
            return f"{sign}0x1.8p{limit + r.randint(-3, 2)}"
        if kind == "huge":
            limit = {"float": 127, "double": 1023, "long double": 16383}[t]
            return f"{sign}0x1.cp{limit - r.randint(0, 1)}"
        if kind == "zero":
            return f"{sign}0.0"
        if kind == "nan":
            return "__builtin_nan (\"\")"
        return f"{sign}__builtin_inf ()"

    def fenv_operation(self):
        t = self.r.choice(["float", "double", "double", "long double"])
        suffix = {"float": "f", "double": "", "long double": "L"}[t]
        mixer = {"float": "mixrf", "double": "mixrd", "long double": "mixrld"}[t]
        a, b = self.name("fa"), self.name("fb")
        kind = self.r.choice(["binary", "binary", "constant", "compound", "convert", "call",
                              "compare", "atomic", "static"])
        x, y = self.float_value(t), self.float_value(t)

        def literal(v):
            # A constant of type t: a hexadecimal or decimal spelling with the suffix.
            if "/" in v or "__builtin" in v:
                return f"(({t}) ({v}))"
            return f"{v}{suffix}" if suffix and not v.startswith("0x") else (
                f"{v}{suffix}" if suffix else v)

        decls = [f"static volatile {t} {a} = {x};", f"static volatile {t} {b} = {y};"]
        clear = "feclearexcept (M_ALL);"
        flags = "mixr ((unsigned) fetestexcept (M_ALL));"
        op = self.r.choice(["+", "-", "*", "/"])
        if kind == "binary":
            return decls + [clear, f"{mixer} ({a} {op} {b});", flags]
        if kind == "constant":
            return [clear, f"{mixer} (({t}) ({literal(x)} {op} {literal(y)}));", flags]
        if kind == "compound":
            return decls + [f"{{ {t} c = {a}; {clear} c {op}= {b}; c {op}= {literal(y)}; {mixer} (c); {flags} }}"]
        if kind == "convert":
            conv = self.r.choice([
                ("double", "float", "mixrf"), ("long double", "double", "mixrd"),
                ("long double", "float", "mixrf"), ("long long", "double", "mixrd"),
                ("unsigned long long", "float", "mixrf"), ("long long", "float", "mixrf"),
                ("unsigned long long", "long double", "mixrld")])
            src, dst, m = conv
            if src in ("long long", "unsigned long long"):
                value = self.r.choice(["9007199254740993", "16777217", "123456789012345679",
                                       "-3", "1"])
                if src.startswith("unsigned"):
                    value = self.r.choice(["18446744073709551615", "9007199254740993",
                                           "16777217", "3"])
                value += "LL" if src == "long long" else "ULL"
            else:
                value = self.float_value(src if src != "long double" else "double")
            return [f"static volatile {src} {a} = {value};", clear,
                    f"{m} (({dst}) {a});", flags]
        if kind == "call":
            v = self.float_value("double")
            fn = self.r.choice(["sqrt", "rint", "nearbyint", "fma", "sqrtf", "rintf"])
            if fn == "fma":
                return [f"static volatile double {a} = {v};", f"static volatile double {b} = {y if t == 'double' else '0.1'};",
                        clear, f"mixrd (fma ({a}, {b}, {a}));", flags]
            if fn.endswith("f"):
                return [f"static volatile float {a} = {v};", clear, f"mixrf ({fn} ({a}));", flags]
            value = v.lstrip("-") if fn == "sqrt" else v
            return [f"static volatile double {a} = {value};", clear, f"mixrd ({fn} ({a}));", flags]
        if kind == "compare":
            x = self.float_value(t, allow_nan=True)
            rel = self.r.choice(["<", "<=", ">", ">=", "==", "!="])
            return [f"static volatile {t} {a} = {x};", f"static volatile {t} {b} = {y};", clear,
                    f"mixr ((unsigned) ({a} {rel} {b}));", flags]
        if kind == "atomic":
            self.include("stdatomic.h")
            self.need("atomic")
            return [f"static volatile {t} {b} = {y};", f"{{ static _Atomic {t} at; at = {literal(x)};",
                    clear, f"at {op}= {b}; at += {literal(y)}; {mixer} (at); {flags} }}"]
        # A static initializer, evaluated during translation in the constant
        # mode: of finite operands whose result Clang can fold (no NaN, no
        # division by zero, which it refuses to fold, and no overflow).
        x, y = (self.r.choice(["1.0", "0.1", "1.0 / 3.0", "-2.5", "3.0", "0x1.8p-3"])
                for _ in range(2))
        return [f"{{ static const {t} sc = {literal(x)} {op} {literal(y)}; {mixer} (sc); }}"]


def generate(seed, shapes="r1", only=None):
    """The program of `seed`; the same seed always gives the same program."""
    if shapes == "r2":
        return ShapeGenerator(seed, only).program()
    if shapes == "r3":
        return ComposeGenerator(seed, only).program()
    return Generator(seed).program()


# --------------------------------------------------------------------- runner
def run(command, timeout=60, cwd=None):
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=timeout,
                                cwd=cwd, errors="replace")
        return result.returncode, result.stdout, result.stderr
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def tail(stderr):
    """What a record keeps of a compiler's standard error: the panic or first
    error line, then the end."""
    lines = stderr.splitlines()
    at = next((i for i, l in enumerate(lines)
               if "panicked" in l or "internal error" in l or "error" in l), None)
    first = "\n".join(lines[at:at + 3]) if at is not None else ""
    return (first[:400] + "\n...\n" + stderr[-1600:]) if first and first not in stderr[-1600:] \
        else stderr[-2000:]


def crashed(status, stderr):
    if status == "timeout":
        return True
    if isinstance(status, int) and status < 0:
        return True
    return any(marker in stderr for marker in CRASH_MARKERS)


def checksum_lines(stdout, keep_objsize):
    """The lines every compiler compares; with `keep_objsize`, also those only
    bcc's arms under one identity compare (object sizes, the third round's
    `fenv` hash)."""
    lines = [l for l in stdout.splitlines() if not l.startswith("flags ")]
    return "\n".join(l for l in lines if keep_objsize or not l.startswith(R3_PRIVATE))


def objsize_unsound(stdout):
    """The third round's `objsize ID MODE ANSWER WHOLE SUB` lines whose answer
    breaks the contract: modes 0 and 1 answer at least the bytes left in the
    object (0) or subobject (1), or `(size_t) -1`; modes 2 and 3 at most
    those, or 0. `MODE` ends in `o` for `__builtin_object_size` and `d` for
    the dynamic one; GCC's dynamic answers may be exact where the static
    ones are bounds, and both obey the same inequality."""
    bad = []
    for line in stdout.splitlines():
        parts = line.split()
        if len(parts) != 6 or parts[0] != "objsize":
            continue
        mode = int(parts[2][0])
        answer, whole, sub = (int(p) for p in parts[3:])
        left = whole if mode in (0, 2) else sub
        if mode < 2:
            sound = answer == (1 << 64) - 1 or answer >= left
        else:
            sound = answer == 0 or answer <= left
        if not sound:
            bad.append(line)
    return bad


def flags_line(stdout):
    return next((l for l in stdout.splitlines() if l.startswith("flags ")), None)


class Runner:
    def __init__(self, bcc, output, arms, gcc, gcc14, passes, emit_ir, save_ir=None,
                 shapes="r1", clang=None, matrix_every=0, wasm_runner=None, only=None):
        self.bcc = bcc
        self.output = Path(output)
        self.arms = arms
        self.gcc = gcc
        self.gcc14 = gcc14
        self.passes = passes
        self.emit_ir = emit_ir
        self.save_ir = save_ir
        self.shapes = shapes
        self.clang = clang
        self.matrix_every = matrix_every
        self.wasm_runner = wasm_runner
        self.only = only

    def compile_and_run(self, directory, tag, source, options, interpret):
        if interpret:
            status, stdout, stderr = run([self.bcc, str(source)] + options, timeout=120)
            return status, stdout, stderr, "run"
        wasm = any(o.startswith("--target=wasm32") for o in options)
        exe = directory / f"{tag}.{'wasm' if wasm else 'exe'}"
        status, stdout, stderr = run([self.bcc, str(source), "-o", str(exe)] + options,
                                     timeout=180)
        if status != 0:
            return status, stdout, stderr, "compile"
        if wasm:
            command = ["node", "--no-warnings", "--stack-size=4000", self.wasm_runner, str(exe)]
        else:
            command = [str(exe)]
        status, stdout, run_err = run(command, timeout=60)
        exe.unlink(missing_ok=True)
        return status, stdout, stderr + run_err, "run"

    def external_arm(self, directory, tag, source, program, compiler, level, extra=()):
        """Compile and run with a reference compiler: gcc13, gcc14 or clang."""
        exe = directory / f"{tag}.exe"
        # GCC calls libatomic for an atomic structure and floating compound
        # assignment; bcc and Clang add it themselves.
        link = ["-latomic"] if "atomic" in program.features else []
        link = link + program.external_link
        options = program.gcc_options() + [level, "-w", "-fno-builtin-printf"] + list(extra) \
            + link
        if compiler == "gcc14":
            asm = directory / f"{tag}.s"
            compile_options = [o for o in options if o not in ("-lm", "-latomic")]
            status, _, stderr = run([self.gcc14, str(source), "-S", "-o", str(asm)]
                                    + compile_options)
            if status != 0:
                return status, "", stderr, "compile"
            status, _, stderr = run([self.gcc, str(asm), "-o", str(exe)]
                                    + [o for o in options if o in ("-lm", "-latomic")])
            asm.unlink(missing_ok=True)
        else:
            driver = self.clang if compiler == "clang" else self.gcc
            if compiler == "clang":
                options = program.bcc_options() + [level, "-w", "-fno-builtin-printf"] \
                    + list(extra) + link
            status, _, stderr = run([driver, str(source), "-o", str(exe)] + options)
        if status != 0:
            return status, "", stderr, "compile"
        status, stdout, run_err = run([str(exe)], timeout=60)
        exe.unlink(missing_ok=True)
        return status, stdout, run_err, "run"

    # Kept for the first round's callers and tests.
    def gcc_arm(self, directory, tag, source, program, level, gcc14, extra=()):
        return self.external_arm(directory, tag, source, program,
                                 "gcc14" if gcc14 else "gcc13", level, extra)

    def arms_for(self, program, identity):
        arms = dict((a, ARMS[a]) for a in self.arms)
        if self.passes:
            for index, passes in enumerate(self.passes):
                arms[f"P{index}"] = ["--interpret", f"--passes={passes}"]
        if self.matrix_every and program.seed % self.matrix_every == 0:
            arms.update(MATRIX)
        if self.wasm_runner and identity == "clang" and program.wasm():
            arms.update(WASM_ARMS)
        return arms

    def reference(self, record, directory, source, identity, base):
        """The reference run: the interpreter, or LLVM at O0 where the interpreter refuses."""
        ref = self.compile_and_run(directory, f"{identity}-ref", source, base + REFERENCE, True)
        status, stdout, stderr, stage = ref
        if crashed(status, stderr):
            record["findings"].append({"identity": identity, "arm": "ref", "kind": "crash",
                                       "status": str(status), "stderr": tail(stderr)})
            return None, None
        if status != 0 and "checksum" not in stdout and any(m in stderr for m in REFUSALS):
            # Refused by name during translation, which every arm shares.
            lines = [l for l in stderr.splitlines() if any(m in l for m in REFUSALS)]
            record["refusals"].append({"identity": identity, "arm": "ref",
                                       "message": next((l for l in lines if "error" in l),
                                                       lines[0])[-300:]})
            return None, None
        refused = next((l for l in stderr.splitlines() if "unsupported by the interpreter" in l),
                       None)
        if refused or "undefined behaviour" in stderr:
            if refused:
                record["refusals"].append({"identity": identity, "message": refused[-300:]})
            else:
                record["findings"].append({"identity": identity, "arm": "ref",
                                           "kind": "interpreter-ub", "status": str(status),
                                           "stdout": stdout[-400:], "expected": "",
                                           "stderr": tail(stderr)})
            fallback = self.compile_and_run(directory, f"{identity}-A0ref", source,
                                            base + ARMS["A0"], False)
            if fallback[3] != "run" or crashed(fallback[0], fallback[2]) \
                    or "checksum" not in fallback[1]:
                record["skipped"].append({"identity": identity, "status": str(fallback[0]),
                                          "stderr": fallback[2][-600:]})
                return None, None
            return fallback, "A0"
        if "checksum" not in stdout or "interpreter stopped" in stderr:
            record["skipped"].append({"identity": identity, "status": str(status),
                                      "stderr": stderr[-600:]})
            return None, None
        return ref, "ref"

    def one(self, seed):
        program = generate(seed, self.shapes, self.only)
        directory = self.output / f"s{seed}"
        directory.mkdir(parents=True, exist_ok=True)
        source = directory / "p.c"
        source.write_text(program.source)
        record = {"seed": seed, "features": sorted(program.features), "arms": {},
                  "findings": [], "skipped": [], "refusals": []}
        references = {}
        for identity in program.identities():
            base = IDENTITIES[identity] + program.identity_options(identity)
            ref, ref_arm = self.reference(record, directory, source, identity, base)
            if ref is None:
                continue
            status, stdout, stderr, stage = ref
            if program.round == 1 and any(l.startswith("objsize ") and not l.endswith(" 0")
                                          for l in stdout.splitlines()):
                record["findings"].append({"identity": identity, "arm": "ref",
                                           "kind": "objsize-unsound", "status": str(status),
                                           "stdout": stdout[-400:], "expected": "",
                                           "stderr": ""})
            unsound = objsize_unsound(stdout)
            if unsound:
                record["findings"].append({"identity": identity, "arm": "ref",
                                           "kind": "objsize-unsound", "status": str(status),
                                           "stdout": "\n".join(unsound)[-400:], "expected": "",
                                           "stderr": ""})
            references[identity] = (status, stdout)
            record["arms"][f"{identity}-{ref_arm}"] = [str(status), stdout]
            arms = self.arms_for(program, identity)
            if ref_arm == "A0":
                arms.pop("A0", None)
            raised = {}
            wasm = {}
            optimized = None
            for arm, flags in arms.items():
                interpret = "--interpret" in flags
                extra = ["-DSWEEP_FLAGS"] if "flags" in program.features and not interpret else []
                got = self.compile_and_run(directory, f"{identity}-{arm}", source,
                                           base + flags + extra, interpret)
                if arm in WASM_ARMS and program.wasm() == "self":
                    wasm[arm] = got
                    continue
                if arm == "I1":
                    optimized = got
                # How precise an object size is depends on what ran before
                # the queries were answered (a pointer kept in a stack slot
                # without the optimizer is unknown): the third round
                # compares the exact answers of arms with bcc's optimizer
                # with I1's, and those without with the reference's.
                same_sizes = optimized if program.round == 3 and "--opt=bcc" in flags \
                    else None
                self.compare(record, identity, arm, ref, got, keep_objsize=True,
                             same_sizes=same_sizes)
                if extra and got[3] == "run":
                    raised[arm] = flags_line(got[1])
            if len(wasm) == 2:
                # Not comparable with the host's reference: the wasm arms only
                # compare with each other, and neither may crash.
                w0, w1 = wasm["W0"], wasm["W1"]
                self.compare(record, identity, "W0", w0, w0, keep_objsize=True)
                self.compare(record, identity, "W1", w0, w1, keep_objsize=True)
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
                                               "stderr": tail(stderr)})
        if program.round >= 2 and len(references) == 2 \
                and "unsigned-bitfields" not in program.features:
            (gs, go), (cs, co) = references["gcc"], references["clang"]
            if (str(gs), checksum_lines(go, program.round == 2)) != \
                    (str(cs), checksum_lines(co, program.round == 2)):
                record["findings"].append({"identity": "both", "arm": "identity",
                                           "kind": "identity", "status": f"{gs} vs {cs}",
                                           "stdout": co[-400:], "expected": go[-400:],
                                           "stderr": ""})
        self.externals(record, directory, source, program, references)
        if not record["findings"] and not record["skipped"]:
            source.unlink()
            directory.rmdir()
        return record

    def externals(self, record, directory, source, program, references):
        if not self.gcc:
            return
        compilers = program.external_compilers(self.gcc14, self.clang)
        external, judged = {}, set()
        for compiler in compilers:
            identity = "clang" if compiler == "clang" and "clang" in references else "gcc"
            reference = references.get(identity)
            if not reference:
                continue
            judged.add(identity)
            for level in ("-O0", "-O2"):
                got = self.external_arm(directory, f"{compiler}{level}", source, program,
                                        compiler, level)
                self.compare(record, identity, f"{compiler}{level}",
                             (reference[0], reference[1], "", "run"), got,
                             keep_objsize=False, external=True)
                if got[3] == "run":
                    external[f"{compiler}{level}"] = (str(got[0]), checksum_lines(got[1], False))
        # The interpreter is wrong where every reference compiler that ran
        # agrees on an answer that the reference of no identity they were
        # compared with gives (the identities may differ, as for _Float16).
        answers = set(external.values())
        mine = {(str(references[i][0]), checksum_lines(references[i][1], False)) for i in judged}
        if len({k[:-3] for k in external}) >= 2 and len(answers) == 1 and mine \
                and not answers & mine:
            ref = references[sorted(judged)[0]]
            record["findings"].append({"identity": "all", "arm": "ref", "kind": "ref-vs-externals",
                                       "status": str(ref[0]), "stdout": ref[1][-400:],
                                       "expected": str(answers), "stderr": ""})
        if program.round != 1:
            return
        # Unoptimized, GCC runs every comparison as written, as bcc's
        # GCC identity does: `<` raises invalid for a NaN, `==` does not.
        # GCC still folds a condition that a NaN constant decides
        # (`(NaN >= b) && !(NaN != b)` is 0 at -O0, its comparison
        # gone), where bcc keeps an observable environment's, so only
        # programs whose NaNs all come from volatile objects compare.
        native = record.get("raised", {}).get("gcc", {}).get("B0")
        constant_nan = any("__builtin_nan" in line and "volatile" not in line
                           for line in program.source.splitlines())
        if native and not constant_nan and compilers and compilers[0] == "gcc13":
            got = self.external_arm(directory, "gcc13-flags", source, program, "gcc13", "-O0",
                                    ["-DSWEEP_FLAGS"])
            if got[3] == "run" and flags_line(got[1]) != native:
                record["findings"].append({"identity": "gcc", "arm": "gcc13-O0-flags",
                                           "kind": "flags", "status": str(got[0]),
                                           "stdout": f"{flags_line(got[1])} vs B0 {native}",
                                           "expected": "", "stderr": ""})

    def compare(self, record, identity, arm, ref, got, keep_objsize, external=False,
                same_sizes=None):
        status, stdout, stderr, stage = got
        record["arms"][f"{identity}-{arm}"] = [str(status), stdout[-200:]]
        if not external and crashed(status, stderr):
            kind = "crash"
        elif stage == "compile" and not external and any(m in stderr for m in REFUSALS):
            # Refused by name, like the interpreter's unsupported features.
            lines = [l for l in stderr.splitlines() if any(m in l for m in REFUSALS)]
            message = next((l for l in lines if "error" in l), lines[0])
            record.setdefault("refusals", []).append({"identity": identity, "arm": arm,
                                                      "message": message[-300:]})
            return
        elif stage == "compile":
            kind = "external-compile" if external else "compile"
        elif (str(status), checksum_lines(stdout, keep_objsize)) != \
                (str(ref[0]), checksum_lines(ref[1], keep_objsize)):
            same = checksum_lines(stdout, False) == checksum_lines(ref[1], False)
            fenv = [l for l in stdout.splitlines() if l.startswith("fenv ")] != \
                [l for l in ref[1].splitlines() if l.startswith("fenv ")]
            sizes = [l for l in stdout.splitlines() if l.startswith("objsize ")]
            if not same or str(status) != str(ref[0]):
                kind = "mismatch"
            elif fenv:
                kind = "fenv"
            elif same_sizes is not None and same_sizes[3] == "run" and sizes == \
                    [l for l in same_sizes[1].splitlines() if l.startswith("objsize ")]:
                return
            else:
                kind = "objsize-exact"
        else:
            return
        record["findings"].append({"identity": identity, "arm": arm, "kind": kind,
                                   "status": str(status), "stdout": stdout[-400:],
                                   "expected": ref[1][-400:], "stderr": tail(stderr)})


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bcc", help="the bcc-rust binary")
    parser.add_argument("--output", help="directory for failing programs and results.jsonl")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--count", type=int, default=100)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--arms", default=",".join(DEFAULT_ARMS),
                        help="comma-separated subset of " + ",".join(ARMS))
    parser.add_argument("--passes", action="append", default=[],
                        help="add an interpreter arm with this --passes list (repeatable)")
    parser.add_argument("--gcc", default=shutil.which("gcc"), help="system gcc ('' to skip)")
    parser.add_argument("--gcc14", default="", help="GCC 14 driver that accepts -S")
    parser.add_argument("--emit-ir", action="store_true",
                        help="also check that --emit=ir --opt=bcc succeeds")
    parser.add_argument("--save-ir", metavar="DIR",
                        help="with --emit-ir, write each program's optimized IR to DIR")
    parser.add_argument("--shapes", choices=["r1", "r2", "r3"], default="r1",
                        help="the first round's program shapes, the second's or the third's")
    parser.add_argument("--only", default="",
                        help="with --shapes r2, a comma-separated subset of its sections")
    parser.add_argument("--clang", default="",
                        help="a Clang driver to compare with at -O0 and -O2 ('' to skip)")
    parser.add_argument("--matrix-every", type=int, default=0, metavar="N",
                        help="run every Nth program also at each LLVM level, with and "
                             "without --opt=bcc")
    parser.add_argument("--wasm", action="store_true",
                        help="add the WebAssembly arms (W0, W1) under Node for the shapes "
                             "that allow them")
    parser.add_argument("--print", type=int, metavar="SEED",
                        help="print the program of SEED and exit")
    args = parser.parse_args()
    if args.print is not None:
        only = [o for o in args.only.split(",") if o] or None
        program = generate(args.print, args.shapes, only)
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
    only = [o for o in args.only.split(",") if o] or None
    if only and set(only) - set(ShapeGenerator.SECTIONS):
        parser.error(f"unknown sections {sorted(set(only) - set(ShapeGenerator.SECTIONS))}")
    wasm_runner = str(Path(__file__).resolve().parent / "wasm" / "run.mjs") if args.wasm else None
    runner = Runner(os.path.abspath(args.bcc), output, arms, args.gcc, args.gcc14, args.passes,
                    args.emit_ir, args.save_ir, args.shapes, args.clang, args.matrix_every,
                    wasm_runner, only)
    counts = Counter()
    seeds = range(args.seed, args.seed + args.count)
    with open(output / "results.jsonl", "a") as log, ThreadPoolExecutor(args.jobs) as pool:
        for record in pool.map(runner.one, seeds):
            counts["programs"] += 1
            counts["skipped"] += len(record["skipped"])
            for refusal in record.get("refusals", []):
                counts[f"refused {refusal['identity']}"] += 1
            for arm in record["arms"]:
                counts["arm " + arm] += 1
            for finding in record["findings"]:
                counts[f"finding {finding['kind']}"] += 1
                print(f"seed {record['seed']}: {finding['identity']} {finding['arm']} "
                      f"{finding['kind']} (status {finding['status']})", flush=True)
            if record["findings"] or record["skipped"] or record.get("refusals"):
                log.write(json.dumps(record) + "\n")
                log.flush()
            if counts["programs"] % 50 == 0:
                # A chunk stopped early still says how far it got, and what
                # it counted up to there.
                print(f"progress {counts['programs']} through seed {record['seed']}", flush=True)
                (output / "counts.json").write_text(json.dumps(counts, indent=1) + "\n")
    (output / "counts.json").write_text(json.dumps(counts, indent=1) + "\n")
    for key in sorted(counts):
        print(f"{key}: {counts[key]}")
    return 1 if any(k.startswith("finding") for k in counts) else 0


if __name__ == "__main__":
    sys.exit(main())
