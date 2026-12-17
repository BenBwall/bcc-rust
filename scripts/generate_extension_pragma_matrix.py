#!/usr/bin/env python3
"""Regenerate the expected output of Clang pragmas naming its extension groups.

`tests/integration/diagnostic_pragmas.rs` (`clang_extension_pragma_matrix`)
compiles every case below with `bcc --clang-mode -fsyntax-only` and compares
each reported diagnostic's line and severity with what the pinned Clang
reported, which this script records in
`tests/fixtures/diagnostics/clang_extension_pragmas.matrix`. A case is a
language mode, command-line options, a layout of `#pragma clang diagnostic`
lines (with `push` and `pop`), a class (`ignored`, `warning`, `error`,
`fatal`) and a group (`-Wc11-extensions`, `-Wc23-extensions`, its old name
`-Wc2x-extensions`, `-Weverything`). The code holds a C11 extension in C99
(`_Static_assert` with a message) and C23 ones (`_Static_assert` without).
Clang's compatibility warnings (`-Wpre-c11-compat`), which bcc does not
model, are left out, and a case where one of them is fatal is `SKIP`.

Usage, from the repository root:

    python3 scripts/generate_extension_pragma_matrix.py --clang target/llvm/bin/clang
    python3 scripts/generate_extension_pragma_matrix.py --clang ... --check
"""

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

FIXTURE = Path(__file__).resolve().parent.parent / "tests/fixtures/diagnostics/clang_extension_pragmas.matrix"
STANDARDS = ("c99", "c17")
GROUPS = ("c11-extensions", "c23-extensions", "c2x-extensions", "everything")
CLASSES = ("ignored", "warning", "error", "fatal")
COMMAND_LINES = ("", "-Werror", "-Werror=c11-extensions", "-Werror=c23-extensions",
                 "-Wno-c23-extensions", "-Werror -Wno-error=c23-extensions",
                 "-pedantic-errors", "-Wfatal-errors", "-w")
LAYOUTS = ("plain", "pushed-and-popped", "inside-push", "after-everything-ignored",
           "before-everything-ignored")


def source(layout, pragma):
    """The unit for a layout: `pragma` placed around the code, which ends
    with one more C23 extension after any `pop`."""
    code = '_Static_assert(1, "x");\n_Static_assert(1);\n'
    push, pop = "#pragma clang diagnostic push\n", "#pragma clang diagnostic pop\n"
    ignored = '#pragma clang diagnostic ignored "-Weverything"\n'
    head, tail = {
        "plain": (pragma, ""),
        "pushed-and-popped": (push + pragma + pop, ""),
        "inside-push": (push + pragma, pop),
        "after-everything-ignored": (ignored + pragma, ""),
        "before-everything-ignored": (pragma + ignored, ""),
    }[layout]
    return head + code + tail + "_Static_assert(2);\n"


def cases():
    for standard in STANDARDS:
        for command_line in COMMAND_LINES:
            for layout in LAYOUTS:
                for klass in CLASSES:
                    for group in GROUPS:
                        yield standard, command_line, layout, klass, group


def reported(compiler, arguments, text, directory):
    """Each diagnostic's `line:severity` in the order printed, leaving out
    Clang's `-Wpre-c11-compat`-style compatibility warnings, which
    `-Weverything` turns on and bcc does not model; `SKIP` where one of
    those is the fatal error that stops the unit."""
    path = Path(directory) / "input.c"
    path.write_text(text)
    done = subprocess.run([*compiler, *arguments, "-fsyntax-only", str(path)],
                          capture_output=True, text=True, check=False)
    found = []
    for line, severity, flags in re.findall(
            r"^\S*input\.c:(\d+):\d+: (warning|error|fatal error):.*?(?:\[([^]]*)\])?$",
            done.stderr, re.MULTILINE):
        if "compat" in flags:
            if severity == "fatal error":
                return ["SKIP"]
            continue
        found.append(f"{line}:{severity.replace(' ', '-')}")
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--clang", required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    lines = []
    with tempfile.TemporaryDirectory() as directory:
        for standard, command_line, layout, klass, group in cases():
            pragma = f'#pragma clang diagnostic {klass} "-W{group}"\n'
            arguments = [f"-std={standard}", *command_line.split()]
            found = reported([args.clang], arguments, source(layout, pragma), directory)
            lines.append("|".join([standard, command_line, layout, klass, group, " ".join(found)]))
    text = "\n".join(lines) + "\n"
    if args.check:
        if FIXTURE.read_text() != text:
            sys.exit(f"{FIXTURE} is stale; rerun without --check")
        print("up to date")
        return 0
    FIXTURE.write_text(text)
    print(f"wrote {len(lines)} cases to {FIXTURE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
