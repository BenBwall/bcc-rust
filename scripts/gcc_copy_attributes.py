"""Measure which attributes GCC 14's `copy` attribute transfers from a
function to a function and from a variable to a variable.

Every attribute GCC 14 knows on x86-64 Linux (`catalog/gcc.rs`) is written,
with a valid argument list (`attribute_type_positions.ARGUMENTS` and the
table below), on a source declaration, and `copy` names that source on a
destination of the same kind. GCC copied the attribute when it takes it on
the source (`__builtin_has_attribute`) and the destination then has it too;
GCC runs with `-fcf-protection=none`, so a driver's default does not decide
`nocf_check`. This decides which written attributes bcc applies again on
the destination; what they then do, and the layout `copy` carries, is
measured by effect (`scripts/gcc_copy_effects.py`).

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
    "aligned": "(16)", "alloc_size": "(1)", "nonnull": "", "format": "(printf, 1, 2)", "format_arg": "(1)",
    "section": '(".data.s")', "visibility": '("hidden")', "alias": '("t")', "copy": "(t)", "vector_size": "(16)",
    "mode": "(DI)", "cleanup": "(cl)", "tls_model": '("initial-exec")', "target": '("avx2")', "optimize": '("O2")',
    "warning": '("w")', "error": '("e")', "access": "(read_only, 1)", "sentinel": "", "assume_aligned": "(16)",
    "alloc_align": "(1)", "patchable_function_entry": "(2)", "zero_call_used_regs": '("all")',
    "strict_flex_array": "(1)", "regparm": "(2)", "ifunc": '("rs")', "symver": '("f@V1")', "nonstring": "",
    "counted_by": "(n)", "designated_init": "", "scalar_storage_order": '("big-endian")', "hardbool": "(5, 10)",
    "strub": '("at-calls")', "target_clones": '("default", "avx2")', "warn_if_not_aligned": "(16)",
    "fd_arg": "(1)", "fd_arg_read": "(1)", "fd_arg_write": "(1)", "malloc": "", "unavailable": "",
    "deprecated": "", "simd": "", "no_sanitize": '("address")',
})
PRELUDE = "void cl(void *); int t; int rs(void);\n"
# Each kind: the source with ATTR, the destination with `copy`, how to name
# the source and the destination to `__builtin_has_attribute`.
KINDS = (
    ("FUNCTION", "ATTR int src(int, const char *, ...);",
     "__attribute__((copy(src))) int dst(int, const char *, ...);", "src", "dst"),
    ("VARIABLE", "ATTR int src;", "__attribute__((copy(src))) int dst;", "src", "dst"),
)


def copied(job):
    """Whether GCC copies `name` for `kind`: it has the attribute on the
    source and on the destination."""
    (kind, source, destination, query_source, query_destination), name = job
    attribute = f"__attribute__(({name}{ARGUMENTS.get(name, '')}))"
    probe = (PRELUDE + source.replace("ATTR", attribute) + "\n" + destination + "\n"
             f"int has_source = __builtin_has_attribute({query_source}, {name});\n"
             f"int has_destination = __builtin_has_attribute({query_destination}, {name});\n")
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "probe.c"
        path.write_text(probe)
        result = subprocess.run([ARGS.gcc, "-std=gnu17", "-fcf-protection=none", "-w", "-S", "-o", "-", str(path)],
                                capture_output=True, text=True)
    if result.returncode != 0:
        return False
    value = lambda label: re.search(rf"^{label}:\n\s+\.long\s+1$", result.stdout, re.M) is not None
    return value("has_source") and value("has_destination")


def table():
    names = sorted(set(re.findall(r'^    \("(\w+)", \d+', GCC_TABLE.read_text(), re.M)))
    jobs = [(kind, name) for kind in KINDS for name in names]
    with ThreadPoolExecutor(8) as executor:
        results = list(executor.map(copied, jobs))
    text = ""
    for kind in KINDS:
        rows = [name for (k, name), result in zip(jobs, results) if k is kind and result]
        text += f"pub(super) const {kind[0]}: &[&str] = &[\n" + "".join(f'    "{name}",\n' for name in rows) + "];\n"
    return text


def entries(block):
    """Each kind's names, however rustfmt laid the arrays out."""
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
        print(f"checked what GCC 14's copy transfers for {len(KINDS)} kinds")
        return 0
    TABLE.write_text(head + START + rows + END + tail)
    return 0


if __name__ == "__main__":
    sys.exit(main())
