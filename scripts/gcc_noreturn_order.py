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
checks the type's; the `copy.` cases copy from and onto each shape. The
`param.` cases write each parameter list bcc's world admits. The `walk.`
cases plant a declaration of `f` outside file scope at every field of the
syntax tree that can hold an expression, a type name or a statement: the
generator reads the fields from the syntax types under
`src/translation_phases/parsing/`, and fails when one has no plant in
`PLANTS` (or no reason in `UNREACHABLE`), so a new syntax field needs one.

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
both need a GCC 14 driver (`--gcc`) that answers `-print-prog-name=cc1`:
the builtin names come from its `cc1`.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import random
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "gcc-noreturn-order.list"
# bcc's own verdict for each `outside.` case (`--main-verdicts`), which the
# replay test holds bcc to there.
MAIN_VERDICTS = ROOT / "tests" / "fixtures" / "semantic" / "gcc-noreturn-order.outside"
BUILTIN_TABLE = (ROOT / "src" / "translation_phases" / "semantic_analysis" / "emission" / "noreturn"
                 / "gcc_builtins.rs")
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
    yield "builtin_malloc", "extern void * __attribute__((noreturn)) malloc(unsigned long);\n" + (
        "int h(int n) { malloc(n); return 42; }\n")
    yield "builtin_strchr", "extern char * __attribute__((noreturn)) strchr(const char *, int);\n" + (
        "int h(int n) { strchr(\"ab\", n); return 42; }\n")
    yield "builtin_abs", "extern int abs(int) __attribute__((const, noreturn));\n" + (
        "int h(int n) { abs(n); return 42; }\n")
    yield "builtin_prefixed", "extern void * __attribute__((noreturn)) __builtin_malloc(unsigned long);\n" + (
        "int h(int n) { __builtin_malloc(n); return 42; }\n")
    yield "std_reserved_noreturn", (
        "[[_Noreturn]] extern int f(int);\nextern int f(int) __attribute__((returns_twice));\n" + USE)
    yield "std_reserved_noreturn_result", (
        "[[___Noreturn__]] extern int f(int);\nextern int f(int) __attribute__((warn_unused_result));\n" + USE)
    yield "std_underscored_noreturn", "[[__noreturn__]] extern int f(int) __attribute__((const));\n" + USE
    yield "sibling_blocks", (
        "extern int *f(int);\nint h(int n) { { extern int *f(int) __attribute__((alloc_size(1))); } "
        "{ extern int *f(int) __attribute__((noreturn)); f(n); } return 42; }\n")
    yield "closed_block", (
        "extern int *f(int);\nvoid b(void) { extern int *f(int) __attribute__((alloc_size(1))); }\n"
        "int h(int n) { extern int *f(int) __attribute__((noreturn)); f(n); return 42; }\n")
    yield "volatile_result", "__attribute__((noreturn)) extern volatile int f(int) __attribute__((const));\n" + USE
    yield "restrict_pointer", "__attribute__((noreturn)) extern char * restrict f(int) __attribute__((malloc));\n" + USE
    yield "complex_result", "__attribute__((noreturn)) extern _Complex double f(int) __attribute__((const));\n" + USE
    yield "enum_parameter", (
        "enum E { E0 };\nint f(enum E) __attribute__((pure, noreturn));\nint h(void) { f(E0); return 42; }\n")
    yield "copy_rejected_own", (
        "extern void *g(int) __attribute__((const, noreturn));\n"
        "void *f(int n) __attribute__((alloc_size(1), copy(g), noreturn));\nint h(void) { f(1); return 42; }\n")
    yield "copy_source_order", (
        "extern void *g(int n) __attribute__((const, cold, noreturn));\n"
        "void * __attribute__((alloc_align(1))) f(int n) __attribute__((copy(g), noreturn));\n"
        "int h(void) { f(1); return 42; }\n")
    yield "copy_order_warning", (
        "extern void * __attribute__((const)) g(int n) __attribute__((returns_twice));\n"
        "void * __attribute__((alloc_align(1))) f(int n) __attribute__((copy(g)));\n"
        "int h(void) { f(1); return 42; }\n")
    yield "longjmp", (
        "typedef long jmp_buf[8];\nvoid longjmp(jmp_buf, int);\njmp_buf b;\n"
        "int h(void) { longjmp(b, 1); return 42; }\n")
    yield "asm_label", "extern int f(int) __asm__(\"g\") __attribute__((const, noreturn));\n" + USE
    yield "parameter_pointer_volatile", (
        "extern int f(int *volatile) __attribute__((const, noreturn));\nint h(void) { f(0); return 42; }\n")
    for pragma, text in (("optimize", '#pragma GCC optimize ("O2")\n'), ("target", '#pragma GCC target ("sse4.2")\n'),
                         ("push_optimize", '#pragma GCC push_options\n#pragma GCC optimize ("O1")\n'),
                         ("optimize_reset", '#pragma GCC optimize ("O1")\n#pragma GCC reset_options\n'),
                         ("optimize_after", None)):
        declaration = "char *f(int) __attribute__((warn_unused_result, noreturn));\n"
        if text is None:
            yield f"pragma_{pragma}", declaration + USE + '#pragma GCC optimize ("O2")\n'
        else:
            yield f"pragma_{pragma}", text + declaration + USE
    # bcc's `-E` of standard input returns to a file it never entered, a
    # marker GCC ignores, staying in the system header.
    yield "marker_misnested", (
        '# 1 "<stdin>"\n# 1 "/usr/include/stdc-predef.h" 1 3 4\n# 2 "<command line>" 2\n'
        "extern char *f(int) __attribute__((warn_unused_result, noreturn));\n" + USE)
    # A tab on a line `#line` renames: GCC counts its columns from the file
    # the presumed name finds.
    yield "marker_tab", (
        "#line 35\nextern int f(int) __attribute__((pure));\n\t extern int f(int) __attribute__((noreturn));\n"
        + USE)
    yield "weak_pragma", (
        "#pragma weak f\nextern char *f(int) __attribute__((alloc_size(1)));\n"
        "extern char *f(int) __attribute__((noreturn));\n" + USE)
    yield "weak_pragma_later", (
        "extern char *f(int) __attribute__((warn_unused_result));\n#pragma weak f\n"
        "extern char *f(int) __attribute__((noreturn));\n" + USE)
    yield "pragma_two_declarations", (
        '#pragma GCC optimize ("O2")\nchar *f(int) __attribute__((warn_unused_result, noreturn));\n'
        "char *f(int) __attribute__((warn_unused_result, noreturn));\n" + USE)
    yield "staying_earlier", (
        "extern char * __attribute__((unused, noreturn)) f(int);\n"
        "char * __attribute__((noreturn, alloc_align(1))) f(int);\n" + USE)
    yield "staying_later", (
        "extern char *f(int) __attribute__((noreturn));\n"
        "char * __attribute__((cold, alloc_align(1))) f(int) __attribute__((pure));\n" + USE)
    yield "type_attribute_earlier", (
        "extern int * __attribute__((noreturn, nonnull)) f(int);\n"
        "int * __attribute__((alloc_align(1), noreturn)) f(int) __attribute__((alloc_align(1)));\n" + USE)
    yield "macro_argument_lines", (
        "#define WRAP(d) d\nWRAP(int f(int)\n  __attribute__((noreturn, const)));\n" + USE)
    yield "macro_name_note", (
        "#define NAME f\nextern int NAME(int) __attribute__((const));\nextern int f(int) __attribute__((noreturn));\n"
        + USE)
    yield "macro_after_declarator", "#define END ;\nextern int f(int) __attribute__((noreturn, const)) END\n" + USE
    yield "parameter_pointer_atomic", (
        "extern int f(int *_Atomic) __attribute__((const, noreturn));\nint h(void) { f(0); return 42; }\n")


