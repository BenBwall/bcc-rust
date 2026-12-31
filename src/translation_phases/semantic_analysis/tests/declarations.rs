//! Declaration, tag and layout regressions from the Stage-1 review.

use std::fmt::Write as _;

use super::*;
use crate::configuration::{
    CStandard,
    CompilerConfiguration,
    CompilerIdentity,
    ExtensionPolicy,
};

fn gnu17() -> CompilerConfiguration {
    CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow).with_gnu_extensions(true)
}

fn pedantic(standard: CStandard, gnu: bool) -> CompilerConfiguration {
    CompilerConfiguration::new(standard, ExtensionPolicy::Deny).with_gnu_extensions(gnu)
}

/// Semantic error kinds in discovery order.
fn kinds(source: &str, configuration: CompilerConfiguration) -> Vec<SemanticErrorKind> {
    let mut kinds = Vec::new();
    with_configuration(source, configuration, |context, _| {
        for error in context.take_pending_errors() {
            match error {
                | TranslationError::Semantic(e) => kinds.push(e.kind),
                | other => panic!("{source}: unexpected {other:?}"),
            }
        }
    });
    kinds
}

/// Extension diagnostics, in order, as their rendered messages.
fn extensions(source: &str, configuration: CompilerConfiguration) -> Vec<String> {
    let mut messages = Vec::new();
    with_configuration(source, configuration, |context, _| {
        for error in context.take_pending_errors() {
            match error {
                | TranslationError::Extension(e) => messages.push(format!("{e}")),
                | other => panic!("{source}: unexpected {other:?}"),
            }
        }
    });
    messages
}

fn tag_layout(source: &str, configuration: CompilerConfiguration, name: &str) -> Option<Layout> {
    let mut layout = None;
    with_configuration(source, configuration, |context, s| {
        assert_eq!(context.pending_error_count(), 0, "{source}");
        layout = s
            .types
            .tags
            .iter()
            .find(|t| t.name.is_some_and(|n| context.string_cache.at(n) == name))
            .and_then(|t| t.layout.get());
    });
    layout
}

#[test]
fn nested_tag_redefinition_is_diagnosed_once_and_terminates() {
    assert_eq!(
        kinds(
            "struct S { struct S { int x; } y; int z; }; struct S s; void f(void) { s = s; } int \
             n = sizeof(s);",
            gnu17()
        ),
        [SemanticErrorKind::TagRedefinition]
    );
    assert_eq!(
        kinds("enum E { A = sizeof(enum E { B }) };", gnu17()),
        [SemanticErrorKind::TagRedefinition]
    );
}

#[test]
fn rejected_tag_bodies_still_declare_their_contents() {
    assert_eq!(
        kinds(
            "struct S { int x; }; struct S { enum { Q = 2 } q; }; int a[Q]; enum E { A }; enum E \
             { B = 3 }; int b[B]; union S { int u; enum { R } r; } v; int c[R + 1];",
            gnu17()
        ),
        [
            SemanticErrorKind::TagRedefinition,
            SemanticErrorKind::TagRedefinition,
            SemanticErrorKind::TagKindMismatch,
        ]
    );
}

#[test]
fn self_containing_records_terminate() {
    assert_eq!(
        kinds(
            "struct S { int a; struct S s; }; struct S x; void f(void) { x = x; x.a = 1; struct S \
             y = {1}; }",
            gnu17()
        ),
        [SemanticErrorKind::InvalidMember]
    );
}

#[test]
fn declaration_attributes_never_erase_a_shared_tag_layout() {
    assert_eq!(
        kinds(
            "struct A { int a; }; struct B { double b; }; __attribute__((unused)) static struct A \
             ua; struct A g(void); struct B g(void); _Alignas(8) struct A aligned; extern struct \
             A obj; extern int obj;",
            gnu17()
        ),
        [
            SemanticErrorKind::IncompatibleDeclaration,
            SemanticErrorKind::IncompatibleDeclaration,
        ]
    );
    assert_eq!(
        tag_layout(
            "struct A { int a; }; __attribute__((unused)) static struct A ua; _Alignas(8) struct \
             A b;",
            gnu17(),
            "A"
        ),
        Some(Layout { size: 4, align: 4 })
    );
}

#[test]
fn modeled_layout_attributes_preserve_redeclaration_constraints() {
    // Function, pointer and member attributes that do not change layout keep
    // the declared type, so later conflicts are still found.
    assert_eq!(
        kinds(
            "extern int printf(const char *, ...) __attribute__((__format__(__printf__, 1, 2))); \
             extern long printf(const char *, ...); int *__attribute__((unused)) p; long *p;",
            gnu17()
        ),
        [
            SemanticErrorKind::IncompatibleDeclaration,
            SemanticErrorKind::IncompatibleDeclaration,
        ]
    );
    // x86-64 ignores calling conventions; pointer-size modifiers change layout.
    assert_eq!(
        kinds(
            "void __cdecl c(void); int c(void); int *__ptr32 r; long r;",
            gnu17().with_msvc_extensions(true)
        ),
        [SemanticErrorKind::IncompatibleDeclaration]
    );
    // Alignment retains C type identity; scalar modes select a real type.
    assert_eq!(
        kinds(
            "int x __attribute__((aligned(16))); extern long x; int \
             *__attribute__((__aligned__(8))) q; long q; int m __attribute__((mode(DI))); long m;",
            gnu17()
        ),
        [
            SemanticErrorKind::IncompatibleDeclaration,
            SemanticErrorKind::IncompatibleDeclaration
        ]
    );
    assert_eq!(
        tag_layout(
            "struct S { int a __attribute__((unused)); char b; };",
            gnu17(),
            "S"
        ),
        Some(Layout { size: 8, align: 4 })
    );
    assert_eq!(
        tag_layout(
            "struct S { int a; char b __attribute__((aligned(8))); };",
            gnu17(),
            "S"
        ),
        Some(Layout {
            size:  16,
            align: 8,
        })
    );
}

#[test]
fn unanalyzed_redeclarations_inherit_the_previous_kind() {
    assert_eq!(
        kinds(
            "int f(void); extern __typeof__(f) f; __typeof__(f) f; int g(void) { return 0; } \
             extern __typeof__(g) g __asm__(\"g_alias\"); void h(void) { f(); g(); }",
            gnu17()
        ),
        []
    );
    // The reserved `__typeof__` is no extension diagnostic even when
    // pedantic, as in GCC and Clang.
    assert_eq!(
        extensions(
            "int f(void); extern __typeof__(f) f;",
            pedantic(CStandard::C99, false)
        ),
        Vec::<String>::new()
    );
}

