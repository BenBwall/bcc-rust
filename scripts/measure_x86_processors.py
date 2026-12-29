"""Measure what `-march=`, `-mtune=` and wasm32's `-mcpu=` do in GCC 14.2 and Clang 23.

Writes, per compiler, the table src/target/x86_features/processors/{clang,gcc}.rs
that src/target/x86_features.rs reads for the processor options, and the
fixture tests/fixtures/x86_processors/{clang,gcc}.list that
tests/integration/x86_processors.rs compares bcc's predefined macros with.
Nothing is copied from either compiler's sources; each fact is what the
compiler does with a probe:

- A name is accepted after `-march=` or `-mtune=` when the compiler
  preprocesses an empty file with it; a refused one's diagnostic and the
  note that lists the valid names are recorded as the compiler words them.
- A processor's macros are those of `-E -dM` named like `__haswell`,
  `__haswell__` and `__tune_haswell__` (lowercase after the underscores)
  that some processor option changes. Clang's `-march=` defines them all
  and its `-mtune=` none; GCC's `-march=NAME` defines its own and those of
  `-mtune=NAME`, which a later `-mtune=` replaces, so the table keeps
  them apart.
- The features of `table.rs` whose `-mno-` option each compiler takes,
  which bcc's command line and every driver accept alike (`DISABLES`).
- A processor's features are those of `table.rs`, measured by
  scripts/measure_x86_target_attribute.py; the fixture records the
  reference's feature macros for each processor, so the integration test
  checks the two agree.
- wasm32's `-mcpu=` names and the `__wasm_*__` macros each defines, from
  Clang alone (GCC has no WebAssembly target).
- What `-mno-FEATURE` takes away from each processor's `-march=`, for every
  feature whose `-mno-` option the compiler takes, in both orders: the fixture
  tests/fixtures/x86_processors/{clang,gcc}-without.list, which the unit
  tests of src/target/x86_features.rs compare the feature model with.
- That each `option` gap of tests/fixtures/x86_processors/macro-gaps.list is
  a macro its compiler defines with the gap's options:
  tests/fixtures/x86_processors/{clang,gcc}-options.list, which the unit
  tests require every such gap to be in.
- Clang 23's `target` attribute over a processor, for every feature its
  `target` takes: what LLVM's subtarget ends with for Clang's function with
  `arch=NAME` and with `arch=NAME,no-FEATURE`, and under `-march=NAME`
  without `target` and with `no-FEATURE`, in
  `tests/fixtures/x86_processors/clang-attribute.list`, the reference set
  the unit tests hold the features bcc gives LLVM to.
- Clang's order of a processor's features when it refuses to inline an
  `always_inline` function with `target("arch=NAME")` into one without them
  (it names the first the caller lacks), found by giving the caller each
  named feature in turn.
- clang-cl's `/arch:` values for x86-64: the processor macros and features
  each selects, measured like a processor's, and the warning for the rest.
- LLVM's own implications between features and the features each processor
  name brings, as LLVM's subtarget (`MCSubtargetInfo`) ends with them for a
  processor and a feature string, read by scripts/x86_llvm_subtarget.cpp
  built against the pinned Clang's LLVM:
  `src/target/x86_features/processors/llvm.rs`, which bcc closes the feature
  list it hands LLVM under, so LLVM never turns on a feature the identity's
  compiler has off (`vaes` brings `avx2` in LLVM, not in GCC).
- GCC 14's `#pragma GCC target` over a processor: for each processor and each
  feature GCC's `target` takes, over every feature macro, the macros
  `#pragma GCC target("no-FEATURE")` takes away under `-march=`, and those
  `#pragma GCC target("arch=NAME,no-FEATURE")` alone (the `target`
  attribute's reading) takes away from `arch=NAME`, in
  `tests/fixtures/x86_processors/gcc-pragma.list`.

Pass `--cc1` the `cc1` of GCC 14.2 for x86_64-linux-gnu (as
scripts/update_gcc_target_macros.py does) and `--clang` the pinned Clang.
`--check` compares instead of writing; `--only clang` measures and checks
Clang's half alone, as CI does with the pinned Clang.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLES = ROOT / "src/target/x86_features/processors"
FIXTURES = ROOT / "tests/fixtures/x86_processors"
TRIPLE = "x86_64-unknown-linux-gnu"
WASM = "wasm32-unknown-unknown"
CPU_MACRO = re.compile(r"^__[a-z][a-z0-9_]*$")
# Macros every target definition has whatever the processor; a processor
# macro is any other lowercase one that some processor option changes.
EXTRA_FEATURE_MACROS = ["__EVEX256__", "__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16", "__FP_FAST_FMA",
                        "__FP_FAST_FMAF", "__FP_FAST_FMAF32", "__FP_FAST_FMAF32x", "__FP_FAST_FMAF64"]


def macros(text):
    return dict(re.findall(r"^#define (\S+) ?(.*)$", text, re.M))


class Compiler:
    def __init__(self, name, run):
        self.name, self.run = name, run

    def probe(self, options, text=""):
        """(status, macros, the first error or else warning, the first note) of
        `-E -dM` with `options` on `text`."""
        out = self.run(options, text)
        error = re.search(r"error: (.*)", out.stderr) or re.search(r"warning: (.*)", out.stderr)
        note = re.search(r"note: (.*)", out.stderr)
        return out.returncode, macros(out.stdout), error and error[1], note and note[1]


def clang_cl_compiler(clang):
    def run(options, text=""):
        return subprocess.run([clang, "--driver-mode=cl", "--target=x86_64-pc-windows-msvc", *options,
                               "/E", "/clang:-dM", "/TC", "-"],
                              input=text, capture_output=True, text=True)
    return Compiler("clang-cl", run)


def clang_compiler(clang, triple=TRIPLE):
    def run(options, text=""):
        return subprocess.run([clang, "--target=" + triple, "-E", "-dM", "-x", "c", "-", *options],
                              input=text, capture_output=True, text=True)
    return Compiler("clang", run)


def gcc_compiler(cc1):
    def run(options, text=""):
        return subprocess.run([cc1, "-quiet", "-E", "-dM", *options, "-", "-o", "-"],
                              input=text, capture_output=True, text=True)
    return Compiler("gcc", run)


def ascii_quotes(text):
    return text.replace("‘", "'").replace("’", "'")


def implemented_macros():
    """The macros of the features bcc implements: its COMMAND_LINE list
    mapped through table.rs's FEATURES, and the ones features bring."""
    source = (ROOT / "src/target/x86_features.rs").read_text()
    body = re.search(r"const COMMAND_LINE: \[u128; \d+\] = \[(.*?)\];", source, re.S)[1]
    constants = re.findall(r"\b([A-Z][A-Z0-9_]*)\b", body)
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    bits = dict(re.findall(r"pub\(super\) const (\w+): u128 = 1 << (\d+);", table))
    features = re.findall(r'Feature \{ name: "[^"]+", llvm: [^,]+, macro_name: "([^"]+)"', table)
    return sorted({features[int(bits[c])] for c in constants} | set(EXTRA_FEATURE_MACROS))


