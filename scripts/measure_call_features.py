"""Measure what Clang and GCC make of a direct call between functions of
different vector features.

For each signature (a `void`, `int`, pointer, small structure, vector of 16,
32 or 64 bytes, or a structure or union wrapping a vector of 32 or 64
bytes), each position (a named parameter, the result, or an argument among a
variadic callee's `...`), each feature (`avx2`, `avx512f`) and each pairing
of caller and callee features (callee only, both, caller only), this builds
the callee and the caller as two units under the pinned Clang and under GCC,
links them, runs the program and compares its output with the same program
built without features. It writes tests/fixtures/lowering/call-features.matrix,
one row per case:

    signature position feature pairing clang gcc

`clang` and `gcc` are `ok` (the compiler builds the call and the program
prints the right value), `wrong` (it builds the call and the program prints a
wrong value or crashes), `refused` (it does not compile the caller) or
`crashes` (it compiles the caller but not the callee: GCC 14 crashes on
`va_arg` of a record wrapping a vector in a function whose `target`
attribute turns AVX on).
The caller passes a global object, so no copy of the argument lies where a
callee that reads it from the stack would find it by chance.
`tests/integration/avx512.rs` compiles each row's caller with bcc under both
identities: bcc compiles a call exactly where the claimed compiler's build is
right.

The processor must have AVX512F. Usage: measure_call_features.py GCC
[GCC-FLAGS...], for example `x86_64-linux-gnu-gcc-14 -B<libexec>`; each
compiler writes assembly, which the pinned Clang assembles and links.
"""
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
CLANG = ROOT / "target/llvm/bin/clang"
OUT = ROOT / "tests/fixtures/lowering/call-features.matrix"
TYPES = {
    "void": "void",
    "int": "int",
    "pointer": "int *",
    "struct": "struct S",
    "v16": "V16",
    "v32": "V32",
    "v64": "V64",
    "s32": "struct S32",
    "s64": "struct S64",
    "u32": "union U32",
    "u64": "union U64",
}
# The lanes each type's value is made of, and the path to them.
LANES = {"v16": (4, "x"), "v32": (8, "x"), "v64": (16, "x"), "s32": (8, "x.v"),
         "s64": (16, "x.v"), "u32": (8, "x.v"), "u64": (16, "x.v")}
HEAD = ("struct S { int a, b; };\n"
        "typedef int V16 __attribute__((vector_size(16)));\n"
        "typedef int V32 __attribute__((vector_size(32)));\n"
        "typedef int V64 __attribute__((vector_size(64)));\n"
        "struct S32 { V32 v; };\nstruct S64 { V64 v; };\n"
        "union U32 { V32 v; int i; };\nunion U64 { V64 v; int i; };\n")
PAIRINGS = ("callee", "both", "caller")


def cases():
    for signature in TYPES:
        for position in ("parameter", "result", "variadic"):
            if signature == "void" and position != "result":
                continue
            for feature in ("avx2", "avx512f"):
                for pairing in PAIRINGS:
                    yield signature, position, feature, pairing


def declaration(signature, position, attribute):
    """The callee's declaration: `f` takes or returns the type."""
    ty = TYPES[signature]
    if position == "parameter":
        return f"{attribute}unsigned f({ty} x)"
    if position == "variadic":
        return f"{attribute}unsigned f(int n, ...)"
    if signature == "void":
        return f"{attribute}void f(int *o)"
    return f"{attribute}{ty} f(int s)"


def call(signature, position, attribute):
    """The caller `g`, which calls `f` once."""
    if position == "parameter":
        return f"{attribute}void g(unsigned *o) {{ *o = f(G); }}\n"
    if position == "variadic":
        return f"{attribute}void g(unsigned *o) {{ *o = f(1, G); }}\n"
    if signature == "void":
        return f"{attribute}void g(unsigned *o) {{ int k = 0; f(&k); *o = (unsigned)k; }}\n"
    return f"{attribute}void g(unsigned *o) {{ {TYPES[signature]} r = f(3); *o = hash(&r); }}\n"


