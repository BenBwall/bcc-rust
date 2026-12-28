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
TYPE_TABLE = (ROOT / "src" / "translation_phases" / "semantic_analysis" / "attributes" / "catalog"
              / "copy_types.rs")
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
    # Declared plain before the copy, aligned after it (`LATER`).
    "later_attr": "extern int src;",
}
LATER = "int src __attribute__((aligned(16)));\n"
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


# The reviewers' shapes: variable sources against every spelling and position
# of the destination, its redeclarations, explicit attributes beside the
# copy, two copies, chains and odd arguments. Each records the destination's
# alignment and size, its symbol facts and, for a thread-local one, how GCC
# reaches it.
SHAPE_SOURCES = {
    "al": "__attribute__((aligned(32))) int src;",
    "alsec": '__attribute__((aligned(32), section(".s1"))) int src;',
    "all4": '__attribute__((aligned(32), section(".s1"), visibility("hidden"), weak)) int src;',
    "secused": '__attribute__((section(".s1"), used)) int src;',
    "vis": '__attribute__((visibility("protected"))) int src;',
    "weak": "__attribute__((weak)) int src;",
    "al64sep": 'extern int src __attribute__((aligned(64)));\nint src __attribute__((section(".s2")));',
    "common": "__attribute__((common)) int src;",
    "nocommon": "__attribute__((nocommon)) int src;",
    "unused": "__attribute__((unused, deprecated)) int src;",
    "alignas": "_Alignas(32) int src;",
    "const": "__attribute__((aligned(32))) const int src = 1;",
    "volatile": "__attribute__((aligned(32))) volatile int src;",
    "atomic": "__attribute__((aligned(32))) _Atomic int src;",
    "static": '__attribute__((aligned(32), section(".s1"))) static int src;',
    "extern": '__attribute__((aligned(32), section(".s1"))) extern int src;',
    "vector": "typedef int v4 __attribute__((vector_size(16)));\nv4 src;",
    "vectoral": "typedef int v4 __attribute__((vector_size(16)));\n__attribute__((aligned(32))) v4 src;",
    "mode": "int src __attribute__((mode(DI)));",
    "modeal": "int src __attribute__((mode(DI), aligned(32)));",
    "arr": "__attribute__((aligned(32))) int src[4];",
    "fp": '__attribute__((aligned(32), section(".s1"))) int (*src)(int);',
    "tls": "__attribute__((aligned(32))) __thread int src;",
}
SHAPE_DESTINATIONS = {
    "gnu_before": "__attribute__((copy(src))) int dst;",
    "gnu_after_spec": "int __attribute__((copy(src))) dst;",
    "gnu_after_decl": "int dst __attribute__((copy(src)));",
    "gnu_init": "int dst __attribute__((copy(src))) = 5;",
    "std_before": "[[gnu::copy(src)]] int dst;",
    "std_after_spec": "int [[gnu::copy(src)]] dst;",
    "std_after_id": "int dst [[gnu::copy(src)]];",
    "std_reserved": "[[__gnu__::__copy__(src)]] int dst;",
    "gnu_reserved": "__attribute__((__copy__(src))) int dst;",
    "macro": "#define COPY(x) __attribute__((__copy__(x)))\nCOPY(src) int dst;",
    "extern_def": "__attribute__((copy(src))) extern int dst;\nint dst = 3;",
    "static": "__attribute__((copy(src))) static int dst;",
    "block_extern_def": "void g(void) { extern __attribute__((copy(src))) int dst; }\nint dst;",
    "def_then_extern": "int dst = 1;\n__attribute__((copy(src))) extern int dst;",
    "extern_twice": "__attribute__((copy(src))) extern int dst;\nextern int dst;\nint dst;",
}
SHAPE_EXTRA = {
    "tls_ie": '__thread int src __attribute__((tls_model("initial-exec")));\n'
              "__attribute__((copy(src))) __thread int dst;",
    "tls_le": '__thread int src __attribute__((tls_model("local-exec"), aligned(32)));\n'
              "__attribute__((copy(src))) _Thread_local int dst;",
    "tls_ie_nontls": '__thread int src __attribute__((tls_model("initial-exec")));\n'
                     "__attribute__((copy(src))) int dst;",
    "tls_to_plain": "__attribute__((aligned(32))) __thread int src;\n__attribute__((copy(src))) int dst;",
    "expl_sep_lists": "__attribute__((aligned(32))) int src;\n"
                      "__attribute__((aligned(8))) __attribute__((copy(src))) int dst;",
    "expl_sep_lists_after": "__attribute__((aligned(32))) int src;\n"
                            "__attribute__((copy(src))) int dst __attribute__((aligned(64)));",
    "expl_typedef_al8": "__attribute__((aligned(32))) int src;\ntypedef int I8 __attribute__((aligned(8)));\n"
                        "__attribute__((copy(src))) I8 dst;",
    "two_copies": '__attribute__((aligned(32))) int a;\n__attribute__((section(".s1"))) int b;\n'
                  "__attribute__((copy(a), copy(b))) int dst;",
    "two_copies_al": "__attribute__((aligned(32))) int a;\n__attribute__((aligned(64))) int b;\n"
                     "__attribute__((copy(b), copy(a))) int dst;",
    "two_lists": "__attribute__((aligned(64))) int a;\n__attribute__((aligned(32))) int b;\n"
                 "__attribute__((copy(b))) __attribute__((copy(a))) int dst;",
    "two_copies_sec": '__attribute__((section(".s1"))) int a;\n__attribute__((section(".s2"))) int b;\n'
                      "__attribute__((copy(a), copy(b))) int dst;",
    "copy_twice_same": "__attribute__((aligned(32))) int src;\n__attribute__((copy(src), copy(src))) int dst;",
    "gnu_and_std": "__attribute__((aligned(32))) int src;\n[[gnu::copy(src)]] __attribute__((copy(src))) int dst;",
    "redecl_later_copy": '__attribute__((aligned(32), section(".s1"))) int src;\nextern int dst;\n'
                         "__attribute__((copy(src))) extern int dst;",
    "redecl_tentative_before": '__attribute__((aligned(32), section(".s1"))) int src;\nint dst;\n'
                               "__attribute__((copy(src))) int dst;",
    "redecl_use_between": "__attribute__((aligned(32))) int src;\nextern int dst;\nint U = _Alignof(dst);\n"
                          "__attribute__((copy(src))) extern int dst;\nint dst;",
    "src_after": "extern int src;\n__attribute__((copy(src))) int dst;\n__attribute__((aligned(32))) int src;",
    "src_later_attribute": '__attribute__((section(".s1"))) extern int src;\n__attribute__((copy(src))) int dst;\n'
                           "extern int src __attribute__((aligned(32)));",
    "src_block_extern": "int f(void) { extern int src __attribute__((aligned(32))); return src; }\n"
                        "__attribute__((copy(src))) int dst;",
    "src_in_block": "void g(void) { extern __attribute__((aligned(32))) int src; "
                    "extern __attribute__((copy(src))) int dst; }\nint dst;",
    "self": "int dst;\n__attribute__((copy(dst))) int dst;",
    "self_aligned": "__attribute__((aligned(32))) int dst;\n__attribute__((copy(dst))) int dst;",
    "chain3": '__attribute__((aligned(32), section(".s1"))) int a;\n__attribute__((copy(a))) int b;\n'
              "__attribute__((copy(b))) int mid;\n__attribute__((copy(mid))) int dst;",
    "src_member": "struct S { int m __attribute__((aligned(32))); } s;\n__attribute__((copy(s.m))) int dst;",
    "src_member_pointer": "struct S { int m __attribute__((aligned(32))); } *p;\n__attribute__((copy(p->m))) int dst;",
    "src_element": "__attribute__((aligned(32))) int arr[4];\n__attribute__((copy(arr[0]))) int dst;",
    "src_enumerator": "enum { E1 = 1 };\n__attribute__((copy(E1))) int dst;",
    "src_function": '__attribute__((aligned(32), section(".t1"))) int src(int);\n__attribute__((copy(src))) int dst;',
    "src_string": '__attribute__((copy("x"))) int dst;',
    "src_integer": "__attribute__((copy(0))) int dst;",
    "src_parenthesized": "__attribute__((aligned(32))) int src;\n__attribute__((copy((src)))) int dst;",
    "src_address_parenthesized": "__attribute__((aligned(32))) int src;\n__attribute__((copy(&(src)))) int dst;",
    "dst_array": '__attribute__((aligned(32), section(".s1"))) int src;\n__attribute__((copy(src))) int dst[3];',
    "dst_struct": 'struct P { char c; int i; };\n__attribute__((aligned(32), section(".s1"))) int src;\n'
                  "__attribute__((copy(src))) struct P dst;",
    "dst_char_src_struct": "struct __attribute__((aligned(16))) Q { int i; };\nstruct Q src;\n"
                           "__attribute__((copy(src))) char dst;",
    "dst_int_src_packed": "struct __attribute__((packed)) Q { char c; int i; };\nstruct Q src;\n"
                          "__attribute__((copy(src))) int dst;",
    "dst_first_of_two": "__attribute__((aligned(32))) int src;\n__attribute__((copy(src))) int dst, other;",
    "dst_second_of_two": "__attribute__((aligned(32))) int src;\nint other, __attribute__((copy(src))) dst;",
    "dst_const": '__attribute__((aligned(32), section(".s1"))) int src;\n__attribute__((copy(src))) const int dst = 4;',
    "dst_extension": "__attribute__((aligned(32))) int src;\n__extension__ __attribute__((copy(src))) int dst;",
    "dst_asm_label": '__attribute__((aligned(32))) int src;\nint dst __asm__("dst") __attribute__((copy(src)));',
}
for order in ("before", "after"):
    def both(explicit, order=order):
        return (f"__attribute__(({explicit}, copy(src)))" if order == "before"
                else f"__attribute__((copy(src), {explicit}))")
    SHAPE_EXTRA.update({
        f"explicit_al8_{order}": "__attribute__((aligned(32))) int src;\n" + both("aligned(8)") + " int dst;",
        f"explicit_al64_{order}": "__attribute__((aligned(32))) int src;\n" + both("aligned(64)") + " int dst;",
        f"explicit_al32_{order}": "__attribute__((aligned(32))) int src;\n" + both("aligned(32)") + " int dst;",
        f"explicit_section_{order}": '__attribute__((section(".s1"))) int src;\n' + both('section(".d1")') + " int dst;",
        f"explicit_same_section_{order}": '__attribute__((section(".s1"))) int src;\n'
                                          + both('section(".s1")') + " int dst;",
        f"explicit_visibility_{order}": '__attribute__((visibility("hidden"))) int src;\n'
                                        + both('visibility("default")') + " int dst;",
        f"explicit_weak_{order}": '__attribute__((aligned(32), section(".s1"))) int src;\n' + both("weak") + " int dst;",
        f"explicit_used_{order}": "__attribute__((aligned(32))) int src;\n" + both("used") + " static int dst;",
        f"explicit_alignas8_{order}": "__attribute__((aligned(32))) int src;\n" + both("unused") + " _Alignas(8) int dst;",
        f"explicit_alignas64_{order}": "__attribute__((aligned(32))) int src;\n"
                                       + both("unused") + " _Alignas(64) int dst;",
    })