#[test]
fn repeated_typedefs_are_a_c11_extension_before_c11() {
    // GCC and Clang accept a typedef repeated with the same type in every
    // mode, in GNU modes too, and report it before C11 as a C11 feature: GCC
    // only when pedantic, and Clang by default (`-Wtypedef-redefinition`).
    // MSVC's vcruntime.h repeats the resource stddef.h's typedefs.
    let source = "typedef int t; typedef int t; typedef long u; typedef int u;";
    for standard in [
        CStandard::C89,
        CStandard::C99,
        CStandard::C11,
        CStandard::C23,
    ] {
        for gnu in [false, true] {
            let allow = CompilerConfiguration::new(standard, ExtensionPolicy::Allow)
                .with_gnu_extensions(gnu);
            assert_eq!(
                kinds(source, allow.with_compiler_identity(CompilerIdentity::Gcc)),
                [SemanticErrorKind::TypedefRedeclaration],
                "{standard:?} {gnu}"
            );
            let reported = if standard < CStandard::C11 {
                &["'typedef redefinition' is a C11 extension"][..]
            } else {
                &[]
            };
            assert_eq!(
                extensions("typedef int t; typedef int t;", pedantic(standard, gnu)),
                reported,
                "{standard:?} {gnu}"
            );
            assert_eq!(
                extensions("typedef int t; typedef int t;", allow),
                reported,
                "{standard:?} {gnu}"
            );
        }
    }
    // A variably modified typedef is never redefined.
    assert_eq!(
        kinds(
            "void f(int n) { typedef int a[n]; typedef int a[n]; }",
            gnu17()
        ),
        [SemanticErrorKind::TypedefRedeclaration]
    );
}

#[test]
fn members_through_pointers_to_unanalyzed_types_are_opaque() {
    // `->` must not assume that an unanalyzed pointee has no such member, as
    // `.` on an unanalyzed object already does not. shlobj_core.h reads
    // members through `const ITEMIDLIST __unaligned *`.
    assert_eq!(
        kinds(
            "struct T { int a; } t; __typeof__(t) *v; int h(void) { return v->a + (*v).a + \
             v->missing; } struct T *w; int g(void) { return w->missing; }",
            gnu17()
        ),
        [
            SemanticErrorKind::InvalidMemberAccess,
            SemanticErrorKind::InvalidMemberAccess
        ]
    );
    assert_eq!(
        kinds(
            "typedef struct L { struct { unsigned short cb; } mkid; } L; typedef const L \
             __unaligned *P; int f(P p) { return p->mkid.cb; }",
            gnu17().with_msvc_extensions(true)
        ),
        []
    );
}

#[test]
fn enums_use_the_gcc_x86_64_compatible_integer_type() {
    for configuration in [CompilerConfiguration::default(), gnu17()] {
        assert_eq!(
            kinds(
                "enum E {A, B}; unsigned int f(void); enum E f(void); int x[(enum E)-1 > 0 ? 1 : \
                 -1]; enum N {M = -1}; int g(void); enum N g(void); int y[(enum N)-1 < 0 ? 1 : \
                 -1]; int z[A - 1 < 0 ? 1 : -1]; void h(enum E e) { int w[e - 1 > 0 ? 1 : 1]; }",
                configuration
            ),
            []
        );
        assert_eq!(
            kinds(
                "enum E {A}; int f(void); enum E f(void); enum N {M = -1}; unsigned g(void); enum \
                 N g(void);",
                configuration
            ),
            [
                SemanticErrorKind::IncompatibleDeclaration,
                SemanticErrorKind::IncompatibleDeclaration,
            ]
        );
    }
    assert_eq!(
        tag_layout("enum L {P = 0x100000000L};", gnu17(), "L"),
        Some(Layout { size: 8, align: 8 })
    );
    assert_eq!(
        tag_layout("enum L {P = -1, Q = 0x7fffffff};", gnu17(), "L"),
        Some(Layout { size: 4, align: 4 })
    );
}

#[test]
fn enumerators_beyond_int_are_a_policy_extension() {
    let source = "enum { HI = 0x80000000, ALL = 0xFFFFFFFF, NEXT }; int t[HI > 0 ? 1 : -1]; int \
                  u[NEXT == 0x100000000L ? 1 : -1];";
    assert_eq!(kinds(source, gnu17()), []);
    assert_eq!(kinds(source, CompilerConfiguration::default()), []);
    assert_eq!(
        extensions(source, pedantic(CStandard::C99, false)),
        [
            "'enumerator value outside the range of int' is a C23 extension",
            "'enumerator value outside the range of int' is a C23 extension",
            "'enumerator value outside the range of int' is a C23 extension",
        ]
    );
    assert_eq!(
        extensions(source, pedantic(CStandard::C23, false)),
        Vec::<String>::new()
    );
    assert_eq!(
        kinds("enum { N = -1, U = 0xFFFFFFFFFFFFFFFF };", gnu17()),
        [SemanticErrorKind::EnumeratorRange]
    );
}

#[test]
fn exceptional_array_bounds_are_variable_length_arrays() {
    let source = "void f(void) { int b[1/0]; int c[(1 << 31) / 4 + 1]; (void)b; }";
    assert_eq!(
        kinds(source, gnu17()),
        [SemanticErrorKind::InvalidArrayBound]
    );
    with_configuration(source, gnu17(), |_, s| {
        let b = s
            .bindings
            .iter()
            .find(|b| b.duration == Duration::Automatic)
            .unwrap();
        assert!(matches!(
            s.types.nodes[b.ty.index],
            TypeKind::Array(_, ArrayBound::Variable(_))
        ));
    });
    assert_eq!(
        kinds(
            "int g[1/0]; enum { E = 1/0 }; void h(int x) { switch (x) { case 1/0: break; } } \
             struct S { int w : 1/0; };",
            gnu17()
        ),
        [
            SemanticErrorKind::FileScopeVariableType,
            SemanticErrorKind::ConstantOverflow,
            SemanticErrorKind::ConstantOverflow,
            SemanticErrorKind::ConstantOverflow,
        ]
    );
}

#[test]
fn shifting_into_the_sign_bit_is_a_gnu_extension() {
    let source = "enum { F = 1 << 31 }; int x[(1 << 31) < 0 ? 1 : -1]; static int s = 1 << 31; \
                  int y[F < 0 ? 1 : -1];";
    assert_eq!(kinds(source, gnu17()), []);
    assert_eq!(kinds(source, CompilerConfiguration::default()), []);
    assert_eq!(
        extensions(source, pedantic(CStandard::C99, false)),
        ["'left shift into the sign bit' is a GNU extension"; 3]
    );
    // A shift of a negative value or past the sign bit wraps as GCC folds it,
    // reported only when pedantic; a count of the width or more stays
    // undefined and no constant.
    let source = "enum { G = 3 << 31, N = -1 << 4 }; static int s = -1 << 4; _Static_assert(G == \
                  -2147483648 && N == -16, \"wraps\");";
    assert_eq!(kinds(source, gnu17()), []);
    assert_eq!(
        extensions(source, pedantic(CStandard::C11, false)),
        [
            "'left shift past the sign bit' is a GNU extension",
            "'left shift of a negative value' is a GNU extension",
            "'left shift of a negative value' is a GNU extension",
        ]
    );
    assert_eq!(
        kinds("enum { H = 1 << 32, K = -1 << 32 };", gnu17()),
        [
            SemanticErrorKind::ConstantOverflow,
            SemanticErrorKind::ConstantOverflow,
        ]
    );
}