# Every basic type specifier spelling bcc's closed world admits, each of
# `result.` cases measured with `noreturn` and each excluded attribute.
BASIC_TYPES = [
    "void", "char", "signed char", "unsigned char", "short", "signed short", "unsigned short", "short int",
    "signed short int", "unsigned short int", "int", "signed int", "unsigned int", "signed", "unsigned", "long",
    "signed long", "unsigned long", "long int", "signed long int", "unsigned long int", "long long",
    "signed long long", "unsigned long long", "long long int", "signed long long int",
    "unsigned long long int", "float", "double", "long double", "_Bool",
]


def result_cases():
    """`noreturn` and each excluded attribute before and after each other,
    over every basic type and a pointer to it."""
    for base in BASIC_TYPES:
        name = base.replace(" ", "_")
        for pointer in (False, True):
            result = base + (" *" if pointer else " ")
            for excluder in EXCLUDERS:
                short = excluder.split("(")[0]
                yield (f"result.{name}{'.pointer' if pointer else ''}.noreturn_{short}",
                       f"__attribute__((noreturn)) extern {result}f(int) __attribute__(({excluder}));\n" + USE)
                yield (f"result.{name}{'.pointer' if pointer else ''}.{short}_noreturn",
                       f"__attribute__(({excluder})) extern {result}f(int) __attribute__((noreturn));\n" + USE)


def spelling_cases():
    """The reserved `__X__` spellings of the tracked attributes, beside the
    plain ones, which bcc's closed world admits."""
    for excluder in EXCLUDERS:
        short = excluder.split("(")[0]
        reserved = "__" + short + "__" + excluder[len(short):]
        for result in ("int ", "char *"):
            tag = "pointer" if "*" in result else "int"
            yield (f"spelling.{tag}.{short}.reserved_after",
                   f"__attribute__((noreturn)) extern {result}f(int) __attribute__(({reserved}));\n" + USE)
            yield (f"spelling.{tag}.{short}.reserved_noreturn",
                   f"__attribute__(({excluder})) extern {result}f(int) __attribute__((__noreturn__));\n" + USE)
            yield (f"spelling.{tag}.{short}.reserved_both",
                   f"__attribute__((__noreturn__)) extern {result}f(int) __attribute__(({reserved}));\n" + USE)



# The syntax tree's types (`src/translation_phases/parsing/`), whose fields
# the `walk.` cases plant a declaration in.
SYNTAX_FILES = [ROOT / "src" / "translation_phases" / "parsing" / name for name in
                ("syntax.rs", "declaration_syntax.rs", "extensions/gnu.rs", "extensions/msvc.rs",
                 "extensions/modern.rs")]


def split_top(body):
    """`body` split at the commas outside brackets."""
    parts, depth, current = [], 0, ""
    for c in body:
        depth += c in "{(<[" and 1 or 0
        depth -= c in "})>]" and 1 or 0
        if c == "," and depth == 0:
            parts.append(current)
            current = ""
        else:
            current += c
    return [part for part in parts + [current] if part.strip()]


def syntax_types():
    """Each `pub(crate)` struct and enum of the syntax tree, with its fields
    and its variants' fields as (`name`, type text)."""
    types = {}
    for path in SYNTAX_FILES:
        text = re.sub(r"#\[[^\]]*\]", "", re.sub(r"//[^\n]*", "", path.read_text()))
        for m in re.finditer(r"\bpub\(crate\)\s+(struct|enum)\s+(\w+)(?:<[^>{(]*>)?\s*([{(])", text):
            kind, name, opener = m.groups()
            end, depth = m.end(), 1
            while depth:
                depth += (text[end] in "{(<[") - (text[end] in "})>]")
                end += 1
            body = text[m.end():end - 1]
            fields = []
            if opener == "(":
                fields.append(("0", body))
            elif kind == "struct":
                fields += [(f.split()[-1], t) for f, t in (part.split(":", 1) for part in split_top(body)
                                                           if ":" in part)]
            else:
                for part in split_top(body):
                    variant, rest = re.match(r"\s*(\w+)\s*(.*)", part, re.S).groups()
                    rest = rest.strip()
                    if rest.startswith("("):
                        fields += [(f"{variant}.{k}", t) for k, t in enumerate(split_top(rest[1:-1]))]
                    elif rest.startswith("{"):
                        fields += [(f"{variant}.{f.strip()}", t) for f, t in
                                   (sub.split(":", 1) for sub in split_top(rest[1:-1]) if ":" in sub)]
            types[name] = fields
    return types


def syntax_positions():
    """Every field of a syntax type that can hold an expression, a type name
    or a statement, directly or through other syntax types, as
    `Type.field` (`Type.Variant.field` for an enum)."""
    types = syntax_types()
    carrying = {"Expression", "TypeName", "Statement"}

    def refers(text):
        return set(re.findall(r"\b([A-Z]\w*)\b", text)) & carrying

    while True:
        more = {name for name, fields in types.items() if any(refers(t) for _, t in fields)} - carrying
        if not more:
            break
        carrying |= more
    return [f"{name}.{field}" for name, fields in types.items() if name in carrying
            for field, text in fields if refers(text)]


