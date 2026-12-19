#!/usr/bin/env python3
"""Compare the set of diagnostics bcc reports with Clang's and GCC's.

bcc imitates a compiler under an identity: Clang's (`--clang-mode`, or
`--compiler-identity=clang`) and GCC's (`--gcc-mode`, or
`--compiler-identity=gcc`). For each source and option set this tool runs bcc
under an identity and the compiler it imitates on the same command line,
reduces each diagnostic to a key, and counts per warning group (or, for a
diagnostic without one, a class made from its words) the diagnostics both
compilers give, those only the reference gives (bcc misses them) and those
only bcc gives (bcc's extras). Wording, columns and notes are not compared:
the key is

    (file, line, severity, group)

with `fatal error` read as `error`, the `-Werror` part of a group list
dropped, and an ungrouped diagnostic keyed by its severity alone, since the
words of an error differ between the compilers. Where the two leave
diagnostics unmatched on one line with one severity but different groups,
each such pair counts as `regrouped` (the same diagnostic, another group)
rather than as one miss and one extra.

Commands:

    run       compile a corpus with bcc and the reference, write JSON lines
    report    rank the classes of one or more result files (Markdown or JSON)
    generate  write the generated flow-sensitive corpus into a directory

Corpora for `run`:

    --fixtures DIR    each `X.c` with its `X.args`, as the golden test runs
                      it (bcc's own options; the identity and target come
                      from the arguments, and units under another identity,
                      format or target are skipped)
    --sources FILE... sources compiled through the driver personality
                      (`bcc --clang-mode ARGS` against `clang ARGS`, `bcc
                      --gcc-mode ARGS` against `gcc ARGS`) with each
                      `--options` set; `--list FILE` reads paths from a file

Under the GCC identity both compile to assembly (`-S -o /dev/null`), since
GCC reports some front-end warnings only when it generates code; under
Clang's both stop after analysis (`-fsyntax-only`).

Usage, from the repository root (run the tool inside a memory-capped scope;
it runs each compiler under a deadline):

    systemd-run --user --scope -p MemoryMax=2G -p MemorySwapMax=0 \\
      python3 scripts/diagnostic_parity.py run --bcc target/debug/bcc-rust \\
        --identity clang --reference clang --corpus realworld \\
        --options '-Wall -Wextra' --include DIR --sources a.c b.c \\
        --output out.jsonl
    python3 scripts/diagnostic_parity.py report out.jsonl > table.md

The report ranks classes by the files they affect, with the files of the
`realworld` corpus first (there each extra is a false positive a user sees
and each miss a warning they lose), and lists example locations. Groups the
reference computes in its optimizer or middle end (GCC's
`-Wmaybe-uninitialized`, `-Warray-bounds`, `-Wstringop-*`, ...) are marked
out of scope.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

# A located diagnostic: `file:line:column: severity: message`; GCC omits the
# column for some, and `<command line>` or a built-in buffer may be the file.
LOCATED = re.compile(
    r"^(?P<file>[^:\n]*?|<[^>\n]*>):(?P<line>\d+):(?:(?P<column>\d+):)? "
    r"(?P<severity>warning|error|fatal error): (?P<message>.*)$")
# A diagnostic without a place: the driver's, or GCC's `cc1: warning: ...`.
UNLOCATED = re.compile(
    r"^(?P<program>[\w.+-]+): (?P<severity>warning|error|fatal error): (?P<message>.*)$")
# The option list at the end of a message: `[-Wfoo]`, `[-Werror,-Wfoo]`,
# `[-Werror=foo]`, GCC's `[-Wformat=]`.
GROUPS = re.compile(r"\s\[(?P<groups>-W[^\]]*)\]$")
QUOTED = re.compile(r"'[^']*'|‘[^’]*’|\"[^\"]*\"|`[^`]*`|«[^»]*»")
NUMBER = re.compile(r"\b\d+\b")
# The diagnostics kept of one compiler's run: a unit made to reach a
# translation limit (100,000 blocks) would otherwise fill the results.
KEPT_DIAGNOSTICS = 2000

# Warnings the reference computes after its front end: bcc's identities do
# not model them, so the report keeps them apart. GCC's run only with code
# generation (not under -fsyntax-only); Clang's front end computes all of its
# warnings, but its backend ones (`-Wframe-larger-than`) need code generation.
MIDDLE_END = {
    "gcc": {
        "maybe-uninitialized", "array-bounds", "array-bounds=", "stringop-overflow",
        "stringop-overflow=", "stringop-overread", "stringop-truncation", "nonnull",
        "free-nonheap-object", "use-after-free", "use-after-free=", "dangling-pointer",
        "dangling-pointer=", "alloc-size-larger-than=", "format-overflow=",
        "format-truncation=", "null-dereference", "infinite-recursion",
        "vla-larger-than=", "alloca-larger-than=", "restrict", "unused-result",
        "return-local-addr", "aggressive-loop-optimizations", "uninitialized",
        "analyzer", "free-nonheap-object", "mismatched-dealloc",
        "stringop-overflow", "frame-larger-than=", "stack-usage=",
    },
    "clang": {"frame-larger-than", "backend-plugin"},
}
# How each identity compiles. GCC reports some front-end warnings only when
# it generates code (`-Wimplicit-fallthrough` and `-Wreturn-type` from its
# gimplifier, unused file-scope entities from its call graph), and bcc's GCC
# identity follows it, so both compile to assembly there; Clang's front end
# reports the same under `-fsyntax-only`.
MODE = {"clang": ["-fsyntax-only"], "gcc": ["-S", "-o", os.devnull]}
# GCC's middle-end `-Wuninitialized` shares its name with a front-end
# warning (a variable initialized with itself), so only these words mark it.
MIDDLE_END_WORDS = ("is used uninitialized", "may be used uninitialized")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)

    run = commands.add_parser("run", help="compile a corpus with bcc and the reference")
    run.add_argument("--bcc", required=True, help="the bcc-rust executable")
    run.add_argument("--identity", choices=("clang", "gcc"), help="the identity of --sources")
    run.add_argument("--reference", action="append", default=[],
                     help="the reference compiler, or IDENTITY=PATH for --fixtures "
                          "(repeatable)")
    run.add_argument("--corpus", required=True, help="the corpus name the results carry")
    run.add_argument("--fixtures", type=Path, help="a golden directory of X.c with X.args")
    run.add_argument("--sources", nargs="*", default=[], type=Path)
    run.add_argument("--list", type=Path, help="a file of source paths, one per line")
    run.add_argument("--options", action="append", default=[],
                     help="an option set for --sources (repeatable)")
    run.add_argument("--include", action="append", default=[], help="an -I directory")
    run.add_argument("--define", action="append", default=[], help="a -D definition")
    run.add_argument("--cwd", type=Path, help="the directory to compile in")
    run.add_argument("--memory-max", metavar="SIZE",
                     help="run each compiler in a systemd scope of this memory cap "
                          "(such as 1500M), where a test's unit might need more")
    run.add_argument("--resume", action="store_true",
                     help="keep the units --output already holds and add the others")
    run.add_argument("--jobs", type=int, default=2)
    run.add_argument("--timeout", type=float, default=60.0)
    run.add_argument("--output", type=Path, required=True)

    report = commands.add_parser("report", help="rank the classes of result files")
    report.add_argument("results", nargs="+", type=Path)
    report.add_argument("--format", choices=("markdown", "json"), default="markdown")
    report.add_argument("--top", type=int, default=40, help="rows per table")
    report.add_argument("--examples", type=int, default=3)

    generate = commands.add_parser("generate", help="write the generated flow corpus")
    generate.add_argument("directory", type=Path)

    arguments = parser.parse_args(argv)
    if arguments.command == "run":
        return command_run(arguments)
    if arguments.command == "report":
        return command_report(arguments)
    return command_generate(arguments)


# Parsing and keys


def parse_diagnostics(text):
    """Reads the diagnostics of a compiler's standard error, given as text or
    as an iterable of lines, stopping one past [`KEPT_DIAGNOSTICS`].

    Returns dictionaries with `file`, `line`, `severity` (`warning` or
    `error`), `group` (the warning option without `-W`, or `""`) and
    `message` (without the option list). Notes, context lines, include
    chains and summaries are left out.
    """
    diagnostics = []
    lines = text.splitlines() if isinstance(text, str) else text
    for line in lines:
        if len(diagnostics) > KEPT_DIAGNOSTICS:
            break
        line = line.rstrip("\n")
        match = LOCATED.match(line)
        if match:
            place = (os.path.normpath(match["file"]) if not match["file"].startswith("<")
                     else match["file"], int(match["line"]))
        else:
            match = UNLOCATED.match(line)
            if not match:
                continue
            place = ("<driver>", 0)
        message = match["message"]
        group = ""
        options = GROUPS.search(message)
        if options:
            group = option_group(options["groups"])
            message = message[:options.start()]
        severity = "error" if match["severity"] == "fatal error" else match["severity"]
        diagnostics.append({"file": place[0], "line": place[1], "severity": severity,
                            "group": group, "message": message})
    return diagnostics


def option_group(options):
    """The warning group of an option list such as `-Werror,-Wfoo`.

    The `-Werror` part names no group; `-Werror=foo` names `foo` when nothing
    else does. GCC's `-Wformat=` keeps its `=`.
    """
    names = [name.strip() for name in options.split(",")]
    for name in names:
        if name.startswith("-W") and name != "-Werror" and not name.startswith("-Werror="):
            return name[2:]
    for name in names:
        if name.startswith("-Werror="):
            return name[len("-Werror="):]
    return ""


def message_class(message):
    """A stable class for an ungrouped diagnostic: its words without the names
    and numbers they quote."""
    words = QUOTED.sub("'_'", message)
    words = NUMBER.sub("N", words)
    return words.strip()[:90]


def diagnostic_key(diagnostic):
    return (diagnostic["file"], diagnostic["line"], diagnostic["severity"],
            diagnostic["group"])


def diagnostic_class(diagnostic):
    if diagnostic["group"]:
        return "-W" + diagnostic["group"]
    return f"{diagnostic['severity']}: {message_class(diagnostic['message'])}"


def compare(reference, bcc):
    """Matches two diagnostic lists by key.

    Returns `(both, missed, extra, regrouped)`: the matched pairs' reference
    diagnostics, the reference's unmatched ones, bcc's unmatched ones, and
    `(reference, bcc)` pairs left unmatched on one line with one severity and
    different groups. Within a key, and among the candidates for a
    regrouping, diagnostics of one message class pair first, so that two
    diagnostics of one line are not paired across.
    """
    pending = collections.defaultdict(list)
    for diagnostic in bcc:
        pending[diagnostic_key(diagnostic)].append(diagnostic)
    both, missed = [], []
    for diagnostic in reference:
        bucket = pending.get(diagnostic_key(diagnostic))
        if bucket:
            bucket.remove(best_partner(diagnostic, bucket))
            both.append(diagnostic)
        else:
            missed.append(diagnostic)
    extra = [diagnostic for bucket in pending.values() for diagnostic in bucket]
    regrouped = []
    unpaired = []
    for diagnostic in missed:
        candidates = [candidate for candidate in extra
                      if candidate["file"] == diagnostic["file"]
                      and candidate["line"] == diagnostic["line"]
                      and candidate["severity"] == diagnostic["severity"]]
        if not candidates:
            unpaired.append(diagnostic)
        else:
            partner = best_partner(diagnostic, candidates)
            extra.remove(partner)
            regrouped.append((diagnostic, partner))
    return both, unpaired, extra, regrouped


def best_partner(diagnostic, candidates):
    """The first candidate of `diagnostic`'s message class, or the first."""
    words = message_class(diagnostic["message"])
    return next((candidate for candidate in candidates
                 if message_class(candidate["message"]) == words), candidates[0])


