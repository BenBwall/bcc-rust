#!/usr/bin/env python3
"""Probes bcc's implicit conversion warnings against Clang's and GCC's.

The `-Wconversion` family warns about implicit conversions that may change
a value. Each compiler decides from the types, the context and what it can
prove about the value, so `generate` writes a corpus that crosses them:
every pair of arithmetic types (the integer types of each width and sign,
`_Bool`, the `char` kinds, enumerations, bit-fields, the floating types)
in each conversion context (assignment, initialization, a prototyped and
an unprototyped call, `return`, compound assignment, the conditional
operator, comparison, the usual arithmetic conversions, subscript, shift
count, `case`, initializer lists, bit-field stores) with operands of each
shape (a variable, constants that fit and that do not, a masked or shifted
value, a truth value, narrow arithmetic, an explicit cast, a value a range
analysis bounds). One probe is one source line, so a diagnostic's line
names its probe.

`check` compiles the corpus with bcc and the reference under one identity
and option set and compares the warnings of the conversion family by
(file, line, column, group), counting per group those both give, those
only the reference gives (bcc misses) and those only bcc gives (bcc's
false positives), and the texts that differ where both warn.

    python3 scripts/conversion_probes.py generate DIR
    python3 scripts/conversion_probes.py check --bcc BCC --identity clang \\
        --reference CLANG --corpus DIR --options '-Wconversion'
"""

from __future__ import annotations

import argparse
import collections
import itertools
import json
import os
import re
import subprocess
import sys
from pathlib import Path

TARGET = "x86_64-unknown-linux-gnu"
# The targets of the random corpus, by the kind its file names carry.
TARGETS = {"x86": TARGET, "win": "x86_64-pc-windows-msvc", "wasm": "wasm32-unknown-unknown"}
# The random corpus's lines per file and seed (`generate --random`).
RANDOM_LINES, RANDOM_SEED = 2300, 572
# The random files of each language mode and target the committed record
# covers: a slice of the corpus the review's generator writes.
RECORDED_RANDOM = 2
# The second review's real-code shapes (`conversion_shapes.py`): one file of
# each language mode for the targets whose header reads no host library.
SHAPES_LINES, SHAPES_SEED, SHAPES_TARGETS = 2300, 6806, ("win", "wasm")
# The third review's constants (`conversion_constants.py`): one file of each
# language mode for the targets whose Clang takes every declaration it
# writes (on wasm32 a `_BitInt` wider than 128 bits is refused).
CONSTANTS_LINES, CONSTANTS_SEED, CONSTANTS_TARGETS = 1000, 707, ("x86", "win")


def file_extra(name):
    """The options a corpus file needs beyond its option set: the random
    corpus includes `<limits.h>` and the like, which a hosted Clang chains
    to the host's C library; freestanding, both compilers read only their
    own headers."""
    return ["-ffreestanding"] if len(name.split("-")) > 2 else []


def file_target(name):
    """The target a corpus file is compiled for: the random corpus names its
    kind second (`c23-win-p00.c`), the crossed corpus is x86-64 Linux's."""
    parts = name.split("-")
    return TARGETS.get(parts[1], TARGET) if len(parts) > 2 else TARGET

# (spelling, short name, kind): kind is "int", "bool", "enum", "float".
INTEGERS = [
    ("_Bool", "b", "bool"),
    ("char", "c", "int"),
    ("signed char", "sc", "int"),
    ("unsigned char", "uc", "int"),
    ("short", "s", "int"),
    ("unsigned short", "us", "int"),
    ("int", "i", "int"),
    ("unsigned", "u", "int"),
    ("long", "l", "int"),
    ("unsigned long", "ul", "int"),
    ("long long", "ll", "int"),
    ("unsigned long long", "ull", "int"),
    ("__int128", "i128", "int"),
    ("unsigned __int128", "u128", "int"),
    ("enum E", "e", "enum"),
    ("enum G", "g", "enum"),
]
FLOATS = [
    ("float", "f", "float"),
    ("double", "d", "float"),
    ("long double", "ld", "float"),
    ("_Float16", "h", "float"),
]
TYPES = INTEGERS + FLOATS
# Only C23 has an enumeration with a fixed underlying type, and _BitInt.
C23_TYPES = [
    ("enum F", "ef", "enum"),
    ("_BitInt(17)", "bi17", "int"),
    ("unsigned _BitInt(40)", "ubi40", "int"),
]