#[test]
fn shared_deep_typedefs_answer_variably_modified_queries_once() {
    use crate::test_support::processor_time::{
        assert_linear_cost,
        processor_time,
    };
    // Each declarator once walked the whole pointer chain of its typedef,
    // as long as the declarators are many.
    assert_linear_cost("deep typedefs", 60_000, |count| {
        let mut source = format!("typedef int {}P; P a0", "*".repeat(count));
        for index in 1..count {
            write!(source, ", a{index}").unwrap();
        }
        source.push(';');
        let (kinds, time) = processor_time("deep typedefs", || kinds(&source, gnu17()));
        assert_eq!(kinds, []);
        time
    });
}

#[test]
fn unnamed_bit_fields_do_not_align_records() {
    // Expectations come from Linux-target Clang static assertions.
    for (source, name, size, align) in [
        ("struct L1 {char a; int :4;};", "L1", 2, 1),
        ("struct L2 {char a; int :4; char b;};", "L2", 3, 1),
        ("union L3 {char c; int :3;};", "L3", 1, 1),
        ("union L4 {char c; int :12;};", "L4", 2, 1),
        ("struct L5 {char a; long :0; char b;};", "L5", 9, 1),
        ("union L6 {char c; int x:3;};", "L6", 4, 4),
    ] {
        assert_eq!(
            tag_layout(source, gnu17(), name),
            Some(Layout { size, align }),
            "{source}"
        );
    }
}

fn c11() -> CompilerConfiguration {
    CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow)
}

#[test]
fn anonymous_members_have_layout_names_and_initializers() {
    let records = "struct A { int a; union { int b; float c; }; int d; }; struct N { int x; \
                   struct { union { int y; char z; }; int w; }; };";
    for configuration in [c11(), gnu17()] {
        assert_eq!(
            tag_layout(records, configuration, "A"),
            Some(Layout {
                size:  12,
                align: 4,
            })
        );
        assert_eq!(
            tag_layout(records, configuration, "N"),
            Some(Layout {
                size:  12,
                align: 4,
            })
        );
    }
    with_configuration(records, c11(), |context, s| {
        let n = s
            .types
            .tags
            .iter()
            .find(|t| t.name.is_some_and(|n| context.string_cache.at(n) == "N"))
            .unwrap();
        let fields = n.fields.get();
        assert_eq!(
            fields
                .iter()
                .map(|f| (f.offset, f.path.len()))
                .collect::<Vec<_>>(),
            [(0, 1), (4, 3), (4, 3), (8, 2)]
        );
        assert!(n.members.get()[1].anonymous);
    });
    assert_eq!(
        kinds(
            &format!(
                "{records} void f(void) {{ struct A s = {{1, 2, 3}}; struct A t = {{.b = 2, .d = \
                 4}}; struct A u = {{.c = 1.0f}}; struct N n = {{.y = 1, .w = 2}}; s.b = 1; s.c = \
                 2.0f; s.d = 3; struct A *p = &s; p->b = 4; n.z = 'a'; int *q = &n.w; }}"
            ),
            c11()
        ),
        []
    );
    assert_eq!(
        kinds(
            "struct A { int a; union { int b; float c; }; int d; } e = {1, 2, 3, 4}; struct C { \
             const union { int b; }; } cs; void g(void) { cs.b = 1; cs.missing = 2; }",
            c11()
        ),
        [
            SemanticErrorKind::ExcessElements(errors::InitializedObject::Struct),
            SemanticErrorKind::ExpectedModifiableLvalue,
            SemanticErrorKind::InvalidMemberAccess,
        ]
    );
}

#[test]
fn anonymous_member_names_share_the_containing_namespace() {
    assert_eq!(
        kinds(
            "struct D { int a; union { int a; float f; }; }; struct E { union { int x; }; struct \
             { int x; }; }; struct F { struct { int y; }; int y; };",
            c11()
        ),
        [
            SemanticErrorKind::DuplicateMember,
            SemanticErrorKind::DuplicateMember,
            SemanticErrorKind::DuplicateMember,
        ]
    );
}

#[test]
fn msvc_tagged_anonymous_members_join_the_namespace() {
    assert_eq!(
        kinds(
            "struct T { int t; }; typedef struct T TT; struct S { struct T; int u; } s; struct R \
             { TT; } r; void f(void) { s.t = 1; r.t = 2; s.u = 3; }",
            gnu17().with_msvc_extensions(true)
        ),
        []
    );
}

#[test]
fn msvc_sized_integers_are_the_standard_integer_types() {
    // As in Clang, `__int8` is plain `char` and the wider spellings are
    // `short`, `int` and `long long`, so a typedef that one header spells
    // with `__int64` may be repeated with the standard spelling.
    let msvc = gnu17().with_msvc_extensions(true);
    assert_eq!(
        kinds(
            "typedef __int8 a; typedef char a; typedef signed __int8 b; typedef signed char b; \
             typedef unsigned __int8 c; typedef unsigned char c; typedef __int16 d; typedef short \
             d; typedef unsigned __int16 e; typedef unsigned short e; typedef __int32 f; typedef \
             int f; typedef __int32 unsigned g; typedef unsigned g; typedef __int64 h; typedef \
             long long h; typedef unsigned __int64 i; typedef unsigned long long i;",
            msvc
        ),
        []
    );
    // `long` is never one of them, even where it has the same width, and
    // their sizes are evaluated.
    assert_eq!(
        kinds(
            "typedef __int32 l; typedef long l; typedef __int8 s; typedef signed char s; int \
             z[sizeof(unsigned __int16) == 2 ? -1 : 1];",
            msvc.with_target(crate::target::Target::WindowsMsvc)
        ),
        [
            SemanticErrorKind::TypedefRedeclaration,
            SemanticErrorKind::TypedefRedeclaration,
            SemanticErrorKind::InvalidArrayBound,
        ]
    );
    // vcruntime.h's definitions agree with the resource stddef.h's.
    assert_eq!(
        kinds(
            "typedef unsigned __int64 size_t; typedef __int64 ptrdiff_t; typedef __SIZE_TYPE__ \
             size_t; typedef __PTRDIFF_TYPE__ ptrdiff_t; unsigned __int64 x = (unsigned __int64)1 \
             << 40; int y[sizeof(__int64) == 8 && (__int8)-1 < 0 ? 1 : -1];",
            CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
                .with_msvc_extensions(true)
                .with_target(crate::target::Target::WindowsMsvc)
        ),
        []
    );
}

