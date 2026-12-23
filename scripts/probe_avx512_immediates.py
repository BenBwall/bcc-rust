"""Probe how Clang and GCC check each AVX-512 macro intrinsic's immediates.

bcc's AVX-512 headers (scripts/generate_avx512_headers.py) check an
immediate as the compiler they follow checks the builtin its own header
passes it to. This script measures that: for each immediate of each macro
intrinsic the generator writes, it compiles a call with each of a set of
values under the pinned Clang and under GCC (`-O0`, where GCC's headers use
the macro forms), and records the values each accepts and GCC's words for
the others. Each call's value is returned, since GCC checks an immediate
only as it expands the call, which it does not for an unused one. It writes scripts/avx512_immediates.tsv, one tab-separated row
per immediate:

    name parameter clang gcc

`clang` is 0 for no check, `n` for `[0, 2^n - 1]` (an `int` parameter),
`10 + n` for that range of an `unsigned` one (Clang then prints -1 as
4294967295), 100 for a gather's scale and 101 for an embedded rounding
operand; `gcc` is 0 for no check (or an intrinsic GCC lacks), 1000 for a
scale, 1001 for a rounding operand, and otherwise `100 * position +
10 * named + n`: the range `[0, 2^n - 1]`, whose message names a
`named`-bit immediate in the last (`position` 0) or the next to last
argument.

Usage: probe_avx512_immediates.py GCC [GCC-FLAGS...], for example
`x86_64-linux-gnu-gcc-14 -B<libexec> -isystem <gcc-13 include>`.
"""
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import generate_avx512_headers as headers  # noqa: E402

CLANG = ROOT / "target/llvm/bin/clang"
FLAGS = ("-mavx512f -mavx512bw -mavx512vl -mavx512cd -mavx512bitalg -mavx512vbmi -mavx512vbmi2 "
         "-mavx512ifma -mavx512dq -mavx512vnni -mavxvnni -mavx512vpopcntdq -mvpclmulqdq -mvaes -maes -mgfni "
         "-mpclmul").split()
VALUES = [-1, 0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 15, 16, 31, 32, 255, 256]
OUT = ROOT / "scripts/avx512_immediates.tsv"


def cases(skip):
    for name, _, params, imm in headers.INTRINSICS:
        if not skip(name):
            for target in sorted(imm):
                yield name, params, imm, target


def probe(compiler, flags, rows, value, work):
    """The error each row's call gets with `value` in its immediate."""
    lines = ["#include <immintrin.h>", "static char buffer[4096];",
             "static char zero_f[64], zero_d[64], zero_i[64];"]
    where = {}
    for i, (name, params, imm, target) in enumerate(rows):
        args = [str(value) if p == target else "1" if p in imm
                else headers.operand(name, ty, p, "zero")
                for ty, p in params]
        # The call's value is returned: GCC drops an unused builtin call
        # before it expands it, and checks its immediates only there.
        call = f"{name}({', '.join(args)})"
        lines.append(f"__typeof__({call}) f{i}(void) {{")
        where[len(lines)] = i
        where[len(lines) + 1] = i
        lines += [f"  return {call};", "}"]
    source = work / f"probe{value}.c"
    source.write_text("\n".join(lines) + "\n")
    result = subprocess.run([*compiler, *flags, "-O0", "-ferror-limit=0" if compiler[0] == str(CLANG) else "-w",
                             "-S", "-o", "/dev/null", *FLAGS, str(source)], capture_output=True, text=True)
    errors = {}
    for found in re.finditer(r"probe-?\d+\.c:(\d+):\d+: error: (.*)", result.stderr):
        if int(found.group(1)) in where:
            errors.setdefault(where[int(found.group(1))], found.group(2).split(" [-W")[0])
    for found in re.finditer(r"In function '(f\d+)'.*?error: (.*?)\n", result.stderr, re.S):
        errors.setdefault(int(found.group(1)[1:]), found.group(2))
    return errors


def measure(compiler, flags, rows, work):
    accepted = {i: [] for i in range(len(rows))}
    messages = {i: set() for i in range(len(rows))}
    for value in VALUES:
        errors = probe(compiler, flags, rows, value, work)
        for i in range(len(rows)):
            if i in errors:
                messages[i].add(errors[i])
            else:
                accepted[i].append(value)
    return accepted, messages


def bits(values):
    """`n` where `values` is the probed part of `[0, 2^n - 1]`."""
    high = max(values)
    n = (high + 1).bit_length() - 1
    assert min(values) == 0 and high == (1 << n) - 1, values
    assert values == [v for v in VALUES if 0 <= v <= high], values
    return n


def clang_code(values, messages):
    if values == VALUES:
        return 0
    if values == [1, 2, 4, 8]:
        return 100
    if values == [4, 8, 9, 10, 11]:
        return 101
    return bits(values) + (10 if any("4294967295" in m for m in messages) else 0)


def gcc_code(values, messages):
    if values is None or values == VALUES:
        return 0
    if values == [1, 2, 4, 8]:
        return 1000
    if values == [4, 8, 9, 10, 11]:
        return 1001
    (message,) = messages
    named = int(re.search(r"(\d+)-bit", message).group(1))
    return 100 * ("next to last" in message) + 10 * named + bits(values)


def main(argv):
    if not argv:
        sys.exit(__doc__)
    headers.generate()
    # GCC's headers lack the forms of a 512-bit index's low half.
    gcc_lacks = re.compile("logather|loscatter").search
    every = list(cases(lambda _: False))
    gcc_rows = list(cases(gcc_lacks))
    with tempfile.TemporaryDirectory() as work:
        clang = measure([str(CLANG)], [], every, Path(work))
        gcc = measure(argv[:1], argv[1:], gcc_rows, Path(work))
    gcc_index = {(name, target): i for i, (name, _, _, target) in enumerate(gcc_rows)}
    lines = []
    for i, (name, _, _, target) in enumerate(every):
        j = gcc_index.get((name, target))
        lines.append(f"{name}\t{target}\t{clang_code(clang[0][i], clang[1][i])}\t"
                     f"{gcc_code(gcc[0][j] if j is not None else None, gcc[1][j] if j is not None else set())}")
    OUT.write_text("\n".join(sorted(lines)) + "\n")
    print(json.dumps({"rows": len(lines)}))


if __name__ == "__main__":
    main(sys.argv[1:])
