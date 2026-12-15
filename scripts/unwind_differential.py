#!/usr/bin/env python3
"""Differential test of cleanups that run while an exception unwinds.

Each seed makes one C program built with `-fexceptions`: `main` calls a
barrier function, which calls a chain of generated functions down to a
thrower. Every function of the chain keeps variables with `cleanup`
attributes in nested scopes, loops, scopes left early by `break`,
`continue` and `goto`, several to a scope, of `int`, `long` and structure
types, and calls the next function from somewhere inside them, with
`int`, `long`, register-class and memory-class structure arguments,
sometimes variadically, sometimes through an `always_inline` or small
`static` function the optimizers inline, from frames with a variable
length array or an `alloca` block. Each cleanup prints its variable, so
the output is the log of the cleanups in the order they ran, normal exits
included. Frames also keep a dozen values live across a call, pass an
over-aligned structure by value (which realigns the caller's stack), nest
scopes eight deep, and the call that unwinds passes stack arguments.

The thrower unwinds in one of three ways:

- `_Unwind_ForcedUnwind` with a stop function that lets every frame run its
  cleanups until the barrier's cleanup has run, and then ends the unwind by
  `longjmp` back to `main` or by `exit`;
- the same, where one cleanup of the chain calls `exit` itself, as GCC's
  `cleanup-5.c` does, so the frames above it run none;
- `_Unwind_RaiseException`, which with only C frames finds no handler and
  returns `_URC_END_OF_STACK` without running a cleanup; the program goes on
  and leaves every scope normally.

The stop function prints nothing per frame: how many frames it sees
depends on inlining. The reference is the host GCC's build at `-O0`; GCC
at `-O2` and the pinned Clang at `-O0` and `-O2` are oracles too, and bcc's
LLVM arm (each optimizer setting, both identities, with and without the
stack protector), its native arm (with and without `--opt=bcc`, through
the bundled assembler and as direct objects, with the stack protector,
`-fPIC`, `-fno-pie` and GCC's identity) and its interpreter (with and
without `--opt=bcc`) must print what the reference prints and exit with its
status.

    python3 scripts/unwind_differential.py --bcc <bcc-rust> --output <dir> \\
        --count 2000 --seed 1 [--clang <clang>] [--arms B0,B1,...]

Linux x86-64 only: the programs run on the host.
"""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import random
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"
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
    "A3": ["--opt=bcc", "--llvm-opt=O2"],
    "A1-gcc": ["--compiler-identity=gcc", "--opt=bcc"],
    "A0-ssp": ["--llvm-opt=O0", "-fstack-protector-all"],
    "I0": ["--interpret"],
    "I1": ["--interpret", "--opt=bcc"],
    "B0": ["--backend=native"],
    "B1": ["--backend=native", "--opt=bcc"],
    "B0-obj": ["--backend=native", "--native-object"],
    "B1-obj": ["--backend=native", "--opt=bcc", "--native-object"],
    "B1-ssp": ["--backend=native", "--opt=bcc", "-fstack-protector-all"],
    "B1-pic": ["--backend=native", "--opt=bcc", "-fPIC"],
    "B0-nopie": ["--backend=native", "-fno-pie", "-no-pie"],
    "B1-gcc": ["--backend=native", "--compiler-identity=gcc", "--opt=bcc"],
}

PRELUDE = """\
#include <unwind.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct P { int x, y; };
struct S { long a, b, c; };
struct Q { long q[4]; } __attribute__((aligned(32)));

static jmp_buf env;
static int barrier_done;

static void note(int tag, long v) { printf("c%d %ld\\n", tag, v); }
static void cl_int(int *p) { note(1, *p); }
static void cl_long(long *p) { note(2, *p); }
static void cl_p(struct P *p) { note(3, p->x * 3 + p->y); }
static void cl_s(struct S *p) { note(4, p->a + p->b * 3 + p->c * 7); }
static void cl_exit(int *p) { note(5, *p); fflush(stdout); exit(*p & 63); }
static void cl_barrier(int *p) { note(9, *p); barrier_done = 1; }

static struct P make_p(int a) { struct P p = { a, a + 1 }; return p; }
static struct S make_s(long a) { struct S s = { a, a * 2, a * 3 }; return s; }
/* A stack argument aligned to 32 bytes: its caller realigns `%rsp`. */
static __attribute__((noinline)) long qsum(struct Q q) { return q.q[0] + q.q[3]; }
static long vsum(int n, ...) {
    va_list ap;
    long t = 0;
    va_start(ap, n);
    for (int i = 0; i < n; i++)
        t += va_arg(ap, long);
    va_end(ap);
    return t;
}
"""