#[test]
fn gnu_flexible_array_forms_are_policy_extensions() {
    let source = "union U { int a; int b[]; }; struct F { int n; int d[]; }; struct G { struct F \
                  f; int after; }; struct F arr[2]; struct E { int only[]; };";
    assert_eq!(kinds(source, gnu17()), []);
    assert_eq!(kinds(source, CompilerConfiguration::default()), []);
    assert_eq!(
        extensions(source, pedantic(CStandard::C17, true)),
        [
            "'flexible array member in a union' is a GNU extension",
            "'structure with a flexible array member nested in a structure' is a GNU extension",
            "'array of structures with a flexible array member' is a GNU extension",
            "'flexible array member in an otherwise empty structure' is a GNU extension",
        ]
    );
    for (name, size, align) in [("U", 4, 4), ("G", 8, 4), ("E", 0, 4)] {
        assert_eq!(
            tag_layout(source, gnu17(), name),
            Some(Layout { size, align }),
            "{name}"
        );
    }
    // A flexible array that is not the last structure member stays invalid.
    assert_eq!(
        kinds("struct H { int d[]; int n; };", gnu17()),
        [SemanticErrorKind::InvalidMember]
    );
}

#[test]
fn gnu_folding_accepts_classic_offsetof_and_constant_p() {
    let source = "struct S { int a; char b[8]; int c; }; static char buf[((unsigned \
                  long)&((struct S*)0)->c)]; int chk[sizeof(buf) == 12 ? 1 : -1]; enum { K = \
                  (unsigned long)&((struct S*)0)->b[3] }; int chk3[K == 7 ? 1 : -1];";
    assert_eq!(
        kinds(source, gnu17()),
        [SemanticErrorKind::FoldedArrayBound]
    );
    assert_eq!(
        kinds(source, pedantic(CStandard::C17, true)),
        [
            SemanticErrorKind::FoldedArrayBound,
            SemanticErrorKind::FoldedIntegerConstant
        ]
    );
    // Clang accepts this additional constant form even in ISO C99 mode.
    assert_eq!(
        kinds(
            "struct S { int a; int c; }; static char buf[((unsigned long)&((struct S*)0)->c)];",
            CompilerConfiguration::default()
        ),
        [SemanticErrorKind::FoldedArrayBound]
    );
    // GCC's builtin is constant in every mode and never implicitly declared.
    let builtin = "int x; static char b2[__builtin_constant_p(1) ? 4 : 8]; int c2[sizeof(b2) == 4 \
                   ? 1 : -1]; int c4[__builtin_constant_p(x) ? -1 : 1]; void *f(void *p) { return \
                   __builtin_memcpy(p, p, 1); }";
    assert_eq!(kinds(builtin, gnu17()), []);
    assert_eq!(kinds(builtin, CompilerConfiguration::default()), []);
}

/// Variably modified members: Clang rejects every one ("fields must have
/// a constant size"); GCC accepts them in block and prototype scope, where
/// lowering refuses the record by name, but not at file scope; TCC and
/// MSVC have none.
#[test]
fn members_cannot_have_variably_modified_types() {
    let source = "void f(int n) { struct { int (*p)[n]; int ok; } s; union { int a[n]; } u; s.ok \
                  = sizeof u; } void g(int k, struct { int a[k]; } *p);";
    for (identity, expected) in [
        (
            CompilerIdentity::Clang,
            [SemanticErrorKind::VariableMember; 3],
        ),
        (
            CompilerIdentity::Tcc,
            [SemanticErrorKind::FileScopeVariableType; 3],
        ),
    ] {
        assert_eq!(
            kinds(source, gnu17().with_compiler_identity(identity)),
            expected,
            "{identity:?}"
        );
    }
    assert_eq!(
        kinds(
            source,
            gnu17().with_compiler_identity(CompilerIdentity::Gcc)
        ),
        []
    );
    assert_eq!(
        kinds(
            "int n = 3; struct F { int a[n]; };",
            gnu17().with_compiler_identity(CompilerIdentity::Gcc)
        ),
        [SemanticErrorKind::FileScopeVariableType]
    );
}

/// GCC's record with a variably modified member is variable-sized, so the
/// uses GCC rejects for a VLA are rejected for it too; an array of
/// pointers to it, or to a VLA, has a constant size and may be
/// initialized.
#[test]
fn records_with_variably_modified_members_are_variable_sized() {
    use SemanticErrorKind as K;
    let gcc = gnu17().with_compiler_identity(CompilerIdentity::Gcc);
    for (statement, expected) in [
        ("struct S t = {0};", &[K::InvalidInitializer][..]),
        ("static struct S st;", &[K::FileScopeVariableType]),
        ("extern struct S et;", &[K::FileScopeVariableType]),
        ("(void)sizeof (struct S){0};", &[K::InvalidInitializer]),
        ("struct S f(void);", &[K::FileScopeVariableType]),
        (
            "goto in; { struct S u; in: (void)0; }",
            &[K::JumpIntoVariableScope],
        ),
        (
            "goto in2; { struct S *u = p; in2: (void)u; }",
            &[K::JumpIntoVariableScope],
        ),
        (
            "switch (n) { struct S w; case 1: break; }",
            &[K::SwitchIntoVariableScope],
        ),
        (
            "(void)_Generic(*p, struct S: 1, default: 0);",
            &[K::InvalidGenericSelection],
        ),
        (
            "(void)_Generic(p, struct S *: 1, default: 0);",
            &[K::InvalidGenericSelection],
        ),
        ("struct S *a[3] = {p, p, 0}; (void)a;", &[]),
        ("int (*v[2])[n] = {0, 0}; (void)v;", &[]),
        ("static struct S *sp; (void)sp;", &[]),
    ] {
        let source = format!(
            "void *vp; void h(int n) {{ struct S {{ int a; int b[n]; int c; }}; struct S *p = vp; \
             {statement} }}"
        );
        assert_eq!(kinds(&source, gcc), expected, "{statement}");
    }
}

