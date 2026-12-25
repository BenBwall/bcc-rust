#!/usr/bin/env python3
"""Runs and compares the surveys of a regression sweep.

A regression sweep (`docs/research/regression-sweep-*.md`) measures two bcc
binaries side by side, commonly `main` and the previous sweep's baseline,
on the same corpora, and reports where their results differ. Each
subcommand does one step, parameterised by the binary, the corpus, the
compiler identity and the arm; none names a path of a particular machine:

- `survey` runs GCC's torture or `gcc.dg` execute survey
  (`run_gcc_torture_execute.py`, `run_gcc_dg_execute.py`) for one binary,
  optionally in a memory-capped `systemd-run` scope;
- `compare` compares two survey outputs (`results.jsonl`) test for test:
  passes per arm, tests that pass every arm, verdict changes, and changed
  messages of tests that fail on both;
- `diagnostics-compare` compares two directories of
  `diagnostic_parity.py run` outputs unit by unit;
- `immediates-corpus` writes the intrinsic immediate programs (three
  intrinsics in twelve contexts) and `immediates` compiles them with bcc
  and a reference compiler, reporting each program whose verdict differs;
- `builds-summary` lists `real_world_builds.py` results;
- `ci-timings` reads the test step of CI runs through `gh`.

Run `python scripts/regression_sweep.py <subcommand> --help` for each
subcommand's options.
"""

from __future__ import annotations

import argparse
import collections
import datetime
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Run and compare the surveys of a regression sweep.")
    commands = parser.add_subparsers(dest="command", required=True)
    add_survey(commands)
    add_compare(commands)
    add_diagnostics_compare(commands)
    add_immediates(commands)
    add_builds_summary(commands)
    add_ci_timings(commands)
    args = parser.parse_args(argv)
    return args.run(args)


# --- survey ---------------------------------------------------------------

def add_survey(commands) -> None:
    survey = commands.add_parser(
        "survey", help="run GCC's torture or gcc.dg execute survey for one binary")
    survey.add_argument("--survey", choices=("torture", "dg"), required=True)
    survey.add_argument("--bcc", required=True, help="the bcc binary")
    survey.add_argument("--corpus", required=True,
                        help="GCC source tree (holding gcc/testsuite)")
    survey.add_argument("--output", required=True, help="output directory")
    survey.add_argument("--identity", choices=("clang", "gcc"), default="clang")
    survey.add_argument("--arms", help="comma-separated arms (the runner's default if absent)")
    survey.add_argument("--implemented-options", action="store_true",
                        help="give bcc only the options it implements")
    survey.add_argument("--recursive", action="store_true",
                        help="torture: every subdirectory, not only the top level")
    survey.add_argument("--all-flags", action="store_true",
                        help="dg: additional sources, target selectors and shouldfail tests")
    survey.add_argument("--match", action="append", default=[],
                        help="run only this test file (repeatable)")
    survey.add_argument("--target", default="x86_64-unknown-linux-gnu")
    survey.add_argument("--scripts", default=str(SCRIPTS),
                        help="the directory holding run_gcc_torture_execute.py and "
                             "run_gcc_dg_execute.py (a checkout's scripts/, not its root; "
                             "default: this one's)")
    survey.add_argument("--jobs", type=int, default=3)
    survey.add_argument("--timeout", type=int, default=60)
    survey.add_argument("--memory-max",
                        help="run in a systemd-run scope with this MemoryMax (e.g. 6G)")
    survey.add_argument("--dry-run", action="store_true", help="print the command only")
    survey.set_defaults(run=run_survey)


def survey_command(args) -> list[str]:
    """The runner command line `survey` runs for `args`."""
    runner = "run_gcc_torture_execute.py" if args.survey == "torture" else "run_gcc_dg_execute.py"
    command = [sys.executable, str(Path(args.scripts) / runner),
               "--source", args.corpus, "--bcc", args.bcc,
               "--output", args.output, "--output-anywhere",
               "--target", args.target,
               "--jobs", str(args.jobs), "--timeout", str(args.timeout)]
    if args.identity != "clang":
        command.append(f"--bcc-option=--compiler-identity={args.identity}")
    if args.arms:
        command += ["--arms", args.arms]
    if args.implemented_options:
        command.append("--implemented-options")
    if args.recursive:
        if args.survey != "torture":
            raise SystemExit("--recursive applies to the torture survey")
        command.append("--recursive")
    if args.all_flags:
        if args.survey != "dg":
            raise SystemExit("--all-flags applies to the gcc.dg survey")
        command += ["--additional-sources", "--target-selectors", "--shouldfail"]
    for name in args.match:
        command += ["--match", name]
    if args.memory_max:
        command = ["systemd-run", "--user", "--scope", "-q",
                   "-p", f"MemoryMax={args.memory_max}", "-p", "MemorySwapMax=0",
                   "--"] + command
    return command


