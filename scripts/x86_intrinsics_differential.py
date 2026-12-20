#!/usr/bin/env python3
"""Differential audit of bcc's x86 intrinsics against Clang's.

The inventory is Clang's: every intrinsic function and function-like macro
its x86 resource headers (`clang -print-resource-dir`) define, with the
function signatures and `target` features from Clang's AST and the macro
parameters classified from their expansion. Each intrinsic belongs to the
family of its header (or, in `<immintrin.h>` and `<ia32intrin.h>`, of its
`target` feature); `IN_SCOPE` lists the families this audit runs, the
x86-64-v1 to v3 levels and the common extras.

For every intrinsic of a family in scope the script writes a case: a
function with the intrinsic's feature as its `target` attribute that fills
each operand with deterministic pseudo-random bytes (three input sets:
random bytes, small lanes, special values), calls the intrinsic and prints
the bytes of the result and of any memory it wrote. Cases are grouped into
programs per family. Clang builds each program once to settle the cases
(a scalar operand Clang requires to be constant becomes an immediate, an
immediate outside Clang's range moves into it, a macro without a value
becomes a statement); its run on this host is the reference. Every bcc arm
then builds and runs the same program:

    I0  --interpret
    A0  --llvm-opt=O0
    A3  --opt=bcc --llvm-opt=O2
    B0  --backend=native
    B1  --opt=bcc --backend=native --native-object

A case is `pass` on an arm that prints the reference's line and whose
program exits with status 0, `wrong` on one that prints another, `missing`
where bcc declares no such intrinsic (the program's build names it as
undeclared), `refused` where bcc names it as unsupported, and `error`
otherwise (a program that printed every line and then failed fails each of
its cases). A program an arm cannot build is
retried one case at a time on that arm, so one failing intrinsic does not
hide the others. Cases whose result is not a function of their operands
(`NONDETERMINISTIC`: RDRAND, RDTSC, CPUID, `_mm_undefined_*`) print only
their success flag; approximations (`APPROXIMATE`: RCPPS, RSQRTPS) compare
their `float` lanes within the instructions' bound, 1.5 * 2^-12; and
intrinsics that would fault or change the process (`COMPILE_ONLY`: MXCSR
writes, MONITOR, XRSTOR, FS base writes) are `compiled` but not run, and a
case whose feature the host lacks (`/proc/cpuinfo`) is `host-skipped`: both
stay reachable behind a volatile zero, so every arm compiles and emits
them (the direct object writer must encode them).

    python3 scripts/x86_intrinsics_differential.py audit --bcc <bcc-rust> \\
        --output <dir> [--families sse2,avx2] [--arms I0,A0] [--jobs 4]
    python3 scripts/x86_intrinsics_differential.py usage --output <dir> <source dirs...>

`audit` writes `results.json` and `coverage.md` (one row per family) into
the output directory; `usage` counts each inventoried name's uses as an
identifier in the C and C++ sources under the given directories and writes
`usage.json` and `usage.md`. Linux x86-64 only: the programs run on the
host. The reference is the pinned Clang (`target/llvm/bin/clang`, or
`--clang`).
"""

import argparse
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CLANG = ROOT / "target/llvm/bin/clang"

ARMS = {
    "I0": ["--interpret", "--interpret-step-limit=0"],
    "A0": ["--llvm-opt=O0"],
    "A3": ["--opt=bcc", "--llvm-opt=O2"],
    "B0": ["--backend=native"],
    "B1": ["--opt=bcc", "--backend=native", "--native-object"],
}

# The families this audit builds and runs: x86-64-v1 to v4, the common
# extras, and the AVX-512 families of bcc's phase 1 (docs/design/avx512.md).
# Everything else in Clang's headers (FP16, BF16, AMX, AVX10, ...) is
# inventoried and counted, not run.
IN_SCOPE = (
    "mmx", "sse", "sse2", "sse3", "ssse3", "sse4.1", "sse4.2", "crc32", "popcnt",
    "avx", "avx2", "fma", "f16c", "bmi", "bmi2", "lzcnt", "movbe", "aes", "pclmul",
    "sha", "rdrnd", "rdseed", "ia32", "rdtscp", "clflushopt", "clwb", "xsave",
    "xsaveopt", "xsavec", "xsaves", "fsgsbase", "adx", "prfchw", "fxsr",
    "mm_malloc", "cpuid", "rdpid",
) + (
    "avx512f", "avx512bw", "avx512vl", "avx512vlbw", "avx512dq", "avx512vldq",
    "avx512cd", "avx512vlcd", "avx512vnni", "avx512vlvnni", "avxvnni",
    "avx512vpopcntdq", "avx512vpopcntdqvl", "avx512bitalg", "avx512vlbitalg",
    "avx512vbmi", "avx512vbmivl", "avx512vbmi2", "avx512vlvbmi2", "avx512ifma",
    "avx512ifmavl", "vpclmulqdq", "vaes", "gfni",
)

# Clang headers whose intrinsics form one family whatever their `target`.
HEADER_FAMILIES = {
    "mmintrin.h": "mmx", "xmmintrin.h": "sse", "emmintrin.h": "sse2",
    "pmmintrin.h": "sse3", "tmmintrin.h": "ssse3", "smmintrin.h": "sse4.1",
    "nmmintrin.h": "sse4.2", "crc32intrin.h": "crc32", "popcntintrin.h": "popcnt",
    "avxintrin.h": "avx", "avx2intrin.h": "avx2", "fmaintrin.h": "fma",
    "f16cintrin.h": "f16c", "bmiintrin.h": "bmi", "bmi2intrin.h": "bmi2",
    "lzcntintrin.h": "lzcnt", "__wmmintrin_aes.h": "aes", "__wmmintrin_pclmul.h": "pclmul",
    "shaintrin.h": "sha", "rdseedintrin.h": "rdseed", "clflushoptintrin.h": "clflushopt",
    "clwbintrin.h": "clwb", "xsaveintrin.h": "xsave", "xsaveoptintrin.h": "xsaveopt",
    "xsavecintrin.h": "xsavec", "xsavesintrin.h": "xsaves", "adcintrin.h": "adx",
    "adxintrin.h": "adx", "prfchwintrin.h": "prfchw", "fxsrintrin.h": "fxsr",
    "mm_malloc.h": "mm_malloc", "cpuid.h": "cpuid", "mm3dnow.h": "prfchw",
}
# In these headers the `target` feature names the family (`rdrnd`,
# `fsgsbase`, `movbe`); a function without one is `ia32` (`__rdtsc`).
FEATURE_HEADERS = ("immintrin.h", "ia32intrin.h", "x86gprintrin.h", "x86intrin.h")
# The `/proc/cpuinfo` flag each Clang feature needs on the host.
HOST_FLAGS = {
    "mmx": "mmx", "sse": "sse", "sse2": "sse2", "sse3": "pni", "ssse3": "ssse3",
    "sse4.1": "sse4_1", "sse4.2": "sse4_2", "crc32": "sse4_2", "popcnt": "popcnt",
    "avx": "avx", "avx2": "avx2", "fma": "fma", "f16c": "f16c", "bmi": "bmi1",
    "bmi2": "bmi2", "lzcnt": "abm", "movbe": "movbe", "aes": "aes",
    "pclmul": "pclmulqdq", "sha": "sha_ni", "rdrnd": "rdrand", "rdseed": "rdseed",
    "rdtscp": "rdtscp", "clflushopt": "clflushopt", "clwb": "clwb", "xsave": "xsave",
    "xsaveopt": "xsaveopt", "xsavec": "xsavec", "xsaves": "xsaves",
    "fsgsbase": "fsgsbase", "adx": "adx", "prfchw": "3dnowprefetch", "fxsr": "fxsr",
    "rdpid": "rdpid", "avx512f": "avx512f", "avx512vl": "avx512vl", "avx512bw": "avx512bw",
    "avx512dq": "avx512dq", "avx512cd": "avx512cd", "avx512vnni": "avx512_vnni",
    "avx512vpopcntdq": "avx512_vpopcntdq", "avx512bitalg": "avx512_bitalg",
    "avx512vbmi": "avx512vbmi", "avx512vbmi2": "avx512_vbmi2", "avx512ifma": "avx512ifma",
    "vpclmulqdq": "vpclmulqdq", "vaes": "vaes", "gfni": "gfni", "avxvnni": "avx_vnni",
}
# Results that are no function of the operands: only the success flag (the
# return value of a `_step`), or nothing, is compared.
NONDETERMINISTIC = re.compile(
    r"^(_rdrand\d+_step|_rdseed\d+_step|__rdtsc|__rdtscp|_rdtsc|_rdpid_u32|__cpuid.*|"
    r"__get_cpuid.*|_xgetbv|_mm\d*_undefined(_.*)?|_readfsbase_u\d+|_readgsbase_u\d+|"
    r"_mm_getcsr|_MM_GET_.*|__readeflags|_mm_malloc|_xsave.*|_fxsave.*|__rdpmc|_rdpmc)$")
