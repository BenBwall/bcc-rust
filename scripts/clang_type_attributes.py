"""Generate the list of attributes the pinned Clang takes for a type where a
standard list appertains to one.

`src/translation_phases/semantic_analysis/attributes/catalog/type_attributes.rs`
holds the list between its `// clang-type-attributes:start` and `:end`
markers; `catalog::clang_type_attribute` reads it. Each name of the spelling
table (`catalog/spellings.rs`) that Clang knows in a scoped spelling is
written in it (`clang::` where Clang has that spelling, else `gnu::`), with a
valid argument list where it takes one (`attribute_type_positions.ARGUMENTS`),
after a declaration specifier (`int [[a]] v;`) and after a declarator
(`int * [[a]] p;`) for x86-64 Linux, a name Clang knows for other targets
only included. Clang takes it for a type in a position
where it neither rejects it as no type's ("cannot be applied to types") nor
ignores it as such ("ignored, because it cannot be applied to a type") nor
calls it unknown. `--write` rewrites the list, `--check` compares it; both
need the pinned Clang (`target/llvm`), and `--check` without it says it is
skipped and passes unless `--require-clang` is given.
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import attribute_type_positions
import clang_attribute_spellings

ROOT = Path(__file__).resolve().parent.parent
CLANG = clang_attribute_spellings.CLANG
LIST = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog" / "type_attributes.rs"
START, END = "    // clang-type-attributes:start\n", "    // clang-type-attributes:end\n"
POSITIONS = (("SPECIFIER", "int [[{attribute}]] v{index};"), ("DECLARATOR", "int * [[{attribute}]] p{index};"))
NOT_A_TYPE = re.compile(r"cannot be applied to types|because it cannot be applied to a type|unknown attribute")


def spellings():
    """Each scoped name of the spelling table, in the spelling to measure."""
    rows = clang_attribute_spellings.entries(clang_attribute_spellings.committed()[1])
    measured = []
    for name, flags in rows:
        # A name known for other targets only is measured too: Clang takes
        # RISC-V's calling conventions for a type on every target.
        if "CLANG_SCOPE" in flags:
            scope = "clang"
        elif "GNU_SCOPE" in flags:
            scope = "gnu"
        else:
            continue
        measured.append((name, f"{scope}::{name}{attribute_type_positions.ARGUMENTS.get(name, '')}"))
    return measured


def table():
    measured = spellings()
    positions = {}
    with tempfile.TemporaryDirectory() as directory:
        for flag, template in POSITIONS:
            path = Path(directory) / f"{flag}.c"
            # The prelude declares what arguments name, on the first line.
            path.write_text(attribute_type_positions.PRELUDE + "\n" + "".join(
                template.format(attribute=attribute, index=index) + "\n"
                for index, (_, attribute) in enumerate(measured)))
            result = subprocess.run([str(CLANG), "--target=x86_64-unknown-linux-gnu", "-std=c23", "-ferror-limit=0",
                                     "-fsyntax-only", str(path)], capture_output=True, text=True)
            rejected = set()
            pattern = re.compile(rf"^{re.escape(str(path))}:(\d+):\d+: (?:error|warning): (.*)$")
            for line in result.stderr.splitlines():
                match = pattern.match(line)
                if match and NOT_A_TYPE.search(match.group(2)):
                    rejected.add(int(match.group(1)) - 2)
            for index, (name, _) in enumerate(measured):
                if index not in rejected:
                    positions.setdefault(name, []).append(flag)
    return "".join(f'    ("{name}", {" | ".join(flags)}),\n' for name, flags in sorted(positions.items()))


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--require-clang", action="store_true",
                        help="fail instead of skipping when the pinned Clang is not built (CI)")
    args = parser.parse_args()
    if not CLANG.is_file():
        print(f"skipped: the pinned Clang is not built ({CLANG})")
        return 1 if args.write or args.require_clang else 0
    text = LIST.read_text()
    head, rest = text.split(START, 1)
    current, tail = rest.split(END, 1)
    rows = table()
    if args.check:
        if clang_attribute_spellings.entries(current) != clang_attribute_spellings.entries(rows):
            print(f"{LIST.relative_to(ROOT)} differs from what the pinned Clang takes for a type", file=sys.stderr)
            return 1
        print(f"checked {len(clang_attribute_spellings.entries(rows))} type attributes against {CLANG}")
        return 0
    LIST.write_text(head + START + rows + END + tail)
    return 0


if __name__ == "__main__":
    sys.exit(main())
