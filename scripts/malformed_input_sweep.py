#!/usr/bin/env python3
"""Malformed-input sweep: feed bcc-rust invalid and borderline C.

The contract under test is that invalid input yields diagnostics and a
non-zero exit, never a Rust panic, an "internal error", an abort, a hang or
unbounded memory. Each seed picks one file of a corpus and applies one to
three mutations to it, or generates one targeted program, deterministically:

- token mutations: delete, duplicate, swap, replace a token with one of
  another class, insert a keyword, punctuator, attribute or pragma, splice
  two files at random token positions, truncate mid-token, mid-string,
  mid-comment or mid-directive, unbalance brackets;
- byte mutations: invalid UTF-8, NULs, a very long line, a lone backslash,
  trigraphs, UCNs, carriage returns, a byte-order mark;
- preprocessor mutations: malformed directives, recursive and ill-formed
  macros, `#include` of the file itself, `__has_*` queries and `_Pragma`
  with garbage, pragmas in illegal positions;
- targeted programs for the recent features: attribute arguments of the
  wrong kind or count, fixed enums with wrong underlying types, conflicting
  tags, named `break`/`continue`, every registered builtin with wrong
  arguments, `_BitInt` widths, variably modified types where they are
  forbidden, `FENV_ROUND` directions, cleanup functions, `__asm__`,
  initializers, `_Generic`, static assertions;
- nesting just below and above `--max-nesting-depth`;
- driver option lists for the personalities (`--gcc-mode`, `--clang-mode`,
  `--clang-cl-mode`, `--tcc-mode`) with malformed and conflicting options
  and response files.

Every input runs under both identities in a language mode chosen by the
seed: `-E`, `--tokens` and the default semantic run always, `-fsyntax-only`
on every fourth seed, and when the semantic run accepts the input, the
lowering and back-end modes (`--emit=ir` with and without `--opt=bcc`,
`--emit=llvm`, the native back end's assembly and direct object, the
WebAssembly text and `--interpret` with a short step limit). A finding is an
exit by signal, a panic, "internal error", a verifier failure, an LLVM
abort, a timeout or a peak resident size above the cap. A sample of the
rejected inputs is also checked for diagnostic quality: every error has a
location inside the input, none is printed twice identically, and the error
count stays bounded.

Usage, from the repository root:

    python scripts/malformed_input_sweep.py corpus --output DIR [--gcc-dg DIR]
    python scripts/malformed_input_sweep.py run --bcc BIN --corpus DIR \\
        --output DIR --seed 1 --count 10000 --jobs 2
    python scripts/malformed_input_sweep.py as-is --bcc BIN --output DIR FILES...
    python scripts/malformed_input_sweep.py reduce --bcc BIN --input FILE \\
        --work DIR --key KEY -- ARGS...
    python scripts/malformed_input_sweep.py print --corpus DIR --seed N

Each run writes its input under the command's work directory (`OUTPUT/work`,
or `--work` for `reduce`), never elsewhere; the directory is removed on exit,
including on SIGINT, SIGTERM and SIGHUP, and what a SIGKILLed sweep left in
it is removed by the next one. Run the sweep in its own memory-capped scope,
niced, at low parallelism.
"""

import argparse
import json
import os
import random
import re
import resource
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# What makes a run a finding (besides a signal, a timeout and memory). A
# failed LLVM assertion aborts, which the signal reports: `--tokens` prints
# the input's string literals, which may well say "Assertion".
CRASH_MARKERS = ("panicked at", "internal error", "RUST_BACKTRACE", "verifier",
                 "LLVM ERROR", "Stack dump", "stack overflow",
                 "has overflowed its stack", "memory allocation of")

STANDARDS = ("c89", "c99", "c11", "c17", "c23", "c2y",
             "gnu89", "gnu99", "gnu11", "gnu17", "gnu23", "gnu2y")
IDENTITIES = ("clang", "gcc")

# Every mode, as the options it adds. `front` modes run for every input;
# `back` modes only for inputs the semantic run accepts.
MODES = {
    "E": ["-E"],
    "tokens": ["--tokens"],
    "sema": [],
    "syntax": ["-fsyntax-only"],
    "ir": ["--emit=ir"],
    "ir-opt": ["--emit=ir", "--opt=bcc"],
    "llvm": ["--emit=llvm"],
    "native-asm": ["--emit=asm", "--backend=native"],
    "native-obj": ["-c", "--backend=native", "--native-object", "-o", "{out}.o"],
    "wasm": ["--target=wasm32-wasip1", "--emit=wat"],
    "interp": ["--interpret", "--interpret-step-limit=200000"],
}
FRONT_MODES = ("E", "tokens", "sema")
BACK_MODES = ("ir", "ir-opt", "llvm", "native-asm", "native-obj", "wasm", "interp")

KEYWORDS = (
    "auto break case char const continue default do double else enum extern float for "
    "goto if inline int long register restrict return short signed sizeof static struct "
    "switch typedef union unsigned void volatile while _Alignas _Alignof _Atomic _Bool "
    "_Complex _Generic _Imaginary _Noreturn _Static_assert _Thread_local _BitInt alignas "
    "alignof bool constexpr false nullptr static_assert thread_local true typeof "
    "typeof_unqual _Decimal32 _Decimal64 _Decimal128 _Float16 _Float32 _Float64 _Float128 "
    "_Float32x _Float64x __int128 __attribute__ __asm__ __typeof__ __extension__ "
    "__label__ __auto_type __builtin_va_arg __builtin_offsetof __builtin_types_compatible_p "
    "__builtin_choose_expr __real__ __imag__ __restrict __inline __volatile__ __thread "
    "_Countof __declspec __int64 __try __except __finally __leave _Pragma __has_include "
    "__has_attribute __has_builtin __has_c_attribute __has_feature __has_extension "
    "__has_embed __has_include_next __builtin_has_attribute "
    "__builtin_call_with_static_chain").split()
PUNCTUATORS = ("[ ] ( ) { } . -> ++ -- & * + - ~ ! / % << >> < > <= >= == != ^ | && || "
               "? : ; ... = *= /= %= += -= <<= >>= &= ^= |= , # ## <: :> <% %> %: %:%: "
               ":: [[ ]]").split()
ATTRIBUTES = (
    "hardbool", "hardbool(0)", "hardbool(1, 2, 3)", "hardbool(\"x\")", "hardbool(1.5, x)",
    "alloc_size", "alloc_size(0)", "alloc_size(3)", "alloc_size(1, 2, 3)", "alloc_size(-1)",
    "alloc_size(\"s\")", "alloc_size(1.0)", "access", "access(read_only)",
    "access(read_only, 0)", "access(write_only, 1, 9)", "access(bogus, 1)", "access(none, x)",
    "cleanup", "cleanup(1)", "cleanup(nosuch)", "cleanup(main)", "cleanup(f, g)",
    "musttail", "musttail(1)", "nothrow", "nothrow(1)", "deprecated", "deprecated(1)",
    "deprecated(\"a\", \"b\")", "aligned(3)", "aligned(-8)", "aligned(1 << 40)",
    "vector_size(3)", "vector_size(-4)", "vector_size(1 << 40)", "mode(XX)", "mode(QI)",
    "mode(SF)", "mode", "packed(1)", "section(1)", "alias(\"nosuch\")", "ifunc(\"x\")",
    "constructor(-5)", "destructor(\"x\")", "format(printf, 0, 0)", "format(bogus, 1, 2)",
    "format(printf, 9, 10)", "nonnull(0)", "nonnull(99)", "sentinel(-1)",
    "cold, hot", "noreturn(1)", "warn_unused_result(1)", "visibility(\"bogus\")",
    "visibility", "weak, alias(\"x\")", "transparent_union", "designated_init",
    "counted_by(n)", "counted_by(1)", "counted_by", "fallthrough", "unused(1)",
    "assume(1)", "assume", "always_inline", "noinline(2)", "target(\"bogus\")",
    "target(\"arch=nosuch\")", "target_clones(\"avx\", 1)", "overloadable",
    "enable_if(1)", "diagnose_if(1, \"m\", \"bogus\")", "returns_twice(1)",
    "malloc(free)", "malloc(nosuch, 9)", "alloc_align(0)", "alloc_align(5)",
    "assume_aligned(0)", "assume_aligned(3, 9, 9)", "sysv_abi, ms_abi", "regparm(9)",
    "interrupt", "naked", "no_split_stack(1)", "copy(nosuch)", "copy(1)", "nonstring(1)",
    "warning(1)", "error", "zero_call_used_regs(\"bogus\")", "patchable_function_entry(-1)",
    "strict_flex_array(9)", "btf_decl_tag(1)", "flag_enum(1)", "enum_extensibility(x)")
STD_ATTRIBUTES = ("deprecated", "deprecated(1)", "fallthrough", "fallthrough(x)",
                  "maybe_unused(1)", "nodiscard(\"a\", \"b\")", "noreturn", "unsequenced",
                  "reproducible(1)", "_Noreturn", "gnu::hardbool(0, 1)", "gnu::cleanup(f)",
                  "clang::musttail", "clang::musttail(1)", "gnu::access(read_only, 1)",
                  "gnu::alloc_size(1)", "nosuch", "nosuch::nosuch(((", "gnu::", "::",
                  "gnu::nothrow", "gnu::aligned(", "clang::overloadable")
