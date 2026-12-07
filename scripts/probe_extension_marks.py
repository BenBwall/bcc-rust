#!/usr/bin/env python3
"""Record what `__extension__` silences in GCC and Clang.

`tests/fixtures/extension_marks/matrix.tsv` lists constructs that GCC or
Clang report under `-pedantic`: each plain, inside an `__extension__` operand,
and in a declaration whose specifiers `__extension__` marks. This script runs
the compilers on every source and prints the warning and error counts they
give under `-pedantic` and `-pedantic-errors` beside the recorded ones. With
`--write` it rewrites the count columns, leaving `-` cells (which bcc does not
match yet) as they are.

GCC is `--gcc` (default `gcc-14`; a `cc1` works too, with `--gcc-arg=-quiet`),
Clang is `--clang` (default the bundled `target/llvm/bin/clang`). `--bcc`
names a bcc binary to print beside them under `--gcc-mode` and `--clang-mode`.
The record is that of the target x86_64-unknown-linux-gnu, which Clang and bcc
are told; GCC must be one for that target.
"""

import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
MATRIX = ROOT / "tests/fixtures/extension_marks/matrix.tsv"
OPTIONS = ("-pedantic", "-pedantic-errors")
TARGET = "--target=x86_64-unknown-linux-gnu"


def counts(command, standard, extra, source):
    cells = []
    for option in OPTIONS:
        result = subprocess.run(
            [*command, "-fsyntax-only", f"-std={standard}", option, *extra, str(source)],
            capture_output=True, text=True, check=False,
            env={"NO_COLOR": "1", "LC_ALL": "C", "PATH": "/usr/bin:/bin"})
        warnings = len(re.findall(r"warning: ", result.stderr))
        errors = len(re.findall(r"error: ", result.stderr))
        cells.append(f"{warnings}w{errors}e")
    return "/".join(cells)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gcc", default="gcc-14")
    parser.add_argument("--gcc-arg", action="append", default=[])
    parser.add_argument("--clang", default=str(ROOT / "target/llvm/bin/clang"))
    parser.add_argument("--bcc")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    compilers = {"gcc": [args.gcc, *args.gcc_arg], "clang": [args.clang, TARGET]}
    if args.bcc:
        compilers["bcc-gcc"] = [args.bcc, "--gcc-mode", TARGET]
        compilers["bcc-clang"] = [args.bcc, "--clang-mode", TARGET]
    lines = MATRIX.read_text(encoding="utf-8").splitlines()
    differences = 0
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "case.c"
        for index, line in enumerate(lines):
            if not line or line.startswith("#"):
                continue
            case, form, standard, extra, gcc, clang, text = line.split("\t", 6)
            source.write_text(text + "\n", encoding="utf-8")
            options = [] if extra == "-" else extra.split(" ")
            found = {name: counts(command, standard, options, source)
                     for name, command in compilers.items()}
            recorded = {"gcc": gcc, "clang": clang, "bcc-gcc": gcc, "bcc-clang": clang}
            changed = [name for name, cell in found.items()
                       if recorded[name] != "-" and recorded[name] != cell]
            if changed:
                differences += 1
                print(f"{case} {form}: recorded gcc={gcc} clang={clang}; found "
                      + " ".join(f"{name}={cell}" for name, cell in found.items()))
            if args.write:
                gcc = gcc if gcc == "-" else found["gcc"]
                clang = clang if clang == "-" else found["clang"]
                lines[index] = "\t".join([case, form, standard, extra, gcc, clang, text])
    if args.write:
        MATRIX.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{differences} rows differ from the record")
    return 0 if args.write or differences == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
