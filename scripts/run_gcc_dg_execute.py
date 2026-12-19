#!/usr/bin/env python3
"""Survey GCC's gcc.dg and gcc.dg/torture run tests through bcc's arms.

The gcc.dg counterpart of run_gcc_torture_execute.py, with the same arms,
classes, output files, deadline, memory cap and launcher. It selects the
`dg-do run` tests of gcc.dg and gcc.dg/torture as the surveys since
2026-12-11 have (`select_tests`), leaves out the nine tests for other
architectures that the selection admits (OTHER_ARCHITECTURES), and compiles
each one alone with the unconditional dg-options and dg-additional-options
bcc implements, as the torture runner does.

Each of the following brings the run closer to DejaGnu and is off unless
asked for, so that a count taken without it stays reproducible:

--additional-sources
    Compile the files a test names in dg-additional-sources (from the
    test's directory) with it, after it, in one bcc command.
--target-selectors
    Evaluate the target selector of a dg-options, dg-additional-options,
    dg-additional-sources or dg-shouldfail directive for x86-64 Linux LP64
    (`evaluate_selector`), and expand `${srcdir}` in options to the
    testsuite directory. A selector the evaluator cannot decide leaves its
    directive unapplied; the directive is recorded and the summary lists it.
--shouldfail
    A test with dg-shouldfail passes when its program exits with a non-zero
    status (a signal included) and fails when it exits with 0. A selector on
    the directive needs --target-selectors to be decided.
--implemented-options
    Pass every GCC `-f` option bcc implements (gcc_survey_options.list,
    kept equal to bcc's option table by a unit test), such as
    -fstrict-flex-arrays and -funsigned-bitfields, not only the torture
    runner's list. Since 2026-12-16.

No downloads or source rewrites. The surveys run it as

    python3 scripts/run_gcc_dg_execute.py --source <gcc-15.2.0> --arms A0,B0 \\
        --bcc-option=--compiler-identity=gcc --target x86_64-unknown-linux-gnu \\
        --output <fresh directory> --output-anywhere --jobs 4 --timeout 60

--source is a GCC release root, its gcc/testsuite, or the gcc.dg directory.
--bcc-option adds a compiler option to every arm; it cannot name a target or
a response file. --output-anywhere lifts the rule that output stays beneath
target/.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
from datetime import datetime, timezone
from fnmatch import fnmatchcase
import json
import os
from pathlib import Path
import platform
import re
import time

import run_gcc_torture_execute as torture
from run_gcc_torture import ROOT, VERSION, evidence, sha512

# The triple whose selectors --target-selectors evaluates, as DejaGnu's
# `istarget` matches it.
TRIPLET = "x86_64-pc-linux-gnu"
# Effective targets the evaluator decides for x86-64 Linux LP64. Any other
# word is undecided.
EFFECTIVE_TARGETS = {"lp64": True, "int128": True, "ilp32": False, "ia32": False, "x32": False}

# The words of a `dg-do run` target selector that admit a test
# (dg_select.py of the 2026-12-11 survey): a test is selected when its
# selector names one of them, as a substring, or contains `!`. The
# substring rule admits `mips*-*-*` by `*-*-*`; OTHER_ARCHITECTURES drops
# what it wrongly admits.
ADMIT = ("linux", "*-*-gnu", "x86_64", "int128", "lp64", "fpic", "bitint", "mmap", "native", "int32",
         "double64", "c99_runtime", "stdint_types", "lto", "ilp32 || lp64", "int32plus", "*-*-*", "nonpic",
         "pthread", "trampolines", "size32plus", "ptr32plus", "large_double", "fenv", "dfp", "hard_float",
         "sync_", "alloca", "tls", "nonlocal_goto", "label_values", "indirect_jumps", "signal", "setjmp",
         "stdint", "fstack", "init_priority", "alias", "weak", "fgraphite", "pcc_bitfield_type_matters", "pie",
         "asm_goto_with_outputs", "automatic_stack_alignment", "inf", "heap_trampoline", "longlong64",
         "posix_memalign")
OTHER_ARCHITECTURES = {"var-expand3.c", "torture/mips-hilo-2.c", "torture/pr19683-1.c"} | {
    f"torture/arm-fp16-{name}.c"
    for name in ("int-convert-alt", "int-convert-ieee", "ops-1", "ops-2", "ops-3", "ops-4")}
DG_RUN = re.compile(r"dg-do\s+run\b([^\n]*)")
DIRECTIVE = re.compile(r"\{\s*dg-(additional-sources|shouldfail)\b")


def select_tests(gcc_dg):
    """The applicable run tests of gcc.dg and gcc.dg/torture, relative paths."""
    selected = []
    for directory in (gcc_dg, gcc_dg / "torture"):
        for path in sorted(directory.glob("*.c")):
            match = DG_RUN.search(path.read_text(encoding="utf-8", errors="replace"))
            if not match:
                continue
            target = re.search(r"\{\s*target\s+(.*)", match[1])
            if target and "!" not in target[1] and not any(word in target[1] for word in ADMIT):
                continue
            relative = path.relative_to(gcc_dg).as_posix()
            if relative not in OTHER_ARCHITECTURES:
                selected.append(relative)
    return selected


def evaluate_selector(selector):
    """Decide a DejaGnu target selector for x86-64 Linux LP64.

    Returns True, False or None (undecided). Only `target` selectors are
    read. A list of triplet globs holds when one matches TRIPLET; an
    expression combines words with `!`, `&&` and `||` and groups them in
    braces. A triplet glob is decided by matching; of the effective targets
    only EFFECTIVE_TARGETS are, and an undecided operand leaves the result
    undecided unless the other operand of `&&` is false or of `||` true.
    """
    tokens = unbraced(re.findall(r"\{|\}|&&|\|\||!|[^\s{}!&|]+", selector))
    if len(tokens) < 2 or tokens[0] != "target":
        return None
    tokens = unbraced(tokens[1:])
    try:
        value, end = expression(tokens, 0)
    except (IndexError, ValueError):
        return None
    if end == len(tokens):
        return value
    # A plain list of triplet globs, which DejaGnu takes as alternatives.
    if all(token not in "{}!" and token not in ("&&", "||") and "-" in token for token in tokens):
        return any(fnmatchcase(TRIPLET, glob) for glob in tokens)
    return None


def unbraced(tokens):
    """`tokens` without one pair of braces around all of them."""
    if tokens and tokens[0] == "{" and closing(tokens, 0) == len(tokens) - 1:
        return tokens[1:-1]
    return tokens


def closing(tokens, start):
    """The index of the brace that closes the one at `start`."""
    depth = 0
    for index in range(start, len(tokens)):
        depth += (tokens[index] == "{") - (tokens[index] == "}")
        if depth == 0:
            return index
    return -1


def expression(tokens, index):
    """`term (|| term)*`, with `&&` binding tighter, in three-valued logic."""
    value, index = conjunction(tokens, index)
    while index < len(tokens) and tokens[index] == "||":
        other, index = conjunction(tokens, index + 1)
        value = True if True in (value, other) else (None if None in (value, other) else False)
    return value, index


def conjunction(tokens, index):
    value, index = factor(tokens, index)
    while index < len(tokens) and tokens[index] == "&&":
        other, index = factor(tokens, index + 1)
        value = False if False in (value, other) else (None if None in (value, other) else True)
    return value, index


def factor(tokens, index):
    token = tokens[index]
    if token == "!":
        value, index = factor(tokens, index + 1)
        return (None if value is None else not value), index
    if token == "{":
        end = closing(tokens, index)
        inner = tokens[index + 1:end]
        if end > 0 and len(inner) > 1 and all("-" in item and item not in ("&&", "||") for item in inner):
            # A braced list of triplet globs, as `{ { i?86-*-* x86_64-*-* } && lp64 }` writes.
            return any(fnmatchcase(TRIPLET, glob) for glob in inner), end + 1
        value, index = expression(tokens, index + 1)
        if tokens[index] != "}":
            raise ValueError("unbalanced selector")
        return value, index + 1
    if token in ("}", "&&", "||"):
        raise ValueError("misplaced operator")
    if "-" in token:
        return fnmatchcase(TRIPLET, token), index + 1
    return EFFECTIVE_TARGETS.get(token), index + 1


def dg_options(source, srcdir, selectors):
    """The torture runner's options, with selectors decided if asked.

    With `selectors`, a directive whose selector holds is applied as an
    unconditional one would be, one whose selector fails is dropped, and
    one that cannot be decided stays deferred. `${srcdir}` expands to the
    testsuite directory.
    """
    if not selectors:
        return torture.source_options(source)
    return torture.source_options(source.replace("${srcdir}", str(srcdir)), evaluate_selector)


def directive_records(source, selectors):
    """dg-additional-sources and dg-shouldfail, each with its selector.

    The word is quoted with "" or {}, or bare (`dg-additional-sources
    pr83100-3.c`); dg-shouldfail's is an optional comment.
    """
    records = []
    for match in DIRECTIVE.finditer(source):
        start = match.end()
        while start < len(source) and source[start] in " \t":
            start += 1
        text, end = torture.directive_word(source, start)
        if text is None:
            word = re.match(r"[^\s{}]*", source[start:])[0]
            text, end = word, start + len(word)
        selector, _, closed = torture.directive_rest(source, end)
        record = {"directive": match[1], "text": text, "selector": selector}
        if not closed:
            record["deferred_reason"] = "unterminated directive"
        elif selector:
            decided = evaluate_selector(selector) if selectors else None
            if decided is None:
                record["deferred_reason"] = "target selector not evaluated"
            elif not decided:
                record["deferred_reason"] = "target selector false for the target"
        records.append(record)
    return records


def survey_test(path, gcc_dg, args, environment):
    relative = path.relative_to(gcc_dg).as_posix()
    source = path.read_text(encoding="utf-8", errors="replace")
    options = dg_options(source, gcc_dg.parent, args.target_selectors)
    directives = directive_records(source, args.target_selectors)
    extra = [record for record in directives if record["directive"] == "additional-sources"]
    shouldfail = [record for record in directives if record["directive"] == "shouldfail"]
    sources = []
    if args.additional_sources:
        for record in extra:
            if "deferred_reason" not in record:
                sources += [str(path.parent / name) for name in record["text"].split()]
    expect_failure = args.shouldfail and any("deferred_reason" not in record for record in shouldfail)
    row = {"file": relative, "source_sha512": sha512(path),
           "dg_directives": re.findall(r"\{ dg-[^\n]*", source), **options,
           "additional_sources": sources, "expect_failure": expect_failure,
           "unapplied": unapplied(options, directives, args), "arms": {}}
    for arm, flags in torture.ARMS.items():
        work = args.output / "work" / relative / arm
        work.mkdir(parents=True)
        env = {**environment, "TMP": str(work), "TEMP": str(work), "TMPDIR": str(work)}
        target, exe = torture.arm_build(arm, args.target, work)
        command = [str(args.bcc), str(path), *sources, f"--target={target}", *args.bcc_option,
                   *row["applied_options"], *flags]
        phase = "compile" if exe else "interpret"
        if phase == "compile":
            command += ["-o", str(exe)]
        result = torture.invoke(command, args.timeout, env, work)
        run = {**torture.classify(result, phase), "command": command,
               "compile": evidence(result, args.output / "logs" / relative / (arm + ".compile.log"))}
        if phase == "compile" and run["status"] == "pass":
            if not exe.is_file():
                run.update(status="compiler-crash", detail="compiler returned success without an executable")
            else:
                result = torture.invoke(torture.program_command(arm, exe), args.timeout, env, work,
                                        torture.program_memory_limit(arm, args.memory_limit_mb))
                run.update(torture.classify(result, "execute"))
                run["execute"] = evidence(result, args.output / "logs" / relative / (arm + ".execute.log"))
                if expect_failure:
                    run.update(expected_failure(run))
        elif phase == "interpret" and expect_failure:
            run.update(expected_failure(run))
        row["arms"][arm] = run
    row["disagreement"] = torture.disagreement(row["arms"])
    return row


def expected_failure(run):
    """The status of a run whose program DejaGnu expects to fail.

    A program that ended with a non-zero status or a signal (a wrong result
    otherwise) passes, and one that exited with 0 fails. A compiler failure,
    a module the WebAssembly engine cannot load (a compiler crash), an
    interpreter trap and a timeout keep their class: they are not the
    failure the test asks for.
    """
    if run["status"] == "wrong-result":
        return {"status": "pass", "detail": "failed as dg-shouldfail expects"}
    if run["status"] == "pass":
        return {"status": "wrong-result", "detail": "exited with 0; dg-shouldfail expects a failure"}
    return {}


def unapplied(options, directives, args):
    """What of the test's directives the run did not apply, and why."""
    items = [f"dg-{item['directive']} {item['text']!r}: {item['deferred_reason']}"
             for item in options["option_directives"] if "deferred_reason" in item]
    for item in directives:
        enabled = args.additional_sources if item["directive"] == "additional-sources" else args.shouldfail
        if not enabled:
            items.append(f"dg-{item['directive']} {item['text']!r}: not enabled")
        elif "deferred_reason" in item:
            items.append(f"dg-{item['directive']} {item['text']!r}: {item['deferred_reason']}")
    return items