# A declaration of `f` outside file scope, in a statement expression, in a
# constant expression, and in a type name.
E = "({ extern void f(int); 0; })"
K = "sizeof(({ extern void f(int); 0; }))"
T = "__typeof__(({ extern void f(int); 0; }))"
# A position the declaration cannot reach under GCC's identity, with why.
UNREACHABLE = {
    "ExternalDeclaration.Asm.0": "a file-scope asm takes no operands in GCC 14",
    "DirectDeclarator.AsmLabel.0": "an asm label is a string",
    "ExternalDeclaration.RecoveredDeclaration.0": "only after a syntax error, which refuses the unit",
    "ExternalDeclaration.RecoveredFunctionDefinition.0": "only after a syntax error, which refuses the unit",
    "StatementType.Seh.0": "MSVC structured exception handling, not under GCC's identity",
    "Seh.body": "MSVC structured exception handling, not under GCC's identity",
    "Seh.filter": "MSVC structured exception handling, not under GCC's identity",
    "Seh.handler": "MSVC structured exception handling, not under GCC's identity",
    "ExtendedType.ComplexInteger.0": "GNU `_Complex` integer types take basic integer specifiers only",
    "FunctionDefinition.declaration_list": ("C23 has no identifier lists, and GCC takes no statement expression "
                                            "in a declaration list"),
}
S = "struct S { int m[2]; };"
PLANTS = {
    "ExternalDeclaration.Declaration.0": "@file void k(int f);",
    "ExternalDeclaration.FunctionDefinition.0": f"{E};",
    "ConstantExpression.0": f"switch (a) {{ case {K}: return 1; }}",
    "FunctionDefinition.declaration_specifiers": f"{T} k(void) {{ return 0; }} (void)k();",
    "FunctionDefinition.declarator": f"int k(int p[{K}]) {{ return p[0]; }} (void)k;",
    "FunctionDefinition.body": f"int k(void) {{ return {E}; }} (void)k();",
    "BlockItem.FunctionDefinition.0": f"int k(void) {{ {E}; return 0; }} (void)k();",
    "BlockItem.Declaration.0": f"int x = {E}; (void)x;",
    "BlockItem.Statement.0": f"{E};",
    "ExpressionSlot.Selection.0": f"if (int x = {E}; x) return 1;",
    "ExpressionSlot.Parsed.0": f"if ({E}) return 1;",
    "ConstantExpressionSlot.Parsed.0": f"switch (a) {{ case {K}: return 1; }}",
    "Statement.kind": f"{E};",
    "StatementType.Asm.0": f"__asm__(\"\" : : \"r\"({E}));",
    "StatementType.ComputedGoto.0": f"void *p = &&l; goto *({E}, p); l:;",
    "StatementType.Attributed.0": f"[[]] {E};",
    "StatementType.Declaration.0": f"l: int x = {E}; (void)x; goto l2; l2:;",
    "StatementType.CaseRange.0": f"switch (a) {{ case 1 ... {K}: return 1; }}",
    "StatementType.Compound.items": f"{{ {E}; }}",
    "StatementType.Expression.0": f"{E};",
    "StatementType.If.condition_expression": f"if ({E}) return 1;",
    "StatementType.If.then_statement": f"if (a) {E};",
    "StatementType.If.else_statement": f"if (a) ; else {E};",
    "StatementType.Switch.condition_expression": f"switch ({E}) {{ default: ; }}",
    "StatementType.Switch.body_statement": f"switch (a) {{ default: {E}; }}",
    "StatementType.While.condition_expression": f"while ({E}) ;",
    "StatementType.While.body_statement": f"while (a) {{ {E}; break; }}",
    "StatementType.DoWhile.condition_expression": f"do ; while ({E});",
    "StatementType.DoWhile.body_statement": f"do {E}; while (0);",
    "StatementType.For.0": f"for ({E};;) break;",
    "StatementType.Return.0": f"if (a) return {E};",
    "StatementType.Label.1": f"l: {E}; goto m; m:;",
    "StatementType.Case.0": f"switch (a) {{ case {K}: ; }}",
    "StatementType.Case.1": f"switch (a) {{ case 0: {E}; }}",
    "StatementType.Default.0": f"switch (a) {{ default: {E}; }}",
    "SelectionHeader.declaration": f"if (int x = {E}; x) return 1;",
    "SelectionHeader.expression": f"if (int x = 1; {E}) return x;",
    "AttributedStatement.attributes": f"[[gnu::aligned({K})]];",
    "AttributedStatement.statement": f"[[]] {E};",
    "CaseRange.lower": f"switch (a) {{ case {K} ... 9: return 1; }}",
    "CaseRange.upper": f"switch (a) {{ case 1 ... {K}: return 1; }}",
    "CaseRange.statement": f"switch (a) {{ case 0 ... 1: {E}; }}",
    "ForStatement.initializer": f"for (int i = {E}; i < 1; i++) ;",
    "ForStatement.condition_expression": f"for (; {E};) ;",
    "ForStatement.iteration_expression": f"for (int i = 0; i < 1; i += 1 + {E}) ;",
    "ForStatement.body_statement": f"for (;;) {{ {E}; break; }}",
    "ForInitializer.Expression.0": f"for ({E};;) break;",
    "ForInitializer.Declaration.0": f"for (int i = {E}; i < 1; i++) ;",
    "Expression.kind": f"{E};",
    "ExpressionType.StatementExpression.0": f"(void){E};",
    "ExpressionType.Builtin.0": f"(void)__builtin_types_compatible_p({T}, int);",
    "ExpressionType.OmittedConditional.0": f"(void)({E} ?: 1);",
    "ExpressionType.Parenthesized.expression": f"(void)({E});",
    "ExpressionType.Conditional.0": f"(void)(a ? {E} : 0);",
    "ExpressionType.Binary.left_expression": f"(void)({E} + 1);",
    "ExpressionType.Binary.right_expression": f"(void)(1 + {E});",
    "ExpressionType.Unary.operand_expression": f"(void)-{E};",
    "ExpressionType.Call.function_expression": f"int (*p)(int) = 0; if (a) ({E}, p)(1);",
    "ExpressionType.Call.arguments": f"int k(int); if (a) k({E});",
    "ExpressionType.DirectMember.base_expression": f"{S} (void)({E}, (struct S){{0}}).m[0];",
    "ExpressionType.IndirectMember.base_expression": f"{S} struct S *p = 0; if (a) (void)({E}, p)->m[0];",
    "ExpressionType.CompoundLiteral.type_name": f"(void)({T}){{0}};",
    "ExpressionType.CompoundLiteral.initializer": f"(void)(int){{{E}}};",
    "ExpressionType.SizeofType.0": f"(void)sizeof({T});",
    "ExpressionType.SizeofExpr.0": f"(void)sizeof({E});",
    "ExpressionType.AlignofType.0": f"(void)_Alignof({T});",
    "ExpressionType.AlignofExpr.0": f"(void)__alignof__({E});",
    "ExpressionType.Countof.0": f"(void)_Countof(int[{K}]);",
    "ExpressionType.Generic.0": f"(void)_Generic({E}, int: 0);",
    "ExpressionType.Cast.target_type": f"(void)({T})0;",
    "ExpressionType.Cast.operand_expression": f"(void)(long){E};",
    "ConditionalExpression.condition_expression": f"(void)({E} ? 1 : 0);",
    "ConditionalExpression.then_expression": f"(void)(a ? {E} : 0);",
    "ConditionalExpression.else_expression": f"(void)(a ? 0 : {E});",
    "Declaration.assertion": f"_Static_assert({K}, \"\");",
    "Declaration.declaration_specifiers": f"{T} x = 0; (void)x;",
    "Declaration.init_declarators": f"int x = {E}; (void)x;",
    "InitDeclarator.declarator": f"int x[{K}]; (void)x;",
    "InitDeclarator.initializer": f"int x = {E}; (void)x;",
    "Initializer.kind": f"int x = {E}; (void)x;",
    "InitializerType.AssignmentExpression.0": f"int x = {E}; (void)x;",
    "InitializerType.InitializerList.0": f"int x[1] = {{ {E} }}; (void)x;",
    "BracedInitializerList.elements": f"int x[1] = {{ {E} }}; (void)x;",
    "InitializerElement.designation": f"int x[9] = {{ [{K}] = 1 }}; (void)x;",
    "InitializerElement.initializer": f"int x[1] = {{ [0] = {E} }}; (void)x;",
    "Designation.designators": f"int x[9] = {{ [{K}] = 1 }}; (void)x;",
    "Designator.kind": f"int x[9] = {{ [{K}] = 1 }}; (void)x;",
    "DesignatorType.Range.0": f"int x[9] = {{ [0 ... {K}] = 1 }}; (void)x;",
    "DesignatorType.Array.0": f"int x[9] = {{ [{K}] = 1 }}; (void)x;",
    "RangeDesignator.lower": f"int x[9] = {{ [{K} ... 8] = 1 }}; (void)x;",
    "RangeDesignator.upper": f"int x[9] = {{ [0 ... {K}] = 1 }}; (void)x;",
    "TypeSpecifiers.Extended.0": f"{T} x = 0; (void)x;",
    "TypeSpecifiers.StructOrUnion.0": f"struct {{ int m[{K}]; }} s; (void)s;",
    "TypeSpecifiers.Enum.0": f"enum {{ A = {K} }} e = A; (void)e;",
    "StructOrUnionSpecifier.attributes": f"struct __attribute__((aligned({K}))) {{ int m; }} s; (void)s;",
    "StructOrUnionSpecifier.struct_declaration_list": f"struct {{ int m[{K}]; }} s; (void)s;",
    "StructDeclaration.assertion": f"struct {{ int m; _Static_assert({K}, \"\"); }} s; (void)s;",
    "StructDeclaration.extensions": f"struct {{ _Alignas({K}) int m; }} s; (void)s;",
    "StructDeclaration.type_specifiers": f"struct {{ {T} m; }} s; (void)s;",
    "StructDeclaration.struct_declarator_list": f"struct {{ int m[{K}]; }} s; (void)s;",
    "StructDeclarator.attributes": f"struct {{ int m __attribute__((aligned({K}))); }} s; (void)s;",
    "StructDeclarator.declarator": f"struct {{ int m[{K}]; }} s; (void)s;",
    "StructDeclarator.bitfield_width": f"struct {{ int m : {K}; }} s; (void)s;",
    "EnumSpecifier.underlying_type": f"enum : {T} {{ A }} e = A; (void)e;",
    "EnumSpecifier.attributes": f"enum __attribute__((aligned({K}))) {{ A }} e = A; (void)e;",
    "EnumSpecifier.enumeration_list": f"enum {{ A = {K} }} e = A; (void)e;",
    "Enumerator.attributes": f"enum {{ A __attribute__((vector_size({K}))) = 1 }} e = A; (void)e;",
    "Enumerator.expression": f"enum {{ A = {K} }} e = A; (void)e;",
    "DeclarationSpecifiers.extensions": f"_Alignas({K}) int x = 0; (void)x;",
    "DeclarationSpecifiers.type_specifiers": f"{T} x = 0; (void)x;",
    "PointerDeclarator.levels": f"int *__attribute__((aligned({K}))) p = 0; (void)p;",
    "PointerLevel.attributes": f"int *__attribute__((aligned({K}))) p = 0; (void)p;",
    "Declarator.pointer": f"int *__attribute__((aligned({K}))) p = 0; (void)p;",
    "Declarator.kind": f"int x[{K}]; (void)x;",
    "DirectDeclarator.Attributes.0": f"int x __attribute__((aligned({K}))) = 0; (void)x;",
    "DirectDeclarator.Parenthesized.0": f"int (x)[{K}]; (void)x;",
    "DirectDeclarator.Array.assignment_expression": f"int x[{K}]; (void)x;",
    "DirectDeclarator.Function.parameter_list": f"int k(int p[{K}]); (void)k;",
    "ParenthesizedDeclarator.declarator": f"int (x[{K}]); (void)x;",
    "ParameterDeclaration.declaration_specifiers": f"int k({T} p); (void)k;",
    "ParameterDeclaration.declarator": f"int k(int p[{K}]); (void)k;",
    "TypeName.declaration_specifiers": f"(void)sizeof({T});",
    "TypeName.declarator": f"(void)sizeof(int[{K}]);",
    "Asm.operands": f"__asm__(\"\" : : \"r\"({E}));",
    "AsmOperand.expression": f"__asm__ goto(\"\" : : \"r\"({E}) : : l); l:;",
    "Builtin.operands": f"(void)__builtin_types_compatible_p({T}, int);",
    "Builtin.members": f"{S} (void)__builtin_offsetof(struct S, m[{E}]);",
    "OffsetMember.Index.0": f"{S} (void)__builtin_offsetof(struct S, m[{E}]);",
    "SyntaxOperand.Expression.0": f"__typeof__({E}) x = 0; (void)x;",
    "SyntaxOperand.Type.0": f"__typeof__(int[{K}]) x; (void)x;",
    "ExtendedType.Atomic.0": f"_Atomic({T}) x = 0; (void)x;",
    "ExtendedType.Typeof.operand": f"__typeof__({E}) x = 0; (void)x;",
    "ExtendedType.BitInt.width": f"_BitInt({K}) x = 0; (void)x;",
    "SpecifierExtension.kind": f"_Alignas({K}) int x = 0; (void)x;",
    "SpecifierExtensionKind.Alignment.0": f"_Alignas({K}) int x = 0; (void)x;",
    "SpecifierExtensionKind.Attributes.0": f"int __attribute__((aligned({K}))) x = 0; (void)x;",
    "AttributeSpecifier.arguments": f"int __attribute__((aligned({K}))) x = 0; (void)x;",
    "AttributeArgument.expression": f"int x [[gnu::aligned({K})]] = 0; (void)x;",
    "GenericSelection.controlling": f"(void)_Generic({E}, int: 0);",
    "GenericSelection.associations": f"(void)_Generic(0, default: {E});",
    "GenericAssociation.type_name": f"(void)_Generic(0L, {T}: 0, default: 1);",
    "GenericAssociation.expression": f"(void)_Generic(0, default: {E});",
    "StaticAssertion.expression": f"_Static_assert({K}, \"\");",
}