SHAPE_TAIL = "int R0 = _Alignof(dst);\nint R1 = sizeof(dst);\nvoid *A(void) { return (void *)&dst; }\n"

# Type positions, where GCC gives `copy` to a type: that type takes the
# attributes of the type of what the argument names, or of the type it
# points to, and a function type takes a function's `noreturn`.
POSITION_SOURCES = {
    "int_al32": "__attribute__((aligned(32))) int src;",
    "tag_al16": "struct __attribute__((aligned(16))) Q { int i; };\nstruct Q src;",
    "tag_packed": "struct __attribute__((packed)) P { char c; int i; };\nstruct P src;",
    "pointer_tag_al16": "struct __attribute__((aligned(16))) Q { int i; };\nstruct Q *src;",
    "typedef_al16": "typedef int I16 __attribute__((aligned(16)));\nI16 src;",
    "vector": "typedef int v4 __attribute__((vector_size(16)));\nv4 src;",
    "function": "__attribute__((aligned(64))) int src(int);",
    "function_noreturn": "__attribute__((noreturn)) void src(void);",
}
POSITIONS = {
    "gnu_pointer": "int * __attribute__((copy(src))) dst;",
    "gnu_pointer_const": "int * const __attribute__((copy(src))) dst;",
    "gnu_pointer_pointer": "int ** __attribute__((copy(src))) dst;",
    "gnu_pointer_address": "int * __attribute__((copy(&src))) dst;",
    "gnu_pointer_two": "char * __attribute__((copy(src))) dst, x;",
    "std_pointer": "int *[[gnu::copy(src)]] dst;",
    "gnu_function_pointer": "int (* __attribute__((copy(src))) dst)(void);",
    "gnu_array_pointer": "int (* __attribute__((copy(src))) dst)[2];",
    "gnu_nested": "int (__attribute__((copy(src))) dst);",
    "gnu_nested_pointer": "int (__attribute__((copy(src))) *dst);\nint R2 = _Alignof(*dst);",
    "gnu_nested_array": "int (__attribute__((copy(src))) dst)[2];",
    "std_after_specifier": "int [[gnu::copy(src)]] dst;",
    "std_after_array": "int dst[2] [[gnu::copy(src)]];",
    "gnu_after_array": "int dst[2] __attribute__((copy(src)));",
    "gnu_member_pointer": "struct T { char c; int * __attribute__((copy(src))) m; } dst;",
    "std_member": "struct T { int [[gnu::copy(src)]] m; char c; } dst;",
    "typeof_type_name": "typeof(int __attribute__((copy(src)))) dst;",
    "struct_definition": "struct __attribute__((copy(src))) T { char c; int i; } dst;",
    "struct_definition_after": "struct T { char c; int i; } __attribute__((copy(src))) dst;",
    "enum_definition": "enum __attribute__((copy(src))) E { X } dst;",
    "parameter_pointer": "void g(int * __attribute__((copy(src))) q);\nint dst;",
}

