#!/usr/bin/env python3
"""Record what Clang and bcc's main make of Clang's extension-group pragmas.

bcc follows Clang's `#pragma clang diagnostic` for the extension diagnostics
Clang files under `-Wc11-extensions` and `-Wc23-extensions`
(`clang_extension_groups` in `src/configuration/extension_mapping.rs`):
the latest pragma naming a group that holds one maps it. This script keeps
that honest three ways:

- `--membership` checks the table against Clang: for each diagnostic it
  compiles the construct and promotes the warning with `-Werror=GROUP` for
  every group a pragma can name, and compares the groups that promote it
  with the table's.
- the default mode runs the pinned Clang over every combination of language
  mode, command line, layout (with `push` and `pop`), class and group, on a
  unit that holds every diagnostic of the table, into
  `tests/fixtures/diagnostics/clang_extension_pragmas.matrix`, which
  `diagnostic_pragmas::clang_extension_pragma_matrix` replays through bcc;
- the default mode also writes `clang_c2y_pragmas.matrix` and
  `clang_pre_c2y_pragmas.matrix`: Clang's pragmas naming `-Wc2y-extensions`,
  `-Wpre-c2y-compat`, `-Wpedantic` and `-Weverything` around C2y's syntax
  before C2y and in C2y, which `diagnostic_pragmas::clang_c2y_pragma_matrices`
  replays;
- `--main BIN` runs bcc's `main` build over units whose diagnostics are
  outside the table, or whose pragmas name other groups, into
  `tests/fixtures/diagnostics/extension_pragmas_main.matrix`, which
  `diagnostic_pragmas::other_pragmas_match_main` compares byte for byte:
  outside the table and its groups nothing changed.

Usage, from the repository root:

    python3 scripts/generate_extension_pragma_matrix.py --clang target/llvm/bin/clang
    python3 scripts/generate_extension_pragma_matrix.py --clang ... --membership
    python3 scripts/generate_extension_pragma_matrix.py --main path/to/main/bcc-rust
"""

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent.parent / "tests/fixtures/diagnostics"
CLANG_FIXTURE = FIXTURES / "clang_extension_pragmas.matrix"
# C2y's syntax before C2y (`-Wc2y-extensions`) and in C2y (`-Wpre-c2y-compat`).
C2Y_FIXTURE = FIXTURES / "clang_c2y_pragmas.matrix"
PRE_C2Y_FIXTURE = FIXTURES / "clang_pre_c2y_pragmas.matrix"
KNOWN_FIXTURE = FIXTURES / "clang_extension_pragmas.known"
MAIN_FIXTURE = FIXTURES / "extension_pragmas_main.matrix"

# Every diagnostic of the table, one per line: the C11 ones are extensions
# in C99, the C23 ones in both modes.
BODY = "\n".join([
    '_Static_assert(1, "x");',
    "_Alignas(4) int a1;",
    "int a2 = _Alignof(int);",
    "_Noreturn void a3(void);",
    "_Thread_local int a4;",
    "int a5 = _Generic(1, int: 1, default: 0);",
    "_Atomic int a6;",
    "struct a7 { struct { int i; }; };",
    "_Static_assert(1);",
    "[[deprecated]] int a9;",
    "unsigned long long a10 = 1wb;",
    "int a11 = {};",
    "enum a12 : int { A12 };",
    "void a13(void) { l: }",
    "void a14(void) { l: int x; (void)x; }",
    "int a15(int) { return 0; }",
    "int a16 = 0b101;",
    "#define V(x, ...) x",
    "int a18 = V(0);",
]) + "\n"

STANDARDS = ("c99", "c17")

# The C2y syntax bcc files under Clang's `-Wc2y-extensions` before C2y and
# reports under `-Wpre-c2y-compat` in C2y, where Clang 23 does the same
# (complex `++` has no compatibility warning in bcc, `0o` and delimited
# escapes no extension before C2y, so each is in one body only).
C2Y_LINES = [
    "int c1[3];",
    "int c2 = _Countof c1;",
    "int c3 = _Generic(int, int: 1, default: 0);",
    "_Complex double c4 = 1.0i;",
    "int c5 = __COUNTER__;",
    "int c6(int v) { switch (v) { case 1 ... 3: return 1; } return 0; }",
]
C2Y_BODY = "\n".join(C2Y_LINES + ["void c7(_Complex float w) { w++; }"]) + "\n"
PRE_C2Y_BODY = "\n".join(C2Y_LINES + ["int c7 = 0o17;"]) + "\n"
C2Y_GROUPS = ("c2y-extensions", "pre-c2y-compat", "pedantic", "everything")
C2Y_COMMAND_LINES = ("", "-pedantic", "-pedantic-errors", "-Werror", "-Wc2y-extensions",
                     "-Wno-c2y-extensions", "-Wpre-c2y-compat", "-Werror=pre-c2y-compat",
                     "-Wno-pre-c2y-compat", "-w")