PREAMBLE = """\
enum E { E0, E1, E2 };
enum G { G0 = -1, G1 = 300 };
struct Bits { unsigned u3 : 3; int s5 : 5; unsigned u31 : 31; _Bool b1 : 1; long l40 : 40; };
"""
C23_PREAMBLE = "enum F : unsigned char { F0, F1 };\n"

# Constants in every context, with the type the literal has.
CONSTANTS = ["0", "1", "-1", "255", "256", "-129", "65535", "65536", "0x7fffffff",
             "2147483647", "2147483648", "4294967295u", "0xffffffffu", "-2147483648",
             "0x100000000", "1e10", "1.5", "0.5f", "16777217", "1.0", "-0.0", "'a'",
             "(2 + 3)", "(1 << 31)", "(255 + 1)", "E2", "G1"]

# Shapes of an operand of type S named `s`; {s} is the variable.
SHAPES = ["{s}", "{s} & 0xff", "{s} & 7", "{s} >> 24", "{s} % 10", "{s} / 256",
          "{s} < 1", "!{s}", "{s} + {s}", "{s} * 2", "-{s}", "~{s}", "({s} & 7) + 1",
          "{s} ? 1 : 2", "({s}, 3)", "{s}++"]


# The committed corpus (`tests/fixtures/conversion`) crosses fewer types:
# one of each width and sign, an enumeration, and two floating types.
SMALL = {"_Bool", "char", "unsigned char", "short", "int", "unsigned", "long",
         "unsigned long", "enum E", "float", "double", "_BitInt(17)"}


def c_types(standard, profile="full"):
    types = TYPES + (C23_TYPES if standard == "c23" else [])
    if profile == "small":
        types = [t for t in types if t[0] in SMALL]
    return types


def declarations(types):
    lines = []
    for spelling, name, _ in types:
        lines.append(f"{spelling} g_{name}; void take_{name}({spelling});")
    lines.append("void take_old();")
    lines.append("struct Bits gbits; int garr[1000];")
    return "\n".join(lines) + "\n"