# The attributes the type of each source above carries, and where: on the
# structure, union or enumeration it is ("struct"), points to ("struct*") or
# holds as array elements ("struct[]"), or on its typedef ("typedef"); bcc
# reads them from the source's declaration (`attributes/copy/marks.rs`).
# Every (attribute, place, destination) a kept case covers is a class bcc
# may carry (`catalog/copy_types.rs`, written from them); bcc refuses a
# `copy` from a source whose type carries anything else.
TYPE_MARKS = {
    "layout.tag_al16": [("aligned", "struct")],
    "layout.tag_packed": [("packed", "struct")],
    "layout.tag_pk_al2": [("packed", "struct"), ("aligned", "struct")],
    "layout.ptr_tag_al16": [("aligned", "struct*")],
    "layout.arr_tag_al16": [("aligned", "struct[]")],
    "layout.typedef_int_al8": [("aligned", "typedef")],
    "layout.typedef_tag_al16": [("aligned", "struct")],
    "layout.typedef_struct_al16": [("aligned", "struct")],
    "layout.tag_al16_var_al64": [("aligned", "struct")],
    "layout.enum_packed": [("packed", "enum")],
    "layout.union_al8": [("aligned", "union")],
    "layout.vec16": [("vector_size", "typedef")],
    "layout.var_al4_tag_al16": [("aligned", "struct")],
    "layout.qual_tag_al16": [("aligned", "struct")],
    "layout.atomic_tag_al16": [("aligned", "struct")],
    "layout.tag_after_al": [("aligned", "struct")],
    "shape.vector": [("vector_size", "typedef")],
    "shape.vectoral": [("vector_size", "typedef")],
    "position.tag_al16": [("aligned", "struct")],
    "position.tag_packed": [("packed", "struct")],
    "position.pointer_tag_al16": [("aligned", "struct*")],
    "position.typedef_al16": [("aligned", "typedef")],
    "position.vector": [("vector_size", "typedef")],
}
# The kind of destination each layout destination is.
LAYOUT_DESTINATION_KINDS = {
    "bitfield": "BitField",
    "var": "Variable", "var_int": "Variable", "var_double": "Variable", "array_var": "Variable",
    "var_after": "Variable", "member": "Member", "member_char": "Member", "member_after": "Member",
    "struct_def": "Type", "struct_def_after": "Type", "typedef": "Typedef",
}
MARK_LEVELS = {
    "struct": ("MarkCarrier::Tag(MarkTag::Struct)", "TypeLevel::Direct"),
    "union": ("MarkCarrier::Tag(MarkTag::Union)", "TypeLevel::Direct"),
    "enum": ("MarkCarrier::Tag(MarkTag::Enum)", "TypeLevel::Direct"),
    "struct*": ("MarkCarrier::Tag(MarkTag::Struct)", "TypeLevel::Pointee"),
    "struct[]": ("MarkCarrier::Tag(MarkTag::Struct)", "TypeLevel::Element"),
    "typedef": ("MarkCarrier::Typedef", "TypeLevel::Direct"),
    "specifier": ("MarkCarrier::Typedef", "TypeLevel::Specifier"),
}
# Which levels of its source's type GCC's `copy` reads: a packed structure
# at one level of a variable's or a function's type, copied onto a pointer
# member after a `char`; GCC packs the member (offset 1) where it reads the
# level, and leaves it (offset 8) where it does not. A function's own type
# is the `attribute.format_typedef` case's. bcc drops what its source's type
# carries at a level GCC does not read (`catalog/copy_types.rs`).
LEVEL_PACKED = "struct __attribute__((packed)) P { char c; int i; };"
LEVEL_PROBES = {
    "object.direct.tag": "struct P src;",
    "object.pointee.tag": "struct P *src;",
    "object.pointee.typedef": "typedef struct P *PP;\nPP src;",
    "object.element.tag": "struct P src[2];",
    "object.element.pointer": "struct P *src[2];",
    "object.pointee2.tag": "struct P **src;",
    "object.pointee2.typedef": "typedef struct P *PP;\nPP *src;",
    "object.pointee_element.tag": "struct P (*src)[2];",
    "object.pointee_result.pointer": "struct P *(*src)(void);",
    "object.pointee_result.tag": "struct P (*src)(void);",
    "object.pointee_parameter.pointer": "void (*src)(struct P *);",
    "object.pointee_parameter.tag": "void (*src)(struct P);",
    "object.specifier.aligned": "typedef int AI __attribute__((aligned(64)));\nAI *src;",
    "function.result.pointer": "struct P *src(void);",
    "function.result.tag": "struct P src(void);",
    "function.parameter.pointer": "void src(struct P *);",
    "function.parameter.tag": "void src(struct P);",
    "function.parameter.typedef": "typedef struct P *PP;\nvoid src(PP);",
    "function.parameter.declaration": "void src(struct P *a __attribute__((unused)));",
    "function.specifier.aligned": "typedef int AI __attribute__((aligned(64)));\nAI *src(void);",
    "function.specifier.aligned_value": "typedef int AI __attribute__((aligned(64)));\nAI src(void);",
}
# The second detector: `unused` written on the type at a level (a standard
# attribute after the specifier or the `*`), which GCC keeps among the
# type's attributes; a copy that reads it silences -Wunused-variable on a
# local, or -Wunused-function on a static function, as written `unused`
# does (`attribute.level.` cases).
LEVEL_UNUSED = {
    "object.direct": "int [[gnu::unused]] src;",
    "object.pointee": "int [[gnu::unused]] *src;",
    "object.pointer_self": "int * [[gnu::unused]] src;",
    "object.element": "int [[gnu::unused]] src[2];",
    "object.pointee2": "int [[gnu::unused]] **src;",
    "object.pointee_element": "int [[gnu::unused]] (*src)[2];",
    "object.pointee_result": "int [[gnu::unused]] (*src)(void);",
    "object.pointee_parameter": "void (*src)(int [[gnu::unused]]);",
    "function.result": "int [[gnu::unused]] src(void);",
    "function.parameter": "void src(int [[gnu::unused]]);",
}
LEVEL_NAMES = {
    "direct": "Direct", "pointee": "Pointee", "pointer_self": "PointerSelf", "element": "Element",
    "pointee2": "Pointee2", "pointee_element": "PointeeElement", "pointee_result": "PointeeResult",
    "pointee_parameter": "PointeeParameter", "result": "Result", "parameter": "Parameter",
    "specifier": "Specifier",
}
# Every level of each kind of source must be probed by a detector GCC
# accepts there; the generator fails otherwise.
REQUIRED_LEVELS = (
    [("object", level) for level in ("direct", "pointee", "pointer_self", "element", "pointee2", "pointee_element",
                                     "pointee_result", "pointee_parameter", "specifier")]
    + [("function", level) for level in ("direct", "result", "parameter", "specifier")])
