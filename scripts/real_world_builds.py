#!/usr/bin/env python3
"""Build real open-source C projects with a compiler as `CC` and run their tests.

Each project in the manifest (`real_world_builds.json`, beside this script)
names one or more release archives, pinned by SHA-256, and the documented
configure, build and test commands. `run` extracts a project's archives into
`OUTPUT/work/PROJECT-ARM`, runs each command as the unprivileged user under a
memory cap, a deadline and no network, and writes `OUTPUT/PROJECT-ARM.json`.
The compiler reaches the build through a generated wrapper,
`OUTPUT/bin/ARM/cc`, which logs every invocation (arguments, exit status, CPU
time, peak resident size) so that runs of two arms can be compared per
translation unit. `compare` reports the configure results (`config.h`
defines and the configure cache), test counts, outputs and compile CPU-time
ratios of two result files.

Nothing is downloaded unless `fetch` is asked to; `run` checks the archives'
hashes first. All work stays under the output directory, and the work tree
is removed when the run ends, on success, failure or interruption (SIGINT,
SIGTERM, SIGHUP), unless `--keep` is given; a tree a SIGKILLed run left is
removed by the next run of the same project and arm.

Arms (the compiler is `--cc`, or `--reference-cc` for the reference arms):

    bcc          bcc's default command line, LLVM back end
    bcc-native   bcc with `--backend=native`
    bcc-opt      bcc with `--opt=bcc`
    clang        the reference Clang
    gcc          the host GCC

`--personality gcc|clang` adds `--gcc-mode` or `--clang-mode` to the bcc arms,
passing the arm's own options through `-Xbcc`, and names the result
`PROJECT-ARM-PERSONALITY`.

Usage, from the repository root:

    python3 scripts/real_world_builds.py list
    python3 scripts/real_world_builds.py fetch --sources DIR [PROJECT...]
    python3 scripts/real_world_builds.py run --sources DIR --output DIR \\
        --cc BIN --project zlib --arm bcc [--jobs 3] [--memory-max 3G]
    python3 scripts/real_world_builds.py compare OUTPUT/zlib-clang.json \\
        OUTPUT/zlib-bcc.json
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tarfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
# The work tree's directory for the steps' temporary files (`TMPDIR`).
TEMPORARY = ".tmp"
MANIFEST = HERE / "real_world_builds.json"
DATA = HERE / "real_world_builds_data"

ARMS = {
    "bcc": ("cc", []),
    "bcc-native": ("cc", ["--backend=native"]),
    "bcc-opt": ("cc", ["--opt=bcc"]),
    "clang": ("reference", []),
    "gcc": ("reference", []),
}
PERSONALITIES = {"gcc": "--gcc-mode", "clang": "--clang-mode"}

# Set while a run is in progress, for the signal handler.
_ACTIVE = {"scope": None, "process": None, "work": None, "keep": False, "starting": False,
           "deferred": None, "partial": None}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("list", help="list the manifest's projects")
    fetch = commands.add_parser("fetch", help="download and check the archives")
    fetch.add_argument("--sources", type=Path, required=True)
    fetch.add_argument("projects", nargs="*")
    run = commands.add_parser("run", help="build and test one project in one arm")
    run.add_argument("--sources", type=Path, required=True)
    run.add_argument("--output", type=Path, required=True)
    run.add_argument("--project", required=True)
    run.add_argument("--arm", required=True, choices=sorted(ARMS))
    run.add_argument("--cc", type=Path, help="the compiler under test (bcc arms)")
    run.add_argument("--reference-cc", type=Path,
                     help="the reference compiler (clang and gcc arms)")
    run.add_argument("--personality", choices=sorted(PERSONALITIES))
    run.add_argument("--flag", action="append", default=[],
                     help="an extra compiler option (repeatable)")
    run.add_argument("--jobs", type=int, default=3)
    run.add_argument("--memory-max", default="3G")
    run.add_argument("--timeout-scale", type=float, default=1.0,
                     help="multiply every step's deadline (a debug compiler is slow)")
    run.add_argument("--no-sandbox", action="store_true",
                     help="no systemd scope or network namespace (for tests)")
    run.add_argument("--keep", action="store_true", help="keep the work tree")
    compare = commands.add_parser("compare", help="compare two result files")
    compare.add_argument("reference", type=Path)
    compare.add_argument("candidate", type=Path)
    report = commands.add_parser("report", help="a Markdown table of every result against its reference")
    report.add_argument("output", type=Path)
    args = parser.parse_args(argv)
    manifest = load_manifest()
    if args.command == "list":
        for name, project in sorted(manifest.items()):
            print(f"{name:12} {project['version']:12} {project.get('summary', '')}")
        return 0
    if args.command == "fetch":
        return fetch_archives(manifest, args.sources, args.projects or sorted(manifest))
    if args.command == "report":
        print(render_report(args.output))
        return 0
    if args.command == "compare":
        report = compare_results(load_result(args.reference), load_result(args.candidate))
        print(render_comparison(report))
        return 0
    return run_project(manifest, args)


# --- running one project in one arm -------------------------------------

def run_project(manifest, args):
    """Extract, configure, build and test; write the result file."""
    if args.project not in manifest:
        sys.exit(f"unknown project {args.project!r}; see `list`")
    project = manifest[args.project]
    kind, arm_flags = ARMS[args.arm]
    compiler = args.cc if kind == "cc" else args.reference_cc
    if compiler is None:
        sys.exit(f"arm {args.arm} needs --{'cc' if kind == 'cc' else 'reference-cc'}")
    flags = list(arm_flags)
    label = f"{args.project}-{args.arm}"
    if args.personality:
        if kind != "cc":
            sys.exit("--personality applies to the bcc arms only")
        # A personality reads its compiler's options: bcc's own reach it
        # through `-Xbcc`, as docs/design/driver-modes.md describes.
        flags = [PERSONALITIES[args.personality]] + [
            word for flag in flags for word in ("-Xbcc", flag)]
        label += f"-{args.personality}"
    flags += args.flag
    # The compiler is checked, and hashed, before anything is created or
    # removed, so that a wrong path leaves an earlier run's results alone.
    compiler = Path(compiler).resolve()
    if not compiler.is_file() or not os.access(compiler, os.X_OK):
        sys.exit(f"{compiler}: no such executable (the arm's compiler)")
    compiler_sha256 = sha256_file(compiler)
    output = args.output.resolve()
    sources = args.sources.resolve()
    for archive in project["archives"]:
        check_archive(sources, archive)
    work = output / "work" / label
    logs = output / "logs" / label
    # From here on an interruption removes the work tree, even half made.
    _ACTIVE.update(scope=None, work=(work, output, output / "bin" / label), keep=args.keep)
    install_signal_handlers()
    remove_tree(work, output)
    remove_tree(logs, output)
    work.mkdir(parents=True)
    logs.mkdir(parents=True)
    # Compilers, configure scripts and test runners write their temporary
    # files here, so they stay under the output and go with the work tree.
    (work / TEMPORARY).mkdir()
    wrapper = write_wrapper(output / "bin" / label, Path(compiler).resolve(), flags,
                            logs / "compiles.jsonl")
    result = {
        "project": args.project, "version": project["version"], "arm": args.arm,
        "personality": args.personality, "compiler": str(Path(compiler).resolve()),
        # Which build of the compiler ran, for a campaign that rebuilds it.
        "compiler_sha256": compiler_sha256,
        "flags": flags, "label": label, "started": time.strftime("%Y-%m-%dT%H:%M:%S"),
        "steps": [], "status": "pass",
    }
    try:
        for archive in project["archives"]:
            extract(sources / archive["file"], work)
        variables = {
            "cc": str(wrapper), "jobs": str(args.jobs), "work": str(work),
            "data": str(DATA), "top": str(work / project["top"]),
            "tmp": str(work / TEMPORARY),
        }
        for step in project["steps"]:
            outcome = run_step(step, variables, logs, args)
            result["steps"].append(outcome)
            if outcome["status"] not in PASSING and not step.get("continue", False):
                break
        collect_artifacts(project, work, variables, logs, result)
    finally:
        result["compiles"] = summarize_compiles(read_compile_log(logs / "compiles.jsonl"))
        result["finished"] = time.strftime("%Y-%m-%dT%H:%M:%S")
        result["status"] = aggregate_status(result["steps"])
        write_result(output / f"{label}.json", result)
        if not args.keep:
            remove_tree(work, output)
            remove_tree(output / "bin" / label, output)
        _ACTIVE.update(scope=None, work=None)
    print(f"{label}: {result['status']}")
    for step in result["steps"]:
        tests = step.get("tests")
        print(f"  {step['name']:12} {step['status']:8} {step['seconds']:8.1f}s"
              + (f"  {tests}" if tests else ""))
    return 0 if result["status"] in PASSING else 1


# The step statuses that let a run go on and leave it passing: a pass, and a
# failure the manifest names as known in every arm (`known_failures`).
PASSING = ("pass", "known-fail")


def aggregate_status(steps):
    """A run's status from its steps': the first that did not pass, as
    `KIND-STATUS`, else `known-fail` when one failed as known, else `pass`."""
    for step in steps:
        if step["status"] not in PASSING:
            return f"{step['kind']}-{step['status']}"
    return "known-fail" if any(step["status"] == "known-fail" for step in steps) else "pass"


def write_result(path, result):
    """Write a result file whole or not at all: a temporary file beside it,
    then a rename, which an interruption cannot leave half done."""
    partial = path.with_name(path.name + ".partial")
    _ACTIVE["partial"] = partial
    partial.write_text(json.dumps(result, indent=1) + "\n")
    os.replace(partial, path)
    _ACTIVE["partial"] = None


def run_step(step, variables, logs, args):
    """Run one manifest step under the caps; classify and count its tests."""
    argv = [substitute(part, variables) for part in step["argv"]]
    cwd = Path(substitute(step.get("cwd", "{top}"), variables))
    env = dict(os.environ)
    env.update({"LC_ALL": "C", "LANG": "C", "MAKEFLAGS": "", "MFLAGS": "", "CC": variables["cc"],
                "TMPDIR": variables["tmp"], "TMP": variables["tmp"], "TEMP": variables["tmp"]})
    for name, value in step.get("env", {}).items():
        env[name] = substitute(value, variables)
    deadline = int(step.get("timeout", 1800) * args.timeout_scale)
    unit = f"rwb-{os.getpid()}-{len(os.listdir(logs))}"
    short = None
    if step.get("short_path"):
        short = (variables["work"], str(Path(SHORT_ROOT) / cwd.relative_to(variables["work"])))
    command = sandbox(argv, deadline, args.memory_max, unit, args.no_sandbox,
                      step.get("loopback", False), short)
    log = logs / f"{step['name']}.log"
    stdin = None
    if "stdin" in step:
        stdin = open(substitute(step["stdin"], variables), "rb")
    _ACTIVE["scope"] = None if args.no_sandbox else unit
    start = time.monotonic()
    with open(log, "wb") as sink:
        # A signal while the child starts waits until it is registered, so
        # that the interruption stops it too.
        _ACTIVE["starting"] = True
        try:
            process = subprocess.Popen(command, cwd=cwd, env=env,
                                       stdin=stdin or subprocess.DEVNULL, stdout=sink,
                                       stderr=subprocess.STDOUT, start_new_session=True)
            _ACTIVE["process"] = process
        finally:
            _ACTIVE["starting"] = False
        if _ACTIVE["deferred"] is not None:
            _interrupted(_ACTIVE["deferred"], None)
        process.wait()
        stop_leftovers(process, None if args.no_sandbox else unit)
    seconds = time.monotonic() - start
    _ACTIVE.update(scope=None, process=None)
    if stdin:
        stdin.close()
    text = log.read_text(errors="replace")
    outcome = {"name": step["name"], "kind": step["kind"], "argv": argv,
               "exit": process.returncode, "seconds": round(seconds, 1),
               "log": str(log)}
    if process.returncode == 124:
        outcome["status"] = "timeout"
    elif process.returncode in (-9, 137) or process.returncode < 0:
        outcome["status"] = "killed"
    else:
        # A step that ran but printed nothing its convention can count is
        # "unreported" rather than a pass of no tests.
        recount_step(outcome, step, text)
    if step.get("record_output"):
        body = output_body(text, step.get("record_output"))
        outcome["output_sha256"] = hashlib.sha256(body.encode()).hexdigest()
    return outcome


def stop_leftovers(process, scope):
    """Stop what a finished step left running: a daemon it started (nginx)
    or a process still waiting on a hung client. Everything in the step's
    scope goes, and without a scope, its process group (the step ran in a
    session of its own); nothing outside them is touched."""
    if scope:
        subprocess.run(["systemctl", "--user", "stop", f"{scope}.scope"],
                       check=False, capture_output=True)
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def sandbox(argv, deadline, memory_max, unit, disabled, loopback=False, short=None):
    """Wrap `argv` in a memory-capped scope, a deadline and a private network.

    The network namespace has no interface up. A step with `loopback`
    (test suites that talk to themselves over 127.0.0.1) gets its loopback
    interface: a namespace whose root may raise it, then a nested one in
    which the step runs as the invoking user again, as every other step
    does; nothing outside the namespace is reachable either way. A step
    with `short_path` (`short`: the work tree and the directory to run in
    below `SHORT_ROOT`) also sees the work tree at `SHORT_ROOT`, in a mount
    namespace of its own, for suites whose Unix socket paths would pass
    the 108-byte limit below the output directory."""
    if disabled:
        return ["timeout", "-k", "10", str(deadline)] + argv
    command = ["systemd-run", "--user", "--scope", "--quiet", f"--unit={unit}",
               "-p", f"MemoryMax={memory_max}", "-p", "MemorySwapMax=0",
               "nice", "-n", "10", "timeout", "-k", "10", str(deadline)]
    if not loopback and short is None:
        return command + ["unshare", "--user", "--map-current-user", "--net", "--"] + argv
    ids = [str(os.getuid()), str(os.getgid())]
    if short is None:
        return command + ["unshare", "--user", "--map-root-user", "--net", "--", "sh", "-c",
                          LOOPBACK, "sh"] + ids + argv
    return command + ["unshare", "--user", "--map-root-user", "--net", "--mount", "--", "sh",
                      "-c", SHORT_PATH, "sh"] + ids + list(short) + argv


# The directory a `short_path` step sees its work tree at: one that exists
# and is empty on any Linux system.
SHORT_ROOT = "/mnt"

# Raise the namespace's loopback interface, then run the step ("$@" after
# the user and group) as that user and group in a nested user namespace.
LOOPBACK = ('ip link set lo up && uid=$1 gid=$2 && shift 2 && '
            'exec unshare --user --map-user="$uid" --map-group="$gid" -- "$@"')

# The same after binding the work tree ($3) at SHORT_ROOT and entering the
# step's directory below it ($4).
SHORT_PATH = (f'mount --bind "$3" {SHORT_ROOT} && cd "$4" && ip link set lo up && '
              'uid=$1 gid=$2 && shift 4 && '
              'exec unshare --user --map-user="$uid" --map-group="$gid" -- "$@"')


def substitute(text, variables):
    """Replace `{name}` with the run's variables; leave other braces alone."""
    return re.sub(r"\{(\w+)\}", lambda m: variables.get(m.group(1), m.group(0)), text)