#[test]
fn objects_larger_than_ptrdiff_max_are_rejected() {
    // GCC refuses an object above `PTRDIFF_MAX` bytes; Clang one whose size
    // needs more than 61 bits ("array is too large"), so each 2^62-byte
    // member and `fits` too, as measured on Clang 23.
    let source = "int big[sizeof(int) - 5]; char huge[0x7fffffffffffffffL][4]; struct H { char \
                  a[0x4000000000000000L]; char b[0x4000000000000000L]; char \
                  c[0x4000000000000000L]; char e; }; char fits[0x7fffffffffffffffL]; struct M { \
                  int m; char tail[sizeof(int) - 5]; };";
    assert_eq!(
        kinds(
            source,
            gnu17().with_compiler_identity(CompilerIdentity::Gcc)
        ),
        [SemanticErrorKind::ObjectTooLarge; 4]
    );
    assert_eq!(
        kinds(source, gnu17()),
        [SemanticErrorKind::ObjectTooLargeForClang; 7]
    );
}

#[test]
fn star_bounds_need_a_prototype_that_is_not_a_definition() {
    assert_eq!(
        kinds(
            "void ok(int a[*], int (*b)[*]); void def(int a[*]) {} void nested(int (*fp)(int \
             [*])) {} void inner(int (*p)[*]) {} int (*q)[*]; void h(void) { int (*r)[*]; }",
            gnu17()
        ),
        [
            SemanticErrorKind::DefinitionStarArray,
            SemanticErrorKind::DefinitionStarArray,
            SemanticErrorKind::InvalidStarBound,
            SemanticErrorKind::InvalidStarBound,
        ]
    );
}

#[test]
fn storage_constraints_have_distinct_kinds() {
    assert_eq!(
        kinds(
            "void f(void) { extern int a = 3; static int g(void); auto int h(void); typedef int \
             T(void); extern int ok(void); } register int r;",
            gnu17()
        ),
        [
            SemanticErrorKind::LinkedBlockInitializer,
            SemanticErrorKind::InvalidFunctionStorage,
            SemanticErrorKind::InvalidFunctionStorage,
            SemanticErrorKind::InvalidStorage,
        ]
    );
}

#[test]
fn bit_field_constraints_have_distinct_kinds() {
    assert_eq!(
        kinds(
            "int n; struct C { int a:33; float f:2; int x:0; int y:-1; int z:n; unsigned :0; };",
            gnu17()
        ),
        [
            SemanticErrorKind::InvalidBitFieldWidth,
            SemanticErrorKind::InvalidBitFieldType,
            SemanticErrorKind::NamedZeroWidthBitField,
            SemanticErrorKind::InvalidBitFieldWidth,
            SemanticErrorKind::InvalidConstant,
        ]
    );
}

#[test]
fn floating_constants_follow_iec_60559() {
    // Annex F gives infinities, NaNs and signed zeros as constant results.
    let source = "static double pinf = +1.0 / 0.0; static double ninf = -1.0 / 0.0; static double \
                  nan = 0.0 / 0.0; const double dnan = 1.0/0.0 - 1.0/0.0; long double big = \
                  5.9486574767861588254287966331400356538172e4931L + \
                  5.9486574767861588254287966331400356538172e4931L; double cmp[] = { (0.0 / 0.0), \
                  0.0 };";
    for configuration in [gnu17(), CompilerConfiguration::default()] {
        assert_eq!(kinds(source, configuration), []);
    }
    // NaN is unordered; negation keeps the sign of zero.
    assert_eq!(
        kinds(
            "int a[(0.0 / 0.0 != 0.0 / 0.0) ? 1 : -1]; int b[(0.0 / 0.0 == 0.0 / 0.0) ? -1 : 1]; \
             int c[(0.0 / 0.0 < 1.0 || 0.0 / 0.0 >= 1.0) ? -1 : 1]; int d[(1.0 / -0.0 < 0) ? 1 : \
             -1]; int e[(1.0 / 0.0 > 1e308) ? 1 : -1];",
            gnu17()
        ),
        []
    );
}

#[test]
fn pointers_to_unanalyzed_types_suppress_arithmetic_constraints() {
    assert_eq!(
        kinds(
            "typedef float V __attribute__((vector_size(16))); V f(const V *p, V *q, int i) { V a \
             = *p++; q[i] = p[0]; q[2] = (q[0] & (1 << q[1])) != 0; i = q - p; return *(p + 1); }",
            gnu17()
        ),
        [SemanticErrorKind::InvalidVectorOperand]
    );
}

#[test]
fn compound_literals_may_have_pointers_to_variable_arrays() {
    assert_eq!(
        kinds(
            "void f(void) { unsigned n = 10; typedef double T[n]; (double (*)[n])((unsigned char \
             (*)[sizeof (T)]){ 0 }); }",
            gnu17()
        ),
        []
    );
    assert_eq!(
        kinds(
            "struct S { int c, e[]; }; int foo(struct S *m, int r, int c) { int (*a)[][m->c] = \
             (int (*)[][m->c])&m->e; return (*a)[r][c]; }",
            gnu17()
        ),
        []
    );
    assert_eq!(
        kinds("void g(int n) { (void)(int [3][n]){ 0 }; }", gnu17()),
        [SemanticErrorKind::InvalidCompoundLiteral]
    );
}

#[test]
fn braced_strings_initialize_the_first_nested_array() {
    assert_eq!(
        kinds(
            "const char ca[2][3] = { \"12\" }; char va[2][3] = { \"123\" }; void f(void) { char \
             l[2][3] = { \"12\" }; }",
            gnu17()
        ),
        []
    );
    // A string that does not fit the array initializes its first element,
    // which an `int` cannot take from a pointer, as in Clang.
    assert_eq!(
        kinds("int a[3] = { \"ab\" };", gnu17()),
        [SemanticErrorKind::PointerConstraint(
            crate::configuration::DiagnosticGroup::IntConversion
        )]
    );
}

/// A sole braced string initializes the first element of an array that is
/// not of a character or wide kind the string fits (C99 §6.7.8p14-15 and
/// p17), as Clang accepts SQLite's `static const char *azEndings[] = {
/// "dll" };`. Character and wide arrays keep string initialization and its
/// diagnostics; an unbraced string still cannot initialize such an array.
#[test]
fn braced_strings_initialize_the_first_element_of_other_arrays() {
    for target in [
        crate::target::Target::LinuxGnu,
        crate::target::Target::WindowsMsvc,
    ] {
        let configuration = gnu17().with_target(target);
        assert_eq!(
            kinds(
                "static const char *a[] = { \"dll\" }; char *b[2] = { \"x\" }; const char *c[][2] \
                 = { \"x\" }; const char *d[][2] = { { \"x\" } }; void *e[] = { \"v\" }; struct S \
                 { const char *p; int n; } s[] = { \"x\" }; const char *f[] = { (\"p\") }; void \
                 g(void) { const char *h[] = { \"x\" }; static const char *i[1] = { \"x\" }; char \
                 j[] = { \"x\" }; unsigned char k[2] = { \"x\" }; char l[] = { u8\"x\" }; }",
                configuration
            ),
            [],
            "{target:?}"
        );
        for (source, expected) in [
            ("char *a[] = \"x\";", SemanticErrorKind::InvalidInitializer),
            ("int a[] = \"x\";", SemanticErrorKind::InvalidInitializer),
            // GCC and Clang warn and store the characters that fit.
            ("char a[1] = { \"xy\" };", SemanticErrorKind::ExcessString),
            (
                "long a[3] = { \"ab\" };",
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::IntConversion,
                ),
            ),
            (
                "char a[] = { L\"x\" };",
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::IntConversion,
                ),
            ),
            (
                "typedef __WCHAR_TYPE__ wchar_t; wchar_t a[] = { \"x\" };",
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::IntConversion,
                ),
            ),
        ] {
            assert_eq!(
                kinds(source, configuration),
                [expected],
                "{target:?}: {source}"
            );
        }
    }
}