# A detector GCC ignores where it is written shows nothing: such a probe
# fails the generator.
DETECTOR_IGNORED = re.compile(r"attribute (directive )?ignored|does not apply|only applies")
FAILURES = []

# Attributes on a typedef the declaration specifiers of a function source
# name: GCC gives the function the typedef's declaration attributes, and its
# copy carries them (`specifier.` cases onto a member, `symbol.specifier.`
# onto a function). A case where GCC's copy changes a diagnostic is not
# kept, so that bcc refuses it.
SPECIFIER_ATTRIBUTES = {
    "aligned_64": "aligned(64)", "aligned_8": "aligned(8)", "aligned_2": "aligned(2)", "packed": "packed",
    "may_alias": "may_alias", "deprecated": "deprecated", "unused": "unused", "vector_size": "vector_size(16)",
    "mode": "mode(DI)", "warn_if_not_aligned": "warn_if_not_aligned(64)", "visibility": 'visibility("hidden")',
    "cold": "cold", "used": "used", "noinit": "noinit", "hardbool": "hardbool",
}


def specifier_cases():
    cases = {}
    for key, attribute in SPECIFIER_ATTRIBUTES.items():
        typedef = f"typedef int T __attribute__(({attribute}));\nT *src(void);\n"
        cases[f"specifier.{key}.member"] = (
            typedef + "struct D { char c; __attribute__((copy(src))) char *m; };\n"
            "int R0 = __builtin_offsetof(struct D, m);\nint R1 = sizeof(struct D);\n")
        cases[f"symbol.specifier.{key}"] = typedef + "__attribute__((copy(src))) int *dst(void) { return 0; }\n"
    return cases


# Attributes written in a GNU list after the `*` of a function's result: GCC
# passes those a declaration or a function type needs on to the function
# (`ATTR_FLAG_FUNCTION_NEXT`) and keeps the others on the pointer type. Each
# `pointer.` case compiles the unit with the list after the `*` (`PA`) and
# with it leading the declaration (`DA`), and records whether GCC gives both
# the same code and diagnostics ("reaches") or not ("stays"). A copy from a
# function with one that stays is refused (`RESULT_POINTER`).
POINTER_ATTRIBUTES = [
    "noreturn", "warn_unused_result", "weak", 'visibility("hidden")', 'section(".gs")', "cold", "hot", "used",
    "noinline", "always_inline", "nonnull", "returns_nonnull", "malloc", "alloc_size(2)", "const", "pure",
    "deprecated", "unused", "aligned(64)", "noipa", "no_instrument_function", "nothrow", "leaf", "format_arg(1)",
    "format(printf, 1, 2)", "externally_visible", "retain", "noclone", "flatten", "sentinel", "unavailable",
    "ms_abi", "sysv_abi", 'error("e")', 'warning("w")', "assume_aligned(16)", "alloc_align(2)",
    "may_alias", "access(read_only, 1)", "nonstring", "stack_protect", "no_stack_protector",
]
POINTER_POSITIONS = {
    "star": "{decl} char * {after} f(const char *p, ...);\nchar *f(const char *p, ...) {{ return (char *)p; }}\n",
    "star2": "{decl} char ** {after} f(const char *p, ...);\nchar **f(const char *p, ...) {{ return (char **)p; }}\n",
    "star_const": ("{decl} char * const {after} f(const char *p, ...);\n"
                   "char *const f(const char *p, ...) {{ return (char *)p; }}\n"),
    "typedef_base": ("typedef char C;\n{decl} C * {after} f(const char *p, ...);\n"
                     "C *f(const char *p, ...) {{ return (C *)p; }}\n"),
    "function_pointer": ("{decl} void (* {after} f(const char *p, ...))(void);\n"
                         "void (*f(const char *p, ...))(void) {{ return 0; }}\n"),
}
POINTER_USE = "int g;\nint h(void) { f(\"%d\", 1); g = 42; return 0; }\n"
POINTER_OPTIONS = ["-O2", "-Wall"]


