#!/usr/bin/env python3
"""Differential test of GNU `target_clones` multiversioning.

Each seed makes one C program with a few functions that `target_clones`
makes versions of: each lists two to five features of the set both GCC and
Clang make versions for, in random order, with `default` somewhere among
them. Some are `static`, some recursive (a call of the function inside its
own versions), some `inline` and `static`, and each is called directly, from
another function, through a pointer the program stores in initialized data,
and through one its code takes. The program prints what the calls compute,
then one line `@ <name> <offset>` for each function: the distance from
`main` of a label in the version that ran, whose address the body stores
(GNU labels as values), which names that version once the executable's
symbol table is read (`nm`). The function's own address names no version:
both compilers make it a PLT entry in an executable. The expected version
is the first feature of the list, in the compiler's order (bcc's
`target::clone_priority`, measured from GCC 14.2 and Clang 23), that the
host's `/proc/cpuinfo` lists, else `default`.

The reference is the host GCC at `-O0` under GCC's names (`f.avx2`,
`f.sse4_2`, `f.default`), and the pinned Clang at `-O0` under Clang's
(`f.avx2.0`); GCC at `-O2` and Clang at `-O2` are oracles too. bcc's arms
are its LLVM back end (with and without `--opt=bcc`, both identities), its
native back end (assembly and direct objects, with and without
`--opt=bcc`, both identities, `-fPIC`, the stack protector and
`-finstrument-functions` with hooks the program defines) and its
interpreter (with and without `--opt=bcc`), whose results must match; the
interpreter has no executable to read, so its `@` lines are dropped, and it
chooses by its modeled processor rather than the host. Each executable arm
must also run the version the host's features select, under its identity's
names.

Besides running, each seed compares symbol tables: bcc's object under each
identity against the reference compiler's (`nm`: each version, the
resolver and the indirect function, with their binding), and links bcc's
definitions with a caller the reference compiler built, and the reference
compiler's definitions with bcc's caller, and runs both.

    python3 scripts/multiversion_differential.py --bcc <bcc-rust> \\
        --clang <clang> --output <dir> --count 200 --seed 1

With `--attribute target`, each seed makes a program of Clang's `target`
multiversioning instead: functions with two to five versions, each a body
of its own written in the program (`target("default")`, single features,
pairs, processors as `arch=` and processors with a feature), declared in
random order, some ahead of their definitions or after a plain
declaration, some `static`, `static inline` or `inline`, some recursive.
Each version returns a value of its own and records which version ran.
The reference is the pinned Clang at `-O0`, Clang at `-O2` an oracle, and
bcc's arms are those of Clang's identity. Each program runs twice: on the
host, as the runtime's `__cpu_indicator_init` describes it, and against a
processor the program describes itself (`-DFAKE_MODEL`: its own
`__cpu_model`, `__cpu_features2` and an empty `__cpu_indicator_init`,
which the linker takes before libgcc's), random features and a random
processor, so that every arm, the interpreter too, chooses for the same
processor, which also tests the versions this host cannot run. The
version each arm runs must be the one Clang's priority picks
(`expected_version`), and the symbol tables (`readelf`: name, type,
binding, visibility), with and without `-fvisibility=hidden`, and links
across the compilers must agree too.

Linux x86-64 with glibc only: the programs run on the host.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import re
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"

# The features both compilers make versions for, highest priority first in
# each (bcc's `target::cpu_model`, measured from GCC 14.2 and Clang 23).
GCC_PRIORITY = ["avx512f", "avx2", "bmi2", "fma", "xop", "fma4", "bmi", "avx", "pclmul",
                "aes", "popcnt", "sse4.2", "sse4.1", "sse4a", "ssse3", "sse3", "sse2",
                "sse", "mmx"]
CLANG_PRIORITY = ["avx512f", "avx2", "bmi2", "fma", "xop", "fma4", "bmi", "avx", "pclmul",
                  "aes", "popcnt", "sse4.2", "sse4.1", "sse4a", "ssse3", "sse3", "sse2",
                  "sse", "mmx"]
# The names `/proc/cpuinfo` gives those features.
CPUINFO = {"sse3": "pni", "sse4.1": "sse4_1", "sse4.2": "sse4_2", "pclmul": "pclmulqdq",
           "bmi": "bmi1"}
# The features the generator lists: AVX-512 is left out, as bcc's `target`
# does not implement it.
FEATURES = [feature for feature in GCC_PRIORITY if feature != "avx512f"]

ORACLES = {
    "gcc-O0": ["gcc", "-O0"],
    "gcc-O2": ["gcc", "-O2"],
    "clang-O0": ["{clang}", "-O0"],
    "clang-O2": ["{clang}", "-O2"],
}
REFERENCE = "gcc-O0"
ARMS = {
    "A0": ["--llvm-opt=O0"],
    "A1": ["--opt=bcc"],
    "A2": ["--llvm-opt=O2"],
    "A1-gcc": ["--compiler-identity=gcc", "--opt=bcc"],
    "A0-instr": ["--llvm-opt=O0", "-finstrument-functions", "-DHOOKS"],
    "I0": ["--interpret"],
    "I1": ["--interpret", "--opt=bcc"],
    "I1-gcc": ["--interpret", "--opt=bcc", "--compiler-identity=gcc"],
    "B0": ["--backend=native"],
    "B1": ["--backend=native", "--opt=bcc"],
    "B0-obj": ["--backend=native", "--native-object"],
    "B1-obj": ["--backend=native", "--opt=bcc", "--native-object"],
    "B1-ssp": ["--backend=native", "--opt=bcc", "-fstack-protector-all"],
    "B1-pic": ["--backend=native", "--opt=bcc", "-fPIC"],
    "B1-gcc": ["--backend=native", "--compiler-identity=gcc", "--opt=bcc"],
    "B1-instr": ["--backend=native", "--opt=bcc", "-finstrument-functions", "-DHOOKS"],
}

HOOKS = """\
#ifdef HOOKS
static int entered;
__attribute__((no_instrument_function)) void __cyg_profile_func_enter(void *f, void *c)
{ (void)f; (void)c; entered++; }
__attribute__((no_instrument_function)) void __cyg_profile_func_exit(void *f, void *c)
{ (void)f; (void)c; }
#endif
"""


def version_name(function, feature, index, gcc):
    """The symbol of a version, as the compiler names it."""
    if gcc:
        return f"{function}.{feature.replace('.', '_').replace('-', '_')}"
    return f"{function}.{feature}.{index}"


def chosen(versions, host, gcc):
    """The feature of the version the resolver picks on a processor with
    the features `host`, or `default`."""
    order = GCC_PRIORITY if gcc else CLANG_PRIORITY
    for feature in order:
        if feature in versions and CPUINFO.get(feature, feature) in host:
            return feature
    return "default"


class Program:
    """One generated program: its multiversioned functions and the calls
    of them."""

    def __init__(self, seed):
        self.seed = seed
        rng = random.Random(seed)
        self.functions = []
        for number in range(rng.randint(1, 4)):
            features = rng.sample(FEATURES, rng.randint(1, 4))
            versions = list(features)
            versions.insert(rng.randint(0, len(versions)), "default")
            self.functions.append({
                "name": f"mv{number}",
                "versions": versions,
                "static": rng.random() < 0.3,
                "inline": rng.random() < 0.2,
                "recursive": rng.random() < 0.4,
                "kind": rng.choice(["int", "long", "double"]),
                "constant": rng.randint(1, 1000),
            })
        self.facts = {
            "seed": seed,
            "functions": [{key: function[key] for key in ("name", "versions", "static")}
                          for function in self.functions],
        }

    def function(self, function):
        kind = function["kind"]
        storage = "static " if function["static"] else ""
        if function["static"] and function["inline"]:
            storage = "static inline "
        versions = ", ".join(f'"{version}"' for version in function["versions"])
        name = function["name"]
        if function["recursive"]:
            body = (f"    if (n <= 0)\n        return ({kind})seed;\n"
                    f"    return {name}(n - 1, seed * 3 + n) + ({kind})n;\n")
        else:
            body = (f"    {kind} total = ({kind})seed;\n"
                    f"    for (int i = 0; i < n; i++)\n"
                    f"        total = total * 2 + ({kind})(i ^ {function['constant']});\n"
                    f"    return total;\n")
        return (f"static void *volatile where_{name};\n"
                f"__attribute__((target_clones({versions})))\n"
                f"{storage}{kind} {name}(int n, {kind} seed) {{\n"
                f"here:\n    where_{name} = &&here;\n{body}}}\n")

    def source(self):
        parts = ["#include <stdio.h>\n", HOOKS]
        for function in self.functions:
            parts.append(self.function(function))
            name, kind = function["name"], function["kind"]
            parts.append(f"static {kind} (*const stored_{name})(int, {kind}) = {name};\n")
            parts.append(f"static {kind} call_{name}(int n) {{ return {name}(n, 3); }}\n")
        parts.append("int main(void) {\n")
        for function in self.functions:
            name, kind = function["name"], function["kind"]
            form = "%.1f" if kind == "double" else "%ld"
            cast = "(double)" if kind == "double" else "(long)"
            parts.append(f"    {kind} (*volatile taken_{name})(int, {kind}) = {name};\n")
            for call in (f"{name}(5, 2)", f"call_{name}(4)", f"stored_{name}(3, 1)",
                         f"taken_{name}(2, 7)"):
                parts.append(f'    printf("{name} {form}\\n", {cast}{call});\n')
        for function in self.functions:
            name = function["name"]
            parts.append(f'    printf("@ {name} %ld\\n", (long)((char *)where_{name} '
                         f'- (char *)main));\n')
        parts.append("    return 0;\n}\n")
        return "".join(parts)

    def caller(self):
        """A unit that declares the non-static functions and calls them,
        for the interlink check."""
        parts = []
        for function in self.functions:
            if function["static"]:
                continue
            name, kind = function["name"], function["kind"]
            versions = ", ".join(f'"{version}"' for version in function["versions"])
            parts.append(f"__attribute__((target_clones({versions})))\n"
                         f"{kind} {name}(int n, {kind} seed);\n")
        parts.append("double call_all(void) {\n    double total = 0;\n")
        for function in self.functions:
            if not function["static"]:
                parts.append(f"    total += (double){function['name']}(3, 2);\n")
        parts.append("    return total;\n}\n")
        return "".join(parts)

    def library(self):
        """The non-static functions alone, defined, for the interlink check,
        with a `main` that prints what the caller computes."""
        parts = ['#include <stdio.h>\ndouble call_all(void);\n']
        for function in self.functions:
            if not function["static"]:
                parts.append(self.function(function))
        parts.append('int main(void) { printf("%.1f\\n", call_all()); return 0; }\n')
        return "".join(parts)


def run(command, timeout=120):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=timeout)
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def last_line(text):
    lines = text.strip().splitlines()
    return lines[-1] if lines else ""


def host_features():
    try:
        text = Path("/proc/cpuinfo").read_text()
    except OSError:
        return set()
    match = re.search(r"^flags\s*:(.*)$", text, re.M)
    return set(match.group(1).split()) if match else set()


def symbols(path):
    """The defined symbols of an object or executable: name to (address,
    nm type letter)."""
    code, out, _ = run(["nm", "--defined-only", str(path)])
    table = {}
    if code != 0:
        return None
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3:
            table[parts[2]] = (int(parts[0], 16), parts[1])
    return table


def versions_ran(executable, output):
    """The output without its `@` lines, and the symbol each `@` line names,
    by function."""
    table = symbols(executable) or {}
    code = sorted((address, name) for name, (address, kind) in table.items()
                  if kind in "tT")
    main = table.get("main", (None,))[0]
    plain, ran = [], {}
    for line in output.splitlines():
        if line.startswith("@ "):
            _, function, offset = line.split()
            ran[function] = "?"
            if main is None:
                continue
            address = main + int(offset)
            for start, name in code:
                if start > address:
                    break
                ran[function] = name
        else:
            plain.append(line)
    return "\n".join(plain), ran


def expected_versions(program, host, gcc):
    expected = {}
    for function in program.functions:
        feature = chosen(function["versions"], host, gcc)
        # Clang numbers the versions leaving `default` out, and gives
        # `default` the number after the last.
        features = [version for version in function["versions"] if version != "default"]
        index = features.index(feature) if feature != "default" else len(features)
        expected[function["name"]] = version_name(function["name"], feature, index, gcc)
    return expected


def multiversion_symbols(table, program):
    """The symbols of the multiversioned functions, with their nm types."""
    names = {function["name"] for function in program.functions}
    return sorted((name, kind) for name, (_, kind) in table.items()
                  if name.split(".")[0] in names)


def check(bcc, clang, work, seed, host, arms=None):
    program = Program(seed)
    work.mkdir(parents=True, exist_ok=True)
    source = work / "mv.c"
    source.write_text(program.source())
    row = dict(program.facts, oracles={}, arms={}, symbols={}, interlink={})
    outputs = {}
    for name, command in ORACLES.items():
        if command[0] == "{clang}":
            if not clang:
                continue
            command = [clang, *command[1:]]
        executable = work / f"{name}.exe"
        code, _, err = run([*command, "-w", str(source), "-o", str(executable)])
        if code != 0:
            row["oracles"][name] = "compile-error: " + last_line(err)
            continue
        code, out, _ = run([str(executable)], timeout=30)
        if code != 0:
            # A failed run is never agreement, even with a reference that
            # failed the same way.
            row["oracles"][name] = f"run-error: exit {code}"
            continue
        plain, ran = versions_ran(executable, out)
        outputs[name] = f"exit {code}\n{plain}"
        gcc = name.startswith("gcc")
        if ran != expected_versions(program, host, gcc):
            row["oracles"][name] = f"version: {ran}"
    reference = outputs.get(REFERENCE)
    row["reference"] = reference
    for name, output in outputs.items():
        row["oracles"].setdefault(name, "agree" if output == reference else "disagree")
    for arm, options in ARMS.items():
        if arms is not None and arm not in arms:
            continue
        gcc = "--compiler-identity=gcc" in options
        if "--interpret" in options:
            code, out, err = run([bcc, str(source), f"--target={TARGET}", *options])
            if code != 0 and not out:
                row["arms"][arm] = {"status": "error", "detail": last_line(err)}
                continue
            plain = "\n".join(line for line in out.splitlines() if not line.startswith("@ "))
            output = f"exit {code}\n{plain}"
            ran = None
        else:
            executable = work / f"{arm}.exe"
            code, _, err = run([bcc, str(source), f"--target={TARGET}", *options, "-o",
                                str(executable)])
            if code != 0:
                row["arms"][arm] = {"status": "compile-error", "detail": last_line(err)}
                continue
            code, out, _ = run([str(executable)], timeout=30)
            plain, ran = versions_ran(executable, out)
            output = f"exit {code}\n{plain}"
        entry = {"status": "pass" if output == reference else "wrong"}
        if entry["status"] != "pass":
            entry["detail"] = output[:400]
        elif ran is not None and ran != expected_versions(program, host, gcc):
            entry = {"status": "version", "detail": json.dumps(ran)}
        row["arms"][arm] = entry
    compare_symbols(bcc, clang, work, program, row)
    interlink(bcc, clang, work, program, row)
    return row


def compare_symbols(bcc, clang, work, program, row):
    """bcc's object under each identity against its compiler's."""
    source = work / "mv.c"
    for identity, compiler in (("gcc", "gcc"), ("clang", clang)):
        if not compiler:
            continue
        reference = work / f"ref-{identity}.o"
        if run([compiler, "-O0", "-w", "-c", str(source), "-o", str(reference)])[0] != 0:
            row["symbols"][identity] = "reference-error"
            continue
        reference_table = symbols(reference)
        if reference_table is None:
            row["symbols"][identity] = "nm-error"
            continue
        expected = multiversion_symbols(reference_table, program)
        for backend in ("llvm", "native"):
            mine = work / f"bcc-{identity}-{backend}.o"
            options = [f"--compiler-identity={identity}", "-c"]
            if backend == "native":
                options += ["--backend=native", "--native-object"]
            code, _, err = run([bcc, str(source), f"--target={TARGET}", *options, "-o",
                                str(mine)])
            key = f"{identity}-{backend}"
            if code != 0:
                row["symbols"][key] = "compile-error: " + last_line(err)
                continue
            table = symbols(mine)
            if table is None:
                row["symbols"][key] = "nm-error"
                continue
            got = multiversion_symbols(table, program)
            row["symbols"][key] = "agree" if got == expected else f"differ: {got} != {expected}"


def interlink(bcc, clang, work, program, row):
    """bcc's definitions with the reference compiler's caller, and the other
    way round, under each identity."""
    if all(function["static"] for function in program.functions):
        return
    library, caller = work / "library.c", work / "caller.c"
    library.write_text(program.library())
    caller.write_text(program.caller())
    for identity, compiler in (("gcc", "gcc"), ("clang", clang)):
        if not compiler:
            continue
        outputs = {}
        for name, (defining, calling) in {"bcc-defines": ("bcc", compiler),
                                          "bcc-calls": (compiler, "bcc"),
                                          "reference": (compiler, compiler)}.items():
            objects = []
            for unit, who in ((library, defining), (caller, calling)):
                obj = work / f"{identity}-{name}-{unit.stem}.o"
                if who == "bcc":
                    command = [bcc, str(unit), f"--target={TARGET}",
                               f"--compiler-identity={identity}", "-c", "-o", str(obj)]
                else:
                    command = [who, "-w", "-c", str(unit), "-o", str(obj)]
                code, _, err = run(command)
                if code != 0:
                    outputs[name] = "compile-error: " + last_line(err)
                    break
                objects.append(str(obj))
            else:
                # The defining unit first: GCC's caller's resolver names
                # versions only the defining unit's resolver replaces.
                executable = work / f"{identity}-{name}.exe"
                code, _, err = run([compiler, *objects, "-o", str(executable)])
                if code != 0:
                    outputs[name] = "link-error: " + last_line(err)
                    continue
                code, out, _ = run([str(executable)], timeout=30)
                outputs[name] = f"exit {code}\n{out}"
        reference = outputs.get("reference")
        for name in ("bcc-defines", "bcc-calls"):
            if name not in outputs:
                continue
            # Only a successful link and run agrees: the same failure on
            # both sides is a failure.
            if reference is None or not reference.startswith("exit 0\n"):
                status = "reference-error: " + (reference or "missing")[:200]
            elif outputs[name] == reference:
                status = "agree"
            else:
                status = outputs[name][:200]
            row["interlink"][f"{identity}-{name}"] = status


# Clang's `target` multiversioning (`--attribute target`).

# Clang 23's multiversioning priority of each feature
# (`X86TargetParser.def`; bcc's `target::cpu_model`), and the bit
# `__builtin_cpu_supports` tests.
FMV_FEATURES = {
    "mmx": (1, 1), "sse": (2, 3), "sse2": (3, 4), "sse3": (4, 5), "ssse3": (5, 6),
    "sse4a": (6, 11), "sse4.1": (7, 7), "sse4.2": (8, 8), "popcnt": (9, 2), "aes": (10, 18),
    "pclmul": (11, 19), "avx": (12, 9), "bmi": (13, 16), "fma4": (14, 12), "xop": (15, 13),
    "fma": (16, 14), "bmi2": (17, 17), "avx2": (18, 10), "avx512f": (19, 15),
    "avx512vl": (20, 20), "avx512bw": (21, 21), "avx512dq": (22, 22), "avx512cd": (23, 23),
    "avx512vbmi": (24, 26), "avx512ifma": (25, 27), "avx512vpopcntdq": (26, 30),
    "avx512vbmi2": (27, 31), "gfni": (28, 32), "vpclmulqdq": (29, 33),
    "avx512vnni": (30, 34), "avx512bitalg": (31, 35), "avx512bf16": (32, 36),
    "avx512vp2intersect": (33, 37),
}
# The features the generator gives versions.
VERSION_FEATURES = ["mmx", "sse", "sse2", "sse3", "ssse3", "sse4a", "sse4.1", "sse4.2",
                    "popcnt", "aes", "pclmul", "avx", "bmi", "fma4", "xop", "fma", "bmi2",
                    "avx2", "avx512f", "avx512vl", "avx512bw", "avx512dq", "avx512cd",
                    "avx512vbmi", "avx512vnni", "gfni", "vpclmulqdq"]
# Processors: the `__cpu_model` field `__builtin_cpu_is` compares (type at
# offset 4 or subtype at 8), its value, and the key feature whose priority
# Clang ranks the processor's version just above (measured from Clang 23).
PROCESSORS = {
    "atom": ("type", 1, "ssse3"), "core2": ("type", 2, "ssse3"),
    "corei7": ("type", 3, "sse4.2"), "goldmont": ("type", 12, "sse4.2"),
    "nehalem": ("subtype", 1, "sse4.2"), "westmere": ("subtype", 2, "pclmul"),
    "sandybridge": ("subtype", 3, "avx"), "haswell": ("subtype", 13, "avx2"),
    "skylake": ("subtype", 15, "avx2"), "skylake-avx512": ("subtype", 16, "avx512f"),
    "icelake-server": ("subtype", 19, "avx512vbmi2"), "znver2": ("subtype", 20, "avx2"),
    "cascadelake": ("subtype", 21, "avx512vnni"),
    "sapphirerapids": ("subtype", 24, None), "znver3": ("subtype", 26, "avx2"),
    "znver4": ("subtype", 29, "avx512vbmi2"),
}
TARGET_ORACLES = {"clang-O0": ["{clang}", "-O0"], "clang-O2": ["{clang}", "-O2"]}
TARGET_REFERENCE = "clang-O0"
TARGET_ARMS = {
    "A0": ["--llvm-opt=O0"],
    "A1": ["--opt=bcc"],
    "A2": ["--llvm-opt=O2"],
    "A0-instr": ["--llvm-opt=O0", "-finstrument-functions", "-DHOOKS"],
    "A1-hidden": ["--opt=bcc", "-fvisibility=hidden"],
    "A1-pic": ["--opt=bcc", "-fPIC"],
    "I0": ["--interpret"],
    "I1": ["--interpret", "--opt=bcc"],
    "B0": ["--backend=native"],
    "B1": ["--backend=native", "--opt=bcc"],
    "B0-obj": ["--backend=native", "--native-object"],
    "B1-obj": ["--backend=native", "--opt=bcc", "--native-object"],
    "B1-ssp": ["--backend=native", "--opt=bcc", "-fstack-protector-all"],
    "B1-pic": ["--backend=native", "--opt=bcc", "-fPIC"],
    "B1-instr": ["--backend=native", "--opt=bcc", "-finstrument-functions", "-DHOOKS"],
}
FAKE_MODEL = """\
#ifdef FAKE_MODEL
struct cpu_model { unsigned vendor, type, subtype, features[1]; };
struct cpu_model __cpu_model = {1, FAKE_TYPE, FAKE_SUBTYPE, {FAKE_F0}};
unsigned __cpu_features2[3] = {FAKE_F1, FAKE_F2, FAKE_F3};
void __cpu_indicator_init(void) {}
#endif
"""


def parse_version(text):
    """A version's processor and features, as Clang reads its text."""
    if text == "default":
        return None, []
    arch, features = None, []
    for part in text.split(","):
        if part.startswith("arch="):
            arch = part[len("arch="):]
        else:
            features.append(part)
    return arch, features