def output_body(text, mode):
    """The part of a step's output compared between arms."""
    if mode == "all":
        return text
    return "\n".join(line for line in text.splitlines() if re.search(mode, line))


# --- test summaries -----------------------------------------------------

AUTOMAKE_FIELDS = ("total", "pass", "skip", "xfail", "fail", "xpass", "error")

# What a shell prints when a program it ran dies of a signal, once per crash.
# Either a shell's line for a background-free command (`sh: line 1: 4242
# Segmentation fault (core dumped) ./t`), or the bare message alone on its
# line, never a message's words at the start of other text.
CRASH = re.compile(r"^(?:(?:\S+: )?line \d+: +\d+ +(?:Segmentation fault|Aborted|Bus error|"
                   r"Illegal instruction|Floating point exception|Killed)(?: +\(core dumped\))?"
                   r"(?: .*)?|(?:Segmentation fault|Aborted|Bus error|Illegal instruction|"
                   r"Floating point exception|Killed)(?: +\(core dumped\))?)$",
                   re.MULTILINE)

# GNU make's report of a failed recipe, with the sub-make's depth.
MAKE_FAILURE = re.compile(r"^make(?:\[(\d+)\])?: \*\*\* \[(?:[^]]*?: )?([^]]+)\] Error (\d+)",
                          re.MULTILINE)


