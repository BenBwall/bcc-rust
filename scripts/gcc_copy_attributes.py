"""Measure which attributes GCC 14's `copy` attribute transfers from a
function to a function, from a variable to a variable, and from a variable
to a structure member.

Every attribute GCC 14 knows on x86-64 Linux (`catalog/gcc.rs`) is written,
with a valid argument list, on a source declaration of a shape GCC takes it
on: a probe of the attribute alone on the source must compile without a
word about the attribute and `__builtin_has_attribute` must find it there.
The shapes and argument lists are tried in order (`SHAPES`, `ARGUMENTS`,
`ALTERNATIVES`). An attribute no shape suits must be listed, with the
reason, in `NOT_APPLICABLE` (GCC ignores it on that kind, or on this
target), and an attribute GCC cannot be asked about in `UNMEASURED`; the
script fails on any other, and on a listed one a shape suits. Then `copy`
names the source on a destination of the kind, and the attribute is:

- copied, when the destination has it (`__builtin_has_attribute`);
- ignored, when GCC warns about it on the destination or rejects the copy;
- not copied otherwise.

GCC runs with `-fcf-protection=none` (`full` for `nocf_check`), so a
driver's default does not decide `nocf_check`. bcc's GCC identity applies
the copied attributes again on the destination, as written, and refuses a
copy carrying an ignored or unmeasured one; what `copy` then does, and the
layout it carries, is measured by effect (`scripts/gcc_copy_effects.py`).

`src/translation_phases/semantic_analysis/attributes/catalog/copy.rs`
holds the result between its `// gcc-copy:start` and `:end` markers.
`--write` rewrites it, `--check` compares it; both need a GCC 14 driver
(`--gcc`).
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

import attribute_type_positions

ROOT = Path(__file__).resolve().parent.parent
GCC_TABLE = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog" / "gcc.rs"
TABLE = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog" / "copy.rs"
START, END = "// gcc-copy:start\n", "// gcc-copy:end\n"
ARGUMENTS = dict(attribute_type_positions.ARGUMENTS)
ARGUMENTS.update({
    "aligned": "(16)", "alloc_size": "(1)", "nonnull": "", "format": "(printf, 2, 3)", "format_arg": "(2)",
    "section": '(".data.s")', "visibility": '("hidden")', "alias": '("defined")', "vector_size": "(16)",
    "mode": "(DI)", "cleanup": "(cl)", "tls_model": '("initial-exec")', "target": '("avx2")', "optimize": '("O2")',
    "warning": '("w")', "error": '("e")', "access": "(read_only, 2)", "sentinel": "", "assume_aligned": "(16)",
    "alloc_align": "(1)", "patchable_function_entry": "(2)", "zero_call_used_regs": '("all")',
    "strict_flex_array": "(1)", "regparm": "(2)", "ifunc": '("resolver")', "symver": '("f@V1")', "nonstring": "",
    "counted_by": "(n)", "designated_init": "", "scalar_storage_order": '("big-endian")', "hardbool": "(5, 10)",
    "strub": '("at-calls")', "target_clones": '("default", "avx2")', "warn_if_not_aligned": "(16)",
    "fd_arg": "(1)", "fd_arg_read": "(1)", "fd_arg_write": "(1)", "malloc": "", "unavailable": "",
    "deprecated": "", "simd": "", "no_sanitize": '("address")', "weakref": '("declared")',
    "null_terminated_string_arg": "(2)", "interrupt": "", "fentry_name": '("f")', "fentry_section": '(".s")',
    "indirect_branch": '("keep")', "function_return": '("keep")', "objc_nullability": '("nonnull")',
})
# Further argument lists for an attribute whose argument depends on the
# shape (an argument position, a pointer return).
ALTERNATIVES = {
    "format": ["(printf, 2, 3)", "(printf, 1, 2)"], "format_arg": ["(2)", "(1)"],
    "access": ["(read_only, 2)", "(read_only, 1)", "(read_only, 1, 2)"],
    "null_terminated_string_arg": ["(2)", "(1)"], "nonnull": ["", "(2)", "(1)"],
    "alias": ['("defined")', '("object")'], "weakref": ['("declared")', '("object")'], "aligned": ["(16)", ""],
}
PRELUDE = ("void cl(void *); int object; int declared(int); int defined(int x) { return x; }\n"
           "void *resolver(void);\n")
# Each kind's source shapes, the attribute at ATTR, with the destination
# `copy` names it on, and how `__builtin_has_attribute` names the
# destination. A shape starting LOCAL stands in a function's body.
SHAPES = {
    "FUNCTION": ("dst", [
        ("ATTR int src(int, const char *, ...);", "__attribute__((copy(src))) int dst(int, const char *, ...);"),
        ("ATTR char *src(const char *, unsigned long, ...);",
         "__attribute__((copy(src))) char *dst(const char *, unsigned long, ...);"),
        ("ATTR void *src(unsigned long, unsigned long);",
         "__attribute__((copy(src))) void *dst(unsigned long, unsigned long);"),
        ("ATTR int src(const char *, ...);", "__attribute__((copy(src))) int dst(const char *, ...);"),
        ("ATTR void src(void);", "__attribute__((copy(src))) void dst(void);"),
        ("ATTR int src(int x) { return x; }", "__attribute__((copy(src))) int dst(int);"),
        ("static int src(int) ATTR;", "__attribute__((copy(src))) static int dst(int);"),
        ("ATTR int src(int *, int *);", "__attribute__((copy(src))) int dst(int *, int *);"),
        ("ATTR inline int src(int x) { return x; }", "__attribute__((copy(src))) int dst(int);"),
        ("ATTR void src(void *);", "__attribute__((copy(src))) void dst(void *);"),
    ]),
    "VARIABLE": ("dst", [
        ("ATTR int src;", "__attribute__((copy(src))) int dst;"),
        ("ATTR char src[4];", "__attribute__((copy(src))) char dst[4];"),
        ("ATTR __thread int src;", "__attribute__((copy(src))) __thread int dst;"),
        ("ATTR int src = 1;", "__attribute__((copy(src))) int dst = 2;"),
        ("static int src ATTR;", "__attribute__((copy(src))) static int dst;"),
        ("ATTR int *src;", "__attribute__((copy(src))) int *dst;"),
        ("LOCAL ATTR int src;", "__attribute__((copy(src))) int dst;"),
        ("LOCAL ATTR char src[4];", "__attribute__((copy(src))) char dst[4];"),
        ("LOCAL static ATTR int src;", "static __attribute__((copy(src))) int dst;"),
        ("ATTR void (*src)(void);", "__attribute__((copy(src))) void (*dst)(void);"),
        ("ATTR int (*src)(const char *, ...);", "__attribute__((copy(src))) int (*dst)(const char *, ...);"),
        ("ATTR char *(*src)(const char *, unsigned long, ...);",
         "__attribute__((copy(src))) char *(*dst)(const char *, unsigned long, ...);"),
    ]),
    "MEMBER": ("t.m", [
        ("ATTR int src;", "struct T { char c; __attribute__((copy(src))) int m; } t;"),
        ("ATTR char src[4];", "struct T { char c; __attribute__((copy(src))) char m[4]; } t;"),
        ("ATTR __thread int src;", "struct T { char c; __attribute__((copy(src))) int m; } t;"),
        ("ATTR int src = 1;", "struct T { char c; __attribute__((copy(src))) int m; } t;"),
        ("static int src ATTR;", "struct T { char c; __attribute__((copy(src))) int m; } t;"),
        ("ATTR int *src;", "struct T { char c; __attribute__((copy(src))) int *m; } t;"),
        ("LOCAL ATTR int src;", "struct T { char c; __attribute__((copy(src))) int m; } t;"),
        ("LOCAL ATTR char src[4];", "struct T { char c; __attribute__((copy(src))) char m[4]; } t;"),
        ("ATTR void (*src)(void);", "struct T { char c; __attribute__((copy(src))) void (*m)(void); } t;"),
        ("ATTR int (*src)(const char *, ...);",
         "struct T { char c; __attribute__((copy(src))) int (*m)(const char *, ...); } t;"),
    ]),
}
# Attributes GCC 14 ignores, with its warning, wherever x86-64 Linux C
# declares a function or a variable, or that are no declaration's.
UNKNOWN_HERE = {
    "NSObject": "Objective-C", "objc_root_class": "Objective-C",
    "_Noreturn": "the keyword, not an attribute",
    "assume": "a statement's", "fallthrough": "a statement's", "copy": "measured through chains",
    "dllexport": "PE/COFF targets", "dllimport": "PE/COFF targets", "selectany": "PE/COFF targets",
    "shared": "PE/COFF targets", "cdecl": "32-bit x86", "stdcall": "32-bit x86", "fastcall": "32-bit x86",
    "thiscall": "32-bit x86", "sseregparm": "32-bit x86", "callee_pop_aggregate_return": "32-bit x86",
    "maybe_unused": "standard spelling only", "nodiscard": "standard spelling only",
    "target_version": "AArch64 and RISC-V", "vector_mask": "GCC-internal", "signed_bool_precision": "GCC-internal",
    "warn_unused": "C++ only", "designated_init": "a structure type's", "transparent_union": "a union type's",
    "scalar_storage_order": "a structure type's", "gcc_struct": "a structure type's", "ms_struct": "a structure type's",
    "warn_if_not_aligned": "a type's or member's", "strict_flex_array": "a member's",
    "unavailable": "naming the source is GCC's error, which bcc gives too",
}
FUNCTION_ONLY = {
    "access", "alloc_align", "alloc_size", "always_inline", "assume_aligned", "cf_check", "cold", "const",
    "constructor", "destructor", "error", "expected_throw", "fd_arg", "fd_arg_read", "fd_arg_write",
    "fentry_name", "fentry_section", "flatten", "force_align_arg_pointer", "format", "format_arg",
    "function_return", "gnu_inline", "hot", "ifunc", "indirect_branch", "indirect_return", "interrupt", "leaf",
    "malloc", "ms_abi", "ms_hook_prologue", "naked", "no_callee_saved_registers", "no_caller_saved_registers",
    "no_instrument_function", "no_profile_instrument_function", "no_sanitize_coverage", "no_split_stack",
    "no_stack_limit", "no_stack_protector", "nocf_check", "noclone", "noinline", "noipa", "nonnull", "noplt",
    "noreturn", "nothrow", "null_terminated_string_arg", "optimize", "pure", "regparm", "returns_nonnull",
    "returns_twice", "sentinel", "simd", "stack_protect", "strub", "sysv_abi", "tainted_args", "target",
    "target_clones", "transaction_callable", "transaction_may_cancel_outer", "transaction_pure",
    "transaction_safe", "transaction_unsafe", "volatile", "warn_unused_result", "warning", "zero_call_used_regs",
}
VARIABLE_ONLY = {
    "cleanup", "common", "nocommon", "noinit", "nonstring", "persistent", "tls_model", "uninitialized",
    "hardbool", "mode", "packed", "vector_size",
}
# Function attributes GCC 14 also takes on a pointer to a function, where
# `__builtin_has_attribute` sees them; on such a pointer GCC gives the
# others (`format`, `nonnull`, ...) to the pointee, where it cannot see
# them. bcc carries no copy from a variable holding a function type that
# carries anything: it refuses it (`copy.rs`, the closed-world rule).
POINTER_FUNCTION = {"const", "noreturn", "volatile"}
POINTEE = "a function's; on a pointer to one the pointee's, which __builtin_has_attribute cannot see"
NOT_APPLICABLE = {
    "FUNCTION": {name: reason for name, reason in UNKNOWN_HERE.items()}
    | {name: "a variable's" for name in VARIABLE_ONLY},
    "VARIABLE": dict(UNKNOWN_HERE) | {name: POINTEE for name in FUNCTION_ONLY - POINTER_FUNCTION}
    | {"artificial": "a function's", "packed": "a structure's or member's"},
    "MEMBER": dict(UNKNOWN_HERE) | {name: POINTEE for name in FUNCTION_ONLY - POINTER_FUNCTION}
    | {"artificial": "a function's", "packed": "a structure's or member's"},
}
# Attributes GCC 14 cannot be asked about on some kind: no probe of the
# source alone suits them (`__builtin_has_attribute` crashes on them or
# rejects them, or naming the source is an error). bcc refuses a copy
# carrying one where it is not measured.
UNMEASURED = {
    "no_address_safety_analysis": "GCC 14 crashes in __builtin_has_attribute",
    "no_sanitize": "GCC 14 crashes in __builtin_has_attribute",
    "no_sanitize_address": "GCC 14 crashes in __builtin_has_attribute",
    "no_sanitize_thread": "GCC 14 crashes in __builtin_has_attribute",
    "no_sanitize_undefined": "GCC 14 crashes in __builtin_has_attribute",
    "transaction_safe_dynamic": "GCC 14 crashes in __builtin_has_attribute",
    "transaction_wrap": "needs -fgnu-tm",
}
# Attributes `__builtin_has_attribute` cannot be asked about whose copy the
# effect list measures instead (`scripts/gcc_copy_effects.py`): GCC copies
# none of them.
BY_EFFECT = {
    "mode": "the effect list's shape.mode cases: GCC's sizes are the plain ones",
}


def compile_probe(text, name):
    """GCC's exit status, its lines about `name`, and the probe's values."""
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "probe.c"
        path.write_text(text)
        protection = "-fcf-protection=full" if name == "nocf_check" else "-fcf-protection=none"
        result = subprocess.run([ARGS.gcc, "-std=gnu17", protection, "-S", "-o", "-", str(path)],
                                capture_output=True, text=True, env={"LC_ALL": "C", "PATH": "/usr/bin:/bin"})
    about = [line for line in result.stderr.splitlines() if f"'{name}'" in line]
    value = lambda label: re.search(rf"^{label}(\.\d+)?:\n\s+\.long\s+1$", result.stdout, re.M) is not None
    return result.returncode, about, value


def program(source, destination, attribute, name, query):
    """A probe of `source` with `attribute`, and `destination` with its
    query when it is given."""
    queries = f"int hs = __builtin_has_attribute(src, {name});\n"
    if destination:
        queries += f"int hd = __builtin_has_attribute({query}, {name});\n"
    if source.startswith("LOCAL "):
        body = source[len("LOCAL "):].replace("ATTR", attribute) + "\n" + (destination or "") + "\n"
        return (PRELUDE + "void f(void) {\n" + body + "static " + queries.replace("\nint", "\nstatic int")
                + "extern int o1, o2; o1 = hs;" + (" o2 = hd;" if destination else "") + " }\n")
    return PRELUDE + source.replace("ATTR", attribute) + "\n" + (destination or "") + "\n" + queries


def measure(job):
    """How GCC's copy treats `name` for `kind`: 'copied', 'ignored', 'not
    copied', or None when no shape suits it."""
    kind, name = job
    query, shapes = SHAPES[kind]
    for source, destination in shapes:
        for arguments in ALTERNATIVES.get(name, [ARGUMENTS.get(name, "")]):
            attribute = f"__attribute__(({name}{arguments}))"
            status, about, value = compile_probe(program(source, None, attribute, name, query), name)
            if status != 0 or about or not value("hs"):
                continue
            status, about, value = compile_probe(program(source, destination, attribute, name, query), name)
            if status != 0 or about:
                return kind, name, "ignored"
            return kind, name, "copied" if value("hd") else "not copied"
    return kind, name, None