# RDRAND and RDSEED: each run is judged against the instruction's contract
# (status 1 with any number, or status 0 with the destination zero), not
# against the reference's run, whose status may differ.
RANDOM_STEP = re.compile(r"^_rd(?:rand|seed)(\d+)_step$")
# Approximations: `float` lanes compared within 1.5 * 2^-12, relatively.
APPROXIMATE = re.compile(r"^_mm(256)?_(rcp|rsqrt)_(ps|ss)$")
# Negating FMAs: whether a NaN operand keeps its sign depends on whether the
# compiler folds the negation into VFNMADD and its kin (Clang at -O1) or
# negates first (Clang and GCC at -O0), and which operand's NaN a lane
# returns where two are NaN on how the compiler orders the operands of the
# instruction it picks (VFNMADD132 against 213 or 231: Intel returns the
# first NaN source operand); IEEE 754 leaves the NaN unspecified. So a lane
# that is NaN in both results compares equal whatever its sign and payload.
NAN_SIGN_FREE = re.compile(
    r"^_mm(256|512)?_(mask_|mask3_|maskz_)?(fmsub|fnmadd|fnmsub|fmaddsub|fmsubadd)_(ps|pd|ss|sd)$")
# Clang 23 at -O1 miscompiles these: the zero-masking scalar FMAs give
# another result than the instruction for some operands, where Clang at -O0,
# GCC and bcc agree. Their reference is Clang's build at -O0.
CLANG_O0_REFERENCE = re.compile(r"^_mm_maskz_fn?m(add|sub)_s[sd]$")
# Built by every arm but never run: they fault in user mode, change the
# process's state for the cases after them, or free memory they did not get.
COMPILE_ONLY = re.compile(
    r"^(_mm_setcsr|_MM_SET_.*|_mm_monitor|_mm_mwait|_xrstor.*|_fxrstor.*|_xsetbv|"
    r"_writefsbase_u\d+|_writegsbase_u\d+|__writeeflags|_mm_free|__rdpmc|_rdpmc|"
    r"_wbinvd|_xsave.*|_fxsave.*)$")
# Results whose upper bytes Intel leaves undefined: only the lower 16 or 32
# bytes, the operand's, are compared.
UPPER_UNDEFINED = re.compile(r"^_mm(256|512)_cast(ps|pd|si)(128|256)_(ps|pd|si)(256|512)$")
# Operands that must take one value: an index the processor faults on
# otherwise.
FIXED_IMMEDIATES = {"_xgetbv": 0}
# Names Clang's headers define that are no intrinsics: tool markers.
EXCLUDED = re.compile(r"^__SSC_MARK$")
# Inputs that index memory: only small lanes keep them inside the buffer.
SMALL_ONLY = re.compile(r"gather|scatter")
# Bit scans, undefined for zero, which the small and special inputs hold:
# random operands only.
RANDOM_ONLY = re.compile(r"^(__bs[fr][dq]|_bit_scan_(forward|reverse))$")

FLOAT_VECTORS = {"__m128": "f", "__m256": "f", "__m512": "f", "__m128d": "d", "__m256d": "d",
                 "__m512d": "d", "__m128_u": "f", "__m256_u": "f", "__m512_u": "f",
                 "__m128d_u": "d", "__m256d_u": "d", "__m512d_u": "d"}
MODES = ("random", "small", "special")
# How a case runs: it runs, or is only compiled (`COMPILE_ONLY`), or its
# feature is missing on the host; the last two are statuses of their own.
RUN, COMPILED, HOST_SKIPPED = "run", "compiled", "host-skipped"
# No zero: a macro operand taken for an immediate may be a pointer, and
# Clang would take 0 as a null pointer where any other value is refused.
IMMEDIATE_CANDIDATES = (1, 2, 0x1B, 0xB1, 0x4E, 0xFF)


@dataclass
class Intrinsic:
    """One intrinsic of Clang's headers."""
    name: str
    header: str
    kind: str                     # "function" or "macro"
    family: str
    feature: str = ""             # Clang's `target` string ("" if none)
    result: str = ""              # result type (functions)
    params: list = field(default_factory=list)  # [(kind, type)], kind value/pointer/immediate/lvalue
    forwards: object = None       # a macro's `forwarded` call, if any


# --------------------------------------------------------------------------
# Inventory


def clang_resource_include(clang):
    out = subprocess.run([str(clang), "-print-resource-dir"], capture_output=True, text=True,
                         check=True).stdout.strip()
    return Path(out) / "include"


INVENTORY_SOURCE = ("#include <x86intrin.h>\n#include <cpuid.h>\n#include <mm_malloc.h>\n"
                    "#include <immintrin.h>\n")


