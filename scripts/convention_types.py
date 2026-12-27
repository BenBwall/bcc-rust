"""Measure what a calling convention does to C's function types in Clang 23
and GCC 14: for each convention, in each spelling, on each bcc target, in
each place a function type is compared, written or printed, the reference
compiler's verdict at `-fsyntax-only` and its diagnostics.

Each context below is a small translation unit in which `{S}` stands for
the convention written among a declaration's specifiers (`int
__attribute__((vectorcall)) f(int)`, or a keyword `__vectorcall`), `{P}`
for one written inside the parentheses of a pointer declarator before the
`*` (`int (__attribute__((vectorcall)) *p)(int)`), and `{L}` for one written
before a whole declaration, where the standard spellings (`[[gnu::name]]`,
`[[clang::name]]`) go. A spelling that has no form for a place leaves the
context out for it: the standard spellings have none inside a declarator.
The conventions and their spellings are those of
`scripts/calling_convention_effects.py`, which measures what each applies to
code, and the convention keywords bcc knows.

Clang 23 is run for each bcc target and GCC 14's `cc1` for x86-64 Linux, the
one target it builds for here (its verdicts hold for glibc and musl alike),
with `-std=gnu17` (which keeps unprototyped declarations), no caret lines,
and nothing else but `-fms-extensions` for Clang's cases of the Microsoft
keywords: bcc reads those with Microsoft's extensions only (Clang in every
mode), and its keyword cases run with them too. `tests/fixtures/semantic/convention-types.list` records,
per case, the exit status and each diagnostic as the compiler printed it
(the file named `t.c`, GCC's quotes made ASCII);
`tests/integration/convention_types.rs` compiles every case with bcc under
the matching identity and target and requires the same verdict, and the
same diagnostics but for the general wording gaps it lists.

`--write` rewrites the fixture; `--check` compares it, `--only clang` or
`--only gcc` one compiler's cases, where CI has that compiler
(`--require-clang` fails rather than skips without the pinned Clang).
GCC's `cc1` is given with `--cc1`, or found from a driver with `--gcc`.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
CLANG = ROOT / "target" / "llvm" / "bin" / ("clang.exe" if sys.platform == "win32" else "clang")
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "convention-types.list"
TABLE = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog" / "conventions.rs"
START, END = "    // convention-types:start\n", "    // convention-types:end\n"
TARGETS = (
    "x86_64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "x86_64-w64-windows-gnu",
    "x86_64-pc-windows-msvc",
    "wasm32-unknown-unknown",
    "wasm32-wasip1",
)
# The table's bits and spellings, as `conventions.rs` names them.
BITS = dict(zip(TARGETS, ("LINUX_GNU", "LINUX_MUSL", "WINDOWS_GNU", "WINDOWS_MSVC", "WASM32", "WASI")))
TABLE_SPELLINGS = {"gnu": "GNU", "gnu-scope": "GNU_SCOPE", "clang-scope": "CLANG_SCOPE", "keyword": "KEYWORD"}
# Clang's keyword cases are measured, and bcc's run, with these.
MS_FLAGS = ["-fms-extensions"]
# Each target's name in the fixture.
SHORT = dict(zip(TARGETS, ("linux", "musl", "mingw", "msvc", "wasm32", "wasi")))
# GCC 14 builds for x86-64 Linux; its verdicts are recorded under this
# target and hold for musl too.
GCC_TARGET = "x86_64-unknown-linux-gnu"
# As `scripts/calling_convention_effects.py` writes them.
CONVENTIONS = (
    ("cdecl", "cdecl"), ("stdcall", "stdcall"), ("fastcall", "fastcall"), ("thiscall", "thiscall"),
    ("vectorcall", "vectorcall"), ("pascal", "pascal"), ("regparm", "regparm(2)"), ("ms_abi", "ms_abi"),
    ("sysv_abi", "sysv_abi"), ("regcall", "regcall"), ("preserve_most", "preserve_most"),
    ("preserve_all", "preserve_all"), ("preserve_none", "preserve_none"), ("swiftcall", "swiftcall"),
    ("swiftasynccall", "swiftasynccall"), ("intel_ocl_bicc", "intel_ocl_bicc"), ("pcs", 'pcs("aapcs")'),
    ("aarch64_vector_pcs", "aarch64_vector_pcs"), ("aarch64_sve_pcs", "aarch64_sve_pcs"),
    ("riscv_vector_cc", "riscv_vector_cc"), ("riscv_vls_cc", "riscv_vls_cc"), ("m68k_rtd", "m68k_rtd"),
    ("device_kernel", "device_kernel"), ("no_callee_saved_registers", "no_callee_saved_registers"),
    # Not a convention, but part of the function type in Clang (its
    # `FunctionType::ExtInfo`), compared as one.
    ("no_caller_saved_registers", "no_caller_saved_registers"),
)
# The convention keywords bcc knows, by convention.
KEYWORDS = {"cdecl": "__cdecl", "stdcall": "__stdcall", "fastcall": "__fastcall",
            "thiscall": "__thiscall", "vectorcall": "__vectorcall", "pascal": "__pascal",
            "regcall": "__regcall"}


def spellings(name, written):
    """Each spelling of the convention: its name, and its forms before a
    declaration (`L`), among the specifiers (`S`) and in a pointer
    declarator (`P`), and as a standard list after a type specifier (`T`),
    which appertains to that specifier's type, None where it has none."""
    gnu = "__attribute__((%s)) " % written
    yield "gnu", {"L": "", "S": gnu, "P": gnu, "T": None}
    yield "gnu-scope", {"L": "[[gnu::%s]] " % written, "S": "", "P": None, "T": "[[gnu::%s]] " % written}
    yield "clang-scope", {"L": "[[clang::%s]] " % written, "S": "", "P": None,
                          "T": "[[clang::%s]] " % written}
    if name in KEYWORDS:
        keyword = KEYWORDS[name] + " "
        yield "keyword", {"L": "", "S": keyword, "P": keyword, "T": None}


