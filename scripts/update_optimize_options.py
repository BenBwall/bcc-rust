"""Freeze the options GCC takes in an `optimize` attribute.

GCC applies an `optimize` attribute's or `#pragma GCC optimize`'s options to
the function only when they are optimization options; any other it ignores
with "bad option '-f...' to attribute 'optimize'" (`parse_optimize_options`
in `c-family/c-common.cc`). bcc follows the same verdict
(`src/configuration/optimize.rs`), so this script asks the GCC given with
--gcc about every spelling `--help=optimizers` and `--help=common` name, with
and without `no-`, and with a sample value for those that take one, and
writes the ones it takes. An option GCC takes for another language only,
with a warning, carries those languages in a second column.

Run with --check to compare the frozen list with what the GCC says.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "src" / "configuration" / "optimize" / "gcc-optimize-options.list"
HEADER = """\
# The spellings GCC 14.2 applies in an `optimize` attribute or
# `#pragma GCC optimize` instead of ignoring them as a "bad option"; `name=`
# stands for the option with any value. A second column names the languages
# of an option GCC takes for those only, with a warning, in C.
# Regenerate with scripts/update_optimize_options.py --gcc <gcc-14>.
"""
OPTION = re.compile(r"^  -f([^\s<\[]+)(\S*)")
# A value GCC takes for each option that needs one, where `--help` gives no
# list to take the first of.
SAMPLE = {"inline-stringops": "memcpy", "openmp-target-simd-clone": "any"}
OTHER_LANGUAGE = re.compile(r"is valid for (\S+) but not for C")


def candidates(gcc):
    """The `-f` spellings to ask about: each name GCC's help gives, its `no-`
    form, and `name=value` for one that takes a value."""
    spellings = set()
    for category in ("optimizers", "common"):
        result = subprocess.run([gcc, f"--help={category}"], capture_output=True, text=True, check=True)
        for line in result.stdout.splitlines():
            match = OPTION.match(line)
            if not match:
                continue
            name, rest = match.group(1), match.group(2)
            if name.endswith("="):
                name = name[:-1]
                value = SAMPLE.get(name)
                if value is None:
                    listed = re.match(r"\[([^|\]]+)", rest)
                    value = listed.group(1) if listed else "1"
                spellings.add(f"{name}={value}")
                continue
            base = name[3:] if name.startswith("no-") else name
            spellings.update((base, f"no-{base}"))
    return sorted(spellings)


def verdict(gcc, spelling, directory):
    """Whether GCC applies `spelling` in an `optimize` attribute, and the
    languages it names when it takes it for another language only."""
    source = Path(directory) / f"{abs(hash(spelling))}.c"
    source.write_text(f'__attribute__((optimize("{spelling}"))) int f(int x) {{ return x + 1; }}\n')
    result = subprocess.run([gcc, "-O2", "-S", "-o", "-", str(source)], capture_output=True, text=True)
    if "bad option" in result.stderr or result.returncode != 0:
        return None
    other = OTHER_LANGUAGE.search(result.stderr)
    return other.group(1) if other else ""


def frozen(entries):
    """The list's lines: each spelling GCC takes, values folded into
    `name=`."""
    lines = set()
    for spelling, languages in entries:
        name = spelling.split("=", 1)[0] + "=" if "=" in spelling else spelling
        lines.add(f"{name} {languages}" if languages else name)
    return HEADER + "".join(f"{line}\n" for line in sorted(lines))


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--gcc", required=True, help="the GCC 14 driver to ask")
    parser.add_argument("--check", action="store_true", help="compare instead of writing")
    args = parser.parse_args()
    spellings = candidates(args.gcc)
    with tempfile.TemporaryDirectory() as directory, ThreadPoolExecutor(3) as pool:
        verdicts = list(pool.map(lambda spelling: verdict(args.gcc, spelling, directory), spellings))
    text = frozen((spelling, languages) for spelling, languages in zip(spellings, verdicts) if languages is not None)
    if args.check:
        if OUT.read_text() != text:
            print(f"{OUT.relative_to(ROOT)} differs from what {args.gcc} says", file=sys.stderr)
            return 1
        return 0
    OUT.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
