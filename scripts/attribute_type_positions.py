"""Record what Clang 23 and GCC 14 make of every attribute bcc's catalog
knows, written where a standard list appertains to a type.

Each name the catalog lists (`attributes/catalog/spellings.rs`, Clang's
names, and `attributes/catalog/gcc.rs`, GCC's) is written as `gnu::name`,
and as `clang::name` or the bare standard name where that spelling exists,
after the last declaration specifier, after a `*` and after an array
declarator, one declaration a line. A unit holds every name of one position;
each line's verdict is the most severe diagnostic the compiler gives on it
(`error`, `warning` or `none`). `--write` stores the verdicts in
`tests/fixtures/semantic/attribute-type-positions.list`, which
`tests/integration/unterminated_strings.rs` replays through bcc's Clang and
GCC identities; `--check` compares them. A name added to the catalog is
swept the next time the fixture is written.
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog"
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "attribute-type-positions.list"
POSITIONS = {
    "specifier": "int [[{attribute}]] v{index};",
    "pointer": "int * [[{attribute}]] p{index};",
    "array": "int a{index}[2] [[{attribute}]];",
}
STANDARD = ("deprecated", "maybe_unused", "nodiscard", "noreturn", "fallthrough",
            "unsequenced", "reproducible")
HEADER = """\
# Clang 23's and GCC 14's verdict on each attribute the catalog knows where
# a standard list appertains to a type: position|attribute|clang|gcc, each
# verdict the most severe diagnostic on the line (error, warning or none).
# Regenerate with scripts/attribute_type_positions.py --clang <clang>
# --gcc <gcc-14> --write.
"""


def attributes():
    """The spellings to sweep, in order."""
    clang = re.findall(r'\("([A-Za-z_0-9]+)",\s*([A-Z_| ]+)\)', (CATALOG / "spellings.rs").read_text())
    gcc = re.findall(r'\("([A-Za-z_0-9]+)", \d', (CATALOG / "gcc.rs").read_text())
    names = sorted({name for name, _ in clang} | set(gcc))
    scoped = {name for name, flags in clang if "CLANG_SCOPE" in flags}
    spellings = []
    for name in names:
        spellings.append(f"gnu::{name}")
        if name in scoped:
            spellings.append(f"clang::{name}")
    spellings.extend(STANDARD)
    return spellings


def unit(position, spellings):
    return "".join(POSITIONS[position].format(attribute=attribute, index=index) + "\n"
                   for index, attribute in enumerate(spellings))


def verdicts(command, path, lines):
    """The most severe diagnostic of each of the `lines` lines."""
    result = subprocess.run([*command, str(path)], capture_output=True, text=True)
    worst = ["none"] * lines
    pattern = re.compile(rf"^{re.escape(str(path))}:(\d+):\d+: (error|warning):")
    for line in result.stderr.splitlines():
        match = pattern.match(line)
        if match:
            number = int(match.group(1)) - 1
            if 0 <= number < lines and worst[number] != "error":
                worst[number] = match.group(2)
    return worst


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--clang", required=True, help="the pinned Clang 23")
    parser.add_argument("--gcc", required=True, help="a GCC 14 driver")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    spellings = attributes()
    rows = []
    with tempfile.TemporaryDirectory() as directory:
        for position in POSITIONS:
            path = Path(directory) / f"{position}.c"
            path.write_text(unit(position, spellings))
            clang = verdicts([args.clang, "--target=x86_64-unknown-linux-gnu", "-std=c23",
                              "-ferror-limit=0", "-fsyntax-only"], path, len(spellings))
            gcc = verdicts([args.gcc, "-std=c23", "-fsyntax-only"], path, len(spellings))
            rows.extend(f"{position}|{attribute}|{c}|{g}\n"
                        for attribute, c, g in zip(spellings, clang, gcc))
    text = HEADER + "".join(rows)
    if args.check:
        if FIXTURE.read_text() != text:
            print(f"{FIXTURE.relative_to(ROOT)} differs from what the compilers say", file=sys.stderr)
            return 1
        return 0
    FIXTURE.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