def inventory(clang, workdir):
    """Clang's x86 intrinsics: functions from the AST, macros from `-dD`."""
    workdir.mkdir(parents=True, exist_ok=True)
    source = workdir / "inventory.c"
    source.write_text(INVENTORY_SOURCE)
    base = [str(clang), "--target=x86_64-unknown-linux-gnu", "-std=gnu11"]
    ast = subprocess.run(base + ["-fsyntax-only", "-Xclang", "-ast-dump", "-fno-color-diagnostics",
                                 str(source)], capture_output=True, text=True, check=True).stdout
    defines = subprocess.run(base + ["-E", "-dD", str(source)], capture_output=True, text=True,
                             check=True).stdout
    resource = str(clang_resource_include(clang).resolve())
    functions = parse_functions(ast, resource)
    macros = parse_macros(defines, resource)
    header_features = Counter()
    for item in functions:
        header_features[(item.header, item.feature)] += 1
    best = {}
    for (header, feature), count in header_features.items():
        if header not in best or count > header_features[(header, best[header])]:
            best[header] = feature
    names = {item.name for item in functions}
    result = list(functions)
    for item in macros:
        if item.name in names:
            continue
        names.add(item.name)
        item.feature = best.get(item.header, "")
        item.family = family_of(item.header, item.feature)
        result.append(item)
    result.sort(key=lambda item: (item.family, item.header, item.name))
    return result


def family_of(header, feature):
    if header in HEADER_FAMILIES:
        return HEADER_FAMILIES[header]
    if header in FEATURE_HEADERS:
        first = feature.split(",")[0] if feature else ""
        return first or "ia32"
    return header.removesuffix(".h").removesuffix("intrin")


DECL = re.compile(r"^\|-FunctionDecl 0x[0-9a-f]+ <(?P<range>[^>]*)> (?P<rest>.*)$")
LOCATION_FILE = re.compile(r"(/[^:<>,]+\.h):\d+")
PARAM = re.compile(r"^\| [|`]-ParmVarDecl 0x[0-9a-f]+ <[^>]*> \S+(?: used)?(?: \w+)? '([^']*)'")
TARGET = re.compile(r'^\| [|`]-TargetAttr 0x[0-9a-f]+ <[^>]*> "([^"]*)"')


def parse_functions(ast, resource):
    """The `static inline` functions of the resource headers."""
    functions = []
    current_file = ""
    item = None
    for line in ast.splitlines():
        match = DECL.match(line)
        if match or line.startswith("|-") or line.startswith("`-"):
            item = None
            for found in LOCATION_FILE.finditer(line):
                current_file = found[1]
            if not match:
                continue
            rest = match["rest"]
            decl = re.search(r"(?:line|col):\d+(?::\d+)?(?: used)?(?: referenced)? (\w+) '([^']*)'"
                             r"(?::'[^']*')? static inline", rest)
            if not decl or not current_file.startswith(resource):
                continue
            name, signature = decl[1], decl[2]
            if name.startswith("__builtin"):
                continue
            result = signature[:signature.index("(")].strip()
            item = Intrinsic(name, Path(current_file).name, "function", "", result=result)
            functions.append(item)
            continue
        if item is None:
            continue
        param = PARAM.match(line)
        if param:
            item.params.append(["value", param[1]])
            continue
        target = TARGET.match(line)
        if target:
            item.feature = target[1]
    for item in functions:
        item.family = family_of(item.header, item.feature)
        for param in item.params:
            if param[1].endswith("*"):
                param[0] = "pointer"
    # A redeclaration (MSVC's intrin.h, mm_malloc.h's guard) keeps the first.
    seen = set()
    unique = []
    for item in functions:
        if item.name not in seen:
            seen.add(item.name)
            unique.append(item)
    return unique


LINE_MARKER = re.compile(r'^# \d+ "([^"]+)"')
MACRO = re.compile(r"^#define (_\w+)\(([^)]*)\) (.*)$")
SKIPPED_MACROS = re.compile(r"^(__DEFAULT|__ATTRS|__RELAXED|__DEFAULT_FN|_MM_ALIGN|__MM_|__ENABLE)")


def parse_macros(defines, resource):
    """Function-like macros of the resource headers, with their parameters
    classified from the casts their expansion applies to them."""
    macros = {}
    current_file = ""
    for line in defines.splitlines():
        marker = LINE_MARKER.match(line)
        if marker:
            current_file = marker[1]
            continue
        if line.startswith("#undef "):
            # A helper the header undefines at its end.
            macros.pop(line.split()[1], None)
            continue
        match = MACRO.match(line)
        if not match or not str(Path(current_file).resolve()).startswith(resource):
            continue
        name, params, body = match[1], [p.strip() for p in match[2].split(",") if p.strip()], match[3]
        if SKIPPED_MACROS.match(name) or name.startswith("__builtin") or EXCLUDED.match(name):
            continue
        item = Intrinsic(name, Path(current_file).name, "macro", "")
        if name in MACRO_OVERRIDES:
            item.params = [list(param) for param in MACRO_OVERRIDES[name]]
        else:
            for param in params:
                item.params.append(classify_macro_parameter(param, body))
        item.forwards = forwarded(params, body)
        macros[name] = item
    # A macro that forwards its operands to another, uncast
    # (`_mm512_mask_cmpeq_epi16_mask(k, A, B)` to `_mm512_mask_cmp_epi16_mask`),
    # takes their kinds from that one.
    for _ in range(2):
        for item in macros.values():
            target, positions = item.forwards or (None, {})
            if target in macros:
                for index, position in positions.items():
                    if position < len(macros[target].params):
                        item.params[index] = list(macros[target].params[position])
    return list(macros.values())


def forwarded(params, body):
    """`(callee, {parameter index: argument position})` when `body` is one call
    of a macro with parameters among its arguments, as `(k)` or `k`."""
    call = re.match(r"^\s*(\w+)\s*\((.*)\)\s*$", body)
    if not call:
        return None
    arguments, depth, current = [], 0, ""
    for c in call[2]:
        if c == "," and depth == 0:
            arguments.append(current.strip())
            current = ""
            continue
        depth += c in "([{"
        depth -= c in ")]}"
        current += c
    arguments.append(current.strip())
    positions = {}
    for index, param in enumerate(params):
        for position, argument in enumerate(arguments):
            if argument in (param, f"({param})"):
                positions[index] = position
    return call[1], positions


# Macros whose operands their expansion does not cast: lvalues they assign.
MACRO_OVERRIDES = {
    "_MM_TRANSPOSE4_PS": [["lvalue", "__m128"]] * 4,
    "_MM_EXTRACT_FLOAT": [["lvalue", "float"], ["value", "__m128"], ["immediate", "int"]],
    "__cpuid": [["value", "unsigned int"]] + [["lvalue", "unsigned int"]] * 4,
    "__cpuid_count": [["value", "unsigned int"]] * 2 + [["lvalue", "unsigned int"]] * 4,
}