def count_tests(summary, text, cwd=None):
    """Count tests from a step's output in the named convention: `total`
    is the tests run, skips apart; `None` when the output holds no summary
    of the kind at all."""
    kind = summary["kind"] if isinstance(summary, dict) else summary
    if kind == "automake":
        found = re.findall(r"^# (TOTAL|PASS|SKIP|XFAIL|FAIL|XPASS|ERROR): +(\d+)",
                           text, re.MULTILINE)
        if not any(field == "TOTAL" for field, _ in found):
            return None
        counts = dict.fromkeys(AUTOMAKE_FIELDS, 0)
        for field, value in found:
            counts[field.lower()] += int(value)
        counts["fail"] += counts.pop("xpass")
        counts["total"] -= counts["skip"]
        return counts
    if kind == "ctest":
        match = re.search(r"(\d+)% tests passed, (\d+) tests failed out of (\d+)", text)
        if not match:
            return None
        failed, total = int(match.group(2)), int(match.group(3))
        # CTest counts a skipped test among those that passed.
        skipped = len(re.findall(r"^\s*\d+ - .* \((?:Skipped|Disabled|Not Run)\)\s*$",
                                 text, re.MULTILINE))
        return {"total": total - skipped, "pass": total - skipped - failed, "fail": failed,
                "skip": skipped}
    if kind == "regex":
        # `pass` matches each passed test, or with `started` each test begun,
        # of which the failures are the rest; `make_failures` counts each
        # failed `make -k` recipe once; `expect` is how many should run.
        matched = len(re.findall(summary["pass"], text, re.MULTILINE))
        failed = len(re.findall(summary["fail"], text, re.MULTILINE)) if "fail" in summary else 0
        if summary.get("make_failures"):
            failed += len(make_failures(text))
        if summary.get("started"):
            run, passed = max(matched, failed), max(matched - failed, 0)
        else:
            run, passed = matched + failed, matched
        expected = summary.get("expect")
        if run == 0 and expected is None:
            return None
        counts = {"total": run, "pass": passed, "fail": failed}
        if expected is not None and run < expected:
            counts["not_run"] = expected - run
        return counts
    raise ValueError(f"unknown test summary kind {kind!r}")