def probe_files(standard, profile="full"):
    """The corpus for one language mode: name to source."""
    types = c_types(standard, profile)
    head = PREAMBLE + (C23_PREAMBLE if standard == "c23" else "") + declarations(types)
    files = {}
    counter = itertools.count()

    def fn():
        return f"p{next(counter)}"

    # Every pair of types, the variable shape, in the assignment-like contexts.
    pairs = []
    for (t, tn, tk), (s, sn, sk) in itertools.product(types, types):
        f = fn
        pairs.append(f"void {f()}({s} s) {{ g_{tn} = s; }}")
        pairs.append(f"void {f()}({s} s) {{ {t} t = s; take_{tn}(t); }}")
        pairs.append(f"void {f()}({s} s) {{ take_{tn}(s); }}")
        pairs.append(f"{t} {f()}({s} s) {{ return s; }}")
        pairs.append(f"void {f()}({s} s, int c) {{ g_{tn} = c ? s : g_{tn}; }}")
        pairs.append(f"void {f()}({s} s) {{ {t} a[2] = {{ s, 0 }}; take_{tn}(a[0]); }}")
        if tk != "bool" and sk != "bool":
            for op in ("+=", "*=", "-=", "|=", "<<=", "/="):
                if op in ("|=", "<<=") and (tk == "float" or sk == "float"):
                    continue
                pairs.append(f"void {f()}({s} s) {{ g_{tn} {op} s; }}")
        for op in ("<", "==", "+", "&", "-"):
            if op == "&" and (tk == "float" or sk == "float"):
                continue
            pairs.append(f"void {f()}({s} s, {t} t) {{ (void)(s {op} t); }}")
    files["pairs"] = pairs

    # Each shape of each integer source into each target.
    shapes = []
    for (t, tn, tk), (s, sn, sk) in itertools.product(types, types):
        if sk == "float" and tk == "float":
            continue
        for shape in SHAPES:
            if sk == "float" and any(x in shape for x in ("&", ">>", "%", "~")):
                continue
            if sk == "bool" and shape in ("{s}++",):
                continue
            e = shape.format(s="s")
            shapes.append(f"void {fn()}({s} s) {{ g_{tn} = {e}; }}")
            if profile == "full":
                shapes.append(f"void {fn()}({s} s) {{ g_{tn} = ({t})({e}); }}")
    files["shapes"] = shapes

    # Constants in each context.
    constants = []
    for (t, tn, tk) in types:
        for k in CONSTANTS:
            constants.append(f"void {fn()}(void) {{ g_{tn} = {k}; }}")
            constants.append(f"void {fn()}(void) {{ {t} t = {k}; take_{tn}(t); }}")
            constants.append(f"void {fn()}(void) {{ take_{tn}({k}); }}")
            constants.append(f"{t} {fn()}(void) {{ return {k}; }}")
            constants.append(f"void {fn()}(void) {{ g_{tn} += {k}; }}" if tk != "bool" else "")
            constants.append(f"int {fn()}({t} t) {{ return t == {k}; }}")
    for k in CONSTANTS:
        if "." in k or "e1" in k:
            continue
        constants.append(f"void {fn()}(int x) {{ switch (x) {{ case {k}: break; }} }}")
        constants.append(f"void {fn()}(unsigned char x) {{ switch (x) {{ case {k}: break; }} }}")
    files["constants"] = [c for c in constants if c]

    # Bit-fields, subscripts, shift counts, unprototyped calls.
    misc = []
    for (s, sn, sk) in types:
        for member in ("u3", "s5", "u31", "b1", "l40"):
            misc.append(f"void {fn()}({s} s) {{ gbits.{member} = s; }}")
            if sk != "float":
                misc.append(f"void {fn()}({s} s) {{ gbits.{member} = s & 7; }}")
        if sk != "float":
            misc.append(f"int {fn()}({s} s) {{ return garr[s]; }}")
            misc.append(f"int {fn()}(int x, {s} s) {{ return x << s; }}")
        if standard != "c23":
            misc.append(f"void {fn()}({s} s) {{ take_old(s); }}")
        misc.append(f"int {fn()}({s} s) {{ return s ? 1 : 0; }}")
        misc.append(f"int {fn()}({s} s) {{ return s && 1; }}")
    for (t, tn, tk) in types:
        for member in ("u3", "s5", "u31", "b1", "l40"):
            for k in ("0", "1", "7", "8", "-1", "15", "16", "-16", "-17", "255", "1.5"):
                misc.append(f"void {fn()}(void) {{ gbits.{member} = {k}; }}")
            break
    for k in ("0", "1", "7", "8", "-1", "15", "16", "-16", "-17", "255", "1.5", "2", "-2"):
        for member in ("u3", "s5", "u31", "b1", "l40"):
            misc.append(f"void {fn()}(void) {{ gbits.{member} = {k}; }}")
            misc.append(f"void {fn()}(void) {{ struct Bits b = {{ .{member} = {k} }}; gbits = b; }}")
    misc.append(f'int {fn()}(void) {{ return "x" ? 1 : 0; }}')
    misc.append(f'_Bool {fn()}(void) {{ return "x"; }}')
    misc.append(f'int {fn()}(int x) {{ return x && "y"; }}')
    misc.append(f'void {fn()}(void) {{ g_b = "x"; }}')
    if any(name == "g" for _, name, _ in types):
        misc.append(f"void {fn()}(enum E e) {{ enum G g = e; g_g = g; }}")
    misc.append(f"void {fn()}(enum G g) {{ g_e = g; }}")
    misc.append(f"void {fn()}(void) {{ g_e = G1; }}")
    misc.append(f"void {fn()}(int x) {{ g_b = x * 2; }}")
    misc.append(f"void {fn()}(int x) {{ g_b = x << 1; }}")
    misc.append(f"int {fn()}(int x) {{ if (x * 2) return 1; return 0; }}")
    misc.append(f"int {fn()}(int x, int y) {{ return x ? y : 2; }}")
    files["misc"] = misc
    return {f"{standard}-{name}.c": head + "\n".join(lines) + "\n"
            for name, lines in files.items()}