def classify_macro_parameter(param, body):
    """`[kind, type]` of a macro parameter from the cast before its use:
    a vector type makes a vector operand, a pointer type a pointer, and an
    uncast use or a scalar cast an immediate (Clang's builtins take their
    constants uncast or as `(int)`; a value operand that Clang rejects as
    non-constant is found when Clang builds the case)."""
    pattern = re.compile(r"((?:\([^()]*\)\s*)*)\(\s*" + re.escape(param) + r"\s*\)|"
                         r"((?:\([^()]*\)\s*)+)\b" + re.escape(param) + r"\b")
    for match in pattern.finditer(body):
        match = [None, match[1] if match[1] is not None else match[2]]
        casts = re.findall(r"\(([^()]*)\)", match[1])
        if not casts:
            continue
        cast = casts[-1].strip()
        if "*" in cast:
            return ["pointer", cast]
        # An AVX-512 mask is an integer operand of its type.
        if cast.startswith("__mmask"):
            return ["value", cast]
        if cast.startswith("__m") or cast.startswith("__v"):
            # The innermost `__m` cast is the documented operand type.
            outer = [c.strip() for c in casts if c.strip().startswith("__m")]
            return ["value", outer[-1] if outer else cast]
        return ["immediate", cast if cast in ("int", "unsigned int", "char", "long long") else "int"]
    return ["immediate", "int"]


# --------------------------------------------------------------------------
# Usage


SOURCE_SUFFIXES = {".c", ".h", ".cc", ".cpp", ".cxx", ".hpp", ".hh", ".inc", ".S"}


def count_usage(names, roots):
    """Uses of each name as an identifier, per project directory; files that
    are copies of an intrinsic header (they define the names) are skipped."""
    pattern = re.compile(r"\b(_\w+)\b")
    wanted = set(names)
    totals = Counter()
    projects = defaultdict(Counter)
    for root in roots:
        root = Path(root)
        for path in root.rglob("*"):
            if path.suffix not in SOURCE_SUFFIXES or not path.is_file():
                continue
            if re.search(r"intrin\.h$|^cpuid\.h$|^mm_malloc\.h$", path.name):
                continue
            try:
                text = path.read_text(errors="replace")
            except OSError:
                continue
            relative = path.relative_to(root)
            project = relative.parts[0] if len(relative.parts) > 1 else root.name
            for name in pattern.findall(text):
                if name in wanted:
                    totals[name] += 1
                    projects[name][project] += 1
    return totals, projects


# --------------------------------------------------------------------------
# Case generation


PRELUDE = r"""
#include <x86intrin.h>
#include <cpuid.h>
#include <mm_malloc.h>
#include <stdio.h>
#include <string.h>
static unsigned char buf[4096] __attribute__((aligned(64)));
static unsigned long long state;
static unsigned long long next(void) {
  state ^= state << 13; state ^= state >> 7; state ^= state << 17; return state;
}
/* Fills n bytes: lanes of `kind` ('f' float, 'd' double, 'i' integer). */
__attribute__((noinline)) static void fill(void *p, unsigned n, unsigned long long seed, int mode, char kind) {
  unsigned char *b = p;
  state = seed * 0x9E3779B97F4A7C15ull + 1;
  for (unsigned i = 0; i < n; i++) b[i] = (unsigned char)next();
  if (mode == 1) {
    if (kind == 'f') for (unsigned i = 0; i + 4 <= n; i += 4) { float v = (float)((long long)(next() % 33) - 16) / 4; memcpy(b + i, &v, 4); }
    else if (kind == 'd') for (unsigned i = 0; i + 8 <= n; i += 8) { double v = (double)((long long)(next() % 33) - 16) / 4; memcpy(b + i, &v, 8); }
    else if (n >= 8) for (unsigned i = 0; i + 8 <= n; i += 8) { unsigned long long v = next() % 8; memcpy(b + i, &v, 8); }
    else for (unsigned i = 0; i < n; i++) b[i] = (unsigned char)(next() % 8);
  } else if (mode == 2) {
    static const unsigned int fs[] = {0, 0x80000000u, 0x3f800000u, 0xbf800000u, 0x7f800000u, 0xff800000u, 0x7fc00000u, 0x7f7fffffu, 0x00000001u, 0x4f000000u, 0xcf000000u, 0x3f000000u};
    static const unsigned long long ds[] = {0, 0x8000000000000000ull, 0x3ff0000000000000ull, 0xbff0000000000000ull, 0x7ff0000000000000ull, 0xfff0000000000000ull, 0x7ff8000000000000ull, 0x7fefffffffffffffull, 1, 0x43e0000000000000ull, 0xc3e0000000000000ull, 0x3fe8000000000000ull};
    static const unsigned long long is[] = {0, 1, ~0ull, 0x7fffffffffffffffull, 0x8000000000000000ull, 0x7fffffff, 0x80000000ull, 0x7f7f7f7f80808080ull, 0x00ff00ff7fff8000ull, 0xffffffff00000000ull, 0x8080808080808080ull, 0x0123456789abcdefull};
    if (kind == 'f') for (unsigned i = 0; i + 4 <= n; i += 4) memcpy(b + i, &fs[next() % 12], 4);
    else if (kind == 'd') for (unsigned i = 0; i + 8 <= n; i += 8) memcpy(b + i, &ds[next() % 12], 8);
    else if (n >= 8) for (unsigned i = 0; i + 8 <= n; i += 8) memcpy(b + i, &is[next() % 12], 8);
    else { unsigned long long v = is[next() % 12]; memcpy(b, &v, n); }
  }
}
static void dump(const char *tag, const void *p, unsigned n) {
  const unsigned char *b = p;
  printf("%s:", tag);
  for (unsigned i = 0; i < n; i++) printf("%02x", b[i]);
  printf("\n");
  fflush(stdout);
}
"""


@dataclass
class Case:
    """One call of one intrinsic on one input set."""
    intrinsic: Intrinsic
    mode: int
    seed: int
    immediates: dict = field(default_factory=dict)   # param index -> value
    statement: bool = False       # a macro with no value
    unprobed: str = ""            # why Clang could not build it
    params: list = field(default_factory=list)  # the intrinsic's, as Clang settled them
    features: str = ""            # its `target` attribute

    def __post_init__(self):
        self.params = [list(param) for param in self.intrinsic.params]
        self.features = self.intrinsic.feature

    @property
    def tag(self):
        return f"{self.intrinsic.name}#{self.mode}"


def lane_kind(type_):
    base = type_.replace("const ", "").strip()
    if base in FLOAT_VECTORS:
        return FLOAT_VECTORS[base]
    if base in ("float",):
        return "f"
    if base in ("double",):
        return "d"
    return "i"


def make_cases(intrinsic):
    modes = (1,) if SMALL_ONLY.search(intrinsic.name) else (0,) if RANDOM_ONLY.match(
        intrinsic.name) else (0, 1, 2)
    seed = sum(ord(c) * 31 ** i for i, c in enumerate(intrinsic.name)) % 1_000_003
    cases = []
    for mode in modes:
        case = Case(intrinsic, mode, seed * 7 + mode)
        for index, (kind, _) in enumerate(intrinsic.params):
            if kind == "immediate":
                case.immediates[index] = FIXED_IMMEDIATES.get(
                    intrinsic.name,
                    IMMEDIATE_CANDIDATES[(seed + mode * 3 + index) % len(IMMEDIATE_CANDIDATES)])
        cases.append(case)
    return cases