def make_failures(text):
    """The recipes that failed under `make -k`, each once: the recipe that
    ran a failed sub-make reports it again one level up with make's own
    status 2, which is the same failure; another failure at that level
    (status 1, or after an ignored sub-make's `(ignored)` line, which this
    does not match) is a recipe of its own."""
    failures = []
    deeper = None
    for match in MAKE_FAILURE.finditer(text):
        depth, status = int(match.group(1) or 0), match.group(3)
        if deeper is not None and depth == deeper - 1 and status == "2":
            deeper = depth
            continue
        failures.append(match.group(2))
        deeper = depth
    return failures


def count_crashes(text):
    """How many programs the step's shells report killed by a signal."""
    return len(CRASH.findall(text))


# --- the compiler wrapper -------------------------------------------------

WRAPPER = '''#!{python} -I
# Generated by real_world_builds.py: log one compiler invocation, then exit as it did.
import json, os, subprocess, sys, time
REAL = {real!r}
LOG = {log!r}
start = time.monotonic()
child = subprocess.Popen(REAL + sys.argv[1:])
_, status, usage = os.wait4(child.pid, 0)
code = os.waitstatus_to_exitcode(status)
record = {{"argv": sys.argv[1:], "cwd": os.getcwd(), "exit": code,
          "cpu": round(usage.ru_utime + usage.ru_stime, 4),
          "wall": round(time.monotonic() - start, 4), "maxrss_kb": usage.ru_maxrss}}
with open(LOG, "a") as sink:
    sink.write(json.dumps(record) + "\\n")
sys.exit(code if code >= 0 else 128 - code)
'''


def write_wrapper(directory, compiler, flags, log):
    """Write the logging `cc` for one run and return its path."""
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / "cc"
    path.write_text(WRAPPER.format(python=sys.executable, real=[str(compiler)] + flags,
                                   log=str(log)))
    path.chmod(0o755)
    return path


