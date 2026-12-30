"""Check the instructions bcc emits against the reference compiler's features.

For a small matrix of processors and features turned off, on the command
line, in a `target` attribute and in a pragma, under both identities and both
back ends, compiles a program that invites the instructions those features
name (bit counts, fused multiply-add, half-precision conversions, vectorized
loops) and decodes every executable section of the object with iced-x86
(`pip install iced-x86`). Each instruction's CPUID features must stay within
what the identity's compiler has on for that cell, as the reference recorded
it in `tests/fixtures/x86_processors` (GCC 14's macros, and what LLVM's
subtarget ends with for Clang 23's own function), plus the x86-64 baseline.
The unit test `llvm_features_stay_within_each_compilers_features` checks the
feature list bcc gives LLVM for every cell; this checks the code itself.

Two exceptions are the reference compilers' own: FMA and F16C under AVX512F,
whose EVEX forms AVX512F has and whose VEX forms GCC 14 and LLVM emit under
`-mno-fma` and `-mno-f16c` too (`covered_by` in src/target/x86_features.rs),
and `tzcnt` without BMI, which both compilers emit for `__builtin_ctz` and
which runs as `bsf` on a processor without it.

The allowed set is what the reference does with the cell's spec, not the
named processor's features: where Clang 23 does not take a feature (`abm`),
it ignores the whole `target("arch=NAME,no-FEATURE")` attribute and the
function keeps the command line's features (the baseline here), and its
command line refuses `-mno-FEATURE`, which leaves nothing to compare.

    python3 scripts/x86_instruction_features.py --bcc target/debug/bcc-rust
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

try:
    from iced_x86 import CpuidFeature, Decoder, Formatter, FormatterSyntax, Mnemonic
except ImportError:
    # `references` and `beyond` need no decoder; `main` and `outside` do.
    CpuidFeature = Decoder = Formatter = FormatterSyntax = Mnemonic = None

ROOT = Path(__file__).resolve().parent.parent
FIXTURES = ROOT / "tests/fixtures/x86_processors"
TABLE = ROOT / "src/target/x86_features/table.rs"

# iced-x86's CPUID features every x86-64 processor has.
BASELINE = {"INTEL8086", "INTEL186", "INTEL286", "INTEL386", "INTEL486", "X64", "CMOV", "SSE", "SSE2",
            "FPU", "FPU287", "FPU387", "CPUID", "CX8", "MULTIBYTENOP", "RDTSC", "TSC", "SYSCALL", "MMX",
            "FXSAVE_FXRSTOR", "PAUSE", "CLFSH", "INTEL8086_ONLY", "I486", "I386", "D3NOW_NOT",
            "LAHF_SAHF_64_NOT", "SMM", "FPU287XL_ONLY", "RDTSCP", "PREFETCHW_NOT", "CET_IBT"}
# iced-x86's names whose table.rs feature is not the lowercase name.
NAMES = {"SSE4_1": "sse4.1", "SSE4_2": "sse4.2", "BMI1": "bmi", "PCLMULQDQ": "pclmul",
         "CMPXCHG16B": "cx16", "LAHF_SAHF_64": "sahf", "PREFETCHW": "prfchw", "AVX_VNNI": "avxvnni",
         "AVX512_BF16": "avx512bf16", "AVX512_FP16": "avx512fp16", "AVX512_VBMI": "avx512vbmi",
         "AVX512_VBMI2": "avx512vbmi2", "AVX512_VNNI": "avx512vnni", "AVX512_BITALG": "avx512bitalg",
         "AVX512_IFMA": "avx512ifma", "AVX512_VPOPCNTDQ": "avx512vpopcntdq",
         "AVX512_VP2INTERSECT": "avx512vp2intersect", "RDRAND": "rdrnd"}
CPUID = {value: name for name, value in vars(CpuidFeature or object).items() if isinstance(value, int)}

PROGRAM = """
#include <stddef.h>
unsigned bits(unsigned long x) { return __builtin_popcountl(x) + __builtin_clzl(x | 1) + __builtin_ctzl(x | 1); }
double fused(double a, double b, double c) { return __builtin_fma(a, b, c); }
void scale(float *restrict out, const float *restrict in, float k, size_t n) {
    for (size_t i = 0; i < n; i++) out[i] = in[i] * k + out[i];
}
void widen(double *restrict out, const float *restrict in, size_t n) {
    for (size_t i = 0; i < n; i++) out[i] = in[i];
}
int sum(const int *in, size_t n) { int s = 0; for (size_t i = 0; i < n; i++) s += in[i]; return s; }
unsigned short half(float x) { _Float16 h = (_Float16)x; unsigned short u; __builtin_memcpy(&u, &h, 2); return u; }
"""

# (processor, feature turned off): processors whose features differ in the
# ways the unit tests found mattered.
MATRIX = [
    ("amdfam10", "abm"), ("bdver4", "abm"), ("btver2", "abm"), ("haswell", "bmi"),
    ("haswell", "popcnt"), ("haswell", "fma"), ("alderlake", "avx2"), ("alderlake", "xsave"),
    ("skylake-avx512", "avx512f"), ("skylake-avx512", "fma"), ("znver4", "f16c"),
    ("x86-64-v3", "sse4.2"), ("x86-64-v4", "avx512f"), ("icelake-server", "aes"),
]


def table_features():
    """Each table.rs feature: (name, its macro, its LLVM name)."""
    return re.findall(r'Feature \{ name: "([^"]+)", llvm: (?:Some\("([^"]+)"\)|None), macro_name: "([^"]+)"',
                      TABLE.read_text())


def references():
    """Per (identity, form, processor, feature): the features the reference
    has on, by table.rs name, from the fixtures."""
    features = table_features()
    by_macro = {macro: name for name, _, macro in features}
    by_macro["__USER_MSR__"] = "usermsr"
    by_macro["__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16"] = "cx16"
    by_llvm = {llvm: name for name, llvm, _ in features if llvm}
    found = {}

    def lines(path):
        processor = None
        for line in (FIXTURES / path).read_text().splitlines():
            if line.startswith("#"):
                continue
            words = line.split(" ")
            if words[0] in ("march", "cpu") and len(words) == 2:
                processor = words[1]
            yield processor, words
    # GCC: `pragma` under -march=, `arch` alone.
    base = {}
    for processor, words in lines("gcc-pragma.list"):
        if words[0] in ("base", "arch-base"):
            base[(processor, words[0])] = {by_macro[m] for m in words[1:] if m in by_macro}
    for processor, feature in MATRIX:
        for form, key in (("pragma", "base"), ("attribute", "arch-base"), ("command-line", "base")):
            found[("gcc", form, processor, feature)] = set(base.get((processor, key), set()))
    # A `pragma` or `arch` line names its spec (`no-FEATURE`) and the macros
    # it takes away (`-`) and adds (`+`).
    for processor, words in lines("gcc-pragma.list"):
        feature = words[1].removeprefix("no-") if words[0] in ("pragma", "arch") else None
        if feature and words[1].startswith("no-") and (processor, feature) in MATRIX:
            cell = found[("gcc", "pragma" if words[0] == "pragma" else "attribute", processor, feature)]
            cell -= {by_macro[m[1:]] for m in words[2:] if m[:1] == "-" and m[1:] in by_macro}
            cell |= {by_macro[m[1:]] for m in words[2:] if m[:1] == "+" and m[1:] in by_macro}
    for processor, words in lines("gcc-without.list"):
        if words[0] == "-" and (processor, words[1]) in MATRIX:
            found[("gcc", "command-line", processor, words[1])] -= {by_macro[m] for m in words[2:] if m in by_macro}
    # Clang: LLVM's subtarget for Clang's function.
    base = {}
    takes = set()
    for processor, words in lines("clang-attribute.list"):
        if words[0] in ("base", "march-base"):
            base[(processor, words[0])] = {by_llvm[m] for m in words[1:]}
        elif words[0] == "features":
            takes = set(words[1:])
    for processor, feature in MATRIX:
        if feature not in takes:
            # Clang ignores the whole attribute naming a feature it does not
            # take, so the function has the command line's features: none
            # beyond the baseline. Its command line refuses `-mno-FEATURE`.
            found[("clang", "attribute", processor, feature)] = set()
            continue
        for form, key in (("attribute", "base"), ("command-line", "march-base")):
            if (processor, key) in base:
                found[("clang", form, processor, feature)] = set(base[(processor, key)])
    for processor, words in lines("clang-attribute.list"):
        if words[0] in ("arch", "march") and (processor, words[1]) in MATRIX and words[1] in takes:
            form = "attribute" if words[0] == "arch" else "command-line"
            found[("clang", form, processor, words[1])] -= {by_llvm[m] for m in words[2:]}
    return found


def needed(instruction):
    """The table.rs features `instruction` needs beyond the baseline."""
    names = set()
    for feature in instruction.cpuid_features():
        name = CPUID.get(feature, str(feature))
        if name not in BASELINE:
            names.add(NAMES.get(name, name.lower().replace("_", "")))
    return names


def beyond(features, allowed, tzcnt=False):
    """Of `features`, which an instruction needs, those outside `allowed`,
    less the reference compilers' own exceptions (the module docstring)."""
    extra = set(features) - set(allowed)
    if tzcnt:
        extra.discard("bmi")
    if "avx512f" in allowed:
        extra -= {"fma", "f16c"}
    return extra