STOP = """\
static _Unwind_Reason_Code stop(int version, _Unwind_Action actions,
                                _Unwind_Exception_Class cls, struct _Unwind_Exception *e,
                                struct _Unwind_Context *context, void *arg) {
    (void) version; (void) cls; (void) e; (void) context; (void) arg;
    if (actions & _UA_END_OF_STACK) {
        printf("end of stack\\n");
        exit(2);
    }
    if (barrier_done) {
        printf("stopped\\n");
        %s
    }
    return _URC_NO_REASON;
}
"""


class Program:
    """The program of one seed; `source()` gives its text and `facts` what
    the generator chose."""

    def __init__(self, seed):
        self.random = random.Random(seed)
        self.seed = seed
        self.counter = 0
        self.lines = []
        mode = self.random.choice(["forced", "forced", "forced-exit", "raise"])
        ending = self.random.choice(["longjmp", "exit"])
        depth = self.random.randint(1, 5)
        self.facts = {"seed": seed, "mode": mode, "ending": ending, "depth": depth,
                      "shapes": []}
        # Which functions of the chain take variable arguments.
        self.variadic = [False] + [self.random.random() < 0.25 for _ in range(depth)]

    def fresh(self):
        self.counter += 1
        return self.counter

    def cleanup_decl(self, scope_value):
        """A declaration of a variable with a cleanup, of a random type."""
        kind = self.random.choice(["int", "int", "long", "p", "s"])
        name = f"v{self.fresh()}"
        if kind == "int":
            return f"int {name} __attribute__((cleanup(cl_int))) = {scope_value};"
        if kind == "long":
            return f"long {name} __attribute__((cleanup(cl_long))) = (long) {scope_value} * 1000;"
        if kind == "p":
            return f"struct P {name} __attribute__((cleanup(cl_p))) = make_p({scope_value});"
        return f"struct S {name} __attribute__((cleanup(cl_s))) = make_s({scope_value});"

    def filler(self, indent, value):
        """Statements before or after the call: cleanups that run normally,
        possibly left early."""
        pad = " " * indent
        shape = self.random.choice(["none", "block", "loop", "goto", "vla", "alloca", "live",
                                    "aligned"])
        self.facts["shapes"].append(shape)
        if shape == "block":
            return [f"{pad}{{", f"{pad}    {self.cleanup_decl(value + ' + 100')}", f"{pad}}}"]
        if shape == "loop":
            label = self.fresh()
            return [f"{pad}for (int i{label} = 0; i{label} < 3; i{label}++) {{",
                    f"{pad}    {self.cleanup_decl(f'i{label} + {value}')}",
                    f"{pad}    if (i{label} == 1) continue;",
                    f"{pad}    if (i{label} == 2) break;",
                    f"{pad}}}"]
        if shape == "goto":
            label = self.fresh()
            return [f"{pad}{{",
                    f"{pad}    {self.cleanup_decl(value + ' + 200')}",
                    f"{pad}    if ({value} >= 0) goto out{label};",
                    f"{pad}    note(0, -1);",
                    f"{pad}}}",
                    f"{pad}out{label}:;"]
        if shape == "vla":
            name = f"a{self.fresh()}"
            return [f"{pad}char {name}[({value}) % 7 + 2];",
                    f"{pad}{name}[0] = 1; {name}[1] = (char) {value};",
                    f"{pad}note(6, {name}[0] + {name}[1]);"]
        if shape == "live":
            # Many values live across a call that may unwind: the
            # allocator keeps them in callee-saved registers and slots.
            label = self.fresh()
            names = [f"k{label}_{i}" for i in range(12)]
            lines = [f"{pad}long {name} = (long) ({value}) * {i + 3} + {i};"
                     for i, name in enumerate(names)]
            lines.append(f"{pad}note(8, (long) vsum(2, (long) {value}, 1L));")
            lines.append(f"{pad}note(8, {' + '.join(names)});")
            return lines
        if shape == "aligned":
            label = self.fresh()
            return [f"{pad}struct Q q{label} = {{{{ {value}, 1, 2, 3 }}}};",
                    f"{pad}note(10, qsum(q{label}));"]
        if shape == "alloca":
            name = f"m{self.fresh()}"
            return [f"{pad}char *{name} = __builtin_alloca(({value}) % 64 + 8);",
                    f"{pad}{name}[0] = 2;",
                    f"{pad}note(7, {name}[0]);"]
        return []

    def call(self, level, depth):
        """The call of the next function down the chain from `level`."""
        if level == depth:
            # Stack arguments at the guarded call.
            return "thrower(a, 1, 2, 3, 4, 5, 6, 7, 8);"
        kind = self.random.choice(["plain", "plain", "struct", "result"])
        callee = f"f{level + 1}"
        if self.variadic[level + 1]:
            return f"{callee}(a + 1, make_p(a), make_s(a), 2, (long) a, 5L);"
        if kind == "struct":
            return f"{callee}(a + 1, make_p(a), make_s(a), 0);"
        if kind == "result":
            return f"a += {callee}(a + 1, make_p(a), make_s(a), (int) vsum(2, 1L, 2L));"
        return f"{callee}(a + 1, make_p(a), make_s(a), a);"

    def function(self, level, depth):
        """`f<level>`: cleanups in nested scopes around the call of the next
        function."""
        variadic = self.variadic[level]
        inline = self.random.choice(["", "", "static ", "static inline ",
                                     "static inline __attribute__((always_inline)) "])
        # GCC cannot inline a function that takes variable arguments.
        if variadic and "always_inline" in inline:
            inline = "static "
        params = "int a, struct P p, struct S s, int n" + (", ..." if variadic else "")
        lines = [f"{inline or 'static '}int f{level}({params}) {{"]
        lines.append("    a += p.x + (int) s.b;")
        if variadic:
            lines += ["    va_list ap;", "    va_start(ap, n);",
                      "    for (int k = 0; k < n; k++) a += (int) va_arg(ap, long);",
                      "    va_end(ap);"]
        lines += self.filler(4, "a")
        nesting = 8 if self.random.random() < 0.1 else self.random.randint(0, 3)
        indent = 4
        for _ in range(nesting):
            for _ in range(self.random.randint(1, 2)):
                lines.append(" " * indent + self.cleanup_decl("a"))
            if self.random.random() < 0.3:
                lines.append(" " * indent + "int t = a;")
                lines.append(" " * indent + "while (t-- > a - 1) {")
            else:
                lines.append(" " * indent + "{")
            indent += 4
            lines += self.filler(indent, "a")
        if self.facts["mode"] == "forced-exit" and level == max(1, depth - 1):
            lines.append(" " * indent + f"int e{level} __attribute__((cleanup(cl_exit))) = a;")
        lines.append(" " * indent + self.call(level, depth))
        lines += self.filler(indent, "a")
        for _ in range(nesting):
            indent -= 4
            lines.append(" " * indent + "}")
        lines.append("    return a;")
        lines.append("}")
        return lines

    def source(self):
        depth = self.facts["depth"]
        ending = "longjmp(env, 1);" if self.facts["ending"] == "longjmp" else \
            "fflush(stdout); exit(7);"
        parts = [PRELUDE, STOP % ending]
        if self.facts["mode"] == "raise":
            thrower = """\
static void thrower(long a, long b, long c, long d, long e1, long f, long g, long h, long i) {
    struct _Unwind_Exception *e = calloc(1, sizeof *e);
    note(11, a + b + c + d + e1 + f + g + h + i);
    printf("raise %d\\n", (int) _Unwind_RaiseException(e));
    free(e);
}
"""
        else:
            thrower = """\
static void thrower(long a, long b, long c, long d, long e1, long f, long g, long h, long i) {
    struct _Unwind_Exception *e = calloc(1, sizeof *e);
    note(11, a + b + c + d + e1 + f + g + h + i);
    _Unwind_ForcedUnwind(e, stop, 0);
    printf("forced unwind returned\\n");
    exit(3);
}
"""
        parts.append(thrower)
        functions = [self.function(level, depth) for level in range(1, depth + 1)]
        # Each function is defined before the one that calls it.
        for lines in reversed(functions):
            parts.append("\n".join(lines) + "\n")
        first = "2, 1L, 2L" if self.variadic[1] else "0"
        parts.append(BARRIER % first)
        parts.append("""\
int main(void) {
    if (setjmp(env) == 0) {
        barrier();
        printf("barrier returned\\n");
    } else {
        printf("jumped\\n");
    }
    return 0;
}
""")
        return "\n".join(parts)