#[test]
fn address_differences_within_one_object_are_constant() {
    let source = "struct { int a; char c; } v; static long i = ((char*)&(v.c)-(char*)&v); struct \
                  { char a, b, f[3]; } s; long j = s.f-&s.b; int z = (&\"Foobar\"[1] - \
                  &\"Foobar\"[0]); typedef struct { int x; char name[8]; } T; unsigned long o = \
                  (unsigned long) ((unsigned char *) &((T *) 0)->name - (unsigned char *) 0); int \
                  k[2]; long q = &k[1] - k;";
    for configuration in [gnu17(), CompilerConfiguration::default()] {
        assert_eq!(kinds(source, configuration), []);
    }
    for (source, expected) in [
        ("int k[4]; long q = &k[1] - k;", 1),
        ("int k[4]; long q = k - &k[3];", -3),
        (
            "struct {long a; char c;} v; long q = (char*)&v.c - (char*)&v;",
            8,
        ),
    ] {
        with_configuration(source, gnu17(), |context, s| {
            let errors = context.take_pending_errors();
            assert!(errors.is_empty(), "{source}: {errors:?}");
            let difference = s
                .expressions
                .iter()
                .find(|info| {
                    matches!(
                        info.expression.kind,
                        ExpressionType::Binary {
                            operator: BinaryOperator::Subtraction,
                            ..
                        }
                    )
                })
                .unwrap();
            assert_eq!(difference.integer.unwrap().value, expected, "{source}");
        });
    }
    assert_eq!(
        kinds("int x, y; long d = &x - &y;", gnu17()),
        [SemanticErrorKind::NonConstantInitializer]
    );
}

#[test]
fn gnu_modes_fold_static_const_integer_objects() {
    let source = "const char a = 0x42; const double b = (double) a; double e = a; double j[] = { \
                  (double) a, a, 1 + a }; static const int k = 4; enum { Z = k }; void f(void) { \
                  static const double l = 1 + a; }";
    assert_eq!(kinds(source, gnu17()), []);
    // Strict C99 reads of objects are not constant expressions (§6.6p7-8).
    assert_ne!(kinds(source, CompilerConfiguration::default()), []);
    assert_eq!(
        kinds(
            "volatile const int v = 1; int w = v; void g(void) { const int n = 2; static int s = \
             n; }",
            gnu17()
        ),
        [
            SemanticErrorKind::NonConstantInitializer,
            SemanticErrorKind::NonConstantInitializer,
        ]
    );
}

/// Thread storage is a duration, not a type, and keeps its constraints.
/// C11: §6.2.4 paragraph 4, p. 38; PDF p. 56; §6.7.1 paragraphs 3-4, p. 109;
/// PDF p. 127; §6.7.9 paragraph 4, p. 139; PDF p. 157.
#[test]
fn thread_storage_is_a_duration_with_its_constraints() {
    let source = "_Thread_local int a = 1; static __thread long b; int f(void) { static \
                  _Thread_local int c; extern __thread long b; int *p = &a; return *p + c + \
                  (int)b; }";
    with_configuration(source, c11(), |context, s| {
        assert_eq!(context.pending_error_count(), 0);
        let mut thread = Vec::new();
        for binding in s.bindings {
            if binding.duration == Duration::Thread {
                assert!(!s.types.unanalyzed(binding.ty));
                thread.push(context.string_cache.at(binding.name.name));
            }
        }
        assert_eq!(thread, ["a", "b", "c", "b"]);
    });
    assert_eq!(
        kinds(
            "int x; _Thread_local int x; __thread int y; extern int y; void g(void) { __thread \
             int z; } _Thread_local int h(void); void k(_Thread_local int p); int *q = &y; int \
             n(void); _Thread_local int m = n();",
            c11()
        ),
        [
            SemanticErrorKind::ThreadLocalAfterNonThreadLocal,
            SemanticErrorKind::NonThreadLocalAfterThreadLocal,
            SemanticErrorKind::ThreadLocalBlockScope,
            SemanticErrorKind::ThreadLocalFunction,
            SemanticErrorKind::InvalidParameter,
            SemanticErrorKind::NonConstantInitializer,
            SemanticErrorKind::NonConstantInitializer,
        ]
    );
}

/// MSVC `__declspec(thread)` is thread storage under another spelling, so
/// the object is not silently shared between threads. On MinGW the declspec
/// is a macro for a GNU attribute of the same name, which counts too.
/// MSVC extension: Microsoft Learn, "thread".
/// <https://learn.microsoft.com/en-us/cpp/cpp/thread>
#[test]
fn msvc_declspec_thread_is_thread_storage() {
    let msvc = gnu17().with_msvc_extensions(true);
    with_configuration(
        "__declspec(thread) int a = 1; static __declspec(thread) long b; __attribute__((thread)) \
         int c; int f(void) { static __declspec(thread) int d; return a + d; }",
        msvc,
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            let mut thread = Vec::new();
            for binding in s.bindings {
                if binding.duration == Duration::Thread {
                    thread.push(context.string_cache.at(binding.name.name));
                }
            }
            assert_eq!(thread, ["a", "b", "c", "d"]);
        },
    );
    assert_eq!(
        kinds(
            "int x; __declspec(thread) int x; void g(void) { __declspec(thread) int z; } \
             __declspec(thread) int h(void); int *q = &x; __declspec(thread) int y; int *r = &y;",
            msvc
        ),
        [
            SemanticErrorKind::ThreadLocalAfterNonThreadLocal,
            SemanticErrorKind::ThreadLocalBlockScope,
            SemanticErrorKind::ThreadLocalFunction,
            SemanticErrorKind::NonConstantInitializer,
        ]
    );
}