PRAGMAS = (
    "STDC FENV_ACCESS ON", "STDC FENV_ACCESS OFF", "STDC FENV_ACCESS BOGUS", "STDC FENV_ACCESS",
    "STDC FENV_ROUND FE_UPWARD", "STDC FENV_ROUND FE_DYNAMIC", "STDC FENV_ROUND FE_BOGUS",
    "STDC FENV_ROUND", "STDC FENV_ROUND 1", "STDC FENV_ROUND FE_TONEAREST extra",
    "STDC FENV_ROUND FE_TONEARESTFROMZERO", "STDC FENV_DEC_ROUND FE_DEC_UPWARD",
    "STDC FENV_DEC_ROUND", "STDC FP_CONTRACT ON", "STDC FP_CONTRACT", "STDC CX_LIMITED_RANGE",
    "STDC CX_LIMITED_RANGE DEFAULT junk", "STDC", "STDC BOGUS", "once", "once extra",
    "pack(push, 1)", "pack(pop)", "pack(3)", "pack(push, x, 99)", "pack(", "pack)",
    "GCC diagnostic push", "GCC diagnostic pop", "GCC diagnostic ignored \"-Wbogus\"",
    "GCC diagnostic error", "GCC diagnostic", "GCC poison int", "GCC poison", "GCC poison 1",
    "GCC system_header", "GCC dependency \"nosuch.h\"", "GCC warning \"w\"", "GCC error \"e\"",
    "GCC warning", "GCC push_options", "GCC pop_options", "GCC optimize(\"O0\")",
    "GCC target(\"bogus\")", "GCC visibility push(bogus)", "GCC visibility pop",
    "clang diagnostic push", "clang diagnostic ignored", "clang loop unroll(enable)",
    "clang fp contract(bogus)", "clang attribute push(__attribute__((cold)), apply_to=function)",
    "clang attribute pop", "float_control(precise, on)", "fenv_access(on)",
    "STDC FENV_ACCESS ON ON", "redefine_extname a b", "redefine_extname", "weak x",
    "weak", "message(\"m\")", "message(", "push_macro(\"X\")", "pop_macro(\"X\")",
    "push_macro(X)", "region", "endregion", "warning(disable: 4996)", "warning(push, 9)",
    "comment(lib, \"x\")", "intrinsic(memcpy)", "function(memcpy)", "omp parallel",
    "scalar_storage_order big-endian", "scalar_storage_order bogus", "unroll 4", "GCC unroll -1",
    "GCC ivdep", "GCC novector", "")
DIRECTIVES = ("define", "undef", "include", "include_next", "import", "if", "ifdef",
              "ifndef", "elif", "elifdef", "elifndef", "else", "endif", "line", "error",
              "warning", "pragma", "embed", "ident", "sccs", "assert", "unassert", "bogus", "")
GARBAGE = ("", "(", ")", "((", "1 +", "defined", "defined(", "defined X Y", "0x", "1e+",
           "'", "\"", "\"unterminated", "<", "<nosuch", "<stdio.h", "__FILE__", "1 / 0",
           "1 % 0", "-9223372036854775808 / -1", "18446744073709551616", "1 ? 2",
           "X(", "__has_include(", "__has_include(<>)", "__has_embed(\"x\" bogus)",
           "#", "##", "@", "`", "\\", "a b c", "0 ... 1", "4294967296", "99999999999999999999",
           "0b", "1.0", "'ab'", "L'", "u8\"x\"", "__VA_ARGS__", "__VA_OPT__(", "_Pragma(",
           "__COUNTER__", "__LINE__ __LINE__", "limit(-1)", "limit(1, 2)", "prefix(",
           "if_empty(x) suffix(y) limit(0)", "gnu::offset(9)", "clang::offset(-1)")
HAS_QUERIES = ("__has_include", "__has_include_next", "__has_attribute", "__has_c_attribute",
               "__has_builtin", "__has_feature", "__has_extension", "__has_embed",
               "__has_cpp_attribute", "__has_declspec_attribute", "__has_warning",
               "__is_target_arch", "__is_target_os", "__is_target_vendor",
               "__is_target_environment", "__is_identifier", "__building_module",
               "__is_target_variant_os", "__is_target_variant_environment")

TOKEN = re.compile(r"""
    (?P<nl>\n)
  | (?P<ws>[ \t\r\f\v]+)
  | (?P<comment>//[^\n]*|/\*(?:.|\n)*?\*/)
  | (?P<string>(?:u8|[uUL])?"(?:[^"\\\n]|\\.)*")
  | (?P<char>(?:u8|[uUL])?'(?:[^'\\\n]|\\.)*')
  | (?P<number>\.?[0-9](?:[eEpP][+-]|[0-9A-Za-z_.'])*)
  | (?P<ident>[A-Za-z_$][A-Za-z0-9_$]*)
  | (?P<punct>%:%:|\.\.\.|<<=|>>=|->|\+\+|--|<<|>>|<=|>=|==|!=|&&|\|\||[*/%+\-&^|]=|
              \#\#|<:|:>|<%|%>|%:|::|[][(){}.&*+\-~!/%<>^|?:;=,\#])
  | (?P<other>.)
""", re.VERBOSE | re.DOTALL)


def lex(source):
    """`source` as (kind, text) pairs whose texts join back to it exactly."""
    return [(m.lastgroup, m.group()) for m in TOKEN.finditer(source)]


def significant(tokens):
    """Indices of the tokens that are not white space or comments."""
    return [i for i, (kind, _) in enumerate(tokens) if kind not in ("ws", "nl", "comment")]


def join(tokens):
    return "".join(text for _, text in tokens)


# ------------------------------------------------------------------ mutators
def random_token(rng):
    """A token of a random class, with its kind."""
    pick = rng.randrange(8)
    if pick == 0:
        return "ident", rng.choice(KEYWORDS)
    if pick == 1:
        return "punct", rng.choice(PUNCTUATORS)
    if pick == 2:
        return "number", rng.choice(("0", "1", "0x", "1e", "08", "0b2", "1.", ".5e+",
                                     "18446744073709551616", "1wb", "1uwb", "0x1p", "1i",
                                     "1.0dd", "1.0df", "0x1.8p3f16", "1'000", "1__", "3.f128"))
    if pick == 3:
        return "string", rng.choice(("\"\"", "\"a\"", "u8\"\\xff\"", "L\"\\u0000\"",
                                     "\"\\q\"", "U\"\\U0010FFFF\"", "\"\\777\""))
    if pick == 4:
        return "char", rng.choice(("'a'", "''", "'ab'", "u8'\\xff'", "L'\\U00110000'",
                                   "'\\x'", "U'\\777'"))
    if pick == 5:
        return "ident", rng.choice(("x", "main", "__func__", "__VA_ARGS__", "__VA_OPT__",
                                    "defined", "_", "$", "\\u00e9", "\u00e9t\u00e9",
                                    "__builtin_unreachable", "__builtin_trap"))
    if pick == 6:
        return "other", rng.choice(("@", "`", "\\", "\u00a0", "\u200b", "\x7f"))
    return "punct", rng.choice(("(", ")", "[", "]", "{", "}", ";", ","))


def mutate_tokens(rng, source, kind):
    tokens = lex(source)
    sig = significant(tokens)
    if not sig:
        return source + " " + random_token(rng)[1]
    at = rng.choice(sig)
    if kind == "delete":
        span = rng.choice((1, 1, 1, 2, 3, 8))
        for i in sig[sig.index(at):sig.index(at) + span]:
            tokens[i] = ("ws", " ")
    elif kind == "duplicate":
        span = sig[sig.index(at):sig.index(at) + rng.choice((1, 2, 5))]
        copy = [tokens[i] for i in range(span[0], span[-1] + 1)]
        tokens[span[-1] + 1:span[-1] + 1] = [("ws", " ")] + copy
    elif kind == "swap":
        other = rng.choice(sig)
        tokens[at], tokens[other] = tokens[other], tokens[at]
    elif kind == "replace":
        tokens[at] = random_token(rng)
    elif kind == "insert-keyword":
        tokens[at:at] = [("ident", rng.choice(KEYWORDS)), ("ws", " ")]
    elif kind == "insert-punctuator":
        tokens[at:at] = [("punct", rng.choice(PUNCTUATORS)), ("ws", " ")]
    elif kind == "insert-attribute":
        if rng.random() < 0.5:
            text = f"__attribute__(({rng.choice(ATTRIBUTES)})) "
        else:
            text = f"[[{rng.choice(STD_ATTRIBUTES)}]] "
        tokens[at:at] = [("other", text)]
    elif kind == "insert-pragma":
        pragma = rng.choice(PRAGMAS)
        if rng.random() < 0.5:
            escaped = pragma.replace("\\", "\\\\").replace("\"", "\\\"")
            text = f" _Pragma(\"{escaped}\") "
        else:
            text = f"\n#pragma {pragma}\n"
        tokens[at:at] = [("other", text)]
    elif kind == "unbalance":
        brackets = [i for i in sig if tokens[i][1] in "()[]{}"]
        if brackets and rng.random() < 0.6:
            tokens[rng.choice(brackets)] = ("ws", " ")
        else:
            tokens[at:at] = [("punct", rng.choice("([{)]}" * 2 + "<:<%"))]
    return join(tokens)


def truncate(rng, source):
    """`source` cut inside a token of a chosen kind when it has one."""
    tokens = lex(source)
    want = rng.choice(("string", "char", "comment", "number", "ident", "directive", "any"))
    offsets, at = [], 0
    for kind, text in tokens:
        offsets.append(at)
        at += len(text)
    if want == "directive":
        lines = [m.start() for m in re.finditer(r"(?m)^[ \t]*#", source)]
        if lines:
            start = rng.choice(lines)
            end = source.find("\n", start)
            end = len(source) if end < 0 else end
            return source[:rng.randint(start, end)]
    candidates = [i for i, (kind, text) in enumerate(tokens)
                  if (want == "any" or kind == want) and len(text) > 1]
    if not candidates:
        return source[:rng.randrange(len(source) + 1)]
    i = rng.choice(candidates)
    return source[:offsets[i] + rng.randrange(1, len(tokens[i][1]))]


def splice(rng, source, other):
    """The start of `source` up to a random token, then the rest of `other`
    from a random token."""
    a, b = lex(source), lex(other)
    cut_a = rng.randrange(len(a) + 1)
    cut_b = rng.randrange(len(b) + 1)
    return join(a[:cut_a]) + join(b[cut_b:])


def mutate_bytes(rng, data, kind):
    """`data` (bytes) with a byte-level defect."""
    at = rng.randrange(len(data) + 1)
    if kind == "invalid-utf8":
        bad = rng.choice((b"\xff", b"\xc0\x80", b"\xe2\x82", b"\xed\xa0\x80", b"\xf4\x90\x80\x80",
                          b"\x80", b"\xf8\x88\x80\x80\x80"))
        if rng.random() < 0.5:
            # inside a string, a comment or an identifier
            wrap = rng.choice((b'"%s"', b"/* %s */", b"x%sy", b"'%s'", b"// %s\n"))
            bad = wrap.replace(b"%s", bad)
        return data[:at] + bad + data[at:]
    if kind == "nul":
        return data[:at] + b"\0" * rng.choice((1, 1, 3)) + data[at:]
    if kind == "long-line":
        unit = rng.choice((b"x", b"1+", b"a,", b"(", b" ", b"/**/", b"\\\n", b"\"aaaa",
                           b"#define A A\n"))
        return data[:at] + unit * rng.choice((10_000, 50_000, 200_000)) + data[at:]
    if kind == "backslash":
        return data[:at] + rng.choice((b"\\", b"\\ \n", b"\\\r\n", b"\\\\\n")) + data[at:]
    if kind == "trigraph":
        return data[:at] + rng.choice((b"??=", b"??/", b"??'", b"??(", b"??)", b"??!", b"??<",
                                       b"??>", b"??-", b"??/\n", b"???")) + data[at:]
    if kind == "ucn":
        return data[:at] + rng.choice((b"\\u", b"\\u00", b"\\u0041", b"\\U0010FFFF",
                                       b"\\U00110000", b"\\uD800", b"\\u0024", b"\\u0300x",
                                       b"x\\u0300", b"\\U", b"\\N{LATIN SMALL LETTER A}",
                                       b"\\N{", b"\\u{41}", b"\\u{")) + data[at:]
    if kind == "carriage-return":
        return data.replace(b"\n", rng.choice((b"\r", b"\r\n", b"\n\r")))
    return data[:at] + b"\xef\xbb\xbf" + data[at:]  # byte-order mark


