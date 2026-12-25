"""Generate the table of attribute spellings the pinned Clang knows in C, for
every target bcc supports.

`src/translation_phases/semantic_analysis/attributes/catalog/spellings.rs`
holds the table between its `// clang-spellings:start` and `:end` markers.
Each name Clang's own `AttributeSpellingList.inc` lists is queried with
`__has_attribute`, `__has_c_attribute(gnu::...)`,
`__has_c_attribute(clang::...)` and `__has_declspec_attribute` under
`-std=c23 -fdeclspec` for each target; a name known for some targets only
carries the flag of the family it is known for, and one known only for
targets bcc does not support (`target_version`), which Clang still parses
on bcc's, carries `OTHER_TARGETS_ONLY`. `--write` rewrites the table,
`--check` compares it. Both need the pinned Clang (`target/llvm`):
without it `--check` says it is skipped and passes, or fails under
`--require-clang`, as CI runs it. Without Clang's own headers (CI's
installation leaves them out) `--check` takes its names from the committed
and GCC tables, checks every row against the live Clang, and checks the
row count and name digest `--write` records, so a deleted or added row
fails too.
"""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
LLVM = ROOT / "target" / "llvm"
CLANG = LLVM / "bin" / ("clang.exe" if sys.platform == "win32" else "clang")
NAMES = LLVM / "include" / "clang" / "Basic" / "AttributeSpellingList.inc"
TABLE = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog" / "spellings.rs"
START, END = "    // clang-spellings:start\n", "    // clang-spellings:end\n"
# Options each target is queried with: bcc decides `musttail` on
# WebAssembly by `-mtail-call` itself (`catalog::without_tail_calls`).
OPTIONS = {"wasm32-unknown-unknown": ["-mtail-call"], "wasm32-wasip1": ["-mtail-call"]}
TARGETS = {
    "linux-gnu": "x86_64-unknown-linux-gnu",
    "linux-musl": "x86_64-unknown-linux-musl",
    "windows-gnu": "x86_64-w64-windows-gnu",
    "windows-msvc": "x86_64-pc-windows-msvc",
    "wasm32": "wasm32-unknown-unknown",
    "wasm32-wasi": "wasm32-wasip1",
}
# Other targets, whose attributes Clang still parses as known on bcc's and
# reports out of place there (`target_version`).
OTHERS = (
    "aarch64-unknown-linux-gnu",
    "arm-none-eabi",
    "riscv64-unknown-linux-gnu",
    "powerpc64le-unknown-linux-gnu",
    "mips64-unknown-linux-gnu",
    "amdgcn-amd-amdhsa",
    "nvptx64-nvidia-cuda",
    "m68k-unknown-linux-gnu",
    "avr-unknown-unknown",
    "msp430-unknown-unknown",
    "systemz-unknown-linux-gnu",
    "loongarch64-unknown-linux-gnu",
    "bpf-unknown-none",
    "hexagon-unknown-linux-musl",
)
SPELLINGS = (
    ("GNU", "__has_attribute({name})"),
    ("GNU_SCOPE", "__has_c_attribute(gnu::{name})"),
    ("CLANG_SCOPE", "__has_c_attribute(clang::{name})"),
    ("DECLSPEC", "__has_declspec_attribute({name})"),
)
# The flag of a name known for one family of targets only.
FAMILIES = {
    frozenset({"windows-gnu", "windows-msvc"}): "WINDOWS_ONLY",
    frozenset({"linux-gnu"}): "GLIBC_ONLY",
    frozenset({"wasm32", "wasm32-wasi"}): "WASM_ONLY",
    frozenset({"linux-gnu", "linux-musl", "windows-gnu", "windows-msvc"}): "X86_ONLY",
}


GCC_TABLE = TABLE.parent / "gcc.rs"


def names():
    """Clang's attribute names that are identifiers without leading
    underscores, from its `AttributeSpellingList.inc` when the installation
    has Clang's own headers; else the names the committed table and GCC's
    table list, so that `--check` still verifies every row (CI's
    installation leaves the headers out)."""
    if NAMES.is_file():
        listed = re.findall(r'ATTR_NAME\("([^"]+)"\)', NAMES.read_text())
    else:
        listed = [name for name, _ in entries(committed()[1])]
        listed += re.findall(r'\("([A-Za-z_0-9]+)", \d', GCC_TABLE.read_text())
    # bcc reads a name without its surrounding underscores, as Clang does.
    return sorted({name for name in listed if re.fullmatch(r"[A-Za-z][A-Za-z_0-9]*", name)})