BARRIER = """\
static void barrier(void) {
    int b __attribute__((cleanup(cl_barrier))) = 42;
    f1(1, make_p(1), make_s(1), %s);
}
"""


def run(command, timeout=120):
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=timeout)
        return done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired:
        return "timeout", "", ""


def last_line(text):
    lines = text.strip().splitlines()
    return lines[-1] if lines else ""


def outcome(executable):
    code, out, _ = run([str(executable)], timeout=30)
    return f"exit {code}\n{out}"


def one(bcc, clang, directory, seed, arms=None):
    """The row of `seed`: what the oracles and `arms` (all if `None`)
    printed. A finished row is kept in its directory, so a run stopped midway
    resumes there."""
    work = directory / f"seed-{seed}"
    done = work / "row.json"
    if done.exists():
        return json.loads(done.read_text())
    row = check(bcc, clang, work, seed, arms)
    done.write_text(json.dumps(row) + "\n")
    return row


def check(bcc, clang, work, seed, arms=None):
    program = Program(seed)
    work.mkdir(parents=True, exist_ok=True)
    source = work / "unwind.c"
    source.write_text(program.source())
    row = dict(program.facts, oracles={}, arms={})
    outputs = {}
    for name, command in ORACLES.items():
        if command[0] == "{clang}":
            if not clang:
                continue
            command = [clang, *command[1:]]
        executable = work / f"{name}.exe"
        code, _, err = run([*command, "-fexceptions", "-w", str(source), "-o", str(executable)])
        if code != 0:
            row["oracles"][name] = "compile-error: " + last_line(err)
            continue
        outputs[name] = outcome(executable)
    reference = outputs.get(REFERENCE)
    row["reference"] = reference
    for name, output in outputs.items():
        row["oracles"][name] = "agree" if output == reference else "disagree"
    for arm, options in ARMS.items():
        if arms is not None and arm not in arms:
            continue
        if "--interpret" in options:
            code, out, err = run([bcc, str(source), f"--target={TARGET}", "-fexceptions",
                                  *options])
            if code not in (0, 2, 3, 5, 7) and not out:
                row["arms"][arm] = {"status": "error", "detail": last_line(err)}
                continue
            output = f"exit {code}\n{out}"
        else:
            executable = work / f"{arm}.exe"
            code, _, err = run([bcc, str(source), f"--target={TARGET}", "-fexceptions",
                                *options, "-o", str(executable)])
            if code != 0:
                row["arms"][arm] = {"status": "compile-error", "detail": last_line(err)}
                continue
            output = outcome(executable)
        entry = {"status": "pass" if output == reference else "wrong"}
        if entry["status"] != "pass":
            entry["detail"] = output[:400]
        row["arms"][arm] = entry
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bcc", required=True)
    parser.add_argument("--clang", help="the pinned Clang, an oracle besides GCC")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--count", type=int, default=200)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--arms", help="comma-separated arms to run (default: all of "
                        + ",".join(ARMS) + ")")
    args = parser.parse_args()
    arms = None
    if args.arms:
        arms = args.arms.split(",")
        unknown = [arm for arm in arms if arm not in ARMS]
        if unknown:
            parser.error(f"unknown arms: {unknown}")
    args.output.mkdir(parents=True, exist_ok=True)
    seeds = range(args.seed, args.seed + args.count)
    with ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(lambda seed: one(args.bcc, args.clang, args.output, seed, arms),
                             seeds))
    with open(args.output / "results.jsonl", "w") as out:
        for row in rows:
            out.write(json.dumps(row) + "\n")
    statuses = Counter()
    oracles = Counter()
    for row in rows:
        for arm, entry in row["arms"].items():
            statuses[(arm, entry["status"])] += 1
        for name, status in row["oracles"].items():
            oracles[(name, status.split(":")[0])] += 1
    summary = {
        "programs": len(rows),
        "modes": dict(Counter(row["mode"] for row in rows)),
        "endings": dict(Counter(row["ending"] for row in rows)),
        "shapes": dict(Counter(shape for row in rows for shape in row["shapes"])),
        "oracles": {f"{name} {status}": n for (name, status), n in sorted(oracles.items())},
        "statuses": {f"{arm} {status}": n for (arm, status), n in sorted(statuses.items())},
    }
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))
    wrong = [row["seed"] for row in rows
             if row["reference"] is None
             or any(entry["status"] != "pass" for entry in row["arms"].values())
             or any(status != "agree" for status in row["oracles"].values())]
    if wrong:
        print("programs with a disagreement or an error:", wrong[:50])
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
