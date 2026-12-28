"""Measure which calling conventions each reference compiler applies on each
bcc target, from the code it emits.

`tests/fixtures/semantic/convention-probe.c` holds functions with aggregate,
complex, `__int128`, `long double` and vector parameters and results, `ATTR`
standing for the attribute, and a call of each. Each convention is written
there in each spelling (`__attribute__`, `[[gnu::]]`, `[[clang::]]`, and for
Clang with Microsoft's extensions the keyword (`__vectorcall`), which the
compilers treat differently: Clang knows `no_callee_saved_registers` in none
and GCC applies it in the first two only) and compiled with the pinned Clang 23 (`-S
-emit-llvm -O0`, every bcc target) and with GCC 14 (`-S -O0`, x86-64 Linux,
the one target a GCC 14 here builds for); it is *applied* where the output
differs from the same file without the attribute, whatever the compiler's
warning says (Clang warns that `device_kernel` is not supported on x86-64,
yet passes its arguments differently). A convention one compiler rejects
outright on a target is recorded as applied: no plain translation stands in
for it.

`src/translation_phases/semantic_analysis/attributes/catalog/conventions.rs`
holds the result between its `// convention-effects:start` and `:end`
markers; `catalog::applied_convention` reads it, so bcc refuses by name what
its identity's compiler applies and compiles the rest with the target's own
convention, and `tests/integration/calling_conventions.rs` checks both
against bcc's output. `--write` rewrites the table; `--check` compares it,
`--only clang` or `--only gcc` one compiler's columns, where CI has that
compiler (`--require-clang` fails rather than skips without the pinned
Clang).
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
CLANG = ROOT / "target" / "llvm" / "bin" / ("clang.exe" if sys.platform == "win32" else "clang")
PROBE = ROOT / "tests" / "fixtures" / "semantic" / "convention-probe.c"
TABLE = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog" / "conventions.rs"
START, END = "    // convention-effects:start\n", "    // convention-effects:end\n"
# bcc's targets, in the order of the table's bits.
TARGETS = (
    ("LINUX_GNU", "x86_64-unknown-linux-gnu"),
    ("LINUX_MUSL", "x86_64-unknown-linux-musl"),
    ("WINDOWS_GNU", "x86_64-w64-windows-gnu"),
    ("WINDOWS_MSVC", "x86_64-pc-windows-msvc"),
    ("WASM32", "wasm32-unknown-unknown"),
    ("WASI", "wasm32-wasip1"),
)
# The targets GCC 14 is measured on: its x86-64 Linux code, which glibc and
# musl share.
GCC_TARGETS = ("LINUX_GNU", "LINUX_MUSL")
CONVENTIONS = (
    ("cdecl", "cdecl"), ("stdcall", "stdcall"), ("fastcall", "fastcall"), ("thiscall", "thiscall"),
    ("vectorcall", "vectorcall"), ("pascal", "pascal"), ("regparm", "regparm(2)"), ("ms_abi", "ms_abi"),
    ("sysv_abi", "sysv_abi"), ("regcall", "regcall"), ("preserve_most", "preserve_most"),
    ("preserve_all", "preserve_all"), ("preserve_none", "preserve_none"), ("swiftcall", "swiftcall"),
    ("swiftasynccall", "swiftasynccall"), ("intel_ocl_bicc", "intel_ocl_bicc"), ("pcs", 'pcs("aapcs")'),
    ("aarch64_vector_pcs", "aarch64_vector_pcs"), ("aarch64_sve_pcs", "aarch64_sve_pcs"),
    ("riscv_vector_cc", "riscv_vector_cc"), ("riscv_vls_cc", "riscv_vls_cc"), ("m68k_rtd", "m68k_rtd"),
    ("device_kernel", "device_kernel"), ("no_callee_saved_registers", "no_callee_saved_registers"),
)


def emitted(command, source, directory):
    """The compiler's output for `source`, without the lines that name the
    compiler or the file, or None when it fails."""
    path = Path(directory) / "probe.c"
    path.write_text(source)
    result = subprocess.run([*command, str(path)], capture_output=True, text=True)
    if result.returncode != 0:
        return None
    return "\n".join(line for line in result.stdout.splitlines()
                     if not re.match(r"\s*(\.ident|\.file|source_filename|!llvm\.ident|!\d+ = !\{!\")", line))


# Each spelling, as the table names it, and how it is written.
SPELLINGS = (("GNU", "__attribute__(({}))"), ("GNU_SCOPE", "[[gnu::{}]]"), ("CLANG_SCOPE", "[[clang::{}]]"))
# The conventions Clang also takes as a keyword (`__vectorcall`), with
# Microsoft's extensions, measured in that spelling too. GCC knows none of
# them: its column stays empty, and bcc's GCC identity keeps its own rule.
KEYWORDS = ("cdecl", "fastcall", "pascal", "regcall", "stdcall", "thiscall", "vectorcall")


def spellings(name):
    """The spellings of the convention `name` the table measures."""
    return SPELLINGS + ((("KEYWORD", "__" + name),) if name in KEYWORDS else ())


def measure(command):
    """For each convention and spelling, whether `command` applies it on the
    probe."""
    probe = PROBE.read_text()
    with tempfile.TemporaryDirectory() as directory:
        plain = emitted(command, probe.replace("ATTR", ""), directory)
        if plain is None:
            raise SystemExit(f"{' '.join(command)} cannot compile the probe")
        found = {}
        for name, written in CONVENTIONS:
            for spelling, form in spellings(name):
                if spelling == "KEYWORD":
                    found[name, spelling] = emitted([*command, "-fms-extensions"], probe.replace("ATTR", form),
                                                    directory) != plain
                else:
                    found[name, spelling] = emitted(command, probe.replace("ATTR", form.format(written)),
                                                    directory) != plain
        return found


def table(only):
    clang = {flag: measure([str(CLANG), f"--target={triple}", "-std=gnu23", "-w", "-S", "-emit-llvm", "-O0", "-o", "-"])
             for flag, triple in TARGETS} if only in (None, "clang") else None
    gcc = measure([ARGS.gcc, "-std=gnu23", "-w", "-S", "-O0", "-o", "-"]) if only in (None, "gcc") else None
    rows = []
    for name, _ in sorted(CONVENTIONS):
        for spelling, _ in spellings(name):
            columns = []
            for compiler in (clang, gcc):
                if compiler is None:
                    columns.append("?")
                    continue
                if compiler is gcc and spelling == "KEYWORD":
                    columns.append("0")
                elif compiler is gcc:
                    flags = [flag for flag in GCC_TARGETS if gcc[name, spelling]]
                else:
                    flags = [flag for flag, _ in TARGETS if clang[flag][name, spelling]]
                columns.append(" | ".join(flags) or "0")
            rows.append(f'    ("{name}", {spelling}, {columns[0]}, {columns[1]}),\n')
    return "".join(rows)


def entries(block):
    """The table's rows: name, spelling, Clang's targets and GCC's."""
    return re.findall(r'\(\s*"(\w+)",\s*(GNU|GNU_SCOPE|CLANG_SCOPE|KEYWORD),\s*([A-Z0-9_| ?]+?),\s*([A-Z0-9_| ?]+?),?\s*\)',
                      block)


