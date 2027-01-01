//! How declarations of one entity merge their attributes under GCC's
//! identity where `copy` meets them: block-scope `extern` declarations,
//! sections, `tls_model` and `common`. Written attributes keep main's
//! behaviour; a copied one behaves as written, gives GCC's effect, or is
//! refused naming `copy`.

use super::*;
use crate::configuration::{
    CompilerIdentity,
    DiagnosticGroup,
};

fn gnu(identity: CompilerIdentity) -> crate::configuration::CompilerConfiguration {
    crate::configuration::CompilerConfiguration::default()
        .with_gnu_extensions(true)
        .with_compiler_identity(identity)
}

/// The kinds of the semantic diagnostics `source` gives under `identity`.
fn kinds(source: &str, identity: CompilerIdentity) -> Vec<SemanticErrorKind> {
    let mut kinds = Vec::new();
    with_configuration(source, gnu(identity), |context, _| {
        kinds = context
            .take_pending_errors()
            .iter()
            .filter_map(|error| match error {
                | TranslationError::Semantic(error) => Some(error.kind),
                | _ => None,
            })
            .collect();
    });
    kinds
}

/// Whether `source` is refused naming `copy` under GCC's identity.
fn refused(source: &str) -> bool {
    kinds(source, CompilerIdentity::Gcc).contains(&SemanticErrorKind::UnsupportedCopy)
}

/// A block-scope `extern` declaration's alignment stays main's under both
/// identities; GCC 14's merging of it into the object's other declarations
/// is an open item. A `copy` on a block-scope declaration with linkage that
/// would carry anything is refused naming `copy`; one carrying nothing
/// changes nothing, as in GCC.
/// C99: §6.2.2 paragraph 4, p. 30; PDF p. 42.
#[test]
fn block_scope_extern_declarations_keep_main_s_alignment() {
    let source = "void g(void) { extern __attribute__((aligned(32))) int dst; }\nint dst;\nlong A \
                  = __alignof__(dst);\n";
    for identity in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
        with_configuration(source, gnu(identity), |context, unit| {
            assert_eq!(context.error_count(), 0, "{identity:?}");
            let binding = unit
                .bindings
                .iter()
                .rposition(|b| context.string_cache.at(b.name.name) == "dst")
                .unwrap();
            assert_eq!(
                unit.types.storage_alignment(unit.bindings[binding].ty),
                Some(4),
                "{identity:?}"
            );
        });
    }
    assert!(refused(
        "__attribute__((aligned(32))) int src;\nvoid g(void) { extern __attribute__((copy(src))) \
         int dst; }\nint dst;\n"
    ));
    assert_eq!(
        kinds(
            "int src;\nvoid g(void) { extern __attribute__((copy(src))) int dst; }\nint dst;\n",
            CompilerIdentity::Gcc
        ),
        []
    );
}

/// A copied section behaves exactly as the same section written on the
/// destination: written sections keep main's verdict, a warning for two,
/// and bcc does not diagnose a section type conflict (an open item).
/// GNU extension: GCC manual, "Common Variable Attributes", `section`.
#[test]
fn copied_sections_behave_as_written_ones() {
    for (written, copied) in [
        (
            "__attribute__((section(\".d1\"), section(\".s1\"))) int dst;\n",
            "__attribute__((section(\".s1\"))) int src;\n__attribute__((section(\".d1\"), \
             copy(src))) int dst;\n",
        ),
        (
            "__attribute__((section(\".s1\"))) const int dst = 4;\n",
            "__attribute__((section(\".s1\"))) int src;\n__attribute__((copy(src))) const int dst \
             = 4;\n",
        ),
    ] {
        let mut copied_kinds = kinds(copied, CompilerIdentity::Gcc);
        assert!(
            !copied_kinds.contains(&SemanticErrorKind::UnsupportedCopy),
            "{copied}"
        );
        copied_kinds.retain(|&kind| kind != SemanticErrorKind::SectionMismatch);
        let mut written_kinds = kinds(written, CompilerIdentity::Gcc);
        written_kinds.retain(|&kind| kind != SemanticErrorKind::SectionMismatch);
        assert_eq!(copied_kinds, written_kinds, "{copied}");
    }
}

