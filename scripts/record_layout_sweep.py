"""Writes tests/fixtures/programs/record_layout_sweep.expected.

Compares each program of the record layout sweep (written by
`BCC_RECORD_SWEEP_DUMP=<dir> cargo test --test integration record_layout_sweep`)
with GCC 13 at -O0 and -O2 and with bcc's interpreter, and records what each is
expected to do:

- gcc: bcc prints what GCC prints;
- refused: bcc refuses the record by name;
- rejected: GCC rejects the program, and bcc does too;
- documented: bcc differs from GCC in one of the ways middle-end.md
  records (DOCUMENTED below), and the fixture holds bcc's output.

Any other difference stops the script, so it cannot be blessed silently.

Usage: python3 scripts/record_layout_sweep.py <dump dir> <bcc-rust binary>
"""

import concurrent.futures
import pathlib
import subprocess
import sys
import tempfile

# (context, wrapper) pairs whose difference from GCC middle-end.md records.
# GCC lays out a record in an operand bcc never lays out: an unselected
# `_Generic` association, `__builtin_constant_p`, `_Static_assert`, and a
# cast or compound literal in a condition bcc folds.
NOT_LAID_OUT = {"generic", "constant_p", "static_assert"}
FOLDED_CONDITIONS = {("if", "cast"), ("if", "compound"), ("switch", "cast"), ("switch", "compound")}
# An evaluated record in a loop condition or step: GCC lays it out once
# before the loop, bcc where the condition is evaluated.
LOOP_EVALUATED = {
    (context, wrapper)
    for context in ("while", "do", "for_step")
    for wrapper in ("evaluated", "cast", "compound")
}


def documented(name):
    context, wrapper, _ = name.split("-")
    return (
        wrapper in NOT_LAID_OUT
        or (context, wrapper) in FOLDED_CONDITIONS
        or (context, wrapper) in LOOP_EVALUATED
    )


def run(command, timeout=60):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=timeout, errors="replace")
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return None, "", "timeout"


def gcc(source, level, scratch):
    executable = pathlib.Path(scratch) / (source.stem + level)
    status, _, _ = run(["gcc", "-w", level, str(source), "-o", str(executable)])
    if status != 0:
        return None
    status, output, _ = run([str(executable)])
    executable.unlink()
    return output if status == 0 else "runtime failure %s" % status


def classify(source, bcc, scratch):
    name = source.stem
    reference = gcc(source, "-O0", scratch)
    optimized = gcc(source, "-O2", scratch)
    if reference != optimized:
        return name, "UNSTABLE", "GCC -O0 %r, -O2 %r" % (reference, optimized)
    status, output, errors = run([bcc, "--compiler-identity=gcc", "--target=x86_64-unknown-linux-gnu", "-w", "--interpret", str(source)])
    if "panicked" in errors or "internal error" in errors or status is None:
        return name, "CRASH", errors[:200]
    if reference is None:
        return name, ("rejected" if status != 0 else "ACCEPTS"), ""
    if status != 0:
        if "a structure or union with a member of variable size" in errors:
            return name, "refused", ""
        return name, "ERROR", next((line for line in errors.splitlines() if "error" in line), "")
    if output == reference:
        return name, "gcc", output
    if documented(name):
        return name, "documented", output
    return name, "MISMATCH", "GCC %r, bcc %r" % (reference, output)


def main():
    dump, bcc = pathlib.Path(sys.argv[1]), sys.argv[2]
    sources = sorted(dump.glob("*.c"))
    with tempfile.TemporaryDirectory() as scratch, concurrent.futures.ThreadPoolExecutor(3) as pool:
        results = list(pool.map(lambda source: classify(source, bcc, scratch), sources))
    counts = {}
    for _, kind, _ in results:
        counts[kind] = counts.get(kind, 0) + 1
    print(" ".join("%s=%d" % item for item in sorted(counts.items())))
    bad = [result for result in results if result[1].isupper()]
    for name, kind, detail in bad:
        print(kind, name, detail)
    if bad:
        sys.exit(1)
    fixture = pathlib.Path(__file__).resolve().parent.parent / "tests/fixtures/programs/record_layout_sweep.expected"
    lines = ["# name\tkind\toutput (lines joined by |); scripts/record_layout_sweep.py writes it"]
    for name, kind, output in results:
        lines.append("%s\t%s\t%s" % (name, kind, output.rstrip("\n").replace("\n", "|") if kind in ("gcc", "documented") else ""))
    fixture.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