def main():
    global ARGS
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--gcc", help="a GCC 14 driver for x86-64 Linux")
    parser.add_argument("--only", choices=("clang", "gcc"), help="with --check, one compiler's columns")
    parser.add_argument("--require-clang", action="store_true",
                        help="fail instead of skipping when the pinned Clang is not built (CI)")
    ARGS = parser.parse_args()
    if ARGS.write and ARGS.only:
        parser.error("--only goes with --check")
    if ARGS.only != "clang" and not ARGS.gcc:
        parser.error("--gcc is required")
    if ARGS.only != "gcc" and not CLANG.is_file():
        print(f"skipped: the pinned Clang is not built ({CLANG})")
        return 1 if ARGS.write or ARGS.require_clang else 0
    text = TABLE.read_text()
    head, rest = text.split(START, 1)
    current, tail = rest.split(END, 1)
    rows = table(ARGS.only)
    if ARGS.check:
        column = {"clang": 2, "gcc": 3}.get(ARGS.only)
        keep = lambda entry: tuple(part for index, part in enumerate(entry) if column in (None, index) or index < 2)
        if [keep(entry) for entry in entries(current)] != [keep(entry) for entry in entries(rows)]:
            print(f"{TABLE.relative_to(ROOT)} differs from what the compilers emit", file=sys.stderr)
            return 1
        print(f"checked {len(entries(rows))} convention spellings against the {ARGS.only or 'Clang and GCC'} code")
        return 0
    TABLE.write_text(head + START + rows + END + tail)
    return 0


if __name__ == "__main__":
    sys.exit(main())
