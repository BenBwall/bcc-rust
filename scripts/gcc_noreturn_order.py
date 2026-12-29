"""Record whether GCC 14 makes a function `noreturn` when the declarations
that name it also write an attribute `noreturn` excludes, case by case.

GCC applies a declaration's attributes one by one and ignores one that
conflicts with one already applied to the declaration or to an earlier
declaration of the same function ("ignoring attribute 'X' because it
conflicts with attribute 'Y'", `-Wattributes`). `noreturn` excludes and is
excluded by `const`, `pure`, `returns_twice`, `malloc`, `alloc_size`,
`alloc_align` and `warn_unused_result` (GCC manual, "Common Function
Attributes"); which one wins depends on the order GCC applies the lists in,
which is not source order. Each case writes `noreturn` and one or two of
those attributes, each at one of these positions:

- `lead`: a standard `[[gnu::]]` list starting the declaration;
- `std`: a standard `[[noreturn]]` (`noreturn` only);
- `keyword`: `_Noreturn` (`noreturn` only);
- `g1`, `g2`, `g3`: a GNU list in the declaration specifiers before
  `extern`, between `extern` and the type specifier, and after it;
- `rstar`, `istar`: a GNU list after the `*` of a pointer result nearest the
  function declarator, and after the inner `*` of `char **`;
- `post`: a GNU list after the declarator;
- `earlier`, `later`: an earlier or later file-scope declaration with the
  list after its declarator;
- `block`: an earlier block-scope declaration with the list after its
  declarator;

two attributes at one position both in that order, over a `void`, `int` and
`char **` result. The two-attribute cases cover every pair of positions with
each excluding attribute; the three-attribute cases are a fixed sample. The
`extra.` cases write shapes the positions do not (a list after the `*` of a
result that points to a function, standard lists in type positions, a
qualifier or `inline` between lists); the `class.` cases tell which other
attributes GCC keeps as the declaration's own, which decides whether it
checks the type's; the `copy.` cases copy from and onto each shape.

The witness is the code: `int h(int n) { f(n); return 42; }` keeps its
`42` at `-O2` (`-S`) only when the call returns. GCC's `-Wattributes`
warnings and its "previous declaration here" notes are recorded with their
lines and columns, and the generator checks the warnings against the
witness: a case where GCC warns that it ignores every `noreturn` attribute
written yet drops the code, or applies one yet keeps it, fails the
generator.

`tests/fixtures/semantic/gcc-noreturn-order.list` holds the cases with GCC
14's verdicts and warnings; `tests/integration/gcc_noreturn_order.rs`
requires bcc's GCC identity to give every case the same code and the same
conflict warnings. `--write` regenerates the file, `--check` compares it;
both need a GCC 14 driver (`--gcc`).
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import random
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "gcc-noreturn-order.list"
OPTIONS = ["-std=gnu2x", "-O2", "-fcf-protection=none", "-fdiagnostics-plain-output", "-S", "-o", "-",
           "-x", "c", "-"]

# The attributes `noreturn` excludes, as written.
EXCLUDERS = ["const", "pure", "returns_twice", "malloc", "alloc_size(1)", "alloc_align(1)",
             "warn_unused_result"]
# The result types, and the base and stars each writes.
RESULTS = {"void": ("void", 0), "int": ("int", 0), "pointer": ("char", 2)}
POSITIONS = ["lead", "std", "keyword", "g1", "g2", "g3", "rstar", "istar", "post", "earlier", "later",
             "block"]
NORETURN_ONLY = {"std", "keyword"}
STAR = {"rstar", "istar"}
USE = "int h(int n) { f(n); return 42; }\n"


def unit(result, written):
    """The unit declaring `f` with `result` and the attributes `written`, a
    list of (attribute, position) in source order within a position."""
    base, stars = RESULTS[result]
    at = {position: [a for a, p in written if p == position] for position in POSITIONS}

    def gnu(position):
        return "".join(f"__attribute__(({a})) " for a in at[position])

    def postfix(position):
        return "".join(f" __attribute__(({a}))" for a in at[position])

    plain = base + " " + "*" * stars + "f(int)"
    lines = []
    if at["earlier"]:
        lines.append(f"extern {plain}{postfix('earlier')};")
    if at["block"]:
        lines.append(f"void b(void) {{ extern {plain}{postfix('block')}; }}")
    head = ""
    standard = ["noreturn"] * len(at["std"]) + ["gnu::" + a for a in at["lead"]]
    if at["std"] and at["lead"]:
        # The order between the two standard positions.
        standard = ["noreturn" if p == "std" else "gnu::" + a for a, p in written if p in ("std", "lead")]
    if standard:
        head = "".join(f"[[{a}]] " for a in standard)
    if at["keyword"]:
        head += "_Noreturn "
    declarator = "f(int)"
    if stars:
        declarator = "*" + gnu("istar") + "*" + gnu("rstar") + declarator
    main = f"{head}{gnu('g1')}extern {gnu('g2')}{base} {gnu('g3')}{declarator}{postfix('post')};"
    lines.append(re.sub(r" +", " ", main))
    if at["later"]:
        lines.append(f"extern {plain}{postfix('later')};")
    return "\n".join(lines) + "\n" + USE


def pair_cases():
    """Every pair of positions for `noreturn` and each excluding attribute,
    over each result type."""
    for result in RESULTS:
        for excluder in EXCLUDERS:
            for p in POSITIONS:
                if p in STAR and result != "pointer":
                    continue
                for q in POSITIONS:
                    if q in NORETURN_ONLY or (q in STAR and result != "pointer"):
                        continue
                    orders = [[("noreturn", p), (excluder, q)]]
                    if p == q:
                        orders.append([(excluder, q), ("noreturn", p)])
                    for written in orders:
                        key = ".".join([result] + [f"{a.split('(')[0]}@{w}" for a, w in written])
                        yield key, unit(result, written)


def triple_cases():
    """A fixed sample of `noreturn` with two excluding attributes."""
    rng = random.Random(14)
    seen = set()
    general = [p for p in POSITIONS if p not in NORETURN_ONLY]
    while len(seen) < 600:
        result = rng.choice(list(RESULTS))
        allowed = [p for p in general if result == "pointer" or p not in STAR]
        first, second = rng.sample(EXCLUDERS, 2)
        written = [("noreturn", rng.choice(allowed + ["std", "keyword"])), (first, rng.choice(allowed)),
                   (second, rng.choice(allowed))]
        rng.shuffle(written)
        key = ".".join([result] + [f"{a.split('(')[0]}@{w}" for a, w in written])
        if key in seen:
            continue
        seen.add(key)
        yield key, unit(result, written)


def extra_cases():
    """Shapes the positions above do not write: a list after the `*` of a
    result that points to a function, beside a qualifier, and lists split
    by a qualifier or a second storage-class-like specifier."""
    yield "extra.function_pointer_result", (
        "void * const __attribute__((noreturn)) (* f(int))(void);\n" + USE)
    yield "extra.function_pointer_result_const", (
        "__attribute__((const)) void * const __attribute__((noreturn)) (* f(int))(void);\n" + USE)
    yield "extra.star_const", "char * const __attribute__((noreturn)) f(int) __attribute__((malloc));\n" + USE
    yield "extra.inner_and_result", (
        "char * __attribute__((noreturn)) * __attribute__((pure, noreturn)) f(int);\n" + USE)
    yield "extra.one_list", "__attribute__((const, noreturn)) int f(int);\n" + USE
    yield "extra.one_list_reversed", "__attribute__((noreturn, const)) int f(int);\n" + USE
    yield "extra.qualifier_split", "__attribute__((const)) const __attribute__((noreturn)) int f(int);\n" + USE
    yield "extra.inline_split", (
        "__attribute__((noreturn)) inline __attribute__((pure)) int f(int);\nint f(int);\n" + USE)
    yield "extra.copy_follow_up", (
        "__attribute__((const)) int s(int);\nint f(int) __attribute__((copy(s), noreturn));\n" + USE)
    yield "extra.std_lists", "[[gnu::const]] [[gnu::noreturn]] int f(int);\n" + USE
    yield "extra.std_lists_reversed", "[[gnu::noreturn]] [[gnu::const]] int f(int);\n" + USE
    yield "extra.std_one_list", "[[gnu::const, gnu::noreturn]] int f(int);\n" + USE
    yield "extra.std_after_specifier", "int [[gnu::noreturn]] f(int) __attribute__((const));\n" + USE
    yield "extra.std_after_name", "int f [[gnu::noreturn]] (int) __attribute__((const));\n" + USE
    yield "extra.std_after_function", "int f(int) [[gnu::noreturn]] __attribute__((const));\n" + USE
    yield "extra.std_const_after_function", "int f(int) [[gnu::const]] __attribute__((noreturn));\n" + USE
    yield "extra.std_result_after_function", (
        "int f(int) [[gnu::warn_unused_result]] __attribute__((noreturn));\n" + USE)
    yield "extra.std_const_after_specifier", "int [[gnu::const]] f(int) __attribute__((noreturn));\n" + USE
    yield "extra.std_result_after_specifier", (
        "int [[gnu::warn_unused_result]] f(int) __attribute__((noreturn));\n" + USE)
    yield "extra.neutral_hides_type", "int f(int) __attribute__((cold, warn_unused_result, noreturn));\n" + USE
    yield "extra.neutral_after", "int f(int) __attribute__((warn_unused_result, cold, noreturn));\n" + USE
    yield "extra.earlier_neutral", (
        "int f(int) __attribute__((nothrow));\nint f(int) __attribute__((warn_unused_result, noreturn));\n" + USE)
    yield "extra.array_result_pointer", "char (* __attribute__((noreturn)) f(int))[4] __attribute__((pure));\n" + USE
    yield "extra.function_pointer_postfix", (
        "void (* __attribute__((noreturn)) f(int))(void) __attribute__((const));\n" + USE)
    yield "extra.pointee_function_result", (
        "int (* __attribute__((warn_unused_result, noreturn)) f(int))(void);\n" + USE)
    yield "extra.passed_on_twice", (
        "void * __attribute__((alloc_size(1))) (* __attribute__((noreturn)) f(int n))(void);\n" + USE)
    yield "extra.passed_on_kept", (
        "void * __attribute__((noreturn)) (* __attribute__((alloc_size(1))) f(int n))(void);\n" + USE)
    yield "extra.staying_after_star", "void * __attribute__((unused, alloc_align(1), noreturn)) f(int);\n" + USE
    yield "extra.passing_after_star", "void * __attribute__((used, alloc_align(1), noreturn)) f(int);\n" + USE
    yield "extra.typedef_function_base", (
        "typedef int fn(void);\nfn * __attribute__((warn_unused_result, noreturn)) f(int);\n" + USE)
    # A declaration after the call: GCC gives the call the function's final
    # attributes, bcc its own rule where it reads the call.
    yield "extra.later_after_use", (
        "extern int f(int) __attribute__((returns_twice,noreturn));\n" + USE + "_Noreturn extern int f(int);\n")
    yield "extra.double_underscore", "__attribute__((__const__)) int f(int) __attribute__((__noreturn__));\n" + USE
    yield "extra.malloc_void_pointer", (
        "void *f(int) __attribute__((malloc));\nvoid * __attribute__((noreturn)) f(int);\n" + USE)


# Attributes GCC adds to a function declaration's own attributes, or to its
# type, or neither. Which matters: GCC checks a new attribute against the
# declaration's own attributes, and against its type's only while the
# declaration has none of its own (and an earlier declaration's type twice
# then), so that an unrelated declaration attribute before `noreturn` hides
# a `warn_unused_result` that would exclude it. Each `class.` case writes
# one ahead of `warn_unused_result` and `noreturn`: the call does not return
# exactly when GCC gave the declaration an attribute of its own.
CLASSIFIED = [
    "access(read_only, 2)", "aligned(16)", "alloc_align(1)", "alloc_size(1)", "artificial",
    "assume_aligned(16)", "cold", "const", "constructor", "deprecated", "destructor", "externally_visible",
    "flatten", "gnu_inline", "hot", "leaf", "malloc", "no_icf", "no_instrument_function",
    "no_profile_instrument_function", "no_reorder", "no_sanitize_address", "no_sanitize_undefined",
    "no_split_stack", "no_stack_limit", "no_stack_protector", "noclone", "noinline", "noipa", "nonnull",
    "nonnull(2)", "noplt", "nothrow", 'optimize("O1")', "patchable_function_entry(1)", "pure", "retain",
    "returns_nonnull", "returns_twice", 'section(".s")', "simd", "stack_protect", 'target("arch=x86-64")',
    "unused", "used", 'visibility("hidden")', 'warning("w")', "weak", 'zero_call_used_regs("skip")',
    "nocf_check", "indirect_return", "sysv_abi", "naked", "noinit", "nonstring", "packed",
    "may_alias", "vector_size(16)", "transparent_union", "cleanup(c)", "copy(c)", "unknown_attribute",
    "sentinel", 'fentry_name("e")', 'fentry_section("s")', "tainted_args",
    "fd_arg(1)", "expected_throw", "counted_by(n)", "noreturn",
]
CLASSIFIED_STANDARD = ["deprecated", "maybe_unused", "nodiscard", "noreturn", "reproducible",
                       "unsequenced", "gnu::cold", "gnu::warn_unused_result"]


def outside(attribute, family):
    """`outside.` for an attribute bcc's closed world does not hold there:
    one with arguments (but the allocation attributes naming an integer
    parameter), one GCC does not know, or `copy` after a `*`."""
    if attribute in ("alloc_size(1)", "alloc_align(1)"):
        return ""
    if "(" in attribute and not (family == "class" and attribute.startswith("copy(")):
        return "outside."
    return "outside." if attribute == "unknown_attribute" else ""


def class_cases():
    prelude = "void c(char **);\n"
    signature = "extern char **f(int n, char *p)"
    use = "int h(int n) { f(n, 0); return 42; }\n"
    for attribute in CLASSIFIED:
        key = outside(attribute, "class") + "class.gnu." + re.sub(r"\W+", "_", attribute).strip("_")
        yield key, (f"{prelude}{signature} __attribute__(({attribute})) __attribute__((warn_unused_result))"
                    f" __attribute__((noreturn));\n{use}")
    # The same after the `*` of the result: the call does not return
    # exactly when GCC passes the attribute on to the function among its
    # own (an attribute that needs a declaration), not when it stays on
    # the pointer type.
    for attribute in CLASSIFIED:
        key = outside(attribute, "pass") + "pass.gnu." + re.sub(r"\W+", "_", attribute).strip("_")
        yield key, (f"{prelude}extern char * * __attribute__(({attribute})) f(int n, char *p)"
                    f" __attribute__((warn_unused_result)) __attribute__((noreturn));\n{use}")
    for attribute in CLASSIFIED_STANDARD:
        # Only tracked attributes and `[[noreturn]]` lead a declaration
        # inside bcc's closed world.
        inside = attribute in ("noreturn", "gnu::warn_unused_result")
        key = ("" if inside else "outside.") + "class.std." + re.sub(r"\W+", "_", attribute).strip("_")
        yield key, f"{prelude}[[{attribute}]] [[gnu::warn_unused_result]] [[gnu::noreturn]] {signature};\n{use}"


# GCC's `copy` from a function applies what GCC applied to it, at the
# place of the `copy`, through the same exclusions (`handle_copy_attribute`):
# `copy.` cases copy from a source declared with `noreturn`, an attribute it
# excludes or both, onto a destination that writes others before or after.
COPY_SOURCES = {
    "noreturn": "__attribute__((noreturn)) {r}s(int);",
    "keyword": "_Noreturn {r}s(int);",
    "std": "[[noreturn]] {r}s(int);",
    "const": "__attribute__((const)) {r}s(int);",
    "noreturn_const": "__attribute__((noreturn, const)) {r}s(int);",
    "const_noreturn": "__attribute__((const, noreturn)) {r}s(int);",
    "result": "__attribute__((warn_unused_result)) {r}s(int);",
    "pure": "__attribute__((pure)) {r}s(int);",
    "malloc": "__attribute__((malloc)) {r}s(int);",
    "redeclared": "{r}s(int) __attribute__((const));\n{r}s(int) __attribute__((noreturn));",
    "cold": "__attribute__((cold)) {r}s(int);",
    "alloc_size": "__attribute__((alloc_size(1))) {r}s(int);",
    "result_pointer": "char * * __attribute__((noreturn)) s(int);",
}
COPY_DESTINATIONS = {
    "plain": "{r}f(int) __attribute__((copy(s)));",
    "then_noreturn": "{r}f(int) __attribute__((copy(s), noreturn));",
    "noreturn_then": "{r}f(int) __attribute__((noreturn, copy(s)));",
    "const_then": "{r}f(int) __attribute__((const, copy(s)));",
    "then_const": "{r}f(int) __attribute__((copy(s), const));",
    "leading": "__attribute__((copy(s))) {r}f(int) __attribute__((noreturn));",
    "earlier_const": "{r}f(int) __attribute__((const));\n{r}f(int) __attribute__((copy(s)));",
    "result_then": "{r}f(int) __attribute__((warn_unused_result, copy(s)));",
    "then_result": "{r}f(int) __attribute__((copy(s), warn_unused_result));",
    "leading_alone": "__attribute__((copy(s))) {r}f(int);",
}


def copy_cases():
    for result, written in (("int", "int "), ("pointer", "char **")):
        for source, source_text in COPY_SOURCES.items():
            if source == "result_pointer" and result != "pointer":
                continue
            for destination, destination_text in COPY_DESTINATIONS.items():
                yield (f"copy.{result}.{source}.{destination}",
                       source_text.format(r=written) + "\n" + destination_text.format(r=written) + "\n" + USE)


# The `extra.` shapes bcc's closed world leaves to its own rule (a
# parenthesized declarator, an array, a standard list after a specifier, the
# name or the parameters, `inline`, a typedef of a function type).
OUTSIDE_EXTRAS = {
    "function_pointer_result", "function_pointer_result_const", "inline_split", "std_after_specifier",
    "std_after_name", "std_after_function", "std_const_after_function", "std_result_after_function",
    "std_const_after_specifier", "std_result_after_specifier", "array_result_pointer",
    "function_pointer_postfix", "pointee_function_result", "passed_on_twice", "passed_on_kept",
    "typedef_function_base",
}


def outside_cases():
    """Shapes outside bcc's closed world, where bcc keeps its own rule and
    gives no conflict warning: the reviewer's reproducers and their kin."""
    yield "paren", "extern int (__attribute__((noreturn)) f)(int) __attribute__((pure));\n" + USE
    yield "paren_result", "extern char *__attribute__((noreturn)) (__attribute__((warn_unused_result)) f)(int);\n" + USE
    yield "std_name_after_pointer", (
        "extern char * __attribute__((__noreturn__)) f [[gnu::alloc_size(1)]](int n);\n" + USE)
    yield "std_after_parameters", "extern char * __attribute__((noreturn)) f (int n) [[gnu::pure]];\n" + USE
    yield "std_noreturn_after_parameters", "extern int f(int n) [[noreturn]];\n" + USE
    yield "typeof_result_pointer", (
        "extern int *__attribute__((noreturn)) source(int);\nextern __typeof__(source) f;\n" + USE)
    yield "typeof_noreturn", "extern void source(int) __attribute__((noreturn));\nextern __typeof__(source) f;\n" + USE
    yield "typedef_result", (
        "typedef int I;\nextern I f(int) __attribute__((const, noreturn));\n" + USE)
    yield "static_leaf", (
        "static int f(int) __attribute__((leaf, warn_unused_result, noreturn));\n"
        "static int f(int n) { return n; }\n" + USE)
    yield "alloc_size_invalid", "extern char *f(int) __attribute__((alloc_size(2),noreturn));\n" + USE
    yield "alloc_align_pointer", (
        "extern char *f(char *) __attribute__((alloc_align(1),noreturn));\n"
        "int h(char *p) { f(p); return 42; }\n")
    yield "definition", (
        "extern int f(int) __attribute__((const));\n__attribute__((noreturn)) int f(int n) { for (;;) (void)n; }\n"
        + USE)
    yield "werror", "extern int (__attribute__((warn_unused_result)) f [[noreturn]])(int);\n" + USE
    yield "with_arguments", "extern int f(int) __attribute__((section(\".s\"), warn_unused_result, noreturn));\n" + USE
    yield "asm_label", "extern int f(int) __asm__(\"g\") __attribute__((const, noreturn));\n" + USE