def version_priority(text):
    """Clang's priority of a version (`X86TargetInfo::getFMVPriority`): a
    feature's twice its own, a processor's twice its key feature's and one."""
    arch, features = parse_version(text)
    priority = 0
    if arch is not None:
        key = PROCESSORS[arch][2]
        priority = (FMV_FEATURES[key][0] if key else 0) * 2 + 1
    for feature in features:
        priority = max(priority, FMV_FEATURES[feature][0] * 2)
    return priority


def version_suffix(text):
    """Clang's symbol for a version, after the function's name: the
    processor, then the features by priority."""
    if text == "default":
        return ""
    arch, features = parse_version(text)
    parts = [f"arch_{arch}"] if arch else []
    parts += sorted(features, key=lambda feature: -FMV_FEATURES[feature][0])
    return "." + "_".join(parts)


def expected_version(texts, model):
    """The version Clang's resolver runs on a processor `model` (a dict
    with the processor's type, subtype and feature names), from texts in
    the order of their first declarations: the highest priority whose
    processor and features match, the earlier first, else the default."""
    ranked = sorted((text for text in texts if text != "default"),
                    key=lambda text: -version_priority(text))
    for text in ranked:
        arch, features = parse_version(text)
        if arch is not None:
            field, value, _ = PROCESSORS[arch]
            if model[field] != value:
                continue
        if all(feature in model["features"] for feature in features):
            return text
    return "default"