def mutate_preprocessor(rng, source, kind):
    lines = source.split("\n")
    at = rng.randrange(len(lines) + 1)
    if kind == "directive":
        text = f"#{rng.choice(DIRECTIVES)} {rng.choice(GARBAGE)} {rng.choice(GARBAGE)}"
        if rng.random() < 0.3:
            text = "#" + rng.choice(("if", "ifdef", "ifndef")) + " 1\n" + text
        lines.insert(at, text)
    elif kind == "macro":
        name = rng.choice(("X", "F", "int", "main", "defined", "__LINE__", "__VA_ARGS__",
                           "__has_include", "_Pragma", "if", "f", "printf", "__STDC__"))
        body = rng.choice((
            f"{name}", f"{name} + {name}", f"({name}({name}))", "#x", "##", "x ## ##",
            "# __VA_ARGS__", "__VA_OPT__(", "__VA_OPT__(__VA_OPT__())", "_Pragma(\"once\")",
            "_Pragma(", "defined(X)", "__COUNTER__ ## __COUNTER__", "a ## 1.0e ## +",
            "L ## \"x\"", "/ ## /", "\"", "'", "@"))
        params = rng.choice(("", "()", "(x)", "(x, x)", "(...)", "(x, ...)", "(..., x)", "(",
                             "(1)", "(x y)", "(__VA_ARGS__)", "(x,)", "(x...)"))
        lines.insert(at, f"#define {name}{params} {body}")
        if rng.random() < 0.5:
            lines.insert(rng.randrange(len(lines) + 1),
                         rng.choice((f"{name}", f"{name}(", f"{name}()", f"{name}(1, 2, 3)",
                                     f"{name}({name}({name}))", f"#undef {name}")))
    elif kind == "recursive-macro":
        lines.insert(at, rng.choice((
            "#define A B\n#define B A\nA B",
            "#define f(x) g(x\n#define g(x) f(x)\nf(1)) g(f(f(2)))",
            "#define R(x) x R(x) R\nR(R(R(1)))",
            "#define E(...) __VA_OPT__(E(__VA_ARGS__))\nE(1, 2)",
            "#define P(x) _Pragma(#x) P(x)\nP(once)",
            "#define D2(x) x x\n#define D4(x) D2(D2(x))\n#define D16(x) D4(D4(x))\n"
            "#define D256(x) D16(D16(x))\nint big[] = { D256(D16(1,)) };",
            "#define CAT(a, b) a ## b\n#define X CAT(X, X)\nX")))
    elif kind == "self-include":
        lines.insert(at, rng.choice(("#include __FILE__", "#include_next __FILE__",
                                     "#embed __FILE__", "#include \"" + "../" * 40 + "x.h\"",
                                     "#include <" + "a" * 5000 + ">", "#include",
                                     "#include \"\"", "#include <>", "#import __FILE__",
                                     "#if __has_include(__FILE__)\n#include __FILE__\n#endif",
                                     "#embed __FILE__ limit(1000000000000000000000)",
                                     "#embed __FILE__ prefix( suffix(",
                                     "static const char e[] = {\n#embed __FILE__\n};")))
    elif kind == "has-query":
        query = rng.choice(HAS_QUERIES)
        argument = rng.choice(GARBAGE + ("x", "<stdio.h>", "\"x.h\"", "gnu::hardbool",
                                         "clang::musttail", "__builtin_trap", "c_alignas",
                                         "x86_64", "linux"))
        close = rng.choice((")", "", "))", ") 1"))
        lines.insert(at, f"#if {query}({argument}{close}\n#endif")
        if rng.random() < 0.5:
            lines.insert(rng.randrange(len(lines) + 1),
                         f"int q = {query}({argument}{close};")
    elif kind == "pragma-string":
        text = rng.choice(("_Pragma(", "_Pragma()", "_Pragma(1)", "_Pragma(\"\")",
                           "_Pragma(\"STDC FENV_ROUND\")", "_Pragma(L\"once\")",
                           "_Pragma(u8\"STDC FENV_ACCESS ON\")", "_Pragma(\"\\\"\")",
                           "_Pragma(\"pack(\" \"push)\")", "_Pragma(\"GCC poison int\") int",
                           "_Pragma(\"STDC FENV_ROUND FE_UPWARD\") _Pragma(\"STDC FENV_ROUND\")",
                           "_Pragma(\"clang attribute push\")", "_Pragma \"x\"",
                           "_Pragma(\"\\n#define X\")", "_Pragma(\"GCC warning\")"))
        lines.insert(at, text)
    elif kind == "pragma-position":
        tokens = lex(source)
        sig = significant(tokens)
        pragma = rng.choice(PRAGMAS)
        escaped = pragma.replace("\\", "\\\\").replace("\"", "\\\"")
        if sig:
            i = rng.choice(sig)
            tokens[i:i] = [("other", rng.choice((f" _Pragma(\"{escaped}\") ",
                                                  f"\n#pragma {pragma}\n")))]
            return join(tokens)
        lines.insert(at, f"#pragma {pragma}")
    elif kind == "conditional":
        lines.insert(at, rng.choice(("#if 1", "#else", "#endif", "#elif", "#elif 1",
                                     "#if", "#ifdef", "#if 0\n#else\n#else\n#endif",
                                     "#elifdef X", "#if 0\n'\n#endif", "#if 0\n#bogus\n#endif",
                                     "#if 0\n\"\n#else\n#endif")))
    elif kind == "line":
        lines.insert(at, rng.choice(("#line 0", "#line 2147483648", "#line -1",
                                     "#line 1 \"\\\"", "#line 99999999999999999999",
                                     "#line x", "# 1 \"f.c\" 9 9 9", "# 4294967295",
                                     "#line 10 L\"w\"", "#line 5 \"a\" junk")))
    return "\n".join(lines)


# -------------------------------------------------------- targeted programs
FUNC_TYPES = ("int", "void", "long", "char *", "double", "struct S", "_Bool", "float",
              "int (*)(void)", "void *", "unsigned _BitInt(7)", "_Complex double")
ENUM_BASES = ("int", "unsigned char", "long long", "_Bool", "bool", "char", "float",
              "double", "struct S", "union U", "int *", "void", "const int", "volatile long",
              "_Atomic int", "_BitInt(12)", "unsigned _BitInt(65)", "enum E", "int[2]",
              "int (void)", "__int128", "typeof(1.0)", "E", "", "1", "_Complex int",
              "signed", "unsigned", "long double", "const", "restrict int")


def targeted_attribute(rng):
    attribute = rng.choice(ATTRIBUTES)
    place = rng.randrange(8)
    spell = f"__attribute__(({attribute}))"
    if rng.random() < 0.3:
        spell = f"[[gnu::{attribute}]]"
    decls = (
        f"{spell} int g;",
        f"int f(int a, int *b) {spell};\nint f(int a, int *b) {{ return a; }}",
        f"void f(void) {{ int x {spell} = 0; (void)x; }}",
        f"typedef int T {spell};\nT t;",
        f"struct S {{ int m {spell}; int n; }} s;",
        f"enum {spell} E {{ A }};",
        f"void *f(int, int) {spell};\nint n = sizeof *f(3, 4);",
        f"int f(int x) {{ if (x) return f(x - 1); {spell} return f(x); }}",
    )
    body = decls[place]
    extra = "\nvoid cl(int *p) {}\nint main(void) { return 0; }\n"
    return body + extra


def targeted_enum(rng):
    base = rng.choice(ENUM_BASES)
    forms = (
        f"enum E : {base} {{ A, B = 300, C = -1 }};",
        f"enum E : {base};\nenum E : int {{ A }};",
        f"enum E {{ A }};\nenum E : {base} {{ B }};",
        f"enum : {base} {{ A }};",
        f"struct S {{ enum E : {base} {{ A }} m : 3; }};",
        f"typedef enum E : {base} T;\nT x = 1;",
        f"enum E : {base} {{ A = 1ULL << 63, B }};",
        f"int f(enum E : {base} {{ A }} x);",
        f"enum E : {base} {{ A = sizeof(enum E) }};",
        f"enum E : {base} : {base} {{ A }};",
        f"_Static_assert(sizeof(enum : {base} {{ Z }}) == 1, \"x\");",
    )
    return "struct S { int a; };\nunion U { int a; };\n" + rng.choice(forms) + \
        "\nint main(void) { return 0; }\n"


def targeted_tags(rng):
    kinds = ("struct", "union", "enum")
    a, b = rng.choice(kinds), rng.choice(kinds)
    bodies = {"struct": "{ int x; }", "union": "{ float y; }", "enum": "{ Q }"}
    alt = {"struct": "{ long x; }", "union": "{ int y; int z; }", "enum": "{ Q, R }"}
    forms = (
        f"{a} T {bodies[a]};\n{b} T {alt[b]};",
        f"{a} T {bodies[a]};\nvoid f(void) {{ {b} T {alt[b]}; {a} T v; }}",
        f"{a} T;\n{b} T {bodies[b]};",
        f"{a} T {bodies[a]};\n{a} T {bodies[a]};",
        f"{a} T {{ {a} T {bodies[a]} m; }};",
        f"{a} T {bodies[a]} x;\ntypedef {b} T T;\nT y;",
        f"void f({a} T {bodies[a]} p);\nvoid f({a} T {bodies[a]} p) {{}}",
        f"{a} T {{ int x; }} v = {{ .x = 1 }}, w = sizeof({a} T {alt[a]});",
    )
    return rng.choice(forms) + "\nint main(void) { return 0; }\n"