def table():
    names = sorted(set(re.findall(r'^    \("(\w+)", \d+', GCC_TABLE.read_text(), re.M)))
    jobs = [(kind, name) for kind in SHAPES for name in names]
    with ThreadPoolExecutor(8) as executor:
        results = list(executor.map(measure, jobs))
    problems = []
    for kind, name, verdict in results:
        if verdict is None and name not in NOT_APPLICABLE[kind] and name not in UNMEASURED.keys() | BY_EFFECT.keys():
            problems.append(f"{kind} {name}: GCC takes it on no probe shape and it is listed nowhere")
        if verdict is not None and name in NOT_APPLICABLE[kind]:
            problems.append(f"{kind} {name}: listed as not applicable, but GCC takes it on a probe shape")
    if problems:
        raise SystemExit("\n".join(problems))
    text = ""
    for kind in SHAPES:
        for verdict, suffix in (("copied", ""), ("ignored", "_IGNORED")):
            rows = [name for k, name, v in results if k == kind and v == verdict]
            text += (f"pub(super) const {kind}{suffix}: &[&str] = &[\n"
                     + "".join(f'    "{name}",\n' for name in rows) + "];\n")
    text += "pub(super) const UNMEASURED: &[&str] = &[\n" + "".join(f'    "{name}",\n' for name in sorted(UNMEASURED)) + "];\n"
    return text


def entries(block):
    """Each list's names, however rustfmt laid the arrays out."""
    return {kind: re.findall(r'"(\w+)"', names)
            for kind, names in re.findall(r"const (\w+): &\[&str\] = &\[(.*?)\];", block, re.S)}


def main():
    global ARGS
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--gcc", required=True, help="a GCC 14 driver for x86-64 Linux")
    ARGS = parser.parse_args()
    head, rest = TABLE.read_text().split(START, 1)
    current, tail = rest.split(END, 1)
    rows = table()
    if ARGS.check:
        if entries(current) != entries(rows):
            print(f"{TABLE.relative_to(ROOT)} differs from what GCC 14 copies", file=sys.stderr)
            return 1
        print(f"checked what GCC 14's copy transfers for {len(SHAPES)} kinds")
        return 0
    TABLE.write_text(head + START + rows + END + tail)
    return 0


if __name__ == "__main__":
    sys.exit(main())