def model_macros(model):
    """The `-D` options that describe processor `model` to `FAKE_MODEL`."""
    words = [0, 0, 0, 0]
    for feature in model["features"]:
        bit = FMV_FEATURES[feature][1]
        words[bit // 32] |= 1 << (bit % 32)
    return [f"-DFAKE_TYPE={model['type']}", f"-DFAKE_SUBTYPE={model['subtype']}",
            *(f"-DFAKE_F{index}={word}u" for index, word in enumerate(words)),
            "-DFAKE_MODEL"]


# The names `/proc/cpuinfo` gives the AVX-512 features whose names differ.
CPUINFO_AVX512 = {"avx512vnni": "avx512_vnni", "avx512vbmi2": "avx512_vbmi2",
                  "avx512bitalg": "avx512_bitalg", "avx512vpopcntdq": "avx512_vpopcntdq",
                  "avx512bf16": "avx512_bf16", "avx512vp2intersect": "avx512_vp2intersect"}


def host_model(host, clang, work):
    """This host's processor as `__cpu_indicator_init` sees it: the features
    `/proc/cpuinfo` lists and the type and subtype a probe reads."""
    names = {**CPUINFO, **CPUINFO_AVX512}
    features = {feature for feature in FMV_FEATURES if names.get(feature, feature) in host}
    model = {"type": 0, "subtype": 0, "features": features}
    probe = work / "cpu_model.c"
    probe.write_text(
        "#include <stdio.h>\nextern struct { unsigned vendor, type, subtype, f[1]; } "
        "__cpu_model;\nvoid __cpu_indicator_init(void);\nint main(void) {\n"
        "    __cpu_indicator_init();\n"
        '    printf("%u %u\\n", __cpu_model.type, __cpu_model.subtype);\n    return 0;\n}\n')
    executable = work / "cpu_model.exe"
    if clang and run([clang, "-w", str(probe), "-o", str(executable)])[0] == 0:
        code, out, _ = run([str(executable)])
        if code == 0 and len(out.split()) == 2:
            model["type"], model["subtype"] = (int(word) for word in out.split())
    return model


class VersionProgram:
    """One generated program of Clang's `target` multiversioning."""

    def __init__(self, seed, host=None):
        """`host` names the features the processor this host runs has: a
        processor the program describes itself has no others, so that the
        version it selects runs here."""
        self.seed = seed
        rng = random.Random(seed)
        self.functions = []
        for number in range(rng.randint(1, 3)):
            texts = ["default"]
            seen = set()
            while len(texts) < rng.randint(2, 5):
                shape = rng.random()
                if shape < 0.45:
                    text = rng.choice(VERSION_FEATURES)
                elif shape < 0.7:
                    text = ",".join(rng.sample(VERSION_FEATURES, 2))
                elif shape < 0.9:
                    text = "arch=" + rng.choice(sorted(PROCESSORS))
                else:
                    text = ("arch=" + rng.choice(sorted(PROCESSORS)) + ","
                            + rng.choice(VERSION_FEATURES))
                arch, features = parse_version(text)
                key = (arch, tuple(sorted(features)))
                if key in seen or len(set(features)) != len(features):
                    continue
                seen.add(key)
                texts.append(text)
            rng.shuffle(texts)
            # bcc refuses a non-`static` inline multiversioned function by
            # name.
            storage = rng.choices(["", "static ", "static inline "], [0.65, 0.2, 0.15])[0]
            recursive = rng.random() < 0.4
            declared = rng.random() < 0.3
            # A version's call of the function needs the default declared
            # once the function is multiversioned.
            if recursive and not declared:
                texts.remove("default")
                texts.insert(0, "default")
            self.functions.append({
                "name": f"tv{number}",
                "versions": texts,
                "storage": storage,
                "static": storage.startswith("static"),
                "recursive": recursive,
                "kind": rng.choice(["int", "long", "double"]),
                "declared": declared,
                # Clang 23 makes the function's own symbol its indirect
                # function, without the default's body or a resolver, when a
                # plain declaration precedes a first `target("default")` and
                # two more versions: a miscompile bcc does not repeat.
                "plain": rng.random() < 0.2
                and (declared and texts[-1] != "default" or not declared and texts[0] != "default"),
                "constants": [rng.randint(1, 1000) for _ in texts],
            })
        model_rng = random.Random(seed * 7919 + 1)
        processor = model_rng.choice([None, *sorted(PROCESSORS)])
        model = {"type": 0, "subtype": 0,
                 "features": {feature for feature in FMV_FEATURES
                              if model_rng.random() < 0.5
                              and (host is None or feature in host)}}
        if processor is not None:
            field, value, _ = PROCESSORS[processor]
            model[field] = value
        self.model = model
        self.facts = {
            "seed": seed,
            "functions": [{key: function[key] for key in ("name", "versions", "storage")}
                          for function in self.functions],
            "model": {"type": model["type"], "subtype": model["subtype"],
                      "features": sorted(model["features"])},
        }

    def prototype(self, function, text):
        kind = function["kind"]
        storage = function["storage"]
        return (f'__attribute__((target("{text}")))\n'
                f"{storage}{kind} {function['name']}(int n, {kind} seed)")

    def version(self, function, index):
        text = function["versions"][index]
        kind, name = function["kind"], function["name"]
        constant = function["constants"][index]
        if function["recursive"]:
            body = (f"    if (n <= 0)\n        return ({kind})seed + {index};\n"
                    f"    return {name}(n - 1, seed * 3 + n) + ({kind})(n * {constant});\n")
        else:
            body = (f"    {kind} total = ({kind})seed;\n"
                    f"    for (int i = 0; i < n; i++)\n"
                    f"        total = total * 2 + ({kind})(i ^ {constant});\n"
                    f"    return total + {index};\n")
        # A C99 inline definition may not keep a modifiable static object.
        if function["storage"] == "inline ":
            count = f"    ran_{name} = {index} * 1000;\n"
        else:
            count = (f"    static int calls;\n    calls++;\n"
                     f"    ran_{name} = {index} * 1000 + (calls > 999 ? 999 : calls);\n")
        return f"{self.prototype(function, text)} {{\n{count}{body}}}\n"

    def definitions(self, function):
        parts = []
        if function["plain"]:
            parts.append(f"{function['storage']}{function['kind']} {function['name']}"
                         f"(int n, {function['kind']} seed);\n")
        if function["declared"]:
            for text in reversed(function["versions"]):
                parts.append(self.prototype(function, text) + ";\n")
        for index in range(len(function["versions"])):
            parts.append(self.version(function, index))
        return parts

    def source(self):
        parts = ["#include <stdio.h>\n", HOOKS, FAKE_MODEL]
        for function in self.functions:
            name, kind = function["name"], function["kind"]
            parts.append(f"int ran_{name};\n")
            parts.extend(self.definitions(function))
            parts.append(f"static {kind} (*const stored_{name})(int, {kind}) = {name};\n")
            parts.append(f"static {kind} call_{name}(int n) {{ return {name}(n, 3); }}\n")
        parts.append("int main(void) {\n")
        for function in self.functions:
            name, kind = function["name"], function["kind"]
            form = "%.1f" if kind == "double" else "%ld"
            cast = "(double)" if kind == "double" else "(long)"
            parts.append(f"    {kind} (*volatile taken_{name})(int, {kind}) = {name};\n")
            for call in (f"{name}(5, 2)", f"call_{name}(4)", f"stored_{name}(3, 1)",
                         f"taken_{name}(2, 7)"):
                parts.append(f'    printf("{name} {form} %d\\n", {cast}{call}, ran_{name});\n')
            parts.append(f'    printf("{name} same %d\\n", stored_{name} == taken_{name});\n')
        parts.append("    return 0;\n}\n")
        return "".join(parts)

    def ran(self, output):
        """The version each function ran last, by the `ran_` value its
        calls printed."""
        ran = {}
        for line in output.splitlines():
            words = line.split()
            if len(words) == 3 and words[1] != "same":
                function = next(f for f in self.functions if f["name"] == words[0])
                ran[words[0]] = function["versions"][int(words[2]) // 1000]
        return ran

    def expected(self, model):
        return {function["name"]: expected_version(self.first_order(function), model)
                for function in self.functions}

    def first_order(self, function):
        """The versions in the order of their first declarations."""
        if function["declared"]:
            return list(reversed(function["versions"]))
        return list(function["versions"])

    def caller(self):
        parts = []
        for function in self.functions:
            if function["static"] or function["storage"] == "inline ":
                continue
            for text in function["versions"]:
                parts.append(self.prototype(function, text) + ";\n")
        parts.append("double call_all(void) {\n    double total = 0;\n")
        for function in self.functions:
            if not function["static"] and function["storage"] != "inline ":
                parts.append(f"    total += (double){function['name']}(3, 2);\n")
        parts.append("    return total;\n}\n")
        return "".join(parts)

    def library(self):
        parts = ["#include <stdio.h>\ndouble call_all(void);\n", FAKE_MODEL]
        for function in self.functions:
            if not function["static"] and function["storage"] != "inline ":
                parts.append(f"int ran_{function['name']};\n")
                parts.extend(self.definitions(function))
        parts.append('int main(void) { printf("%.1f\\n", call_all()); return 0; }\n')
        return "".join(parts)

    def exported(self):
        return any(not function["static"] and function["storage"] != "inline "
                   for function in self.functions)


def elf_symbols(path, names):
    """The symbols of the multiversioned functions in an object: name, type,
    binding and visibility (`readelf -sW`). A local static object's number
    is left out: LLVM numbers a repeated name with one counter for the
    whole module (`ValueSymbolTable::LastUnique`) and bcc with one for each
    name, also outside multiversioning (`f.n.1`, then `g.m.2` or `g.m.1`)."""
    code, out, _ = run(["readelf", "-sW", str(path)])
    found = []
    if code != 0:
        # A tool that fails compares nothing: no table is no agreement.
        return None
    for line in out.splitlines():
        words = line.split()
        if len(words) == 8 and words[7].split(".")[0] in names:
            name = words[7]
            if words[3] == "OBJECT" and words[4] == "LOCAL":
                name = re.sub(r"\.[0-9]+$", "", name)
            found.append((name, words[3], words[4], words[5], words[6] == "UND"))
    return sorted(found)


def check_versions(bcc, clang, work, seed, host, arms=None):
    program = VersionProgram(seed, host["features"])
    work.mkdir(parents=True, exist_ok=True)
    source = work / "tv.c"
    source.write_text(program.source())
    row = dict(program.facts, oracles={}, arms={}, symbols={}, interlink={})
    models = {"host": ([], host), "fake": (model_macros(program.model), program.model)}
    references = {}
    for mode, (macros, model) in models.items():
        expected = program.expected(model)
        outputs = {}
        for name, command in TARGET_ORACLES.items():
            executable = work / f"{name}-{mode}.exe"
            code, _, err = run([clang, *command[1:], "-w", *macros, str(source), "-o",
                                str(executable)])
            if code != 0:
                row["oracles"][f"{name}-{mode}"] = "compile-error: " + last_line(err)
                continue
            code, out, _ = run([str(executable)], timeout=30)
            if code != 0:
                row["oracles"][f"{name}-{mode}"] = f"run-error: exit {code}"
                continue
            outputs[name] = out
            if program.ran(out) != expected:
                row["oracles"][f"{name}-{mode}"] = f"version: {program.ran(out)} != {expected}"
        reference = outputs.get(TARGET_REFERENCE)
        references[mode] = reference
        for name, output in outputs.items():
            row["oracles"].setdefault(f"{name}-{mode}",
                                      "agree" if output == reference else "disagree")
        for arm, options in TARGET_ARMS.items():
            if arms is not None and arm not in arms:
                continue
            interpreted = "--interpret" in options
            # The interpreter models a processor of its own: only one the
            # program describes is the host's for it.
            if interpreted and mode == "host":
                continue
            key = f"{arm}-{mode}"
            if interpreted:
                code, out, err = run([bcc, str(source), f"--target={TARGET}", *options,
                                      *macros])
                if code != 0:
                    row["arms"][key] = {"status": "error", "detail": last_line(err)}
                    continue
            else:
                executable = work / f"{key}.exe"
                code, _, err = run([bcc, str(source), f"--target={TARGET}", *options,
                                    *macros, "-o", str(executable)])
                if code != 0:
                    row["arms"][key] = {"status": "compile-error", "detail": last_line(err)}
                    continue
                code, out, _ = run([str(executable)], timeout=30)
                if code != 0:
                    row["arms"][key] = {"status": "run-error", "detail": f"exit {code}"}
                    continue
            if interpreted:
                # The interpreter gives code that takes an indirect
                # function's address an address of its own (a known
                # difference, `language-standards.md`), so the stored
                # pointer and the taken one differ there.
                out = "\n".join(line for line in out.splitlines()
                                if " same " not in line) + "\n"
                compared = "\n".join(line for line in (reference or "").splitlines()
                                     if " same " not in line) + "\n"
            else:
                compared = reference
            if reference is None:
                status = {"status": "no-reference"}
            elif out != compared:
                status = {"status": "wrong", "detail": out[:400]}
            elif program.ran(out) != expected:
                status = {"status": "version", "detail": json.dumps(program.ran(out))}
            else:
                status = {"status": "pass"}
            row["arms"][key] = status
    row["reference"] = references.get("fake")
    compare_version_symbols(bcc, clang, work, program, row)
    interlink_versions(bcc, clang, work, program, row)
    return row


def compare_version_symbols(bcc, clang, work, program, row):
    """bcc's object against Clang's, with and without `-fvisibility=hidden`."""
    source = work / "tv.c"
    names = {function["name"] for function in program.functions}
    for flags in ([], ["-fvisibility=hidden"]):
        suffix = "-hidden" if flags else ""
        reference = work / f"ref{suffix}.o"
        if run([clang, "-O0", "-w", "-c", *flags, str(source), "-o", str(reference)])[0] != 0:
            row["symbols"][f"clang{suffix}"] = "reference-error"
            continue
        expected = elf_symbols(reference, names)
        if expected is None:
            row["symbols"][f"clang{suffix}"] = "readelf-error"
            continue
        for backend in ("llvm", "native"):
            mine = work / f"bcc-{backend}{suffix}.o"
            options = ["-c", *flags]
            if backend == "native":
                options += ["--backend=native", "--native-object"]
            code, _, err = run([bcc, str(source), f"--target={TARGET}", *options, "-o",
                                str(mine)])
            key = f"{backend}{suffix}"
            if code != 0:
                row["symbols"][key] = "compile-error: " + last_line(err)
                continue
            got = elf_symbols(mine, names)
            if got is None:
                row["symbols"][key] = "readelf-error"
                continue
            row["symbols"][key] = "agree" if got == expected else f"differ: {got} != {expected}"


def interlink_versions(bcc, clang, work, program, row):
    """bcc's versions with Clang's caller, and the other way round, on the
    program's own processor."""
    if not program.exported():
        return
    library, caller = work / "library.c", work / "caller.c"
    library.write_text(program.library())
    caller.write_text(program.caller())
    macros = model_macros(program.model)
    outputs = {}
    for name, (defining, calling) in {"bcc-defines": ("bcc", clang),
                                      "bcc-calls": (clang, "bcc"),
                                      "reference": (clang, clang)}.items():
        objects = []
        for unit, who in ((library, defining), (caller, calling)):
            obj = work / f"{name}-{unit.stem}.o"
            if who == "bcc":
                command = [bcc, str(unit), f"--target={TARGET}", *macros, "-c", "-o", str(obj)]
            else:
                command = [who, "-w", *macros, "-c", str(unit), "-o", str(obj)]
            code, _, err = run(command)
            if code != 0:
                outputs[name] = "compile-error: " + last_line(err)
                break
            objects.append(str(obj))
        else:
            executable = work / f"{name}.exe"
            code, _, err = run([clang, *objects, "-o", str(executable)])
            if code != 0:
                outputs[name] = "link-error: " + last_line(err)
                continue
            code, out, _ = run([str(executable)], timeout=30)
            outputs[name] = f"exit {code}\n{out}"
    reference = outputs.get("reference")
    for name in ("bcc-defines", "bcc-calls"):
        if name not in outputs:
            continue
        if reference is None or not reference.startswith("exit 0\n"):
            status = "reference-error: " + (reference or "missing")[:200]
        elif outputs[name] == reference:
            status = "agree"
        else:
            status = outputs[name][:200]
        row["interlink"][name] = status


def cache_key(bcc, clang, arms):
    """What a kept row was made with: the compilers, by path, size and
    time, and the arms; a row made otherwise is made again."""
    def stamp(path):
        try:
            status = Path(path).stat()
        except OSError:
            return [str(path)]
        return [str(path), status.st_size, status.st_mtime_ns]
    return [stamp(bcc), stamp(clang) if clang else None, sorted(arms) if arms else None]


def one(bcc, clang, directory, seed, host, arms=None, attribute="target_clones"):
    work = directory / f"seed-{seed}"
    done = work / "row.json"
    key = cache_key(bcc, clang, arms) + [attribute]
    if done.exists():
        row = json.loads(done.read_text())
        if row.get("key") == key:
            return row
    if attribute == "target":
        row = check_versions(bcc, clang, work, seed, host, arms)
    else:
        row = check(bcc, clang, work, seed, host, arms)
    row["key"] = key
    done.write_text(json.dumps(row) + "\n")
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bcc", required=True)
    parser.add_argument("--clang", help="the pinned Clang, the reference for Clang's names")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--count", type=int, default=100)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--arms", help="comma-separated arms to run (default: all of "
                        + ",".join(ARMS) + ", or with --attribute target of "
                        + ",".join(TARGET_ARMS) + ")")
    parser.add_argument("--attribute", choices=["target_clones", "target"],
                        default="target_clones",
                        help="GNU target_clones, or Clang's target multiversioning")
    args = parser.parse_args()
    known = TARGET_ARMS if args.attribute == "target" else ARMS
    if args.attribute == "target" and not args.clang:
        parser.error("--attribute target needs --clang, the reference")
    arms = None
    if args.arms:
        arms = args.arms.split(",")
        unknown = [arm for arm in arms if arm not in known]
        if unknown:
            parser.error(f"unknown arms: {unknown}")
    host = host_features()
    args.output.mkdir(parents=True, exist_ok=True)
    if args.attribute == "target":
        host = host_model(host, args.clang, args.output)
    seeds = range(args.seed, args.seed + args.count)
    with ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(
            lambda seed: one(args.bcc, args.clang, args.output, seed, host, arms,
                             args.attribute), seeds))
    with open(args.output / "results.jsonl", "w") as out:
        for row in rows:
            out.write(json.dumps(row) + "\n")
    counts = Counter()
    for row in rows:
        for group in ("arms",):
            for arm, entry in row[group].items():
                counts[f"{arm} {entry['status']}"] += 1
        for group in ("oracles", "symbols", "interlink"):
            for name, status in row[group].items():
                counts[f"{group}:{name} {status.split(':')[0]}"] += 1
    summary = {"programs": len(rows), "counts": dict(sorted(counts.items()))}
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))
    wrong = [row["seed"] for row in rows
             if row["reference"] is None
             or any(entry["status"] != "pass" for entry in row["arms"].values())
             or any(status != "agree" for group in ("oracles", "symbols", "interlink")
                    for status in row[group].values())]
    if wrong:
        print("programs with a disagreement or an error:", wrong[:50])
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