def corpus(profile="full", random_files=0):
    """Every corpus file of `profile`: name to source; with `random_files`,
    as many random files of each language mode and target too
    (`conversion_random.py`), a file of the real-code shapes
    (`conversion_shapes.py`) and one of the constants
    (`conversion_constants.py`)."""
    files = {}
    for standard in ("gnu17", "c23"):
        files.update(probe_files(standard, profile))
    if random_files:
        import conversion_random
        import conversion_shapes
        for standard in ("gnu17", "c23"):
            for kind in TARGETS:
                seed = RANDOM_SEED + 7 * list(TARGETS).index(kind) + (standard == "c23")
                files.update(conversion_random.random_corpus(
                    standard, kind, random_files, RANDOM_LINES, seed))
            for kind in SHAPES_TARGETS:
                seed = SHAPES_SEED + 7 * list(TARGETS).index(kind) + (standard == "c23")
                files.update(conversion_shapes.shapes_corpus(
                    standard, kind, 1, SHAPES_LINES, seed))
            for kind in CONSTANTS_TARGETS:
                seed = CONSTANTS_SEED + 7 * list(TARGETS).index(kind) + (standard == "c23")
                files.update(constants_corpus(standard, kind, CONSTANTS_LINES, seed))
    return files


def constants_corpus(standard, kind, lines, seed):
    """One file of the third review's generator (`conversion_constants.py`)
    for `standard` and target `kind`, named for the record, with its
    `sys3.h`."""
    import tempfile
    script = Path(__file__).with_name("conversion_constants.py")
    with tempfile.TemporaryDirectory() as directory:
        subprocess.run([sys.executable, "-I", str(script), directory, standard, kind, "1",
                        str(lines), str(seed)], check=True)
        out = Path(directory)
        return {
            "sys3.h": (out / "sys3.h").read_text(encoding="utf-8"),
            f"{standard}-{kind}-c00.c": (out / "p00.c").read_text(encoding="utf-8"),
        }


def generate(directory, profile="full", random_files=0):
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    count = 0
    for name, text in corpus(profile, random_files).items():
        (directory / name).write_bytes(text.encode("utf-8"))
        count += text.count("\n")
    return count


DIAGNOSTIC = re.compile(
    r"^(?P<file>[^:\n]+):(?P<line>\d+):(?P<column>\d+): (?P<severity>warning|error): "
    r"(?P<text>.*?)(?: \[(?P<group>-W[^\]]+|-Werror[^\]]*)\])?$")


def parse(output):
    """(file, line, column, severity, group, text) of each diagnostic."""
    found = []
    lines = output.splitlines()
    for index, line in enumerate(lines):
        match = DIAGNOSTIC.match(line)
        if not match:
            continue
        group = match.group("group") or ""
        text = match.group("text")
        # Clang spells a type written with a statement expression over
        # several lines; the group ends the message's last one.
        if not group:
            for following in lines[index + 1:index + 40]:
                if DIAGNOSTIC.match(following):
                    break
                if end := re.search(r" \[(-W[^\]]+)\]$", following):
                    group, text = end.group(1), text + " ..."
                    break
        # GCC's -Werror spelling names the group after `=`, Clang's after
        # a comma.
        group = re.sub(r"^-Werror=", "-W", re.sub(r"^-Werror,", "", group)).split(",")[0]
        found.append((Path(match.group("file")).name, int(match.group("line")),
                      int(match.group("column")), match.group("severity"),
                      group, text))
    return found