def walk_cases():
    """A declaration of `f` outside file scope at every position of the
    syntax tree that can hold one: GCC links it its own way, so `f` lies
    outside bcc's world wherever it stands. The positions come from the
    syntax types; one without a plant, or a plant for a position the types
    no longer have, fails the generator."""
    positions = syntax_positions()
    missing = sorted(set(positions) - set(PLANTS) - set(UNREACHABLE))
    stale = sorted((set(PLANTS) | set(UNREACHABLE)) - set(positions))
    if missing or stale:
        FAILURES.append(f"walk positions without a plant: {missing}; plants without a position: {stale}")
    head = "void f(int) __attribute__((const, noreturn));\n"
    for position in positions:
        plant = PLANTS.get(position)
        if plant is None:
            continue
        if plant.startswith("@file "):
            yield f"walk.{position}", head + plant[len("@file "):] + "\n" + USE
        else:
            yield f"walk.{position}", head + "int g(int a) {\n  " + plant + "\n  return 0;\n}\n" + USE


# Parameter lists: (name, list, arguments of the call, the index of an
# integer parameter for `alloc_size` and `alloc_align`).
PARAMETERS = [
    ("void", "(void)", "", None), ("empty", "()", "", None), ("variadic", "(int, ...)", "n", 1),
    ("variadic_only", "(...)", "n", None), ("named", "(int n)", "n", 1), ("const", "(const int)", "n", 1),
    ("volatile", "(volatile int)", "n", 1), ("atomic", "(_Atomic int)", "n", 1),
    ("const_volatile", "(const volatile int)", "n", 1), ("restrict", "(char *restrict, int)", "0, n", 2),
    ("const_pointer", "(const char *, int)", "0, n", 2), ("pointer_const", "(char *const, int)", "0, n", 2),
    ("two", "(int, long)", "n, n", 2), ("double", "(double, int)", "n, n", 2), ("bool", "(_Bool, int)", "n, n", 2),
    ("unsigned_long", "(unsigned long)", "n", 1),
]