/// GCC's identity accepts a valid `tls_model` silently and does not apply
/// it, written or copied, as GCC accepts it; GCC's warnings where GCC
/// ignores it and its error for an unknown model stay. Clang's identity is
/// silent.
/// GNU extension: GCC manual, "Common Variable Attributes", `tls_model`.
#[test]
fn tls_model_is_accepted_silently_where_gcc_is() {
    let warning = SemanticErrorKind::AttributeWarning(DiagnosticGroup::GccAttributes);
    for silent in [
        "__thread int a __attribute__((tls_model(\"initial-exec\")));\n",
        "__thread int src \
         __attribute__((tls_model(\"initial-exec\")));\n__attribute__((copy(src))) __thread int \
         dst;\n",
    ] {
        assert_eq!(kinds(silent, CompilerIdentity::Gcc), [], "{silent}");
    }
    for warned in [
        "int b __attribute__((tls_model(\"initial-exec\")));\n",
        "int f(void) __attribute__((tls_model(\"local-exec\")));\n",
        "__thread int src \
         __attribute__((tls_model(\"initial-exec\")));\n__attribute__((copy(src))) int dst;\n",
    ] {
        assert_eq!(kinds(warned, CompilerIdentity::Gcc), [warning], "{warned}");
    }
    assert_eq!(
        kinds(
            "__thread int c __attribute__((tls_model(\"bogus\")));\n",
            CompilerIdentity::Gcc
        ),
        [SemanticErrorKind::AttributeError]
    );
    assert_eq!(
        kinds(
            "__thread int a __attribute__((tls_model(\"initial-exec\")));\n",
            CompilerIdentity::Clang
        ),
        []
    );
}

/// A declaration with an implicit `int` has no specifier for GCC's caret:
/// the diagnostic points at the attribute instead.
/// C90: §6.5.2 (implicit `int`).
#[test]
fn tls_model_on_an_implicit_int_points_at_the_attribute() {
    let source = "f(void) __attribute__((tls_model(\"local-exec\")));\nstatic __thread x \
                  __attribute__((tls_model(\"initial-exec\")));\n";
    let configuration = crate::configuration::CompilerConfiguration::new(
        CStandard::C89,
        crate::configuration::ExtensionPolicy::Allow,
    )
    .with_gnu_extensions(true)
    .with_compiler_identity(CompilerIdentity::Gcc);
    with_configuration(source, configuration, |context, _| {
        // GCC's warning that `f` is no variable, at the attribute.
        assert_eq!(context.take_pending_errors().len(), 1);
    });
}

/// A copied `common` or `nocommon` on a declaration that defines nothing
/// is dropped, as GCC drops it (the object's last definition decides);
/// on a definition it applies.
#[test]
fn copied_common_applies_on_definitions_only() {
    for (source, expected) in [
        (
            "__attribute__((common)) int src;\n__attribute__((copy(src))) extern int dst;\nint \
             dst;\n",
            None,
        ),
        (
            "__attribute__((common)) int src;\n__attribute__((copy(src))) int dst;\n",
            Some(true),
        ),
    ] {
        with_configuration(source, gnu(CompilerIdentity::Gcc), |context, unit| {
            assert_eq!(context.error_count(), 0, "{source}");
            let binding = unit
                .bindings
                .iter()
                .rposition(|b| context.string_cache.at(b.name.name) == "dst")
                .unwrap();
            let common = unit
                .entity_attributes(binding)
                .and_then(|attributes| attributes.common);
            assert_eq!(common, expected, "{source}");
        });
    }
}

/// `copy` naming the entity its own first declaration declares is GCC's
/// "undeclared"; on a later declaration it names the earlier one.
#[test]
fn copy_naming_its_own_first_declaration_is_undeclared() {
    assert_eq!(
        kinds(
            "extern int a __attribute__((copy(a), aligned(32)));\nint a = 1;\n",
            CompilerIdentity::Gcc
        ),
        [SemanticErrorKind::AttributeError]
    );
    assert_eq!(
        kinds(
            "int dst;\n__attribute__((copy(dst))) int dst;\n",
            CompilerIdentity::Gcc
        ),
        []
    );
}

/// On an anonymous structure member GCC gives `copy` to the member's type,
/// which a source of a plain type does not change.
#[test]
fn copy_on_an_anonymous_member_changes_nothing() {
    let source = "__attribute__((aligned(32))) int v0;\nstruct S1 { char c; \
                  __attribute__((copy(v0))) struct { int a; }; } \
                  v1;\n_Static_assert(sizeof(struct S1) == 8, \"GCC 14: 8\");\n";
    assert_eq!(kinds(source, CompilerIdentity::Gcc), []);
}