def run_survey(args) -> int:
    command = survey_command(args)
    print(" ".join(command), flush=True)
    if args.dry_run:
        return 0
    if args.memory_max and shutil.which("systemd-run") is None:
        raise SystemExit("--memory-max needs systemd-run")
    return subprocess.run(command, check=False).returncode


# --- compare ----------------------------------------------------------------

def add_compare(commands) -> None:
    compare = commands.add_parser(
        "compare", help="compare two survey outputs (results.jsonl) test for test")
    compare.add_argument("base", help="the baseline's output directory or results.jsonl")
    compare.add_argument("new", help="the compared binary's output directory or results.jsonl")
    compare.add_argument("--arm", action="append", default=[],
                         help="compare only this arm (repeatable)")
    compare.add_argument("--limit", type=int, default=60,
                         help="changed messages listed at most")
    compare.set_defaults(run=run_compare)


def load_results(path: str | Path) -> dict[str, dict]:
    """A survey's `results.jsonl`, by test file."""
    path = Path(path)
    if path.is_dir():
        path = path / "results.jsonl"
    results = {}
    with path.open(encoding="utf-8") as lines:
        for line in lines:
            if line.strip():
                record = json.loads(line)
                results[record["file"]] = record
    return results


def normalize_detail(detail: str | None) -> str:
    """A failure message without the directories that differ between runs."""
    return re.sub(r"/[^\s:`']*/", "/", detail or "")[:160]


def arm_status(record: dict, arm: str) -> str | None:
    return record["arms"].get(arm, {}).get("status")


def survey_arms(*results: dict[str, dict]) -> list[str]:
    return sorted({arm for result in results for record in result.values()
                   for arm in record["arms"]})


def summarize(results: dict[str, dict], arms: list[str]) -> dict:
    """Passes per arm and the tests that pass every arm."""
    return {
        "tests": len(results),
        "per_arm": {arm: sum(arm_status(record, arm) == "pass" for record in results.values())
                    for arm in arms},
        "all_arms": sum(all(arm_status(record, arm) == "pass" for arm in arms)
                        for record in results.values()),
    }


def differences(base: dict[str, dict], new: dict[str, dict], arms: list[str]):
    """The verdict changes, and the changed messages of tests failing on both."""
    verdicts, messages = [], []
    for name in sorted(set(base) | set(new)):
        if name not in base or name not in new:
            verdicts.append((name, None, "only in base" if name in base else "only in new",
                             None, ""))
            continue
        for arm in arms:
            old, now = base[name]["arms"].get(arm, {}), new[name]["arms"].get(arm, {})
            if old.get("status") != now.get("status"):
                verdicts.append((name, arm, old.get("status"), now.get("status"),
                                 normalize_detail(now.get("detail"))))
            elif (old.get("status") != "pass"
                  and normalize_detail(old.get("detail")) != normalize_detail(now.get("detail"))):
                messages.append((name, arm, normalize_detail(old.get("detail")),
                                 normalize_detail(now.get("detail"))))
    return verdicts, messages


def run_compare(args) -> int:
    base, new = load_results(args.base), load_results(args.new)
    arms = args.arm or survey_arms(base, new)
    for label, results in (("base", base), ("new", new)):
        print(label, json.dumps(summarize(results, arms)))
    verdicts, messages = differences(base, new, arms)
    print("verdict changes", len(verdicts))
    for change in verdicts:
        print("  ", change)
    print("message changes", len(messages))
    for change in messages[:args.limit]:
        print("  ", change)
    return 0


# --- diagnostics-compare ----------------------------------------------------

def add_diagnostics_compare(commands) -> None:
    compare = commands.add_parser(
        "diagnostics-compare",
        help="compare two directories of diagnostic_parity.py outputs unit by unit")
    compare.add_argument("base", help="directory of the baseline's *.jsonl")
    compare.add_argument("new", help="directory of the compared binary's *.jsonl")
    compare.add_argument("--limit", type=int, default=60)
    compare.set_defaults(run=run_diagnostics_compare)


def load_units(directory: str | Path) -> dict[tuple, dict]:
    """`diagnostic_parity.py run` records, by corpus, identity, directory and source."""
    units = {}
    for path in sorted(Path(directory).glob("*.jsonl")):
        with path.open(encoding="utf-8") as lines:
            for line in lines:
                if line.strip():
                    record = json.loads(line)
                    key = (record["corpus"], record["identity"],
                           Path(record["cwd"]).name, record["source"])
                    units[key] = record
    return units


