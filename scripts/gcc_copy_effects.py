"""Record the effect of GCC 14's `copy` attribute, case by case.

Each case is a small program on x86-64 Linux with a `copy` whose effect is
observable: layout cases end in `int R<i> = <expression>;` globals (sizes,
alignments, offsets), whose values GCC 14's assembly (`-S`) gives; symbol
cases name `src`, `mid` and `dst`, whose section, binding, visibility,
alignment of at least 32 and constructor or destructor arrays the assembly
gives. The cases cover sources (a variable, a function, a variable of an
aligned, packed or pointer type, a typedef, `_Alignas`, a chain of
`copy`s, a source redeclared with or without its attribute, an argument
`x`, `&x`, `*p` or a cast) against destinations (a function, a variable, a
member in each position, a bit-field, a typedef, a structure definition,
a type position) and the attributes GCC copies.

`tests/fixtures/semantic/gcc-copy-effects.list` holds the cases with GCC
14's effect; `tests/integration/gcc_copy.rs` requires bcc's GCC identity to
give that effect or refuse the unit by name, case by case. `--write`
regenerates the file, `--check` compares it; both need a GCC 14 driver
(`--gcc`). GCC runs with `-fcf-protection=none`, so that a driver's default
does not decide `nocf_check`.
"""
import argparse
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "tests" / "fixtures" / "semantic" / "gcc-copy-effects.list"
OPTIONS = ["-std=gnu2x", "-O0", "-fcf-protection=none", "-w", "-S", "-o", "-"]

