"""Measure whether Clang and GCC compile a direct call between functions of
different vector features.

For each callee signature (a `void`, `int`, pointer, small structure or
vector of 16, 32 or 64 bytes, as a parameter or as the result), each
feature (`avx2`, `avx512f`) and each pairing of caller and callee features
(callee only, both, caller only), this compiles a unit with one call under
the pinned Clang and under GCC (`-c`), and records whether it compiled. It
writes tests/fixtures/lowering/call-features.matrix, one row per case:

    signature position feature pairing clang gcc

`clang` and `gcc` are `ok` or `refused`. `tests/integration/avx512.rs`
compiles each row with bcc under both identities and compares.

Usage: measure_call_features.py GCC [GCC-FLAGS...], for example
`x86_64-linux-gnu-gcc-14 -B<libexec>`.
"""
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
CLANG = ROOT / "target/llvm/bin/clang"
OUT = ROOT / "tests/fixtures/lowering/call-features.matrix"
TYPES = {
    "void": "void",
    "int": "int",
    "pointer": "int *",
    "struct": "struct S",
    "v16": "V16",
    "v32": "V32",
    "v64": "V64",
}
HEAD = ("struct S { int a, b; };\n"
        "typedef int V16 __attribute__((vector_size(16)));\n"
        "typedef int V32 __attribute__((vector_size(32)));\n"
        "typedef int V64 __attribute__((vector_size(64)));\n")
PAIRINGS = ("callee", "both", "caller")


def cases():
    for signature in TYPES:
        for position in ("parameter", "result"):
            if signature == "void" and position == "parameter":
                continue
            for feature in ("avx2", "avx512f"):
                for pairing in PAIRINGS:
                    yield signature, position, feature, pairing


def source(signature, position, feature, pairing):
    """One unit: an external callee, and a caller that calls it once."""
    ty = TYPES[signature]
    callee = f'__attribute__((target("{feature}"))) ' if pairing in ("callee", "both") else ""
    caller = f'__attribute__((target("{feature}"))) ' if pairing in ("caller", "both") else ""
    if position == "parameter":
        declaration = f"{callee}void f({ty} x);"
        call = f"{caller}void g({ty} *p) {{ f(*p); }}"
    elif signature == "void":
        declaration = f"{callee}void f(int *o);"
        call = f"{caller}void g(int *p) {{ f(p); }}"
    else:
        declaration = f"{callee}{ty} f(void);"
        call = f"{caller}void g({ty} *p) {{ *p = f(); }}"
    return HEAD + declaration + "\n" + call + "\n"


def compiles(command, text):
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "case.c"
        path.write_text(text)
        result = subprocess.run(command + ["-w", "-c", "-o", "/dev/null", str(path)],
                                capture_output=True, text=True, check=False)
        return "ok" if result.returncode == 0 else "refused"


def main(argv):
    if not argv:
        sys.exit(__doc__)
    rows = []
    for case in cases():
        text = source(*case)
        rows.append(" ".join(case) + " " + compiles([str(CLANG)], text) + " " + compiles(argv, text))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("# signature position feature pairing clang gcc; measured by "
                   "scripts/measure_call_features.py\n" + "\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main(sys.argv[1:])