def targeted_jumps(rng):
    statements = (
        "L: { break L; }", "L: if (1) continue L;", "L: switch (1) { case 1: continue L; }",
        "L: for (;;) { M: { break M; } }", "for (;;) break L;", "L: L: for (;;) break L;",
        "L: do break X; while (0);", "L: while (1) { void g(void) { break L; } }",
        "L: for (;;) { int a[(({ break L; 1; }))]; }", "break;", "continue;",
        "switch (1) { continue; }", "L: for (;;) { switch (0) { default: continue L; } }",
        "L: for (int i = 0; i < 1; i++) goto L;", "L: ; for (;;) break L;",
        "L: for (;;) { _Generic(1, int: ({ break L; 0; })); }", "break 1;", "continue L",
        "L: for (;;) { M: while (1) { break M M; } }", "if (int x = 1; x) break;",
        "if (int x = 1, y; ) ;", "switch (int v[x]; 1) { }", "if (typedef int T; 1) ;",
        "if (static int s = 1; s) ;", "if (int x = 1; int y = 2) ;", "if (; 1) ;",
        "if (struct S { int a; } s = {1}; s.a) ;", "while (int x = 0) ;",
        "for (int i = 0; int j = 1; ) ;", "switch (int x = 2; x) { case x: ; }")
    return ("int x = 1;\nint main(void) {\n" + "\n".join(rng.choice(statements)
                                                       for _ in range(rng.randint(1, 3))) +
            "\nreturn 0;\n}\n")


BUILTIN_ARGUMENTS = ("", "1", "1, 2", "1, 2, 3", "1, 2, 3, 4, 5", "p", "&s", "s", "1.5",
                     "\"str\"", "(void)0", "f", "x, x, x", "1.0L, p", "&p, 1", "int",
                     "(int *)0, 1, 2", "-1", "__builtin_trap", "v", "1ULL << 63, 0",
                     "&x, 1, 2, 3, 4, 5, 6", "(_BitInt(129))1", "c", "a")


def targeted_builtin(rng, builtins):
    name = rng.choice(builtins)
    arguments = rng.choice(BUILTIN_ARGUMENTS)
    use = rng.choice((
        f"(void){name}({arguments});", f"int r = {name}({arguments});",
        f"static int k = {name}({arguments});", f"return {name}({arguments});",
        f"void *q = &{name};", f"(void)sizeof({name}({arguments}));",
        f"_Static_assert({name}({arguments}), \"x\");", f"{name};",
        f"int (*fp)() = {name};", f"__typeof__({name}({arguments})) t;"))
    return ("struct S { int m; } s;\nint *p; int x; float v __attribute__((vector_size(16)));\n"
            "_Complex double c; int a[4];\nint f(int);\n"
            f"int main(void) {{\n{use}\nreturn 0;\n}}\n")


def targeted_bitint(rng):
    width = rng.choice(("0", "-1", "1", "65536", "65535", "8388608", "8388609", "1 << 31",
                        "18446744073709551616", "x", "1.0", "\"8\"", "", "128", "(2, 3)",
                        "sizeof(int)", "__BITINT_MAXWIDTH__", "__BITINT_MAXWIDTH__ + 1"))
    sign = rng.choice(("", "unsigned ", "signed ", "const "))
    forms = (f"{sign}_BitInt({width}) x = 1;", f"int f({sign}_BitInt({width}) a);",
             f"struct S {{ {sign}_BitInt({width}) b : 3; }};",
             f"int n = sizeof({sign}_BitInt({width}));",
             f"{sign}_BitInt({width}) a[2] = {{ 1, 2 }}; int m = a[0] / a[1];",
             f"int g(void) {{ return (int)({sign}_BitInt({width}))-1 >> 70; }}",
             f"enum E : {sign}_BitInt({width}) {{ A }};")
    return rng.choice(forms) + "\nint main(void) { return 0; }\n"


def targeted_vla(rng):
    forms = (
        "int n = 3;\nint g[n];", "int n;\nstatic int a[n];",
        "void f(int n) { static int a[n]; }", "void f(int n) { extern int a[n]; }",
        "void f(int n) { struct S { int a[n]; }; }", "void f(int n) { union U { int a[n]; }; }",
        "void f(int n) { int a[n] = { 1, 2 }; }", "void f(int n) { goto L; int a[n]; L: ; }",
        "void f(int n) { switch (n) { int a[n]; case 1: ; } }",
        "void f(int n) { typedef int T[n]; static T t; }",
        "void f(int n) { _Thread_local int a[n]; }", "int n = 1;\ntypedef int T[n];",
        "void f(int n) { int (*p)[n] = 0; static int (*q)[n]; }",
        "int f(int n, int a[*]);\nint f(int n, int a[*]) { return 0; }",
        "void f(int n) { struct S { int m; int a[]; } s[n]; }",
        "void f(int n) { int a[n][n] = { 0 }; (void)_Generic(a, int (*)[n]: 1); }",
        "void f(int n) { int a[n]; _Static_assert(sizeof a, \"\"); }",
        "void f(int n) { L: for (;;) { int a[n]; continue L; } }",
        "void f(int n) { __label__ l; int a[n]; goto *&&l; l: ; }",
        "void f(int n) { int a[-n]; int b[0]; int c[n - n]; }",
        "void f(int n) { int a[n] __attribute__((cleanup(f))); }",
        "void f(int n) { struct S { int k; int a[n]; } s = { 1 }; }",
        "void f(int n) { enum E : char[n] { A }; }", "void f(int n) { int (*f2)(int a[n][]); }",
        "void f(int n) { if (int a[n] = {}; 1) ; }",
        "void f(int n) { __builtin_offsetof(struct { int a[n]; }, a); }",
        "void f(int n) { _Atomic(int[n]) x; }", "void f(int n) { int a[n]; return a; }")
    return rng.choice(forms) + "\nint main(void) { return 0; }\n"


def targeted_fenv(rng):
    direction = rng.choice(("FE_UPWARD", "FE_DOWNWARD", "FE_TONEAREST", "FE_TOWARDZERO",
                            "FE_DYNAMIC", "FE_TONEARESTFROMZERO", "FE_BOGUS", "1", "", "\"x\"",
                            "FE_UPWARD FE_DOWNWARD", "(FE_UPWARD)", "fe_upward", "FE_DEC_UPWARD"))
    pragma = rng.choice(("STDC FENV_ROUND", "STDC FENV_ACCESS", "STDC FENV_DEC_ROUND",
                         "STDC FP_CONTRACT", "STDC CX_LIMITED_RANGE"))
    where = rng.randrange(6)
    line = f"#pragma {pragma} {direction}"
    bodies = (
        f"{line}\ndouble f(double a) {{ return a * 3.0; }}",
        f"double f(double a) {{\n  double b = a;\n{line}\n  return b / 3.0; }}",
        f"double f(double a) {{ {{\n{line}\n  return a + 1; }} }}",
        f"struct S {{ int a;\n{line}\n  int b; }};",
        f"double f(double a) {{ return a +\n{line}\n 1.0; }}",
        f"static const double k = 1.0 / 3.0;\n{line}\nstatic const double l = 1.0 / 3.0;\n"
        f"_Static_assert(1.0 / 3.0 > 0, \"\");",
    )
    return bodies[where] + "\nint main(void) { return 0; }\n"


def targeted_cleanup(rng):
    fn = rng.choice(("void cl(int *p) {}", "void cl(int p) {}", "int cl(int *p, int q) {}",
                     "void cl(void) {}", "void cl(long *p) {}", "void cl(...) {}",
                     "int cl;", "void cl(const int *p) {}", "void cl(int **p) {}",
                     "#define cl 1", "typedef int cl;", "void cl(struct S *p) {}",
                     "_Noreturn void cl(int *p) { for (;;) ; }"))
    var = rng.choice(("int x", "static int x", "extern int x", "register int x",
                      "int x[3]", "struct S { int a; } x", "int x : 3", "int *x",
                      "_Thread_local int x", "int x, y", "int (*x)(void)"))
    return (f"struct S;\n{fn}\nint main(void) {{\n  {var} __attribute__((cleanup(cl)));\n"
            "  return 0;\n}\n")


def targeted_asm(rng):
    template = rng.choice(("\"\"", "\"nop\"", "\"%0\"", "\"%9\"", "\"%l0\"", "\"%[x]\"",
                           "\"%=\"", "\"%\"", "\"%c0 %P0 %a0 %q0 %z0\"", "1", "L\"x\"", "",
                           "\"mov %0, %1\" \"\\n\"", "\"%[nosuch]\"", "\"%h0\""))
    constraint = rng.choice(("\"r\"", "\"=r\"", "\"+r\"", "\"\"", "\"=\"", "\"=&\"", "\"m\"",
                             "\"i\"", "\"n\"", "\"bogus\"", "\"=rm\"", "\"0\"", "\"9\"",
                             "\"=@ccbogus\"", "\"=@cceq\"", "\"g\"", "\"X\"", "\"{eax}\"",
                             "\"[x]\"", "1"))
    operand = rng.choice(("x", "(x)", "1", "x + 1", "*p", "s", "f", "c", "b", "a", ""))
    clobber = rng.choice(("", ": \"memory\"", ": \"bogus\"", ": \"eax\", \"eax\"",
                          ": \"cc\" : L", ": : ", ": 1"))
    qualifier = rng.choice(("", "volatile ", "goto ", "inline ", "volatile volatile ",
                            "const ", "restrict "))
    kind = rng.randrange(4)
    if kind == 0:
        stmt = f"__asm__ {qualifier}({template} : {constraint} ({operand}) {clobber});"
    elif kind == 1:
        stmt = f"__asm__ {qualifier}({template} : : {constraint} ({operand}) {clobber});"
    elif kind == 2:
        stmt = f"__asm__ goto({template} : : {constraint} ({operand}) : : L, nosuch);"
    else:
        stmt = f"register int r __asm__({template}) = 1; (void)r;"
    label = rng.choice(("", "int y __asm__(\"\");\n", "int z __asm__(1);\n",
                        "int w __asm__(\"a\" \"b\") = 1;\n", "void g(void) __asm__(L\"g\");\n",
                        "__asm__(\"top-level\" : \"=r\"(x));\n", "__asm__;\n"))
    return (f"int x; int *p; struct S {{ int m; }} s; int f(void); _Complex double c;\n"
            f"int b : 1; double a[2];\n{label}"
            f"int main(void) {{\n  {stmt}\nL:\n  return 0;\n}}\n")


