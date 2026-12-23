"""Record the macros GCC defines after each step of `#pragma GCC optimize`
sequences.

GCC 14 redefines `__OPTIMIZE__`, `__FAST_MATH__` and the other
floating-point macros where `#pragma GCC optimize`, `push_options`,
`pop_options` and `reset_options` change the options in force
(`c_cpp_builtins_optimize_pragma` in `c-family/c-cppbuiltin.cc`), and a
function definition puts the command line's options back in force without
redefining any. Only a compilation shows it: GCC's `-E` runs no pragma
handler. So each case is a unit that defines one object for each macro the
preprocessor sees defined after each step, compiled with the GCC given with
--gcc, and the objects in its assembly are the record. `--write` stores the
record in the fixture that `tests/integration/target_pragmas.rs` replays
through bcc; `--check` compares it.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import itertools
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "optimize-pragma-macros.list"

COMMAND_LINES = [
    [],
    ["-O2"],
    ["-ffast-math"],
    ["-fno-fast-math"],
    ["-O2", "-ffinite-math-only"],
    ["-fno-math-errno"],
]
STEPS = [
    "Ofast",
    "fast-math",
    "O0",
    "O2",
    "Os",
    "no-math-errno",
    "finite-math-only",
    "no-fast-math",
    "push",
    "pop",
    "reset",
    "function",
]
# Three-step sequences beyond every one- and two-step one: a region that
# holds a function definition before it is popped or reset, and a level
# after one.
THREE_STEPS = [
    ["push", "Ofast", "pop"],
    ["push", "fast-math", "pop"],
    ["push", "Ofast", "function"],
    ["Ofast", "function", "reset"],
    ["Ofast", "function", "O0"],
    ["Ofast", "function", "fast-math"],
    ["Ofast", "function", "push"],
    ["fast-math", "function", "reset"],
    ["fast-math", "function", "no-fast-math"],
    ["fast-math", "O0", "function"],
    ["fast-math", "no-math-errno", "function"],
    ["finite-math-only", "function", "reset"],
    ["no-math-errno", "function", "O2"],
    ["Os", "function", "reset"],
    ["push", "push", "Ofast"],
    ["push", "fast-math", "push"],
]
FOUR_STEPS = [
    ["push", "Ofast", "function", "pop"],
    ["push", "fast-math", "function", "pop"],
    ["push", "Ofast", "pop", "function"],
    ["push", "O0", "function", "pop"],
    ["push", "fast-math", "push", "pop"],
    ["Ofast", "push", "function", "pop"],
]
# A pragma again after a function definition, which put the command line's
# options back, and the program's own definitions of a macro the pragma
# redefines: GCC warns where it replaces one of those alone.
REPEATS = [
    ["O2", "function", "O2"],
    ["Os", "function", "Os"],
    ["fast-math", "function", "fast-math"],
    ["Ofast", "function", "Ofast"],
    ["fast-math", "function", "no-math-errno"],
    ["push", "fast-math", "function", "pop", "fast-math"],
    ["push", "fast-math", "pop", "fast-math"],
    ["fast-math", "function", "reset", "fast-math"],
    ["fast-math", "function", "push", "fast-math", "pop"],
    ["define-fast", "fast-math"],
    ["define-fast-1", "fast-math"],
    ["fast-math", "function", "define-fast", "fast-math"],
    ["define-optimize", "O2"],
    ["O2", "function", "define-optimize", "O2"],
]
MACROS = [
    ("__OPTIMIZE__", "optimize"),
    ("__OPTIMIZE_SIZE__", "size"),
    ("__FAST_MATH__", "fast"),
    ("__FINITE_MATH_ONLY__", "finite"),
    ("__NO_MATH_ERRNO__", "errno"),
    ("__NO_SIGNED_ZEROS__", "zeros"),
    ("__NO_TRAPPING_MATH__", "trapping"),
    ("__RECIPROCAL_MATH__", "reciprocal"),
    ("__ASSOCIATIVE_MATH__", "associative"),
    ("__SUPPORT_SNAN__", "snan"),
]


def sequences():
    """Every valid sequence: no `pop` without a `push` before it."""
    for length in (1, 2):
        for steps in itertools.product(STEPS, repeat=length):
            yield list(steps)
    yield from THREE_STEPS
    yield from FOUR_STEPS
    yield from REPEATS


def valid(steps):
    depth = 0
    for step in steps:
        depth += step == "push"
        if step == "pop":
            if depth == 0:
                return False
            depth -= 1
    return True


# The program's own definitions a step writes.
DEFINES = {
    "define-fast": "#define __FAST_MATH__ 7",
    "define-fast-1": "#define __FAST_MATH__ 1",
    "define-optimize": "#define __OPTIMIZE__ 2",
}


def source(steps):
    """The unit for `steps`: before the first step and after each, an
    object `s<step>_<macro>` for each macro defined, `__FINITE_MATH_ONLY__`
    only when it is nonzero. The same text as `optimize_pragma_unit` in
    `tests/integration/target_pragmas.rs`."""
    lines = []

    def probe(index):
        for macro, short in MACROS:
            test = f"#if {macro}" if macro == "__FINITE_MATH_ONLY__" else f"#ifdef {macro}"
            lines.extend([test, f"int s{index}_{short} = 1;", "#endif"])

    probe(0)
    for index, step in enumerate(steps, 1):
        if step in ("push", "pop", "reset"):
            lines.append(f"#pragma GCC {step}_options")
        elif step == "function":
            lines.append(f"void f{index}(void) {{}}")
        elif step in DEFINES:
            lines.append(DEFINES[step])
        else:
            lines.append(f'#pragma GCC optimize("{step}")')
        probe(index)
    return "\n".join(lines) + "\n"


HEADER = """\
# The macros GCC 14.2 defines after each step of a `#pragma GCC optimize`
# sequence: command-line options|steps|objects defined, `s<step>_<macro>`|
# how many "redefined" warnings GCC gives.
# Regenerate with scripts/optimize_pragma_macros.py --gcc <gcc-14> --write.
"""
SYMBOL = re.compile(r"^(s\d+_[a-z]+):", re.MULTILINE)


def record(gcc, flags, steps, directory):
    path = Path(directory) / f"{abs(hash((tuple(flags), tuple(steps))))}.c"
    path.write_text(source(steps))
    result = subprocess.run([gcc, *flags, "-S", "-o", "-", str(path)], capture_output=True, text=True)
    if result.returncode != 0:
        raise SystemExit(f"{gcc} {' '.join(flags)} refused {steps}: {result.stderr}")
    redefined = sum("redefined" in line for line in result.stderr.splitlines())
    return sorted(SYMBOL.findall(result.stdout)), redefined


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--gcc", required=True, help="the GCC 14 driver to compile with")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true", help="write the fixture")
    mode.add_argument("--check", action="store_true", help="compare with the fixture")
    args = parser.parse_args()
    cases = [(flags, steps) for flags in COMMAND_LINES for steps in sequences() if valid(steps)]
    with tempfile.TemporaryDirectory() as directory, ThreadPoolExecutor(3) as pool:
        defined = list(pool.map(lambda case: record(args.gcc, case[0], case[1], directory), cases))
    text = HEADER + "".join(
        f"{' '.join(flags)}|{' '.join(steps)}|{' '.join(names)}|{redefined}\n"
        for (flags, steps), (names, redefined) in zip(cases, defined)
    )
    if args.check:
        if FIXTURE.read_text() != text:
            print(f"{FIXTURE.relative_to(ROOT)} differs from what {args.gcc} says", file=sys.stderr)
            return 1
        return 0
    FIXTURE.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