def all_feature_macros():
    """Every feature's macro, as table.rs names it and as GCC spells the
    ones it names otherwise (`__USER_MSR__`)."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    return (set(re.findall(r'macro_name: "([^"]+)"', table)) | set(EXTRA_FEATURE_MACROS)
            | {"__USER_MSR__"})


def feature_constants():
    """Each feature macro's constant in table.rs (`__AVX2__` -> `AVX2`)."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    by_bit = {int(bit): name for name, bit in re.findall(r"pub\(super\) const (\w+): u128 = 1 << (\d+);", table)}
    macros_ = re.findall(r'Feature \{ name: "[^"]+", llvm: [^,]+, macro_name: "([^"]+)"', table)
    return {macro: by_bit[bit] for bit, macro in enumerate(macros_)}


def table_arch(compiler):
    """The processors table.rs gives features for after `arch=`, for `compiler`."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    column = 0 if compiler == "gcc" else 1
    return {name for name, gcc, clang in re.findall(
        r'Processor \{ name: "([^"]+)", llvm: [^,]+, llvm_tune: [^,]+, arch: \[(\w+), (\w+)\]', table)
        if (gcc, clang)[column] == "true"}


def processor_names():
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    return re.findall(r'Processor \{ name: "([^"]+)"', table)


def measure(compiler, names):
    """Per name: (march, mtune), each ("ok", macros) or ("refused", error, note)."""
    base = compiler.probe([])[1]
    results = {}
    for name in names:
        row = []
        for option in ("march", "mtune"):
            status, found, error, note = compiler.probe(["-%s=%s" % (option, name)])
            if status == 0:
                row.append(("ok", found, ascii_quotes(error or "")))
            else:
                row.append(("refused", ascii_quotes(error or ""), ascii_quotes(note or "")))
        results[name] = row
    accepted = [r[1] for row in results.values() for r in row if r[0] == "ok"] + [base]
    lowercase = [{k for k in found if CPU_MACRO.match(k)} for found in accepted]
    always = set.intersection(*lowercase)
    cpu = lambda found: sorted(k for k in found if CPU_MACRO.match(k) and k not in always)
    return base, results, always, cpu


def llvm_names():
    """Each feature's LLVM name in table.rs, for Clang's words."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    return set(re.findall(r'llvm: Some\("([^"]+)"\)', table))


def inline_order(clang, arch):
    """The features of `target("arch=ARCH")` in the order Clang names them when
    it refuses to inline an `always_inline` function with that attribute into
    a function that lacks them: the first the caller lacks. Each feature it
    names is given to the caller in turn; what a named one brings along is
    never named, and a caller with it has those too."""
    have, seen = [], []
    known = llvm_names()
    while True:
        attribute = '__attribute__((target("%s")))' % ",".join(have) if have else ""
        source = ('static inline __attribute__((always_inline, target("arch=%s"))) int h(int x) '
                  '{ return x; }\n%s int f(int x) { return h(x); }\n' % (arch, attribute))
        out = subprocess.run([clang, "--target=" + TRIPLE, "-S", "-emit-llvm", "-o", os.devnull,
                              "-x", "c", "-"], input=source, capture_output=True, text=True)
        found = re.search(r"requires target feature '([^']+)'", out.stderr)
        if not found:
            assert out.returncode == 0, (arch, out.stderr)
            return [name for name in seen if name in known]
        assert found[1] not in seen, (arch, found[1])
        seen.append(found[1])
        have.append(found[1])


def feature_names():
    """Every feature of table.rs, by the name of its `-m` option."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    return re.findall(r'Feature \{ name: "([^"]+)"', table)


def without(compiler, names, version):
    """The fixture of what `-mno-FEATURE` takes from each processor's
    `-march=`: per processor and feature, the macros of `scope` that the
    reference no longer defines, where there are any; the same in either
    order, which this checks."""
    scope = all_feature_macros()
    probe = lambda options: compiler.probe(options)
    # Every `-mno-` option the compiler takes, but GCC's `-mno-evex512`,
    # which bcc refuses (it has no AVX-512 without 512-bit vectors).
    features = [feature for feature in feature_names()
                if feature != "evex512" and probe(["-mno-" + feature])[0] == 0]
    jobs = [(name, None) for name in names] + [(name, feature) for name in names for feature in features]

    def run(job):
        name, feature = job
        if feature is None:
            return job, [probe(["-march=" + name])]
        return job, [probe(["-march=" + name, "-mno-" + feature]), probe(["-mno-" + feature, "-march=" + name])]
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = dict(pool.map(run, jobs))
    lines = [
        "# Generated by scripts/measure_x86_processors.py from %s; do not edit." % version,
        "# For each processor `-march=` takes and each feature whose `-mno-` option the",
        "# compiler takes, the macros of `scope` (every feature macro) that",
        "# `-mno-FEATURE` takes away, in either order, where it takes any.",
        "scope " + " ".join(sorted(scope)),
        "features " + " ".join(features),
    ]
    for name in names:
        base = results[(name, None)][0]
        if base[0] != 0:
            continue
        lines.append("march " + name)
        kept = {k for k in base[1] if k in scope}
        for feature in features:
            after, before = results[(name, feature)]
            assert after[0] == 0 and before[0] == 0, (name, feature)
            removed = sorted(kept - {k for k in after[1] if k in scope})
            assert {k for k in after[1] if k in scope} == {k for k in before[1] if k in scope}, (name, feature)
            if removed:
                lines.append(" ".join(["-", feature, *removed]))
    return "\n".join(lines) + "\n"


def option_gaps(identity, compiler, version):
    """The fixture of the option gaps of macro-gaps.list for `identity`:
    each macro the compiler defines with the gap's options, and the
    options. A gap whose options the compiler refuses, or that leave the
    macro undefined, stops the measurement."""
    lines = [
        "# Generated by scripts/measure_x86_processors.py from %s; do not edit." % version,
        "# Each `option` gap of macro-gaps.list for this compiler: the macro, which it",
        "# defines with the options that follow.",
    ]
    for line in (FIXTURES / "macro-gaps.list").read_text().splitlines():
        if not line.startswith("option "):
            continue
        name, gap_identity, *options = line[len("option "):].split(": ", 1)[0].split(" ")
        if gap_identity != identity:
            continue
        status, found, error, _ = compiler.probe(options)
        assert status == 0 and name in found, (identity, line, error)
        lines.append(" ".join([name, *options]))
    return "\n".join(lines) + "\n"


def msvc_arch(clang_cl, cpu, constants):
    """clang-cl's `/arch:` values for x86-64: (rows, the valid list its warning
    names). A row is (value, processor macros, features, cx16, found)."""
    base = clang_cl.probe([])[1]
    rows, valid = [], None
    for value in ["IA32", "SSE", "SSE2", "SSE4.2", "AVX", "AVX2", "AVX512", "AVX512F", "AVX10.1",
                  "AVX10.1/256", "AVX10.1/512", "AVX10.2", "AVX10.2/512", "bcc-unknown"]:
        status, found, error, note = clang_cl.probe(["/arch:" + value])
        assert status == 0, (value, error)
        if error and "ignoring invalid /arch: argument" in error:
            valid = re.search(r"expected one of (.*?) \[", error)[1]
            continue
        own = sorted(k for k in found if CPU_MACRO.match(k) and k not in base)
        features = sorted(constants[k] for k in found if k in constants)
        rows.append((value, own, features, "__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16" in found, found))
    return rows, valid


class Subtarget:
    """LLVM's own x86 subtarget, from scripts/x86_llvm_subtarget.cpp built
    against the LLVM of `clang`'s installation (its `llvm-config`): the
    features `MCSubtargetInfo` ends with for a processor and a feature
    string, after LLVM's implications."""

    def __init__(self, clang):
        bin_dir = Path(clang).resolve().parent
        config = bin_dir / "llvm-config"
        flags = lambda *args: subprocess.run([str(config), *args], capture_output=True, text=True,
                                             check=True).stdout.split()
        self.dir = scratch("bcc-llvm-subtarget-")
        self.program = self.dir / "subtarget"
        subprocess.run([str(bin_dir / "clang"), "-x", "c++", "-std=c++17", *flags("--cxxflags"),
                        str(ROOT / "scripts/x86_llvm_subtarget.cpp"), "-o", str(self.program),
                        *flags("--ldflags", "--link-static", "--libs", "x86info", "x86desc", "mc",
                               "support", "targetparser", "--system-libs"),
                        "-lstdc++", "-fuse-ld=lld"], check=True)

    def features(self, queries):
        """For each (cpu, [+feature, -feature, ...]): the features on."""
        text = "".join("%s\t%s\n" % (cpu, ",".join(items)) for cpu, items in queries)
        out = subprocess.run([str(self.program)], input=text, capture_output=True, text=True, check=True)
        return [set(line.split()) for line in out.stdout.splitlines()]