def is_middle_end(identity, diagnostic):
    if diagnostic["group"] in MIDDLE_END.get(identity, ()):
        return identity != "gcc" or diagnostic["group"] != "uninitialized" \
            or any(words in diagnostic["message"] for words in MIDDLE_END_WORDS)
    return False


# Running


def command_run(arguments):
    jobs = []
    references = parse_references(arguments.reference)
    if arguments.fixtures:
        jobs.extend(fixture_jobs(arguments.bcc, arguments.fixtures, references))
    sources = list(arguments.sources)
    if arguments.list:
        sources.extend(Path(line.strip()) for line in arguments.list.read_text().splitlines()
                       if line.strip())
    if sources:
        if not arguments.identity:
            sys.exit("diagnostic_parity: --sources needs --identity")
        reference = references.get(arguments.identity) or references.get(None)
        if not reference:
            sys.exit("diagnostic_parity: --sources needs --reference")
        jobs.extend(source_jobs(arguments, sources, reference))
    if not jobs:
        sys.exit("diagnostic_parity: nothing to compile")
    arguments.output.parent.mkdir(parents=True, exist_ok=True)
    if arguments.resume and arguments.output.exists():
        kept = {(result["identity"], result["source"], result["options"])
                for result in load_results([arguments.output])}
        jobs = [job for job in jobs
                if (job["identity"], job["source"], job["options"]) not in kept]
    done = 0
    with arguments.output.open("a" if arguments.resume else "w") as output, \
            concurrent.futures.ThreadPoolExecutor(max_workers=arguments.jobs) as pool:
        wrapper = memory_wrapper(arguments.memory_max)
        for result in pool.map(lambda job: run_job(job, arguments.timeout, wrapper), jobs):
            result["corpus"] = arguments.corpus
            output.write(json.dumps(result) + "\n")
            done += 1
            if done % 200 == 0:
                print(f"diagnostic_parity: {done}/{len(jobs)}", file=sys.stderr, flush=True)
    return 0