/// A weak reference GCC's `copy` makes of the destination bcc gives no
/// copy: it is refused naming `copy`.
#[test]
fn copy_of_a_weak_reference_is_refused() {
    assert!(refused(
        "extern int tgt(int);\nstatic int src(int) __attribute__((weakref(\"tgt\")));\nstatic int \
         dst(int) __attribute__((copy(src)));\nint u(void) { return dst(1); }\n"
    ));
}

/// A copy from a variable holding a function type that carries anything,
/// on its declaration or through a typedef, is refused naming `copy`: no
/// such class is measured (the closed-world rule). One carrying nothing
/// changes nothing.
#[test]
fn copies_from_function_pointers_carrying_anything_are_refused() {
    for source in [
        "void (*src)(void) __attribute__((noreturn));\n__attribute__((copy(src))) void \
         (*dst)(void);\n",
        "int (*src)(const char *, ...) __attribute__((format(printf, 1, \
         2)));\n__attribute__((copy(src))) int (*dst)(const char *, ...);\n",
        "void (*src[2])(void) __attribute__((noreturn));\n__attribute__((copy(src))) void \
         (*dst[2])(void);\n",
        "typedef void (*F)(void) __attribute__((noreturn));\nF src;\n__attribute__((copy(src))) F \
         dst;\n",
        "void (*src)(void) __attribute__((noreturn));\nstruct T { __attribute__((copy(src))) void \
         (*m)(void); } t;\n",
    ] {
        assert!(refused(source), "{source}");
    }
    assert_eq!(
        kinds(
            "void (*src)(void);\n__attribute__((copy(src))) void (*dst)(void);\n",
            CompilerIdentity::Gcc
        ),
        []
    );
}

#[test]
fn copies_of_a_function_pointer_s_own_attributes_are_carried() {
    // `aligned` and `section` are the variable's, not its function type's:
    // GCC copies them as from any variable, which is measured.
    let copied = "__attribute__((aligned(32), section(\".s1\"))) int \
                  (*src)(int);\n__attribute__((copy(src))) int \
                  (*dst)(int);\n_Static_assert(__alignof__(dst) == 32, \"\");\n";
    assert_eq!(kinds(copied, CompilerIdentity::Gcc), []);
    let plain = copied.replace("__attribute__((copy(src))) ", "");
    assert_ne!(kinds(&plain, CompilerIdentity::Gcc), []);
    // Onto a function GCC ignores the copy with its warning, as from any
    // variable.
    let onto_function = "void (*src)(void) __attribute__((noreturn));\n__attribute__((copy(src))) \
                         void dst(void);\n";
    let found = kinds(onto_function, CompilerIdentity::Gcc);
    assert!(!found.is_empty() && !refused(onto_function), "{found:?}");
}

/// GCC's `copy` gives what it is written on the attributes of the type of
/// what it names, or of the type that points to: from a pointer to a
/// packed structure GCC packs a member, and from a pointer to a `hardbool`
/// or `designated_init` type it rejects the copy. No such class is
/// measured, so each is refused naming `copy`.
#[test]
fn copies_carrying_a_pointee_type_s_attributes_are_refused() {
    for source in [
        "struct __attribute__((packed)) P { char c; int i; };\nstruct P *src;\nstruct T { char c; \
         __attribute__((copy(src))) struct P *m; };\n",
        "struct __attribute__((packed)) P { char c; int i; };\ntypedef struct P *PP;\nPP \
         src;\nstruct T { char c; __attribute__((copy(src))) int *m; };\n",
        "typedef char HB __attribute__((hardbool));\nHB *src;\n__attribute__((copy(src))) char \
         *dst;\n",
        "struct __attribute__((designated_init)) DS { int i; };\nstruct DS \
         *src;\n__attribute__((copy(src))) struct DS *dst;\n",
        "struct P;\nstruct P *src;\nstruct __attribute__((packed)) P { char c; int i; };\nstruct \
         T { char c; __attribute__((copy(src))) struct P *m; };\n",
    ] {
        assert!(refused(source), "{source}");
    }
}