def llvm_table(clang, version):
    """`processors/llvm.rs`: each `table.rs` feature's closure under LLVM's
    implications, by bit, and the features each processor name LLVM gets
    brings, both beyond the baseline `x86-64` (`cmov`, `cx8`, `fxsr`, `mmx`,
    `sse`, `sse2`, `x87`), as LLVM's subtarget has them: what `+name` turns
    on in `MCSubtargetInfo` is what it implies (`avx10.1-512` the AVX-512
    family), with none of Clang's front-end defaults (`popcnt` with
    `sse4.2`)."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    features = re.findall(r'Feature \{ name: "[^"]+", llvm: (?:Some\("([^"]+)"\)|None)', table)
    bits = {name: bit for bit, name in enumerate(features) if name}
    subtarget = Subtarget(clang)
    base = subtarget.features([("x86-64", [])])[0]

    def mask(names):
        # Tuning features and LLVM's own (`64bit`, `cmov`) are not table
        # features.
        return sum(1 << bits[name] for name in names - base if name in bits)
    closures = [mask(found) if name else 0 for name, found in zip(features, subtarget.features(
        [("x86-64", ["+" + name] if name else []) for name in features]))]
    cpus = sorted({"x86-64", "x86-64-v2", "x86-64-v3", "x86-64-v4"}
                  | set(re.findall(r'Processor \{ name: "[^"]+", llvm: Some\("([^"]+)"\)', table)))
    cpu_masks = [mask(found) for found in subtarget.features([(cpu, []) for cpu in cpus])]
    lines = [
        "//! Generated by `scripts/measure_x86_processors.py` from LLVM's subtarget",
        "//! (`scripts/x86_llvm_subtarget.cpp`) of %s; do not edit." % version,
        "//!",
        "//! LLVM's implications between x86 features and the features each",
        "//! processor name brings, as its `MCSubtargetInfo` ends with them, by",
        "//! `table.rs` bit (`FEATURES`), beyond the baseline `x86-64`.",
        "",
        "/// Each feature's closure under LLVM's implications, itself included,",
        "/// without Clang's defaults (`popcnt` with `sse4.2`); 0 for one LLVM",
        "/// does not know.",
        "#[rustfmt::skip]",
        "pub(in crate::target::x86_features) static IMPLIES: [u128; %d] = [" % len(features),
    ]
    def hexadecimal(value):
        digits = "%032x" % value
        return "0x" + "_".join(digits[at:at + 4] for at in range(0, 32, 4))
    lines += ["    %s," % hexadecimal(closure) for closure in closures]
    lines += [
        "];",
        "",
        "/// The features each processor name LLVM gets brings, by name, sorted.",
        "#[rustfmt::skip]",
        "pub(in crate::target::x86_features) static CPUS: [(&str, u128); %d] = [" % len(cpus),
    ]
    lines += ['    ("%s", %s),' % (cpu, hexadecimal(value)) for cpu, value in zip(cpus, cpu_masks)]
    lines.append("];")
    return "\n".join(lines) + "\n"


def gcc_target_specs(cc1):
    """Every way GCC 14's `target` names something besides a processor, as
    the pragma measures it: `no-NAME` for each name its own `-m` options give
    (`--help=target`) that a `target` takes, `sse4`, `abm` and `3dnow` among
    them, and for each that takes a value (`fpmath=`, `prefer-vector-width=`)
    every value GCC lists for it. `arch=` and `tune=` are the processors'."""
    text = subprocess.run([cc1, "--help=target", "-quiet"], input="", capture_output=True, text=True).stdout
    stems = sorted(set(re.findall(r"^  -m(?:no-)?([a-z0-9][a-z0-9._-]*=?)", text, re.M)) - {"arch=", "tune="})
    values = {}
    for option, block in re.findall(r"-m([a-z0-9-]+=)[^\n]*:\n((?:    \S.*\n)+)", text):
        values.setdefault(option, block.split())
    source = scratch("bcc-gcc-target-") / "names.c"

    def taken(specs):
        source.write_text("".join(
            '__attribute__((target("%s"))) void f%d(void) {}\n' % (spec, index)
            for index, spec in enumerate(specs)))
        out = subprocess.run([cc1, "-quiet", "-fdiagnostics-plain-output", str(source), "-o", "/dev/null"],
                             capture_output=True, text=True)
        bad = {int(line) - 1 for line in re.findall(r"names\.c:(\d+):\d+: error:", out.stderr)}
        return [spec for index, spec in enumerate(specs) if index not in bad]
    plain = taken([stem for stem in stems if not stem.endswith("=")])
    valued = taken([stem + value for stem in stems if stem.endswith("=") for value in values.get(stem, [])
                   # A comma ends a `target` part: `387,sse` is `387+sse`.
                   if "," not in value])
    return plain, valued