def parse_references(values):
    references = {}
    for value in values:
        identity, separator, path = value.partition("=")
        if separator and identity in ("clang", "gcc"):
            references[identity] = path
        else:
            references[None] = value
    return references


def fixture_jobs(bcc, directory, references):
    """The golden fixtures under their recorded arguments, as the golden test
    runs them, against the reference their identity names."""
    jobs = []
    for source in sorted(directory.glob("*.c")):
        arguments_file = source.with_suffix(".args")
        options = arguments_file.read_text().split() if arguments_file.exists() else []
        translated = translate_fixture_options(options)
        if translated is None:
            continue
        identity, reference_options = translated
        reference = references.get(identity)
        if not reference:
            continue
        # A fixture without a format is written in bcc's own; read it in the
        # identity's.
        bcc_options = list(options)
        if not any(option.startswith("--diagnostic-format=") for option in options):
            bcc_options.append(f"--diagnostic-format={identity}")
        jobs.append({
            "identity": identity, "source": source.name, "cwd": str(directory),
            "bcc": [bcc, "-nostdlibinc", *bcc_options, source.name],
            "reference": [reference, *MODE[identity], *reference_options, source.name],
            "options": " ".join(options),
        })
    return jobs


def translate_fixture_options(options):
    """The reference's command line for a fixture's bcc options.

    Returns `(identity, options)`, or `None` for a fixture under another
    identity, diagnostic format or target, or with an option of bcc's own
    that changes what it reports.
    """
    identity = "clang"
    translated = []
    words = iter(options)
    for option in words:
        if option.startswith("--compiler-identity="):
            identity = option.split("=", 1)[1]
        elif option.startswith("--diagnostic-format="):
            if option.split("=", 1)[1] not in ("clang", "gcc"):
                return None
        elif option.startswith("--target="):
            if option != "--target=x86_64-unknown-linux-gnu":
                return None
            translated.append(option)
        elif option.startswith("--std="):
            translated.append(option[1:])
        elif option in ("--syntax-only", "--compiler-extensions"):
            continue
        elif option.startswith("--") or option == "-fdiagnostics-parseable-fixits":
            return None
        elif option in ("-I", "-isystem", "-include", "-D", "-U"):
            translated.extend((option, next(words, "")))
        else:
            translated.append(option)
    if identity not in ("clang", "gcc"):
        return None
    if identity == "gcc":
        translated = [option for option in translated if not option.startswith("--target=")]
    else:
        translated.insert(0, "-nostdlibinc")
    return identity, translated


