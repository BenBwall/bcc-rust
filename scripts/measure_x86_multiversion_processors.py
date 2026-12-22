#!/usr/bin/env python3
"""Measures where Clang's resolver tests a `target("arch=...")` version.

For every processor of `src/target/cpu_model.rs`'s table that Clang's
`__builtin_cpu_is` reads, the script compiles one function with a
`target("default")` version, a version for each of the 36 features
`target_clones` takes and an `arch=` version for the processor, and reads
the resolver Clang writes at `-O0`: the processor's version stands just
above the version of its key feature (Clang's `getFMVPriority` gives it
twice the feature's priority and one), or just above the default when its
key feature has no priority. It prints the rows of `CLANG_ARCH_KEYS`, or
with `--check` compares them with the table.

    python3 scripts/measure_x86_multiversion_processors.py --clang <clang> [--check]
"""

import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
MODEL = ROOT / "src" / "target" / "cpu_model.rs"
# Clang's priority order of the features `target_clones` takes, highest
# first (`CLANG_CLONE_PRIORITY` in `cpu_model.rs`).
FEATURES = ["apxf", "avx10.2", "avx10.1", "avx512vp2intersect", "avx512bf16", "avx512bitalg",
            "avx512vnni", "vpclmulqdq", "gfni", "avx512vbmi2", "avx512vpopcntdq",
            "avx512ifma", "avx512vbmi", "avx512cd", "avx512dq", "avx512bw", "avx512vl",
            "avx512f", "avx2", "bmi2", "fma", "xop", "fma4", "bmi", "avx", "pclmul", "aes",
            "popcnt", "sse4.2", "sse4.1", "sse4a", "ssse3", "sse3", "sse2", "sse", "mmx"]


def processors():
    """The processor names whose Clang column has a comparison."""
    text = MODEL.read_text()
    table = text.split("const PROCESSORS")[1].split("];")[0]
    rows = re.findall(r'\(\s*"([^"]+)",\s*(?:None|Some\(\(CpuField::\w+, \d+\)\)),'
                      r'\s*(None|Some\(\(CpuField::\w+, \d+\)\)),?\s*\)', table)
    return [name for name, clang in rows if clang != "None"]


def key_feature(clang, name, work):
    """The feature whose version Clang's resolver tests right after the
    processor's, `None` for the default, or no row when Clang makes no
    version for the processor."""
    lines = ['__attribute__((target("default"))) int f(int x) { return 0; }']
    lines += [f'__attribute__((target("{feature}"))) int f(int x) {{ return 1; }}'
              for feature in FEATURES]
    lines += [f'__attribute__((target("arch={name}"))) int f(int x) {{ return 2; }}',
              "int g(int x) { return f(x); }"]
    source = work / "processor.c"
    source.write_text("\n".join(lines) + "\n")
    done = subprocess.run([clang, "-O0", "-S", "-emit-llvm", "-o", "-", str(source)],
                          capture_output=True, text=True)
    if done.returncode != 0 or "warning" in done.stderr:
        return False, None
    order = re.findall(r"ret ptr @f\.?([^ \n]*)", done.stdout)
    after = order[order.index(f"arch_{name}") + 1]
    return True, after or None


def rows(clang):
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        table = []
        for name in sorted(processors()):
            known, key = key_feature(clang, name, work)
            if known:
                table.append((name, key))
        return table


def render(table):
    return "".join(f'    ("{name}", {f"Some(\"{key}\")" if key else "None"}),\n'
                   for name, key in table)


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--clang", required=True, help="the pinned Clang")
    parser.add_argument("--check", action="store_true",
                        help="compare with CLANG_ARCH_KEYS in cpu_model.rs")
    args = parser.parse_args()
    text = render(rows(args.clang))
    if not args.check:
        sys.stdout.write(text)
        return 0
    source = MODEL.read_text()
    current = source.split("const CLANG_ARCH_KEYS: &[(&str, Option<&str>)] = &[\n")[1]
    current = current.split("];")[0]
    if current != text:
        print("CLANG_ARCH_KEYS differs from Clang's resolvers; regenerate it", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