def outside(path, allowed):
    """The instructions of `path`'s executable sections that need a feature
    outside `allowed`."""
    sections = subprocess.run(["readelf", "-SW", str(path)], capture_output=True, text=True, check=True).stdout
    formatter = Formatter(FormatterSyntax.GAS)
    found = []
    for name, flags in re.findall(r"\]\s+(\S+)\s+PROGBITS\s+\S+\s+\S+\s+\S+\s+\S+\s+(\S*)", sections):
        if "X" not in flags:
            continue
        raw = path.with_suffix(".bin")
        subprocess.run(["objcopy", "-O", "binary", "--only-section=" + name, str(path), str(raw)], check=True)
        for instruction in Decoder(64, raw.read_bytes(), ip=0):
            extra = beyond(needed(instruction), allowed, instruction.mnemonic == Mnemonic.TZCNT)
            if extra:
                found.append("%s %s: %s" % (name, formatter.format(instruction), ", ".join(sorted(extra))))
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bcc", required=True, help="the bcc binary to check")
    args = parser.parse_args()
    if Decoder is None:
        raise SystemExit("this script needs iced-x86: pip install iced-x86")
    bcc = str(Path(args.bcc).resolve())
    reference = references()
    with tempfile.TemporaryDirectory(prefix="bcc-instruction-features-") as name:
        work = Path(name)
        checked = failures = 0
        for (identity, form, processor, feature), allowed in sorted(reference.items()):
            if form == "command-line":
                options, text = ["-march=" + processor, "-mno-" + feature], PROGRAM
            elif form == "pragma":
                options = ["-march=" + processor]
                text = '#pragma GCC target("no-%s")\n%s' % (feature, PROGRAM)
            else:
                # Each function definition gets `target("arch=NAME,no-FEATURE")`.
                options = []
                target = '__attribute__((target("arch=%s,no-%s"))) ' % (processor, feature)
                text = re.sub(r"^(?=\w[^\n]*\) \{)", target, PROGRAM, flags=re.M)
            source = work / "program.c"
            source.write_text(text)
            for backend in ("llvm", "native"):
                obj = work / ("%s-%s-%s-%s-%s.o" % (identity, form, processor, feature, backend))
                out = subprocess.run([bcc, "--compiler-identity=" + identity, "--backend=" + backend, "-O2", "-c",
                                      *options, str(source), "-o", str(obj)], capture_output=True, text=True)
                if out.returncode != 0:
                    # bcc refuses what it does not compile (`no-evex512`, the
                    # native back end's unsupported features): nothing to check.
                    continue
                checked += 1
                bad = outside(obj, allowed)
                if bad:
                    failures += 1
                    print("%s %s %s no-%s %s:" % (identity, form, processor, feature, backend))
                    for line in bad[:10]:
                        print("    " + line)
        print("checked %d objects of %d cells; %d with instructions beyond the reference" %
              (checked, len(reference), failures))
    return 1 if failures or not checked else 0


if __name__ == "__main__":
    sys.exit(main())