C2Y_FLAGS = ("-Wc2y-extensions", "-Wpre-c2y-compat")
# The groups whose pragmas the mapping follows, and the others a pragma
# pairs them with, before or after.
REVISION_GROUPS = ("c11-extensions", "c23-extensions", "c2x-extensions")
OTHER_PAIRED = ("everything", "pedantic", "gnu", "gnu-zero-variadic-macro-arguments",
                "variadic-macro-arguments-omitted")
CLASSES = ("ignored", "warning", "error", "fatal")
COMMAND_LINES = ("", "-pedantic", "-pedantic-errors", "-Werror", "-Werror=c11-extensions",
                 "-Werror=c23-extensions", "-Wno-c11-extensions", "-Wno-c23-extensions",
                 "-Werror -Wno-error=c23-extensions", "-Wfatal-errors", "-w")
PAIR_COMMAND_LINES = ("", "-pedantic", "-Werror", "-Wno-c23-extensions")
LAYOUTS = ("plain", "pushed-and-popped", "inside-push")

# Units outside the table, or with pragmas for other groups only, whose
# output must be main's: (name, mode, options, source).
MAIN_CASES = [
    ("ellipsis-ignored-c23", "c17", "-pedantic-errors",
     '#pragma clang diagnostic ignored "-Wc23-extensions"\nint f(...) { return 1; }\n'),
    ("ellipsis-warning-c23", "c17", "-pedantic-errors",
     '#pragma clang diagnostic warning "-Wc23-extensions"\nint f(...) { return 1; }\n'),
    ("bitint-error-c23", "c17", "",
     '#pragma clang diagnostic error "-Wc23-extensions"\n_BitInt(9) x;\n'),
    ("bitint-error-c23-pedantic", "c17", "-pedantic",
     '#pragma clang diagnostic error "-Wc23-extensions"\n_BitInt(9) x;\n'),
    ("warning-directive-error-c23", "c17", "-pedantic",
     '#pragma clang diagnostic error "-Wc23-extensions"\n#warning hi\nint x;\n'),
    ("compound-storage-error-c23", "c17", "",
     '#pragma clang diagnostic error "-Wc23-extensions"\n'
     'void f(void) { int *p = (static int){1}; (void)p; }\n'),
]
OTHER_GROUPS = ("gnu-zero-variadic-macro-arguments", "variadic-macro-arguments-omitted", "gnu",
                "pedantic", "everything", "vla", "format", "c99-extensions")
for group in OTHER_GROUPS:
    for klass in ("ignored", "warning", "error"):
        for options in ("", "-pedantic", "-Werror=c23-extensions", "-pedantic-errors"):
            for standard in STANDARDS:
                MAIN_CASES.append((
                    f"other-{group}-{klass}", standard, options,
                    f'#pragma clang diagnostic {klass} "-W{group}"\n{BODY}'))

# The table's diagnostics and the groups Clang files each under, which
# `--membership` checks: (construct, mode, groups beyond -Weverything).
MEMBERSHIP = [
    ('_Static_assert(1, "x");', "c99", {"c11-extensions", "pedantic"}),
    ("_Alignas(4) int x;", "c99", {"c11-extensions", "pedantic"}),
    ("int x = _Alignof(int);", "c99", {"c11-extensions", "pedantic"}),
    ("_Noreturn void f(void);", "c99", {"c11-extensions", "pedantic"}),
    ("_Thread_local int x;", "c99", {"c11-extensions", "pedantic"}),
    ("int x = _Generic(1, int: 1, default: 0);", "c99", {"c11-extensions", "pedantic"}),
    ("_Atomic int x;", "c99", {"c11-extensions", "pedantic"}),
    ("struct s { struct { int i; }; };", "c99", {"c11-extensions", "pedantic"}),
    ("_Static_assert(1);", "c17", {"c23-extensions", "c2x-extensions"}),
    ("void f(void) { l: }", "c17", {"c23-extensions", "c2x-extensions"}),
    ("void f(void) { l: int x; (void)x; }", "c17", {"c23-extensions", "c2x-extensions"}),
    ("int f(int) { return 0; }", "c17", {"c23-extensions", "c2x-extensions"}),
    ("unsigned long long x = 1wb;", "c17", {"c23-extensions", "c2x-extensions"}),
    ("[[deprecated]] int x;", "c17", {"c23-extensions", "c2x-extensions", "pedantic"}),
    ("int x = {};", "c17", {"c23-extensions", "c2x-extensions", "pedantic"}),
    ("enum e : int { A };", "c17", {"c23-extensions", "c2x-extensions", "pedantic"}),
    ("int x = 0b101;", "c17", {"c23-extensions", "c2x-extensions", "pedantic"}),
    ("#define V(x, ...) x\nint x = V(0);", "c17",
     {"c23-extensions", "c2x-extensions", "pedantic", "gnu",
      "gnu-zero-variadic-macro-arguments", "variadic-macro-arguments-omitted"}),
    # Not in the table: Clang files these elsewhere.
    ("_BitInt(9) x;", "c17", {"pedantic", "bit-int-extension"}),
]
CANDIDATES = ("c11-extensions", "c23-extensions", "c2x-extensions", "c2y-extensions", "pedantic",
              "gnu", "gnu-zero-variadic-macro-arguments", "variadic-macro-arguments-omitted",
              "bit-int-extension")