def unit_matches(record: dict) -> bool:
    """bcc gave the reference's diagnostics and its success or failure."""
    return (record["reference"] == record["bcc"]
            and (record["reference_status"] == 0) == (record["bcc_status"] == 0))


def compare_units(base: dict[tuple, dict], new: dict[tuple, dict]):
    counts = collections.Counter()
    changed = []
    for key in sorted(set(base) | set(new)):
        if key not in base or key not in new:
            changed.append((key, "only in base" if key in base else "only in new"))
            continue
        old, now = base[key], new[key]
        group = (key[0], key[1])
        counts[group + ("units",)] += 1
        counts[group + ("match base",)] += unit_matches(old)
        counts[group + ("match new",)] += unit_matches(now)
        if old["bcc"] != now["bcc"] or old["bcc_status"] != now["bcc_status"]:
            changed.append((key, old["bcc_status"], now["bcc_status"]))
    return counts, changed


def run_diagnostics_compare(args) -> int:
    counts, changed = compare_units(load_units(args.base), load_units(args.new))
    for key, value in sorted(counts.items()):
        print(*key, value)
    print("changed", len(changed))
    for change in changed[:args.limit]:
        print("  ", change)
    return 0


# --- immediates ---------------------------------------------------------------

# Each intrinsic with an operand out of its immediate's range, as an
# expression of `int` value (`__m512i a`, `__m512i i` in scope).
INTRINSICS = {
    "extract": "(_mm512_extracti32x4_epi32(a, 4))[0]",
    "shuffle": "(_mm512_shuffle_epi32(a, 300))[0]",
    "gather": "(_mm512_i32gather_ps(i, (void *)0, 3))[0]",
}

# The contexts, each a statement sequence with `E` for the intrinsic.
CONTEXTS = {
    "after_return": "return n; n = E;",
    "and0": "n = 0 && E;",
    "and1": "n = 1 && E;",
    "choose": "n = __builtin_choose_expr(1, 0, E);",
    "cond": "n = 1 ? 0 : E;",
    "cond_live": "n = 0 ? 0 : E;",
    "constant_p": "n = __builtin_constant_p(E);",
    "deadcode": "if (0) { n = E; }",
    "eval": "n = E;",
    "generic_sel": "n = _Generic(0, int: E, default: 0);",
    "generic_unsel": "n = _Generic(0, int: 0, default: E);",
    "while0": "while (0) { n = E; }",
}


def immediate_programs() -> dict[str, str]:
    """The immediate programs, by file name."""
    return {
        f"{intrinsic}_{context}.c":
            "#include <immintrin.h>\n"
            f"int f(__m512i a, __m512i i, int k) {{ int n = 0; "
            f"{body.replace('E', expression)} return n; }}\n"
        for intrinsic, expression in INTRINSICS.items()
        for context, body in CONTEXTS.items()
    }


def add_immediates(commands) -> None:
    corpus = commands.add_parser(
        "immediates-corpus", help="write the intrinsic immediate programs")
    corpus.add_argument("output", help="directory to write them to")
    corpus.set_defaults(run=run_immediates_corpus)
    immediates = commands.add_parser(
        "immediates",
        help="compare bcc's verdict on each immediate program with a reference compiler's")
    immediates.add_argument("--bcc", required=True)
    immediates.add_argument("--reference", required=True,
                            help="the reference compiler (Clang for clang, GCC for gcc)")
    immediates.add_argument("--identity", choices=("clang", "gcc"), required=True)
    immediates.add_argument("--corpus", required=True,
                            help="directory of programs (immediates-corpus writes one)")
    immediates.add_argument("--option", action="append", default=[],
                            help="option for both compilers (default -mavx512f -O0)")
    immediates.add_argument("--json", help="write each comparison to this JSON Lines file")
    immediates.set_defaults(run=run_immediates)


def run_immediates_corpus(args) -> int:
    output = Path(args.output)
    output.mkdir(parents=True, exist_ok=True)
    for name, source in immediate_programs().items():
        (output / name).write_text(source, encoding="utf-8")
    return 0


def verdict(returncode: int) -> str:
    """A compilation's verdict: accepted or rejected."""
    return "accept" if returncode == 0 else "reject"


def disagreements(records: list[dict]) -> list[dict]:
    return [record for record in records if record["bcc"] != record["reference"]]