/// What a source's type carries is read from the source's own declaration:
/// an unrelated typedef with attributes over the same type changes nothing.
#[test]
fn an_unrelated_attributed_typedef_does_not_taint_a_copy() {
    for source in [
        "typedef int printf_like(const char *, ...) __attribute__((format(printf, 1, 2)));\nint \
         __impl(const char *fmt, ...) { return 0; }\nextern __typeof(__impl) alias_name \
         __attribute__((alias(\"__impl\"), copy(__impl)));\n",
        "typedef void (*FPA)(void) __attribute__((aligned(16)));\nvoid \
         (*src)(void);\n__attribute__((copy(src))) void (*dst)(void);\n",
    ] {
        assert!(!refused(source), "{source}");
    }
    // A source declared through the attributed typedef carries it.
    assert!(refused(
        "typedef int printf_like(const char *, ...) __attribute__((format(printf, 1, \
         2)));\nprintf_like *src;\n__attribute__((copy(src))) int (*dst)(const char *, ...);\n"
    ));
}

/// GCC's `copy` reads one type of its source's: a variable's own type or
/// the one it points to, a function's own function type; never a
/// parameter's or the result's, an array's element or what a pointer to a
/// pointer reaches (the effect list's `level.` probes). What those carry
/// changes nothing and refuses nothing.
#[test]
fn copy_reads_only_the_levels_gcc_reads() {
    let packed = "struct __attribute__((packed)) P { char c; int i; };\n";
    for source in [
        "long __impl(struct P *a) { return 0; }\nextern __typeof(__impl) impl \
         __attribute__((alias(\"__impl\"), copy(__impl)));\n",
        "struct P *__impl(void) { return 0; }\nextern __typeof(__impl) impl \
         __attribute__((alias(\"__impl\"), copy(__impl)));\n",
        "void src(struct P);\nstruct T { char c; __attribute__((copy(src))) char *m; \
         };\n_Static_assert(__builtin_offsetof(struct T, m) == 8, \"\");\n",
        "struct P **src;\nstruct T { char c; __attribute__((copy(src))) char *m; \
         };\n_Static_assert(__builtin_offsetof(struct T, m) == 8, \"\");\n",
        "struct P *src[2];\nstruct T { char c; __attribute__((copy(src))) char *m; \
         };\n_Static_assert(__builtin_offsetof(struct T, m) == 8, \"\");\n",
        "void (*src)(struct P *);\nstruct T { char c; __attribute__((copy(src))) char *m; \
         };\n_Static_assert(__builtin_offsetof(struct T, m) == 8, \"\");\n",
    ] {
        let unit = format!("{packed}{source}");
        assert_eq!(kinds(&unit, CompilerIdentity::Gcc), [], "{unit}");
    }
    // Its own function type GCC reads: a typedef's `format` there is not
    // measured, and refused.
    assert!(refused(
        "typedef int F(const char *, ...) __attribute__((format(printf, 1, 2)));\nF src;\nint \
         dst(const char *, ...) __attribute__((copy(src)));\n"
    ));
}

/// GCC gives a function the declaration attributes of the typedef its
/// declaration specifiers name, and its `copy` carries them: the
/// typedef's alignment onto a member, at any declarator depth. Its
/// `warn_if_not_aligned` changes GCC's diagnostics there and is refused.
#[test]
fn copy_carries_a_function_s_specifier_typedef_alignment() {
    for declarator in ["*src(void)", "src(void)", "**src(void)"] {
        let unit = format!(
            "typedef int AI __attribute__((aligned(64)));\nAI {declarator};\nstruct T {{ char c; \
             __attribute__((copy(src))) int m; }};\n_Static_assert(__builtin_offsetof(struct T, \
             m) == 64, \"\");\n"
        );
        assert_eq!(kinds(&unit, CompilerIdentity::Gcc), [], "{unit}");
    }
    // A variable's own type's typedef alignment GCC's copy does not carry.
    assert_eq!(
        kinds(
            "typedef int AI __attribute__((aligned(64)));\nAI src;\nstruct T { char c; \
             __attribute__((copy(src))) int m; };\n_Static_assert(__builtin_offsetof(struct T, m) \
             == 4, \"\");\n",
            CompilerIdentity::Gcc
        ),
        []
    );
    assert!(refused(
        "typedef int W __attribute__((warn_if_not_aligned(16)));\nW *src(void);\nstruct T { char \
         c; __attribute__((copy(src))) int m; };\n"
    ));
}

