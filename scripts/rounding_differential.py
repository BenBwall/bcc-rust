#!/usr/bin/env python3
"""Differential test of dynamic rounding modes on generated C.

Each seed makes one C program of `--cases` cases. A case computes one
operation in one context and, run under each of the four rounding modes
(`fesetround`), prints the result's bits and `fetestexcept(FE_ALL_EXCEPT)`
after clearing the flags:

- operations: `+ - * /` and compound assignment on `float`, `double` and
  x87 `long double`; conversions among the three and from and to the
  integer types of 8 to 64 bits, signed and unsigned (to an integer only
  in range, which truncates in every mode); `fma`, `sqrt`, `rint`,
  `nearbyint`, `lrint`, `llrint`, `round`, `floor`, `ceil` and `trunc` of
  `float` and `double`; the relational and equality operators and the
  quiet comparison macros, whose result is printed with the flags;
- operand classes: exact, inexact, halfway cases, subnormals, values that
  overflow and underflow, signed zeros, infinities and NaNs (quiet ones;
  a comparison also takes a NaN to show "invalid");
- contexts: a constant expression in a function body (`1.0 / 3.0`),
  variable operands (read from `volatile` objects), one of each, and the
  initializer of a `static` object, which is evaluated during translation
  in the default mode and raises nothing; with `--extended`, also
  constant-looking operations in contexts evaluated at run time: an array
  bound (alone, which makes the array variable length, or beside a
  `volatile` operand), a subscript, a condition, a `return` and an
  argument.

The environment is made accessible by `#pragma STDC FENV_ACCESS ON` at the
top of the file (`--access pragma`) or by `-frounding-math` (`--access
option`). With `--access round`, the pragma is on and each case function
also starts with `#pragma STDC FENV_ROUND` naming a direction
(`FE_UPWARD`, `FE_DOWNWARD`, `FE_TOWARDZERO`, `FE_TONEAREST` or
`FE_DYNAMIC`), with `<fenv.h>`'s direction macros undefined (Clang ignores
a direction that is a number), and no static initializer (which would
round in the constant mode during translation); the references then
compile an emulation of the constant
mode, C23 §7.6.2p5's: under `FENV_ACCESS`, a case whose operation the
identity's compiler computes in the constant mode saves the dynamic mode,
installs the constant one around the operation and restores it. Under the
Clang identity those are the operators, conversions, `fma`, `rint` and
`nearbyint`; GCC ignores the pragma, so its emulation is the program
without it. Clang's own build of the pragma program (`clang-pragma-O0`),
which marks the operations but computes them in the dynamic mode, is
counted apart. Every bcc arm must print the same:

    I0  --interpret
    I1  --interpret --opt=bcc
    A0  --llvm-opt=O0
    A1  --opt=bcc --llvm-opt=O2 --llvm-codegen-only
    A2  --llvm-opt=O2
    A3  --opt=bcc --llvm-opt=O2
    B0  --backend=native
    B1  --opt=bcc --backend=native
    B0-obj, B1-obj  B0 and B1 through the direct object writer

under both identities (`--identities`). The references are `gcc
-frounding-math` at `-O0` and `-O2` and `clang -ffp-model=strict` at `-O0`
and `-O2` (`--references`), where `clang` is `--clang`: the pinned
`target/llvm/bin/clang` when it is built, else the one on `PATH`; GCC ignores the pragma and has known
`-frounding-math` gaps, so where its two levels disagree with each other it
is no oracle for that line, and a line where bcc agrees with neither
reference is a three-way disagreement, reported apart. A disagreement among
bcc's arms is a finding.

    python3 scripts/rounding_differential.py --bcc <bcc-rust> \\
        --output <dir> --seed 1 --count 20 --cases 300 --jobs 2

With `--types`, cases also compute in `__float128`, `_Float16` and
`__bf16` (any of `f128,f16,bf16`): the four operations (and `sqrtf128`),
compound assignment, conversions to and from every other floating type
and the integers, and comparisons, on operands of the same classes. The
interpreter computes these types in software in the program's mode but
does not model their flags, so such a case prints 0 for its flags rather
than read them. LLVM 23 miscompiles `__bf16` conversions in strict code,
which bcc refuses by name, so the LLVM arms are left out of programs with
`__bf16`.

Linux x86-64 only: the programs run on the host.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import struct
import subprocess
import sys

ARMS = {
    "I0": ["--interpret"],
    "I1": ["--interpret", "--opt=bcc"],
    "A0": ["--llvm-opt=O0"],
    "A1": ["--opt=bcc", "--llvm-opt=O2", "--llvm-codegen-only"],
    "A2": ["--llvm-opt=O2"],
    "A3": ["--opt=bcc", "--llvm-opt=O2"],
    "B0": ["--backend=native"],
    "B1": ["--opt=bcc", "--backend=native"],
    "B0-obj": ["--backend=native", "--native-object"],
    "B1-obj": ["--opt=bcc", "--backend=native", "--native-object"],
}
# The pinned Clang the repository builds, the reference `--clang` defaults to.
PINNED_CLANG = Path(__file__).resolve().parent.parent / "target" / "llvm" / "bin" / "clang"
REFERENCES = {
    "gcc-O0": ["gcc", "-O0", "-frounding-math"],
    "gcc-O2": ["gcc", "-O2", "-frounding-math"],
    "clang-O0": ["clang", "-O0", "-ffp-model=strict"],
    "clang-O2": ["clang", "-O2", "-ffp-model=strict"],
}
MODES = ("FE_TONEAREST", "FE_UPWARD", "FE_DOWNWARD", "FE_TOWARDZERO")
FLOATS = ("float", "double", "long double")
# The types `--types` adds, by name: computed in software by the interpreter.
WIDE_TYPES = {"f128": "__float128", "f16": "_Float16", "bf16": "__bf16"}
SIZES = {"float": 4, "double": 8, "long double": 10, "__float128": 16, "_Float16": 2,
         "__bf16": 2}
# Exponent ranges: (least subnormal power, least normal, greatest normal).
RANGES = {"float": (-149, -126, 127), "double": (-1074, -1022, 1023),
          "long double": (-1074, -1022, 1023), "__float128": (-16494, -16382, 16383),
          "_Float16": (-24, -14, 15), "__bf16": (-133, -126, 127)}
INTEGERS = [(f"{'' if signed else 'u'}int{bits}_t", bits, signed)
            for bits in (8, 16, 32, 64) for signed in (True, False)]
CONTEXTS = ("constant", "variable", "mixed", "static")
ROUND_DIRECTIONS = ("FE_UPWARD", "FE_DOWNWARD", "FE_TOWARDZERO", "FE_TONEAREST", "FE_DYNAMIC")
# The functions whose calls Clang computes in a constant rounding mode
# under its default `-fmath-errno`: the constrained intrinsics it makes of
# them take a rounding mode.
CLANG_ROUNDED_CALLS = ("fma", "fmaf", "rint", "rintf", "nearbyint", "nearbyintf")
FUNCTIONS = ("sqrt", "rint", "nearbyint", "round", "floor", "ceil", "trunc")


def double_hex(value):
    """A C hexadecimal floating constant for the Python float `value`."""
    if value != value:
        return "__builtin_nan(\"\")"
    if value in (float("inf"), float("-inf")):
        return ("-" if value < 0 else "") + "__builtin_inf()"
    return value.hex()


class Values:
    """Operand values of every class, as C constant spellings with the
    Python double each stands for (exactly, for `double`)."""

    def __init__(self, rng):
        self.rng = rng

    def pick(self, type_, allow_nan=True, allow_inf=True):
        rng = self.rng
        classes = ["exact", "inexact", "halfway", "subnormal", "huge", "tiny", "zero"]
        if allow_inf:
            classes.append("infinity")
        if allow_nan:
            classes.append("nan")
        kind = rng.choice(classes)
        sign = -1.0 if rng.random() < 0.3 else 1.0
        if kind == "exact":
            value = float(rng.randint(-64, 64)) / (1 << rng.randint(0, 4))
        elif kind == "inexact":
            value = rng.choice([0.1, 0.2, 0.3, 1.0 / 3.0, 2.0 / 3.0, 1.1, 1e-3, 3.14159, 1e10 / 7])
            value *= sign
        elif kind == "halfway":
            # A double whose rounding to float is a tie, or 2^53 + 1 as an
            # integer-valued sum operand.
            mantissa = rng.randint(1 << 23, (1 << 24) - 1)
            value = sign * (mantissa * 2 + 1) * 2.0 ** (rng.randint(-30, 30) - 24)
        elif kind == "subnormal":
            limit = RANGES[type_][0]
            if type_ == "__float128":
                return self.quad(sign, rng.randint(1, 7), rng.randint(limit, limit + 20))
            value = sign * 2.0 ** rng.randint(limit, limit + 20) * rng.randint(1, 7)
        elif kind == "huge":
            exponent = RANGES[type_][2]
            if type_ == "__float128":
                return self.quad(sign, rng.choice([4, 6, 7]), exponent - 2 - rng.randint(0, 2))
            value = sign * 2.0 ** (exponent - rng.randint(0, 2)) * rng.choice([1.0, 1.5, 1.75])
        elif kind == "tiny":
            exponent = RANGES[type_][1]
            if type_ == "__float128":
                return self.quad(sign, rng.choice([4, 5, 6]), exponent - 2 + rng.randint(0, 3))
            value = sign * 2.0 ** (exponent + rng.randint(0, 3)) * rng.choice([1.0, 1.25, 1.5])
        elif kind == "zero":
            value = sign * 0.0
        elif kind == "infinity":
            value = sign * float("inf")
        else:
            value = float("nan")
        return self.spell(value, type_)

    @staticmethod
    def quad(sign, mantissa, exponent):
        """A `__float128` constant `sign × mantissa × 2^exponent`, beyond a
        double's range."""
        return f"({'-' if sign < 0 else ''}0x{mantissa}p{exponent:+d}Q)"

    def spell(self, value, type_):
        if type_ in ("__float128", "_Float16", "__bf16"):
            return self.spell_wide(value, type_)
        suffix = {"float": "f", "double": "", "long double": "L"}[type_]
        if value != value:
            builtin = {"float": "__builtin_nanf", "double": "__builtin_nan",
                       "long double": "__builtin_nanl"}[type_]
            return f'{builtin}("")'
        if value in (float("inf"), float("-inf")):
            builtin = {"float": "__builtin_inff", "double": "__builtin_inf",
                       "long double": "__builtin_infl"}[type_]
            return ("-" if value < 0 else "") + f"{builtin}()"
        if type_ == "float":
            # A float constant: round the double to float first, so that the
            # constant is exact and its conversion raises nothing.
            value = struct.unpack("f", struct.pack("f", value))[0] if abs(value) < 3.4e38 else value
        return f"({value.hex()}{suffix})"

    def spell_wide(self, value, type_):
        """A constant of `__float128`, `_Float16` or `__bf16`: one of the
        type's own values, rounded to it first, so that converting the
        constant raises nothing; the narrow types are cast from `float`."""
        if value != value:
            special = '__builtin_nanf("")'
        elif value in (float("inf"), float("-inf")):
            special = ("-" if value < 0 else "") + "__builtin_inff()"
        else:
            special = None
        if type_ == "__float128":
            return f"((__float128) {special})" if special else f"({value.hex()}Q)"
        if special:
            return f"(({type_}) {special})"
        if type_ == "_Float16":
            try:
                value = struct.unpack("e", struct.pack("e", value))[0]
            except OverflowError:
                value = float("inf") if value > 0 else float("-inf")
                return f"(({type_}) {'-' if value < 0 else ''}__builtin_inff())"
        else:
            bits = struct.unpack("I", struct.pack("f", value))[0] if abs(value) < 3.4e38 else None
            if bits is None:
                return f"(({type_}) {'-' if value < 0 else ''}__builtin_inff())"
            # To nearest, ties to even, at bfloat16's 8 bits.
            rest = bits & 0xFFFF
            bits >>= 16
            if rest > 0x8000 or (rest == 0x8000 and bits & 1):
                bits += 1
            value = struct.unpack("f", struct.pack("I", (bits & 0xFFFF) << 16))[0]
            if value in (float("inf"), float("-inf")):
                return f"(({type_}) {'-' if value < 0 else ''}__builtin_inff())"
        return f"(({type_}) {value.hex()}f)"