# The groups of the family: Clang's `-Wconversion` and the groups the
# request names, and GCC's `-Wconversion`, `-Woverflow` and their kin.
FAMILY = (
    "conversion", "sign-conversion", "shorten-64-to-32", "implicit-int-conversion",
    "implicit-int-conversion-on-negation", "implicit-float-conversion",
    "implicit-int-float-conversion", "implicit-const-int-float-conversion", "float-conversion",
    "float-overflow-conversion", "float-zero-conversion", "sign-compare", "bool-conversion",
    "constant-conversion", "bitfield-constant-conversion",
    "single-bit-bitfield-constant-conversion", "bitfield-enum-conversion", "enum-conversion",
    "enum-enum-conversion", "enum-float-conversion", "enum-compare", "enum-compare-conditional",
    "implicit-enum-enum-cast", "anon-enum-enum-conversion", "string-conversion",
    "null-conversion", "literal-conversion", "literal-range", "int-conversion",
    "arith-conversion", "overflow", "int-in-bool-context",
)
CONVERSION_GROUPS = re.compile(r"^-W(?:" + "|".join(map(re.escape, FAMILY)) + r")$")


def compile_with(command, source, options, standard, identity, syntax_only=False):
    std = "-std=gnu17" if standard == "gnu17" else "-std=c23"
    # GCC reports some warnings only as it generates code; bcc reports
    # them all as it analyzes.
    mode = ["-fsyntax-only"] if identity == "clang" or syntax_only else ["-S", "-o", os.devnull]
    # Without an error limit: a file with many errors (the constants
    # slice) would otherwise stop each compiler at its own twentieth.
    limit = ["-ferror-limit=0"] if identity == "clang" else []
    done = subprocess.run([*command, std, *mode, *limit, *options, str(source)], env={**os.environ, "LC_ALL": "C"},
                          capture_output=True, text=True, check=False, timeout=900)
    return done.returncode, parse(done.stderr)


def check(args):
    corpus = Path(args.corpus)
    options = args.options.split()
    totals = collections.defaultdict(collections.Counter)
    examples = collections.defaultdict(list)
    statuses = []
    for source in sorted(corpus.glob("*.c")):
        target = [f"--target={file_target(source.name)}"]
        if args.identity == "clang":
            bcc = [args.bcc, "--clang-mode", *target]
            reference = [args.reference, *target]
        elif target[0] != f"--target={TARGET}":
            continue
        else:
            bcc = [args.bcc, "--gcc-mode"]
            reference = [args.reference]
        standard = "c23" if source.name.startswith("c23") else "gnu17"
        rb, theirs = compile_with(reference, source, options, standard, args.identity)
        rm, ours = compile_with(bcc, source, options, standard, args.identity)
        statuses.append((source.name, rb, rm))
        keep = lambda d: CONVERSION_GROUPS.search(d[4] or d[5])  # noqa: E731
        theirs = {(d[0], d[1], d[2], d[4]): d for d in theirs if d[3] == "warning" and keep(d)}
        ours = {(d[0], d[1], d[2], d[4]): d for d in ours if d[3] == "warning" and keep(d)}
        for key in theirs.keys() | ours.keys():
            group = key[3] or "(none)"
            if key in theirs and key in ours:
                totals[group]["both"] += 1
                if theirs[key][5] != ours[key][5]:
                    totals[group]["text"] += 1
                    if len(examples[group, "text"]) < 3:
                        examples[group, "text"].append((key, theirs[key][5], ours[key][5]))
            elif key in theirs:
                totals[group]["missed"] += 1
                if len(examples[group, "missed"]) < 3:
                    examples[group, "missed"].append((key, theirs[key][5]))
            else:
                totals[group]["extra"] += 1
                if len(examples[group, "extra"]) < 5:
                    examples[group, "extra"].append((key, ours[key][5]))
    result = {"options": args.options, "identity": args.identity,
              "groups": {g: dict(c) for g, c in sorted(totals.items())},
              "statuses": statuses,
              "examples": {f"{g} {k}": v for (g, k), v in examples.items()}}
    if args.json:
        Path(args.json).write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(f"{args.identity} {args.options!r}")
    for group, counts in sorted(totals.items()):
        print(f"  {group}: both {counts['both']} missed {counts['missed']} "
              f"extra {counts['extra']} text {counts['text']}")
    for (group, kind), items in sorted(examples.items()):
        if kind != "missed" or args.verbose:
            for item in items:
                print(f"    {kind} {group}: {item}")
    return 0


ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / "tests" / "fixtures" / "conversion"
PINNED_CLANG = ROOT / "target" / "llvm" / "bin" / ("clang.exe" if sys.platform == "win32" else "clang")
# The option sets the record holds for each identity. GCC's -Wconversion
# family is not modeled (see the module's record in docs/research).
RECORDED = {
    "clang": ["", "-Wall -Wextra", "-Wconversion", "-Wconversion -Wno-sign-conversion"],
    "gcc": ["", "-Wall -Wextra"],
}