def pragma(klass, group):
    return f'#pragma clang diagnostic {klass} "-W{group}"\n'


def c2y_cases():
    """(mode, command line, layout, pragma) for the C2y matrices."""
    for command_line in C2Y_COMMAND_LINES:
        for layout in LAYOUTS:
            for klass in ("ignored", "warning", "error"):
                for group in C2Y_GROUPS:
                    yield command_line, layout, f"{klass}:{group}"


def source(layout, pragmas, body=BODY):
    """The unit for a layout: the pragmas placed around the body, which ends
    with one more C23 extension after any `pop`."""
    push, pop = "#pragma clang diagnostic push\n", "#pragma clang diagnostic pop\n"
    head, tail = {
        "plain": (pragmas, ""),
        "pushed-and-popped": (push + pragmas + pop, ""),
        "inside-push": (push + pragmas, pop),
    }[layout]
    return head + body + tail + "_Static_assert(2);\n"


def cases():
    """(mode, command line, layout, pragmas as `class:group` joined by `,`)."""
    for standard in STANDARDS:
        for command_line in COMMAND_LINES:
            for layout in LAYOUTS:
                for klass in CLASSES:
                    for group in REVISION_GROUPS:
                        yield standard, command_line, layout, f"{klass}:{group}"
        for command_line in PAIR_COMMAND_LINES:
            for klass in ("ignored", "warning", "error"):
                for group in REVISION_GROUPS:
                    for other_class in ("ignored", "warning", "error"):
                        for other in OTHER_PAIRED + tuple(g for g in REVISION_GROUPS if g != group):
                            first, second = f"{klass}:{group}", f"{other_class}:{other}"
                            yield standard, command_line, "plain", f"{first},{second}"
                            yield standard, command_line, "plain", f"{second},{first}"


def pragmas_of(spec):
    return "".join(pragma(*item.split(":")) for item in spec.split(","))


def run(compiler, arguments, text, directory):
    path = Path(directory) / "input.c"
    path.write_text(text)
    return subprocess.run([*compiler, *arguments, "-fsyntax-only", "input.c"],
                          capture_output=True, text=True, check=False, cwd=directory,
                          env={"PATH": "/usr/bin:/bin", "NO_COLOR": "1"})


# The tags of the table's diagnostics, which the matrix compares; the other
# diagnostics of a unit (the warnings `-Weverything` turns on, Clang's
# `-Wpre-c11-compat`) are left out.
TABLE_FLAGS = ("-Wc11-extensions", "-Wc23-extensions", "-Wvariadic-macro-arguments-omitted")


def reported(compiler, arguments, text, directory, table_flags=TABLE_FLAGS):
    """Each of the table's diagnostics as `line:severity`, in the order
    printed; `SKIP` where another diagnostic is the fatal error that stops
    the unit."""
    done = run(compiler, arguments, text, directory)
    found = []
    for line, severity, flags in re.findall(
            r"^input\.c:(\d+):\d+: (warning|error|fatal error):.*?(?:\[([^]]*)\])?$",
            done.stderr, re.MULTILINE):
        if not any(flag in flags.split(",") for flag in table_flags):
            if severity == "fatal error":
                return ["SKIP"]
            continue
        found.append(f"{line}:{severity.replace(' ', '-')}")
    return found