def targeted_initializer(rng):
    kind = rng.choice(("int a[2]", "int a[]", "struct S a", "union U a", "char a[3]",
                       "int a[2][2]", "struct F a", "double _Complex a", "int *a", "_Bool a",
                       "struct S a[]", "int a", "float a __attribute__((vector_size(8)))",
                       "_BitInt(9) a", "struct B a", "wchar_t a[2]", "char a[]",
                       "struct S *a", "enum E a", "int (*a)[2]"))
    init = rng.choice(("{}", "{{}}", "{ 1, 2, 3 }", "{ .x = 1 }", "{ [5] = 1 }", "{ [-1] = 1 }",
                       "{ [1 ... 0] = 1 }", "{ .m.n = 1 }", "{ [0].m = 1, [0] = {} }",
                       "\"abcdef\"", "L\"ab\"", "{ \"ab\", \"cd\" }", "{ { { { 1 } } } }",
                       "1", "{ 1, }", "{ , }", "{ .m = { 1, 2 } }", "{ [0][0] = 1 }",
                       "{ .b = 99 }", "{ .flex = { 1, 2, 3 } }", "(int[]){ 1 }", "a",
                       "{ [0 ... 1000000000] = 1 }", "{ [1] = 1, 2, 3, [0] = 4 }",
                       "u8\"x\"", "{ .m = 1, .m = 2 }", "{ (void)0 }", "{ 1.5 }",
                       "{ [sizeof(int)] = 2 }", "{ .m = }", "{ [ ] = 1 }", "{ . = 1 }",
                       "{ .x }", "{ [0] }", "{ = 1 }"))
    storage = rng.choice(("", "static ", "constexpr ", "_Thread_local "))
    return ("typedef __WCHAR_TYPE__ wchar_t;\nstruct S { int m; char c[2]; };\n"
            "union U { int m; float f; };\nstruct F { int n; int flex[]; };\n"
            "struct B { int b : 3; unsigned u : 1; };\nenum E { Z };\n"
            f"{storage}{kind} = {init};\n"
            f"int main(void) {{ {storage}{kind} = {init}; return 0; }}\n")


def targeted_generic(rng):
    assoc = [rng.choice(("int: 1", "int: 2", "const int: 3", "default: 4", "default: 5",
                         "int[]: 6", "int[3]: 7", "void: 8", "struct T: 9", "int(void): 10",
                         "long: 11", "signed int: 12", "_Atomic int: 13", "int[n]: 14",
                         "char *: 15", "enum E: 16", "unsigned: 17", "typeof(1): 18",
                         "x: 19", "1: 20", ": 21", "int 22"))
             for _ in range(rng.randint(0, 4))]
    controlling = rng.choice(("1", "x", "(void)0", "a", "f", "int", "\"s\"", "", "1, 2",
                              "int[n]", "struct T", "e"))
    return (f"int x; int a[3]; int f(void); enum E {{ Z }} e; int n = 2;\n"
            f"int main(void) {{ return _Generic({controlling}, {', '.join(assoc)}); }}\n")


def targeted_static_assert(rng):
    condition = rng.choice(("x", "f()", "1.5", "(int)1.5", "\"s\"", "&x", "&x == 0", "a[0]",
                            "sizeof(int[n])", "0", "(1, 1)", "n", "", "1 / 0", "1 << 99",
                            "__builtin_constant_p(x)", "(int *)0 == 0", "s.m",
                            "_Generic(1, default: x)", "1 ? 1 : x", "0 && x", "(struct S){1}.m"))
    message = rng.choice((", \"m\"", "", ", 1", ", u8\"m\"", ", L\"m\"", ", \"m\" \"n\"",
                          ", \"\\q\"", ", x"))
    spelled = rng.choice(("_Static_assert", "static_assert"))
    where = rng.randrange(3)
    stmt = f"{spelled}({condition}{message});"
    struct = "struct S { int m; };\nconst int x = 1; int n = 1; int a[1]; int f(void);\n"
    if where == 0:
        return struct + stmt + "\nint main(void) { return 0; }\n"
    if where == 1:
        return struct + "int main(void) { " + stmt + " return 0; }\n"
    return struct + "struct T { int a; " + stmt + " };\nint main(void) { return 0; }\n"


def targeted_musttail(rng):
    callee = rng.choice(("int g(int);", "long g(int);", "int g(int, ...);", "int g(double);",
                         "struct R { int a[9]; } g(int);", "void g(int);",
                         "int g(int) __attribute__((noreturn));", "int (*g)(int);"))
    stmt = rng.choice(("[[clang::musttail]] return g(1);", "[[clang::musttail]] return 1;",
                       "[[clang::musttail]] g(1);", "[[clang::musttail]] return (g(1));",
                       "[[clang::musttail]] return g(1) + 1;", "__attribute__((musttail)) return g(1);",
                       "[[clang::musttail]] [[clang::musttail]] return g(1);",
                       "[[clang::musttail]] return ((int (*)(int))g)(1);",
                       "{ int v[a]; [[clang::musttail]] return g(v[0]); }",
                       "{ int c __attribute__((cleanup(cl))) = 0; [[clang::musttail]] return g(c); }",
                       "[[clang::musttail]] return __builtin_call_with_static_chain(g(1), &a);",
                       "[[clang::musttail]] return __builtin_call_with_static_chain(1, 2);",
                       "return __builtin_call_with_static_chain(g, 1);",
                       "return __builtin_has_attribute(g, noreturn);",
                       "return __builtin_has_attribute(int, aligned(4));"))
    return (f"void cl(int *p) {{}}\n{callee}\nint f(int a) {{\n  {stmt}\n}}\n"
            "int main(void) { return 0; }\n")


TARGETED = ("attribute", "enum", "tags", "jumps", "builtin", "bitint", "vla", "fenv",
            "cleanup", "asm", "initializer", "generic", "static-assert", "musttail")


def targeted(rng, kind, builtins):
    if kind == "builtin":
        return targeted_builtin(rng, builtins)
    return {
        "attribute": targeted_attribute, "enum": targeted_enum, "tags": targeted_tags,
        "jumps": targeted_jumps, "bitint": targeted_bitint, "vla": targeted_vla,
        "fenv": targeted_fenv, "cleanup": targeted_cleanup, "asm": targeted_asm,
        "initializer": targeted_initializer, "generic": targeted_generic,
        "static-assert": targeted_static_assert, "musttail": targeted_musttail,
    }[kind](rng)


# --------------------------------------------------------------- nesting
NESTINGS = {
    "parens": ("int x = ", "(", "1", ")", ";"),
    "braces": ("void f(void) ", "{", "", "}", ""),
    "init": ("int x[1] = ", "{", "1", "}", ";"),
    "pointer": ("int ", "*", "p", "", ";"),
    "declarator": ("int ", "(", "p", ")", ";"),
    "array": ("int p", "[1]", "", "", ";"),
    "function": ("int p", "(void)", "", "", ";"),
    "funcptr": ("int ", "(*", "p", ")(void)", ";"),
    "unary": ("int x = ", "-", "1", "", ";"),
    "not": ("int x = ", "!", "1", "", ";"),
    "cast": ("int x = ", "(int)", "1", "", ";"),
    "sizeof": ("int x = ", "sizeof ", "1", "", ";"),
    "ternary": ("int x = ", "1 ? 2 : ", "3", "", ";"),
    "assign": ("void f(void) { int a; ", "a = ", "1", "", "; }"),
    "binary": ("int x = 1", " + 1", "", "", ";"),
    "comma": ("void f(void) { int a; ", "(a, ", "1", ")", "; }"),
    "if": ("void f(int a) { ", "if (a) ", ";", "", " }"),
    "while": ("void f(int a) { ", "while (a) ", ";", "", " }"),
    "struct": ("", "struct { ", "int m;", " } m;", ""),
    "generic": ("int x = ", "_Generic(", "1", ", default: 1)", ";"),
    "statement-expr": ("int f(void) { return ", "({ ", "1", "; })", "; }"),
    "pp-if": ("", "#if 1\n", "int x;\n", "#endif\n", ""),
    "pp-paren": ("#if ", "(", "1", ")", "\n#endif\n"),
    "macro": ("#define F(x) (x)\nint x = ", "F(", "1", ")", ";"),
    "attribute": ("int x ", "__attribute__((aligned(", "4", ")))", ";"),
    "typeof": ("", "typeof(", "int", ")", " x;"),
    "compound-literal": ("int *p = ", "(int[]){ ", "1", " }", ";"),
}


def nesting(rng):
    """A construct nested to just below, at or above a small
    `--max-nesting-depth`, with that option."""
    name = rng.choice(sorted(NESTINGS))
    prefix, opening, middle, closing, suffix = NESTINGS[name]
    limit = rng.choice((8, 64, 200))
    depth = limit + rng.choice((-2, -1, 0, 1, 2, limit))
    if rng.random() < 0.1:
        # The default limit, without the option: 2^18 levels.
        limit, depth = None, (1 << 18) + rng.choice((-1, 1))
        name += "-default"
    source = prefix + opening * depth + middle + closing * depth + suffix
    if rng.random() < 0.3:
        # An unbalanced variant.
        source = prefix + opening * depth + middle + closing * (depth - 1) + suffix
    options = [] if limit is None else [f"--max-nesting-depth={limit}"]
    return source + "\nint main(void) { return 0; }\n", options, name