def parameter_cases():
    """`noreturn` and each excluded attribute before and after each other,
    over each parameter list bcc's world admits."""
    for name, parameters, arguments, index in PARAMETERS:
        for result in ("int ", "char *"):
            tag = "pointer" if "*" in result else "int"
            for excluder in EXCLUDERS:
                short = excluder.split("(")[0]
                if "(" in excluder:
                    if index is None:
                        continue
                    excluder = f"{short}({index})"
                use = f"int h(int n) {{ f({arguments}); return 42; }}\n"
                yield (f"param.{name}.{tag}.noreturn_{short}",
                       f"__attribute__((noreturn)) extern {result}f{parameters} __attribute__(({excluder}));\n" + use)
                yield (f"param.{name}.{tag}.{short}_noreturn",
                       f"__attribute__(({excluder})) extern {result}f{parameters} __attribute__((noreturn));\n" + use)



# The model, whose attribute lists the `imply.` cases cross with the
# type-kept attributes.
MODEL = ROOT / "src" / "translation_phases" / "semantic_analysis" / "emission" / "noreturn" / "gcc_order.rs"
# The attributes GCC keeps on the function's type or the result's pointer,
# which change which of a declaration's attributes conflict.
TYPE_KEPT = ["warn_unused_result", "alloc_size(1)", "alloc_align(1)", "nonnull", "unused"]
# Attributes GCC 14 makes imply others before it applies the written ones
# (`noipa`: `noinline`, `noclone`, `no_icf`; `naked`: `noipa`), which bcc's
# world leaves out: the `outside.imply.` cases.
IMPLYING = ["noipa", "naked"]


def allow_listed():
    """The attribute names bcc's world admits besides the tracked ones, read
    from the model's `OWN_ATTRIBUTES`, `OTHER_ATTRIBUTES` and
    `STAYING_ATTRIBUTES`, by list."""
    text = MODEL.read_text()
    lists = {}
    for name in ("OWN_ATTRIBUTES", "OTHER_ATTRIBUTES", "STAYING_ATTRIBUTES"):
        m = re.search(rf"const {name}: &\[&str\] = &\[(.*?)\];", text, re.S)
        if not m:
            FAILURES.append(f"{name} not found in {MODEL.relative_to(ROOT)}")
        lists[name] = set(re.findall(r'"(\w+)"', m.group(1))) if m else set()
    return lists