def gcc_pragma(compiler, cc1, names, version):
    """GCC 14's `#pragma GCC target` over a processor, for every name GCC's
    `target` takes (`gcc_target_specs`) and every feature macro: per
    processor and spec (`no-NAME`, or a value form as written), the macros of
    `scope` the pragma takes away and adds under `-march=NAME`, and those
    `arch=NAME,SPEC` alone takes away and adds against `arch=NAME` alone (the
    `target` attribute's reading)."""
    # GCC sets `__FP_FAST_FMA*` and `__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16` once,
    # from the command line; a pragma changes neither.
    scope = {name for name in all_feature_macros()
             if not name.startswith(("__FP_FAST_FMA", "__GCC_HAVE_SYNC"))}
    plain, valued = gcc_target_specs(cc1)
    specs = ["no-" + name for name in plain] + valued
    jobs = []
    for name in names:
        jobs.append((name, None, "base"))
        jobs.append((name, None, "arch"))
        for spec in specs:
            jobs.append((name, spec, "pragma"))
            jobs.append((name, spec, "arch"))

    # The pragma changes the macros in the compiler proper, not under `-E`:
    # each macro of `scope` is probed with `#warning`.
    probes = "".join("#ifdef %s\n#warning HAVE %s\n#endif\n" % (name, name) for name in sorted(scope))

    def defined(options, pragma):
        out = subprocess.run([cc1, "-quiet", "-fsyntax-only", "-fdiagnostics-plain-output", *options, "-",
                              "-o", "/dev/null"], input=pragma + probes, capture_output=True, text=True)
        status = 1 if re.search(r"error:", out.stderr) else 0
        return status, set(re.findall(r"warning: #warning HAVE (\S+)", out.stderr))

    def run(job):
        name, spec, form = job
        if form == "base":
            return job, defined(["-march=" + name], "")
        if form == "pragma":
            return job, defined(["-march=" + name], '#pragma GCC target("%s")\n' % spec)
        after = "," + spec if spec else ""
        return job, defined([], '#pragma GCC target("arch=%s%s")\n' % (name, after))
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = dict(pool.map(run, jobs))

    def change(before, after):
        return [*("-" + macro for macro in sorted(before - after)), *("+" + macro for macro in sorted(after - before))]
    lines = [
        "# Generated by scripts/measure_x86_processors.py from %s; do not edit." % version,
        "# For each processor `-march=` takes and each spec of every name GCC's `target`",
        "# takes (`no-NAME`, or a value form as written): `pragma SPEC` lists the macros",
        "# of `scope` that `#pragma GCC target(\"SPEC\")` takes away (`-`) and adds (`+`)",
        "# under `-march=NAME`, and `arch SPEC` those `#pragma GCC target(\"arch=NAME,SPEC\")`",
        "# alone takes away and adds against `arch=NAME` alone, where it changes any;",
        "# `refused` where GCC refuses the pragma. `base` and `arch-base` list what",
        "# `-march=NAME` and `arch=NAME` alone define; `arch-refused` marks a processor",
        "# `arch=` refuses.",
        "scope " + " ".join(sorted(scope)),
        "specs " + " ".join(specs),
    ]
    for name in names:
        status, base = results[(name, None, "base")]
        if status != 0:
            continue
        lines.append("march " + name)
        kept = base & scope
        lines.append(" ".join(["base", *sorted(kept)]))
        for spec in specs:
            status, found = results[(name, spec, "pragma")]
            if status != 0:
                lines.append(" ".join(["pragma", spec, "refused"]))
            elif change(kept, found & scope):
                lines.append(" ".join(["pragma", spec, *change(kept, found & scope)]))
        status, alone = results[(name, None, "arch")]
        if status != 0:
            lines.append("arch-refused")
            continue
        alone &= scope
        lines.append(" ".join(["arch-base", *sorted(alone)]))
        for spec in specs:
            status, found = results[(name, spec, "arch")]
            if status != 0:
                lines.append(" ".join(["arch", spec, "refused"]))
            elif change(alone, found & scope):
                lines.append(" ".join(["arch", spec, *change(alone, found & scope)]))
    return "\n".join(lines) + "\n"