def source_jobs(arguments, sources, reference):
    personality = "--clang-mode" if arguments.identity == "clang" else "--gcc-mode"
    limit = "-ferror-limit=0" if arguments.identity == "clang" else "-fmax-errors=0"
    common = [f"-I{directory}" for directory in arguments.include]
    common += [f"-D{definition}" for definition in arguments.define]
    jobs = []
    for options in arguments.options or [""]:
        option_list = options.split()
        for source in sources:
            jobs.append({
                "identity": arguments.identity, "source": str(source),
                "cwd": str(arguments.cwd or Path.cwd()),
                "bcc": [arguments.bcc, personality, *MODE[arguments.identity], limit, *common,
                        *option_list, str(source)],
                "reference": [reference, *MODE[arguments.identity], limit, *common,
                              *option_list, str(source)],
                "options": options,
            })
    return jobs


def memory_wrapper(size):
    """The command prefix that caps a compiler's memory: a transient systemd
    scope, since bcc reserves address space that an `RLIMIT_AS` would
    refuse."""
    if not size:
        return []
    return ["systemd-run", "--user", "--scope", "-q", "-p", f"MemoryMax={size}",
            "-p", "MemorySwapMax=0"]


def run_job(job, timeout, wrapper=()):
    result = {key: job[key] for key in ("identity", "source", "options", "cwd")}
    for side in ("reference", "bcc"):
        diagnostics, status = run_compiler([*wrapper, *job[side]], job["cwd"], timeout)
        if len(diagnostics) > KEPT_DIAGNOSTICS:
            result[f"{side}_dropped"] = True
            diagnostics = diagnostics[:KEPT_DIAGNOSTICS]
        result[side] = diagnostics
        result[f"{side}_status"] = status
    return result


def run_compiler(command, cwd, timeout):
    """Runs one compiler and reads its diagnostics from a temporary file, so
    that a unit made to reach a translation limit, whose diagnostics run to
    many megabytes, is never held whole."""
    environment = dict(os.environ, NO_COLOR="1", LC_ALL="C", RUST_BACKTRACE="0")
    for name in ("CLICOLOR_FORCE", "CPATH", "C_INCLUDE_PATH", "GCC_COLORS"):
        environment.pop(name, None)
    with tempfile.TemporaryFile() as stderr:
        try:
            completed = subprocess.run(command, cwd=cwd, env=environment,
                                       stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                       stderr=stderr, timeout=timeout, check=False)
        except subprocess.TimeoutExpired:
            return [], "timeout"
        except OSError as error:
            return [], f"failed: {error}"
        stderr.seek(0)
        lines = (line.decode("utf-8", "replace") for line in stderr)
        panicked = False

        def watched(lines):
            nonlocal panicked
            for line in lines:
                panicked |= "panicked at" in line or "oom-kill" in line
                yield line
        diagnostics = parse_diagnostics(watched(lines))
    if completed.returncode < 0 or panicked:
        return diagnostics, "crash"
    # A process the scope's cap stopped: systemd-run reports its signal.
    if completed.returncode in (137, 143):
        return diagnostics, "crash"
    return diagnostics, completed.returncode


# Reporting


def load_results(paths):
    results = []
    for path in paths:
        with path.open() as handle:
            results.extend(json.loads(line) for line in handle if line.strip())
    return results