# ---------------------------------------------------------- driver options
OPTIONS = ("-std=", "-std=c", "-std=c99x", "-std=gnu2z", "-std=c++17", "-std=iso9899:199409",
           "-std=c23 -std=c89", "-O", "-O9", "-Ofast", "-Ox", "-f", "-fno-", "-fbogus",
           "-fexceptions", "-fno-exceptions -fexceptions", "-frounding-math",
           "-fsignaling-nans", "-ffinite-math-only", "-fno-trapping-math", "-fwrapv -ftrapv",
           "-fPIC", "-fpic -fno-pic", "-ftls-model=bogus", "-fmax-errors=0",
           "-ferror-limit=1", "-fmacro-backtrace-limit=-1", "-m", "-m32", "-m64", "-mbogus",
           "-march=nosuch", "-mtune=", "-mno-sse", "-mno-sse2", "-mavx512f", "-mfpmath=387",
           "-mlong-double-64", "-W", "-Wall", "-Werror", "-Wno-", "-Wbogus", "-Werror=bogus",
           "-Wno-error=all", "-pedantic-errors", "-w", "-D", "-DX=", "-D=1", "-DX(", "-U",
           "-I", "-Inosuch", "-include", "-include nosuch.h", "-imacros /dev/null",
           "-x c", "-x bogus", "-x", "--target=bogus", "--target=wasm32-wasip1",
           "--target=x86_64-pc-windows-msvc", "--target=i686-linux-gnu",
           "-funsigned-char", "-fshort-enums", "-fshort-wchar", "-fno-builtin",
           "-ffreestanding", "-fms-extensions", "-fdeclspec", "-fblocks",
           "-fno-asynchronous-unwind-tables", "-funwind-tables", "-g", "-g3", "-gbogus",
           "-fstack-protector-all", "-funsigned-bitfields", "-fsigned-char -funsigned-char",
           "-fno-signed-zeros", "-fhonor-nans", "-ffp-contract=bogus",
           "--max-nesting-depth=0", "--max-nesting-depth=-1", "--max-nesting-depth=x",
           "--interpret-step-limit=x", "--opt=bogus", "--passes=", "--passes=bogus",
           "--passes=fold,,dce", "--opt-bisect-limit=-1", "--llvm-opt=O7", "--backend=bogus",
           "--emit=bogus", "--compiler-identity=bogus", "--compiler-identity=",
           "-fsyntax-only -E", "-E -c", "-S -c", "-o", "-c -o /dev/null -o /dev/null",
           "-fmerge-all-constants", "-fno-common", "-fcommon", "-fvisibility=bogus",
           "-fsanitize=address", "-fsanitize=bogus", "-pthread", "-l", "-L", "-shared",
           "-static -shared", "--", "-", "-fdiagnostics-color=bogus",
           "-fdiagnostics-format=json", "-fno-show-column", "-fdollars-in-identifiers",
           "-fno-dollars-in-identifiers", "-trigraphs", "-fextended-identifiers",
           "-fexec-charset=bogus", "-finput-charset=latin1", "-fwide-exec-charset=UTF-16",
           "-ftabstop=0", "-fhardbool", "-fno-strict-aliasing", "-fstrict-flex-arrays=9")
CL_OPTIONS = ("/std:c11", "/std:c17", "/std:clatest", "/std:bogus", "/O2", "/Od", "/Ox",
              "/W4", "/WX", "/wd", "/wd4996", "/we", "/D", "/DX=1", "/U", "/I", "/c", "/Fo",
              "/Fe", "/Zs", "/E", "/EP", "/P", "/TC", "/TP", "/Tc", "/J", "/Zc:", "/Zc:bogus",
              "/arch:bogus", "/arch:AVX512", "/fp:strict", "/fp:bogus", "/Gz", "/Gr", "/Gv",
              "/MD", "/MT", "/LD", "/link", "/bogus", "/?", "-Xclang", "/clang:-O2",
              "/clang:", "/source-charset:bogus", "/utf-8", "/Brepro", "/experimental:c11atomics")
PERSONALITIES = ("--gcc-mode", "--clang-mode", "--clang-cl-mode", "--tcc-mode")


def driver_options(rng, personality, response_path):
    """A malformed or conflicting option list for `personality`, sometimes
    through a response file written to `response_path`; the second value is
    the response file's text or None."""
    pool = CL_OPTIONS if personality == "--clang-cl-mode" else OPTIONS
    options = []
    for _ in range(rng.randint(1, 4)):
        options.extend(rng.choice(pool).split(" "))
    response = None
    if rng.random() < 0.3:
        response = rng.choice((
            " ".join(options), "\"unterminated", "@" + str(response_path), "'a b", "\\",
            "-std=c11\n@nosuch.rsp", "\0", " ".join(options) + " @" + str(response_path)))
        options = [rng.choice(("@", "@" + str(response_path), "@nosuch.rsp"))]
    return options, response


# ------------------------------------------------------------------- corpus
def collect_corpus(output, gcc_dg=None, generated=300):
    """Write the seed corpus to `output`: the repository's fixtures, the
    benchmark programs, the generated programs of the differential
    generators and, when given, the GCC testsuite's `gcc.dg` sources. Returns
    the file count."""
    output.mkdir(parents=True, exist_ok=True)
    count = 0
    roots = [ROOT / "tests/fixtures", ROOT / "benches/c"]
    for root in roots:
        for path in sorted(root.rglob("*")):
            if path.suffix in (".c", ".h") and path.is_file() and path.stat().st_size < 200_000:
                name = "repo__" + "__".join(path.relative_to(ROOT).parts)
                (output / name).write_bytes(path.read_bytes())
                count += 1
    if gcc_dg:
        for path in sorted(Path(gcc_dg).rglob("*.c")):
            if path.stat().st_size < 200_000:
                name = "gccdg__" + "__".join(path.relative_to(gcc_dg).parts)
                (output / name).write_bytes(path.read_bytes())
                count += 1
    sys.path.insert(0, str(ROOT / "scripts"))
    import gcc_identity_differential as differential
    import tail_call_differential as tail_calls
    import unwind_differential as unwind
    for shapes in ("r1", "r2", "r3"):
        for seed in range(1, generated + 1):
            program = differential.generate(seed, shapes)
            (output / f"gen__{shapes}_{seed}.c").write_text(program.source)
            count += 1
    for seed in range(1, generated // 3 + 1):
        (output / f"gen__tail_{seed}.c").write_text(tail_calls.generate(seed)[0])
        (output / f"gen__unwind_{seed}.c").write_text(unwind.Program(seed).source())
        count += 2
    return count


def corpus_files(corpus):
    return sorted(p for p in Path(corpus).iterdir() if p.is_file())


def builtin_names():
    text = (ROOT / "src/builtins/index.rs").read_text()
    names = sorted(set(re.findall(r'"(__(?:builtin|sync|atomic|c11_atomic|ia32|nvvm)\w*)"', text)))
    return names or ["__builtin_trap"]


# ----------------------------------------------------------------- the seed
class Case:
    """One input: its bytes, the mutations that made it and extra options."""

    def __init__(self, seed, data, mutations, options=(), personality=None, response=None):
        self.seed = seed
        self.data = data
        self.mutations = mutations
        self.options = list(options)
        self.personality = personality
        self.response = response


TOKEN_KINDS = ("delete", "duplicate", "swap", "replace", "insert-keyword", "insert-punctuator",
               "insert-attribute", "insert-pragma", "unbalance")
BYTE_KINDS = ("invalid-utf8", "nul", "long-line", "backslash", "trigraph", "ucn",
              "carriage-return", "bom")
PP_KINDS = ("directive", "macro", "recursive-macro", "self-include", "has-query",
            "pragma-string", "pragma-position", "conditional", "line")


_GROUPS = {}


def pick_base(rng, files):
    """A corpus file: the GCC testsuite's, the repository's and the generated
    programs are drawn half, a third and a sixth of the time, whatever
    their numbers."""
    key = id(files)
    if key not in _GROUPS:
        groups = {}
        for path in files:
            groups.setdefault(path.name.split("__")[0], []).append(path)
        _GROUPS[key] = groups
    groups = _GROUPS[key]
    names = sorted(groups)
    weights = [{"gccdg": 3, "repo": 2, "gen": 1}.get(name, 1) for name in names]
    return rng.choice(groups[rng.choices(names, weights=weights)[0]])


def make_case(seed, files, builtins, response_path="args.rsp"):
    """The input of `seed`, deterministic given the corpus."""
    rng = random.Random(seed)
    family = rng.choices(("token", "byte", "pp", "splice", "truncate", "targeted", "nesting",
                          "driver"), weights=(34, 8, 16, 6, 6, 22, 4, 4))[0]
    if family == "targeted":
        kind = rng.choice(TARGETED)
        source = targeted(rng, kind, builtins)
        mutations = [f"targeted:{kind}"]
        if rng.random() < 0.3:
            extra = rng.choice(TOKEN_KINDS)
            source = mutate_tokens(rng, source, extra)
            mutations.append(f"token:{extra}")
        return Case(seed, source.encode(), mutations)
    if family == "nesting":
        source, options, name = nesting(rng)
        return Case(seed, source.encode(), [f"nesting:{name}"], options)
    base_path = pick_base(rng, files)
    data = base_path.read_bytes()
    mutations = [f"base:{base_path.name}"]
    if family == "driver":
        personality = rng.choice(PERSONALITIES)
        options, response = driver_options(rng, personality, response_path)
        return Case(seed, data, mutations + [f"driver:{personality}"], options, personality,
                    response)
    if family == "byte":
        for _ in range(rng.choice((1, 1, 2))):
            kind = rng.choice(BYTE_KINDS)
            data = mutate_bytes(rng, data, kind)
            mutations.append(f"byte:{kind}")
        return Case(seed, data, mutations)
    source = data.decode("utf-8", "replace")
    if family == "splice":
        other = pick_base(rng, files)
        source = splice(rng, source, other.read_bytes().decode("utf-8", "replace"))
        mutations.append(f"splice:{other.name}")
    elif family == "truncate":
        source = truncate(rng, source)
        mutations.append("truncate")
    else:
        for _ in range(rng.choice((1, 1, 2, 3))):
            if family == "pp":
                kind = rng.choice(PP_KINDS)
                source = mutate_preprocessor(rng, source, kind)
                mutations.append(f"pp:{kind}")
            else:
                kind = rng.choice(TOKEN_KINDS)
                source = mutate_tokens(rng, source, kind)
                mutations.append(f"token:{kind}")
    return Case(seed, source.encode("utf-8", "surrogateescape"), mutations)


# ------------------------------------------------------------------ running
class Outcome:
    def __init__(self, status, stderr, seconds, rss_kb, timed_out):
        self.status = status
        self.stderr = stderr
        self.seconds = seconds
        self.rss_kb = rss_kb
        self.timed_out = timed_out


PAGE_KB = os.sysconf("SC_PAGE_SIZE") // 1024 if hasattr(os, "sysconf") else 4


def resident_kb(pid):
    """The resident size of process `pid` in KiB, or 0 once it is gone."""
    try:
        with open(f"/proc/{pid}/statm") as statm:
            return int(statm.read().split()[1]) * PAGE_KB
    except (OSError, IndexError, ValueError):
        return 0


# The process groups of the compilers running now, which a signal that ends
# the sweep kills, and whether it is ending, after which no run starts.
LIVE = set()
LIVE_LOCK = threading.Lock()
STOPPING = threading.Event()


class Stopping(Exception):
    """A run asked for after a signal began to end the sweep."""


class BoundedCapture:
    """The first and last `limit / 2` bytes of a stream, read to its end on a
    thread of its own: a run that writes a million diagnostics neither
    fills the disk nor the sweep's memory, and a panic at the end of them is
    still seen."""

    def __init__(self, stream, limit):
        self.half = limit // 2
        self.head = bytearray()
        self.tail = bytearray()
        self.elided = 0
        self.thread = threading.Thread(target=self.read, args=(stream,), daemon=True)
        self.thread.start()

    def read(self, stream):
        with stream:
            while chunk := stream.read(65536):
                room = self.half - len(self.head)
                self.head += chunk[:room]
                self.tail += chunk[room:] if room > 0 else chunk
                if len(self.tail) > self.half:
                    self.elided += len(self.tail) - self.half
                    del self.tail[:len(self.tail) - self.half]

    def text(self):
        self.thread.join()
        middle = f"\n[{self.elided} bytes not kept]\n".encode() if self.elided else b""
        return (bytes(self.head) + middle + bytes(self.tail)).decode("utf-8", "replace")


def execute(command, timeout, cwd, rss_cap_kb=None, stderr_limit=1 << 20):
    """Run `command` with its output discarded and its error stream kept
    (its first and last `stderr_limit / 2` bytes). A watchdog kills it after
    `timeout` seconds or once its resident size passes `rss_cap_kb`: bcc
    reserves its arenas and stack as address space, so no rlimit can bound
    it. The peak resident size comes from wait4."""
    with LIVE_LOCK:
        if STOPPING.is_set():
            raise Stopping
        start = time.monotonic()
        process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.PIPE, cwd=cwd, start_new_session=True,
                                   env=dict(os.environ, RUST_BACKTRACE="1"))
        LIVE.add(process.pid)
    capture = BoundedCapture(process.stderr, stderr_limit)
    try:
        timed_out = threading.Event()
        over_memory = threading.Event()
        finished = threading.Event()

        def watch():
            deadline = start + timeout
            while not finished.wait(0.025):
                if time.monotonic() > deadline:
                    timed_out.set()
                elif rss_cap_kb and resident_kb(process.pid) > rss_cap_kb:
                    over_memory.set()
                else:
                    continue
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                return

        watchdog = threading.Thread(target=watch, daemon=True)
        watchdog.start()
        try:
            _, status, usage = os.wait4(process.pid, 0)
        finally:
            finished.set()
            watchdog.join()
        process.returncode = os.waitstatus_to_exitcode(status)
        seconds = time.monotonic() - start
        stderr = capture.text()
    finally:
        with LIVE_LOCK:
            LIVE.discard(process.pid)
    rss_kb = usage.ru_maxrss
    if over_memory.is_set():
        rss_kb = max(rss_kb, rss_cap_kb + 1)
    return Outcome(process.returncode, stderr, seconds, rss_kb, timed_out.is_set())


