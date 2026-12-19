#!/usr/bin/env python3
"""Survey existing GCC execute sources through bcc's interpreter and native arms.

Arms A0/A1 build through LLVM; B0/B1 through bcc's own native back end
(docs/design/native-backend.md), whose refusals are classified as
native-unsupported. --arms selects a subset. W0/W1, which only --arms
selects, compile for wasm32-wasip1 through bcc's WebAssembly back end
whatever --target says and run the module under Node's WASI
(scripts/wasm/run.mjs, `node` on PATH); their refusals are wasm-unsupported,
an undefined symbol is a link error, and a trap is a wrong result whose
trap_kind is the engine's message.

No downloads or source rewrites. This is an exploratory single-file survey,
not DejaGnu: the unconditional dg-options/dg-additional-options bcc implements
are passed to it as written and in source order (the GCC machine options of
GCC_SPELLINGS in bcc's own spelling); target selectors and
additional-source directives remain recorded.
Run after `cargo build --release`.

--target selects the triple every arm compiles for (default
x86_64-w64-windows-gnu); the native arms need a host that runs it. Generated
programs run under the deadline and, on POSIX hosts, under --memory-limit-mb.
--bcc-option adds a compiler option to every arm; it cannot name a target.
--output-anywhere lifts the rule that output stays beneath target/.
--x-file-options applies the options a source's DejaGnu `.x` file sets with a
top-level `set additional_flags ...` or `lappend additional_flags ...`
(compare-fp-3.x adds -fno-trapping-math), after the source's own; the other
Tcl in `.x` files (skips, expected failures, conditional flags) is recorded
as unapplied. Without it no `.x` file is read.
--implemented-options also passes every GCC `-f` option bcc implements
(scripts/gcc_survey_options.list, which a unit test of bcc's keeps equal to
its option table), not only those named below; without it a count stays
comparable with the surveys before 2026-12-16.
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
import signal
import shlex
import shutil
import subprocess
import sys
import time

import crash_dialogs
from run_gcc_torture import ANSI, ERROR_HEADING, ROOT, VERSION, evidence, sha512

# Every program this module starts inherits the error mode, so suppress crash
# dialogs on import: callers that use these functions without main() are
# covered too.
crash_dialogs.suppress()


TARGET = "x86_64-w64-windows-gnu"
ARMS = {
    # Tests such as fprintf-2.c write and read back temporary files.
    "interpret": ["--interpret", "--interpret-allow-fs"],
    "interpret-bcc": ["--interpret", "--interpret-allow-fs", "--opt=bcc"],
    "A0": ["--llvm-opt=O0"],
    "A1": ["--opt=bcc", "--llvm-opt=O2", "--llvm-codegen-only"],
    "B0": ["--backend=native"],
    "B1": ["--opt=bcc", "--backend=native"],
}
# Arms that only --arms selects: the default set stays the six above, so a
# count stays comparable with earlier surveys.
WASM_TARGET = "wasm32-wasip1"
WASM_ARMS = {"W0": [], "W1": ["--opt=bcc"]}
WASM_RUNNER = ROOT / "scripts/wasm/run.mjs"
CLASSES = ("pass", "frontend-error", "lowering-unsupported", "abi-unsupported",
           "native-unsupported", "wasm-unsupported", "compiler-crash", "interpreter-trap", "wrong-result", "timeout",
           "link-error")
LOWERING = re.compile(r"not yet supported by lowering: (.*)")
NATIVE = re.compile(r"not yet supported by the native back end: (.*?)(?: \(in @.*\))?$", re.M)
TRAP = re.compile(r"the interpreter stopped the program: (.*)")
WASM_UNSUPPORTED = re.compile(r"the WebAssembly back end does not support (.*?)(?: \(in function .*\))?$", re.M)
WASM_TRAP = re.compile(r"^trap: (.*)$", re.M)
# scripts/wasm/run.mjs could not compile or instantiate the module: the
# compiler wrote an invalid one, never the program's failure.
WASM_LOAD = re.compile(r"^(?:cannot instantiate|invalid module): (.*)$", re.M)
PANIC = re.compile(r"panicked at|stack overflow|fatal runtime error")
DG_OPTIONS = re.compile(r"\{\s*dg-(options|additional-options)\s+")
STANDARDS = set("c89 c90 iso9899:1990 iso9899:199409 c99 c9x iso9899:1999 "
                "iso9899:199x c11 c1x iso9899:2011 c17 c18 iso9899:2017 "
                "iso9899:2018 c23 c2x iso9899:2024 c2y gnu89 gnu90 gnu99 "
                "gnu9x gnu11 gnu1x gnu17 gnu18 gnu23 gnu2x gnu2y".split())
LANGUAGE_FLAGS = {"-fgnu89-inline", "-fno-gnu89-inline", "-w", "--suppress-warnings",
                  "-pedantic", "-Wpedantic", "-pedantic-errors", "-ffreestanding", "-fhosted",
                  "-nostdinc", "-nostdlibinc", "-nobuiltininc",
                  "--nostdinc", "--nostdlibinc", "--nobuiltininc",
                  "--no-repeated-specifier-warnings",
                  # Code-generation contracts a test states: without them the
                  # test's signed overflow or implicit declarations are errors
                  # in the program rather than in the compiler. Both polarities
                  # of each pass through untranslated, so that bcc resolves a
                  # later option against an earlier one as GCC does.
                  # -fpermissive has an effect under the GCC identity only, as
                  # Clang ignores it.
                  "-fpermissive", "-fno-permissive", "-fwrapv", "-fno-wrapv",
                  "-fstrict-overflow", "-fno-strict-overflow", "-ftrapv", "-fno-trapv",
                  "-ftrapping-math", "-fno-trapping-math", "-ffast-math", "-fno-fast-math",
                  "-fcommon", "-fno-common", "-finline", "-fno-inline",
                  "-fbuiltin", "-fno-builtin", "-fomit-frame-pointer", "-fno-omit-frame-pointer",
                  # GCC's default scalar storage order, which only the GCC
                  # identity applies (Clang has no such option).
                  "-fsso-struct=big-endian", "-fsso-struct=little-endian",
                  "-fsso-struct=native",
                  # Floating and layout semantics bcc implements under GCC's
                  # spelling (middle-end.md, "Command line").
                  "-fsignaling-nans", "-fno-signaling-nans", "-fexceptions", "-fno-exceptions",
                  # Since 2026-12-15: refused for a trap in a cleanup's scope,
                  # and ignored on LLVM under Clang's identity, as by Clang.
                  "-fnon-call-exceptions", "-fno-non-call-exceptions",
                  # Dynamic rounding modes, since 2026-12-14.
                  "-frounding-math", "-fno-rounding-math",
                  "-fexcess-precision=standard", "-fexcess-precision=fast",
                  "-fno-signed-zeros", "-fsigned-zeros",
                  "-mms-bitfields", "-mno-ms-bitfields",
                  # Guarded frames, on both back ends since 2026-12-12.
                  "-fstack-protector", "-fstack-protector-strong",
                  "-fstack-protector-all", "-fstack-protector-explicit", "-fno-stack-protector",
                  "-fshort-wchar", "-fno-short-wchar",
                  # Sibling calls, on both back ends since 2026-12-13, at every
                  # optimization level the option is given.
                  "-foptimize-sibling-calls", "-fno-optimize-sibling-calls"}
# Every GCC `-f` option bcc implements, one spelling a line; a line starting
# with `!` is an option the runners never pass (`#` starts a comment).
# `the_survey_option_list_matches_the_options_bcc_implements` in
# src/cli/tests.rs fails when bcc's option table and this list differ.
IMPLEMENTED_OPTIONS = Path(__file__).with_name("gcc_survey_options.list")


def implemented_options(path=IMPLEMENTED_OPTIONS):
    """The options of `path` the runners pass with --implemented-options."""
    entries = (line.split("#", 1)[0].strip() for line in path.read_text(encoding="utf-8").splitlines())
    return {entry for entry in entries if entry and not entry.startswith("!")}


def use_implemented_options():
    """Pass every implemented option from now on (--implemented-options)."""
    LANGUAGE_FLAGS.update(implemented_options())


# GCC machine options whose effect bcc's own command line spells otherwise
# (its GCC personality maps them the same way): passed in bcc's spelling.
GCC_SPELLINGS = {"-mgeneral-regs-only": "--general-regs-only", "-muintr": "--user-interrupts"}
MSVC_GROUPS = "extensions declspec int-types calling-conventions type-qualifiers inline seh asm pragma anonymous-structs va-args".split()
LANGUAGE_FLAGS.update(f"-{prefix}{group}" for prefix in ("fms-", "fno-ms-") for group in MSVC_GROUPS)
VALUE_FLAGS = {"-D", "-U", "-I", "-include", "-iquote", "-isystem", "-idirafter", "--sysroot",
               "--iquote", "--isystem", "--idirafter", "--include-directory", "--source-date-epoch"}


def source_options(source, evaluate=None):
    """Apply bcc front-end flags, retaining unsupported tokens and selectors.

    dg-options replaces the base list; dg-additional-options appends to it.
    DejaGnu target/effective-target expressions are not evaluated unless
    `evaluate` is given (run_gcc_dg_execute.py's --target-selectors): it maps
    a selector to True (apply the directive), False (drop it) or None (leave
    it deferred).
    Back-end/output options cannot override the four survey arms.
    """
    base, additional, directives = [], [], []
    for match in DG_OPTIONS.finditer(source):
        text, end = directive_word(source, match.end())
        if text is None:
            continue
        selector, end, closed = directive_rest(source, end)
        record = {"directive": match[1], "text": text, "selector": selector,
                  "applied_options": [], "unsupported_options": []}
        directives.append(record)
        if not closed:
            record["deferred_reason"] = "unterminated directive"
            continue
        if selector:
            decided = evaluate(selector) if evaluate else None
            if decided is None:
                record["deferred_reason"] = "target selector not evaluated"
                continue
            if not decided:
                record["deferred_reason"] = "target selector false for the target"
                continue
        try:
            tokens = shlex.split(text)
        except ValueError:
            record["deferred_reason"] = "malformed option quoting"
            continue
        applied, unsupported = supported_options(tokens)
        record.update(applied_options=applied, unsupported_options=unsupported)
        if match[1] == "options":
            base = applied
        else:
            additional.extend(applied)
    return {"applied_options": base + additional,
            "unsupported_options": [flag for item in directives for flag in item["unsupported_options"]],
            "option_directives": directives}


def directive_rest(source, end):
    """The rest of a directive after its word: its selector, end and closure.

    Finds the closing outer brace without confusing quoted strings or nested
    target selector braces for the end of the directive. Returns the text
    before that brace, stripped, the offset after it, and whether it was
    found.
    """
    depth, quoted, escaped, start = 1, False, False, end
    while end < len(source) and depth:
        char = source[end]
        if escaped:
            escaped = False
        elif char == "\\":
            escaped = True
        elif char == '"':
            quoted = not quoted
        elif not quoted:
            depth += (char == "{") - (char == "}")
        end += 1
    return source[start:end - 1].strip(), end, not depth


X_FLAGS = re.compile(r"(set|lappend)\s+additional_flags\s+(.*)")
# Top-level `.x` statements that change nothing for the survey.
X_INERT = re.compile(r"return\s+0;?|load_lib\s+\S+|global\s+[\w\s]+")


def x_file_options(path):
    """The options a source's `.x` file sets unconditionally, or None.

    Only the trivial Tcl forms are read: a top-level `set additional_flags
    WORDS` replaces the list and `lappend additional_flags WORDS` extends
    it, each word quoted with "" or bare and split into options as DejaGnu
    splits the list. Every other top-level statement
    but `return 0`, `load_lib` and `global`, and any statement inside a
    block that names additional_flags, is listed as unapplied; a test the
    file would skip (`return 1`) still runs.
    """
    x_file = path.with_suffix(".x")
    if not x_file.is_file():
        return None
    tokens, unapplied, depth = [], [], 0
    for line in x_file.read_text(encoding="utf-8", errors="replace").splitlines():
        statement = line.strip()
        if statement and not statement.startswith("#"):
            if depth == 0 and (match := X_FLAGS.fullmatch(statement)):
                try:
                    # DejaGnu splits the flags string again.
                    words = [flag for word in shlex.split(match[2]) for flag in word.split()]
                except ValueError:
                    unapplied.append(statement)
                else:
                    tokens = words if match[1] == "set" else tokens + words
            elif depth or not X_INERT.fullmatch(statement):
                if depth == 0 or "additional_flags" in statement:
                    unapplied.append(statement)
        depth = max(0, depth + statement.count("{") - statement.count("}"))
    applied, unsupported = supported_options(tokens)
    return {"file": x_file.name, "applied_options": applied, "unsupported_options": unsupported,
            "unapplied": unapplied}


def directive_word(source, start):
    """Read a directive's option list, which Tcl quotes with "" or with {}.

    Returns the text between the delimiters and the offset after the closing
    one, or (None, start) for an unquoted or unterminated word. A braced word
    keeps its inner quotes (`{ "-fwrapv" }` in 930529-1.c), which the caller's
    shell-style split then removes as the compiler driver's shell would.
    """
    if source[start:start + 1] == '"':
        closing = re.compile(r'(?:\\.|[^"\\])*"').match(source, start + 1)
        return (source[start + 1:closing.end() - 1], closing.end()) if closing else (None, start)
    if source[start:start + 1] != "{":
        return None, start
    depth, end = 1, start + 1
    while end < len(source) and depth:
        if source[end] == "\\":
            end += 1
        else:
            depth += (source[end] == "{") - (source[end] == "}")
        end += 1
    return (None, start) if depth else (source[start + 1:end - 1].strip(), end)


def supported_options(tokens):
    """Whitelist spellings/values accepted by cli/{arguments,search}.rs.

    An applied option keeps its spelling and its place among the others: bcc
    takes the last of two contradicting options, as GCC does, so the runner
    neither drops the second nor adds options the source did not state.
    """
    applied, unsupported = [], []
    index = 0
    while index < len(tokens):
        flag = tokens[index]
        index += 1
        if flag in LANGUAGE_FLAGS:
            applied.append(flag)
        elif flag in GCC_SPELLINGS:
            applied.append(GCC_SPELLINGS[flag])
        elif flag in {"-std", "--std"} or flag in VALUE_FLAGS:
            if index == len(tokens):
                unsupported.append(flag)
                continue
            value = tokens[index]
            index += 1
            if flag in {"-std", "--std"} and value not in STANDARDS:
                unsupported.extend([flag, value])
            else:
                applied.extend([flag, value])
        elif flag.startswith(("-std=", "--std=")):
            (applied if flag.split("=", 1)[1] in STANDARDS else unsupported).append(flag)
        elif flag.startswith(("-D", "-U", "-I")) and len(flag) > 2:
            applied.append(flag)
        elif flag.startswith("-fno-builtin-") and len(flag) > len("-fno-builtin-"):
            applied.append(flag)
        elif any(flag.startswith(prefix + "=") for prefix in VALUE_FLAGS if prefix.startswith("--")):
            applied.append(flag)
        elif any(flag.startswith(prefix) and len(flag) > len(prefix)
                 for prefix in ("-iquote", "-isystem", "-idirafter")):
            applied.append(flag)
        else:
            unsupported.append(flag)
    return applied, unsupported


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True,
                        help="Existing GCC release root, gcc.c-torture root, or execute directory")
    parser.add_argument("--bcc", type=Path, default=ROOT / "target/x86_64-pc-windows-gnu/release/bcc-rust.exe")
    parser.add_argument("--output", type=Path, default=ROOT / "target/compiler-corpus/execute")
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--timeout", type=float, default=10)
    parser.add_argument("--limit", type=int)
    parser.add_argument("--match", action="append", default=[], help="Repeatable execute-relative glob")
    parser.add_argument("--recursive", action="store_true", help="Also include ieee/ and builtins/")
    parser.add_argument("--arms", help=f"Comma-separated arms (default: all of {','.join(ARMS)}; "
                        f"also {','.join(WASM_ARMS)})")
    parser.add_argument("--target", default=TARGET,
                        help="Target triple for every arm; the host must run its programs (default: %(default)s)")
    parser.add_argument("--memory-limit-mb", type=int, default=1024,
                        help="Address-space cap for each generated program on POSIX hosts; 0 disables it "
                             "(default: %(default)s)")
    parser.add_argument("--bcc-option", action="append", default=[], metavar="OPTION",
                        help="Repeatable extra compiler option for every arm, before the source's own "
                             "(for example --bcc-option=--compiler-identity=gcc)")
    parser.add_argument("--output-anywhere", action="store_true",
                        help="Allow --output outside this worktree's target/")
    parser.add_argument("--x-file-options", action="store_true",
                        help="Apply the additional_flags a source's .x file sets unconditionally")
    parser.add_argument("--implemented-options", action="store_true",
                        help="Pass every GCC -f option bcc implements (gcc_survey_options.list)")
    args = parser.parse_args()
    if args.implemented_options:
        use_implemented_options()
    if args.arms:
        unknown = [arm for arm in args.arms.split(",") if arm not in known_arms()]
        if unknown:
            parser.error(f"unknown arms {unknown}; known: {list(known_arms())}")
        select_arms(args.arms.split(","))
    if complaint := missing_runtime():
        parser.error(complaint)
    if args.jobs < 1 or args.timeout <= 0 or (args.limit is not None and args.limit < 1):
        parser.error("jobs, timeout and limit must be positive")
    if args.memory_limit_mb < 0:
        parser.error("the memory limit cannot be negative")
    if conflict := target_option(args.bcc_option):
        parser.error(f"--bcc-option={conflict} would override the recorded target; use --target")
    args.bcc = args.bcc.resolve(strict=True)
    args.source = args.source.resolve(strict=True)
    args.output = args.output.resolve()
    if not args.output_anywhere and not args.output.is_relative_to((ROOT / "target").resolve()):
        parser.error("all output must be beneath this worktree's target/")
    if args.output.exists():
        parser.error("choose a fresh --output directory")
    execute = source_directory(args.source)
    files = sorted(execute.rglob("*.c") if args.recursive else execute.glob("*.c"))
    files = [path for path in files if not args.match or any(
        fnmatchcase(path.relative_to(execute).as_posix(), pattern) for pattern in args.match)]
    if args.limit is not None:
        files = files[:args.limit]
    if not files:
        parser.error("no execute sources matched")
    args.output.mkdir(parents=True)
    environment = os.environ.copy()
    for variable in ("CPATH", "C_INCLUDE_PATH", "CPLUS_INCLUDE_PATH", "OBJC_INCLUDE_PATH"):
        environment.pop(variable, None)
    environment["NO_COLOR"] = "1"
    metadata = {
        "utc": datetime.now(timezone.utc).isoformat(), "gcc_release": VERSION,
        "source": str(execute), "recursive": args.recursive,
        "bcc": str(args.bcc), "bcc_sha512": sha512(args.bcc), "target": args.target,
        "memory_limit_mb": args.memory_limit_mb if os.name == "posix" else None,
        "arms": ARMS, "bcc_options": args.bcc_option, "jobs": args.jobs, "timeout_seconds": args.timeout,
        **({"wasm_target": WASM_TARGET} if WASM_ARMS.keys() & ARMS.keys() else {}),
        "match": args.match, "limit": args.limit, "host": platform.platform(),
        **({"x_file_options": True} if args.x_file_options else {}),
        **({"implemented_options": True} if args.implemented_options else {}),
        "python_version": platform.python_version(),
        "git_head": invoke(["git", "rev-parse", "HEAD"], args.timeout, environment, ROOT)["stdout"].strip(),
        "git_status": invoke(["git", "status", "--short"], args.timeout, environment, ROOT)["stdout"],
    }
    (args.output / "manifest.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    rows = []
    started = time.perf_counter()
    print(f"Surveying {len(files)} execute files with {args.jobs} workers: {args.output}", flush=True)
    with (args.output / "results.jsonl").open("w", encoding="utf-8") as progress:
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            futures = [pool.submit(survey_file, path, execute, args, environment) for path in files]
            for future in as_completed(futures):
                row = future.result()
                rows.append(row)
                progress.write(json.dumps(row) + "\n")
                progress.flush()
                if len(rows) % 100 == 0 or len(rows) == len(files):
                    counts = Counter(run["status"] for row in rows for run in row["arms"].values())
                    print(f"{len(rows)}/{len(files)} in {time.perf_counter() - started:.1f}s: {dict(counts)}", flush=True)
    rows.sort(key=lambda row: row["file"])
    metadata["elapsed_seconds"] = round(time.perf_counter() - started, 3)
    totals = summary(rows)
    metadata["source_options"] = {row["file"]: {key: row[key] for key in
                                  ("applied_options", "unsupported_options", "option_directives")}
                                  for row in rows}
    (args.output / "manifest.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    (args.output / "results.json").write_text(
        json.dumps({"metadata": metadata, "summary": totals, "files": rows}, indent=2) + "\n", encoding="utf-8")
    (args.output / "summary.md").write_text(markdown_summary(totals, metadata), encoding="utf-8")
    print(json.dumps({"counts": totals["counts"], "disagreements": len(totals["disagreements"]),
                      "crashes": len(totals["crashes"])}, indent=2), flush=True)
    return int(bool(totals["crashes"] or totals["disagreements"] or any(
        run["status"] in {"wrong-result", "timeout"} for row in rows for run in row["arms"].values())))


def target_option(options):
    """The first --bcc-option that names a target, in any spelling bcc reads.

    Every arm's command and the manifest take the target from --target; a
    second one later on the command line would win in bcc and leave the
    manifest describing a survey that did not run.
    A response file (`@file`) is refused with it: bcc's Clang personality
    reads its options, which may name a target the runner cannot see.
    """
    return next((option for option in options
                 if re.fullmatch(r"--?target(?:=.*)?", option) or option.startswith("@")), None)


def known_arms():
    """Every arm --arms can name."""
    return {**ARMS, **WASM_ARMS}


def select_arms(names):
    """Restrict the survey, its summary and its manifest to these arms."""
    global ARMS
    ARMS = {name: known_arms()[name] for name in names}


def arm_build(arm, target, work):
    """The target an arm compiles for, and the file it writes (None: interpreted)."""
    if arm in WASM_ARMS:
        return WASM_TARGET, work / "test.wasm"
    return target, None if arm.startswith("interpret") else work / "test.exe"


def program_command(arm, program):
    """The command that runs an arm's program."""
    if arm in WASM_ARMS:
        return ["node", "--no-warnings", str(WASM_RUNNER), str(program)]
    return [str(program)]


def missing_runtime():
    """The complaint when a selected WebAssembly arm cannot run its modules
    (no `node` on PATH), checked before the survey starts; else None."""
    if WASM_ARMS.keys() & ARMS.keys() and shutil.which("node") is None:
        return "the WebAssembly arms run modules under Node, and `node` is not on PATH"
    return None


def program_memory_limit(arm, memory_limit_mb):
    """No address-space cap for Node, whose WebAssembly memories reserve far
    more address space than they commit."""
    return 0 if arm in WASM_ARMS else memory_limit_mb


def classify(result, phase):
    """phase is interpret, compile, or execute; program exits are never crashes."""
    stderr = ANSI.sub("", result["stderr"])
    errors = ERROR_HEADING.findall(stderr)
    detail = errors[0] if errors else None
    status = "pass"
    constructs = []
    trap_kind = None
    if result["timeout"]:
        status = "timeout"
    elif phase == "execute":
        if match := WASM_LOAD.search(stderr):
            status = "compiler-crash"
            detail = f"the module does not load: {match[1]}"
        elif result["exit"] != 0:
            status = "wrong-result"
            if match := WASM_TRAP.search(stderr):
                trap_kind = detail = match[1]
    elif PANIC.search(stderr):
        status = "compiler-crash"
    elif match := TRAP.search(stderr):
        status = "interpreter-trap"
        detail = re.sub(r" \(in @.*", "", match[1])
        trap_kind = detail
    elif "not yet supported by lowering:" in stderr:
        status = "lowering-unsupported"
        constructs = sorted(set(LOWERING.findall(stderr)))
    elif "construct not supported by code generation: its type was not analyzed" in stderr:
        status = "lowering-unsupported"
        constructs = ["type not analyzed by semantic analysis"]
    elif re.search(r"not (?:yet )?supported by ABI lowering|unsupported by ABI lowering", stderr):
        status = "abi-unsupported"
    elif "not yet supported by the native back end:" in stderr:
        status = "native-unsupported"
        constructs = sorted(set(NATIVE.findall(stderr)))
    elif "the WebAssembly back end does not support" in stderr:
        status = "wasm-unsupported"
        constructs = sorted(set(WASM_UNSUPPORTED.findall(stderr)))
    elif re.search(r"^error: undefined symbols?: ", stderr, re.M):
        status = "link-error"
    elif "internal error:" in stderr or "invalid IR" in stderr:
        status = "compiler-crash"
    elif "cannot build `" in stderr:
        # Invalid emitted LLVM IR or native assembly is a compiler defect, not
        # a link limitation.
        status = "compiler-crash" if re.search(
            r"\.(?:ll|s):\d+:\d+: error:|LLVM ERROR:|PLEASE submit a bug report", stderr) else "link-error"
    elif errors:
        status = "frontend-error"
    elif result["exit"] != 0:
        status = "wrong-result" if phase == "interpret" and 0 < result["exit"] <= 255 else "compiler-crash"
    return {"status": status, "detail": detail, "constructs": constructs, "trap_kind": trap_kind}


def survey_file(path, execute, args, environment):
    relative = path.relative_to(execute).as_posix()
    source = path.read_text(encoding="utf-8", errors="replace")
    row = {"file": relative, "source_sha512": sha512(path),
           "dg_directives": re.findall(r"\{ dg-[^\n]*", source), **source_options(source), "arms": {}}
    x_options = x_file_options(path) if getattr(args, "x_file_options", False) else None
    if x_options is not None:
        row["x_file"] = x_options
        row["applied_options"] = row["applied_options"] + x_options["applied_options"]
    for arm, flags in ARMS.items():
        work = args.output / "work" / relative / arm
        work.mkdir(parents=True)
        env = {**environment, "TMP": str(work), "TEMP": str(work), "TMPDIR": str(work)}
        target, exe = arm_build(arm, args.target, work)
        command = [str(args.bcc), str(path), f"--target={target}", *args.bcc_option, *row["applied_options"], *flags]
        phase = "compile" if exe else "interpret"
        if phase == "compile":
            command += ["-o", str(exe)]
        result = invoke(command, args.timeout, env, work)
        run = {**classify(result, phase), "command": command,
               "compile": evidence(result, args.output / "logs" / relative / (arm + ".compile.log"))}
        if phase == "compile" and run["status"] == "pass":
            if not exe.is_file():
                run.update(status="compiler-crash", detail="compiler returned success without an executable")
            else:
                result = invoke(program_command(arm, exe), args.timeout, env, work,
                                program_memory_limit(arm, args.memory_limit_mb))
                run.update(classify(result, "execute"))
                run["execute"] = evidence(result, args.output / "logs" / relative / (arm + ".execute.log"))
        row["arms"][arm] = run
    row["disagreement"] = disagreement(row["arms"])
    return row


def disagreement(arms):
    """Keep all status differences, including capability gaps, for review."""
    return len({run["status"] for run in arms.values()}) > 1


def summary(rows):
    return {
        "files": len(rows),
        "counts": {arm: {status: sum(row["arms"][arm]["status"] == status for row in rows)
                         for status in CLASSES} for arm in ARMS},
        # Count sources, rather than multiplying a shared refusal by four arms.
        "unsupported": Counter(construct for row in rows for construct in {
            item for run in row["arms"].values() for item in run["constructs"]}).most_common(20),
        "crashes": [{"file": row["file"], "arm": arm, "detail": run["detail"]}
                    for row in rows for arm, run in row["arms"].items() if run["status"] == "compiler-crash"],
        "disagreements": [{"file": row["file"], "arms": {arm: run["status"] for arm, run in row["arms"].items()},
                           "pass_vs_wrong": any(run["status"] == "pass" for run in row["arms"].values()) and
                           any(run["status"] == "wrong-result" for run in row["arms"].values())}
                          for row in rows if row["disagreement"]],
    }


def markdown_summary(totals, metadata):
    lines = [f"GCC {VERSION} execute survey", "", f"{totals['files']} sources; target `{metadata['target']}`; "
             f"{metadata['elapsed_seconds']} seconds. See manifest.json for compiler identity and flags.", "",
             "| Class | " + " | ".join(ARMS) + " |", "| --- | " + " | ".join("---:" for _ in ARMS) + " |"]
    for status in CLASSES:
        lines.append("| " + status + " | " + " | ".join(str(totals["counts"][arm][status]) for arm in ARMS) + " |")
    lines += ["", "Top unsupported constructs (source counts):", ""]
    lines += [f"- {construct}: {count}" for construct, count in totals["unsupported"]]
    lines += ["", "Compiler crashes:", ""]
    lines += [f"- `{item['file']}` {item['arm']}: {item['detail']}" for item in totals["crashes"]] or ["None."]
    lines += ["", "Arm disagreements (capability gaps included; pass/wrong-result marked):", ""]
    lines += [f"- `{item['file']}`: {item['arms']}" + (" **pass/wrong-result**" if item["pass_vs_wrong"] else "")
              for item in totals["disagreements"]] or ["None."]
    return "\n".join(lines) + "\n"


def source_directory(source):
    for candidate in (source / "gcc/testsuite/gcc.c-torture/execute", source / "execute", source):
        if candidate.is_dir() and next(candidate.glob("*.c"), None) is not None:
            return candidate
    raise ValueError(f"no execute directory at {source}")


def invoke(command, timeout, environment, cwd, memory_limit_mb=0):
    """Capture evidence and kill descendants too when a deadline expires.

    A positive memory_limit_mb caps the address space of a generated program on
    POSIX hosts; the compiler is never capped, because its arenas reserve far
    more address space than they commit.

    On POSIX the program reads an empty standard input, since it runs in a
    session of its own and must not take the survey terminal's input; on
    Windows it inherits the survey's, as it always has.
    """
    started = time.perf_counter()
    posix = os.name == "posix"
    if posix and memory_limit_mb > 0:
        # Python would add LC_CTYPE to a C-locale environment (PEP 538); the
        # launcher restores the variable that turns that off before it execs.
        coercion = environment.get("PYTHONCOERCECLOCALE")
        environment = {**environment, "PYTHONCOERCECLOCALE": "0"}
        command = [sys.executable, "-c", LIMIT_LAUNCHER, str(memory_limit_mb),
                   "-" if coercion is None else "=" + coercion, *map(str, command)]
    process = subprocess.Popen(command, cwd=cwd, env=environment, stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE, stdin=subprocess.DEVNULL if posix else None,
                               start_new_session=posix)
    close_job = windows_job(process) if os.name == "nt" else None
    timed_out = False
    try:
        stdout, stderr = process.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        timed_out = True
        if os.name == "nt":
            close_job()
            close_job = None
            process.kill()
            stdout, stderr = process.communicate()
        else:
            os.killpg(process.pid, signal.SIGKILL)
            process.kill()
            stdout, stderr = drain(process)
    finally:
        if close_job is not None:
            close_job()
    return {"exit": None if timed_out else process.returncode, "timeout": timed_out,
            "seconds": round(time.perf_counter() - started, 4),
            "stdout": stdout.decode("utf-8", errors="replace"),
            "stderr": ANSI.sub("", stderr.decode("utf-8", errors="replace"))}


# How long a killed program's output pipes may stay open before the runner
# stops reading them, as the differential test runner does (middle-end.md).
DRAIN_GRACE_SECONDS = 0.25


def drain(process):
    """Collect a killed program's output without waiting on its descendants.

    Killing the process group reaches every descendant that stayed in it. One
    that moved to a session of its own survives and holds the pipes open, so
    after the grace period the runner keeps what it has read and closes its
    ends: the deadline bounds the call whatever the program started.
    """
    try:
        return process.communicate(timeout=DRAIN_GRACE_SECONDS)
    except subprocess.TimeoutExpired as partial:
        process.stdout.close()
        process.stderr.close()
        process.wait()
        return partial.stdout or b"", partial.stderr or b""


# Runs in a process of its own between the runner and a generated program, so
# the runner's worker threads never run code between fork and exec
# (subprocess's preexec_fn can deadlock there). Torture programs may recurse or
# allocate without bound: the address-space limit turns that into a failed
# allocation or a fault in the program, and no core file is written for a
# program that aborts. A limit the survey inherited is never raised. The
# program must start as a direct launch would start it: Python ignores SIGPIPE
# and SIGXFSZ, a disposition exec preserves, so both go back to their default
# actions, and the environment is the caller's.
LIMIT_LAUNCHER = """
import os, resource, signal, sys
size = int(sys.argv[1]) * 1024 * 1024
inherited = [limit for limit in resource.getrlimit(resource.RLIMIT_AS) if limit != resource.RLIM_INFINITY]
size = min([size, *inherited])
resource.setrlimit(resource.RLIMIT_AS, (size, size))
resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
signal.signal(signal.SIGPIPE, signal.SIG_DFL)
signal.signal(signal.SIGXFSZ, signal.SIG_DFL)
if sys.argv[2] == "-":
    del os.environ["PYTHONCOERCECLOCALE"]
else:
    os.environ["PYTHONCOERCECLOCALE"] = sys.argv[2][1:]
try:
    os.execvp(sys.argv[3], sys.argv[3:])
except OSError as error:
    sys.exit(f"cannot start {sys.argv[3]}: {error}")
"""


def windows_job(process):
    """A kill-on-close job also stops clang/linker descendants holding pipes.

    The job replaces the crash_dialogs job as the child's innermost one, so it
    repeats that job's limit (see crash_dialogs.py).
    https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects
    """
    import ctypes as c
    from ctypes import wintypes as w

    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
    kernel.CloseHandle.argtypes = [w.HANDLE]
    if process.poll() is not None:
        return lambda: None
    job = crash_dialogs.create_job(crash_dialogs.KILL_ON_JOB_CLOSE
                                   | crash_dialogs.DIE_ON_UNHANDLED_EXCEPTION)
    if not kernel.AssignProcessToJobObject(job, int(process._handle)):
        error = c.get_last_error()
        kernel.CloseHandle(job)
        # Tiny native tests can finish between Popen and job assignment.
        # Their process handle is still valid, but Windows denies assignment
        # of an already terminated process. Preserve its completed evidence.
        try:
            process.wait(timeout=0.1)
            return lambda: None
        except subprocess.TimeoutExpired:
            pass
        process.kill()
        process.communicate()
        raise OSError(error, f"cannot assign a Windows process job: {process.args}")
    return lambda: kernel.CloseHandle(job)


if __name__ == "__main__":
    raise SystemExit(main())