def tally(results):
    """Counts per (identity, corpus, class): diagnostics and files in each
    outcome, with example locations."""
    table = {}

    def row(identity, corpus, name):
        key = (identity, corpus, name)
        if key not in table:
            table[key] = {"identity": identity, "corpus": corpus, "class": name,
                          "both": 0, "missed": 0, "extra": 0, "regrouped": 0,
                          "files": {"both": set(), "missed": set(), "extra": set(),
                                    "regrouped": set()},
                          "examples": {"missed": [], "extra": [], "regrouped": []},
                          "out_of_scope": False}
        return table[key]

    def note(entry, outcome, unit, diagnostic, detail=None):
        entry[outcome] += 1
        entry["files"][outcome].add(unit)
        if outcome != "both" and len(entry["examples"][outcome]) < 12:
            place = f"{diagnostic['file']}:{diagnostic['line']}"
            if not unit.endswith(diagnostic["file"]):
                place = f"{place} ({unit} {entry_options(result)})".rstrip()
            elif entry_options(result):
                place = f"{place} ({entry_options(result)})"
            entry["examples"][outcome].append(place if detail is None else f"{place} {detail}")

    for result in results:
        identity, corpus = result["identity"], result["corpus"]
        unit = unit_name(result)
        if failed(result.get("bcc_status", "")) and not failed(result.get("reference_status", "")):
            status = str(result["bcc_status"]).split(":")[0]
            note(row(identity, corpus, f"bcc {status}"), "extra", unit, {"file": unit, "line": 0})
        if not comparable(result):
            continue
        both, missed, extra, regrouped = compare(result["reference"], result["bcc"])
        for diagnostic in both:
            note(row(identity, corpus, diagnostic_class(diagnostic)), "both", unit, diagnostic)
        for diagnostic in missed:
            entry = row(identity, corpus, diagnostic_class(diagnostic))
            entry["out_of_scope"] |= is_middle_end(identity, diagnostic)
            note(entry, "missed", unit, diagnostic)
        for diagnostic in extra:
            note(row(identity, corpus, diagnostic_class(diagnostic)), "extra", unit, diagnostic)
        for reference, ours in regrouped:
            name = f"{diagnostic_class(reference)} as {diagnostic_class(ours)}"
            note(row(identity, corpus, name), "regrouped", unit, reference)
    return table


def failed(status):
    """Whether a run's status says the compiler did not finish: it timed
    out, crashed or could not be started."""
    status = str(status)
    return status in ("timeout", "crash") or status.startswith("failed")


def comparable(result):
    """Whether a unit's two runs can be compared: both compilers finished,
    and neither run's diagnostics were cut at [`KEPT_DIAGNOSTICS`]."""
    return not (failed(result.get("reference_status", "")) or failed(result.get("bcc_status", ""))
                or result.get("reference_dropped") or result.get("bcc_dropped"))


def unit_name(result):
    """A unit's name in the report: its path as compiled, under the name of
    the directory it was compiled in, which tells apart projects with a
    `compress.c` each."""
    source = result["source"]
    if os.path.isabs(source) or not result.get("cwd"):
        return source
    return f"{Path(result['cwd']).name}/{source}"


def entry_options(result):
    """A unit's options as an example shows them: shortened past 40
    characters."""
    options = result.get("options", "")
    return options if len(options) <= 40 else options[:37] + "..."


def ranked(rows):
    """Ranks rows by files affected, real-world corpora first."""
    def affected(entry):
        return len(entry["files"]["missed"] | entry["files"]["extra"] |
                   entry["files"]["regrouped"])
    return sorted(rows, key=lambda entry: (entry["out_of_scope"],
                                           -(affected(entry) if entry["corpus"] == "realworld"
                                             else 0),
                                           -affected(entry),
                                           -(entry["missed"] + entry["extra"]),
                                           entry["class"]))


def summary(results):
    counts = collections.Counter()
    units = collections.defaultdict(set)
    for result in results:
        key = (result["identity"], result["corpus"])
        counts[key + ("bcc_crash",)] += failed(result.get("bcc_status", ""))
        if not comparable(result):
            counts[key + ("skipped",)] += 1
            continue
        units[key].add((unit_name(result), result.get("options", "")))
        both, missed, extra, regrouped = compare(result["reference"], result["bcc"])
        counts[key + ("both",)] += len(both)
        counts[key + ("missed",)] += len(missed)
        counts[key + ("extra",)] += len(extra)
        counts[key + ("regrouped",)] += len(regrouped)
        counts[key + ("exact",)] += not (missed or extra or regrouped)
    return counts, units


def command_report(arguments):
    results = load_results(arguments.results)
    table = tally(results)
    counts, units = summary(results)
    if arguments.format == "json":
        rows = []
        for entry in ranked(table.values()):
            rows.append({**{key: entry[key] for key in
                            ("identity", "corpus", "class", "both", "missed", "extra",
                             "regrouped", "out_of_scope")},
                         "files": {key: len(value) for key, value in entry["files"].items()},
                         "examples": entry["examples"]})
        json.dump({"rows": rows}, sys.stdout, indent=1)
        print()
        return 0
    print(render_markdown(table, counts, units, arguments.top, arguments.examples))
    return 0


