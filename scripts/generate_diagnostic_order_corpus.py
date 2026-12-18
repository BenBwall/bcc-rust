#!/usr/bin/env python3
"""Record the order in which Clang and GCC report diagnostics of every phase.

Clang and GCC read a translation unit once, with preprocessing, parsing and
semantic analysis interleaved, so they report each diagnostic when they
reach the place it arose at. bcc runs its phases one after the other and
its reporter merges their diagnostics by those places
(`docs/design/diagnostic-order.md`). This script generates units that mix
preprocessor diagnostics (`#warning`, `#error`, a macro redefined, an
invalid `##` paste, a missing header), lexical ones (an unknown escape, a
`_BitInt` suffix), parser errors and semantic errors and warnings, some in
included headers and some through macros, and records the pinned
compilers' diagnostics in order, each as `file:line:severity` (and, for
GCC, the class of its message), into
`tests/fixtures/diagnostics/phase_order.corpus`, which
`diagnostic_order::phase_order_matches_the_recorded_compilers` replays
through bcc and compares as sequences. GCC recovers from syntax errors its
own way, so bcc's sequence under GCC's identity is recorded too: the test
compares it whole, and in GCC's order where both report a diagnostic.

Usage, from the repository root:

    python3 scripts/generate_diagnostic_order_corpus.py \\
        --clang /path/to/clang-23 --gcc /path/to/gcc-14 --bcc /path/to/bcc-rust
"""

import argparse
import re
import subprocess
import tempfile
from pathlib import Path

FIXTURE = (
    Path(__file__).resolve().parent.parent
    / "tests/fixtures/diagnostics/phase_order.corpus"
)

# Each fragment is one or more lines; `{n}` makes its names unique. Every
# fragment reports the same lines under bcc as under both compilers.
FRAGMENTS = [
    "#warning w{n}",
    "#error e{n}",
    "#define R{n} 1\n#define R{n} 2",
    "#define P{n}(a, b) a##b\nint pp{n} = P{n}(+, -);",
    "char c{n} = '\\q';",
    "int x{n} = ;",
    "int y{n}[] = { 1, };\nint q{n} = (;",
    "int g{n}(void) { return 1 +; }",
    "int m{n} = missing{n};",
    "int fn{n}(void) { return nope{n}; }",
    "struct S{n} { int a; } s{n} = { .b = 1 };",
    "void o{n}(void) { int v; }",
    "int k{n} = 1 +;",
]

COUNT = 160


def generate(index, state):
    """The main file and an optional header of case `index`."""

    def next_value(bound):
        state[0] ^= (state[0] << 13) & 0xFFFFFFFFFFFFFFFF
        state[0] ^= state[0] >> 7
        state[0] ^= (state[0] << 17) & 0xFFFFFFFFFFFFFFFF
        return state[0] % bound

    def body(lines, tag):
        out = []
        for line in range(lines):
            fragment = FRAGMENTS[next_value(len(FRAGMENTS))]
            out.append(fragment.replace("{n}", f"{tag}_{index}_{line}"))
        return out

    main = body(2 + next_value(10), "m")
    header = None
    if index % 2 == 0:
        header = body(1 + next_value(5), "h")
        main.insert(next_value(len(main) + 1), f'#include "order-{index:03}.h"')
    if index % 7 == 3:
        main.insert(next_value(len(main) + 1), f'#include "absent-{index:03}.h"')
    return "\n".join(main) + "\n", None if header is None else "\n".join(header) + "\n"


SEVERITY = re.compile(r"^([^ :][^:]*):(\d+):\d+: (fatal error|error|warning): ")


def message_class(message):
    """A diagnostic's words without its option tag, with each quoted span
    and number replaced, so that GCC's and bcc's words compare."""
    message = message.rstrip()
    if message.endswith("]") and " [" in message:
        message = message[: message.rindex(" [")]
    closing = {"'": "'", "\u2018": "\u2019", '"': '"', "`": "`"}
    out, i = [], 0
    while i < len(message):
        character = message[i]
        if character in closing:
            end = message.find(closing[character], i + 1)
            if end != -1:
                out.append("Q")
                i = end + 1
                continue
        if character.isascii() and character.isdigit():
            while i < len(message) and message[i].isascii() and message[i].isdigit():
                i += 1
            out.append("N")
            continue
        out.append(character)
        i += 1
    return "".join(out).replace(" ", "_")


def sequence(stderr, classes=False):
    """`file:line:severity` of each diagnostic, in order, with the class of
    its message when `classes`; notes are left out."""
    keys = []
    for line in stderr.splitlines():
        match = SEVERITY.match(line)
        if match:
            name = match.group(1).removeprefix("./").removeprefix(".\\")
            key = f"{name}:{match.group(2)}:{match.group(3).replace(' ', '-')}"
            if classes:
                key += ":" + message_class(line[match.end():])
            keys.append(key)
    return keys


def run(compiler, arguments, directory, file, classes=False):
    result = subprocess.run(
        [compiler, *arguments, file],
        cwd=directory,
        capture_output=True,
        text=True,
        env={"LC_ALL": "C", "PATH": "/usr/bin:/bin", "NO_COLOR": "1"},
    )
    return " ".join(sequence(result.stderr, classes)) or "-"


def encode(text):
    return text.replace("\\", "\\\\").replace("\n", "\\n").replace("|", "\\p")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--clang", required=True)
    parser.add_argument("--gcc", required=True)
    parser.add_argument("--bcc", required=True)
    options = parser.parse_args()
    clang = ["-fsyntax-only", "-std=c17", "-Wall", "-ferror-limit=0", "-nostdlibinc"]
    gcc = ["-fsyntax-only", "-std=c17", "-Wall", "-nostdinc"]
    bcc = ["--target=x86_64-unknown-linux-gnu", "-nostdlibinc", "-fsyntax-only", "-std=c17",
           "-Wall", "--gcc-mode"]
    state = [0x9E3779B97F4A7C15]
    lines = [
        "# Generated by scripts/generate_diagnostic_order_corpus.py: "
        "case|main file|header|Clang 23|GCC 14|bcc as GCC"
    ]
    with tempfile.TemporaryDirectory() as directory:
        for index in range(COUNT):
            source, header = generate(index, state)
            file = f"order-{index:03}.c"
            Path(directory, file).write_text(source)
            if header is not None:
                Path(directory, f"order-{index:03}.h").write_text(header)
            lines.append(
                "|".join([
                    str(index),
                    encode(source),
                    "-" if header is None else encode(header),
                    run(options.clang, clang, directory, file),
                    run(options.gcc, gcc, directory, file, classes=True),
                    run(options.bcc, bcc, directory, file, classes=True),
                ])
            )
    FIXTURE.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