def read_compile_log(path):
    if not path.exists():
        return []
    records = []
    for line in path.read_text().splitlines():
        try:
            records.append(json.loads(line))
        except json.JSONDecodeError:
            continue
    return records


SOURCE_SUFFIXES = (".c", ".i")
# Autoconf's and CMake's probe programs, which are not the project's units.
PROBE_SOURCES = ("conftest", "CMakeCCompiler")


def translation_unit_key(record):
    """Identify a compile-only invocation by its C source and output, or None.

    Configure probes (`conftest.c`) and link steps are not translation units
    of the project."""
    argv = record["argv"]
    if "-c" not in argv:
        return None
    sources = [arg for arg in argv if arg.endswith(SOURCE_SUFFIXES) and not arg.startswith("-")]
    if len(sources) != 1 or Path(sources[0]).name.startswith(PROBE_SOURCES):
        return None
    if "CMakeScratch" in record["cwd"] or "CMakeTmp" in record["cwd"]:
        return None
    output = argv[argv.index("-o") + 1] if "-o" in argv[:-1] else ""
    return f"{record['cwd']}|{sources[0]}|{output}"


def summarize_compiles(records):
    units = {}
    failures = []
    for record in records:
        key = translation_unit_key(record)
        if key is None:
            continue
        units[normalize_key(key)] = {"cpu": record["cpu"], "maxrss_kb": record["maxrss_kb"],
                                     "exit": record["exit"]}
        if record["exit"] != 0:
            failures.append(key)
    return {
        "invocations": len(records),
        "units": units,
        "failed_units": failures,
        "cpu_total": round(sum(u["cpu"] for u in units.values()), 2),
        "maxrss_kb": max((u["maxrss_kb"] for u in units.values()), default=0),
    }


def normalize_key(key):
    """Strip the arm-specific work directory so two arms' keys match."""
    return re.sub(r"[^|]*?/work/[^/|]+", "", key)


# --- configure results --------------------------------------------------

def collect_artifacts(project, work, variables, logs, result):
    """Copy the configure products and parse the defines and cache answers."""
    configure = {}
    for pattern in project.get("artifacts", []):
        path = Path(substitute(pattern, variables))
        if not path.is_file():
            continue
        target = logs / path.name
        shutil.copyfile(path, target)
        text = path.read_text(errors="replace")
        if path.name.endswith(".h"):
            configure.update({f"{path.name}:{k}": v for k, v in parse_config_header(text).items()})
        elif path.name == "config.log":
            configure.update({f"cache:{k}": v for k, v in parse_config_cache(text).items()})
            configure.update({f"confdefs:{k}": v for k, v in parse_confdefs(text).items()})
        elif path.name == "CMakeCache.txt":
            configure.update({f"cmake:{k}": v for k, v in parse_cmake_cache(text).items()})
        elif path.name.endswith(".mak"):
            configure.update({f"{path.name}:{k}": v for k, v in parse_make_settings(text).items()})
    result["configure"] = configure
    result["failed_test_logs"] = copy_failed_test_logs(work, logs / "tests")


def copy_failed_test_logs(work, destination):
    """Keep automake's `test-suite.log` files and each failed test's log."""
    kept = []
    for trs in sorted(work.rglob("*.trs")):
        text = trs.read_text(errors="replace")
        if not re.search(r"^:test-result: (FAIL|ERROR|XPASS)", text, re.MULTILINE):
            continue
        log = trs.with_suffix(".log")
        if log.is_file():
            kept.append(str(log.relative_to(work)))
    kept += [str(path.relative_to(work)) for path in sorted(work.rglob("test-suite.log"))]
    for relative in kept:
        destination.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(work / relative, destination / relative.replace("/", "__"))
    return kept


def parse_config_header(text):
    """Map each macro a generated header defines or leaves undefined."""
    answers = {}
    for line in text.splitlines():
        match = re.match(r"\s*#\s*define\s+(\w+)(?:\s+(.*?))?\s*$", line)
        if match:
            answers[match.group(1)] = match.group(2) or ""
            continue
        match = re.match(r"\s*/\*\s*#\s*undef\s+(\w+)\s*\*/", line)
        if match:
            answers.setdefault(match.group(1), None)
    return answers


def parse_config_cache(text):
    """The `ac_cv_*` answers in config.log's cache section."""
    return dict(re.findall(r"^(ac_cv_\w+|gl_cv_\w+|am_cv_\w+|lt_cv_\w+)='?(.*?)'?$",
                           text, re.MULTILINE))


def parse_make_settings(text):
    """The variables a hand-written configure script writes to a makefile
    fragment (musl's and tcc's `config.mak`): `NAME = value`, with `:=`,
    `+=` and `?=` alike; a variable set twice keeps every value, in order."""
    answers = {}
    for line in text.splitlines():
        match = re.match(r"^([A-Za-z_][\w.]*)\s*[:+?]?=\s*(.*?)\s*$", line)
        if match:
            name, value = match.groups()
            answers[name] = value if name not in answers else f"{answers[name]} {value}"
    return answers