def known(target, candidates, directory):
    """For each candidate, the spellings Clang knows for `target`."""
    lines = []
    for index, name in enumerate(candidates):
        for flag, query in SPELLINGS:
            lines.append(f"#if {query.format(name=name)}\nknown {index} {flag}\n#endif")
    source = Path(directory) / "query.c"
    source.write_text("\n".join(lines) + "\n")
    result = subprocess.run([str(CLANG), f"--target={target}", *OPTIONS.get(target, []), "-std=c23", "-fdeclspec",
                             "-E", "-P", str(source)],
                            capture_output=True, text=True)
    found = {}
    for line in result.stdout.splitlines():
        match = re.fullmatch(r"known (\d+) (\w+)", line.strip())
        if match:
            found.setdefault(candidates[int(match.group(1))], set()).add(match.group(2))
    return found


def table():
    candidates = names()
    with tempfile.TemporaryDirectory() as directory:
        per_target = {family: known(triple, candidates, directory) for family, triple in TARGETS.items()}
        elsewhere = {}
        for triple in OTHERS:
            for name, spellings in known(triple, candidates, directory).items():
                elsewhere.setdefault(name, set()).update(spellings)
    rows = []
    for name in candidates:
        families = frozenset(family for family in TARGETS if per_target[family].get(name))
        if not families:
            if name in elsewhere:
                spellings = elsewhere[name]
                flags = [flag for flag, _ in SPELLINGS if flag in spellings]
                rows.append(f'    ("{name}", {" | ".join(flags + ["OTHER_TARGETS_ONLY"])}),\n')
            continue
        spellings = set().union(*(per_target[family][name] for family in families))
        flags = [flag for flag, _ in SPELLINGS if flag in spellings]
        # A `__declspec`-only name needs Microsoft extensions, which decide
        # it, not the target.
        if families != frozenset(TARGETS) and spellings != {"DECLSPEC"}:
            family = FAMILIES.get(families)
            if family is None:
                raise SystemExit(f"{name} is known for {sorted(families)}, no family the table has a flag for")
            flags.append(family)
        rows.append(f'    ("{name}", {" | ".join(flags)}),\n')
    return "".join(rows)


def summary(block):
    """The line recording how many rows the table has and a digest of their
    sorted names, which `--check` compares without Clang's own list, so a
    row deleted or added by hand fails it."""
    names = sorted(name for name, _ in entries(block))
    digest = hashlib.sha256("\n".join(names).encode()).hexdigest()
    # Two lines, which rustfmt's comment width leaves as they are.
    return f"    // {len(names)} names, sha256 of the sorted names:\n    // {digest}\n"


def entries(block):
    """The `(name, flags)` entries of a table block, however rustfmt wraps
    them."""
    return re.findall(r'\(\s*"(\w+)",\s*([A-Z0-9_| ]+?),?\s*\)', block)


def committed():
    """The table's block as committed, and the text around it."""
    text = TABLE.read_text()
    head, rest = text.split(START, 1)
    current, tail = rest.split(END, 1)
    return head, current, tail


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--require-clang", action="store_true",
                        help="fail instead of skipping when the pinned Clang is not built (CI)")
    args = parser.parse_args()
    if not CLANG.is_file():
        print(f"skipped: the pinned Clang is not built ({CLANG})")
        return 1 if args.write or args.require_clang else 0
    if args.write and not NAMES.is_file():
        print(f"--write needs Clang's attribute list ({NAMES})", file=sys.stderr)
        return 1
    head, current, tail = committed()
    rows = table()
    if args.check:
        # rustfmt may wrap a long entry; the entries are what count.
        if NAMES.is_file():
            ok = entries(current) == entries(rows)
        else:
            # Without Clang's list, the committed rows are checked, and no
            # other name may be known to Clang.
            ok = sorted(entries(current)) == sorted(entries(rows))
        # The recorded count and digest catch a row deleted or added by
        # hand, which the live queries cannot see without Clang's list.
        ok = ok and summary(current) in current
        # `catalog::spellings` finds a row by binary search: the rows must
        # stay in byte order, which the sorted comparisons above ignore.
        names = [name for name, _ in entries(current)]
        ok = ok and names == sorted(set(names))
        if not ok:
            print(f"{TABLE.relative_to(ROOT)} differs from what the pinned Clang knows", file=sys.stderr)
            return 1
        source = NAMES.name if NAMES.is_file() else "the committed and GCC tables"
        print(f"checked {len(entries(current))} rows against {CLANG}, names from {source}")
        return 0
    TABLE.write_text(head + START + summary(rows) + rows + END + tail)
    return 0


if __name__ == "__main__":
    sys.exit(main())