class WorkDirectory:
    """The directory every run of a command writes under, each in a fresh
    `case-*` directory. Entering it removes the `case-*` directories a
    SIGKILLed sweep left; leaving it, also through SIGINT, SIGTERM or SIGHUP,
    kills the compilers still running and removes them and the directory
    (unless something else was put in it)."""

    SIGNALS = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)

    def __init__(self, path):
        self.path = Path(path).resolve()
        self.previous = {}

    def __enter__(self):
        self.path.mkdir(parents=True, exist_ok=True)
        self.remove_cases()
        if threading.current_thread() is threading.main_thread():
            self.previous = {s: signal.signal(s, self.stop) for s in self.SIGNALS}
        return self

    def __exit__(self, *exc):
        STOPPING.set()
        kill_live()
        for number, handler in self.previous.items():
            signal.signal(number, handler)
        self.remove_cases()
        try:
            self.path.rmdir()
        except OSError:
            pass
        STOPPING.clear()
        return False

    @staticmethod
    def stop(number, _frame):
        STOPPING.set()
        kill_live()
        raise SystemExit(128 + number)

    def case(self):
        """A fresh directory for one input's runs, removed with its files."""
        return tempfile.TemporaryDirectory(prefix="case-", dir=self.path)

    def remove_cases(self):
        for entry in self.path.iterdir():
            if entry.name.startswith("case-") and entry.is_dir() and not entry.is_symlink():
                shutil.rmtree(entry, ignore_errors=True)


def kill_live():
    """Kills the process group of every compiler running now."""
    with LIVE_LOCK:
        for pid in LIVE:
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass


BCC_FRAME = re.compile(r"^\s*\d+: (\S*bcc_rust::\S*)$", re.MULTILINE)
PANIC_AT = re.compile(r"panicked at ([^\n]*?):(\d+):\d+:?\n?([^\n]*)")


def finding_kind(outcome, rss_cap_kb):
    """The kind of finding `outcome` is, or None."""
    if outcome.timed_out:
        return "timeout"
    if outcome.rss_kb > rss_cap_kb:
        return "memory"
    if isinstance(outcome.status, int) and outcome.status < 0:
        return "signal"
    for marker in CRASH_MARKERS:
        if marker in outcome.stderr:
            return "panic" if marker == "panicked at" else "crash"
    return None


def finding_key(kind, outcome, mode):
    """What deduplicates findings: the panic location, the first internal
    error line without its numbers, or the kind and mode."""
    match = PANIC_AT.search(outcome.stderr)
    if match:
        if match.group(1).startswith("/rustc/"):
            # A panic inside the standard library: the first frame of bcc's
            # own in the backtrace says where.
            frame = BCC_FRAME.search(outcome.stderr, match.end())
            where = (re.sub(r"[<>]|::\{closure#\d+\}", "", frame.group(1)) if frame
                     else match.group(1).split("/library/")[-1])
            return f"panic {where}: {match.group(3).strip()[:80]}"
        return f"panic {match.group(1)}:{match.group(2)}"
    for line in outcome.stderr.splitlines():
        if any(marker in line for marker in CRASH_MARKERS):
            line = re.sub(r"^[^:]*:\d+:\d+: ", "", line)
            return f"{kind} " + re.sub(r"\d+", "N", line.strip())[:160]
    if kind == "signal":
        return f"signal {-outcome.status} {mode}"
    return f"{kind} {mode}"


HEADLINE = re.compile(r"^(?:(?P<file>[^\s:][^:]*):(?P<line>\d+):(?P<col>\d+): )?"
                      r"(?P<sev>fatal error|error|warning|note)(?:\[[^\]]*\])?: (?P<text>.*)$")
ARROW = re.compile(r"^\s*--> (?P<file>.*?):(?P<line>\d+):(?P<col>\d+)$")


def diagnostics(stderr):
    """(severity, text, file, line, column) for each diagnostic of `stderr`, in
    either of bcc's formats: `file:line:col: error: text` (the GCC and Clang
    personalities) or `error: text` with a ` --> file:line:col` line below
    (bcc's own); file, line and column are None for a diagnostic without a
    place."""
    lines = stderr.splitlines()
    found = []
    for i, line in enumerate(lines):
        match = HEADLINE.match(line)
        if not match:
            continue
        file, number, column = match.group("file"), match.group("line"), match.group("col")
        if file is None and i + 1 < len(lines):
            arrow = ARROW.match(lines[i + 1])
            if arrow:
                file, number, column = arrow.group("file"), arrow.group("line"), arrow.group("col")
        found.append((match.group("sev"), match.group("text"), file,
                      None if number is None else int(number),
                      None if column is None else int(column)))
    return found


def diagnostic_quality(stderr, input_name, input_lines):
    """Problems with the diagnostics of a rejected input: errors without a
    location or with one past its end, identical diagnostics printed twice,
    cascades. `input_lines` is None for an input whose `#line` directives
    renumber it, where no line is past its end."""
    problems = []
    seen = Counter()
    errors = 0
    for severity, text, file, line, column in diagnostics(stderr):
        if severity == "note":
            continue
        seen[(severity, text, file, line, column)] += 1
        if "error" not in severity:
            continue
        errors += 1
        if file is None:
            if "too many errors" not in text:
                problems.append(("no-location", text[:200]))
        elif file == input_name and input_lines is not None and line > input_lines + 1:
            problems.append(("outside-input", f"{file}:{line}: {text[:200]}"))
    for (severity, text, file, line, column), count in seen.items():
        if count > 1:
            problems.append(("duplicate",
                             f"{count}x {file}:{line}:{column}: {severity}: {text[:160]}"))
    if errors > 50:
        problems.append(("cascade", f"{errors} errors"))
    return problems