def reference_command(identity, compiler, name=""):
    if identity == "clang":
        return [compiler, f"--target={file_target(name)}", *file_extra(name)]
    return [compiler]


def conversion_warnings(command, source, options, identity, syntax_only=False):
    """The family's warnings of one compilation, as record lines."""
    standard = "c23" if source.name.startswith("c23") else "gnu17"
    _, found = compile_with(command, source, options.split(), standard, identity, syntax_only)
    if file_extra(source.name):
        # A random file is compared by line and group: the compilers name
        # its typedefs and `typeof` types differently, and place some
        # warnings at another column of the line (a macro's argument). A
        # line with an error is recorded as such, without its warnings.
        errors = {(d[0], d[1]) for d in found if d[3] == "error"}
        return sorted({f"{d[0]}:{d[1]}:0: [{d[4]}]" for d in found
                       if d[3] == "warning" and (d[0], d[1]) not in errors
                       and CONVERSION_GROUPS.search(d[4])}
                      | {f"{name}:{line}:0: error" for name, line in errors},
                      key=record_order)
    return sorted({f"{d[0]}:{d[1]}:{d[2]}: [{d[4]}] {d[5]}" for d in found
                   if d[3] == "warning" and CONVERSION_GROUPS.search(d[4] or d[5])},
                  key=record_order)


def record_order(line):
    name, number, column, _ = line.split(":", 3)
    return name, int(number), int(column), line


def record_text(identity, compiler, bcc, directory):
    """The record of `identity`: per option set, the reference's warnings,
    each one bcc does not give marked `missed`."""
    out = [f"# {identity} warnings of the conversion family on this corpus, from "
           f"`scripts/conversion_probes.py record`; `missed` marks one bcc does not give, "
           f"`extra` one only bcc gives.\n"]
    for options in RECORDED[identity]:
        out.append(f"[{options}]\n")
        for source in sorted(directory.glob("*.c")):
            # GCC's record covers the crossed corpus alone.
            if identity == "gcc" and file_extra(source.name):
                continue
            theirs = conversion_warnings(reference_command(identity, compiler, source.name), source,
                                         options, identity)
            ours = set()
            if bcc:
                mode = [bcc, "--clang-mode" if identity == "clang" else "--gcc-mode",
                        f"--target={file_target(source.name)}", *file_extra(source.name)]
                ours = set(conversion_warnings(mode, source, options, identity, syntax_only=True))
                # The reference's errors stand for both; bcc's own are not
                # compared.
                failed = {line.rsplit(":", 2)[0] for line in theirs if line.endswith(": error")}
                ours = {line for line in ours if not line.endswith(": error")
                        and line.rsplit(":", 2)[0] not in failed}
                ours |= {line for line in theirs if line.endswith(": error")}
            # `extra` marks a warning only bcc gives, which the record keeps
            # in view rather than hides.
            lines = sorted(set(theirs) | ours, key=record_order)
            for line in lines:
                mark = "" if not bcc or (line in ours) == (line in theirs) else (
                    "missed " if line in theirs else "extra ")
                out.append(mark + line + "\n")
    return "".join(out)