# Layout: sources of an alignment or packing, against destinations.
SOURCES = {
    "var_al32": "__attribute__((aligned(32))) int src;",
    "tag_al16": "struct __attribute__((aligned(16))) A {int i;}; struct A src;",
    "tag_packed": "struct __attribute__((packed)) P {char c; int i;}; struct P src;",
    "tag_pk_al2": "struct __attribute__((packed,aligned(2))) P {char c; int i;}; struct P src;",
    "ptr_tag_al16": "struct __attribute__((aligned(16))) A {int i;}; struct A *src;",
    "arr_tag_al16": "struct __attribute__((aligned(16))) A {int i;}; struct A src[4];",
    "typedef_int_al8": "typedef int I8 __attribute__((aligned(8))); I8 src;",
    "typedef_tag_al16": "struct __attribute__((aligned(16))) A {int i;}; typedef struct A TA; TA src;",
    "typedef_struct_al16": "typedef struct {int i;} __attribute__((aligned(16))) TA; TA src;",
    "natural_double": "struct N {double d;}; struct N src;",
    "tag_al16_var_al64": "struct __attribute__((aligned(16))) A {int i;}; struct A __attribute__((aligned(64))) src;",
    "alignas16": "_Alignas(16) int src;",
    "redecl_more": "extern int src __attribute__((aligned(16))); int src __attribute__((aligned(32)));",
    "redecl_plain": "__attribute__((aligned(32))) int src; int src;",
    "redecl_extern": "extern __attribute__((aligned(32))) int src; extern int src;",
    "chain": "__attribute__((aligned(32))) int a0; __attribute__((copy(a0))) int src;",
    "chain3": "__attribute__((aligned(32))) int a0; __attribute__((copy(a0))) int a1; __attribute__((copy(a1))) int src;",
    "enum_packed": "enum __attribute__((packed)) E {X}; enum E src;",
    "union_al8": "union __attribute__((aligned(8))) U {char c;}; union U src;",
    "aligned_noarg": "__attribute__((aligned)) char src;",
    "arr_al8": "__attribute__((aligned(8))) char src[3];",
    "vec16": "typedef int V __attribute__((vector_size(16))); V src;",
    "var_al4_tag_al16": "struct __attribute__((aligned(16))) A {int i;}; struct A __attribute__((aligned(4))) src;",
    "func_al64": "__attribute__((aligned(64))) void src(void);",
    "qual_tag_al16": "struct __attribute__((aligned(16))) A {int i;}; const volatile struct A src;",
    "atomic_tag_al16": "struct __attribute__((aligned(16))) A {int i;}; _Atomic struct A src;",
    "tag_after_al": "struct A {int i;} __attribute__((aligned(16))); struct A src;",
    "nested_member": "struct __attribute__((aligned(16))) A {int i;}; struct O {struct A a;} src;",
}
ARGUMENTS = {"name": "src", "addr": "&src", "deref": "*src", "cast": "(__typeof__(src) *)0"}
DESTINATIONS = {
    "var": ("__attribute__((copy(ARG))) char t;", ["sizeof(t)", "_Alignof(t)"]),
    "var_int": ("__attribute__((copy(ARG))) int t;", ["sizeof(t)", "_Alignof(t)"]),
    "var_double": ("__attribute__((copy(ARG))) double t;", ["sizeof(t)", "_Alignof(t)"]),
    "array_var": ("__attribute__((copy(ARG))) char t[3];", ["sizeof(t)", "_Alignof(t)"]),
    "var_after": ("char t __attribute__((copy(ARG)));", ["sizeof(t)", "_Alignof(t)"]),
    "member": ("struct T { char c; __attribute__((copy(ARG))) int m; };",
               ["sizeof(struct T)", "_Alignof(struct T)", "__builtin_offsetof(struct T, m)"]),
    "member_char": ("struct T { char c; __attribute__((copy(ARG))) char m; char d; };",
                    ["sizeof(struct T)", "_Alignof(struct T)", "__builtin_offsetof(struct T, m)"]),
    "member_after": ("struct T { char c; int m __attribute__((copy(ARG))); };",
                     ["sizeof(struct T)", "_Alignof(struct T)", "__builtin_offsetof(struct T, m)"]),
    "struct_def": ("struct __attribute__((copy(ARG))) T { char c; int i; };",
                   ["sizeof(struct T)", "_Alignof(struct T)", "__builtin_offsetof(struct T, i)"]),
    "struct_def_after": ("struct T { char c; int i; } __attribute__((copy(ARG)));",
                         ["sizeof(struct T)", "_Alignof(struct T)", "__builtin_offsetof(struct T, i)"]),
    "typedef": ("typedef char T __attribute__((copy(ARG)));", ["sizeof(T)", "_Alignof(T)"]),
    "bitfield": ("struct T { char c; __attribute__((copy(ARG))) int m:3; };", ["sizeof(struct T)", "_Alignof(struct T)"]),
}
# Type positions, where GCC ignores `copy` without a word.
TYPE_POSITIONS = {
    "tp_specifier": ("int [[gnu::copy(ARG)]] t;",
                     ["sizeof(t)", "_Alignof(t)"]),
    "tp_typedef_name": ("typedef int T1; T1 [[gnu::copy(ARG)]] t;", ["sizeof(t)", "_Alignof(t)"]),
    "tp_array": ("int t[2] [[gnu::copy(ARG)]];", ["sizeof(t)", "_Alignof(t)"]),
    "tp_member": ("struct S { int [[gnu::copy(ARG)]] m; char c; } t;", ["sizeof(t)", "_Alignof(t)"]),
    "tp_type_name": ("int t = sizeof(int __attribute__((copy(ARG))));", ["t"]),
}
# Symbols: attributes on a function or a variable `src`, copied.
FUNCTION_ATTRIBUTES = {
    "section": '__attribute__((section(".xs")))', "aligned": "__attribute__((aligned(64)))",
    "ctor": "__attribute__((constructor))", "dtor": "__attribute__((destructor))",
    "ctor_prio": "__attribute__((constructor(200)))", "used": "__attribute__((used))",
    "weak": "__attribute__((weak))", "visibility": '__attribute__((visibility("hidden")))',
    "noreturn": "__attribute__((noreturn))", "cold": "__attribute__((cold))", "hot": "__attribute__((hot))",
    "noinline": "__attribute__((noinline))", "naked": "__attribute__((naked))", "ms_abi": "__attribute__((ms_abi))",
    "sysv_abi": "__attribute__((sysv_abi))", "target_avx2": '__attribute__((target("avx2")))',
    "optimize": '__attribute__((optimize("O2")))', "patchable": "__attribute__((patchable_function_entry(3)))",
    "retain": "__attribute__((retain, used))", "no_reorder": "__attribute__((no_reorder))",
    "zero_regs": '__attribute__((zero_call_used_regs("all")))', "stack_protect": "__attribute__((stack_protect))",
    "no_split_stack": "__attribute__((no_split_stack))", "no_caller_saved": "__attribute__((no_caller_saved_registers))",
    "no_callee_saved": "__attribute__((no_callee_saved_registers))", "regparm": "__attribute__((regparm(2)))",
    "nocf": "__attribute__((nocf_check))", "warn_unused_result": "__attribute__((warn_unused_result))",
    "nonnull": "__attribute__((nonnull))", "format": "__attribute__((format(printf,1,2)))",
    "malloc": "__attribute__((malloc))", "alloc_size": "__attribute__((alloc_size(1)))",
    "const": "__attribute__((const))", "pure": "__attribute__((pure))",
    "returns_twice": "__attribute__((returns_twice))", "error": '__attribute__((error("bad")))',
    "deprecated": "__attribute__((deprecated))", "strub_at": '__attribute__((strub("at-calls")))',
    "strub_int": '__attribute__((strub("internal")))', "section_aligned": '__attribute__((section(".xs"), aligned(32)))',
}
SIGNATURES = {"format": "int %s(const char *f, ...)", "alloc_size": "void *%s(int n)", "malloc": "void *%s(int n)",
              "nonnull": "int %s(int *p)", "ctor": "void %s(void)", "dtor": "void %s(void)", "ctor_prio": "void %s(void)"}
