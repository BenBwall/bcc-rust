#!/usr/bin/env python3
"""Differential test of sibling calls on generated caller/callee pairs.

Each seed makes one C program: a callee that folds every argument it
receives into a checksum and returns it (an integer, a `double`, a `long
double`, an `__int128`, a structure returned in registers or in memory, or
nothing), and a caller that returns the callee's result from a `return`
of the call, which is where a sibling call may replace the call. The
generator mixes what the arms must get right: 0 to 12 arguments of the
integer, floating, `long double`, `__int128` and structure kinds (small
structures in registers, large ones in memory), variadic callees, calls
through a function pointer, callees taking more, fewer or as many stack
arguments as the caller received, callers with a variable length array, an
address-taken local, an object aligned above 16 bytes, an array the stack
protector guards, and `[[clang::musttail]]` wherever Clang accepts it (the
callee's prototype is the caller's). `main` calls the caller with fixed
values and prints the result and a canary of its own frame, which a wrong
sibling call that writes outside the caller's frame would change.

Every program is built without sibling calls (`-fno-optimize-sibling-calls`,
native back end, no optimizer) as the reference, and with them on the
native and LLVM back ends, with and without `--opt=bcc`, and with
`-fstack-protector-all`; each build's output must equal the reference's.
For each native build the script reads the assembly and counts the marked
calls that became jumps (sibling calls emitted), the ones that stayed calls
(declined) and the programs a back end refused by name (`musttail`).

A `--deep` run adds mutually recursive `musttail` pairs with stack
arguments that recurse 1,000,000 times under `ulimit -s 1024` (1 MiB of
stack), which an ordinary call could not.

`--family struct-result` generates instead callers that return a structure
or union call without `musttail`, whose result object lowering hands on so
that the call may become a sibling call: register-class, mixed-class and
memory-class structures, `long double` and `_Complex` members, a union,
reached directly, in parentheses, through a typedef of the result type,
through a function pointer, from a self-recursive caller, and with a callee
that reads the global its caller's result is assigned to. A caller that
returns a structure of another tag with the same members (copied from the
call's result) must keep its temporary. Each program's caller must pass its
own result object exactly when the types agree (read from `--emit=ir`),
and the reference must print what the host GCC's build prints.

    python3 scripts/tail_call_differential.py --bcc <bcc-rust> --output <dir> \\
        --count 300 --seed 1 --deep
    python3 scripts/tail_call_differential.py --bcc <bcc-rust> --output <dir> \
        --count 300 --seed 1 --family struct-result

Linux x86-64 only: the programs run on the host.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import re
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"
REFERENCE = ["--backend=native", "-fno-optimize-sibling-calls"]
ARMS = {
    "B0": ["--backend=native", "-foptimize-sibling-calls"],
    "B1": ["--backend=native", "--opt=bcc"],
    "B1-ssp": ["--backend=native", "--opt=bcc", "-fstack-protector-all"],
    "A0": ["--llvm-opt=O0", "-foptimize-sibling-calls"],
    "A1": ["--opt=bcc", "--llvm-opt=O2", "--llvm-codegen-only"],
}
NATIVE = ("B0", "B1", "B1-ssp")
MUSTTAIL_REFUSAL = "cannot make the tail call 'musttail' requires"

# Argument kinds: C type, a literal for argument `i`, and how the callee
# folds a parameter `p` into the checksum `h`.
KINDS = {
    "int": ("int", lambda i: f"{i * 7 - 20}", "h = h * 31 + (unsigned long) {p};"),
    "long": ("long", lambda i: f"{i * 1000003}L", "h = h * 31 + (unsigned long) {p};"),
    "char": ("signed char", lambda i: f"{i * 5 - 9}", "h = h * 31 + (unsigned long) {p};"),
    "double": ("double", lambda i: f"{i}.25", "h = h * 31 + (unsigned long) ({p} * 8);"),
    "float": ("float", lambda i: f"{i}.5f", "h = h * 31 + (unsigned long) ({p} * 4);"),
    "ldouble": ("long double", lambda i: f"{i}.125L", "h = h * 31 + (unsigned long) ({p} * 16);"),
    "i128": ("__int128", lambda i: f"((__int128) {i} << 70 | {i + 3})",
             "h = h * 31 + (unsigned long) ({p} >> 64) + (unsigned long) {p};"),
    "pair": ("struct pair", lambda i: f"(struct pair) {{{i}, {i + 1}}}",
             "h = h * 31 + (unsigned long) ({p}.a * 3 + {p}.b);"),
    "mixed": ("struct mixed", lambda i: f"(struct mixed) {{{i}, {i}.5}}",
              "h = h * 31 + (unsigned long) ({p}.a + {p}.d * 2);"),
    "big": ("struct big", lambda i: f"(struct big) {{{i}, {i + 1}, {i + 2}, {i + 3}, {i + 4}}}",
            "h = h * 31 + (unsigned long) ({p}.a + {p}.b * 2 + {p}.c * 3 + {p}.d * 5 + {p}.e * 7);"),
}
RESULTS = {
    "void": ("void", None),
    "int": ("int", "return (int) h;"),
    "long": ("long", "return (long) h;"),
    "double": ("double", "return (double) (h % 100000);"),
    "ldouble": ("long double", "return (long double) (h % 100000);"),
    "i128": ("__int128", "return (__int128) h << 40 | 5;"),
    "pair": ("struct pair", "return (struct pair) {(long) h, (long) (h >> 3)};"),
    "big": ("struct big", "return (struct big) {(long) h, 1, 2, 3, (long) (h >> 5)};"),
}
PRELUDE = """\
#include <stdarg.h>
int printf(const char *, ...);
struct pair { long a, b; };
struct mixed { int a; double d; };
struct big { long a, b, c, d, e; };
unsigned long sink_count;
__attribute__((noinline)) void sink(void *p) { sink_count += p != 0; }
"""


def generate(seed, family_name="mixed"):
    """The C text of program `seed` and the facts about it: one of the
    families below, which a second random stream picks so that the pairs of
    a seed stay those of earlier runs, or the family `family_name` names."""
    if family_name == "struct-result":
        return generate_struct_result(seed)
    family = random.Random(seed * 7919 + 1).random()
    if family < 0.12:
        return generate_escaping_parameter(seed)
    if family < 0.24:
        return generate_forwarder(seed)
    return generate_pair(seed)


ESCAPING = """\
int printf(const char *, ...);
struct big { long a, b, c, d, e; };
struct big *volatile seen;
__attribute__((noinline)) long clobber(long x) {
    volatile long buffer[64];
    for (int i = 0; i < 64; i++) buffer[i] = -1;
    return x + buffer[3] + 1;
}
__attribute__((noinline)) long callee(CALLEE_PARAMS) {
    long h = clobber(0) + 7;
    const struct big *p = POINTER;
    h = h * 31 + p->a; h = h * 31 + p->b; h = h * 31 + p->c; h = h * 31 + p->d; h = h * 31 + p->e;
    return h + EXTRA_SUM;
}
__attribute__((noinline)) long caller(CALLER_PARAMS) {
    STORE
    return callee(CALL_ARGS);
}
int main(void) {
    volatile long canary[4] = {11, 22, 33, 44};
    struct big s = {1, 2, 3, 4, 5};
    long r = caller(MAIN_ARGS);
    printf("%ld %ld %ld %ld %ld\\n", r, canary[0], canary[1], canary[2], canary[3]);
    return 0;
}
"""


def generate_escaping_parameter(seed):
    """A caller whose structure parameter, passed in memory, has its address
    passed on to the callee or stored where the callee reads it, with 0 to
    6 stack arguments for the callee, which may overwrite the caller's
    incoming area where the structure lives."""
    rng = random.Random(seed)
    stored = rng.random() < 0.5
    leading = rng.randint(0, 3)
    extras = rng.randint(0, 9)
    caller_params = ", ".join([f"long l{i}" for i in range(leading)] + ["struct big s"])
    callee_params = [f"long x{i}" for i in range(extras)]
    if not stored:
        callee_params.append("const struct big *q")
    args = [f"{i + 9}" for i in range(extras)] + ([] if stored else ["&s"])
    text = (ESCAPING.replace("CALLEE_PARAMS", ", ".join(callee_params) or "void")
            .replace("POINTER", "seen" if stored else "q")
            .replace("EXTRA_SUM", " + ".join(f"x{i}" for i in range(extras)) or "0")
            .replace("CALLER_PARAMS", caller_params)
            .replace("STORE", "seen = &s;" if stored else "")
            .replace("CALL_ARGS", ", ".join(args))
            .replace("MAIN_ARGS", ", ".join([f"{i}" for i in range(leading)] + ["s"])))
    facts = {"seed": seed, "family": "escaping-parameter", "stored": stored,
             "arguments": len(args), "caller_arguments": leading + 1, "musttail": False}
    return text, facts


FORWARDER = """\
#include <stdarg.h>
int printf(const char *, ...);
va_list global;
__attribute__((noinline)) int clobber(int x) {
    volatile long buffer[64];
    for (int i = 0; i < 64; i++) buffer[i] = -1;
    return x + (int) buffer[3] + 1;
}
__attribute__((noinline)) int vcallee(int n, VA_PARAM) {
    int s = 0;
    for (int i = 0; i < n; i++) {
        s = clobber(s);
        s += READ * (i + 1);
    }
    END
    return s;
}
__attribute__((noinline)) int caller(int n, ...) {
    LOCAL
    START
    return vcallee(n, ARG);
}
int main(void) {
    volatile long canary[4] = {11, 22, 33, 44};
    int r = caller(COUNT, VALUES);
    printf("%d %ld %ld %ld %ld\\n", r, canary[0], canary[1], canary[2], canary[3]);
    return 0;
}
"""


def generate_forwarder(seed):
    """A variadic caller that starts its `va_list` in a local, a global, or
    a local copied into a global, and returns a `v*`-style callee's result,
    which reads every argument after calling a helper that uses stack."""
    rng = random.Random(seed)
    where = rng.choice(["local", "global", "copy"])
    count = rng.randint(1, 12)
    values = ", ".join(str(rng.randint(-50, 50)) for _ in range(count))
    if where == "local":
        parts = {"VA_PARAM": "va_list ap", "READ": "va_arg(ap, int)", "END": "",
                 "LOCAL": "va_list ap;", "START": "va_start(ap, n);", "ARG": "ap"}
    elif where == "global":
        parts = {"VA_PARAM": "int unused", "READ": "va_arg(global, int)", "END": "va_end(global);",
                 "LOCAL": "", "START": "va_start(global, n);", "ARG": "0"}
    else:
        parts = {"VA_PARAM": "int unused", "READ": "va_arg(global, int)", "END": "va_end(global);",
                 "LOCAL": "va_list ap;", "START": "va_start(ap, n); va_copy(global, ap); va_end(ap);",
                 "ARG": "0"}
    text = FORWARDER.replace("COUNT", str(count)).replace("VALUES", values)
    for key, value in parts.items():
        text = text.replace(key, value)
    facts = {"seed": seed, "family": "forwarder", "va_list": where, "arguments": count,
             "caller_arguments": 1, "musttail": False}
    return text, facts


def generate_pair(seed):
    """A caller/callee pair (see the module documentation)."""
    rng = random.Random(seed)
    count = rng.randint(0, 12)
    kinds = [rng.choice(list(KINDS)) for _ in range(count)]
    result = rng.choice(list(RESULTS))
    variadic = rng.random() < 0.15 and count > 0
    indirect = rng.random() < 0.25
    shape = rng.choice(["same", "fewer", "more", "same"])
    caller_kinds = list(kinds)
    if shape == "fewer" and kinds:
        caller_kinds = kinds + [rng.choice(["long", "double", "big"]) for _ in range(rng.randint(1, 4))]
    elif shape == "more" and kinds:
        caller_kinds = kinds[: rng.randint(0, len(kinds) - 1)]
    vla = rng.random() < 0.15
    escape = rng.random() < 0.15
    aligned = rng.random() < 0.15
    guarded = rng.random() < 0.2
    # Clang's musttail: the callee's prototype is the caller's, neither is
    # variadic. An escaped local would be undefined, so not with one.
    musttail = (caller_kinds == kinds and not variadic and not escape and rng.random() < 0.6)
    rtype, rreturn = RESULTS[result]
    lines = [PRELUDE]
    params = ", ".join(f"{KINDS[k][0]} p{i}" for i, k in enumerate(kinds)) or "void"
    if variadic:
        fixed = params
        lines.append(f"__attribute__((noinline)) {rtype} callee({fixed}, ...) {{")
    else:
        lines.append(f"__attribute__((noinline)) {rtype} callee({params}) {{")
    lines.append("    unsigned long h = 17;")
    for i, k in enumerate(kinds):
        lines.append("    " + KINDS[k][2].format(p=f"p{i}"))
    if variadic:
        lines.append(f"    va_list ap; va_start(ap, p{count - 1});")
        lines.append("    h = h * 31 + (unsigned long) va_arg(ap, int);")
        lines.append("    h = h * 31 + (unsigned long) (va_arg(ap, double) * 2);")
        lines.append("    va_end(ap);")
    if rreturn:
        lines.append(f"    {rreturn}")
    else:
        lines.append("    sink_count += h;")
    lines.append("}")
    cparams = ", ".join(f"{KINDS[k][0]} q{i}" for i, k in enumerate(caller_kinds)) or "void"
    pointer = f"{rtype} (*volatile target)({params}{', ...' if variadic else ''}) = callee;"
    if indirect:
        lines.append(pointer)
    lines.append(f"__attribute__((noinline)) {rtype} caller({cparams}) {{")
    if vla:
        lines.append("    int n = 3 + (int) (sink_count % 2); int v[n]; v[0] = n; v[n - 1] = 2;")
        lines.append("    sink_count += v[0] + v[n - 1];")
    if escape:
        lines.append("    long local = 41; sink(&local);")
    if aligned:
        lines.append("    _Alignas(32) char wide[32]; wide[0] = 3; sink_count += wide[0];")
    if guarded:
        lines.append("    char buffer[40]; buffer[sink_count % 40] = 1; sink_count += buffer[sink_count % 40];")
    # The callee's arguments: the caller's parameters where they line up,
    # literals for the rest.
    args = []
    for i, k in enumerate(kinds):
        if i < len(caller_kinds) and caller_kinds[i] == k:
            args.append(f"q{i}")
        else:
            args.append(KINDS[k][1](i + 50))
    if variadic:
        args += ["7", "2.5"]
    call = f"{'target' if indirect else 'callee'}({', '.join(args)})"
    attribute = "[[clang::musttail]] " if musttail else ""
    lines.append(f"    {attribute}return {call};")
    lines.append("}")
    margs = ", ".join(KINDS[k][1](i) for i, k in enumerate(caller_kinds))
    lines.append("int main(void) {")
    lines.append("    volatile long canary[4] = {11, 22, 33, 44};")
    if result == "void":
        lines.append(f"    caller({margs});")
        lines.append("    unsigned long r = sink_count;")
    elif result in ("pair", "big"):
        lines.append(f"    {rtype} s = caller({margs});")
        lines.append("    unsigned long r = (unsigned long) s.a * 3 + (unsigned long) s.b;")
    elif result == "i128":
        lines.append(f"    __int128 v = caller({margs});")
        lines.append("    unsigned long r = (unsigned long) (v >> 64) ^ (unsigned long) v;")
    else:
        lines.append(f"    unsigned long r = (unsigned long) caller({margs});")
    lines.append('    printf("%lu %ld %ld %ld %ld\\n", r, canary[0], canary[1], canary[2], canary[3]);')
    lines.append("    return 0;")
    lines.append("}")
    facts = {"seed": seed, "family": "pair", "arguments": count, "caller_arguments": len(caller_kinds),
             "kinds": kinds, "result": result, "variadic": variadic, "indirect": indirect,
             "shape": shape, "vla": vla, "escape": escape, "aligned": aligned, "guarded": guarded,
             "musttail": musttail}
    return "\n".join(lines) + "\n", facts


# Result types of the struct-result family: the declaration, an
# initializer from the checksum `h`, and an expression folding a value `v`
# of it into an unsigned long.
STRUCT_RESULTS = {
    "reg": ("struct reg { long a, b; };", "{(long) h, (long) (h >> 7)}",
            "(unsigned long) {v}.a * 3 + (unsigned long) {v}.b"),
    "mixedclass": ("struct mixedclass { double d; int i; };", "{(double) (h % 1000) + 0.5, (int) h}",
              "(unsigned long) ({v}.d * 4) + (unsigned long) {v}.i"),
    "memory": ("struct memory { long a, b, c, d, e; };",
               "{(long) h, 1, (long) (h >> 3), 3, (long) (h >> 9)}",
               "(unsigned long) ({v}.a + {v}.b * 2 + {v}.c * 3 + {v}.d * 5 + {v}.e * 7)"),
    "small": ("struct small { char c; short s; };", "{(char) h, (short) (h >> 8)}",
              "(unsigned long) {v}.c * 5 + (unsigned long) {v}.s"),
    "ldouble": ("struct ldouble { long double x; int t; };",
                "{(long double) (h % 100000) + 0.25L, (int) (h >> 4)}",
                "(unsigned long) ({v}.x * 8) + (unsigned long) {v}.t"),
    "complex": ("struct complex { double _Complex z; };",
                "{__builtin_complex((double) (h % 977), (double) (h % 13))}",
                "(unsigned long) (__real__ {v}.z * 2) + (unsigned long) __imag__ {v}.z"),
    "fcomplex": ("struct fcomplex { float _Complex z; float f; };",
                 "{__builtin_complex((float) (h % 97), 2.0f), (float) (h % 31)}",
                 "(unsigned long) (__real__ {v}.z + __imag__ {v}.z * 3 + {v}.f * 5)"),
    "union": ("union both { long l; double d; };", "{(long) h}", "(unsigned long) {v}.l"),
}
STRUCT_SHAPES = ["direct", "paren", "typedef", "pointer", "recursive", "global", "converted"]


def generate_struct_result(seed):
    """A caller that returns a structure or union call, as the module
    documentation describes."""
    rng = random.Random(seed)
    result = rng.choice(list(STRUCT_RESULTS))
    shape = rng.choice(STRUCT_SHAPES)
    count = rng.randint(0, 8)
    kinds = [rng.choice(["int", "long", "double", "ldouble", "pair", "big"]) for _ in range(count)]
    declaration, initializer, fold = STRUCT_RESULTS[result]
    tag = declaration.split("{", 1)[0].strip()
    twin = declaration.replace(tag.split()[1], tag.split()[1] + "_twin", 1)
    twin_tag = f"{tag}_twin"
    lines = [PRELUDE, declaration, twin, f"typedef {tag} result_t;", f"{tag} global;"]
    params = ", ".join(f"{KINDS[k][0]} p{i}" for i, k in enumerate(kinds)) or "void"
    lines.append(f"__attribute__((noinline)) {tag} callee({params}) {{")
    lines.append("    unsigned long h = 17;")
    for i, k in enumerate(kinds):
        lines.append("    " + KINDS[k][2].format(p=f"p{i}"))
    if shape == "global":
        # Reads the object its caller's result is assigned to, which must
        # still hold its old value while the call runs.
        lines.append(f"    h = h * 31 + {fold.format(v='global')};")
    lines.append(f"    {tag} r = {initializer};")
    lines.append("    return r;")
    lines.append("}")
    if shape == "pointer":
        lines.append(f"{tag} (*volatile target)({params}) = callee;")
    args = ", ".join(f"q{i}" for i in range(count))
    cparams = [f"{KINDS[k][0]} q{i}" for i, k in enumerate(kinds)]
    returned = {"typedef": "result_t", "converted": twin_tag}.get(shape, tag)
    if shape == "recursive":
        cparams = ["long n"] + cparams
    lines.append(f"__attribute__((noinline)) {returned} caller({', '.join(cparams) or 'void'}) {{")
    call = f"callee({args})"
    if shape == "direct" or shape == "global" or shape == "typedef":
        lines.append(f"    return {call};")
    elif shape == "paren":
        lines.append(f"    return (({call}));")
    elif shape == "pointer":
        lines.append(f"    return target({args});")
    elif shape == "recursive":
        rest = ", ".join(["n - 1"] + [f"q{i}" for i in range(count)])
        lines.append(f"    if (n == 0) return {call};")
        lines.append(f"    return caller({rest});")
    else:
        lines.append(f"    {tag} r = {call};")
        lines.append(f"    {twin_tag} o;")
        lines.append("    __builtin_memcpy(&o, &r, sizeof o);")
        lines.append("    return o;")
    lines.append("}")
    margs = [KINDS[k][1](i) for i, k in enumerate(kinds)]
    if shape == "recursive":
        margs = ["1000"] + margs
    lines.append("int main(void) {")
    lines.append("    volatile long canary[4] = {11, 22, 33, 44};")
    lines.append(f"    global = ({tag}) {re.sub(r'\bh\b', '5UL', initializer)};")
    if shape == "converted":
        lines.append(f"    {twin_tag} t = caller({', '.join(margs)});")
        lines.append(f"    __builtin_memcpy(&global, &t, sizeof t);")
    else:
        lines.append(f"    global = caller({', '.join(margs)});")
    lines.append(f"    unsigned long r = {fold.format(v='global')};")
    lines.append('    printf("%lu %ld %ld %ld %ld\\n", r, canary[0], canary[1], canary[2], canary[3]);')
    lines.append("    return 0;")
    lines.append("}")
    facts = {"seed": seed, "family": "struct-result", "result": result, "shape": shape,
             "arguments": count, "caller_arguments": count + (shape == "recursive"),
             "kinds": kinds, "musttail": False, "forwarded": shape != "converted"}
    return "\n".join(lines) + "\n", facts


def forwards_result(bcc, source):
    """Whether `caller` passes its own result object (its parameter `v0`)
    to a call, in the bcc IR before the optimizer."""
    code, out, _ = run([bcc, str(source), f"--target={TARGET}", "--emit=ir"])
    if code != 0:
        return None
    body = out.split("function @caller(", 1)[-1].split("\n}", 1)[0]
    return re.search(r"(call @\w+|call_indirect v\d+)\(v0[,)]", body) is not None


DEEP = """\
int printf(const char *, ...);
long ping(long n, long a, long b, long c, long d, long e, long f, long g, long h);
long pong(long n, long a, long b, long c, long d, long e, long f, long g, long h) {
    if (n == 0) return a + b + c + d + e + f + g + h;
    [[clang::musttail]] return ping(n - 1, b, c, d, e, f, g, h, a + 1);
}
long ping(long n, long a, long b, long c, long d, long e, long f, long g, long h) {
    if (n == 0) return a - b + c - d + e - f + g - h;
    [[clang::musttail]] return pong(n - 1, h, a, b, c, d, e, f, g);
}
int main(void) {
    printf("%ld\\n", ping(1000000, 1, 2, 3, 4, 5, 6, 7, 8));
    return 0;
}
"""


def run(command, timeout=60, shell=False):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=timeout, shell=shell)
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def build(bcc, source, options, output):
    return run([bcc, str(source), f"--target={TARGET}", *options, "-o", str(output)])


def sibling_counts(bcc, source, options):
    """(jumps, calls) of `caller` to the callee in the native assembly, or
    None when the build fails."""
    code, out, _ = run([bcc, str(source), f"--target={TARGET}", *options, "--emit=asm"])
    if code != 0:
        return None
    body = out.split("\ncaller:", 1)[-1].split(".cfi_endproc", 1)[0]
    jumps = len(re.findall(r"\tjmp\tv?callee|\tjmpq\t\*%r11", body))
    calls = len(re.findall(r"\tcallq\tv?callee|\tcallq\t\*", body))
    return jumps, calls


WINDOWS = ("x86_64-pc-windows-msvc", "x86_64-w64-windows-gnu")


def windows_jumps(bcc, source):
    """For each Windows target, whether `caller` jumps to its callee in the
    native assembly or marks the call `tail` in the LLVM IR (with
    `--opt=bcc`): nothing can run Windows programs here, so the escaping
    and forwarding families check that they keep the call."""
    found = {}
    for target in WINDOWS:
        code, out, err = run([bcc, str(source), f"--target={target}", "--backend=native",
                              "--opt=bcc", "--emit=asm"])
        body = out.split("\ncaller:", 1)[-1].split(".seh_endproc", 1)[0]
        native = code != 0 or bool(re.search(r"jmpq?\t\*?v?callee|jmpq\t\*%rax", body))
        code, out, err = run([bcc, str(source), f"--target={target}", "--opt=bcc", "--emit=llvm"])
        caller = out.split("@caller(", 1)[-1].split("\n}", 1)[0]
        llvm = code != 0 or "tail call" in caller
        found[target] = {"native": native, "llvm": llvm}
    return found


def one(bcc, directory, seed, family="mixed"):
    text, facts = generate(seed, family)
    work = directory / f"seed-{seed}"
    work.mkdir(parents=True, exist_ok=True)
    source = work / "pair.c"
    source.write_text(text)
    row = dict(facts, arms={})
    code, _, err = build(bcc, source, REFERENCE, work / "reference.exe")
    if code != 0:
        row["reference"] = "compile-error: " + err.strip().splitlines()[-1] if err.strip() else "compile-error"
        return row
    code, expected, _ = run([str(work / "reference.exe")])
    row["reference"] = expected.strip() if code == 0 else f"exit {code}"
    if facts.get("family") == "struct-result":
        # The forwarded result object is the caller's own; the host GCC's
        # build, which knows nothing of it, must agree with the reference.
        code, _, err = run(["gcc", "-O0", "-w", str(source), "-o", str(work / "gcc.exe")])
        if code == 0:
            code, out, _ = run([str(work / "gcc.exe")])
            row["gcc"] = "pass" if code == 0 and out.strip() == row["reference"] else "wrong"
        else:
            row["gcc"] = "compile-error"
        row["forwards"] = forwards_result(bcc, source)
    for arm, options in ARMS.items():
        code, _, err = build(bcc, source, options, work / f"{arm}.exe")
        if code != 0:
            refused = MUSTTAIL_REFUSAL in err
            row["arms"][arm] = {"status": "refused" if refused else "compile-error",
                                "detail": err.strip().splitlines()[-1] if err.strip() else ""}
            continue
        code, out, _ = run([str(work / f"{arm}.exe")])
        status = "pass" if code == 0 and out.strip() == row["reference"] else "wrong"
        entry = {"status": status}
        if status != "pass":
            entry["detail"] = f"exit {code}: {out.strip()}"
        if arm in NATIVE:
            counts = sibling_counts(bcc, source, options)
            if counts:
                entry["jumps"], entry["calls"] = counts
        row["arms"][arm] = entry
    if facts.get("family") in ("escaping-parameter", "forwarder"):
        row["windows"] = windows_jumps(bcc, source)
    return row


def deep(bcc, directory):
    """The 1,000,000-deep musttail recursion under a 1 MiB stack, per arm."""
    source = directory / "deep.c"
    source.write_text(DEEP)
    results = {}
    for arm, options in {"B0": ["--backend=native"], "B1": ["--backend=native", "--opt=bcc"],
                         "A0": ["--llvm-opt=O0"], "A1": ARMS["A1"],
                         "B0-ssp": ["--backend=native", "-fstack-protector-all"]}.items():
        output = directory / f"deep-{arm}.exe"
        code, _, err = build(bcc, source, options, output)
        if code != 0:
            results[arm] = "compile-error: " + (err.strip().splitlines() or [""])[-1]
            continue
        code, out, _ = run(f"ulimit -s 1024 && {output}", timeout=120, shell=True)
        results[arm] = out.strip() if code == 0 else f"exit {code}"
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bcc", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--count", type=int, default=200)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--deep", action="store_true")
    parser.add_argument("--family", choices=["mixed", "struct-result"], default="mixed")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    seeds = range(args.seed, args.seed + args.count)
    with ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(lambda seed: one(args.bcc, args.output, seed, args.family), seeds))
    with open(args.output / "results.jsonl", "w") as out:
        for row in rows:
            out.write(json.dumps(row) + "\n")
    statuses = Counter()
    emitted = declined = 0
    refused = Counter()
    for row in rows:
        for arm, entry in row["arms"].items():
            statuses[(arm, entry["status"])] += 1
            if entry["status"] == "refused":
                refused[arm] += 1
            emitted += entry.get("jumps", 0)
            declined += entry.get("calls", 0)
    families = Counter(row.get("family", "pair") for row in rows)
    windows_wrong = [row["seed"] for row in rows
                     if any(v["native"] or v["llvm"] for v in row.get("windows", {}).values())]
    struct_rows = [row for row in rows if row.get("family") == "struct-result"]
    forwarding_wrong = [row["seed"] for row in struct_rows
                        if row.get("forwards") != row["forwarded"] or row.get("gcc") != "pass"]
    summary = {
        "programs": len(rows),
        "families": dict(families),
        "windows_jumps_in_kept_shapes": windows_wrong,
        "musttail_programs": sum(row["musttail"] for row in rows),
        "references_failed": sum(not row["reference"][:1].isdigit() for row in rows),
        "statuses": {f"{arm} {status}": n for (arm, status), n in sorted(statuses.items())},
        "native_sibling_calls_emitted": emitted,
        "native_calls_kept": declined,
        "refused_by_name": dict(refused),
    }
    if struct_rows:
        summary["struct_result"] = {
            "shapes": dict(Counter(row["shape"] for row in struct_rows)),
            "results": dict(Counter(row["result"] for row in struct_rows)),
            "forwarded": sum(bool(row.get("forwards")) for row in struct_rows),
            "gcc_agrees": sum(row.get("gcc") == "pass" for row in struct_rows),
            "wrong_forwarding_or_gcc": forwarding_wrong,
        }
    if args.deep:
        summary["deep"] = deep(args.bcc, args.output)
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))
    wrong = [row["seed"] for row in rows
             if any(entry["status"] in ("wrong", "compile-error") for entry in row["arms"].values())]
    wrong += windows_wrong + forwarding_wrong
    if wrong:
        print("programs with a wrong result or an unexpected error:", wrong)
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