def record(args):
    """Write, or with --check compare, the committed corpus and records."""
    directory = Path(args.directory)
    files = corpus("small", RECORDED_RANDOM)
    if args.check:
        stale = [name for name, text in files.items()
                 if not (directory / name).is_file() or (directory / name).read_bytes() != text.encode("utf-8")]
        stale += [p.name for p in directory.glob("*.c") if p.name not in files]
        if stale:
            print("the committed corpus differs from the generator's:", ", ".join(sorted(stale)))
            return 1
        clang = Path(args.clang or PINNED_CLANG)
        if not clang.is_file():
            print(f"skipped: no Clang at {clang}")
            return 1 if args.require_clang else 0
        committed = (directory / "expected.clang").read_text(encoding="utf-8")
        wanted = [line.removeprefix("missed ") for line in committed.splitlines()
                  if not line.startswith("extra ")]
        live = record_text("clang", str(clang), None, directory).splitlines()
        if wanted != live:
            missing = sorted(set(live) - set(wanted))[:10]
            extra = sorted(set(wanted) - set(live))[:10]
            print(f"expected.clang differs from the live Clang: new {missing} gone {extra}")
            return 1
        print(f"expected.clang matches {clang}: {len(live)} lines")
        return 0
    generate(directory, "small", RECORDED_RANDOM)
    for identity, compiler in (("clang", args.clang), ("gcc", args.gcc)):
        if compiler:
            text = record_text(identity, compiler, args.bcc, directory)
            (directory / f"expected.{identity}").write_bytes(text.encode("utf-8"))
            print(identity, text.count("\n"), "lines,", text.count("\nmissed "), "missed,",
                  text.count("\nextra "), "extra")
    return 0


# The groups a golden fixture pins, each under its own flag alone.
GOLDEN = {
    "clang": ["sign-conversion", "shorten-64-to-32", "implicit-int-conversion",
              "implicit-int-conversion-on-negation", "implicit-float-conversion",
              "implicit-int-float-conversion", "implicit-const-int-float-conversion",
              "float-conversion", "float-overflow-conversion", "float-zero-conversion",
              "constant-conversion", "bitfield-constant-conversion",
              "single-bit-bitfield-constant-conversion", "enum-conversion",
              "enum-enum-conversion", "enum-float-conversion", "string-conversion",
              "literal-conversion", "sign-compare"],
    "gcc": ["overflow", "sign-compare"],
}
GOLDEN_SIZE = 12


def golden_args(identity, standard, group):
    return (f"--compiler-extensions --compiler-identity={identity} --diagnostic-format={identity} "
            f"--target={TARGET} -std={standard} -W{group}")


def fixture_warnings(command, path):
    """Every warning of one compilation, as (line, column, group, text)."""
    done = subprocess.run([*command, path.name], cwd=path.parent,
                          env={**os.environ, "LC_ALL": "C", "NO_COLOR": "1"},
                          capture_output=True, text=True, check=False, timeout=900)
    return {(d[1], d[2], d[4], d[5]) for d in parse(done.stderr) if d[3] == "warning"}