def pointer_cases():
    cases = {}
    for attribute in POINTER_ATTRIBUTES:
        key = re.sub(r"\W+", "_", attribute).strip("_")
        for position, template in POINTER_POSITIONS.items():
            cases[f"pointer.{key}.{position}"] = (attribute, template.format(after="PA", decl="DA") + POINTER_USE)
    return cases


def pointer_variant(source, attribute, after):
    """`source` with `attribute` after the `*` (`after`) or leading the
    declaration."""
    written = f"__attribute__(({attribute}))"
    return source.replace("PA", written if after else "").replace("DA", "" if after else written)


def compiled_facts(result):
    """The code and diagnostics of a compilation, without locations."""
    code = [line for line in result.stdout.splitlines() if not re.match(r"\s*\.(file|ident)\b", line)]
    diagnostics = sorted(re.sub(r"^[^:]*:\d+:\d+: ", "", line) for line in result.stderr.splitlines()
                         if "warning:" in line or "error:" in line)
    return code, diagnostics


def level_cases():
    return {f"level.{name}": f"{LEVEL_PACKED}\n{source}\nstruct T {{ char c; __attribute__((copy(src))) char *m; }};\n"
                             "int R0 = __builtin_offsetof(struct T, m);\n"
            for name, source in LEVEL_PROBES.items()}


def level_rows(text):
    """(source kind, level, read) for each level the kept cases of the
    effect list `text` probe: read where any probe of it shows GCC's copy
    reading it. A packed or aligned detector moves the member from offset
    8; an `unused` one gives the written attribute's diagnostics."""
    reads = {}
    for block in text.split("=== ")[1:]:
        name, rest = block.split("\n", 1)
        rows = rest.split("--- gcc\n")[1].splitlines()
        if name.startswith("level."):
            kind, level = name.split(".")[1:3]
            read = rows[0] != "values 8"
        elif name.startswith("attribute.level."):
            kind, level = name.split(".")[2:4]
            read = "verdict written" in rows
        elif name == "attribute.format_typedef":
            kind, level, read = "function", "direct", "verdict written" in rows
        else:
            continue
        key = (kind.capitalize(), LEVEL_NAMES[level])
        reads[key] = reads.get(key, False) or read
    return sorted((kind, level, read) for (kind, level), read in reads.items())


def missing_levels(text):
    """The required (source kind, level) pairs no kept probe covers."""
    covered = {(kind, level) for kind, level, _ in level_rows(text)}
    return [(kind, level) for kind, level in REQUIRED_LEVELS
            if (kind.capitalize(), LEVEL_NAMES[level]) not in covered]


def pointer_rows(text):
    """(attribute name, reaches) for each attribute the `pointer.` cases
    measured: it reaches the function only where it does in every position
    kept."""
    reaches = {}
    for block in text.split("=== ")[1:]:
        name, rest = block.split("\n", 1)
        if not name.startswith("pointer."):
            continue
        rows = rest.split("--- gcc\n")[1].splitlines()
        attribute = rows[0].split(" ", 1)[1].split("(")[0]
        reaches[attribute] = reaches.get(attribute, True) and rows[1] == "verdict reaches"
    return sorted(reaches.items())


def type_rows(names):
    """The measured (attribute, place, destination) classes the kept cases
    `names` cover: a layout case naming its source plainly or by address, a
    shape case (onto a variable) or a position case (onto a type)."""
    rows = set()
    for name in names:
        family, source, rest = (name.split(".", 2) + ["", ""])[:3]
        marks = TYPE_MARKS.get(f"{family}.{source}")
        if not marks and family not in ("specifier", "symbol"):
            continue
        if family == "layout":
            argument, destination = rest.split(".", 1)
            kind = LAYOUT_DESTINATION_KINDS.get(destination)
            if argument not in ("name", "addr") or kind is None:
                continue
        elif family == "shape":
            kind = "Variable"
        elif family == "position":
            kind = "Type"
        elif family == "specifier":
            marks, kind = [(SPECIFIER_ATTRIBUTES[source].split("(")[0], "specifier")], "Member"
        elif family == "symbol" and source == "specifier":
            marks, kind = [(SPECIFIER_ATTRIBUTES[rest].split("(")[0], "specifier")], "Function"
        else:
            continue
        rows.update((attribute, place, kind) for attribute, place in marks)
    return sorted(rows)


def render_types(text):
    """`catalog/copy_types.rs` for the kept cases of the effect list `text`."""
    rows = ""
    for attribute, place, kind in type_rows(case_names(text)):
        items = [f'"{attribute}"', *MARK_LEVELS[place], f"CopyDestination::{kind}"]
        # As rustfmt lays a tuple out: on one line while its items fit in 60.
        if len(", ".join(items)) <= 60:
            rows += f'    ({", ".join(items)}),\n'
        else:
            rows += "    (\n" + "".join(f"        {item},\n" for item in items) + "    ),\n"
    return ("//! The classes of `copy` from a variable whose type carries attributes\n"
            "//! that GCC 14's effect list measured\n"
            "//! (`tests/fixtures/semantic/gcc-copy-effects.list`), written by\n"
            "//! `scripts/gcc_copy_effects.py` from its kept cases: the attribute, where\n"
            "//! in the source's type it is written, and what the `copy` is written on.\n"
            "//! bcc's GCC identity refuses a `copy` whose source's type carries any\n"
            "//! other (`attributes/copy/marks.rs`). Do not edit by hand.\n"
            "//! GNU extension: GCC manual, \"Common Variable Attributes\", `copy`.\n\n"
            "use super::{\n    CopyDestination,\n    CopySource,\n    MarkCarrier,\n    MarkTag,\n    TypeLevel,\n};\n\n"
            "pub(super) const MEASURED: &[(&str, MarkCarrier, TypeLevel, CopyDestination)] = &[\n"
            f"{rows}];\n\n"
            "/// Whether GCC 14's `copy` reads the types at each level of its source's\n"
            "/// type, by the kind of source (the `level.` probes).\n"
            "pub(super) const LEVELS: &[(CopySource, TypeLevel, bool)] = &[\n"
            + "".join(f"    (CopySource::{kind}, TypeLevel::{level}, {str(read).lower()}),\n"
                      for kind, level, read in level_rows(text))
            + "];\n\n"
            "/// Whether an attribute in a GNU list after the `*` of a function's\n"
            "/// result reaches the function, as written leading its declaration\n"
            "/// does (the `pointer.` cases).\n"
            "pub(super) const RESULT_POINTER: &[(&str, bool)] = &[\n"
            + "".join(f'    ("{name}", {str(reaches).lower()}),\n' for name, reaches in pointer_rows(text))
            + "];\n")