/// Microsoft's Windows Runtime headers declare `typedef enum E E;` before `enum
/// E`'s list. GCC and Clang accept the forward reference in every mode, with a
/// pedantic diagnostic only; the type stays incomplete until its list.
#[test]
fn forward_enum_references_are_an_extension_in_every_mode() {
    let source = "typedef enum E E; enum E { A = 2 }; E value = A; int a[sizeof(E) == sizeof(int) \
                  ? 1 : -1];";
    let strict = CompilerConfiguration::new(CStandard::C99, ExtensionPolicy::Allow);
    assert_eq!(kinds(source, strict), []);
    assert_eq!(
        extensions(source, pedantic(CStandard::C99, false)),
        ["'forward reference to an enum type' is a GNU extension"]
    );
    // Until its list, the enum is incomplete.
    assert_eq!(
        kinds("enum F *p; int n = sizeof(enum F);", strict),
        [SemanticErrorKind::InvalidSizeof]
    );
}

/// Microsoft's `__annotation`, which `TraceLoggingProvider.h` uses, takes
/// wide string literals with Microsoft extensions, as in Clang.
#[test]
fn annotation_takes_wide_string_literals() {
    let msvc = CompilerConfiguration::new(CStandard::C99, ExtensionPolicy::Allow)
        .with_target(crate::target::Target::WindowsMsvc)
        .with_msvc_extensions(true);
    for target in [
        crate::target::Target::WindowsMsvc,
        crate::target::Target::WindowsGnu,
    ] {
        let configuration = msvc.with_target(target);
        for source in [
            "void f(void) { __annotation(L\"a\", L\"b\"); }",
            "void f(void) { __annotation((L\"a\"), (((L\"b\")))); }",
            "void f(void) { __annotation((L\"a\" L\"b\")); }",
        ] {
            assert_eq!(kinds(source, configuration), [], "{target:?}: {source}");
        }
        assert_eq!(
            kinds(
                "void f(void) { __annotation(L\"a\", \"narrow\"); }",
                configuration
            ),
            [SemanticErrorKind::AnnotationArgument],
            "{target:?}: a narrow string"
        );
        // Clang also warns of the string plus an integer.
        assert_eq!(
            kinds(
                "void f(void) { __annotation((L\"a\" + 0)); }",
                configuration
            ),
            [
                SemanticErrorKind::StringPlusInt,
                SemanticErrorKind::AnnotationArgument
            ],
            "{target:?}: a string plus an integer"
        );
        // The UTF-16 prefix is a C11 token; C99 rejects it before semantics.
        let c11 = CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow)
            .with_target(target)
            .with_msvc_extensions(true);
        assert_eq!(
            kinds("void f(void) { __annotation(u\"a\"); }", c11),
            [SemanticErrorKind::AnnotationArgument],
            "{target:?}: UTF-16 is not a wide string"
        );
    }
}

/// Clang's `__builtin_assume` is `__assume` under another name, `-Wassume`
/// included, in every mode; `__builtin_unpredictable` gives its `long`
/// operand and has no side effects of its own. Only the Clang identities
/// have them: GCC 14 says `__has_builtin` is 0 for both, as `cl` and TCC
/// know neither.
#[test]
fn clang_assumptions_and_unpredictable_values_are_clangs() {
    use crate::configuration::DiagnosticGroup;
    let assume = SemanticErrorKind::ValueWarning(DiagnosticGroup::Assume);
    let source = "int g(int);\nlong f(int x) { __builtin_assume(x > 0); __builtin_assume(x++); \
                  __builtin_assume(g(x)); __builtin_assume(__builtin_unpredictable(x) > 1); \
                  return __builtin_unpredictable(x); }\n";
    for identity in [CompilerIdentity::Clang, CompilerIdentity::ClangCl] {
        for configuration in [
            CompilerConfiguration::default(),
            CompilerConfiguration::new(CStandard::C89, ExtensionPolicy::Deny),
        ] {
            assert_eq!(
                kinds(source, configuration.with_compiler_identity(identity)),
                [assume; 2],
                "{identity:?}"
            );
        }
    }
    for (identity, expected) in [
        (CompilerIdentity::Clang, 1),
        (CompilerIdentity::ClangCl, 1),
        (CompilerIdentity::Gcc, 0),
        (CompilerIdentity::Msvc, 0),
        (CompilerIdentity::Tcc, 0),
    ] {
        let source = format!(
            "#if __has_builtin(__builtin_assume) != {expected} || \
             __has_builtin(__builtin_unpredictable) != {expected}\n#error\n#endif\nint \
             following;\n"
        );
        assert_eq!(
            kinds(
                &source,
                CompilerConfiguration::default().with_compiler_identity(identity)
            ),
            [],
            "{identity:?}"
        );
    }
}

/// Microsoft's `__assume` of an operand with side effects ignores it, of
/// which Clang warns under `-Wassume` and `cl` says nothing; without
/// Microsoft extensions the name is undeclared.
#[test]
fn microsoft_assumptions_with_side_effects_warn_as_clang_does() {
    use crate::configuration::{
        CompilerIdentity,
        DiagnosticGroup,
    };
    let microsoft = CompilerConfiguration::default()
        .with_target(crate::target::Target::WindowsMsvc)
        .with_msvc_extensions(true);
    let source = "int g(int);\nvoid f(int x) { __assume(x > 0); __assume(x++); __assume(g(x)); }\n";
    assert_eq!(
        kinds(source, microsoft),
        [SemanticErrorKind::ValueWarning(DiagnosticGroup::Assume); 2]
    );
    assert_eq!(
        kinds(
            source,
            microsoft.with_compiler_identity(CompilerIdentity::Msvc)
        ),
        []
    );
    assert!(
        kinds(source, microsoft.with_msvc_extensions(false))
            .contains(&SemanticErrorKind::ImplicitFunctionDeclaration),
    );
}