def clang_attribute(clang, names, version):
    """Clang 23's `target` attribute over a processor, for every feature its
    `target` takes: per processor `arch=` takes, the features LLVM's subtarget
    ends with for Clang's own function (its `target-cpu` and
    `target-features`) with `target("arch=NAME")`, and those
    `target("arch=NAME,no-FEATURE")` takes away from it; then the same under
    `-march=NAME` for a function without `target` and one with
    `target("no-FEATURE")`. Only `table.rs` features count."""
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    rows = re.findall(r'Feature \{ name: "([^"]+)", llvm: (?:Some\("([^"]+)"\)|None), macro_name: "[^"]+", '
                      r'gcc: \w+, clang: (\w+)', table)
    features = [name for name, _, clang_takes in rows if clang_takes == "true"]
    known = {llvm for _, llvm, _ in rows if llvm}
    processors = [name for name in names if name in table_arch("clang")]
    subtarget = Subtarget(clang)
    work = scratch("bcc-clang-attribute-")

    def functions(name, options, parts):
        source = work / ("%s-%d.c" % (name, len(options)))
        source.write_text("".join(
            ('__attribute__((target("%s"))) ' % part if part else "") + "void f%d(void) {}\n" % index
            for index, part in enumerate(parts)))
        out = subprocess.run([clang, "--target=" + TRIPLE, *options, "-S", "-emit-llvm", "-O0",
                              str(source), "-o", "-"], capture_output=True, text=True)
        assert out.returncode == 0 and "warning" not in out.stderr, (name, out.stderr)
        groups = dict(re.findall(r"^attributes #(\d+) = \{ (.*) \}$", out.stdout, re.M))
        found = {}
        for m in re.finditer(r"^define dso_local void @f(\d+)\(\) #(\d+)", out.stdout, re.M):
            text = groups[m[2]]
            get = lambda key: (re.search(r'"%s"="([^"]*)"' % key, text) or [None, ""])[1]
            found[int(m[1])] = (get("target-cpu"), [item for item in get("target-features").split(",") if item])
        return [found[index] for index in range(len(parts))]

    def run(name):
        arch = functions(name, [], ["arch=" + name] + ["arch=%s,no-%s" % (name, f) for f in features])
        under = functions(name, ["-march=" + name], [""] + ["no-" + f for f in features])
        sets = subtarget.features(arch + under)
        return name, [found & known for found in sets]
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = dict(pool.map(run, processors))
    lines = [
        "# Generated by scripts/measure_x86_processors.py from %s and its LLVM's" % version,
        "# subtarget; do not edit.",
        "# For each processor Clang's `arch=` takes and each feature its `target` takes:",
        "# `base` lists the features LLVM ends with for Clang's `target(\"arch=NAME\")`",
        "# function and `arch FEATURE` those `arch=NAME,no-FEATURE` takes away from it;",
        "# `march-base` and `march FEATURE` the same under `-march=NAME`, for a function",
        "# without `target` and one with `target(\"no-FEATURE\")`. Where nothing is",
        "# taken there is no line.",
        "features " + " ".join(features),
    ]
    count = len(features) + 1
    for name in processors:
        sets = results[name]
        arch, under = sets[:count], sets[count:]
        lines.append("cpu " + name)
        lines.append(" ".join(["base", *sorted(arch[0])]))
        for feature, found in zip(features, arch[1:]):
            assert not found - arch[0], (name, feature, found - arch[0])
            if arch[0] - found:
                lines.append(" ".join(["arch", feature, *sorted(arch[0] - found)]))
        lines.append(" ".join(["march-base", *sorted(under[0])]))
        for feature, found in zip(features, under[1:]):
            assert not found - under[0], (name, feature, found - under[0])
            if under[0] - found:
                lines.append(" ".join(["march", feature, *sorted(under[0] - found)]))
    return "\n".join(lines) + "\n"


