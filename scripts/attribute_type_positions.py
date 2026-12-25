"""Record what Clang 23 and GCC 14 make of every attribute bcc's catalog
knows, written where a standard list appertains to a type.

Each name the catalog lists (`attributes/catalog/spellings.rs`, Clang's
names, and `attributes/catalog/gcc.rs`, GCC's) is written as `gnu::name`,
and as `clang::name` or the bare standard name where that spelling exists;
a name that takes arguments is written a second time with a valid argument
list (`ARGUMENTS`). Every spelling stands in each position of `POSITIONS`:
after the last declaration specifier, after a `*`, after an array or a
function declarator, and beside a calling convention, one declaration a
line. A unit holds every spelling of one position after the `PRELUDE` line,
which declares what arguments name; each line's verdict is the most severe
diagnostic the compiler gives on it (`error`, `warning` or `none`).
Both compilers run with `-fcf-protection=none`, so that the verdicts do not
depend on a driver's defaults (Ubuntu's GCC enables `-fcf-protection`, under
which `nocf_check` draws no warning). `--write` stores the positions and the
verdicts in `tests/fixtures/semantic/attribute-type-positions.list`, which
`tests/integration/unterminated_strings.rs` replays through bcc's Clang and
GCC identities; `--check` compares them, and `--check --only clang` or
`--only gcc` compares one compiler's column, which CI checks where that
compiler is installed. A name added to the catalog is swept the next time
the fixture is written.
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog"
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "attribute-type-positions.list"
# Each position's declaration and the options it needs: a calling
# convention keyword needs Microsoft extensions. GCC 14 knows no such
# keyword on x86-64 Linux, so it rejects those lines whatever the attribute.
POSITIONS = {
    "specifier": ("int [[{attribute}]] v{index};", ""),
    "pointer": ("int * [[{attribute}]] p{index};", ""),
    "array": ("int a{index}[2] [[{attribute}]];", ""),
    "function": ("int f{index}(void) [[{attribute}]];", ""),
    "cconv-specifier": ("int [[{attribute}]] __cdecl c{index}(void);", "-fms-extensions"),
    "cconv-function": ("int __cdecl d{index}(void) [[{attribute}]];", "-fms-extensions"),
    "cconv-pointer": ("int (__cdecl * [[{attribute}]] q{index})(void);", "-fms-extensions"),
}
# What the arguments below name, the first line of every unit.
PRELUDE = "void cl(void *); int t;"
STANDARD = ("deprecated", "maybe_unused", "nodiscard", "noreturn", "fallthrough",
            "unsequenced", "reproducible")
# A valid argument list for each attribute that takes one, written beside
# the argumentless spelling.
ARGUMENTS = {
    "abi_tag": '("x")',
    "access": "(read_only, 1)",
    "address_space": "(1)",
    "alias": '("t")',
    "aligned": "(16)",
    "alloc_align": "(1)",
    "alloc_size": "(1)",
    "annotate": '("x")',
    "assume": "(1)",
    "assume_aligned": "(16)",
    "btf_decl_tag": '("x")',
    "btf_type_tag": '("x")',
    "callee_pop_aggregate_return": "(1)",
    "cleanup": "(cl)",
    "constructor": "(101)",
    "copy": "(t)",
    "deprecated": '("x")',
    "destructor": "(101)",
    "error": '("x")',
    "ext_vector_type": "(4)",
    "fd_arg": "(1)",
    "fd_arg_read": "(1)",
    "fd_arg_write": "(1)",
    "fentry_name": '("x")',
    "fentry_section": '("x")',
    "format": "(printf, 1, 2)",
    "format_arg": "(1)",
    "function_return": '("keep")',
    "hardbool": "(0, 1)",
    "ifunc": '("t")',
    "indirect_branch": '("keep")',
    "min_vector_width": "(128)",
    "mode": "(SI)",
    "no_sanitize": '("address")',
    "nodiscard": '("x")',
    "nonnull": "(1)",
    "null_terminated_string_arg": "(1)",
    "optimize": '("O3")',
    "patchable_function_entry": "(1)",
    "regparm": "(2)",
    "scalar_storage_order": '("big-endian")',
    "section": '("s")',
    "sentinel": "(0)",
    "strict_flex_array": "(1)",
    "symver": '("t@V1")',
    "target": '("avx2")',
    "target_clones": '("avx2", "default")',
    "target_version": '("default")',
    "tls_model": '("initial-exec")',
    "unavailable": '("x")',
    "vector_size": "(16)",
    "visibility": '("hidden")',
    "warn_if_not_aligned": "(8)",
    "warning": '("x")',
    "xray_log_args": "(1)",
    "zero_call_used_regs": '("all")',
}
HEADER = """\
# Clang 23's and GCC 14's verdict on each attribute the catalog knows where
# a standard list appertains to a type. An `@position` line gives a
# position's name, declaration and options, `@prelude` the first line of
# every unit; each other line is position|attribute|clang|gcc, each verdict
# the most severe diagnostic on the line (error, warning or none).
# Regenerate with scripts/attribute_type_positions.py --clang <clang>
# --gcc <gcc-14> --write.
"""


def attributes():
    """The spellings to sweep, in order."""
    clang = re.findall(r'\(\s*"([A-Za-z_0-9]+)",\s*([A-Z0-9_| ]+?),?\s*\)', (CATALOG / "spellings.rs").read_text())
    gcc = re.findall(r'\("([A-Za-z_0-9]+)", \d', (CATALOG / "gcc.rs").read_text())
    names = sorted({name for name, _ in clang} | set(gcc))
    scoped = {name for name, flags in clang if "CLANG_SCOPE" in flags}
    spellings = []
    for name in names:
        for spelling in [f"gnu::{name}"] + ([f"clang::{name}"] if name in scoped else []):
            spellings.append(spelling)
            if name in ARGUMENTS:
                spellings.append(spelling + ARGUMENTS[name])
    for name in STANDARD:
        spellings.append(name)
        if name in ARGUMENTS:
            spellings.append(name + ARGUMENTS[name])
    return spellings


def unit(position, spellings):
    template = POSITIONS[position][0]
    return PRELUDE + "\n" + "".join(template.format(attribute=attribute, index=index) + "\n"
                                    for index, attribute in enumerate(spellings))


def verdicts(command, path, lines):
    """The most severe diagnostic of each of the `lines` lines after the
    prelude."""
    result = subprocess.run([*command, str(path)], capture_output=True, text=True)
    worst = ["none"] * lines
    pattern = re.compile(rf"^{re.escape(str(path))}:(\d+):\d+: (error|warning):")
    for line in result.stderr.splitlines():
        match = pattern.match(line)
        if match:
            number = int(match.group(1)) - 2
            if 0 <= number < lines and worst[number] != "error":
                worst[number] = match.group(2)
    return worst


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--clang", help="the pinned Clang 23")
    parser.add_argument("--gcc", help="a GCC 14 driver")
    parser.add_argument("--only", choices=("clang", "gcc"), help="with --check, compare one compiler's verdicts")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.only and args.write:
        parser.error("--only goes with --check")
    for compiler in ("clang", "gcc"):
        if args.only in (None, compiler) and getattr(args, compiler) is None:
            parser.error(f"--{compiler} is required")
    spellings = attributes()
    rows = [f"@prelude|{PRELUDE}\n"]
    rows.extend(f"@position|{position}|{template}|{options}\n"
                for position, (template, options) in POSITIONS.items())
    with tempfile.TemporaryDirectory() as directory:
        for position, (_, options) in POSITIONS.items():
            path = Path(directory) / f"{position}.c"
            path.write_text(unit(position, spellings))
            extra = [*options.split(), "-fcf-protection=none"]
            unchecked = ["-"] * len(spellings)
            clang = unchecked if args.only == "gcc" else verdicts(
                [args.clang, "--target=x86_64-unknown-linux-gnu", "-std=c23", *extra, "-ferror-limit=0",
                 "-fsyntax-only"], path, len(spellings))
            gcc = unchecked if args.only == "clang" else verdicts(
                [args.gcc, "-std=c23", *extra, "-fsyntax-only"], path, len(spellings))
            rows.extend(f"{position}|{attribute}|{c}|{g}\n"
                        for attribute, c, g in zip(spellings, clang, gcc))
    text = HEADER + "".join(rows)
    if args.check:
        if args.only:
            # The other compiler's column is not compared.
            column = 3 if args.only == "clang" else 2
            mask = lambda content: "".join(
                "|".join("-" if index == column else field for index, field in enumerate(line.split("|"))) + "\n"
                if not line.startswith(("#", "@")) else line + "\n" for line in content.splitlines())
            matches = mask(FIXTURE.read_text()) == mask(text)
        else:
            matches = FIXTURE.read_text() == text
        if not matches:
            print(f"{FIXTURE.relative_to(ROOT)} differs from what the compilers say", file=sys.stderr)
            return 1
        return 0
    FIXTURE.write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