def fixtures(args):
    """Write tests/fixtures/diagnostics/sema-conversion-<group>-<identity>:
    probes the reference warns on in the group under its flag alone, and
    the next probe of each where it is silent, kept only where bcc's
    warnings equal the reference's (line, column, group and text)."""
    corpus_dir = Path(args.corpus)
    out = Path(args.output)
    bcc_line = [str(Path(args.bcc).resolve()), "-nostdlibinc"]
    for identity in ("clang", "gcc"):
        compiler = args.clang if identity == "clang" else args.gcc
        if not compiler:
            continue
        reference = reference_command(identity, str(Path(compiler).resolve()))
        for group in GOLDEN[identity]:
            chosen = None
            for standard in ("gnu17", "c23"):
                picked, texts = [], set()
                for source in sorted(corpus_dir.glob(f"{standard}-*.c")):
                    lines = source.read_text(encoding="utf-8").splitlines()
                    _, found = compile_with(reference, source, [f"-W{group}"], standard, identity)
                    for d in found:
                        if d[3] != "warning" or d[4] != f"-W{group}":
                            continue
                        shape = d[5]
                        if shape in texts or len(picked) >= GOLDEN_SIZE:
                            continue
                        texts.add(shape)
                        picked.append(lines[d[1] - 1])
                        if d[1] < len(lines) and lines[d[1]].startswith(("void p", "int p")):
                            picked.append(lines[d[1]])
                if len(picked) >= 2:
                    head = lines[:next(i for i, line in enumerate(lines) if re.match(r"\w[\w ]* p\d+\(", line))]
                    chosen = (standard, head, list(dict.fromkeys(picked)))
                    break
            if not chosen:
                print(identity, group, "no probe")
                continue
            standard, head, probes = chosen
            name = f"sema-conversion-{group}-{identity}"
            arguments = golden_args(identity, standard, group)
            path = out / f"{name}.c"
            for _ in range(5):
                path.write_text("\n".join(head + probes) + "\n", encoding="utf-8")
                theirs = fixture_warnings([*reference, f"-std={standard}", f"-W{group}", "-fsyntax-only"], path)
                ours = fixture_warnings([*bcc_line, *arguments.split()], path)
                if theirs == ours:
                    break
                bad = {d[0] for d in theirs ^ ours}
                probes = [p for i, p in enumerate(probes) if len(head) + i + 1 not in bad]
            else:
                raise SystemExit(f"{name}: bcc and {identity} still differ")
            (out / f"{name}.args").write_text(arguments + "\n", encoding="utf-8")
            done = subprocess.run([*bcc_line, *arguments.split(), path.name], cwd=out,
                                  env={**os.environ, "NO_COLOR": "1"}, capture_output=True, check=False)
            (out / f"{name}.stderr").write_bytes(done.stderr)
            print(name, len(probes), "probes,", len(theirs), "warnings")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    gen = commands.add_parser("generate", help="write the probe corpus")
    gen.add_argument("directory")
    gen.add_argument("--profile", choices=("full", "small"), default="full")
    gen.add_argument("--random", type=int, default=0, metavar="FILES",
                     help="also FILES random files for each language mode and target")
    rec = commands.add_parser("record", help="write or check tests/fixtures/conversion")
    rec.add_argument("--directory", default=str(RECORD))
    rec.add_argument("--bcc", help="mark the warnings this bcc misses")
    rec.add_argument("--clang", help="the Clang to record (default: the pinned one with --check)")
    rec.add_argument("--gcc", help="the GCC to record")
    rec.add_argument("--check", action="store_true",
                     help="compare the committed corpus and Clang record with the generator and the live Clang")
    rec.add_argument("--require-clang", action="store_true", help="fail rather than skip without Clang")
    chk = commands.add_parser("check", help="compare bcc's warnings with a reference's")
    chk.add_argument("--bcc", required=True)
    chk.add_argument("--identity", choices=("clang", "gcc"), required=True)
    chk.add_argument("--reference", required=True)
    chk.add_argument("--corpus", required=True)
    chk.add_argument("--options", default="")
    chk.add_argument("--json")
    chk.add_argument("--verbose", action="store_true")
    fix = commands.add_parser("fixtures", help="write the golden diagnostics of each group")
    fix.add_argument("--bcc", required=True)
    fix.add_argument("--clang")
    fix.add_argument("--gcc")
    fix.add_argument("--corpus", required=True, help="a full corpus `generate` wrote")
    fix.add_argument("--output", default=str(ROOT / "tests" / "fixtures" / "diagnostics"))
    args = parser.parse_args(argv)
    if args.command == "generate":
        print(generate(args.directory, args.profile, args.random), "lines")
        return 0
    if args.command == "record":
        return record(args)
    if args.command == "fixtures":
        return fixtures(args)
    return check(args)


if __name__ == "__main__":
    sys.exit(main())