def parse_confdefs(text):
    """The macros Autoconf defined, from config.log's final `confdefs.h`
    section: a project without a configuration header (libsodium) passes
    its answers as `-D` options, which no cache variable records."""
    _, marker, defines = text.rpartition("## confdefs.h. ##")
    return parse_config_header(defines) if marker else {}


CMAKE_VOLATILE = re.compile(r"PATH|DIR|COMMAND|FILE|LINKER|COMPILER|_AR$|_RANLIB|_VERSION|"
                            r"^CMAKE_(?!C_)|_FLAGS|_WORKS$")


def parse_cmake_cache(text):
    """The cached results of CMake's compiler checks (`HAVE_*`, flag probes)."""
    answers = {}
    for line in text.splitlines():
        match = re.match(r"^(\w+):INTERNAL=([^/]*)$", line)
        if match and not CMAKE_VOLATILE.search(match.group(1)):
            answers[match.group(1)] = match.group(2)
    return answers


# --- comparing two runs -----------------------------------------------

def normalize_value(value, label):
    """A configure answer with the run's own paths replaced, so that two
    arms compare equal where they chose the same tool: the logging wrapper
    becomes `$CC` and the work tree `$WORK`. A tool found elsewhere, such as
    `/lib/cpp` where `$CC -E` was refused, stays as it is."""
    if not isinstance(value, str):
        return value
    value = re.sub(rf"\S*/bin/{re.escape(label)}/cc\b", "$CC", value)
    return re.sub(rf"\S*/work/{re.escape(label)}\b", "$WORK", value)


def load_result(path, manifest=None):
    """A result file, with what its kept logs say redone by this driver's
    parsers: the compile summary, and each test step's counts, crashes and
    status, so that results of an older driver report as a new one would."""
    result = json.loads(path.read_text())
    logs = path.parent / "logs" / result["label"]
    if (logs / "compiles.jsonl").is_file():
        result["compiles"] = summarize_compiles(read_compile_log(logs / "compiles.jsonl"))
    manifest = load_manifest() if manifest is None else manifest
    project = manifest.get(result["project"], {})
    # Answers that change from run to run whatever the compiler (a time
    # stamp a configure step writes) are not compared.
    # Older results lack the defines of the configure log they kept.
    log = logs / "config.log"
    if log.is_file() and "configure" in result:
        for key, value in parse_confdefs(log.read_text(errors="replace")).items():
            result["configure"].setdefault(f"confdefs:{key}", value)
    for key in project.get("volatile_answers", ()):
        result.get("configure", {}).pop(key, None)
    steps = {step["name"]: step for step in project.get("steps", [])}
    for outcome in result["steps"]:
        step, log = steps.get(outcome["name"]), logs / f"{outcome['name']}.log"
        if step is None or not log.is_file():
            continue
        recount_step(outcome, step, log.read_text(errors="replace"))
    if result["steps"]:
        result["status"] = aggregate_status(result["steps"])
    return result


def recount_step(outcome, step, text):
    """Redo a finished step's counts and status from its output."""
    if outcome.get("status") in ("timeout", "killed"):
        return
    # What the step's output says about the build, such as the code path a
    # run-time CPU dispatch selected: each distinct match of `capture`
    # (its first group, if it has one), in order of appearance.
    if step.get("capture"):
        outcome["captured"] = captured_lines(step["capture"], text)
    outcome.pop("tests", None)
    outcome.pop("crashes", None)
    failed = outcome["exit"] != 0 and not step.get("tolerate_exit", False)
    outcome["status"] = "fail" if failed else "pass"
    crashes = count_crashes(text)
    if crashes:
        outcome["crashes"] = crashes
    summary = step.get("summary")
    if summary:
        tests = count_tests(summary, text, None)
        if tests is None:
            if outcome["status"] == "pass":
                outcome["status"] = "unreported"
        else:
            outcome["tests"] = tests
            if tests.get("fail", 0) or tests.get("error", 0) or tests.get("not_run", 0):
                outcome["status"] = "fail"
    # Checks of a harness besides the summary (m4's `checks`), which name
    # their failures; the manifest's `known_failures` fail in every arm, the
    # reference's included, and leave the step a known failure if they are
    # all its failures and the exit status is one of theirs.
    pattern = step.get("harness_failures")
    if pattern:
        named = re.findall(pattern, text, re.MULTILINE)
        known = [name for name in named if name in step.get("known_failures", ())]
        unknown = [name for name in named if name not in known]
        outcome["harness_failures"] = named
        tests = outcome.setdefault("tests", {})
        tests["fail"] = tests.get("fail", 0) + len(unknown)
        if known:
            tests["known_fail"] = len(known)
        if unknown:
            outcome["status"] = "fail"
        elif known and outcome["status"] == "fail" and not tests.get("error") \
                and not tests.get("not_run") and tests.get("fail", 0) == 0:
            outcome["status"] = "known-fail"


def captured_lines(pattern, text):
    """The distinct matches of `pattern` in `text` (its first group when
    it has one), in order of first appearance."""
    found = []
    for match in re.finditer(pattern, text, re.MULTILINE):
        value = (match.group(1) if match.re.groups else match.group(0)).strip()
        if value not in found:
            found.append(value)
    return found