def render_markdown(table, counts, units, top, examples):
    lines = []
    keys = sorted(units)
    lines.append("| Identity | Corpus | Units | Same set | Both | bcc misses | bcc extra "
                 "| Regrouped | bcc crashes | Not compared |")
    lines.append("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for identity, corpus in keys:
        key = (identity, corpus)
        lines.append(f"| {identity} | {corpus} | {len(units[key])} | {counts[key + ('exact',)]} "
                     f"| {counts[key + ('both',)]} | {counts[key + ('missed',)]} "
                     f"| {counts[key + ('extra',)]} | {counts[key + ('regrouped',)]} "
                     f"| {counts[key + ('bcc_crash',)]} | {counts[key + ('skipped',)]} |")
    for identity in sorted({identity for identity, _ in keys}):
        for corpus in sorted({corpus for this, corpus in keys if this == identity},
                             key=lambda name: (name != "realworld", name)):
            rows = [entry for entry in table.values()
                    if entry["identity"] == identity and entry["corpus"] == corpus
                    and (entry["missed"] or entry["extra"] or entry["regrouped"])]
            if not rows:
                continue
            lines.append("")
            lines.append(f"### {identity}: {corpus}")
            lines.append("")
            lines.append("| Class | Files missed | Files extra | Both | Missed | Extra "
                         "| Regrouped | Examples |")
            lines.append("| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |")
            for entry in ranked(rows)[:top]:
                name = entry["class"].replace("|", "\\|")
                if entry["out_of_scope"]:
                    name += " (middle end)"
                shown = []
                for outcome in ("missed", "extra", "regrouped"):
                    shown.extend(f"{outcome[0]}: {place}"
                                 for place in entry["examples"][outcome][:examples])
                lines.append(
                    f"| `{name}` | {len(entry['files']['missed'])} "
                    f"| {len(entry['files']['extra'])} | {entry['both']} | {entry['missed']} "
                    f"| {entry['extra']} | {entry['regrouped']} "
                    f"| {'; '.join(shown[:examples * 2]).replace('|', '/')} |")
    return "\n".join(lines)


# The generated flow corpus


def command_generate(arguments):
    arguments.directory.mkdir(parents=True, exist_ok=True)
    for name, text in flow_corpus():
        (arguments.directory / f"{name}.c").write_text(text)
    return 0


def flow_corpus():
    """Small units, one construct each, for the warnings that need a flow or
    scope-end analysis: uninitialized uses, unused entities and values,
    unreachable code, missing returns, fallthrough, shadowing, sign and
    tautological comparisons, format strings, implicit conversions, constant
    array bounds and null dereferences. Each body is wrapped in a function
    with parameters `int c, unsigned u, int *p, char *s, long l`."""
    prelude = ("int printf(const char *, ...);\nint g(int);\n"
               "void stop(void) __attribute__((noreturn));\n"
               "int glob;\nenum e { A, B, C };\n")
    bodies = {
        # uninitialized
        "uninit_plain": "int x; return x;",
        "uninit_branch": "int x; if (c) x = 1; return x;",
        "uninit_loop": "int x; while (c--) x = c; return x;",
        "uninit_switch": "int x; switch (c) { case 1: x = 1; break; case 2: x = 2; } return x;",
        "uninit_self": "int x = x + 1; return x;",
        "uninit_address": "int x; g(*&x); return 0;",
        "uninit_compound": "int x; x += 1; return x;",
        "uninit_increment": "int x; x++; return x;",
        "uninit_pointer_arg": "int x; int *q = &x; return *q;",
        "uninit_goto": "int x; if (c) goto out; x = 1; out: return x;",
        "uninit_struct": "struct { int a; } st; return st.a;",
        "uninit_array": "int a[2]; return a[0];",
        "uninit_ternary": "int x; return c ? x : 0;",
        "uninit_logical": "int x; return c && x;",
        "uninit_for_init": "int i; for (; i < 3; i++) g(i); return 0;",
        "uninit_const_pointer": "int x; void h(const int *); h(&x); return x;",
        # unused entities
        "unused_variable": "int x; return 0;",
        "unused_set_variable": "int x; x = 1; return 0;",
        "unused_initialized": "int x = g(1); return 0;",
        "unused_static_local": "static int x; return 0;",
        "unused_const_local": "const int x = 3; return 0;",
        "unused_array": "int a[4]; return 0;",
        "unused_struct": "struct { int a; } st; return 0;",
        "unused_label": "lab: return 0;",
        "unused_typedef": "typedef int T; return 0;",
        "unused_nested_scope": "{ int y; } return 0;",
        "unused_attribute": "int x __attribute__((unused)); return 0;",
        "unused_void_cast": "int x; (void)x; return 0;",
        "unused_value_comparison": "c == 1; return 0;",
        "unused_value_arith": "c + 1; return 0;",
        "unused_value_deref": "*p; return 0;",
        "unused_value_comma": "(c, g(1)); return 0;",
        "unused_value_cast": "(long)c; return 0;",
        "unused_value_negation": "!c; return 0;",
        "unused_value_constant": "42; return 0;",
        "unused_value_string": "\"x\"; return 0;",
        "unused_value_ternary": "c ? g(1) : 0; return 0;",
        "unused_value_shift": "c << 1; return 0;",
        "unused_result_attr": "int r(void) __attribute__((warn_unused_result)); r(); return 0;",
        "set_but_unused_param": "c = 1; return 0;",
        "unused_after_error_scope": "{ int y; undeclared_name = 1; } return 0;",
        # unreachable and returns
        "missing_return": "if (c) return 1;",
        "missing_return_loop": "while (c) return 1;",
        "missing_return_switch": "switch (c) { case 1: return 1; }",
        "missing_return_enum_switch": "switch ((enum e)c) { case A: return 1; case B: return 2; "
                                      "case C: return 3; }",
        "noreturn_end": "stop();",
        "unreachable_after_return": "return 1; g(2);",
        "unreachable_after_break": "while (c) { break; g(1); } return 0;",
        "unreachable_after_noreturn": "stop(); g(1); return 0;",
        "unreachable_dead_branch": "if (0) g(1); return 0;",
        "unreachable_while_zero": "while (0) g(1); return 0;",
        "unreachable_after_goto": "goto end; g(1); end: return 0;",
        "unreachable_loop_forever": "for (;;) g(1); return 0;",
        "return_void_value": "return;",
        # fallthrough
        "fallthrough_plain": "switch (c) { case 1: g(1); case 2: g(2); } return 0;",
        "fallthrough_attr": "switch (c) { case 1: g(1); __attribute__((fallthrough)); case 2: "
                            "g(2); } return 0;",
        "fallthrough_comment": "switch (c) { case 1: g(1); /* fall through */ case 2: g(2); } "
                               "return 0;",
        "fallthrough_empty": "switch (c) { case 1: case 2: g(2); } return 0;",
        "switch_enum_missing": "switch ((enum e)c) { case A: break; } return 0;",
        "switch_unreachable_case": "switch (c) { g(0); case 1: break; } return 0;",
        "switch_bool": "switch (c == 1) { case 0: break; case 1: break; } return 0;",
        "switch_outside_range": "switch ((unsigned char)c) { case 300: break; } return 0;",
        # shadowing
        "shadow_local": "int x = 1; { int x = 2; g(x); } return x;",
        "shadow_param": "{ int c = 2; g(c); } return 0;",
        "shadow_global": "int glob = 1; return glob;",
        # comparisons
        "sign_compare": "return c < u;",
        "sign_compare_eq": "return c == u;",
        "sign_compare_ternary": "return c ? c : u;",
        "unsigned_nonnegative": "return u >= 0;",
        "unsigned_negative": "return u < 0;",
        "tautology_char": "return (unsigned char)c < 256;",
        "self_compare": "return c == c;",
        "bool_compare": "return (c > 1) == 2;",
        "bitwise_compare": "return (c & 8) == 1;",
        "logical_constant": "return c && 4;",
        "logical_or_overlap": "return c != 1 || c != 2;",
        "parentheses_assign": "if (c = 1) return 1; return 0;",
        "parentheses_logical": "return c || u && l;",
        "parentheses_shift": "return c << 1 + 2;",
        "parentheses_bitwise": "return c & 1 == 0;",
        "pointer_compare_zero": "return p > 0;",
        "address_always_true": "int x; return &x != 0;",
        "function_always_true": "return g ? 1 : 0;",
        "array_always_true": "int a[2] = {0}; return a ? a[0] : 0;",
        "empty_body_if": "if (c); return 0;",
        "empty_body_for": "for (c = 0; c < 3; c++); return c;",
        "misleading_indent": "if (c)\n    g(1);\n    g(2);\n  return 0;",
        # format strings
        "format_int_as_string": "printf(\"%s\", c); return 0;",
        "format_extra_args": "printf(\"x\", c); return 0;",
        "format_missing_args": "printf(\"%d %d\", c); return 0;",
        "format_long": "printf(\"%d\", l); return 0;",
        "format_unsigned": "printf(\"%d\", u); return 0;",
        "format_nonliteral": "printf(s); return 0;",
        "format_pointer": "printf(\"%p\", c); return 0;",
        "format_bad_conversion": "printf(\"%y\", c); return 0;",
        "format_zero_length": "printf(\"\"); return 0;",
        # conversions
        "conversion_narrow": "char x = l; return x;",
        "conversion_float": "float f = 1e100; return (int)f;",
        "conversion_constant": "char x = 300; return x;",
        "conversion_sign": "unsigned x = -1; return (int)x;",
        "conversion_pointer_int": "int x = p; return x;",
        "conversion_int_pointer": "int *q = c; return *q;",
        "conversion_incompatible_pointer": "long *q = p; return (int)*q;",
        "conversion_discard_const": "const char *k = s; char *m = k; return *m;",
        "conversion_float_int": "int x = 1.5; return x;",
        "conversion_enum": "enum e x = 7; return x;",
        "conversion_bool_pointer": "_Bool b = p; return b;",
        "conversion_shift_count": "return c << 40;",
        "conversion_shift_negative": "return c << -1;",
        "conversion_division_zero": "return c / 0;",
        "conversion_overflow": "return 2147483647 + 1;",
        "conversion_literal_range": "return (int)4294967296;",
        "conversion_char_subscript": "char k = 1; int a[3] = {0}; return a[k];",
        # bounds and null
        "bounds_constant": "int a[3] = {0}; return a[3];",
        "bounds_negative": "int a[3] = {0}; return a[-1];",
        "bounds_past": "int a[3] = {0}; return *(a + 5);",
        "bounds_string": "return \"ab\"[5];",
        "null_deref": "return *(int *)0;",
        "null_member": "struct sx { int a; }; return ((struct sx *)0)->a;",
        "null_argument": "void h(int *) __attribute__((nonnull)); h(0); return 0;",
        "return_local_address": "int x = c; int *q = &x; return q != 0;",
        "sizeof_pointer": "int a[4]; int *q = a; return (int)(sizeof(q) / sizeof(q[0]));",
        "sizeof_array_param": "return (int)sizeof(p);",
        "memset_args": "void *memset(void *, int, unsigned long); int a[4]; memset(a, 4, 0); "
                       "return a[0];",
        "implicit_declaration": "return undeclared_function(c);",
        "implicit_int_return": "return glob;",
        "string_plus_int": "const char *k = \"abc\" + c; return *k;",
        "char_comparison_literal": "return s == \"x\";",
        "assign_self": "c = c; return c;",
        "double_promotion": "float f = 1.0f; return (int)(f * 2.0);",
        "int_in_bool_context": "return (c << 1) ? 1 : 0;",
        "comma_misuse": "int x = (g(1), 2); return x;",
        "unsequenced": "int i = 0; i = i++ + 1; return i;",
    }
    for name, body in bodies.items():
        if "\n" in body:
            text = f"{prelude}int f(int c, unsigned u, int *p, char *s, long l)\n{{\n  {body}\n}}\n"
        else:
            text = (f"{prelude}int f(int c, unsigned u, int *p, char *s, long l)\n{{\n  "
                    f"{body}\n}}\n")
        yield name, text
    # Units that need file-scope constructs.
    yield "unused_static_function", prelude + "static int h(void) { return 1; }\n"
    yield "unused_static_variable", prelude + "static int unused_object;\n"
    yield "unused_static_const", prelude + "static const int unused_constant = 4;\n"
    yield "undefined_static_function", prelude + "static int h(void);\nint k(void) { return h(); }\n"
    yield "unused_inline_function", prelude + "static inline int h(void) { return 1; }\n"
    yield "unused_parameter", prelude + "int f(int unused) { return 0; }\n"
    yield "unused_parameter_definition_old", prelude + "int f(a) int a; { return 0; }\n"
    yield "missing_prototype", prelude + "int k() { return 0; }\n"
    yield "strict_prototype_call", prelude + "int k(); int m(void) { return k(1); }\n"
    yield "missing_declaration", prelude + "int exported_without_declaration(void) { return 0; }\n"
    yield "redundant_declaration", prelude + "int g(int);\n"
    yield "nested_extern", prelude + "int f(void) { extern int z; return z; }\n"
    yield "empty_translation", "\n"
    yield "missing_newline", prelude + "int z;"
    yield "tentative_array", prelude + "int arr[];\n"
    yield "unused_macro", prelude + "#define UNUSED_MACRO 1\nint z;\n"
    yield "main_return_type", prelude + "void main(void) { }\n"
    yield "old_style_definition", prelude + "int k(a) int a; { return a; }\n"
    yield "implicit_int_global", prelude + "static x = 1;\nint k(void) { return x; }\n"
    yield "declaration_after_statement", prelude + "int k(void) { g(1); int x = 2; return x; }\n"
    yield "vla", prelude + "int k(int n) { int a[n]; a[0] = 0; return a[0]; }\n"
    yield "unused_but_set_global", prelude + "static int set_only;\nvoid k(void) { set_only = 1; }\n"
    yield "unused_after_syntax_error", (prelude + "int k(void) {\n  int unused_x;\n"
                                        "  int y = ;\n  return 0;\n}\n")
    yield "unused_after_pp_error", (prelude + "int k(void) {\n  int unused_x;\n"
                                    "#error stop\n  return 0;\n}\n")
    yield "unused_before_later_error", (prelude + "int k(void) {\n  int unused_x;\n"
                                        "  return 0;\n}\nint m = ;\n")
    yield "unreachable_after_error", (prelude + "int k(void) {\n  return 0;\n  g(1);\n"
                                      "  undeclared_name = 1;\n}\n")
    yield "uninit_after_error", (prelude + "int k(void) {\n  int x;\n  undeclared_name = 1;\n"
                                 "  return x;\n}\n")
    yield "missing_return_after_error", (prelude + "int k(int c) {\n  undeclared_name = 1;\n"
                                         "  if (c) return 1;\n}\n")


if __name__ == "__main__":
    sys.exit(main())