def imply_declarations(attribute, kept, place, shape):
    """`f`'s declarations writing `attribute` at `place` beside the
    type-kept attribute `kept` and `noreturn`, as one or two declarations."""
    def declaration(lists):
        own = "".join(f" __attribute__(({a}))" for a in lists)
        if place == "specifier":
            return f"__attribute__(({attribute})) extern char *f(int){own};"
        if place == "star":
            return f"extern char * __attribute__(({attribute})) f(int){own};"
        return f"extern char *f(int) __attribute__(({attribute})){own};"
    plain = lambda lists: "extern char *f(int)" + "".join(f" __attribute__(({a}))" for a in lists) + ";"
    return {
        "kept_noreturn": [declaration([f"{kept}, noreturn"])],
        "noreturn_kept": [declaration([f"noreturn, {kept}"])],
        "earlier_kept": [declaration([kept]), plain(["noreturn"])],
        "later_noreturn": [plain([kept]), declaration(["noreturn"])],
    }[shape]


def imply_cases():
    """Each attribute bcc's world admits beside each type-kept attribute and
    `noreturn`, in each place and order, on one or two declarations: an
    attribute GCC gives other attributes by itself, or keeps where the
    model does not expect, shows here. A name added to the model's lists
    without these rows fails `--check`."""
    lists = allow_listed()
    names = sorted(lists["OWN_ATTRIBUTES"] | lists["OTHER_ATTRIBUTES"])
    for attribute in names + IMPLYING:
        for kept in TYPE_KEPT:
            if kept.split("(")[0] == attribute:
                continue
            for place in ("specifier", "after", "star"):
                for shape in ("kept_noreturn", "noreturn_kept", "earlier_kept", "later_noreturn"):
                    lines = imply_declarations(attribute, kept, place, shape)
                    # The shapes bcc's world leaves out: an attribute that
                    # implies others, a neutral attribute among the
                    # specifiers, and one GCC keeps off the declaration
                    # (on the type, or on the result's pointer) beside
                    # another declaration.
                    two = len(lines) > 1
                    off = (attribute in lists["OTHER_ATTRIBUTES"]
                           or (place == "star" and attribute in lists["STAYING_ATTRIBUTES"])
                           or kept.split("(")[0] in lists["OTHER_ATTRIBUTES"])
                    outside = attribute in IMPLYING or place == "specifier" or (two and off)
                    family = "outside.imply" if outside else "imply"
                    yield (f"{family}.{attribute}.{kept.split('(')[0]}.{place}.{shape}",
                           "\n".join(lines) + "\n" + USE)


# The attribute sets of the `matrix.` cases.
MATRIX_SETS = [(), ("const",), ("pure",), ("warn_unused_result",), ("alloc_size(1)",), ("alloc_align(1)",),
               ("const", "warn_unused_result"), ("const", "alloc_align(1)"), ("warn_unused_result", "alloc_align(1)"),
               ("cold",), ("cold", "warn_unused_result"), ("noreturn",), ("malloc",)]


def matrix_cases():
    """An incoming attribute after each set of attributes in its own list,
    with no earlier declaration or an earlier one with each set: which of
    the two declarations' conflicts GCC reports."""
    for incoming in ("noreturn", "alloc_size(1)", "alloc_align(1)", "warn_unused_result", "const", "malloc"):
        for earlier in [None] + MATRIX_SETS:
            for own in MATRIX_SETS:
                lines = []
                if earlier is not None:
                    lines.append("extern char *f(int)" + (f" __attribute__(({', '.join(earlier)}))" if earlier else "")
                                 + ";")
                lines.append(f"extern char *f(int) __attribute__(({', '.join(list(own) + [incoming])}));")
                tag = lambda names: "_".join(n.split("(")[0] for n in names) or "none"
                yield (f"matrix.{incoming.split('(')[0]}.{'single' if earlier is None else tag(earlier)}.{tag(own)}",
                       "\n".join(lines) + "\n" + USE)


# The options that decide the conflict warnings' severity, in GCC's
# order-sensitive reading, for the `severity.` cases.
SEVERITY_OPTIONS = ["-Werror", "-Wno-error=attributes", "-Werror=attributes", "-Wno-attributes", "-Wattributes",
                    "-w", "-Wno-error"]
SEVERITY_KINDS = {
    "own": "extern char *f(int) __attribute__((warn_unused_result, noreturn));\n",
    "earlier": "extern int f(int) __attribute__((noreturn));\nextern int f(int) __attribute__((warn_unused_result));\n",
}


def severity_cases():
    """Each ordered choice of up to three severity options, with a conflict
    within a declaration and one with an earlier declaration (its note), and
    the diagnostic pragmas under up to two of them: GCC's severity, count
    and exit status."""
    import itertools
    for size in range(4):
        for flags in itertools.permutations(SEVERITY_OPTIONS, size):
            tag = "_".join(f.lstrip("-").replace("=", "_") for f in flags) or "none"
            for kind, text in SEVERITY_KINDS.items():
                # `-Wno-unused-result` keeps GCC's warning at the call (not
                # this order's) out of the severity under `-Werror`.
                yield (f"severity.{kind}.{tag}", f"/* bcc-flags: -Wno-unused-result {' '.join(flags)} */\n" + text + USE)
    for pragma in ("ignored", "warning", "error"):
        for size in range(3):
            for flags in itertools.permutations(SEVERITY_OPTIONS, size):
                tag = "_".join(f.lstrip("-").replace("=", "_") for f in flags) or "none"
                yield (f"severity.pragma_{pragma}.{tag}",
                       f"/* bcc-flags: -Wno-unused-result {' '.join(flags)} */\n"
                       f"#pragma GCC diagnostic {pragma} \"-Wattributes\"\n" + SEVERITY_KINDS["own"] + USE)


# Conflicting declarations whose place a line marker or `#line` presumes,
# as in preprocessed (`.i`) input, bcc's own `-E` output among it.
MARKER_DECLARATIONS = {
    "own": "char *f(int) __attribute__((warn_unused_result, noreturn));\n",
    "earlier": "extern int f(int) __attribute__((noreturn));\nextern int f(int) __attribute__((warn_unused_result));\n",
    "indented": "   extern char *f(int)\n     __attribute__((warn_unused_result, noreturn));\n",
}
MARKERS = {
    "line_marker": ('# 1 "u.c"\n', ""),
    "line_directive": ('#line 100 "other.c"\n', ""),
    "line_number": ("#line 7\n", ""),
    "bcc_e": ('# 1 "pe.c"\n# 1 "/usr/include/stdc-predef.h" 1 3 4\n# 2 "<command line>" 2\n# 2 "pe.c"\n', ""),
    "gcc_e": ('# 0 "pe.c"\n# 0 "<built-in>"\n# 0 "<command-line>"\n# 1 "/usr/include/stdc-predef.h" 1 3 4\n'
              '# 0 "<command-line>" 2\n# 1 "pe.c"\n', ""),
    "system_header": ('# 1 "u.c"\n# 1 "s.h" 1 3\n', '# 2 "u.c" 2\n'),
    "system_header_warned": ('/* bcc-flags: -Wsystem-headers */\n# 1 "u.c"\n# 1 "s.h" 1 3\n', '# 2 "u.c" 2\n'),
    "user_header": ('# 1 "u.c"\n# 1 "h.h" 1\n', '# 2 "u.c" 2\n'),
}