class Runner:
    def __init__(self, bcc, output, work, files, builtins, timeout=10, rss_cap_mb=600,
                 identities=IDENTITIES, quality_every=20):
        self.bcc = bcc
        self.output = output
        self.work = work
        self.files = files
        self.builtins = builtins
        self.timeout = timeout
        self.rss_cap_kb = rss_cap_mb * 1024
        self.identities = identities
        self.quality_every = quality_every

    def command(self, case, mode, identity, standard, workdir):
        out = str(Path(workdir) / "out")
        if case.personality:
            command = [self.bcc, case.personality] + case.options + ["input.c"]
            if mode != "sema":
                command += [o.replace("{out}", out) for o in MODES[mode]]
            return command
        command = [self.bcc, "input.c", f"-std={standard}"]
        if identity == "gcc":
            command.append("--compiler-identity=gcc")
        command += case.options
        command += [o.replace("{out}", out) for o in MODES[mode]]
        return command

    def modes_of(self, case, accepted):
        if case.personality:
            return ("sema", "E")
        modes = list(FRONT_MODES)
        if case.seed % 4 == 0:
            modes.append("syntax")
        if accepted:
            modes += BACK_MODES
        return modes

    def one(self, seed):
        case = make_case(seed, self.files, self.builtins)
        record = {"seed": seed, "mutations": case.mutations, "runs": Counter(),
                  "findings": [], "quality": [], "accepted": []}
        rng = random.Random(seed * 7919 + 1)
        standard = rng.choice(STANDARDS)
        with self.work.case() as workdir:
            (Path(workdir) / "input.c").write_bytes(case.data)
            if case.response is not None:
                (Path(workdir) / "args.rsp").write_text(case.response)
            identities = ("clang",) if case.personality else self.identities
            for identity in identities:
                sema = self.run_mode(case, "sema", identity, standard, workdir, record)
                accepted = sema.status == 0
                if accepted:
                    record["accepted"].append(identity)
                if sema.timed_out or sema.rss_kb > self.rss_cap_kb:
                    continue  # the other modes would only repeat it
                for mode in self.modes_of(case, accepted):
                    if mode != "sema":
                        self.run_mode(case, mode, identity, standard, workdir, record)
                if (sema.status != 0 and not case.personality
                        and seed % self.quality_every == 0):
                    renumbered = re.search(rb"(?m)^[ \t]*#[ \t]*(line\b|[0-9])", case.data)
                    lines = None if renumbered else case.data.count(b"\n") + 1
                    for problem in diagnostic_quality(sema.stderr, "input.c", lines):
                        record["quality"].append({"identity": identity, "problem": problem[0],
                                                  "line": problem[1]})
        if record["findings"]:
            path = self.output / "findings" / f"{seed}.c"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(case.data)
            if case.response is not None:
                (self.output / "findings" / f"{seed}.rsp").write_text(case.response)
        record["standard"] = standard
        return record

    def run_mode(self, case, mode, identity, standard, workdir, record):
        command = self.command(case, mode, identity, standard, workdir)
        outcome = execute(command, self.timeout, workdir, self.rss_cap_kb)
        record["runs"][f"{mode} {identity}"] += 1
        kind = finding_kind(outcome, self.rss_cap_kb)
        if kind:
            record["findings"].append({
                "mode": mode, "identity": identity, "kind": kind,
                "key": finding_key(kind, outcome, mode),
                "args": command[2:] if not case.personality else command[1:],
                "status": outcome.status, "seconds": round(outcome.seconds, 2),
                "rss_mb": outcome.rss_kb // 1024, "stderr": outcome.stderr[-1500:]})
        return outcome


# ----------------------------------------------------------------- reducer
def ddmin(items, interesting):
    """A 1-minimal subsequence of `items` for which `interesting` holds
    (Zeller's delta debugging, complements first)."""
    n = 2
    while len(items) >= 2:
        chunk = max(1, len(items) // n)
        subsets = [items[i:i + chunk] for i in range(0, len(items), chunk)]
        reduced = False
        for i in range(len(subsets)):
            complement = [x for j, s in enumerate(subsets) if j != i for x in s]
            if interesting(complement):
                items, n, reduced = complement, max(n - 1, 2), True
                break
        if not reduced:
            for subset in subsets:
                if interesting(subset):
                    items, n, reduced = subset, 2, True
                    break
        if not reduced:
            if n >= len(items):
                break
            n = min(len(items), 2 * n)
    return items


def reduce_input(data, interesting):
    """`data` (bytes) reduced by lines, then tokens, then bytes."""
    lines = data.split(b"\n")
    lines = ddmin(lines, lambda ls: interesting(b"\n".join(ls)))
    data = b"\n".join(lines)
    tokens = [text.encode("utf-8", "surrogateescape")
              for _, text in lex(data.decode("utf-8", "surrogateescape"))]
    tokens = ddmin(tokens, lambda ts: interesting(b"".join(ts)))
    data = b"".join(tokens)
    if len(data) < 2000:
        chars = [bytes([b]) for b in data]
        data = b"".join(ddmin(chars, lambda cs: interesting(b"".join(cs))))
    return data


def reducer_predicate(bcc, args, key, timeout, rss_cap_kb, work):
    def interesting(data):
        with work.case() as workdir:
            (Path(workdir) / "input.c").write_bytes(data)
            command = [bcc] + [a if a != "{input}" else "input.c" for a in args]
            outcome = execute(command, timeout, workdir, rss_cap_kb)
            kind = finding_kind(outcome, rss_cap_kb)
            return kind is not None and finding_key(kind, outcome, "reduce").split(" ")[0] == \
                key.split(" ")[0] and (key.startswith(("timeout", "memory", "signal")) or
                                       finding_key(kind, outcome, "reduce") == key)
    return interesting


# --------------------------------------------------------------------- main
def summarize(output, counts, keys):
    (output / "counts.json").write_text(json.dumps(counts, indent=1, sort_keys=True) + "\n")
    (output / "keys.json").write_text(json.dumps(keys, indent=1, sort_keys=True) + "\n")


def command_run(args):
    output = Path(args.output)
    output.mkdir(parents=True, exist_ok=True)
    files = corpus_files(args.corpus)
    counts, keys = Counter(), {}
    seeds = range(args.seed, args.seed + args.count)
    with WorkDirectory(output / "work") as work, open(output / "results.jsonl", "a") as log, \
            ThreadPoolExecutor(args.jobs) as pool:
        runner = Runner(os.path.abspath(args.bcc), output, work, files, builtin_names(),
                        args.timeout, args.rss_cap_mb)
        for record in pool.map(runner.one, seeds):
            counts["inputs"] += 1
            counts.update(f"runs {k}" for k in record["runs"].elements())
            counts.update(f"family {m.split(':')[0]}" for m in record["mutations"][-1:])
            for identity in record["accepted"]:
                counts[f"accepted {identity}"] += 1
            for problem in record["quality"]:
                counts[f"quality {problem['problem']}"] += 1
            for finding in record["findings"]:
                counts[f"finding {finding['kind']}"] += 1
                if finding["key"] not in keys:
                    keys[finding["key"]] = record["seed"]
                    print(f"seed {record['seed']}: NEW {finding['key']} "
                          f"({finding['mode']} {finding['identity']})", flush=True)
            if record["findings"] or record["quality"]:
                record["runs"] = dict(record["runs"])
                log.write(json.dumps(record) + "\n")
                log.flush()
            if counts["inputs"] % 500 == 0:
                print(f"progress {counts['inputs']} through seed {record['seed']}", flush=True)
                summarize(output, counts, keys)
    summarize(output, counts, keys)
    for key in sorted(counts):
        print(f"{key}: {counts[key]}")
    return 0


def command_as_is(args):
    """Every file as it is, under both identities: the semantic run, `-E`,
    and the back-end modes for the files bcc accepts."""
    output = Path(args.output)
    output.mkdir(parents=True, exist_ok=True)
    work = WorkDirectory(output / "work")
    runner = Runner(os.path.abspath(args.bcc), output, work, [], [], args.timeout,
                    args.rss_cap_mb)
    names = list(args.files)
    if args.list:
        names += Path(args.list).read_text().split()
    files = sorted(Path(f) for f in names)
    counts, keys = Counter(), {}

    def one(path):
        case = Case(0, path.read_bytes(), [f"as-is:{path.name}"])
        record = {"file": str(path), "runs": Counter(), "findings": [], "accepted": []}
        with work.case() as workdir:
            (Path(workdir) / "input.c").write_bytes(case.data)
            for identity in IDENTITIES:
                standard = "gnu17"
                sema = runner.run_mode(case, "sema", identity, standard, workdir, record)
                runner.run_mode(case, "E", identity, standard, workdir, record)
                if sema.status == 0:
                    record["accepted"].append(identity)
                    for mode in args.back_modes.split(","):
                        if mode:
                            runner.run_mode(case, mode, identity, standard, workdir, record)
        return record

    with work, open(output / "results.jsonl", "a") as log, ThreadPoolExecutor(args.jobs) as pool:
        for record in pool.map(one, files):
            counts["inputs"] += 1
            counts.update(f"runs {k}" for k in record["runs"].elements())
            for identity in record["accepted"]:
                counts[f"accepted {identity}"] += 1
            for finding in record["findings"]:
                counts[f"finding {finding['kind']}"] += 1
                if finding["key"] not in keys:
                    keys[finding["key"]] = record["file"]
                    print(f"{record['file']}: NEW {finding['key']} "
                          f"({finding['mode']} {finding['identity']})", flush=True)
            if record["findings"]:
                record["runs"] = dict(record["runs"])
                log.write(json.dumps(record) + "\n")
                log.flush()
            if counts["inputs"] % 500 == 0:
                print(f"progress {counts['inputs']}", flush=True)
                summarize(output, counts, keys)
    summarize(output, counts, keys)
    for key in sorted(counts):
        print(f"{key}: {counts[key]}")
    return 0


def command_reduce(args):
    data = Path(args.input).read_bytes()
    with WorkDirectory(args.work) as work:
        interesting = reducer_predicate(os.path.abspath(args.bcc), args.args, args.key,
                                        args.timeout, args.rss_cap_mb * 1024, work)
        if not interesting(data):
            print("the input does not reproduce the key", file=sys.stderr)
            return 1
        reduced = reduce_input(data, interesting)
    sys.stdout.buffer.write(reduced)
    return 0


def command_print(args):
    case = make_case(args.seed, corpus_files(args.corpus), builtin_names())
    sys.stdout.buffer.write(case.data)
    print(f"\n/* mutations: {' '.join(case.mutations)}; options: {' '.join(case.options)}; "
          f"personality: {case.personality}; response: {case.response!r} */")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    corpus = sub.add_parser("corpus", help="write the seed corpus")
    corpus.add_argument("--output", required=True)
    corpus.add_argument("--gcc-dg", help="the GCC testsuite's gcc.dg directory")
    corpus.add_argument("--generated", type=int, default=300,
                        help="programs per differential shape set")
    run = sub.add_parser("run", help="run mutated inputs")
    as_is = sub.add_parser("as-is", help="run files unchanged")
    for p in (run, as_is):
        p.add_argument("--bcc", required=True)
        p.add_argument("--output", required=True)
        p.add_argument("--jobs", type=int, default=2)
        p.add_argument("--timeout", type=float, default=10)
        p.add_argument("--rss-cap-mb", type=int, default=600)
    run.add_argument("--corpus", required=True)
    run.add_argument("--seed", type=int, default=1)
    run.add_argument("--count", type=int, default=1000)
    as_is.add_argument("--back-modes", default="ir-opt,native-asm,interp")
    as_is.add_argument("--list", help="a file naming one input per line")
    as_is.add_argument("files", nargs="*")
    reduce = sub.add_parser("reduce", help="minimise an input that reproduces a finding key")
    reduce.add_argument("--bcc", required=True)
    reduce.add_argument("--input", required=True)
    reduce.add_argument("--key", required=True)
    reduce.add_argument("--work", required=True,
                        help="the directory the runs write their inputs under")
    reduce.add_argument("--timeout", type=float, default=20)
    reduce.add_argument("--rss-cap-mb", type=int, default=600)
    reduce.add_argument("args", nargs=argparse.REMAINDER,
                        help="after --: bcc's arguments, with input.c as the input")
    show = sub.add_parser("print", help="print the input of a seed")
    show.add_argument("--corpus", required=True)
    show.add_argument("--seed", type=int, required=True)
    args = parser.parse_args()
    if args.command == "corpus":
        print(collect_corpus(Path(args.output), args.gcc_dg, args.generated))
        return 0
    if args.command == "reduce":
        args.args = [a for a in args.args if a != "--"]
        return command_reduce(args)
    return {"run": command_run, "as-is": command_as_is, "print": command_print}[args.command](args)


if __name__ == "__main__":
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    sys.exit(main())