def cases():
    every = (list(pair_cases()) + list(triple_cases()) + list(extra_cases()) + list(class_cases())
             + list(copy_cases()))
    renamed = []
    for key, text in every:
        family, _, name = key.partition(".")
        if family == "extra" and name in OUTSIDE_EXTRAS:
            key = "outside." + key
        renamed.append((key, text))
    return renamed + [("outside." + key, text) for key, text in outside_cases()]


def measure(item):
    key, text = item
    out = subprocess.run([ARGS.gcc, *OPTIONS], input=text, capture_output=True, text=True,
                         env={**os.environ, "LC_ALL": "C"})
    if out.returncode != 0:
        return key, text, "rejected", []
    body = re.search(r"^h:\n(.*?)^\s*\.size\s+h,", out.stdout, re.S | re.M)
    if not body:
        FAILURES.append(f"{key}: no h in GCC's assembly")
        return key, text, "?", []
    verdict = "returns" if re.search(r"\$42\b", body.group(1)) else "noreturn"
    warnings = []
    for line in out.stderr.splitlines():
        m = re.match(r"<stdin>:(\d+):(\d+): warning: (.*) \[-Wattributes\]$", line)
        if m:
            warnings.append(f"{m.group(1)}:{m.group(2)} {m.group(3)}")
        m = re.match(r"<stdin>:(\d+):(\d+): note: (previous declaration here)$", line)
        if m:
            warnings.append(f"{m.group(1)}:{m.group(2)} note: {m.group(3)}")
    check(key, text, verdict, warnings)
    return key, text, verdict, warnings