def case_source(case, index, lines):
    """The C of one case function; `lines` maps each emitted line number
    (relative to the function) to `(case index, role)`."""
    intrinsic = case.intrinsic
    out = []
    feature = case.features
    attrs = "__attribute__((noinline" + (f", target(\"{feature}\")" if feature else "") + "))"
    out.append(f"static {attrs} void case{index}(void) {{")
    out.append(f"  fill(buf, sizeof buf, {case.seed}ull, {case.mode}, 'i');")
    arguments = []
    lvalues = []
    writes = 0
    for j, (kind, type_) in enumerate(case.params):
        if kind == "immediate" and j in case.immediates:
            arguments.append(str(case.immediates.get(j, 1)))
        elif kind == "pointer":
            arguments.append(f"({type_})(void *)(buf + {128 * j})")
            if "const" not in type_:
                writes = max(writes, 128 * j + 64)
        elif kind == "lvalue":
            out.append(f"  {type_} a{j}; fill(&a{j}, sizeof a{j}, {case.seed + j + 1}ull, {case.mode}, '{lane_kind(type_)}');")
            arguments.append(f"a{j}")
            lvalues.append(f"a{j}")
        else:
            ctype = type_ if type_ else "__m128i"
            out.append(f"  {ctype} a{j}; fill(&a{j}, sizeof a{j}, {case.seed + j + 1}ull, {case.mode}, '{lane_kind(ctype)}');")
            arguments.append(f"a{j}")
    call_lines = [f"{intrinsic.name}("] + [
        "    " + argument + ("," if k + 1 < len(arguments) else "") for k, argument in enumerate(arguments)
    ] + ["  )"]
    void_result = case.statement or intrinsic.result == "void" or bool(lvalues)
    name = intrinsic.name
    if void_result:
        out.append("  " + call_lines[0])
        start = len(out)
        out += call_lines[1:-1]
        out.append("  );")
    else:
        out.append(f"  __auto_type r = {name}(")
        start = len(out)
        out += call_lines[1:-1]
        out.append("  );")
    for k in range(len(arguments)):
        lines[start + k] = (index, k)
    deterministic = not NONDETERMINISTIC.match(name)
    if void_result:
        if lvalues and deterministic:
            for k, lvalue in enumerate(lvalues):
                out.append(f'  dump("{case.tag}+{k}", &{lvalue}, sizeof {lvalue});')
            out.append(f'  dump("{case.tag}", "", 0);')
        elif writes and deterministic:
            out.append(f'  dump("{case.tag}", buf, {writes});')
        else:
            out.append(f'  dump("{case.tag}", "", 0);')
    elif deterministic:
        undefined = UPPER_UNDEFINED.match(name)
        size = undefined[3] and str(int(undefined[3]) // 8) if undefined else "sizeof r"
        if writes:
            out.append(f'  dump("{case.tag}", &r, {size}); dump("{case.tag}+m", buf, {writes});')
        else:
            out.append(f'  dump("{case.tag}", &r, {size});')
    elif RANDOM_STEP.match(name):
        bytes_ = int(RANDOM_STEP.match(name)[1]) // 8
        out.append(f"  {{ int zero = 1; for (unsigned i = 0; i < {bytes_}; i++) zero &= buf[i] == 0;")
        out.append(f'    printf("{case.tag}:%s\\n", r == 1 || (r == 0 && zero) ? "contract" : "broken"); }}')
    elif re.search(r"_step$|^__get_cpuid", name):
        out.append(f'  printf("{case.tag}:%d\\n", (int)r);')
    else:
        out.append(f'  (void)r; dump("{case.tag}", "", 0);')
    out.append("}")
    return out


def program_source(cases, runnable):
    """The program of `cases`; `runnable[i]` says whether case i is run
    (`RUN`) or only compiled. A case that is not run stays reachable
    through a branch on a volatile zero, so that every arm compiles and
    emits its body. Returns the text and a map from line number to (case,
    argument)."""
    text = PRELUDE.strip("\n").splitlines()
    line_map = {}
    for index, case in enumerate(cases):
        local = {}
        body = case_source(case, index, local)
        base = len(text) + 1
        for offset, role in local.items():
            line_map[base + offset] = role
        line_map.setdefault(("first", index), base)
        for k in range(len(body)):
            line_map.setdefault(base + k, (index, None))
        text += body
    text.append("static volatile int never;")
    text.append("int main(void) {")
    for index, case in enumerate(cases):
        if runnable[index] == RUN:
            text.append(f"  case{index}();")
        else:
            text.append(f"  if (never) case{index}();")
            text.append(f'  printf("{case.tag}:not-run\\n");')
    text.append("  return 0;")
    text.append("}")
    return "\n".join(text) + "\n", line_map


# --------------------------------------------------------------------------
# Building and running


def run(command, timeout=600, cwd=None):
    """The finished process, or on a timeout one with no return code and
    what it printed before it was stopped."""
    try:
        result = subprocess.run(command, capture_output=True, timeout=timeout, cwd=cwd)
    except subprocess.TimeoutExpired as expired:
        return SimpleNamespace(returncode=None, stdout=expired.stdout or b"",
                               stderr=expired.stderr or b"")
    return result


ERROR_LINE = re.compile(r"^(?P<file>[^:\s]+\.c):(?P<line>\d+):(?P<col>\d+): error: (?P<message>.*)$")


def settle_with_clang(clang, cases, workdir, stem, runnable):
    """Builds the program with Clang, adjusting cases from its errors until
    it builds; cases Clang cannot build are dropped as unprobed."""
    for _ in range(10):
        live = [c for c in cases if not c.unprobed]
        source, line_map = program_source(live, [runnable(c) for c in live])
        path = workdir / f"{stem}.c"
        path.write_text(source)
        binary = workdir / f"{stem}-clang"
        # No `-w`: it would also silence the default-error range checks.
        result = run([str(clang), "-O1", "-ferror-limit=0", str(path), "-o", str(binary), "-lm"])
        if result.returncode is None:
            raise RuntimeError(f"clang timed out on {path}")
        if result.returncode == 0:
            return live, source, binary
        changed = False
        for line in result.stderr.decode(errors="replace").splitlines():
            match = ERROR_LINE.match(line)
            if not match or Path(match["file"]).name != path.name:
                continue
            role = line_map.get(int(match["line"]))
            if role is None:
                continue
            case = live[role[0]]
            argument = role[1]
            message = match["message"]
            if argument is None:
                # A macro's diagnostic lands on the call's first line: it
                # is about the immediate when the case has only one.
                only = [j for j, (kind, _) in enumerate(case.params) if kind == "immediate"]
                if len(only) == 1 and re.search(r"valid range|parameter of (incompatible )?type|"
                                                r"scale|conversion between vector", message):
                    argument = only[0]
                value = re.search(r"argument value (-?\d+) is outside", message)
                if value and argument is None:
                    argument = next((j for j in only if case.immediates.get(j) == int(value[1])), None)
                if argument is None and only and vector_type(message):
                    # One operand at a time: the first taken for an
                    # immediate becomes the vector Clang wanted.
                    argument = only[0]
            vector = vector_type(message)
            needs = re.search(r"needs target feature ([\w.,|-]+)|requires target feature '([\w.-]+)'", message)
            parameter = re.search(r"to parameter of type '([^']*)'", message)
            limits = re.search(r"valid range \[(-?\d+), ?(-?\d+)\]", message)
            if argument is not None and limits:
                low, high = int(limits[1]), int(limits[2])
                value = case.immediates.get(argument, 1)
                case.immediates[argument] = low + value % (high - low + 1)
                changed = True
            elif needs and (needs[1] or needs[2]).split("|")[0] not in case.features.split(","):
                feature = (needs[1] or needs[2]).split("|")[0]
                case.features = ",".join(filter(None, [case.features, feature]))
                changed = True
            elif argument is not None and vector and case.params[argument][0] == "immediate":
                case.params[argument] = ["value", vector]
                case.immediates.pop(argument, None)
                changed = True
            elif argument is not None and parameter and case.params[argument][0] == "immediate":
                type_ = parameter[1]
                case.params[argument] = ["pointer" if type_.endswith("*") else "value", type_]
                case.immediates.pop(argument, None)
                changed = True
            elif "invalid rounding argument" in message and case.immediates and \
                    case.immediates[max(case.immediates)] != 8:
                # Embedded rounding or SAE: round to nearest, exceptions
                # suppressed, which every such operand takes; it is the last.
                case.immediates[max(case.immediates)] = 8
                changed = True
            elif argument is not None and "scale" in message:
                case.immediates[argument] = 4
                changed = True
            elif argument is not None and re.search(r"constant integer|must be a constant|"
                                                    r"integer constant", message):
                case.params[argument][0] = "immediate"
                case.immediates[argument] = 1
                changed = True
            elif "incomplete type" in message and "void" in message or "void" in message and "initializ" in message:
                case.statement = True
                changed = True
            elif not case.unprobed:
                case.unprobed = message
                changed = True
        if not changed and not ERROR_LINE.search(result.stderr.decode(errors="replace")):
            # Clang itself failed (a crash in its back end) on no line of
            # ours: the case it fails on is unprobed, found by halving.
            for crashing in crashing_cases(clang, live, workdir, stem, runnable):
                crashing.unprobed = "Clang fails to build it: " + \
                    result.stderr.decode(errors="replace").strip().splitlines()[0][:200]
                changed = True
        if not changed:
            raise RuntimeError(f"clang cannot build {path}:\n" + result.stderr.decode()[-3000:])
    raise RuntimeError(f"clang did not settle {stem}")


def crashing_cases(clang, cases, workdir, stem, runnable):
    """The cases whose programs Clang fails to build without a diagnostic on
    their lines, found by halving."""
    def fails(subset):
        source, _ = program_source(subset, [runnable(c) for c in subset])
        path = workdir / f"{stem}-halving.c"
        path.write_text(source)
        result = run([str(clang), "-O1", "-c", "-w", str(path), "-o", str(workdir / f"{stem}-halving.o")])
        return result.returncode != 0 and not ERROR_LINE.search(result.stderr.decode(errors="replace"))
    if not fails(cases):
        return []
    if len(cases) == 1:
        return cases
    half = len(cases) // 2
    return crashing_cases(clang, cases[:half], workdir, stem, runnable) + \
        crashing_cases(clang, cases[half:], workdir, stem, runnable)


VECTOR_NAMES = {("float", 16): "__m128", ("float", 32): "__m256", ("double", 16): "__m128d",
                ("double", 32): "__m256d", ("float", 8): "__m64", ("float", 64): "__m512",
                ("double", 64): "__m512d"}
LANE_BYTES = {"float": 4, "double": 8, "char": 1, "short": 2, "int": 4, "long long": 8}


def vector_type(message):
    """The intrinsic type of the vector a Clang diagnostic says an operand
    should be, if it says so."""
    named = re.search(r"(?:conversion between vector type|incompatible type) '(__m\w+)'", message)
    if named:
        return named[1]
    lanes = re.search(r"vector of (\d+) '([\w ]+)' values", message)
    if not lanes:
        return None
    lane = re.sub(r"^(unsigned |signed )", "", lanes[2])
    size = int(lanes[1]) * LANE_BYTES.get(lane, 4)
    return VECTOR_NAMES.get((lane, size), {64: "__m512i", 32: "__m256i", 16: "__m128i"}.get(size, "__m64"))


def parse_output(stdout):
    lines = {}
    for line in stdout.decode(errors="replace").splitlines():
        tag, sep, value = line.partition(":")
        if sep:
            lines.setdefault(tag, []).append(value)
    return lines


def arm_build_and_run(bcc, arm, path, binary, identity):
    """`(phase, output, text)`: phase `build` with the diagnostics when bcc
    cannot build the program, `run` with the partial output when the
    program (or the interpreter) stops, else `ok` with the output."""
    # Every error, so that one build finds every case bcc refuses.
    command = [str(bcc), f"--compiler-identity={identity}", "-ferror-limit=0", str(path),
               *ARMS[arm], "-lm"]
    if arm != "I0":
        command += ["-o", str(binary)]
    result = run(command)
    if result.returncode is None:
        return "build", {}, "timeout"
    stderr = result.stderr.decode(errors="replace")
    if arm == "I0":
        if result.returncode == 0:
            return "ok", parse_output(result.stdout), ""
        if result.returncode in (70, 134) or result.stdout or not error_lines(stderr, path):
            return "run", parse_output(result.stdout), stderr or f"exit {result.returncode}"
        return "build", {}, stderr
    if result.returncode != 0:
        return "build", {}, stderr
    executed = run([str(binary)], timeout=120)
    binary.unlink(missing_ok=True)
    if executed.returncode is None:
        # What ran before the stop stands; the case that hung printed
        # nothing.
        return "run", parse_output(executed.stdout), "run: timeout"
    if executed.returncode != 0:
        return "run", parse_output(executed.stdout), f"run: exit {executed.returncode}"
    return "ok", parse_output(executed.stdout), ""


BCC_LOCATION = re.compile(r"-->\s*(?P<file>[^\s:]+\.c):(?P<line>\d+):(?P<col>\d+)")


def error_lines(stderr, path):
    """`{line: diagnostic text}` of each error bcc reports in `path`, from
    bcc's `error: ...` / `--> file:line:col` pairs (and Clang-style
    `file:line:col: error:` lines)."""
    found = {}
    message = ""
    for line in stderr.splitlines():
        if line.startswith("error"):
            message = line
            continue
        match = BCC_LOCATION.search(line) or ERROR_LINE.match(line)
        if match and Path(match["file"]).name == Path(path).name:
            text = message if BCC_LOCATION.search(line) else match["message"]
            if text:
                found.setdefault(int(match["line"]), text)
            message = ""
    return found


def classify_failure(text, name):
    """missing, refused or error, from a build's diagnostics about `name`."""
    escaped = re.escape(name)
    if re.search(r"(undeclared|implicit declaration|implicitly declaring).{0,40}" + escaped, text) or \
            re.search(escaped + r".{0,40}(undeclared|not declared)", text):
        return "missing"
    if re.search(r"not supported|unsupported|unavailable|not implemented|cannot (lower|run|encode)|"
                 r"refus", text):
        return "refused"
    return "error"


def lanes_close(expected, actual):
    """Approximate `float` lanes: within 1.5 * 2^-12 relatively."""
    if len(expected) != len(actual):
        return False
    raw_e, raw_a = bytes.fromhex(expected), bytes.fromhex(actual)
    for k in range(0, len(raw_e) - len(raw_e) % 4, 4):
        e = struct.unpack("<f", raw_e[k:k + 4])[0]
        a = struct.unpack("<f", raw_a[k:k + 4])[0]
        if e != e or a != a:
            if (e != e) != (a != a):
                return False
            continue
        if e == a:
            continue
        if abs(e) == float("inf") or abs(a) == float("inf"):
            return False
        if abs(e - a) > abs(e) * 1.5 * 2 ** -12 + 1e-38:
            return False
    return True


def same_but_nan_signs(expected, actual, width):
    """Whether two dumps of floating lanes of `width` bytes differ only in
    lanes that are NaN in both, by sign or payload (`NAN_SIGN_FREE`)."""
    raw_e, raw_a = bytes.fromhex(expected), bytes.fromhex(actual)
    if len(raw_e) != len(raw_a) or len(raw_e) % width:
        return False
    exponent = 0x7F800000 if width == 4 else 0x7FF0000000000000
    for k in range(0, len(raw_e), width):
        e = int.from_bytes(raw_e[k:k + width], "little")
        a = int.from_bytes(raw_a[k:k + width], "little")
        nan = lambda bits: bits & exponent == exponent and bits & (exponent - 1) & ~exponent
        if e != a and not (nan(e) and nan(a)):
            return False
    return True


def judge_case(case, reference, output, run_status, arm=""):
    """pass or wrong for a case an arm built and ran: its result line and
    the lines of the memory and lvalues it wrote (`tag+m`, `tag+0`)."""
    del arm
    tags = [tag for tag in reference if tag == case.tag or tag.startswith(case.tag + "+")]
    if not output or case.tag not in output:
        return "error", run_status or "no output"
    for tag in tags or [case.tag]:
        expected = reference.get(tag)
        actual = output.get(tag)
        if expected == actual:
            continue
        if expected and actual and APPROXIMATE.match(case.intrinsic.name) and \
                all(lanes_close(e, a) for e, a in zip(expected, actual)):
            continue
        if expected and actual and NAN_SIGN_FREE.match(case.intrinsic.name) and \
                all(same_but_nan_signs(e, a, 4 if case.intrinsic.name[-1] == "s" else 8)
                    for e, a in zip(expected, actual)):
            continue
        return "wrong", f"{tag}: expected {expected} got {actual}"
    return "pass", ""


def audit_family(args, family, intrinsics, host_flags, workdir):
    """Results of every case of a family on every arm."""
    cases = [case for intrinsic in intrinsics for case in make_cases(intrinsic)]

    def runnable(case):
        if COMPILE_ONLY.match(case.intrinsic.name):
            return COMPILED
        for feature in filter(None, re.split(r"[,\s]+", case.features)):
            flag = HOST_FLAGS.get(feature.split("=")[0])
            if flag and flag not in host_flags:
                return HOST_SKIPPED
        return RUN

    stem = "f_" + re.sub(r"\W", "_", family)
    for _ in range(len(cases) + 1):
        live, source, binary = settle_with_clang(args.clang, cases, workdir, stem, runnable)
        reference_run = run([str(binary)], timeout=30)
        reference = parse_output(reference_run.stdout)
        if reference_run.returncode == 0:
            break
        # The case the reference stopped in is unprobed; the rest run again.
        stopped = next((c for c in live if c.tag not in reference), None)
        if stopped is None:
            raise RuntimeError(f"the Clang build of {stem} failed to run")
        stopped.unprobed = "the Clang build stops in it: " + (
            "timeout" if reference_run.returncode is None else f"exit {reference_run.returncode}")
    unoptimized = [c for c in live if CLANG_O0_REFERENCE.match(c.intrinsic.name)]
    if unoptimized:
        source, _ = program_source(unoptimized, [runnable(c) for c in unoptimized])
        path = workdir / f"{stem}-O0.c"
        path.write_text(source)
        binary = workdir / f"{stem}-clang-O0"
        built = run([str(args.clang), "-O0", str(path), "-o", str(binary), "-lm"])
        if built.returncode == 0:
            reference.update(parse_output(run([str(binary)], timeout=30).stdout))
    path = workdir / f"{stem}.c"
    results = {case.tag: {} for case in cases}
    details = {case.tag: {} for case in cases}
    for case in cases:
        if case.unprobed:
            for arm in args.arms:
                results[case.tag][arm] = "unprobed"
                details[case.tag][arm] = case.unprobed
    for arm in args.arms:
        audit_arm(args, arm, live, reference, runnable, workdir, stem, results, details)
    return results, details


def audit_arm(args, arm, live, reference, runnable, workdir, stem, results, details):
    """Builds and runs the cases on one arm. A case bcc refuses to build,
    or whose run stops the program, is recorded and left out of the next
    build, until the rest build and run."""
    remaining = list(live)
    for attempt in range(len(live) + 1):
        if not remaining:
            return
        source, line_map = program_source(remaining, [runnable(c) for c in remaining])
        path = workdir / f"{stem}-{arm}.c"
        path.write_text(source)
        phase, output, text = arm_build_and_run(args.bcc, arm, path, workdir / f"{stem}-{arm}",
                                                args.identity)
        if phase == "build":
            failed = {}
            for line, message in error_lines(text, path).items():
                role = line_map.get(line)
                if role is not None:
                    failed.setdefault(role[0], message)
            if not failed:
                # No error names a case: each case alone.
                for case in remaining:
                    single_source, _ = program_source([case], [runnable(case)])
                    path.write_text(single_source)
                    phase, output, text = arm_build_and_run(args.bcc, arm, path,
                                                            workdir / f"{stem}-{arm}", args.identity)
                    if phase == "build":
                        status, detail = classify_failure(text, case.intrinsic.name), text.strip()[-600:]
                    else:
                        stopped_text = text if phase == "run" else ""
                        status, detail = judge_case(case, reference, output, stopped_text, arm)
                        if phase == "run" and status == "pass":
                            status, detail = "error", text.strip()[-600:]
                        if runnable(case) != RUN and status == "pass":
                            status = runnable(case)
                    results[case.tag][arm], details[case.tag][arm] = status, detail
                return
            for index, message in failed.items():
                case = remaining[index]
                results[case.tag][arm] = classify_failure(message, case.intrinsic.name)
                details[case.tag][arm] = message[-600:]
            remaining = [c for k, c in enumerate(remaining) if k not in failed]
            continue
        stopped = None
        for case in remaining:
            if case.tag not in output and stopped is None and phase == "run":
                stopped = case
                results[case.tag][arm] = classify_failure(text, case.intrinsic.name)
                details[case.tag][arm] = text.strip()[-600:]
                continue
            if stopped is not None:
                continue
            status, detail = judge_case(case, reference, output, "", arm)
            if runnable(case) != RUN and status == "pass":
                status = runnable(case)
            results[case.tag][arm], details[case.tag][arm] = status, detail
        if stopped is None and phase == "run":
            # Every case printed what it should, and the program then
            # failed: no case passes.
            for case in remaining:
                if results[case.tag][arm] in ("pass", COMPILED, HOST_SKIPPED):
                    results[case.tag][arm] = "error"
                    details[case.tag][arm] = text.strip()[-600:]
            return
        if stopped is None:
            return
        # The cases before it printed their lines, but their program did
        # not exit with status 0: they run again without it.
        remaining = [case for case in remaining if case is not stopped]


def host_cpu_flags():
    try:
        text = Path("/proc/cpuinfo").read_text()
    except OSError:
        return set()
    match = re.search(r"^flags\s*:(.*)$", text, re.M)
    return set(match[1].split()) if match else set()


def intrinsic_status(per_case):
    """An intrinsic's status on one arm: the worst of its cases."""
    order = ["missing", "refused", "error", "wrong", "unprobed", HOST_SKIPPED, COMPILED, "pass"]
    return min(per_case, key=order.index)


def summarize(inventory_items, results):
    """Per family and arm: counts of intrinsic statuses."""
    table = defaultdict(lambda: defaultdict(Counter))
    per_intrinsic = {}
    for item in inventory_items:
        tags = [tag for tag in results if tag.rsplit("#", 1)[0] == item.name]
        if not tags:
            continue
        arms = results[tags[0]].keys()
        per_intrinsic[item.name] = {arm: intrinsic_status([results[tag][arm] for tag in tags])
                                    for arm in arms}
        for arm, status in per_intrinsic[item.name].items():
            table[item.family][arm][status] += 1
    return table, per_intrinsic


def write_coverage(path, table, arms):
    lines = ["| Family | Intrinsics | " + " | ".join(arms) + " |",
             "| --- | ---: | " + " | ".join("---" for _ in arms) + " |"]
    for family in sorted(table):
        total = sum(table[family][arms[0]].values())
        cells = []
        for arm in arms:
            counts = table[family][arm]
            rest = ", ".join(f"{counts[k]} {k}" for k in (COMPILED, HOST_SKIPPED, "refused", "wrong",
                                                         "error", "missing", "unprobed")
                             if counts[k])
            cells.append(f"{counts['pass']}" + (f" ({rest})" if rest else ""))
        lines.append(f"| {family} | {total} | " + " | ".join(cells) + " |")
    path.write_text("\n".join(lines) + "\n")


def command_audit(args):
    workdir = Path(args.output)
    workdir.mkdir(parents=True, exist_ok=True)
    items = inventory(args.clang, workdir)
    families = args.families.split(",") if args.families else list(IN_SCOPE)
    host_flags = host_cpu_flags()
    by_family = defaultdict(list)
    for item in items:
        if item.family in families:
            if args.only and not re.search(args.only, item.name):
                continue
            by_family[item.family].append(item)
    results, details = {}, {}

    def one(family):
        try:
            return audit_family(args, family, by_family[family], host_flags, workdir)
        except RuntimeError as error:
            # The family's reference failed: each case is unprobed.
            print(f"{family}: {error}", file=sys.stderr, flush=True)
            tags = [case.tag for item in by_family[family] for case in make_cases(item)]
            return ({tag: {arm: "unprobed" for arm in args.arms} for tag in tags},
                    {tag: {arm: str(error)[:300] for arm in args.arms} for tag in tags})

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        for family, (family_results, family_details) in zip(by_family, pool.map(one, list(by_family))):
            results.update(family_results)
            details.update(family_details)
            counts = Counter(status for per_arm in family_results.values() for status in per_arm.values())
            print(f"{family}: {len(by_family[family])} intrinsics, " +
                  ", ".join(f"{v} {k}" for k, v in sorted(counts.items())), flush=True)
    table, per_intrinsic = summarize(items, results)
    (workdir / "results.json").write_text(json.dumps(
        {"identity": args.identity, "arms": args.arms, "intrinsics": per_intrinsic,
         "cases": results, "details": details}, indent=1, sort_keys=True))
    write_coverage(workdir / "coverage.md", table, args.arms)
    (workdir / "inventory.json").write_text(json.dumps(
        [item.__dict__ for item in items], indent=1))
    print((workdir / "coverage.md").read_text())
    bad = sum(1 for per_arm in per_intrinsic.values() for status in per_arm.values() if status == "wrong")
    return 1 if bad else 0


def command_usage(args):
    workdir = Path(args.output)
    workdir.mkdir(parents=True, exist_ok=True)
    items = inventory(args.clang, workdir)
    totals, projects = count_usage([item.name for item in items], args.roots)
    families = defaultdict(Counter)
    for item in items:
        if totals[item.name]:
            families[item.family][item.name] = totals[item.name]
    (workdir / "usage.json").write_text(json.dumps(
        {"totals": dict(totals), "projects": {k: dict(v) for k, v in projects.items()},
         "families": {k: dict(v) for k, v in families.items()}}, indent=1, sort_keys=True))
    lines = ["| Family | In scope | Uses | Distinct names | Most used |", "| --- | --- | ---: | ---: | --- |"]
    for family, counts in sorted(families.items(), key=lambda kv: -sum(kv[1].values())):
        top = ", ".join(f"`{n}` {c}" for n, c in counts.most_common(4))
        lines.append(f"| {family} | {'yes' if family in IN_SCOPE else 'no'} | {sum(counts.values())} | "
                     f"{len(counts)} | {top} |")
    (workdir / "usage.md").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--clang", type=Path, default=DEFAULT_CLANG)
    sub = parser.add_subparsers(dest="command", required=True)
    audit = sub.add_parser("audit")
    audit.add_argument("--bcc", type=Path, required=True)
    audit.add_argument("--output", required=True)
    audit.add_argument("--families", default="")
    audit.add_argument("--only", default="", help="a regular expression over intrinsic names")
    audit.add_argument("--arms", default=",".join(ARMS))
    audit.add_argument("--identity", default="clang", choices=("clang", "gcc"))
    audit.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 2))
    usage = sub.add_parser("usage")
    usage.add_argument("--output", required=True)
    usage.add_argument("roots", nargs="+")
    args = parser.parse_args(argv)
    if args.command == "audit":
        args.arms = args.arms.split(",")
        unknown = set(args.arms) - ARMS.keys()
        if unknown:
            parser.error(f"unknown arms: {', '.join(sorted(unknown))}")
        return command_audit(args)
    return command_usage(args)


if __name__ == "__main__":
    sys.exit(main())