def case_names(text):
    """The names of the cases in the effect list `text`."""
    return [block.split("\n", 1)[0] for block in text.split("=== ")[1:]]


# Code: function attributes whose effect is in the code calling or placing
# the function. Each case is compiled three times: as written, with the
# `copy` (`COPY`, written once in it); plain, without it; and with the
# attribute written instead, at the start of the copy's line. GCC's verdict
# says which of the other two the copy gives.
CODE_ATTRIBUTES = {
    "noreturn": "__attribute__((noreturn))",
    "std_noreturn": "[[noreturn]]",
    "gnu_std_noreturn": "[[gnu::noreturn]]",
    "keyword_noreturn": "_Noreturn",
    "const": "__attribute__((const))",
    "pure": "__attribute__((pure))",
    "cold": "__attribute__((cold))",
    "hot": "__attribute__((hot))",
    "noinline": "__attribute__((noinline))",
    "always_inline": "__attribute__((always_inline))",
}
GNU_COPY, STD_COPY = "__attribute__((copy(src)))", "[[gnu::copy(src)]]"
CALL_DESTINATIONS = {
    "gnu_before": ("", "COPY int dst(int);", GNU_COPY),
    "gnu_after": ("", "int dst(int) COPY;", GNU_COPY),
    "gnu_after_specifier": ("", "int COPY dst(int);", GNU_COPY),
    "std_before": ("", "COPY int dst(int);", STD_COPY),
    "std_after_id": ("", "int dst COPY (int);", STD_COPY),
    "std_after_declarator": ("", "int dst(int) COPY;", STD_COPY),
    "std_after_specifier": ("", "int COPY dst(int);", STD_COPY),
    "gnu_nested": ("", "int (COPY dst)(int);", GNU_COPY),
    "address": ("", "COPY int dst(int);", "__attribute__((copy(&src)))"),
    "redeclared": ("", "int dst(int);\nCOPY int dst(int);", GNU_COPY),
    "redeclared_after": ("", "COPY int dst(int);\nint dst(int);", GNU_COPY),
    "chain": ("", "__attribute__((copy(src))) int mid(int);\nCOPY int dst(int);", "__attribute__((copy(mid)))"),
    "source_redeclared": ("int src(int);\n", "COPY int dst(int);", GNU_COPY),
}
DEFINITION_DESTINATIONS = {
    "definition": ("COPY int dst(int x) { return x * 5 + 2; }", GNU_COPY),
    "declared_then_defined": ("COPY int dst(int x);\nint dst(int x) { return x * 5 + 2; }", GNU_COPY),
    "std_definition": ("COPY int dst(int x) { return x * 5 + 2; }", STD_COPY),
}
CODE_OPTIONS = ["-std=gnu2x", "-O2", "-fcf-protection=none", "-fno-asynchronous-unwind-tables",
                "-w", "-S", "-o", "-"]

# Attributes GCC 14 copies whose effect shows in diagnostics or in other
# code than a call: each case compiles three ways, as a code case does, and
# FACT says what is compared: `warnings` (how many), `returns:F` (the
# constant F returns), `calls:S:F` (calls in F, or anywhere for `*`, to a
# function whose name contains S).
ATTRIBUTE_CASES = {
    # A function's own type: the `format` a typedef gives it.
    "format_typedef": (
        "typedef int F(const char *, ...) __attribute__((format(printf, 1, 2)));\nF src;\n"
        "int dst(const char *, ...) COPY;\nvoid h(void) { dst(\"%d\", 1, 2); }\n",
        "__attribute__((copy(src)))", "__attribute__((format(printf, 1, 2)))", ["-O2", "-Wall"], "warnings"),
    "format": (
        "int src(const char *, ...) __attribute__((format(printf, 1, 2)));\n"
        "int dst(const char *, ...) COPY;\nvoid h(void) { dst(\"%d\", 1, 2); }\n",
        "__attribute__((copy(src)))", "__attribute__((format(printf, 1, 2)))", ["-O2", "-Wall"], "warnings"),
    "format_arg": (
        "const char *src(const char *) __attribute__((format_arg(1)));\n"
        "const char *dst(const char *) COPY;\nextern int printf(const char *, ...);\n"
        "void h(void) { printf(dst(\"%d\"), \"s\"); }\n",
        "__attribute__((copy(src)))", "__attribute__((format_arg(1)))", ["-O2", "-Wall"], "warnings"),
    "alloc_size": (
        "void *src(unsigned long) __attribute__((alloc_size(1)));\nvoid *dst(unsigned long) COPY;\n"
        "unsigned long n(void) { char *p = dst(7); return __builtin_object_size(p, 0); }\n",
        "__attribute__((copy(src)))", "__attribute__((alloc_size(1)))", ["-O2"], "returns:n"),
    "returns_nonnull": (
        "char *src(char *) __attribute__((returns_nonnull));\nchar *dst(char *) COPY;\n"
        "char *dst(char *p) { return p; }\n",
        "__attribute__((copy(src)))", "__attribute__((returns_nonnull))",
        ["-O2", "-fsanitize=returns-nonnull-attribute"], "calls:nonnull_return:*"),
    "cleanup": (
        "void cl(int *);\n"
        "int f(void) { int src __attribute__((cleanup(cl))) = 1;\nint dst COPY = 2; return dst; }\n",
        "__attribute__((copy(src)))", "__attribute__((cleanup(cl)))", ["-O2"], "calls:cl:f"),
}
# A `copy` naming a deprecated or unavailable source uses it, as an
# expression naming it does: GCC's exit status and number of diagnostics.
USE_CASES = {
    "unavailable": "int src(int) __attribute__((unavailable));\nint dst(int) __attribute__((copy(src)));\n"
                   "int h(void) { return dst(1); }\n",
    "deprecated": "int src(int) __attribute__((deprecated));\nint dst(int) __attribute__((copy(src)));\n"
                  "int h(void) { return dst(1); }\n",
}
ATTRIBUTE_OPTIONS = ["-std=gnu2x", "-fcf-protection=none", "-fno-asynchronous-unwind-tables", "-S", "-o", "-"]
# The `unused` detector at each level: onto a local variable from a
# variable, onto a static function from a function.
for _name, _source in LEVEL_UNUSED.items():
    _destination = ("void f(void) {\n    COPY int x;\n}\n" if _name.startswith("object.")
                    else "COPY static void dst(void) {}\n")
    ATTRIBUTE_CASES[f"level.{_name}.unused"] = (
        f"{_source}\n{_destination}", "__attribute__((copy(src)))", "__attribute__((unused))", ["-Wall"], "warnings")