def dg_directory(source):
    for candidate in (source / "gcc/testsuite/gcc.dg", source / "gcc.dg", source):
        if (candidate / "torture").is_dir() and next(candidate.glob("*.c"), None) is not None:
            return candidate
    raise ValueError(f"no gcc.dg directory at {source}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, required=True,
                        help="GCC release root, its gcc/testsuite, or the gcc.dg directory")
    parser.add_argument("--bcc", type=Path, default=ROOT / "target/x86_64-pc-windows-gnu/release/bcc-rust.exe")
    parser.add_argument("--output", type=Path, default=ROOT / "target/compiler-corpus/dg-execute")
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--timeout", type=float, default=10)
    parser.add_argument("--limit", type=int)
    parser.add_argument("--match", action="append", default=[], help="Repeatable gcc.dg-relative glob")
    parser.add_argument("--arms", help=f"Comma-separated arms (default: all of {','.join(torture.ARMS)}; "
                        f"also {','.join(torture.WASM_ARMS)})")
    parser.add_argument("--target", default=torture.TARGET,
                        help="Target triple for every arm; the host must run its programs (default: %(default)s)")
    parser.add_argument("--memory-limit-mb", type=int, default=1024,
                        help="Address-space cap for each generated program on POSIX hosts; 0 disables it "
                             "(default: %(default)s)")
    parser.add_argument("--bcc-option", action="append", default=[], metavar="OPTION",
                        help="Repeatable extra compiler option for every arm, before the test's own")
    parser.add_argument("--additional-sources", action="store_true",
                        help="Compile the files of dg-additional-sources with the test")
    parser.add_argument("--target-selectors", action="store_true",
                        help="Evaluate directive target selectors for x86-64 Linux LP64 and expand ${srcdir}")
    parser.add_argument("--shouldfail", action="store_true",
                        help="Expect a non-zero exit from a test with dg-shouldfail")
    parser.add_argument("--implemented-options", action="store_true",
                        help="Pass every GCC -f option bcc implements (gcc_survey_options.list)")
    parser.add_argument("--output-anywhere", action="store_true",
                        help="Allow --output outside this worktree's target/")
    args = parser.parse_args()
    if args.implemented_options:
        torture.use_implemented_options()
    if args.arms:
        unknown = [arm for arm in args.arms.split(",") if arm not in torture.known_arms()]
        if unknown:
            parser.error(f"unknown arms {unknown}; known: {list(torture.known_arms())}")
        torture.select_arms(args.arms.split(","))
    if complaint := torture.missing_runtime():
        parser.error(complaint)
    if args.target_selectors and torture.WASM_ARMS.keys() & torture.ARMS.keys():
        parser.error("--target-selectors decides selectors for x86-64 Linux LP64, not for the WebAssembly arms")
    if args.jobs < 1 or args.timeout <= 0 or (args.limit is not None and args.limit < 1):
        parser.error("jobs, timeout and limit must be positive")
    if args.memory_limit_mb < 0:
        parser.error("the memory limit cannot be negative")
    if conflict := torture.target_option(args.bcc_option):
        parser.error(f"--bcc-option={conflict} would override the recorded target; use --target")
    args.bcc = args.bcc.resolve(strict=True)
    args.source = args.source.resolve(strict=True)
    args.output = args.output.resolve()
    if not args.output_anywhere and not args.output.is_relative_to((ROOT / "target").resolve()):
        parser.error("all output must be beneath this worktree's target/")
    if args.output.exists():
        parser.error("choose a fresh --output directory")
    gcc_dg = dg_directory(args.source)
    files = [name for name in select_tests(gcc_dg)
             if not args.match or any(fnmatchcase(name, pattern) for pattern in args.match)]
    if args.limit is not None:
        files = files[:args.limit]
    if not files:
        parser.error("no gcc.dg run tests matched")
    args.output.mkdir(parents=True)
    environment = os.environ.copy()
    for variable in ("CPATH", "C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH", "OBJC_INCLUDE_PATH"):
        environment.pop(variable, None)
    environment["NO_COLOR"] = "1"
    metadata = {
        "utc": datetime.now(timezone.utc).isoformat(), "gcc_release": VERSION, "source": str(gcc_dg),
        "bcc": str(args.bcc), "bcc_sha512": sha512(args.bcc), "target": args.target,
        "memory_limit_mb": args.memory_limit_mb if os.name == "posix" else None,
        "arms": torture.ARMS, "bcc_options": args.bcc_option, "jobs": args.jobs,
        "timeout_seconds": args.timeout, "match": args.match, "limit": args.limit,
        "fidelity": {"additional_sources": args.additional_sources,
                     "target_selectors": args.target_selectors, "shouldfail": args.shouldfail,
                     "implemented_options": args.implemented_options},
        "host": platform.platform(), "python_version": platform.python_version(),
        "git_head": torture.invoke(["git", "rev-parse", "HEAD"], args.timeout, environment, ROOT)["stdout"].strip(),
        "git_status": torture.invoke(["git", "status", "--short"], args.timeout, environment, ROOT)["stdout"],
    }
    (args.output / "manifest.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    rows = []
    started = time.perf_counter()
    print(f"Surveying {len(files)} gcc.dg run tests with {args.jobs} workers: {args.output}", flush=True)
    with (args.output / "results.jsonl").open("w", encoding="utf-8") as progress:
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            futures = [pool.submit(survey_test, gcc_dg / name, gcc_dg, args, environment) for name in files]
            for future in as_completed(futures):
                row = future.result()
                rows.append(row)
                progress.write(json.dumps(row) + "\n")
                progress.flush()
                if len(rows) % 100 == 0 or len(rows) == len(files):
                    counts = Counter(run["status"] for row in rows for run in row["arms"].values())
                    print(f"{len(rows)}/{len(files)} in {time.perf_counter() - started:.1f}s: {dict(counts)}",
                          flush=True)
    rows.sort(key=lambda row: row["file"])
    metadata["elapsed_seconds"] = round(time.perf_counter() - started, 3)
    totals = torture.summary(rows)
    totals["pass_in_every_arm"] = sum(all(run["status"] == "pass" for run in row["arms"].values())
                                      for row in rows)
    totals["unapplied"] = {row["file"]: row["unapplied"] for row in rows if row["unapplied"]}
    (args.output / "manifest.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    (args.output / "results.json").write_text(
        json.dumps({"metadata": metadata, "summary": totals, "files": rows}, indent=2) + "\n", encoding="utf-8")
    (args.output / "summary.md").write_text(markdown_summary(totals, metadata), encoding="utf-8")
    print(json.dumps({"counts": totals["counts"], "pass_in_every_arm": totals["pass_in_every_arm"],
                      "disagreements": len(totals["disagreements"]), "crashes": len(totals["crashes"])},
                     indent=2), flush=True)
    return int(bool(totals["crashes"] or totals["disagreements"] or any(
        run["status"] in {"wrong-result", "timeout"} for row in rows for run in row["arms"].values())))


def markdown_summary(totals, metadata):
    text = torture.markdown_summary(totals, metadata).replace(
        f"GCC {VERSION} execute survey", f"GCC {VERSION} gcc.dg run-test survey", 1)
    enabled = [name for name, on in metadata["fidelity"].items() if on]
    lines = ["", f"Pass in every arm: {totals['pass_in_every_arm']}.", "",
             "Fidelity options: " + (", ".join(enabled) if enabled else "none") + ".", "",
             "Directives not applied:", ""]
    lines += [f"- `{name}`: {'; '.join(items)}" for name, items in totals["unapplied"].items()] or ["None."]
    return text + "\n".join(lines) + "\n"


if __name__ == "__main__":
    raise SystemExit(main())