IGNORED_NORETURN = re.compile(r"'(?:__)?noreturn(?:__)?' attribute (?:ignored|does not apply)"
                              r"|ignoring attribute '(?:__)?noreturn(?:__)?' because")


def check(key, text, verdict, warnings):
    """The witness and the warnings agree: GCC drops the code exactly when
    it applies a GNU `noreturn` written, which it warns it ignores
    otherwise. A `copy`, `_Noreturn` or `[[noreturn]]` decides without a
    warning, and the `class.` cases decide by the attribute they probe."""
    if ("_Noreturn" in text or "[[noreturn]]" in text or "copy(" in text
            or key.startswith(("class.", "pass.", "outside."))):
        return
    written = len(re.findall(r"\b(?:__)?noreturn(?:__)?\b", text))
    ignored = sum(1 for w in warnings if " note: " not in w and IGNORED_NORETURN.search(w))
    expected = "noreturn" if written > ignored else "returns"
    if verdict != expected:
        FAILURES.append(f"{key}: GCC {verdict}, its warnings say {expected}: {warnings}")


def render():
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = list(pool.map(measure, cases()))
    blocks = []
    for key, text, verdict, warnings in results:
        lines = "".join(f"note {w.replace(' note: ', ' ', 1)}\n" if " note: " in w else f"warning {w}\n"
                        for w in warnings)
        blocks.append(f"=== {key}\n{text}--- gcc\nverdict {verdict}\n{lines}")
    return "".join(blocks)


FAILURES = []
ARGS = None


def main():
    global ARGS
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--gcc", required=True, help="a GCC 14 driver for x86-64 Linux")
    ARGS = parser.parse_args()
    header = ("# Whether GCC 14 makes `f` noreturn beside the attributes noreturn excludes, case by case,\n"
              "# from scripts/gcc_noreturn_order.py (--write regenerates it);\n"
              "# tests/integration/gcc_noreturn_order.rs checks bcc against it.\n")
    text = header + render()
    if FAILURES:
        for failure in FAILURES:
            print(failure, file=sys.stderr)
        return 1
    if ARGS.check:
        if FIXTURE.read_text() != text:
            print(f"{FIXTURE.relative_to(ROOT)} differs from GCC 14's verdicts", file=sys.stderr)
            return 1
        print(f"checked {text.count('=== ')} noreturn cases against GCC 14")
        return 0
    FIXTURE.write_text(text)
    print(f"wrote {text.count('=== ')} noreturn cases")
    return 0


if __name__ == "__main__":
    sys.exit(main())