def kind_of(error):
    if "can be used only for" in error:
        return "TuneOnly"
    if "does not support x86-64" in error:
        return "NotX86_64"
    return "Unknown"


def note_list(results, option, compiler):
    """The valid names the compiler's note lists for a refused option."""
    for row in results.values():
        r = row[0 if option == "march" else 1]
        if r[0] == "refused" and r[2]:
            m = re.search(r"are: (.*)$", r[2])
            if m:
                return m[1]
    raise SystemExit("no note lists the valid %s names of %s" % (option, compiler))


def rust_list(items):
    return "&[" + ", ".join('"%s"' % item for item in items) + "]"


def table(compiler, version, names, wasm=None, clang=None, clang_cl=None):
    base, results, always, cpu = measure(compiler, names)
    constants = feature_constants()
    arch_rows, arch_valid = msvc_arch(clang_cl, cpu, constants) if clang_cl else ([], None)
    inline_arch = table_arch(compiler.name) if clang else set()
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        orders = dict(zip(sorted(inline_arch), pool.map(lambda name: inline_order(clang, name),
                                                       sorted(inline_arch))))
    gcc = compiler.name == "gcc"
    lines = [
        "//! Generated by `scripts/measure_x86_processors.py` from probes of",
        "//! %s; do not edit." % version,
        "//!",
        "//! What `-march=` and `-mtune=` take under %s's rules: per processor, the"
        % ("GCC" if gcc else "Clang"),
        "//! macros each defines (`__haswell__`, `__tune_haswell__`), or how the",
        "//! compiler refuses it, and the note that lists the valid names.",
        "//! GCC manual, \"x86 Options\"; Clang Command Line Reference, \"X86\".",
        "",
        "IMPORT_TABLE",
        "use super::{",
        "    Choice,",
        "    Row,",
        "};",
        "",
        "/// The processor macros without `-march=` or `-mtune=`.",
        "#[rustfmt::skip]",
        "pub(in crate::target::x86_features) const BASE: &[&str] = %s;"
        % rust_list(cpu(base)),
        "",
        "/// What `-march=NAME` and `-mtune=NAME` define, by name.%s"
        % (" `-march=` lists its own" if gcc else " `-mtune=` defines none."),
    ]
    if gcc:
        lines += ["/// macros, `-mtune=` those it adds for tuning, which `-march=` also",
                  "/// defines unless a `-mtune=` replaces them."]
    lines += [
        "/// Then the warning the compiler gives with each, if it gives one, and",
        "/// the features of a processor `table.rs` has none for (one `arch=`",
        "/// does not take), from the feature macros `-march=` defines, and",
        "/// whether it has `cmpxchg16b` (`__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16`),",
        "/// and the order of its features in which Clang names the first a",
        "/// caller lacks when it refuses to inline a function with `arch=NAME`.",
    ]
    if arch_rows:
        lines += ["/// clang-cl's `/arch:` values follow, as processors named `/arch:VALUE`."]
    lines += [
        "#[rustfmt::skip]",
        "pub(in crate::target::x86_features) static OPTIONS: [Row; %d] = ["
        % (len(names) + len(arch_rows)),
    ]
    with_features = table_arch(compiler.name) | {"x86-64", "x86-64-v2", "x86-64-v3", "x86-64-v4"}
    for name in names:
        march, mtune = results[name]
        tune_set = cpu(mtune[1]) if mtune[0] == "ok" else []
        tune_added = [k for k in tune_set if k not in cpu(base)]

        def choice(r, own):
            if r[0] == "ok":
                return "Choice::Macros(%s)" % rust_list(own)
            return "Choice::%s" % kind_of(r[1])
        if gcc:
            arch_own = [k for k in cpu(march[1]) if k not in tune_added] if march[0] == "ok" else []
            tune_own = tune_added
        else:
            arch_own = cpu(march[1]) if march[0] == "ok" else []
            tune_own = []
        warning = lambda r: '"%s"' % r[2] if r[0] == "ok" and r[2] else "None"
        warn = lambda r: "Some(%s)" % warning(r) if warning(r) != "None" else "None"
        if march[0] == "ok" and name not in with_features:
            found = sorted(constants[k] for k in march[1] if k in constants)
            features = "Some(%s)" % (" | ".join(found) or "0")
        else:
            features = "None"
        cx16 = "true" if march[0] == "ok" and "__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16" in march[1] else "false"
        lines.append('    Row { name: "%s", arch: %s, tune: %s, arch_warning: %s, tune_warning: %s, features: %s, cx16: %s, inline: %s },'
                     % (name, choice(march, arch_own), choice(mtune, tune_own), warn(march), warn(mtune), features, cx16,
                        rust_list(orders.get(name, []))))
    for value, own, features, cx16, _ in arch_rows:
        lines.append('    Row { name: "/arch:%s", arch: Choice::Macros(%s), tune: Choice::Unknown, arch_warning: None, tune_warning: None, features: Some(%s), cx16: %s, inline: &[] },'
                     % (value, rust_list(own), " | ".join(features) or "0", "true" if cx16 else "false"))
    # The feature constants the rows name, in rustfmt's order (numbers
    # compared as numbers).
    used = sorted({c for line in lines if "features: Some(" in line
                   for c in re.findall(r"\b[A-Z][A-Z0-9_]+\b", line.split("features: Some(")[1])},
                  key=lambda c: [int(p) if p.isdigit() else p for p in re.split(r"(\d+)", c)])
    # As rustfmt merges the imports (`imports_granularity = "Crate"`).
    if used:
        imports = ("use super::{\n    super::table::{\n" + "".join("        %s,\n" % c for c in used)
                   + "    },\n    Choice,\n    Row,\n};")
    else:
        imports = "use super::{\n    Choice,\n    Row,\n};"
    start = lines.index("IMPORT_TABLE")
    lines[start:start + 5] = [imports]
    lines += [
        "];",
        "",
        "/// The valid names the note after a refused `-march=` lists.",
        "#[rustfmt::skip]",
        'pub(in crate::target::x86_features) const VALID_ARCH: &str = "%s";'
        % note_list(results, "march", compiler.name),
        "",
        "/// The valid names the note after a refused `-mtune=` lists.",
        "#[rustfmt::skip]",
        'pub(in crate::target::x86_features) const VALID_TUNE: &str = "%s";'
        % note_list(results, "mtune", compiler.name),
    ]
    disables = sorted(f for f in set(feature_names()) if compiler.probe(["-mno-" + f])[0] == 0)
    lines += [
        "",
        "/// The features of `table.rs` whose `-mno-` option the compiler takes,",
        "/// which every way into bcc takes alike, `-mno-evex512` but refused.",
        "#[rustfmt::skip]",
        "pub(in crate::target::x86_features) const DISABLES: &[&str] = %s;" % rust_list(disables),
    ]
    if arch_valid is not None:
        lines += [
            "",
            "/// The `/arch:` values clang-cl's warning about another one lists.",
            "#[rustfmt::skip]",
            'pub(crate) const MSVC_ARCH_VALID: &str = "%s";' % arch_valid,
        ]
    if wasm is not None:
        wbase, wresults, _, _ = measure(wasm, ["generic", "mvp", "lime1", "bleeding-edge", "bcc-unknown"])
        wasm_macros = lambda found: sorted(k for k in found if k.startswith("__wasm_"))
        rows = []
        valid = None
        for name in ("generic", "mvp", "lime1", "bleeding-edge"):
            # `-mcpu=` is `-march=` for Clang's WebAssembly driver.
            status, found, error, note = wasm.probe(["-mcpu=" + name])
            assert status == 0, (name, error)
            rows.append('    ("%s", %s),' % (name, rust_list(wasm_macros(found))))
        status, _, error, note = wasm.probe(["-mcpu=bcc-unknown"])
        valid = re.search(r"are: (.*)$", note)[1]
        lines += [
            "",
            "/// wasm32's `-mcpu=` names and the `__wasm_*__` macros each defines.",
            "#[rustfmt::skip]",
            "pub(crate) static WASM_CPUS: [(&str, &[&str]); 4] = [",
            *rows,
            "];",
            "",
            "/// The valid names the note after a refused wasm32 `-mcpu=` lists.",
            "#[rustfmt::skip]",
            'pub(crate) const WASM_VALID: &str = "%s";' % valid,
        ]
    text = "\n".join(lines) + "\n"

    # The fixture: per name, the processor and feature macros the reference
    # defines that bcc implements, and those of features it leaves out.
    implemented = set(implemented_macros())
    features = all_feature_macros()
    fixture = [
        "# Generated by scripts/measure_x86_processors.py from %s; do not edit." % version,
        "# For each processor option the compiler takes: the processor macros and the",
        "# macros of the features bcc implements that it defines, then after `|` the",
        "# feature macros it defines that bcc leaves out (they name instructions bcc",
        "# has no intrinsics for). `scope` lists every macro a line may hold.",
        "scope " + " ".join(sorted(implemented)),
        "always " + " ".join(sorted(always)),
    ]
    for name in names:
        for option, r in zip(("march", "mtune"), results[name]):
            if r[0] != "ok":
                continue
            found = r[1]
            kept = sorted(cpu(found) + [k for k in found if k in implemented])
            left = sorted(k for k in found if k in features and k not in implemented)
            fixture.append(" ".join([option, name, *kept, "|", *left]))
    for value, own, _, _, found in arch_rows:
        kept = sorted(own + [k for k in found if k in implemented])
        left = sorted(k for k in found if k in features and k not in implemented)
        fixture.append(" ".join(["arch", value, *kept, "|", *left]))
    return text, "\n".join(fixture) + "\n"