DETECTOR_OPTIONS = ["-std=gnu2x", "-O0", "-fcf-protection=none", "-Wall", "-S", "-o", "-"]


def function_body(assembly, function):
    """The lines of `function` in an assembly listing."""
    lines, inside = [], False
    for line in assembly.splitlines():
        stripped = line.strip()
        if stripped == f"{function}:":
            inside = True
            continue
        if inside:
            word = stripped.split(None, 1)[0] if stripped else ""
            if (re.match(r"^[A-Za-z_][\w.]*:$", stripped) and not stripped.startswith(".L")
                    or word in (".size", ".cfi_endproc") and function in stripped):
                break
            lines.append(stripped)
    return lines


def attribute_facts(assembly, stderr, fact):
    """What `fact` reads of a compilation (see `ATTRIBUTE_CASES`)."""
    if fact == "warnings":
        return f"warnings={sum(1 for line in stderr.splitlines() if 'warning:' in line)}"
    kind, _, rest = fact.partition(":")
    if kind == "returns":
        for line in function_body(assembly, rest):
            match = re.match(r"^mov[lq]?\s+\$(-?\d+),\s*%[er]ax$", line)
            if match:
                return f"returns={match.group(1)}"
        return "returns=none"
    part, _, function = rest.partition(":")
    lines = ([line.strip() for line in assembly.splitlines()] if function == "*"
             else function_body(assembly, function))
    calls = sum(1 for line in lines
                if re.match(rf"^(call|jmp)\w*\s+\*?\S*{re.escape(part)}", line))
    return f"calls={calls}"


def shape_cases():
    cases = {}
    for source_name, source in SHAPE_SOURCES.items():
        for destination_name, destination in SHAPE_DESTINATIONS.items():
            cases[f"shape.{source_name}.{destination_name}"] = f"{source}\n{destination}\n{SHAPE_TAIL}"
    for name, body in SHAPE_EXTRA.items():
        cases[f"shape.{name}"] = f"{body}\n{SHAPE_TAIL}"
    for source_name, source in POSITION_SOURCES.items():
        for position, destination in POSITIONS.items():
            cases[f"position.{source_name}.{position}"] = f"{source}\n{destination}\n{SHAPE_TAIL}"
    return cases


def code_cases():
    """Code cases as (source, the copy's text, the written attribute)."""
    cases = {}
    for name, attribute in CODE_ATTRIBUTES.items():
        if name in ("cold", "hot", "noinline", "always_inline"):
            source = f"{attribute} int src(int x) {{ return x * 3 + 1; }}\n"
            for destination_name, (destination, copy) in DEFINITION_DESTINATIONS.items():
                cases[f"code.{name}.{destination_name}"] = (
                    source + destination.replace("COPY", copy) + "\nint caller(int a) { return dst(a) + 1; }\n",
                    copy, attribute)
            continue
        for destination_name, (prefix, destination, copy) in CALL_DESTINATIONS.items():
            cases[f"code.{name}.{destination_name}"] = (
                prefix + f"{attribute} int src(int);\n" + destination.replace("COPY", copy)
                + "\nstatic volatile int sink;\nint caller(int a) { int r = dst(a); r += dst(a); sink = r; return r; }\n",
                copy, attribute)
    return cases


def code_variant(source, copy, attribute):
    """`source` without its `copy` text, and with `attribute` at the start
    of that line when it is given."""
    at = source.index(copy)
    line = source.rfind("\n", 0, at) + 1
    text = source[:at] + source[at + len(copy):]
    return text[:line] + (attribute + " " if attribute else "") + text[line:]


def code_facts(assembly):
    """How `caller` calls `dst` (calls, and whether the store after them is
    kept) and the section `dst` is defined in."""
    lines = assembly.splitlines()
    calls, kept, inside, section, placed = 0, False, False, ".text", None
    for line in lines:
        stripped = line.strip()
        word = stripped.split(None, 1)[0] if stripped else ""
        if word in (".text", ".data", ".bss"):
            section = word
        elif word == ".section":
            section = stripped.split(None, 1)[1].split(",")[0].strip()
        if stripped == "dst:":
            placed = section
        if stripped == "caller:":
            inside = True
            continue
        if inside:
            if re.match(r"^[A-Za-z_][\w.]*:$", stripped) and not stripped.startswith(".L"):
                inside = False
                continue
            if word in (".size", ".cfi_endproc") and "caller" in stripped or word == ".Lfunc_end0:":
                inside = False
                continue
            if re.match(r"^(call|jmp)\w*\s+\*?dst\b", stripped):
                calls += 1
            if "sink" in stripped:
                kept = True
    row = f"calls={calls} sink={int(kept)}"
    if placed is not None:
        row += f" section={placed}"
    return row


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
                if source_name == "later_attr":
                    body += LATER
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
    arrays, local = [], set()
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
        elif word == ".local":
            local.add(rest)
        elif word == ".comm":
            name, *fields = [part.strip() for part in rest.split(",")]
            if name in facts:
                # A local common symbol is an object in `.bss`.
                facts[name]["section"] = ".bss" if name in local else "COMMON"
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


def gcc(source, options):
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "case.c"
        path.write_text(source)
        return subprocess.run([ARGS.gcc, *options, str(path)], capture_output=True, text=True)