def compare_results(reference, candidate):
    """Configure, test and CPU-time differences between two result files."""
    ref_conf = {key: normalize_value(value, reference["label"])
                for key, value in reference.get("configure", {}).items()}
    cand_conf = {key: normalize_value(value, candidate["label"])
                 for key, value in candidate.get("configure", {}).items()}
    differences = []
    for key in sorted(set(ref_conf) | set(cand_conf)):
        if ref_conf.get(key, "<absent>") != cand_conf.get(key, "<absent>"):
            differences.append((key, ref_conf.get(key, "<absent>"), cand_conf.get(key, "<absent>")))
    tests = []
    ref_steps = {step["name"]: step for step in reference.get("steps", [])}
    for step in candidate.get("steps", []):
        ref = ref_steps.get(step["name"], {})
        tests.append({
            "step": step["name"], "status": (ref.get("status"), step["status"]),
            "tests": (ref.get("tests"), step.get("tests")),
            "crashes": (ref.get("crashes", 0), step.get("crashes", 0)),
            "output_matches": (None if "output_sha256" not in step
                               else ref.get("output_sha256") == step["output_sha256"]),
            "captured": (None if "captured" not in step
                         else (ref.get("captured"), step["captured"])),
        })
    ref_units = reference.get("compiles", {}).get("units", {})
    cand_units = candidate.get("compiles", {}).get("units", {})
    ratios = {}
    for key in sorted(set(ref_units) & set(cand_units)):
        if ref_units[key]["exit"] == 0 and cand_units[key]["exit"] == 0:
            ratios[key] = round(cand_units[key]["cpu"] / max(ref_units[key]["cpu"], 0.005), 2)
    median = statistics.median(ratios.values()) if ratios else None
    outliers = {k: v for k, v in ratios.items() if median and v > 20 * median}
    memory = {k: u["maxrss_kb"] for k, u in cand_units.items() if u["maxrss_kb"] > 1024 * 1024}
    return {"labels": (reference["label"], candidate["label"]),
            "status": (reference["status"], candidate["status"]),
            "configure_differences": differences, "tests": tests,
            "cpu_ratio_median": median, "cpu_ratio_outliers": outliers,
            "units_compared": len(ratios), "memory_over_1g": memory,
            "cpu_total": (reference.get("compiles", {}).get("cpu_total"),
                          candidate.get("compiles", {}).get("cpu_total"))}


def render_comparison(report):
    lines = [f"{report['labels'][0]} ({report['status'][0]}) vs "
             f"{report['labels'][1]} ({report['status'][1]})"]
    lines.append(f"configure differences: {len(report['configure_differences'])}")
    for key, ref, cand in report["configure_differences"]:
        lines.append(f"  {key}: {ref!r} -> {cand!r}")
    for test in report["tests"]:
        lines.append(f"step {test['step']}: {test['status'][0]} -> {test['status'][1]}; "
                     f"tests {test['tests'][0]} -> {test['tests'][1]}"
                     + ("" if test["output_matches"] is None
                        else f"; output {'matches' if test['output_matches'] else 'DIFFERS'}")
                     + format_captured(test["captured"]))
    lines.append(f"compile CPU: {report['cpu_total'][0]} s -> {report['cpu_total'][1]} s; "
                 f"median per-unit ratio {report['cpu_ratio_median']} over "
                 f"{report['units_compared']} units")
    for key, ratio in report["cpu_ratio_outliers"].items():
        lines.append(f"  outlier {ratio}x: {key}")
    for key, rss in report["memory_over_1g"].items():
        lines.append(f"  over 1 GB ({rss // 1024} MB): {key}")
    return "\n".join(lines)


def render_report(output):
    """One row per result in `output`, each bcc arm against the reference
    of its identity: `clang` for bcc's own command line and the Clang
    personality, `gcc` for the GCC personality."""
    results = {}
    for path in sorted(output.glob("*.json")):
        try:
            json.loads(path.read_text())
        except json.JSONDecodeError:
            print(f"warning: {path} is not a whole result; left out", file=sys.stderr)
            continue
        results[path.stem] = path
    rows = ["| Project | Arm | Status | Configure differences | Tests (reference → arm) "
            "| Compile CPU ratio (median) |", "| --- | --- | --- | ---: | --- | ---: |"]
    for label, path in results.items():
        result = load_result(path)
        if result["arm"] in ("clang", "gcc"):
            reference_label = None
        else:
            identity = "gcc" if result.get("personality") == "gcc" else "clang"
            reference_label = f"{result['project']}-{identity}"
        tests = "; ".join(
            f"{step['name']}: {format_tests(step)}" for step in result["steps"]
            if step["kind"] == "test")
        if reference_label is None or reference_label not in results:
            rows.append(f"| {result['project']} | {result['arm']} | {result['status']} | "
                        f"| {tests} | |")
            continue
        comparison = compare_results(load_result(results[reference_label]), result)
        tests = "; ".join(
            f"{test['step']}: {format_counts(test['tests'][0], test['crashes'][0])} → "
            f"{format_counts(test['tests'][1], test['crashes'][1])}"
            + ("" if test["output_matches"] is None
               else (" (same output)" if test["output_matches"] else " (output differs)"))
            + format_captured(test["captured"])
            for test in comparison["tests"]
            if any(step["name"] == test["step"] and step["kind"] == "test"
                   for step in result["steps"]))
        arm = result["arm"] + (f" ({result['personality']})" if result.get("personality") else "")
        median = comparison["cpu_ratio_median"]
        rows.append(f"| {result['project']} | {arm} | {result['status']} | "
                    f"{len(comparison['configure_differences'])} | {tests} | "
                    f"{'' if median is None else f'{median:.1f}'} |")
    return "\n".join(rows)