/// A GNU list after the `*` of a function's result: a copy carries what
/// GCC passes on to the function and refuses what it keeps on the pointer
/// type. bcc gives a `noreturn` there as main does (to no function, where
/// GCC gives it to the function: a follow-up), so a copy from such a
/// function is refused too. A GNU list after a variable's `*` is refused.
#[test]
fn gnu_lists_after_a_result_pointer_are_carried_or_refused() {
    assert!(!refused(
        "void * __attribute__((noinline)) f(void);\n__attribute__((copy(f))) void *g(void);\n"
    ));
    for source in [
        "void * __attribute__((noreturn)) f(void);\n__attribute__((copy(f))) void *g(void);\n",
        "char * __attribute__((cold)) f(void);\n__attribute__((copy(f))) char *g(void);\n",
        "char * __attribute__((noreturn)) * f(void);\n__attribute__((copy(f))) char **g(void);\n",
        "int * __attribute__((section(\".s\"))) src;\n__attribute__((copy(src))) int *dst;\n",
    ] {
        assert!(refused(source), "{source}");
    }
}

/// GCC reads what a pointer variable points to, not its own pointer type:
/// a pointer typedef's attributes change nothing and refuse nothing.
#[test]
fn copy_does_not_read_a_pointer_variable_s_own_type() {
    for source in [
        "typedef int *P __attribute__((may_alias));\nP src;\n__attribute__((copy(src))) int \
         *dst;\n",
        "typedef int *P __attribute__((deprecated));\nP src;\n__attribute__((copy(src))) int \
         *dst;\n",
    ] {
        assert!(!refused(source), "{source}");
    }
}

/// GCC applies `noreturn` or an attribute it excludes (`pure`, `const`,
/// `malloc`, ...) by an order of its own across a function's declarations,
/// which bcc does not follow: a copy from such a function is refused,
/// whichever declaration writes them; one with `noreturn` alone is carried.
#[test]
fn copy_of_noreturn_beside_an_excluding_attribute_is_refused() {
    for source in [
        "__attribute__((pure, noreturn)) int f(int);\n__attribute__((copy(f))) int g(int);\n",
        "int f(int) __attribute__((const));\nint f(int) \
         __attribute__((noreturn));\n__attribute__((copy(f))) int g(int);\n",
        "void *f(int) __attribute__((malloc, noreturn));\n__attribute__((copy(f))) void *g(int);\n",
    ] {
        assert!(refused(source), "{source}");
    }
    assert!(!refused(
        "__attribute__((noreturn)) int f(int);\n__attribute__((copy(f))) int g(int);\n"
    ));
}

/// GCC's order costs time linear in a declaration under GCC's identity, in
/// a unit that spells `noreturn`: a declarator nested in many parentheses
/// lies outside the measured world at once, a long attribute list is read
/// once, and many conflicts on one line find the line's start once.
#[test]
fn gcc_order_costs_linear_time() {
    use crate::test_support::processor_time::{
        assert_linear_cost,
        processor_time,
    };
    crate::test_support::on_compilation_stack(|| {
        assert_linear_cost("nested parentheses", 16_000, |depth| {
            let nested = format!("{}f{}", "(".repeat(depth), ")".repeat(depth));
            let source = format!(
                "void g(void) __attribute__((noreturn));\nextern int {nested}(int);\nextern int \
                 {nested}(int);\n"
            );
            let (kinds, time) = processor_time("nested", || kinds(&source, CompilerIdentity::Gcc));
            assert_eq!(kinds, []);
            time
        });
        assert_linear_cost("long attribute lists", 40_000, |count| {
            let source = format!(
                "extern int f(int) __attribute__(({}noreturn));\nextern int f(int) \
                 __attribute__(({}noreturn));\n",
                "cold, ".repeat(count),
                "nothrow, ".repeat(count)
            );
            let (kinds, time) = processor_time("list", || kinds(&source, CompilerIdentity::Gcc));
            assert_eq!(kinds, []);
            time
        });
        // Each conflict is reported at its line's first token, which the
        // order finds once per line, not once per report.
        assert_linear_cost("conflicts on one line", 4_000, |count| {
            let mut source = String::new();
            for i in 0..count {
                std::fmt::Write::write_fmt(
                    &mut source,
                    format_args!("int f{i}(int) __attribute__((warn_unused_result, noreturn)); "),
                )
                .unwrap();
            }
            let (kinds, time) = processor_time("line", || kinds(&source, CompilerIdentity::Gcc));
            assert_eq!(kinds.len(), count);
            time
        });
    });
}