def run_immediates(args) -> int:
    options = args.option or ["-mavx512f", "-O0"]
    null = "NUL" if sys.platform == "win32" else "/dev/null"
    records = []
    for program in sorted(Path(args.corpus).glob("*.c")):
        def compile_with(command: list[str]) -> str:
            done = subprocess.run(command + options + ["-c", str(program), "-o", null],
                                  capture_output=True, check=False)
            return verdict(done.returncode)
        records.append({
            "program": program.name,
            "identity": args.identity,
            "reference": compile_with([args.reference]),
            "bcc": compile_with([args.bcc, f"--compiler-identity={args.identity}"]),
        })
    if args.json:
        with open(args.json, "w", encoding="utf-8") as out:
            for record in records:
                out.write(json.dumps(record) + "\n")
    differing = disagreements(records)
    print(f"{args.identity}: {len(differing)} of {len(records)} programs differ")
    for record in differing:
        print(f"  {record['program']}: reference {record['reference']}s, bcc {record['bcc']}s")
    return 0


# --- builds-summary -----------------------------------------------------------

def add_builds_summary(commands) -> None:
    summary = commands.add_parser(
        "builds-summary", help="list real_world_builds.py results in a directory")
    summary.add_argument("directory")
    summary.set_defaults(run=run_builds_summary)


def build_summary(record: dict) -> list[tuple]:
    """The steps of one build that failed or report a summary."""
    return [(step["name"], step.get("status"), step.get("summary"))
            for step in record["steps"]
            if step.get("summary") or step.get("status") != "pass"]


def run_builds_summary(args) -> int:
    for path in sorted(Path(args.directory).glob("*.json")):
        record = json.loads(path.read_text(encoding="utf-8"))
        print(path.stem, record["status"], str(build_summary(record))[:220])
    return 0


# --- ci-timings ---------------------------------------------------------------

TEST_JOBS = {"Tests": "linux", "Tests (Windows)": "windows"}
TEST_STEP = "Run cargo test --all-targets"


def add_ci_timings(commands) -> None:
    timings = commands.add_parser(
        "ci-timings", help="read the test step's duration and test counts of CI runs (gh)")
    timings.add_argument("runs", nargs="+", help="GitHub Actions run ids")
    timings.set_defaults(run=run_ci_timings)


def instant(stamp: str) -> datetime.datetime:
    return datetime.datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def test_step(job: dict) -> tuple[datetime.datetime, datetime.datetime] | None:
    """When a job's `cargo test --all-targets` step started and completed."""
    for step in job["steps"]:
        if step["name"].startswith(TEST_STEP):
            return instant(step["startedAt"]), instant(step["completedAt"])
    return None


def minutes(start: datetime.datetime, end: datetime.datetime) -> float:
    return round((end - start).total_seconds() / 60, 1)


def build_finished(log: str) -> datetime.datetime | None:
    """When cargo finished building the tests, from a job's log."""
    for line in log.splitlines():
        # cargo colors the word: `\x1b[1m\x1b[92m    Finished\x1b[0m`.
        if re.search(r"Finished.*`test` profile", line):
            stamp = re.search(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z", line)
            if stamp:
                return instant(stamp.group(0))
    return None


def test_results(log: str) -> list[tuple[int, float]]:
    """Each test binary's passed count and seconds, from a job's log."""
    results = []
    for line in log.splitlines():
        if "test result:" not in line:
            continue
        passed = re.search(r"(\d+) passed", line)
        seconds = re.search(r"finished in ([0-9.]+)s", line)
        if passed and seconds:
            results.append((int(passed.group(1)), float(seconds.group(1))))
    return results


def run_ci_timings(args) -> int:
    def gh(*arguments: str) -> str:
        return subprocess.run(["gh", *arguments], capture_output=True, text=True,
                              check=True).stdout
    for run in args.runs:
        view = json.loads(gh("run", "view", run, "--json", "jobs,headSha,createdAt"))
        row = {"run": run, "sha": view["headSha"][:9], "date": view["createdAt"][:10]}
        for job in view["jobs"]:
            platform = TEST_JOBS.get(job["name"])
            step = test_step(job) if platform else None
            if step is None:
                continue
            row[f"{platform}_step_minutes"] = minutes(*step)
            log = gh("run", "view", "--log", "--job", str(job["databaseId"]))
            finished = build_finished(log)
            if finished:
                row[f"{platform}_build_minutes"] = minutes(step[0], finished)
            largest = sorted(test_results(log), key=lambda result: -result[0])[:2]
            row[f"{platform}_largest"] = [(count, round(seconds / 60, 1))
                                          for count, seconds in largest]
        print(json.dumps(row), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