def membership(clang):
    failures = 0
    with tempfile.TemporaryDirectory() as directory:
        for construct, standard, expected in MEMBERSHIP:
            promoted = set()
            for group in CANDIDATES:
                done = run([clang], [f"-std={standard}", "-pedantic", f"-Werror={group}"],
                           construct + "\n", directory)
                if re.search(r"^input\.c:\d+:\d+: error:", done.stderr, re.MULTILINE):
                    promoted.add(group)
            state = "ok" if promoted == expected else "DIFFERS"
            failures += promoted != expected
            print(f"{state}: {construct!r} ({standard}): {sorted(promoted)}")
    return 1 if failures else 0


def known(bcc, check):
    """The cases where bcc's diagnostics differ from Clang's as a set, each
    with bcc's: only a fatal error may differ, because bcc reports the
    diagnostics of token conversion (a `_BitInt` literal suffix) before the
    parser's of earlier lines and stops at the first fatal one it reports;
    any other difference is a failure here."""
    lines, wrong = [], []
    cases = CLANG_FIXTURE.read_text().splitlines()[1:]
    with tempfile.TemporaryDirectory() as directory:
        for case in cases:
            standard, command_line, layout, spec, wanted = case.split("|")
            if wanted == "SKIP":
                continue
            found = reported([bcc, "--clang-mode", "-nostdlibinc", "-ferror-limit=0"],
                             [f"-std={standard}", *command_line.split()],
                             source(layout, pragmas_of(spec)), directory)
            if sorted(found) == sorted(wanted.split()):
                continue
            if "fatal-error" not in wanted:
                wrong.append(f"{case} -> {' '.join(found)}")
                continue
            lines.append("|".join([standard, command_line, layout, spec, " ".join(found)]))
    if wrong:
        print("\n".join(wrong))
        sys.exit(f"{len(wrong)} cases differ from Clang in more than the fatal error's place")
    write(KNOWN_FIXTURE, lines, check)
    return 0


def encode(text):
    """`text` on one fixture line: `\\`, `\n` and `|` escaped as `\\\\`,
    `\\n` and `\\p`."""
    return text.replace("\\", "\\\\").replace("\n", "\\n").replace("|", "\\p")


def write(path, lines, check):
    text = "\n".join(lines) + "\n"
    if check:
        if path.read_text() != text:
            sys.exit(f"{path} is stale; rerun without --check")
        print(f"{path.name} is up to date")
        return
    path.write_text(text)
    print(f"wrote {len(lines)} lines to {path}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--clang")
    parser.add_argument("--main", help="bcc built from main, for the unchanged cases")
    parser.add_argument("--membership", action="store_true")
    parser.add_argument("--known", metavar="BCC",
                        help="record the cases where BCC stops at another fatal error than "
                             "Clang, which bcc's reporter orders by phase")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.membership:
        return membership(args.clang)
    if args.known:
        return known(args.known, args.check)
    with tempfile.TemporaryDirectory() as directory:
        if args.clang:
            lines = [f"#body {encode(BODY)}"]
            for standard, command_line, layout, spec in cases():
                # Clang stops after 20 errors by default; bcc reports them all.
                arguments = [f"-std={standard}", "-ferror-limit=0", *command_line.split()]
                found = reported([args.clang], arguments, source(layout, pragmas_of(spec)),
                                 directory)
                lines.append("|".join([standard, command_line, layout, spec, " ".join(found)]))
            write(CLANG_FIXTURE, lines, args.check)
            for path, standard, body in ((C2Y_FIXTURE, "gnu23", C2Y_BODY),
                                         (PRE_C2Y_FIXTURE, "c2y", PRE_C2Y_BODY)):
                lines = [f"#body {encode(body)}"]
                for command_line, layout, spec in c2y_cases():
                    arguments = [f"-std={standard}", "-ferror-limit=0", *command_line.split()]
                    found = reported([args.clang], arguments,
                                     source(layout, pragmas_of(spec), body), directory, C2Y_FLAGS)
                    lines.append("|".join([standard, command_line, layout, spec, " ".join(found)]))
                write(path, lines, args.check)
        if args.main:
            lines = []
            for name, standard, options, text in MAIN_CASES:
                # As `other_pragmas_match_main` runs them: without the
                # error limit, which a unit of 20 or more errors reaches.
                done = run([args.main, "--clang-mode", "-nostdlibinc"],
                           [f"-std={standard}", "-ferror-limit=0", *options.split()], text,
                           directory)
                lines.append("|".join([name, standard, options, encode(text),
                                       str(done.returncode), encode(done.stderr)]))
            write(MAIN_FIXTURE, lines, args.check)
    return 0


if __name__ == "__main__":
    sys.exit(main())
