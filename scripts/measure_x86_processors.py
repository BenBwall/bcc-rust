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
- A processor's features are those of `table.rs`, measured by
  scripts/measure_x86_target_attribute.py; the fixture records the
  reference's feature macros for each processor, so the integration test
  checks the two agree.
- wasm32's `-mcpu=` names and the `__wasm_*__` macros each defines, from
  Clang alone (GCC has no WebAssembly target).

Pass `--cc1` the `cc1` of GCC 14.2 for x86_64-linux-gnu (as
scripts/update_gcc_target_macros.py does) and `--clang` the pinned Clang.
`--check` compares instead of writing; `--only clang` measures and checks
Clang's half alone, as CI does with the pinned Clang.
"""
import argparse
import re
import subprocess
import sys
import tempfile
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

    def probe(self, options):
        """(status, macros, the first error or else warning, the first note) of
        `-E -dM` with `options`."""
        out = self.run(options)
        error = re.search(r"error: (.*)", out.stderr) or re.search(r"warning: (.*)", out.stderr)
        note = re.search(r"note: (.*)", out.stderr)
        return out.returncode, macros(out.stdout), error and error[1], note and note[1]


def clang_compiler(clang, triple=TRIPLE):
    def run(options):
        return subprocess.run([clang, "--target=" + triple, "-E", "-dM", "-x", "c", "-", *options],
                              input="", capture_output=True, text=True)
    return Compiler("clang", run)


def gcc_compiler(cc1):
    def run(options):
        return subprocess.run([cc1, "-quiet", "-E", "-dM", *options, "-", "-o", "-"],
                              input="", capture_output=True, text=True)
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
    table = (ROOT / "src/target/x86_features/table.rs").read_text()
    return set(re.findall(r'macro_name: "([^"]+)"', table)) | set(EXTRA_FEATURE_MACROS)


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


def table(compiler, version, names, wasm=None):
    base, results, always, cpu = measure(compiler, names)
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
        "/// whether it has `cmpxchg16b` (`__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16`).",
        "#[rustfmt::skip]",
        "pub(in crate::target::x86_features) static OPTIONS: [Row; %d] = [" % len(names),
    ]
    constants = feature_constants()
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
        lines.append('    Row { name: "%s", arch: %s, tune: %s, arch_warning: %s, tune_warning: %s, features: %s, cx16: %s },'
                     % (name, choice(march, arch_own), choice(mtune, tune_own), warn(march), warn(mtune), features, cx16))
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
            fixture.append("%s %s %s | %s" % (option, name, " ".join(kept), " ".join(left)))
    return text, "\n".join(fixture) + "\n"


def write_or_check(path, text, check):
    if check:
        if not path.exists() or path.read_text() != text:
            print("%s is out of date; run scripts/measure_x86_processors.py" % path.relative_to(ROOT))
            return False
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
                                  wasm=clang_compiler(args.clang, WASM))
            ok &= write_or_check(TABLES / "clang.rs", text, args.check)
            ok &= write_or_check(FIXTURES / "clang.list", fixture, args.check)
    if args.only != "clang":
        if not args.cc1:
            print("skipping GCC: pass --cc1")
        else:
            out = gcc_compiler(args.cc1).run([])
            version = "GCC " + re.search(r'__VERSION__ "(\d+\.\d+)', out.stdout)[1]
            text, fixture = table(gcc_compiler(args.cc1), version, names)
            ok &= write_or_check(TABLES / "gcc.rs", text, args.check)
            ok &= write_or_check(FIXTURES / "gcc.list", fixture, args.check)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