def tls_row(assembly):
    """How the code reaches the thread-local `dst`, by its relocation."""
    match = re.search(r"\bdst@(gottpoff|tpoff|tlsgd|tlsld|dtpoff)\b", assembly, re.I)
    return [f"tls dst {match.group(1).lower()}"] if match else []


def measure(item):
    name, case = item
    # A level probe's detector must be one GCC takes where it is written.
    if name.startswith(("level.", "attribute.level.")):
        source = case if name.startswith("level.") else case[0].replace("COPY", "")
        result = gcc(source.replace("__attribute__((copy(src)))", ""), DETECTOR_OPTIONS)
        if result.returncode != 0 or DETECTOR_IGNORED.search(result.stderr):
            FAILURES.append(f"{name}: GCC does not take the detector: {result.stderr.strip()}")
    if name.startswith("pointer."):
        attribute, source = case
        facts = {}
        for after in (True, False):
            result = gcc(pointer_variant(source, attribute, after), ATTRIBUTE_OPTIONS + POINTER_OPTIONS)
            if result.returncode != 0:
                return name, source, None
            facts[after] = compiled_facts(result)
        verdict = "reaches" if facts[True] == facts[False] else "stays"
        return name, source, [f"attribute {attribute}", f"verdict {verdict}"]
    if name.startswith(("specifier.", "symbol.specifier.")):
        # A copy whose diagnostics differ from the unit's without it is
        # not kept: bcc refuses it.
        plain = case.replace("__attribute__((copy(src))) ", "")
        warned = [gcc(text, DETECTOR_OPTIONS) for text in (case, plain)]
        if any(result.returncode != 0 for result in warned) or (
                compiled_facts(warned[0])[1] != compiled_facts(warned[1])[1]):
            return name, case, None
    if name.startswith("attribute."):
        source, copy, attribute, options, fact = case
        facts = {}
        for variant in ("copy", "plain", "written"):
            text = source.replace("COPY", copy) if variant == "copy" else code_variant(
                source.replace("COPY", copy), copy, attribute if variant == "written" else "")
            result = gcc(text, ATTRIBUTE_OPTIONS + options)
            if result.returncode != 0:
                return name, text, None
            facts[variant] = attribute_facts(result.stdout, result.stderr, fact)
        if facts["written"] == facts["plain"]:
            print(f"{name}: GCC's written attribute changes nothing: {facts}", file=sys.stderr)
            return name, source, None
        verdict = "written" if facts["copy"] == facts["written"] else "plain" if facts["copy"] == facts["plain"] else None
        if verdict is None:
            print(f"{name}: GCC's copy gives neither: {facts}", file=sys.stderr)
            return name, source, None
        rows = [f"copy {copy}", f"written {attribute}", f"options {' '.join(options)}", f"fact {fact}",
                f"verdict {verdict}"]
        rows += [f"gcc {variant} {facts[variant]}" for variant in ("plain", "written", "copy")]
        return name, source.replace("COPY", copy), rows
    if name.startswith("use."):
        result = gcc(case, ATTRIBUTE_OPTIONS)
        diagnostics = sum(1 for line in result.stderr.splitlines() if ": warning:" in line or ": error:" in line)
        return name, case, [f"status {int(result.returncode != 0)}", f"diagnostics {diagnostics}"]
    if name.startswith("code."):
        source, copy, attribute = case
        facts = {}
        for variant in ("copy", "plain", "written"):
            text = source if variant == "copy" else code_variant(
                source, copy, attribute if variant == "written" else "")
            result = gcc(text, CODE_OPTIONS)
            if result.returncode != 0:
                return name, source, None
            facts[variant] = code_facts(result.stdout)
        # A case where GCC itself does nothing with the attribute written
        # shows nothing about `copy`; one whose copy gives neither shows
        # what no rule here describes.
        if facts["written"] == facts["plain"]:
            return name, source, None
        if facts["copy"] == facts["written"]:
            verdict = "written"
        elif facts["copy"] == facts["plain"]:
            verdict = "plain"
        else:
            print(f"{name}: GCC's copy gives neither: {facts}", file=sys.stderr)
            return name, source, None
        rows = [f"copy {copy}", f"written {attribute}", f"verdict {verdict}"]
        rows += [f"gcc {variant} {facts[variant]}" for variant in ("plain", "written", "copy")]
        return name, source, rows
    source = case
    result = gcc(source, OPTIONS)
    if result.returncode != 0:
        return name, source, None
    if name.startswith("symbol."):
        return name, source, symbol_facts(result.stdout)
    count = len(re.findall(r"^int R\d+ = ", source, re.M)) or len(re.findall(r"^int R\d+;", source, re.M))
    values = layout_values(result.stdout, count)
    if values is None:
        return name, source, None
    rows = ["values " + " ".join(map(str, values))]
    if name.startswith(("shape.", "position.")):
        rows += symbol_facts(result.stdout) + tls_row(result.stdout)
    return name, source, rows


def render():
    cases = {**layout_cases(), **level_cases(), **specifier_cases(), **pointer_cases(), **symbol_cases(),
             **shape_cases(), **code_cases(),
             **{f"attribute.{name}": case for name, case in ATTRIBUTE_CASES.items()},
             **{f"use.{name}": case for name, case in USE_CASES.items()}}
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
    types = render_types(text)
    missing = missing_levels(text)
    if FAILURES or missing:
        for failure in FAILURES:
            print(failure, file=sys.stderr)
        for kind, level in missing:
            print(f"no kept probe shows whether GCC's copy reads a {kind} source's {level} level", file=sys.stderr)
        return 1
    if ARGS.check:
        if FIXTURE.read_text() != text:
            print(f"{FIXTURE.relative_to(ROOT)} differs from GCC 14's effects", file=sys.stderr)
            return 1
        if TYPE_TABLE.read_text() != types:
            print(f"{TYPE_TABLE.relative_to(ROOT)} differs from the measured classes", file=sys.stderr)
            return 1
        print(f"checked {text.count('=== ')} copy cases against GCC 14")
        return 0
    FIXTURE.write_text(text)
    TYPE_TABLE.write_text(types)
    print(f"wrote {text.count('=== ')} copy cases")
    return 0


if __name__ == "__main__":
    sys.exit(main())