def format_captured(captured):
    """What a step captured (a selected code path), against the reference's
    when they differ."""
    if not captured:
        return ""
    reference, candidate = captured
    text = ", ".join(candidate) or "nothing"
    if reference is not None and reference != candidate:
        text += f"; reference: {', '.join(reference) or 'nothing'}"
    return f" [{text}]"


def format_tests(step):
    captured = format_captured((None, step["captured"])) if "captured" in step else ""
    if step.get("tests") or step.get("crashes"):
        return format_counts(step.get("tests"), step.get("crashes", 0)) + captured
    return step["status"] + captured


def format_counts(counts, crashes=0):
    """`pass/run` with the skips, failures, errors, tests not run and crashes
    that are not 0."""
    text = "exit status" if not counts else f"{counts.get('pass', 0)}/{counts.get('total', 0)}"
    counts = dict(counts or {}, crash=crashes)
    extra = [f"{counts[name]} {name.replace('_', ' ')}"
             for name in ("skip", "xfail", "fail", "known_fail", "error", "not_run", "crash")
             if counts.get(name)]
    return text + (f" ({', '.join(extra)})" if extra else "")


# --- archives -------------------------------------------------------------

def load_manifest(path=MANIFEST):
    manifest = json.loads(path.read_text())
    manifest.pop("_comment", None)
    for name, project in manifest.items():
        for field in ("version", "archives", "top", "steps"):
            if field not in project:
                raise ValueError(f"{name}: missing {field}")
        for archive in project["archives"]:
            if not re.fullmatch(r"[0-9a-f]{64}", archive["sha256"]):
                raise ValueError(f"{name}: bad sha256 for {archive['file']}")
            if "/" in archive["file"] or archive["file"].startswith("."):
                raise ValueError(f"{name}: archive name must be a plain file name")
        for step in project["steps"]:
            if step["kind"] not in ("configure", "build", "test"):
                raise ValueError(f"{name}: step {step['name']} has kind {step['kind']!r}")
    return manifest


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def check_archive(sources, archive):
    path = sources / archive["file"]
    if not path.is_file():
        sys.exit(f"missing {path}; download {archive['url']} (or run `fetch`)")
    actual = sha256_file(path)
    if actual != archive["sha256"]:
        sys.exit(f"{path}: SHA-256 {actual} does not match the manifest's {archive['sha256']}")


def fetch_archives(manifest, sources, names):
    import urllib.request
    sources.mkdir(parents=True, exist_ok=True)
    for name in names:
        for archive in manifest[name]["archives"]:
            path = sources / archive["file"]
            if not path.exists():
                print(f"fetching {archive['url']}")
                partial = path.with_name(path.name + ".part")
                with urllib.request.urlopen(archive["url"], timeout=300) as response, \
                        open(partial, "wb") as sink:
                    shutil.copyfileobj(response, sink)
                partial.replace(path)
            check_archive(sources, archive)
    return 0


def extract(archive, destination):
    """Unpack a release archive with the `data` filter (no links out, no devices)."""
    with tarfile.open(archive) as tar:
        tar.extractall(destination, filter="data")


def remove_tree(path, root):
    """Remove a directory, but only one strictly inside `root`."""
    path, root = Path(path).resolve(), Path(root).resolve()
    if root not in path.parents:
        raise ValueError(f"refusing to remove {path}: not inside {root}")
    if path.exists():
        # Tests may leave read-only directories behind; make them writable.
        for current, directories, _ in os.walk(path):
            for directory in directories:
                full = Path(current) / directory
                if not full.is_symlink():
                    full.chmod(0o755)
        shutil.rmtree(path)


def install_signal_handlers():
    for signum in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(signum, _interrupted)


def _interrupted(signum, _frame):
    """Stop the running step's scope and remove the work tree, then exit."""
    if _ACTIVE.get("starting"):
        # The child is starting: `run_step` calls this again once it can
        # stop it.
        _ACTIVE["deferred"] = signum
        return
    scope, process = _ACTIVE.get("scope"), _ACTIVE.get("process")
    if scope:
        subprocess.run(["systemctl", "--user", "stop", f"{scope}.scope"],
                       check=False, capture_output=True)
    if process and process.poll() is None:
        # The step runs in a session of its own: stop all of it.
        # (Not `process.wait()`: the interrupted main thread holds its lock.)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                break
            time.sleep(0.05)
            if os.waitpid(process.pid, os.WNOHANG) != (0, 0):
                break
    work = _ACTIVE.get("work")
    if work and not _ACTIVE.get("keep"):
        tree, root, wrapper = work
        remove_tree(tree, root)
        remove_tree(wrapper, root)
    partial = _ACTIVE.get("partial")
    if partial is not None and partial.exists():
        partial.unlink()
    sys.stderr.write(f"interrupted by signal {signum}\n")
    os._exit(128 + signum)


if __name__ == "__main__":
    sys.exit(main())