BODIES = {"format": "{ return 0; }", "alloc_size": "{ static char b[64]; return b; }",
          "malloc": "{ static char b[64]; return b; }", "nonnull": "{ return *p; }", "noreturn": "{ for (;;); }",
          "naked": '{ __asm__("ret"); }', "error": "{ return 0; }", "returns_twice": "{ return 0; }",
          "ctor": "{ }", "dtor": "{ }", "ctor_prio": "{ }"}
VARIABLE_ATTRIBUTES = {
    "section": '__attribute__((section(".xs")))', "aligned": "__attribute__((aligned(64)))",
    "used": "__attribute__((used))", "weak": "__attribute__((weak))",
    "visibility": '__attribute__((visibility("hidden")))', "common": "__attribute__((common))",
    "nocommon": "__attribute__((nocommon))", "noinit": "__attribute__((noinit))",
    "retain": "__attribute__((retain, used))", "unused": "__attribute__((unused))",
    "deprecated": "__attribute__((deprecated))", "no_reorder": "__attribute__((no_reorder))",
    "persistent": "__attribute__((persistent))", "strub": "__attribute__((strub))",
}


def layout_cases():
    cases = {}
    for source_name, source in SOURCES.items():
        for argument_name, argument in ARGUMENTS.items():
            if argument_name == "deref" and source_name != "ptr_tag_al16":
                continue
            if argument_name == "cast" and source_name not in ("tag_pk_al2", "tag_al16"):
                continue
            if argument_name == "addr" and source_name not in ("var_al32", "tag_pk_al2", "chain", "func_al64"):
                continue
            for destination_name, (destination, expressions) in DESTINATIONS.items():
                body = source + "\n" + destination.replace("ARG", argument) + "\n"
                for index, expression in enumerate(expressions):
                    body += f"int R{index} = {expression};\n"
                cases[f"layout.{source_name}.{argument_name}.{destination_name}"] = body
    for position, (destination, expressions) in TYPE_POSITIONS.items():
        body = "__attribute__((aligned(32))) int src;\n" + destination.replace("ARG", "src") + "\n"
        for index, expression in enumerate(expressions):
            body += f"int R{index} = {expression};\n"
        cases[f"silent.{position}"] = body
    return cases


def symbol_cases():
    cases = {}
    for name, attribute in FUNCTION_ATTRIBUTES.items():
        signature = SIGNATURES.get(name, "int %s(int x)")
        body = BODIES.get(name, "{ return x + 1; }" if "(int x)" in signature else "{ return 0; }")
        source = f"{attribute} {signature % 'src'};\n{signature % 'src'} {body}\n"
        cases[f"symbol.function.{name}"] = (
            source + f"__attribute__((copy(src))) {signature % 'dst'};\n{signature % 'dst'} {body}\n")
        cases[f"symbol.function_chain.{name}"] = (
            source + f"__attribute__((copy(src))) {signature % 'mid'};\n"
            f"__attribute__((copy(mid))) {signature % 'dst'};\n{signature % 'dst'} {body}\n")
        cases[f"symbol.function_address.{name}"] = (
            source + f"__attribute__((copy(&src))) {signature % 'dst'};\n{signature % 'dst'} {body}\n")
        cases[f"symbol.function_defined.{name}"] = (
            f"{attribute} {signature % 'src'} {body}\n"
            f"__attribute__((copy(src))) {signature % 'dst'} {body}\n")
    for name, attribute in VARIABLE_ATTRIBUTES.items():
        uninitialized = name in ("common", "nocommon", "noinit")
        source = f"{attribute} int src{'' if uninitialized else ' = 1'};\n"
        destination = "int dst" + ("" if uninitialized else " = 2")
        cases[f"symbol.variable.{name}"] = (
            source + f"__attribute__((copy(src))) {destination};\nint use(void) {{ return dst; }}\n")
        cases[f"symbol.variable_chain.{name}"] = (
            source + f"__attribute__((copy(src))) int mid{'' if uninitialized else ' = 3'};\n"
            f"__attribute__((copy(mid))) {destination};\n")
        cases[f"symbol.variable_static.{name}"] = (
            source + "static __attribute__((copy(src))) int dst = 2;\nint *use(void) { return &dst; }\n")
        cases[f"symbol.variable_redeclared.{name}"] = (
            f"extern {attribute} int src;\nint src{'' if uninitialized else ' = 1'};\n"
            f"__attribute__((copy(src))) {destination};\n")
    return cases