def marker_cases():
    """Each conflict after each kind of line marker: GCC places the warning
    at the first token of the physical line, under the presumed file and
    line."""
    for marker, (before, after) in MARKERS.items():
        for kind, text in MARKER_DECLARATIONS.items():
            yield f"marker.{marker}.{kind}", before + text + after + USE

def cases():
    every = (list(result_cases()) + list(spelling_cases()) + list(pair_cases()) + list(triple_cases())
             + list(extra_cases()) + list(class_cases()) + list(copy_cases()) + list(parameter_cases())
             + list(walk_cases()) + list(matrix_cases()) + list(imply_cases()))
    renamed = []
    for key, text in every:
        family, _, name = key.partition(".")
        if family == "extra" and name in OUTSIDE_EXTRAS:
            key = "outside." + key
        # A function declared outside file scope, or a unit with a `copy`,
        # lies outside bcc's world.
        elif "@block" in key or "copy(" in text or family == "walk":
            key = "outside." + key
        renamed.append((key, text))
    return (renamed + list(pragma_cases()) + list(severity_cases()) + list(marker_cases())
            + [("outside." + key, text) for key, text in outside_cases()])


# Declarations GCC warns about, for the `pragma.` cases.
PRAGMA_DECLARATIONS = {
    "pure": "int f(int) __attribute__((noreturn, pure));",
    "earlier": "extern int f(int) __attribute__((const));\nextern int f(int) __attribute__((noreturn));",
    "pointer": "extern char * __attribute__((noreturn)) f(int) __attribute__((malloc));",
}
PRAGMAS = {
    "ignored": ("#pragma GCC diagnostic push\n#pragma GCC diagnostic ignored \"-Wattributes\"\n",
                "#pragma GCC diagnostic pop\n"),
    "error": ("#pragma GCC diagnostic push\n#pragma GCC diagnostic error \"-Wattributes\"\n",
              "#pragma GCC diagnostic pop\n"),
    "warning": ("#pragma GCC diagnostic error \"-Wattributes\"\n#pragma GCC diagnostic warning \"-Wattributes\"\n",
                ""),
    "popped": ("#pragma GCC diagnostic push\n#pragma GCC diagnostic ignored \"-Wattributes\"\n"
               "#pragma GCC diagnostic pop\n", ""),
    "after": ("", "#pragma GCC diagnostic ignored \"-Wattributes\"\n"),
}


def pragma_cases():
    """`#pragma GCC diagnostic` around declarations GCC warns about: GCC's
    state where the declaration stands decides silence, warning or error."""
    # Review 4's reproducer: the pragma pops after the use.
    yield "pragma.review", (
        "#pragma GCC diagnostic push\n#pragma GCC diagnostic ignored \"-Wattributes\"\n"
        "int f(void) __attribute__((noreturn, pure));\nint h(void) { f(); return 42; }\n"
        "#pragma GCC diagnostic pop\n")
    # Review 6's: after the first conflict made an error, GCC goes on.
    yield "pragma.errors_go_on", (
        "#pragma GCC diagnostic error \"-Wattributes\"\n"
        "char * __attribute__((pure, warn_unused_result)) f(int) __attribute__((const));\n"
        "__attribute__((alloc_align(1))) char *f(int) __attribute__((hot, malloc, pure));\n" + USE)
    for declaration, text in PRAGMA_DECLARATIONS.items():
        for pragma, (before, after) in PRAGMAS.items():
            yield f"pragma.{declaration}.{pragma}", before + text + "\n" + after + USE


def case_flags(text):
    """The command-line options a case names in its leading `/* bcc-flags:
    ... */` comment, which the replay test passes too."""
    m = re.match(r"/\* bcc-flags: (.*?) \*/\n", text)
    return m.group(1).split() if m else []


def measure(item):
    key, text = item
    options = OPTIONS[:-3] + case_flags(text) + OPTIONS[-3:]
    out = subprocess.run([ARGS.gcc, *options], input=text, capture_output=True, text=True,
                         env={**os.environ, "LC_ALL": "C"})
    if out.returncode != 0:
        # GCC's errors from `-Werror=attributes` (a pragma's `error`).
        errors = [f"{m.group(1)}:{m.group(2)} {m.group(3)}" for m in
                  re.finditer(r"[^:\n]*:(\d+):(\d+): error: (.*) \[-Werror=attributes\]$", out.stderr, re.M)]
        return key, text, "rejected", ["error " + error for error in errors]
    body = re.search(r"^h:\n(.*?)^\s*\.size\s+h,", out.stdout, re.S | re.M)
    if not body:
        FAILURES.append(f"{key}: no h in GCC's assembly")
        return key, text, "?", []
    verdict = "returns" if re.search(r"\$42\b", body.group(1)) else "noreturn"
    warnings = []
    for line in out.stderr.splitlines():
        m = re.match(r"[^:\n]*:(\d+):(\d+): warning: (.*) \[-Wattributes\]$", line)
        if m:
            warnings.append(f"{m.group(1)}:{m.group(2)} {m.group(3)}")
        m = re.match(r"[^:\n]*:(\d+):(\d+): note: (previous declaration here)$", line)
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
            or key.startswith(("class.", "pass.", "outside.", "pragma.", "severity.", "marker."))):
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
        lines = "".join(f"{w}\n" if w.startswith("error ") else
                        f"note {w.replace(' note: ', ' ', 1)}\n" if " note: " in w else f"warning {w}\n"
                        for w in warnings)
        blocks.append(f"=== {key}\n{text}--- gcc\nverdict {verdict}\n{lines}")
    return "".join(blocks)