/// `-Wassume` asks Clang's `Expr::HasSideEffects`: a call of a function
/// declared `const` or `pure`, or of a builtin Clang's tables mark so, has
/// only its operands' effects; `_Generic` and `__builtin_choose_expr` only
/// their selected operand's; a statement expression its contents', where an
/// `asm` statement has none; `sizeof` and `__builtin_offsetof` none; and
/// `va_arg` one. `__assume(&x)` also draws `-Wpointer-bool-conversion`.
/// Each line of `quiet` is silent in Clang 23 and each of `loud` warns.
#[test]
fn microsoft_assumptions_count_side_effects_as_clang_does() {
    use crate::configuration::{
        CompilerIdentity,
        DiagnosticGroup,
    };
    let microsoft = CompilerConfiguration::default()
        .with_target(crate::target::Target::WindowsMsvc)
        .with_msvc_extensions(true);
    let declarations = "__attribute__((const)) int fc(int);\n__attribute__((pure)) int \
                        fp(int);\nint f(void);\nint abs(int);\n__attribute__((const)) int \
                        (*pointer)(int);\nvolatile int v;\ndouble nan(const char *);\ndouble \
                        fma(double, double, double);\n";
    let quiet = [
        "fc(i)",
        "fp(i)",
        "(&fc)(i)",
        "abs(i)",
        "__builtin_expect(i, 1)",
        "__builtin_expect_with_probability(i, 1, 0.9)",
        "__builtin_powi(1.0, i) > 0",
        "__builtin_stdc_trailing_zeros(1u)",
        "__builtin_popcount(i)",
        "__builtin_nan(\"\") != 0",
        "nan(\"\") != 0",
        "fma(1.0, 2.0, 3.0) > 0",
        "__builtin_fmaf(1, 2, 3) > 0",
        "_Generic(i, int: 1, default: f())",
        "__builtin_choose_expr(1, i, f())",
        "({ int t = 1; t; })",
        "({ __asm__(\"nop\"); 1; })",
        "sizeof(int[n++]) > 0",
        "sizeof(v) == 4",
        "&v != 0",
        "(i, 1)",
    ];
    let loud = [
        "f()",
        "fc(f())",
        "fc(v)",
        "pointer(i)",
        "__builtin_popcount(f())",
        "__builtin_sqrt(1.0) > 0",
        "_Generic(i, int: f())",
        "__builtin_choose_expr(0, i, f())",
        "({ int t = f(); t; })",
        "v",
        "i++",
        "0 ? f() : 1",
        "__builtin_va_arg(ap, int)",
    ];
    let assume = SemanticErrorKind::ValueWarning(DiagnosticGroup::Assume);
    for (operands, warns) in [(&quiet[..], false), (&loud[..], true)] {
        for operand in operands {
            let source = format!(
                "{declarations}void t(int i, int n, __builtin_va_list ap) {{ __assume({operand}); \
                 }}\n"
            );
            let found = kinds(&source, microsoft);
            assert_eq!(found.contains(&assume), warns, "{operand}: {found:?}");
        }
    }
    // A math function's only under `-fno-math-errno`.
    let source = "void w(void) { __assume(__builtin_sqrt(1.0) > 0); }\n";
    assert_eq!(kinds(source, microsoft), [assume]);
    let relaxed = microsoft.with_relaxed_floating_point(
        crate::configuration::RelaxedFloatingPoint::NoMathErrno,
        true,
    );
    assert_eq!(kinds(source, relaxed), []);
    // `fma` everywhere but where the C library may set `errno` from it.
    let source =
        "double fma(double, double, double);\nvoid m(void) { __assume(fma(1.0, 2.0, 3.0) > 0); }\n";
    for target in [
        crate::target::Target::LinuxGnu,
        crate::target::Target::WindowsGnu,
    ] {
        assert_eq!(
            kinds(source, microsoft.with_target(target)),
            [],
            "{target:?}"
        );
    }
    for target in [
        crate::target::Target::LinuxMusl,
        crate::target::Target::Wasm32Wasi,
    ] {
        assert_eq!(
            kinds(source, microsoft.with_target(target)),
            [assume],
            "{target:?}"
        );
    }
    let source = "int x;\nvoid p(void) { __assume(&x); }\n";
    assert_eq!(
        kinds(source, microsoft),
        [SemanticErrorKind::Nonnull(
            DiagnosticGroup::PointerBoolConversion,
            always_nonnull::NonnullNote::Plain
        )]
    );
    assert_eq!(
        kinds(
            source,
            microsoft.with_compiler_identity(CompilerIdentity::Msvc)
        ),
        []
    );
}

/// A Microsoft intrinsic that a header declares with its own type stays the
/// intrinsic; a declaration of another type and a definition are errors,
/// as Clang's `conflicting types for '__va_start'` and `definition of
/// builtin function '__debugbreak'`. Without Microsoft extensions the names
/// are ordinary.
#[test]
fn microsoft_intrinsics_refuse_conflicting_declarations_and_definitions() {
    let microsoft = CompilerConfiguration::default()
        .with_target(crate::target::Target::WindowsMsvc)
        .with_msvc_extensions(true);
    let header = "typedef char *va_list;\n";
    for (source, expected) in [
        (
            "void __va_start(va_list *, ...);\nvoid __debugbreak(void);\nvoid __va_start(va_list \
             *, ...);\n",
            &[][..],
        ),
        (
            "int __debugbreak(void);\n",
            &[SemanticErrorKind::IncompatibleIntrinsicDeclaration],
        ),
        (
            "void __va_start(void *, ...);\n",
            &[SemanticErrorKind::IncompatibleIntrinsicDeclaration],
        ),
        (
            "void __va_start();\n",
            &[SemanticErrorKind::IncompatibleIntrinsicDeclaration],
        ),
        (
            "int __va_start(va_list *, ...);\n",
            &[SemanticErrorKind::IncompatibleIntrinsicDeclaration],
        ),
        (
            "void __debugbreak(void) { }\nvoid f(void) { __debugbreak(); }\n",
            &[SemanticErrorKind::IntrinsicDefinition],
        ),
        (
            "void __debugbreak(void);\nvoid __debugbreak(void) { }\n",
            &[SemanticErrorKind::IntrinsicDefinition],
        ),
    ] {
        let source = format!("{header}{source}");
        assert_eq!(kinds(&source, microsoft), expected, "{source}");
        assert_eq!(
            kinds(&source, microsoft.with_msvc_extensions(false)),
            [],
            "{source}"
        );
    }
}

/// `__builtin_complex` forms a complex type, which GCC reports before C99
/// and Clang does not; the reserved vector builtins are reported by
/// neither.
#[test]
fn reserved_builtin_reports_follow_the_identity() {
    let complex = "double _Complex z = __builtin_complex(1.0, 2.0);";
    let gcc = pedantic(CStandard::C89, true).with_compiler_identity(CompilerIdentity::Gcc);
    let reports = extensions(complex, gcc);
    assert!(
        reports
            .iter()
            .any(|report| report == "'__builtin_complex' is a C99 extension"),
        "{reports:?}"
    );
    let reports = extensions(complex, pedantic(CStandard::C89, true));
    assert!(
        !reports
            .iter()
            .any(|report| report.contains("__builtin_complex")),
        "{reports:?}"
    );
    assert_eq!(
        extensions(
            complex,
            pedantic(CStandard::C99, false).with_compiler_identity(CompilerIdentity::Gcc)
        ),
        Vec::<String>::new()
    );
    let vectors = "typedef int V __attribute__((vector_size(8))); typedef float W \
                   __attribute__((vector_size(8))); W f(V v) { return __builtin_convertvector(v, \
                   W); } double g(long x) { return __builtin_bit_cast(double, x); }";
    for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
        assert_eq!(
            extensions(
                vectors,
                pedantic(CStandard::C17, false).with_compiler_identity(identity)
            ),
            Vec::<String>::new(),
            "{identity:?}"
        );
    }
}