def layout_values(assembly, count):
    """The `R<i>` globals' values in GCC's or bcc's assembly."""
    values = []
    for index in range(count):
        match = re.search(rf"^R{index}:\n\s*\.(?:long|4byte)\s+(-?\d+)", assembly, re.M)
        data = re.search(rf"^R{index}:\n\s*\.byte\s+([0-9, ]+)$", assembly, re.M)
        zero = re.search(rf"^R{index}:\n\s*\.zero\s+4", assembly, re.M)
        if match:
            values.append(int(match.group(1)))
        elif data:
            values.append(int.from_bytes(bytes(int(byte) for byte in data.group(1).split(",")), "little", signed=True))
        elif zero:
            values.append(0)
        else:
            return None
    return values


def symbol_facts(assembly):
    """For the copies `mid` and `dst`: the section each is defined in (or
    `COMMON`), its binding and visibility, whether it is aligned to 32
    bytes or more, and the constructor and destructor arrays naming it."""
    section, align = ".text", 1
    facts = {name: {"bind": "LOCAL", "vis": "DEFAULT"} for name in ("src", "mid", "dst")}
    arrays = []
    for line in assembly.splitlines():
        line = line.strip()
        directive = line.split(None, 1)
        if not directive:
            continue
        word, rest = directive[0], (directive[1] if len(directive) > 1 else "")
        if word in (".text", ".data", ".bss"):
            section, align = word, 1
        elif word == ".section":
            section, align = rest.split(",")[0].strip(), 1
        elif word in (".align", ".balign"):
            align = int(rest.split(",")[0], 0)
        elif word == ".p2align":
            align = 1 << int(rest.split(",")[0], 0)
        elif word in (".globl", ".global") and rest in facts:
            facts[rest]["bind"] = "GLOBAL"
        elif word == ".weak" and rest in facts:
            facts[rest]["bind"] = "WEAK"
        elif word in (".hidden", ".internal") and rest in facts:
            facts[rest]["vis"] = "HIDDEN"
        elif word == ".comm":
            name, *fields = [part.strip() for part in rest.split(",")]
            if name in facts:
                facts[name]["section"] = "COMMON"
                facts[name]["align32"] = len(fields) > 1 and int(fields[1], 0) >= 32
        elif word in (".quad", ".8byte") and rest in facts and ("init_array" in section or "fini_array" in section):
            # A priority's digits, which the linker reads as a number.
            array = re.sub(r"\.0*(\d+)$", r".\1", section)
            arrays.append(f"{array}:{rest}")
        elif line.endswith(":") and line[:-1] in facts:
            name = line[:-1]
            base = re.sub(r"^\.(text|data|bss|rodata)\..*$", r".\1", section)
            facts[name]["section"] = base
            facts[name]["align32"] = align >= 32
    rows = []
    # The copies only: what `src` itself gets is no `copy`'s.
    for name, fact in facts.items():
        if name != "src" and "section" in fact:
            rows.append(f"{name} {fact['section']} {fact['bind']} {fact['vis']} align32={int(fact['align32'])}")
    rows.extend(f"array {entry}" for entry in sorted(set(arrays)) if not entry.endswith(":src"))
    return rows


def measure(item):
    name, source = item
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "case.c"
        path.write_text(source)
        result = subprocess.run([ARGS.gcc, *OPTIONS, str(path)], capture_output=True, text=True)
    if result.returncode != 0:
        return name, source, None
    if name.startswith("symbol."):
        return name, source, symbol_facts(result.stdout)
    count = len(re.findall(r"^int R\d+ = ", source, re.M)) or len(re.findall(r"^int R\d+;", source, re.M))
    values = layout_values(result.stdout, count)
    return name, source, None if values is None else ["values " + " ".join(map(str, values))]


def render():
    cases = {**layout_cases(), **symbol_cases()}
    with ThreadPoolExecutor(8) as executor:
        results = list(executor.map(measure, sorted(cases.items())))
    text = ""
    for name, source, expectation in results:
        # A case GCC rejects tests nothing about `copy`.
        if expectation is None:
            continue
        text += f"=== {name}\n{source}--- gcc\n" + "".join(f"{row}\n" for row in expectation)
    return text


def main():
    global ARGS
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    parser.add_argument("--gcc", required=True, help="a GCC 14 driver for x86-64 Linux")
    ARGS = parser.parse_args()
    header = ("# GCC 14's effect of `copy`, case by case, from scripts/gcc_copy_effects.py\n"
              "# (--write regenerates it); tests/integration/gcc_copy.rs checks bcc against it.\n")
    text = header + render()
    if ARGS.check:
        if FIXTURE.read_text() != text:
            print(f"{FIXTURE.relative_to(ROOT)} differs from GCC 14's effects", file=sys.stderr)
            return 1
        print(f"checked {text.count('=== ')} copy cases against GCC 14")
        return 0
    FIXTURE.write_text(text)
    print(f"wrote {text.count('=== ')} copy cases")
    return 0


if __name__ == "__main__":
    sys.exit(main())