# The options under which GCC 14 declares builtins it does not declare
# otherwise (the sanitizers' entry points, OpenMP's and OpenACC's runtime,
# profiling and coverage hooks): the builtin table is the union over them,
# kept outside bcc's world whatever options a compilation uses.
BUILTIN_OPTIONS = [
    [], ["-fsanitize=address"], ["-fsanitize=kernel-address"], ["-fsanitize=thread"], ["-fsanitize=undefined"],
    ["-fsanitize=leak"], ["-fsanitize=hwaddress"], ["-fsanitize=kernel-hwaddress"],
    ["-fsanitize=address", "-fsanitize=pointer-compare", "-fsanitize=pointer-subtract"],
    ["-fsanitize=float-divide-by-zero", "-fsanitize=float-cast-overflow"], ["-fsanitize-coverage=trace-pc"],
    ["-fsanitize-coverage=trace-cmp"], ["-fopenmp"], ["-fopenacc"], ["-fopenmp-simd"], ["-fgnu-tm"],
    ["-fprofile-arcs"], ["-fprofile-generate"], ["-ftest-coverage"], ["-fprofile-update=atomic", "-fprofile-arcs"],
    ["-fstack-protector-all"], ["-ftrapv"], ["-fcf-protection=full"], ["-finstrument-functions"],
    ["-fsplit-stack"], ["-pg"], ["-fsanitize=address", "-fsanitize-recover=address"],
    ["-fsanitize=undefined", "-fsanitize-trap=undefined"], ["-fsanitize=shadow-call-stack"],
]


def gcc_builtins(gcc):
    """The names GCC 14 declares as built-in functions under any of
    `BUILTIN_OPTIONS`: the candidates are the identifier-like strings in its
    `cc1`, and GCC confirms each one, under each option set, by its
    "built-in function 'X' declared as non-function" warning for `int X;`."""
    cc1 = subprocess.run([gcc, "-print-prog-name=cc1"], capture_output=True, text=True, check=True).stdout.strip()
    data = Path(cc1).read_bytes()
    found = set(m.decode() for m in re.findall(rb"(?<![A-Za-z0-9_])([A-Za-z_][A-Za-z0-9_]{2,})(?=\x00)", data))
    candidates = sorted(found | {name[len("__builtin_"):] for name in found if name.startswith("__builtin_")
                                 and len(name) > len("__builtin_")})
    batches = [(options, candidates[i:i + 400]) for options in BUILTIN_OPTIONS
               for i in range(0, len(candidates), 400)]

    def probe(item):
        options, batch = item
        text = "".join(f"int {name};\n" for name in batch)
        # In a directory of its own: coverage options leave a `.gcno` file.
        with tempfile.TemporaryDirectory() as directory:
            out = subprocess.run([gcc, "-std=gnu2x", "-fsyntax-only", "-fdiagnostics-plain-output", *options, "-x",
                                  "c", "-"], input=text, capture_output=True, text=True, cwd=directory,
                                 env={**os.environ, "LC_ALL": "C"})
        return re.findall(r"warning: built-in function '([A-Za-z0-9_]+)' declared as non-function", out.stderr)

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        names = sorted(set(name for batch in pool.map(probe, batches) for name in batch))
    if not {"malloc", "strchr", "__builtin_malloc", "abs", "__tsan_atomic32_load", "__asan_report_load1"} <= set(names):
        FAILURES.append("the builtin probe missed malloc, strchr, __builtin_malloc, abs or a sanitizer entry point")
    return names


def render_builtins(names):
    lines = ["//! The names GCC 14 declares as built-in functions, which carry attributes no",
             "//! declaration in the unit shows; generated by `scripts/gcc_noreturn_order.py`",
             "//! (`--write`), which takes the candidates from GCC's `cc1` and keeps those GCC",
             "//! reports as built-in under any option that adds builtins",
             "//! (`BUILTIN_OPTIONS`: the `-fsanitize=` kinds, `-fopenmp`, `-fopenacc`,",
             "//! profiling, coverage and instrumentation).", "",
             "/// GCC 14's built-in function names, sorted.",
             "pub(super) const GCC_BUILTINS: &[&str] = &["]
    lines += [f'    "{name}",' for name in names]
    lines += ["];", ""]
    return "\n".join(lines)


def write_main_verdicts(bcc):
    """Records bcc's verdict on each `outside.` case of the table, as the
    replay test reads it."""
    blocks = [b for b in FIXTURE.read_text().split("=== ")[1:] if b.startswith("outside.")]

    def verdict(block):
        key, rest = block.split("\n", 1)
        source = rest.split("--- gcc\n")[0]
        out = subprocess.run([bcc, "--target=x86_64-unknown-linux-gnu", "--compiler-identity=gcc", "-std=gnu2x",
                              "-O2", "-S", "--backend=native", "-o", "-", "--input", source],
                             capture_output=True, text=True, env={**os.environ, "NO_COLOR": "1"})
        body = out.stdout.split("\nh:\n")[1].split(".size\th,")[0] if "\nh:\n" in out.stdout else None
        if out.returncode or body is None:
            return f"{key} rejected"
        return f"{key} {'returns' if '$42' in body else 'noreturn'}"

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        rows = list(pool.map(verdict, blocks))
    MAIN_VERDICTS.write_text("# bcc's own verdict on each outside. case of gcc-noreturn-order.list, from\n"
                             "# scripts/gcc_noreturn_order.py --main-verdicts with a build of main.\n"
                             + "".join(row + "\n" for row in rows))
    print(f"wrote {len(rows)} verdicts")
    return 0


FAILURES = []
ARGS = None


def main():
    global ARGS
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--main-verdicts", metavar="BCC",
                      help="record bcc's own verdict on each `outside.` case with this bcc (a build of main)")
    parser.add_argument("--gcc", help="a GCC 14 driver for x86-64 Linux")
    ARGS = parser.parse_args()
    if ARGS.main_verdicts:
        return write_main_verdicts(ARGS.main_verdicts)
    if not ARGS.gcc:
        parser.error("--write and --check need --gcc")
    builtins = render_builtins(gcc_builtins(ARGS.gcc))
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
        if BUILTIN_TABLE.read_text() != builtins:
            print(f"{BUILTIN_TABLE.relative_to(ROOT)} differs from GCC 14's builtins", file=sys.stderr)
            return 1
        print(f"checked {text.count('=== ')} noreturn cases against GCC 14")
        return 0
    FIXTURE.write_text(text)
    BUILTIN_TABLE.write_text(builtins)
    print(f"wrote {text.count('=== ')} noreturn cases and {builtins.count(chr(10) + '    \"')} builtin names")
    return 0


if __name__ == "__main__":
    sys.exit(main())
