"""Measure where a calling convention written at each syntactic position of
a declaration lands in Clang 23 and GCC 14: which function type of the
declared entity's type it becomes part of, or none.

Each case declares one entity with the convention written at one place:
before the declaration (`L`), before or after the type specifier (`S0`,
`S1`), inside a parenthesized declarator before its `*` (`P`), after the
`*` of each pointer level (`K1`, `K2`), before the declared name (`N`),
after it (`A`), after a function declarator's parameter list (`F`) and
after the whole declarator (`D`); in each spelling the place takes (the GNU
attribute, the standard `[[gnu::]]` or `[[clang::]]` list, the Microsoft
keyword); over a specifier of each kind (`int`, a typedef name of `int`, of
a function, of a pointer to a function, a structure, `typeof` of a
function); and over declarators of each shape (a function, one returning a
pointer, a pointer to a function, a function returning a pointer to a
function, an array of such pointers, a pointer to a pointer, an object).
Nothing is read from the diagnostics but the witnesses: for the declared
type and each function type in it, the case asserts that the entity's type
is not that type with the convention on that function alone (built from
typedefs, the convention among a function typedef's specifiers), and the
assertions that fail say where the convention landed: `plain` (nowhere),
`f0` (the outermost function type), `f1` (the next), or nothing matched
(`other`). A case the compiler refuses otherwise is `refused`.

`tests/fixtures/semantic/convention-landing.list` records, per compiler,
target and case, the landing; `tests/integration/convention_landing.rs`
compiles every case with bcc under the matching identity and target and
requires the same. `--write` rewrites the fixture, `--check` compares it,
`--only clang` or `--only gcc` one compiler's cases (CI checks each where
it has that compiler); GCC's `cc1` is given with `--cc1`, or found from a
driver with `--gcc`.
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
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "convention-landing.list"
# Clang's targets: one where the conventions it keeps on x86-64 stay in the
# type, and Windows, where the keywords are the platform's.
CLANG_TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
SHORT = {"x86_64-unknown-linux-gnu": "linux", "x86_64-pc-windows-msvc": "msvc"}
# A convention of each behaviour: kept in the type by both compilers
# (`ms_abi`), by Clang alone (`vectorcall`, `preserve_all`), ignored on
# x86-64 with a warning (`stdcall`), and Clang's `device_kernel`, which it
# applies only where written on a function declarator.
CONVENTIONS = ("ms_abi", "vectorcall", "preserve_all", "stdcall", "device_kernel")
KEYWORDS = {"vectorcall": "__vectorcall", "stdcall": "__stdcall"}
# The canonical placement of a convention on a function type, which both
# compilers apply to the function typedef itself.
CANON = "__attribute__((%s))"

# The specifier kinds: the typedefs each needs, the specifier, and its type
# (`("int",)`, `("ptr", t)`, `("fn", result)`, `("tag",)`).
INT = ("int",)
FN = ("fn", INT)
BASES = {
    "int": ("", "int", INT),
    "typedef-int": ("typedef int I;\n", "I", INT),
    "typedef-fn": ("typedef int fn(int);\n", "fn", FN),
    "typedef-fp": ("typedef int (*fp)(int);\n", "fp", ("ptr", FN)),
    "struct": ("struct s { int x; };\n", "struct s", ("tag",)),
    "typeof-fn": ("int plain(int);\n", "__typeof__(plain)", FN),
    # A pointer to a function that already has a convention, which a
    # convention the target ignores resets in Clang.
    "typedef-fp-conv": ("typedef int __attribute__((preserve_most)) (*fpc)(int);\n", "fpc",
                        ("ptr", ("fn", INT, "int", "preserve_most"))),
}

# The declarator shapes: the text, with `{P}`, `{K1}`, `{K2}`, `{N}`, `{A}`,
# `{F}` where a convention may go, the declared name, and how the
# declarator derives the entity's type from the specifier's
# (the derivation nearest the specifier first).
SHAPES = {
    "function": ("{N}e{A}(int){F}", [("fn", "int")]),
    "returns-pointer": ("*{K1}{N}e{A}(int){F}", [("ptr",), ("fn", "int")]),
    "returns-pointer2": ("*{K1}*{K2}{N}e{A}(int){F}", [("ptr",), ("ptr",), ("fn", "int")]),
    "pointer-to-function": ("({P}*{K1}{N}e{A})(int)", [("fn", "int"), ("ptr",)]),
    "returns-function-pointer": ("({P}*{K1}{N}e{A}(void){F})(int)", [("fn", "int"), ("ptr",), ("fn", "void")]),
    "array-of-function-pointers": ("({P}*{K1}{N}e{A}[2])(int)", [("fn", "int"), ("ptr",), ("arr",)]),
    "pointer-to-pointer": ("*{K1}*{K2}{N}e{A}", [("ptr",), ("ptr",)]),
    "object": ("{N}e{A}", []),
    "pointer": ("*{K1}{N}e{A}", [("ptr",)]),
}
DECLARATOR_SLOTS = ("P", "K1", "K2", "N", "A", "F")
SLOTS = ("L", "S0", "S1") + DECLARATOR_SLOTS + ("D",)


def spellings(name):
    """Each spelling of `name`: its label and what it writes at each slot,
    None where the slot does not take it."""
    gnu = "__attribute__((%s)) " % name
    yield "gnu", {slot: gnu for slot in SLOTS if slot != "L"}
    scope = "clang" if name in ("vectorcall", "preserve_all", "device_kernel") else "gnu"
    standard = "[[%s::%s]] " % (scope, name)
    # A standard list goes before a declaration, after a type specifier,
    # after a `*`, after a declarator's name and after a parameter list.
    yield "std", {"L": standard, "S1": standard, "K1": standard, "K2": standard, "A": standard,
                  "F": standard}
    if name in KEYWORDS:
        keyword = KEYWORDS[name] + " "
        yield "keyword", {"S0": keyword, "S1": keyword, "P": keyword, "K1": keyword,
                          "K2": keyword, "N": keyword}


def derive(base, derivations):
    """The entity's type: `base` under `derivations`, the one nearest the
    specifier first."""
    ty = base
    for derivation in derivations:
        if derivation[0] == "ptr":
            ty = ("ptr", ty)
        elif derivation[0] == "arr":
            ty = ("arr", ty)
        else:
            ty = ("fn", ty, derivation[1])
    return ty


def functions(ty, path=()):
    """The paths to the function types in `ty`, outermost first."""
    if ty[0] == "fn":
        yield path
        yield from functions(ty[1], path + (0,))
    elif ty[0] in ("ptr", "arr"):
        yield from functions(ty[1], path + (0,))


def typedefs(ty, mark, convention, out):
    """A typedef name for `ty`, with the convention on the function at the
    path `mark`, appending its definitions to `out`."""
    def walk(ty, path):
        kind = ty[0]
        if kind == "int":
            return "int"
        if kind == "tag":
            return "struct s"
        inner = walk(ty[1], path + (0,))
        name = "W%d" % len(out)
        if kind == "ptr":
            out.append("typedef %s *%s;" % (inner, name))
        elif kind == "arr":
            out.append("typedef %s %s[2];" % (inner, name))
        else:
            params = ty[2] if len(ty) > 2 else "int"
            own = CANON % ty[3] + " " if len(ty) > 3 else ""
            if path != mark:
                out.append("typedef %s %s%s(%s);" % (inner, own, name, params))
            elif convention == "device_kernel":
                # Clang keeps `device_kernel` in the type of a function
                # declared with it before the declaration, not a typedef's.
                out.append("%s %s %sf(%s);\ntypedef __typeof__(%sf) %s;"
                           % (CANON % convention, inner, name, params, name, name))
            else:
                out.append("typedef %s %s %s(%s);" % (inner, CANON % convention, name, params))
        return name
    return walk(ty, ())


def cases():
    """Every case: its key and its unit."""
    for key, prelude, declaration, witnesses in parts():
        yield key, prelude + declaration + "\n" + witnesses


def parts():
    """Every case: its key, its prelude (the specifier's typedefs), its
    declaration and its witnesses, which depend on the convention, the
    specifier and the shape alone."""
    for convention in CONVENTIONS:
        for spelling, forms in spellings(convention):
            for base_name, (prelude, specifier, base) in BASES.items():
                for shape_name, (text, derivations) in SHAPES.items():
                    ty = derive(base, derivations)
                    # A function returning a function or an array, or an
                    # array of functions, is no type.
                    if not valid(ty):
                        continue
                    written = set()
                    for slot in SLOTS:
                        form = forms.get(slot)
                        if form is None:
                            continue
                        if slot in DECLARATOR_SLOTS and "{%s}" % slot not in text:
                            continue
                        # The standard list after a parameter list is for a
                        # function declarator only; a standard list after a
                        # `*` goes on its pointer.
                        fills = {other: "" for other in DECLARATOR_SLOTS}
                        if slot in DECLARATOR_SLOTS:
                            fills[slot] = form
                        declarator = text.format(**fills)
                        head = form if slot == "L" else ""
                        before = form if slot == "S0" else ""
                        after = form if slot == "S1" else ""
                        tail = (" " + form.strip()) if slot == "D" else ""
                        declaration = "%s%s%s %s%s%s;" % (head, before, specifier, after, declarator, tail)
                        # Two places that write the same text (`N` right
                        # after `S1` or a `*`) are one case.
                        if declaration in written:
                            continue
                        written.add(declaration)
                        defs = []
                        witnesses = [("plain", typedefs(ty, None, convention, defs))]
                        for index, path in enumerate(functions(ty)):
                            witnesses.append(("f%d" % index, typedefs(ty, path, convention, defs)))
                        lines = list(defs)
                        for label, name in witnesses:
                            lines.append('_Static_assert(!__builtin_types_compatible_p(__typeof__(e), %s), "W:%s");'
                                         % (name, label))
                        key = " ".join((convention, spelling, base_name, shape_name, slot))
                        yield key, prelude, declaration, "\n".join(lines) + "\n"


def valid(ty):
    if ty[0] == "fn":
        return ty[1][0] not in ("fn", "arr") and valid(ty[1])
    if ty[0] == "arr":
        return ty[1][0] != "fn" and valid(ty[1])
    if ty[0] == "ptr":
        return valid(ty[1])
    return True


def landing(status, stderr):
    """Where the witnesses say the convention landed."""
    matched = sorted(set(re.findall(r"W:(\w+)", stderr)))
    errors = [line for line in stderr.splitlines() if "error" in line and "W:" not in line]
    if errors:
        return "refused"
    if not matched:
        return "other"
    return ",".join(matched)


def measure_clang(clang, units, work):
    def run(item):
        (key, unit), target = item
        source = work / ("c%d.c" % abs(hash((key, target))))
        source.write_text(unit)
        flags = ["-fms-extensions"] if "keyword" in key else []
        out = subprocess.run([clang, "--target=" + target, "-std=gnu23", "-fsyntax-only", "-fno-caret-diagnostics",
                              "-fno-color-diagnostics", *flags, str(source)], capture_output=True, text=True)
        source.unlink()
        return "clang %s %s %s" % (SHORT[target], key, landing(out.returncode, out.stderr))
    items = [(unit, target) for unit in units for target in CLANG_TARGETS]
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        return list(pool.map(run, items))


def measure_gcc(cc1, units, work):
    def run(item):
        key, unit = item
        if "keyword" in key:
            return None
        source = work / ("g%d.c" % abs(hash(key)))
        source.write_text(unit)
        out = subprocess.run([cc1, "-quiet", "-std=gnu23", "-fsyntax-only", "-fdiagnostics-plain-output",
                              str(source), "-o", "/dev/null"], capture_output=True, text=True)
        source.unlink()
        return "gcc linux %s %s" % (key, landing(out.returncode, out.stderr))
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        return [line for line in pool.map(run, units) if line]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--clang", default=str(CLANG))
    parser.add_argument("--cc1", help="GCC 14's cc1")
    parser.add_argument("--gcc", help="a GCC 14 driver, whose cc1 is used")
    parser.add_argument("--require-clang", action="store_true")
    parser.add_argument("--only", choices=["clang", "gcc"])
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--print-unit", help="print the unit of a case key")
    args = parser.parse_args()
    if args.gcc and not args.cc1:
        args.cc1 = subprocess.run([args.gcc, "-print-prog-name=cc1"], capture_output=True, text=True,
                                  check=True).stdout.strip()
    if args.only != "gcc" and not Path(args.clang).exists():
        if args.require_clang:
            raise SystemExit("no Clang at %s" % args.clang)
        print("skipping: no %s" % args.clang)
        return 0
    units = list(cases())
    if args.print_unit:
        sys.stdout.write(dict(units)[args.print_unit])
        return 0
    old = [line for line in (FIXTURE.read_text().splitlines() if FIXTURE.exists() else [])
           if line.startswith(("clang ", "gcc "))]
    lines = []
    with tempfile.TemporaryDirectory(prefix="bcc-convention-landing-") as name:
        work = Path(name)
        if args.only != "gcc":
            lines += measure_clang(args.clang, units, work)
        else:
            lines += [line for line in old if line.startswith("clang ")]
        if args.only != "clang":
            if not args.cc1:
                raise SystemExit("pass --cc1 or --gcc")
            lines += measure_gcc(args.cc1, units, work)
        else:
            lines += [line for line in old if line.startswith("gcc ")]
    header = ["# Generated by scripts/convention_landing.py; do not edit.",
              "# `prelude SPECIFIER` and `witnesses CONVENTION SPECIFIER SHAPE`, each with its",
              "# lines (`> `); `declare CONVENTION SPELLING SPECIFIER SHAPE SLOT: DECLARATION`;",
              "# then `COMPILER TARGET CONVENTION SPELLING SPECIFIER SHAPE SLOT LANDING`.",
              "# A case's unit is its specifier's prelude, its declaration and the witnesses."]
    out = list(header)
    for name, (prelude, _, _) in BASES.items():
        out.append("prelude " + name)
        out += ["> " + line for line in prelude.splitlines()]
    seen = set()
    declarations = []
    for key, _, declaration, witnesses in parts():
        convention, _, base, shape, _ = key.split(" ")
        if (convention, base, shape) not in seen:
            seen.add((convention, base, shape))
            out.append("witnesses %s %s %s" % (convention, base, shape))
            out += ["> " + line for line in witnesses.splitlines()]
        declarations.append("declare %s: %s" % (key, declaration))
    text = "\n".join(out + declarations + sorted(lines)) + "\n"
    if args.check:
        current = FIXTURE.read_text() if FIXTURE.exists() else ""
        if current != text:
            print("%s is out of date; run scripts/convention_landing.py --write" % FIXTURE.relative_to(ROOT))
            return 1
        print("checked %d cases" % len(lines))
        return 0
    if args.write:
        FIXTURE.write_text(text)
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