def helpers(signature):
    """`make` fills an object of the type from a seed and `hash` reads one,
    both through pointers, so that no value crosses between functions of
    other features but in the call measured."""
    ty = TYPES[signature]
    if signature in ("void", "int"):
        return ("static void make(int *x, int s) { *x = s * 7 + 1; }\n"
                "static unsigned hash(const int *x) { return (unsigned)*x; }\n")
    if signature == "pointer":
        return ("static int cells[8];\n"
                "static void make(int **x, int s) { cells[s] = s * 5 + 1; *x = &cells[s]; }\n"
                "static unsigned hash(int *const *x) { return (unsigned)**x; }\n")
    if signature == "struct":
        return ("static void make(struct S *x, int s) { x->a = s; x->b = s * 3; }\n"
                "static unsigned hash(const struct S *x) { return (unsigned)(x->a * 31 + x->b); }\n")
    n, path = LANES[signature]
    path = path.replace("x", "(*x)")
    return (f"static void make({ty} *x, int s) {{ __builtin_memset(x, 0, sizeof *x); "
            f"for (int i = 0; i < {n}; i++) {path}[i] = s * 100 + i; }}\n"
            f"static unsigned hash(const {ty} *x) {{ unsigned h = 17; "
            f"for (int i = 0; i < {n}; i++) h = h * 31 + (unsigned){path}[i]; return h; }}\n")


def units(signature, position, feature, pairing):
    """The callee's unit and the caller's, with `pairing`'s attributes."""
    target = f'__attribute__((target("{feature}"))) '
    of_f = target if pairing in ("callee", "both") else ""
    of_g = target if pairing in ("caller", "both") else ""
    head = HEAD + helpers(signature)
    ty = TYPES[signature]
    if position == "parameter":
        body = "{ return hash(&x); }"
    elif position == "variadic":
        body = ("{ __builtin_va_list ap; __builtin_va_start(ap, n); "
                f"{ty} x = __builtin_va_arg(ap, {ty}); __builtin_va_end(ap); return hash(&x); }}")
    elif signature == "void":
        body = "{ *o = 42; }"
    else:
        body = f"{{ {ty} x; make(&x, s); return x; }}"
    callee = head + declaration(signature, position, of_f) + " " + body + "\n"
    global_object = "" if signature == "void" else f"{ty} G;\n"
    setup = "" if signature == "void" else "make(&G, 3); "
    caller = (head + global_object + declaration(signature, position, of_f) + ";\n"
              + call(signature, position, of_g)
              + "int printf(const char *, ...);\n"
              + f"int main(void) {{ unsigned o = 0; {setup}g(&o); printf(\"%u\\n\", o); return 0; }}\n")
    return callee, caller


def source(signature, position, feature, pairing):
    """The caller's unit: the callee's declaration and the call, which
    `tests/integration/avx512.rs` compiles."""
    return units(signature, position, feature, pairing)[1]


def outcome(compiler, signature, position, feature, pairing, directory):
    """`ok`, `wrong` or `refused` for `compiler` (a command) on the case."""
    def build(units, name):
        objects = []
        for side, text in zip(("caller", "callee"), reversed(units)):
            path = Path(directory) / f"{name}-{side}.c"
            path.write_text(text)
            assembly = path.with_suffix(".s")
            built = subprocess.run(compiler + ["-O1", "-w", "-S", "-o", str(assembly), str(path)],
                                   capture_output=True, text=True, check=False)
            if built.returncode:
                return side
            obj = path.with_suffix(".o")
            subprocess.run([str(CLANG), "-c", "-o", str(obj), str(assembly)], check=True)
            objects.append(str(obj))
        exe = Path(directory) / name
        subprocess.run([str(CLANG), "-fuse-ld=lld", *reversed(objects), "-o", str(exe)],
                       check=True)
        run = subprocess.run([str(exe)], capture_output=True, text=True, check=False)
        return run.stdout if run.returncode == 0 else f"crash {run.returncode}"
    want = build(units(signature, position, feature, "none"), "plain")
    # The featureless build is the expectation: it must compile and exit
    # zero, so a paired build that fails as it does is never "ok".
    if want in ("caller", "callee") or want.startswith("crash"):
        raise SystemExit(f"{compiler}: the featureless build of {signature} {position} "
                         f"{feature} fails: {want}")
    got = build(units(signature, position, feature, pairing), "paired")
    if got == "caller":
        return "refused"
    if got == "callee":
        return "crashes"
    return "ok" if got == want else "wrong"


def main(argv):
    if not argv:
        sys.exit(__doc__)
    rows = []
    with tempfile.TemporaryDirectory() as directory:
        for case in cases():
            clang = outcome([str(CLANG)], *case, directory)
            gcc = outcome(argv, *case, directory)
            rows.append(" ".join(case) + f" {clang} {gcc}")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("# signature position feature pairing clang gcc; measured by "
                   "scripts/measure_call_features.py\n" + "\n".join(rows) + "\n")
    print(len(rows), "rows")


if __name__ == "__main__":
    main(sys.argv[1:])