class Program:
    """One generated program: its cases and their source."""

    def __init__(self, seed, cases, access, extended=False, identity="clang", emulate=False,
                 types=()):
        """`access` is `pragma`, `option` or `round`; for `round`,
        `emulate` makes the reference program, which installs the constant
        mode with `fesetround` where the `identity`'s compiler computes in
        it."""
        self.extended = extended
        self.floats = FLOATS + tuple(WIDE_TYPES[name] for name in types)
        self.wide = False
        self.identity = identity
        self.emulate = emulate
        self.direction = None
        self.bracket = False
        self.rng = random.Random(seed)
        self.values = Values(self.rng)
        self.access = access
        self.globals = []
        self.functions = []
        self.count = cases
        self.index = 0

    def source(self):
        for _ in range(self.count):
            self.case()
        lines = []
        if self.access in ("pragma", "round"):
            lines.append("#pragma STDC FENV_ACCESS ON")
        lines += [
            "#include <fenv.h>",
            "#include <math.h>",
            "#include <stdint.h>",
            "#include <stdio.h>",
            "#include <string.h>",
            "__float128 sqrtf128(__float128);" if "__float128" in self.floats else "",
            "static void report(int mode, int id, const void *bytes, int size, int flags) {",
            "    const unsigned char *b = bytes;",
            "    printf(\"%d %d \", mode, id);",
            "    for (int i = size - 1; i >= 0; i--) printf(\"%02x\", b[i]);",
            "    printf(\" %x\\n\", flags & FE_ALL_EXCEPT);",
            "}",
        ]
        modes = MODES
        if self.access == "round":
            names = [mode.replace("FE_", "M_") for mode in MODES]
            lines.append("enum { " + ", ".join(f"{name} = {mode}"
                                               for name, mode in zip(names, MODES)) + " };")
            if not self.emulate:
                lines += [f"#undef {direction}" for direction in ROUND_DIRECTIONS]
            modes = names
        lines += self.globals
        lines += self.functions
        lines += [
            "int main(void) {",
            f"    static const int modes[] = {{ {', '.join(modes)} }};",
            "    for (int m = 0; m < 4; m++) {",
            "        fesetround(modes[m]);",
        ]
        lines += [f"        case{i}(m);" for i in range(self.index)]
        lines += ["    }", f"    fesetround({modes[0]});", "    return 0;", "}"]
        return "\n".join(lines) + "\n"

    def operand(self, type_, context, slot, value):
        """`value` (a constant spelling) as an operand in `context`: the
        constant itself, or a `volatile` global holding it."""
        variable = context == "variable" or (context == "mixed" and slot == 0)
        if type_ in WIDE_TYPES.values():
            self.wide = True
        if not variable:
            return value
        name = f"g{self.index}_{slot}"
        self.globals.append(f"static volatile {type_} {name} = {value};")
        return name

    def emit(self, type_, context, expression, setup=""):
        """A case function computing `expression` of type `type_`."""
        size = SIZES.get(type_, None)
        if type_ in ("int", "long"):
            size = 4 if type_ == "int" else 8
        if type_.endswith("_t"):
            size = int(type_.lstrip("u").removeprefix("int").removesuffix("_t")) // 8
        index = self.index
        self.index += 1
        body = [f"static void case{index}(int mode) {{"]
        body += self.round_pragma()
        bracket = self.emulated_bracket()
        if context == "static":
            body.append(f"    static const {type_} r = {expression};")
            body.append("    feclearexcept(FE_ALL_EXCEPT);")
        else:
            body.append("    feclearexcept(FE_ALL_EXCEPT);")
            if bracket:
                body.append(f"    int saved = fegetround(); fesetround({self.direction});")
            if setup:
                body.append(f"    {setup}")
            body.append(f"    {type_} r = {expression};")
        # The interpreter does not model these types' flags.
        if self.wide or type_ in WIDE_TYPES.values():
            body.append("    int flags = 0;")
        else:
            body.append("    int flags = fetestexcept(FE_ALL_EXCEPT);")
        self.wide = False
        if bracket:
            body.append("    fesetround(saved);")
        body.append(f"    report(mode, {index}, &r, {size}, flags);")
        body.append("}")
        self.functions.append("\n".join(body))

    def round_pragma(self):
        """The `FENV_ROUND` pragma that starts a function of the case being
        generated in the pragma program."""
        if self.access != "round" or self.emulate:
            return []
        return [f"#pragma STDC FENV_ROUND {self.direction}"]

    def emulated_bracket(self):
        """Whether the reference installs the case's constant mode around
        its operation."""
        return (self.emulate and self.bracket and self.identity == "clang"
                and self.direction != "FE_DYNAMIC")

    def case(self):
        rng = self.rng
        kinds = ["arith", "arith", "arith", "compound", "convert", "convert",
                 "to_int", "from_int", "function", "fma", "lrint", "compare"]
        if self.extended:
            kinds += ["runtime", "runtime", "runtime"]
        kind = rng.choice(kinds)
        context = rng.choice(CONTEXTS)
        if self.access == "round":
            self.direction = rng.choice(ROUND_DIRECTIONS)
            if context == "static":
                context = "constant"
        # Every operation but these rounds in a constant mode.
        self.bracket = kind not in ("to_int", "lrint", "compare", "function")
        getattr(self, kind)(context)

    # Small positive operands whose quotients and differences stay small,
    # with inexact ones among them, for the run-time contexts.
    SMALL = ["1.0", "0.1", "3.0", "(1.0 - 0x1p-54)", "0.5", "7.0", "(2.0 / 3.0)", "0x1.8p-1"]

    def runtime(self, context):
        """An inexact-or-exact `double` operation in a context evaluated at
        run time though it looks constant: an array bound (alone, which
        makes the array variable length, or beside a volatile operand), a
        subscript, a condition, a `return` and an argument."""
        rng = self.rng
        op = rng.choice("+-*/")
        expression = f"{rng.choice(self.SMALL)} {op} {rng.choice(self.SMALL)}"
        shape = rng.choice(["bound", "variable-bound", "subscript", "condition", "return",
                            "argument"])
        index = self.index
        if shape in ("bound", "variable-bound"):
            if "g_one" not in "".join(self.globals):
                self.globals.append("static volatile int g_one = 1;")
            extra = "g_one + " if shape == "variable-bound" else ""
            self.emit("long", "variable",
                      f"(long) sizeof (char[{extra}(int) ({expression}) + 80])")
        elif shape == "subscript":
            self.globals.append(f"static const int table{index}[160] = {{ "
                                + ", ".join(str(i * 7) for i in range(160)) + " };")
            self.emit("int", "variable", f"table{index}[(int) ({expression}) + 80]")
        elif shape == "condition":
            threshold = rng.choice(["0.0", "1.0", "0.3333333333333333", "2.0", "0.7"])
            self.emit("int", "variable", f"({expression}) > {threshold} ? 1 : 2")
        elif shape == "return":
            pragma = "".join(f"\n{line}\n" for line in self.round_pragma())
            self.functions.append(
                f"static double value{index}(void) {{{pragma} return {expression}; }}")
            self.emit("double", "variable", f"value{index}()")
        else:
            self.functions.append(f"static double identity{index}(double x) {{ return x; }}")
            self.emit("double", "variable", f"identity{index}({expression})")

    def arith(self, context):
        type_ = self.rng.choice(self.floats)
        op = self.rng.choice("+-*/")
        a = self.operand(type_, context, 0, self.values.pick(type_))
        b = self.operand(type_, context, 1, self.values.pick(type_))
        self.emit(type_, context, f"{a} {op} {b}")

    def compound(self, context):
        if context == "static":
            context = "variable"
        type_ = self.rng.choice(self.floats)
        op = self.rng.choice("+-*/")
        a = self.operand(type_, context, 0, self.values.pick(type_))
        b = self.operand(type_, context, 1, self.values.pick(type_))
        index = self.index
        self.emit(type_, context, f"{a}", setup=f"{type_} t{index} = {b};")
        # The compound assignment applies to the case's result itself.
        self.functions[-1] = self.functions[-1].replace(
            f"    int flags", f"    r {op}= t{index};\n    int flags")

    def convert(self, context):
        source, target = self.rng.sample(self.floats, 2)
        a = self.operand(source, context, 0, self.values.pick(source))
        self.emit(target, context, f"({target}) {a}")

    def to_int(self, context):
        name, bits, signed = self.rng.choice(INTEGERS)
        source = self.rng.choice(self.floats)
        low, high = (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed else (0, (1 << bits) - 1)
        # In range, so the conversion is defined; float holds 24 bits,
        # `_Float16` 11 bits and a range to 65504, `__bf16` 8 bits.
        limit = {"_Float16": 1 << 10, "__bf16": 1 << 7}.get(source, 1 << 23)
        integer = self.rng.randint(max(low, -limit), min(high, limit) - 1)
        fraction = self.rng.choice([0.0, 0.25, 0.5, 0.75])
        value = integer + (fraction if integer >= 0 else -fraction)
        if not signed and value < 0:
            value = -value
        a = self.operand(source, context, 0, self.values.spell(value, source))
        self.emit(name, context, f"({name}) {a}")

    def from_int(self, context):
        name, bits, signed = self.rng.choice(INTEGERS)
        target = self.rng.choice(self.floats)
        low, high = (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed else (0, (1 << bits) - 1)
        value = self.rng.choice([low, high, self.rng.randint(low, high), (1 << 24) + 1,
                                 (1 << 53) + 1, high - 1])
        value = max(low, min(high, value))
        literal = f"({name}) {value}{'' if signed else 'u'}{'LL' if bits == 64 else ''}"
        if signed and value == low and bits == 64:
            literal = f"({name}) ({value + 1}LL - 1)"
        a = self.operand(name, context, 0, literal)
        self.emit(target, context, f"({target}) {a}")

    def function(self, context):
        if "__float128" in self.floats and self.rng.random() < 0.2:
            if context == "static":
                context = "constant"
            self.bracket = False
            a = self.operand("__float128", context, 0, self.values.pick("__float128"))
            self.emit("__float128", context, f"sqrtf128({a})")
            return
        type_ = self.rng.choice(("float", "double"))
        name = self.rng.choice(FUNCTIONS) + ("f" if type_ == "float" else "")
        self.bracket = name in CLANG_ROUNDED_CALLS
        if context == "static":
            context = "constant"
        a = self.operand(type_, context, 0, self.values.pick(type_))
        self.emit(type_, context, f"{name}({a})")

    def fma(self, context):
        type_ = self.rng.choice(("float", "double"))
        name = "fmaf" if type_ == "float" else "fma"
        if context == "static":
            context = "constant"
        operands = [self.operand(type_, context, slot, self.values.pick(type_)) for slot in range(3)]
        self.emit(type_, context, f"{name}({', '.join(operands)})")

    def lrint(self, context):
        type_ = self.rng.choice(("float", "double"))
        name = self.rng.choice(("lrint", "llrint")) + ("f" if type_ == "float" else "")
        if context == "static":
            context = "constant"
        value = self.rng.randint(-1000, 1000) + self.rng.choice([0.0, 0.25, 0.5, 0.75, 0.1])
        a = self.operand(type_, context, 0, self.values.spell(value, type_))
        self.emit("long", context, f"{name}({a})")

    def compare(self, context):
        type_ = self.rng.choice(self.floats)
        op = self.rng.choice(["<", "<=", ">", ">=", "==", "!=", "isless", "isgreater",
                              "islessequal", "isunordered"])
        # Clang takes no comparison macro in a static initializer.
        if context == "static" and op.isalpha():
            op = "<"
        a = self.operand(type_, context, 0, self.values.pick(type_))
        b = self.operand(type_, context, 1, self.values.pick(type_))
        expression = f"{op}({a}, {b})" if op.isalpha() else f"{a} {op} {b}"
        self.emit("int", context, expression)


def run(command, timeout=120, cwd=None):
    try:
        result = subprocess.run(command, capture_output=True, timeout=timeout, cwd=cwd)
    except subprocess.TimeoutExpired:
        return None, "timeout"
    return result, None


def default_clang():
    """The Clang the references run: the pinned one. Without it the script
    stops and asks for `--clang`, never taking a `clang` from `PATH`."""
    for candidate in (PINNED_CLANG, PINNED_CLANG.with_suffix(".exe")):
        if candidate.is_file():
            return str(candidate)
    raise SystemExit(
        f"the pinned Clang {PINNED_CLANG} is not built: build it, or name the "
        "reference Clang with --clang"
    )


def reference_command(name, clang):
    """The command of reference `name`, with its Clang `clang`."""
    command = list(REFERENCES[name])
    if command[0] == "clang":
        command[0] = clang
    return command


def build_and_run(bcc, source_path, workdir, name, command, reference=False):
    """Builds (or interprets) the program with `command`, bcc's options or,
    for a `reference`, a whole compiler command, returning its output lines
    or an error string."""
    binary = workdir / f"{source_path.stem}-{name}"
    interpret = "--interpret" in command
    if reference:
        full = command + [str(source_path), "-o", str(binary), "-lm"]
    else:
        full = [str(bcc), str(source_path), *command]
        if not interpret:
            full += ["-o", str(binary), "-lm"]
    result, error = run(full, timeout=600)
    if error:
        return None, f"build {error}"
    if result.returncode != 0 and not interpret:
        return None, "build: " + result.stderr.decode(errors="replace")[-400:]
    if interpret:
        if result.returncode != 0:
            return None, "interpret: " + result.stderr.decode(errors="replace")[-400:]
        return result.stdout.decode(errors="replace").splitlines(), None
    executed, error = run([str(binary)])
    binary.unlink(missing_ok=True)
    if error or executed.returncode != 0:
        return None, f"run: {error or executed.returncode}"
    return executed.stdout.decode(errors="replace").splitlines(), None


def compare_program(args, seed, access, identity):
    workdir = Path(args.output)
    program = Program(seed, args.cases, access, args.extended, identity, types=args.types)
    source = program.source()
    path = workdir / f"r{seed}-{access}-{identity}.c"
    path.write_text(source)
    reference_path = path
    if access == "round":
        reference_path = workdir / f"r{seed}-{access}-{identity}-emulated.c"
        reference_path.write_text(
            Program(seed, args.cases, access, args.extended, identity, emulate=True,
                    types=args.types).source())
    options = [f"--compiler-identity={identity}"]
    if access == "option":
        options.append("-frounding-math")
    outputs = {}
    errors = {}
    arms = args.arms
    if "bf16" in args.types:
        arms = [arm for arm in arms if not arm.startswith("A")]
    for arm in arms:
        lines, error = build_and_run(args.bcc, path, workdir, f"{identity}-{arm}",
                                     options + ARMS[arm])
        if error:
            errors[arm] = error
        else:
            outputs[arm] = lines
    reference_outputs = {}
    for name in args.references:
        lines, error = build_and_run(args.bcc, reference_path, workdir, f"{identity}-{name}",
                                     reference_command(name, args.clang), reference=True)
        if not error:
            reference_outputs[name] = lines
    if access == "round" and identity == "clang" and "clang-O0" in args.references:
        lines, error = build_and_run(args.bcc, path, workdir, f"{identity}-clang-pragma",
                                     [args.clang, "-O0", "-w"], reference=True)
        if not error:
            reference_outputs["clang-pragma-O0"] = lines
    return program, outputs, errors, reference_outputs


def judge(outputs, references):
    """Counts the lines where bcc's arms agree, the disagreements among
    them, and the lines where bcc's answer matches no reference."""
    findings = []
    if not outputs:
        return 0, findings, Counter()
    base_arm = next(iter(outputs))
    base = outputs[base_arm]
    agree = 0
    for arm, lines in outputs.items():
        if lines != base:
            for index, (left, right) in enumerate(zip(base, lines)):
                if left != right:
                    findings.append(f"{base_arm} vs {arm} line {index}: {left!r} != {right!r}")
                    break
            if len(lines) != len(base):
                findings.append(f"{base_arm} vs {arm}: {len(base)} lines != {len(lines)}")
    if not findings:
        agree = len(base)
    against = Counter()
    gcc = [references.get("gcc-O0"), references.get("gcc-O2")]
    clang = [references.get("clang-O0"), references.get("clang-O2")]
    for index, line in enumerate(base):
        def at(lines):
            return lines[index] if lines and index < len(lines) else None
        gcc_lines = {at(lines) for lines in gcc if lines}
        clang_lines = {at(lines) for lines in clang if lines}
        gcc_oracle = len(gcc_lines) == 1
        matches_gcc = line in gcc_lines and gcc_oracle
        matches_clang = line in clang_lines
        if matches_gcc and matches_clang:
            against["both"] += 1
        elif matches_clang:
            against["clang only" if gcc_oracle else "clang (gcc levels differ)"] += 1
        elif matches_gcc:
            against["gcc only"] += 1
        else:
            against["neither"] += 1
        pragma = references.get("clang-pragma-O0")
        if pragma is not None:
            against["clang-pragma-O0 agrees" if at(pragma) == line
                    else "clang-pragma-O0 differs"] += 1
    return agree, findings, against


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--bcc", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--count", type=int, default=10)
    parser.add_argument("--cases", type=int, default=300)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--access", default="pragma,option")
    parser.add_argument("--identities", default="clang,gcc")
    parser.add_argument("--arms", default=",".join(ARMS))
    parser.add_argument("--references", default=",".join(REFERENCES))
    parser.add_argument("--clang",
                        help="the Clang of the clang references (default: the pinned "
                             "target/llvm/bin/clang, which must then be built)")
    parser.add_argument("--types", default="",
                        help="add __float128 (f128), _Float16 (f16) and __bf16 (bf16) cases, "
                             "as a comma-separated list")
    parser.add_argument("--extended", action="store_true",
                        help="add the run-time contexts: array bounds, subscripts, conditions, "
                             "returns and arguments")
    args = parser.parse_args()
    if args.clang is None:
        args.clang = default_clang()
    args.arms = [arm for arm in args.arms.split(",") if arm]
    args.references = [name for name in args.references.split(",") if name]
    args.identities = args.identities.split(",")
    args.types = tuple(name for name in args.types.split(",") if name)
    args.output.mkdir(parents=True, exist_ok=True)
    jobs = [(seed, access, identity)
            for seed in range(args.seed, args.seed + args.count)
            for access in args.access.split(",")
            for identity in args.identities]
    totals = Counter()
    references_total = Counter()
    report = []
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for (seed, access, identity), (program, outputs, errors, references) in zip(
                jobs, pool.map(lambda job: compare_program(args, *job), jobs)):
            agree, findings, against = judge(outputs, references)
            totals["lines"] += agree
            totals["programs"] += 1
            if errors:
                totals["arm errors"] += len(errors)
            if findings:
                totals["programs with disagreement"] += 1
            references_total.update(against)
            entry = {"seed": seed, "access": access, "identity": identity,
                     "agreeing lines": agree, "errors": errors, "findings": findings,
                     "against references": dict(against)}
            report.append(entry)
            status = "ok" if not findings and not errors else "FINDING"
            print(f"{seed} {access} {identity}: {status} {agree} lines "
                  f"{dict(against)} {errors if errors else ''} {findings[:2]}", flush=True)
    summary = {"totals": dict(totals), "references": dict(references_total), "programs": report}
    (args.output / "summary.json").write_text(json.dumps(summary, indent=1))
    print(json.dumps({"totals": dict(totals), "references": dict(references_total)}, indent=1))
    return 1 if totals["programs with disagreement"] or totals["arm errors"] else 0


if __name__ == "__main__":
    sys.exit(main())