# The temporary directory of a run: the helper program and the measured
# sources go under it, and `main` removes it on exit.
WORK = None


def scratch(prefix):
    """A fresh directory under the run's temporary directory."""
    return Path(tempfile.mkdtemp(prefix=prefix, dir=WORK))


def write_or_check(path, text, check):
    if check:
        if not path.exists() or path.read_text() != text:
            print("%s is out of date; run scripts/measure_x86_processors.py" % path.relative_to(ROOT))
            return False
        rows = sum(1 for line in text.splitlines() if line and not line.startswith(("#", "//")))
        print("checked %d rows of %s" % (rows, path.relative_to(ROOT)))
        return True
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--clang", default=str(ROOT / "target/llvm/bin/clang"))
    parser.add_argument("--cc1", help="GCC 14.2's cc1 for x86_64-linux-gnu")
    parser.add_argument("--only", choices=["clang", "gcc"])
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--require-clang", action="store_true")
    args = parser.parse_args()
    global WORK
    with tempfile.TemporaryDirectory(prefix="bcc-x86-measure-") as WORK:
        sys.exit(0 if run(args) else 1)


def run(args):
    """Measures, and writes or checks, what `args` selects."""
    # `-march=native` is the host's processor, which bcc reads at run time.
    names = sorted((set(processor_names()) | {"x86-64", "x86-64-v2", "x86-64-v3", "x86-64-v4"})
                   - {"native"})
    ok = True
    if args.only != "gcc":
        if not Path(args.clang).exists():
            if args.require_clang:
                raise SystemExit("no Clang at %s" % args.clang)
            print("skipping Clang: no %s" % args.clang)
        else:
            version = subprocess.run([args.clang, "--version"], capture_output=True, text=True).stdout
            version = "Clang " + re.search(r"version (\S+)", version)[1]
            text, fixture = table(clang_compiler(args.clang), version, names,
                                  wasm=clang_compiler(args.clang, WASM), clang=args.clang,
                                  clang_cl=clang_cl_compiler(args.clang))
            ok &= write_or_check(TABLES / "clang.rs", text, args.check)
            ok &= write_or_check(FIXTURES / "clang.list", fixture, args.check)
            ok &= write_or_check(TABLES / "llvm.rs", llvm_table(args.clang, version), args.check)
            ok &= write_or_check(FIXTURES / "clang-without.list",
                                 without(clang_compiler(args.clang), names, version), args.check)
            ok &= write_or_check(FIXTURES / "clang-options.list",
                                 option_gaps("clang", clang_compiler(args.clang), version), args.check)
            ok &= write_or_check(FIXTURES / "clang-attribute.list",
                                 clang_attribute(args.clang, names, version), args.check)
    if args.only != "clang":
        if not args.cc1:
            print("skipping GCC: pass --cc1")
        else:
            out = gcc_compiler(args.cc1).run([])
            version = "GCC " + re.search(r'__VERSION__ "(\d+\.\d+)', out.stdout)[1]
            text, fixture = table(gcc_compiler(args.cc1), version, names)
            ok &= write_or_check(TABLES / "gcc.rs", text, args.check)
            ok &= write_or_check(FIXTURES / "gcc.list", fixture, args.check)
            ok &= write_or_check(FIXTURES / "gcc-pragma.list",
                                 gcc_pragma(gcc_compiler(args.cc1), args.cc1, names, version), args.check)
            ok &= write_or_check(FIXTURES / "gcc-options.list",
                                 option_gaps("gcc", gcc_compiler(args.cc1), version), args.check)
            ok &= write_or_check(FIXTURES / "gcc-without.list",
                                 without(gcc_compiler(args.cc1), names, version), args.check)
    return ok


if __name__ == "__main__":
    main()