# Each context: its name and its unit. `{S}`, `{P}` and `{L}` are filled as
# above; a context that writes a convention only through `{P}` is left out
# for a spelling without that form.
CONTEXTS = (
    # Initialization, assignment and argument passing (C99 §6.5.16.1p1).
    ("init-from", "{L}int {S}conv(int);\nint (*p)(int) = conv;\n"),
    ("init-to", "int plain(int);\nint ({P}*p)(int) = plain;\n"),
    ("init-same", "{L}int {S}conv(int);\nint ({P}*p)(int) = conv;\n"),
    ("assign", "{L}int {S}conv(int);\nint (*p)(int);\nvoid u(void) { p = conv; }\n"),
    ("argument", "{L}int {S}conv(int);\nvoid take(int (*)(int));\nvoid u(void) { take(conv); }\n"),
    ("deeper", "{L}typedef int {S}cfn(int);\ncfn **cpp;\nint (**pp)(int);\nvoid u(void) { pp = cpp; }\n"),
    ("void-pointer", "{L}int {S}conv(int);\nvoid *vp = conv;\n"),
    # Redeclaration (C99 §6.2.7p2, §6.7p4).
    ("redecl-plain-conv", "int f(int);\n{L}int {S}f(int);\n"),
    ("redecl-conv-plain", "{L}int {S}g(int);\nint g(int);\nint g(int a) { return a; }\n"),
    ("redecl-same", "{L}int {S}h(int);\n{L}int {S}h(int);\n"),
    ("redecl-regcall", "{L}int {S}h(int);\nint __attribute__((regcall)) h(int);\n"),
    ("redecl-ms-abi", "int __attribute__((ms_abi)) h(int);\n{L}int {S}h(int);\n"),
    ("redecl-definition", "int k(int a) { return a; }\n{L}int {S}k(int);\n"),
    ("redecl-object", "extern int (*fp)(int);\nextern int ({P}*fp)(int);\n"),
    # The conditional operator and equality (C99 §6.5.15p3,6, §6.5.9p2).
    ("conditional", "{L}int {S}conv(int);\nint plain(int);\n"
     "int c(int x) { return (x ? conv : plain)(x); }\n"),
    ("equality", "{L}int {S}conv(int);\nint plain(int);\nint e(void) { return conv == plain; }\n"),
    # Selection and compatibility.
    ("generic", "{L}int {S}conv(int);\n"
     "typedef char same[(_Generic(conv, int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("generic-duplicate", "{L}typedef int {S}cfn(int);\n"
     "int x = _Generic(0, cfn *: 1, int (*)(int): 2, default: 3);\n"),
    ("generic-association", "int plain(int);\n"
     "typedef char same[(_Generic(plain, int ({P}*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("types-compatible", "{L}int {S}conv(int);\n"
     "typedef char same[(__builtin_types_compatible_p(__typeof__(conv), int (int))) ? 1 : -1];\n"),
    ("typeof", "{L}int {S}conv(int);\n__typeof__(conv) *p;\nint plain(int);\n"
     "void u(void) { p = plain; }\n"),
    ("typedef", "{L}typedef int {S}cfn(int);\nint plain(int);\ncfn *p = plain;\n"),
    # Casts (C99 §6.3.2.3p8) and the other type names.
    ("cast-designator", "int plain(int);\n{L}typedef int {S}cfn(int);\ncfn *d = (cfn *)plain;\n"),
    ("cast-address", "int plain(int);\n{L}typedef int {S}cfn(int);\ncfn *d = (cfn *)&plain;\n"),
    ("cast-pointer", "int (*pp)(int);\n{L}typedef int {S}cfn(int);\n"
     "void u(void) { cfn *d = (cfn *)pp; (void)d; }\n"),
    ("cast-away", "{L}int {S}conv(int);\nint (*e)(int) = (int (*)(int))conv;\n"),
    ("cast-type-name", "int plain(int);\nvoid *q = (void *)(int ({P}*)(int))plain;\n"),
    ("sizeof-type-name", "int s = sizeof(int ({P}*)(int));\n"),
    ("compound-literal", "int plain(int);\nint (*p)(int);\nvoid u(void) { p = (int ({P}*)(int)){ plain }; }\n"),
    # `musttail`, a Clang attribute.
    ("musttail-to-plain", "int plain(int);\n{L}int {S}t(int a) { [[clang::musttail]] return plain(a); }\n"),
    ("musttail-from-plain", "{L}int {S}conv(int);\nint t(int a) { [[clang::musttail]] return conv(a); }\n"),
    ("musttail-same", "{L}int {S}conv(int);\n{L}int {S}t(int a) { [[clang::musttail]] return conv(a); }\n"),
    ("musttail-pointer", "{L}int {S}(*cp)(int);\nint t(int a) { [[clang::musttail]] return cp(a); }\n"),
    # Variadic, unprototyped and old-style functions.
    ("variadic", "{L}int {S}v(int, ...);\n"),
    ("unprototyped", "{L}int {S}k();\n"),
    ("old-style", "{L}int {S}k(a) int a; { return a; }\n"),
    ("definition", "{L}int {S}f(int a) { return a; }\n"),
    # Placement: the function nearest the declared name.
    ("returns-pointer", "{L}int {S}(*f(void))(int);\n"
     "typedef char same[(_Generic(f(), int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("pointer-returned", "int ({P}*g(void))(int);\n"
     "typedef char same[(_Generic(g(), int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("after-declarator", "int (*h(void))(int) {A};\n"
     "typedef char same[(_Generic(h, int (*(*)(void))(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    # Which function type a convention among the specifiers lands on, when
    # the declared type is or returns a typedef'd or deeper function
    # pointer: the declared function (`-own`) or what it returns (`-ret`),
    # each probed alone.
    ("returns-pointer-own", "{L}int {S}(*f(void))(int);\n"
     "typedef char same[(_Generic(f, __typeof__(f()) (*)(void): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("returns-pointer-pointer-own", "{L}int {S}(**f(void))(int);\n"
     "typedef char same[(_Generic(f, __typeof__(f()) (*)(void): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("returns-pointer-pointer-ret", "{L}int {S}(**f(void))(int);\n"
     "typedef char same[(_Generic(*f(), int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("typedef-return-own", "typedef int (*handler)(int);\n{L}handler {S}sig(int);\n"
     "typedef char same[(_Generic(sig, __typeof__(sig(1)) (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("typedef-return-ret", "typedef int (*handler)(int);\n{L}handler {S}sig(int);\n"
     "typedef char same[(_Generic(sig(1), int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("typedef-function-return-own", "typedef int hfn(int);\n{L}hfn {S}*sig(int);\n"
     "typedef char same[(_Generic(sig, __typeof__(sig(1)) (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("typedef-function-return-ret", "typedef int hfn(int);\n{L}hfn {S}*sig(int);\n"
     "typedef char same[(_Generic(sig(1), int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("typedef-object", "typedef int (*handler)(int);\n{L}handler {S}hp;\n"
     "typedef char same[(_Generic(hp, int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("pointer-pointer", "{L}int {S}(**pp)(int);\n"
     "typedef char same[(_Generic(*pp, int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("pointer-array", "{L}int {S}(*arr[2])(int);\n"
     "typedef char same[(_Generic(arr[0], int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("declarator-list-own", "{L}int {S}a(int), (*b)(int), c;\n"
     "typedef char same[(_Generic(a, int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("declarator-list-pointer", "{L}int {S}a(int), (*b)(int), c;\n"
     "typedef char same[(_Generic(b, int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    # A convention after a declarator's `*`.
    ("after-star", "int plain(int);\nint (*{P}p)(int) = plain;\n"),
    ("after-star-returned-own", "int (*{P}g(void))(int);\n"
     "typedef char same[(_Generic(g, __typeof__(g()) (*)(void): 1, default: 2) == 1) ? 1 : -1];\n"),
    ("after-star-returned-ret", "int (*{P}g(void))(int);\n"
     "typedef char same[(_Generic(g(), int (*)(int): 1, default: 2) == 1) ? 1 : -1];\n"),
    # A standard list after a type specifier, which appertains to that
    # specifier's type (C23 §6.7.1p9): the function a declarator derives
    # from it stays plain; a typedef'd function or function pointer takes it.
    ("after-int", "int {T}f(int);\nint (*p)(int) = f;\n"),
    ("after-int-typedef", "typedef int {T}fn(int);\nint plain(int);\nfn *q = plain;\n"),
    ("after-int-pointer", "int {T}*f(int);\nint *(*p)(int) = f;\n"),
    ("after-qualified-int", "int const {T}f(int);\nint (*p)(int) = f;\n"),
    ("after-struct", "struct s { int a; };\nstruct s {T}*f(int);\nstruct s *(*p)(int) = f;\n"),
    ("after-int-objects", "int {T}a, b;\n"),
    ("after-typedef-function", "typedef int F(int);\nF {T}g;\nint (*p)(int) = g;\n"),
    ("after-typedef-pointer", "typedef int (*FP)(int);\nFP {T}x;\nint plain(int);\n"
     "void u(void) { x = plain; }\n"),
    ("after-typedef-object", "typedef int I;\nI {T}f(int);\nint (*p)(int) = f;\n"),
    # Which declaration takes the convention of which, by the forms of the
    # two: unprototyped, prototyped, and a definition with an identifier
    # list or a prototype, written on the first, the second or both.
    ("unprototyped-then-old-style", "{L}int {S}f();\nint f(a) int a; { return a; }\n"),
    ("unprototyped-then-old-style-own", "int f();\n{L}int {S}f(a) int a; { return a; }\n"),
    ("prototyped-then-old-style", "{L}int {S}f(int);\nint f(a) int a; { return a; }\n"),
    ("prototyped-then-old-style-own", "int f(int);\n{L}int {S}f(a) int a; { return a; }\n"),
    ("prototyped-then-old-style-both", "{L}int {S}f(int);\n{L}int {S}f(a) int a; { return a; }\n"),
    ("unprototyped-then-definition", "{L}int {S}f();\nint f(int a) { return a; }\n"),
    ("unprototyped-then-prototyped", "{L}int {S}f();\nint f(int);\n"),
    ("unprototyped-twice", "{L}int {S}f();\nint f();\nint g(void) { return f(1); }\n"),
    ("unprototyped-twice-both", "{L}int {S}f();\n{L}int {S}f();\nint g(void) { return f(1); }\n"),
)


def cases():
    """Every (convention, spelling, context, unit)."""
    for name, written in CONVENTIONS:
        for spelling, forms in spellings(name, written):
            for context, template in CONTEXTS:
                if "{P}" in template and forms["P"] is None:
                    continue
                if "{T}" in template:
                    if forms["T"] is None:
                        continue
                    yield name, spelling, context, template.replace("{T}", forms["T"])
                    continue
                if "{A}" in template:
                    if spelling != "gnu":
                        continue
                    unit = template.replace("{A}", forms["S"].strip())
                else:
                    unit = template.replace("{L}", forms["L"]).replace("{S}", forms["S"]).replace(
                        "{P}", forms["P"] or "")
                yield name, spelling, context, unit


def run(command, unit, directory):
    """The exit status and diagnostics of `command` on `unit`."""
    path = Path(directory) / "t.c"
    path.write_text(unit)
    result = subprocess.run([*command, "t.c"], capture_output=True, text=True, cwd=directory)
    lines = [line.replace("‘", "'").replace("’", "'") for line in result.stderr.splitlines()]
    return result.returncode, lines


def measure(compiler, target, cc1, all_cases):
    if compiler == "clang":
        command = [str(CLANG), "--target=" + target, "-std=gnu17", "-fsyntax-only",
                   "-fno-caret-diagnostics", "-fno-color-diagnostics"]
    else:
        command = [cc1, "-quiet", "-std=gnu17", "-fsyntax-only", "-fdiagnostics-plain-output"]

    def one(case):
        # bcc reads the convention keywords with Microsoft's extensions
        # only, so its keyword cases and Clang's run with them.
        extra = MS_FLAGS if compiler == "clang" and case[1] == "keyword" else []
        with tempfile.TemporaryDirectory() as directory:
            return case, run(command + extra, case[3], directory)
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        return list(pool.map(one, all_cases))


def fixture(only, cc1, require_clang):
    all_cases = list(cases())
    sections = []
    if only in (None, "clang"):
        if not CLANG.exists():
            if require_clang:
                raise SystemExit("no Clang at %s" % CLANG)
            return None
        for target in TARGETS:
            sections.append(("clang", target, measure("clang", target, None, all_cases)))
    if only in (None, "gcc"):
        if not cc1:
            return None
        sections.append(("gcc", GCC_TARGET, measure("gcc", GCC_TARGET, cc1, all_cases)))
    return sections


def render(sections):
    """The fixture: each unit once, then each case's verdict and diagnostics,
    the targets that agree on both sharing one line, the file name `t.c`
    left out at the start of each diagnostic."""
    lines = [
        "# Generated by scripts/convention_types.py; do not edit.",
        "# `unit CONVENTION SPELLING CONTEXT` and its lines (`> `); then",
        "# `case IDENTITY TARGET[,TARGET...] CONVENTION SPELLING CONTEXT STATUS` and",
        "# (targets: linux, musl, mingw and msvc for x86-64, wasm32 and wasi),",
        "# the compiler's diagnostics (`| `), each without its leading `t.c`.",
        "# Clang's `keyword` cases ran with -fms-extensions.",
    ]
    units = {}
    for _, _, results in sections:
        for (name, spelling, context, unit), _ in results:
            units[(name, spelling, context)] = unit
    for (name, spelling, context), unit in units.items():
        lines.append("unit %s %s %s" % (name, spelling, context))
        lines += ["> " + line for line in unit.splitlines()]
    for identity in dict.fromkeys(identity for identity, _, _ in sections):
        grouped = {}
        for section_identity, target, results in sections:
            if section_identity != identity:
                continue
            for (name, spelling, context, _), (status, diagnostics) in results:
                key = (name, spelling, context, status, tuple(diagnostics))
                grouped.setdefault(key, []).append(target)
        for (name, spelling, context, status, diagnostics), targets in grouped.items():
            lines.append("case %s %s %s %s %s %d" % (identity, ",".join(SHORT[t] for t in targets), name,
                                                     spelling, context,
                                                     status))
            lines += ["| " + (line[3:] if line.startswith("t.c") else line) for line in diagnostics]
    return "\n".join(lines) + "\n"


def distinct_table(sections):
    """The rows of `conventions.rs`'s `DISTINCT`: each convention and spelling
    that makes a function type distinct somewhere, with the targets where
    Clang and where GCC make it so. A convention makes the type distinct
    where `_Generic` does not select the plain function pointer for a
    function declared with it (the `generic` context's array has a negative size)."""
    found = {}
    for identity, target, results in sections:
        for (name, spelling, context, _), (_, diagnostics) in results:
            if context != "generic":
                continue
            column = found.setdefault((name, spelling), {"clang": [], "gcc": []})[identity]
            if any("negative" in line for line in diagnostics):
                targets = TARGETS[:2] if identity == "gcc" else (target,)
                column.extend(BITS[t] for t in targets)
    order = list(TABLE_SPELLINGS)
    rows = []
    for (name, spelling), columns in sorted(found.items(), key=lambda item: (item[0][0], order.index(item[0][1]))):
        if not columns["clang"] and not columns["gcc"]:
            continue
        rows.append('    ("%s", %s, %s, %s),\n' % (name, TABLE_SPELLINGS[spelling],
                                                  " | ".join(columns["clang"]) or "0",
                                                  " | ".join(columns["gcc"]) or "0"))
    return "".join(rows)


def table_columns(rows, identities):
    """The `DISTINCT` rows' columns for `identities`, by convention and
    spelling, a row's absence reading as no target."""
    columns = {}
    for name, spelling, clang, gcc in re.findall(r'\("(\w+)", (\w+), ([^,]+), ([^)]+)\)', rows):
        for identity, bits in (("clang", clang), ("gcc", gcc)):
            if identity in identities and bits.strip() != "0":
                columns[(name, spelling, identity)] = bits.strip()
    return columns


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--only", choices=("clang", "gcc"))
    parser.add_argument("--cc1", help="GCC 14's cc1 for x86_64-linux-gnu")
    parser.add_argument("--gcc", help="a GCC 14 driver for x86_64-linux-gnu, whose cc1 is used")
    parser.add_argument("--require-clang", action="store_true")
    parser.add_argument("--clang", help="the pinned Clang, if not target/llvm/bin/clang")
    args = parser.parse_args()
    if args.clang:
        global CLANG
        CLANG = Path(args.clang)
    if args.gcc and not args.cc1:
        args.cc1 = subprocess.run([args.gcc, "-print-prog-name=cc1"], capture_output=True,
                                  text=True, check=True).stdout.strip()
    sections = fixture(args.only, args.cc1, args.require_clang)
    if sections is None:
        print("skipping: no %s" % ("Clang" if args.only != "gcc" and not CLANG.exists() else "--cc1"))
        return
    text = render(sections)
    table = TABLE.read_text()
    head, rest = table.split(START)
    _, tail = rest.split(END)
    if args.write:
        if args.only:
            raise SystemExit("--write measures both compilers")
        FIXTURE.write_text(text)
        TABLE.write_text(head + START + distinct_table(sections) + END + tail)
        return
    # The table's columns for the compilers measured: all of it with both,
    # else the measured compiler's column of every row.
    if table_columns(rest.split(END)[0], {identity for identity, _, _ in sections}) != \
            table_columns(distinct_table(sections), {identity for identity, _, _ in sections}):
        print("%s is out of date; run scripts/convention_types.py --write" % TABLE.relative_to(ROOT))
        sys.exit(1)
    # Compare the cases measured with the fixture's own.
    wanted = {identity for identity, _, _ in sections}
    recorded = [block for block in FIXTURE.read_text().split("\ncase ")[1:]
                if block.split(" ", 1)[0] in wanted]
    measured = text.split("\ncase ")[1:]
    if [block.rstrip("\n") for block in recorded] != [block.rstrip("\n") for block in measured]:
        print("%s is out of date; run scripts/convention_types.py --write" % FIXTURE.relative_to(ROOT))
        sys.exit(1)
    cases_checked = sum(len(results) for _, _, results in sections)
    print("checked %d cases (%s) and the DISTINCT table's %s column" % (
        cases_checked, ", ".join(sorted(wanted)), " and ".join(sorted(wanted))))


if __name__ == "__main__":
    main()
