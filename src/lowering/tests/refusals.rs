//! What lowering refuses: units with errors, and valid C outside the
//! supported subset, each reported at its syntax rather than lowered wrong.

use super::*;
use crate::diagnostics::ToDiagnostic;

#[test]
fn asm_collision_keeps_checking_later_function_bodies() {
    let errors = lower(
        "int a __asm__(\"same\")=1; int b __asm__(\"same\")=2;\nint f(int n){{static int same; \
         int *p=&same;}int a[n]; return 0;}\nint g(void){__asm__(\"\" :: \"y\"(1));return 1;}",
    )
    .unwrap_err();
    assert_eq!(errors.len(), 2, "{errors:?}");
    for construct in [
        "assembler labels",
        "inline assembly operands of this register class or type",
    ] {
        assert!(
            errors.iter().any(|error| error.ends_with(construct)),
            "{errors:?}"
        );
    }
}

/// The single error lowering reports for `source`.
#[track_caller]
fn refusal(source: &str) -> String {
    match lower(source) {
        | Ok(ir) => panic!("lowering accepted unsupported code:\n{source}\n{ir}"),
        | Err(errors) => {
            assert_eq!(errors.len(), 1, "{errors:?}");
            errors[0].clone()
        },
    }
}

#[test]
fn a_unit_with_errors_is_refused_whole() {
    assert_eq!(
        lower("int f(void) { return undeclared; }"),
        Err(vec![
            "code is not generated for a translation unit with errors".to_owned()
        ])
    );
}

#[test]
fn unsupported_constructs_name_themselves() {
    let cases = [(
        "void f(void) { __asm__(\"\" :: \"y\"(1)); }",
        "inline assembly operands of this register class or type",
    )];
    for (source, construct) in cases {
        let message = refusal(source);
        assert!(
            message.ends_with(construct),
            "{source}: expected {construct}, got {message}"
        );
    }
}

/// A type semantic analysis leaves unanalyzed is refused as unsupported,
/// naming why, rather than as a type that "was not analyzed".
#[test]
fn unmodeled_extension_types_are_refused_as_unsupported() {
    let message = refusal(
        "typedef int Ext __attribute__((ext_vector_type(4)));\nint f(void) { Ext d; return 0; }",
    );
    assert_eq!(
        message,
        "not yet supported by lowering: ext_vector_type types"
    );
}

#[test]
fn every_failing_function_is_reported() {
    let errors = lower(
        "typedef int Ext __attribute__((ext_vector_type(4)));
int f(void) { Ext d; return 0; }
int ok(int a) { return a; }
int g(int n) { __asm__(\"\" :: \"y\"(1)); return n; }",
    )
    .expect_err("two functions are unsupported");
    assert_eq!(errors.len(), 2, "{errors:?}");
}

#[test]
fn errors_point_at_their_syntax_and_render() {
    let tu = Bump::new();
    let source = tu.alloc_str("int f(int n) {\n  __asm__(\"\" :: \"y\"(1));\n  return 0;\n}\n");
    let mut context = Context::new(&tu);
    let unit = parse_translation_unit(
        &mut context,
        Path::new("<test>"),
        source,
        HeaderSearch::default(),
    );
    let sema = analyze_translation_unit(&mut context, &unit);
    let arena = Bump::new();
    let mut scratch = Bump::new();
    let errors = lower_translation_unit(
        &context,
        &unit,
        &sema,
        Target::LinuxGnu,
        &arena,
        &mut scratch,
    )
    .expect_err("x87 assembly operands are unsupported");
    let error = errors.errors[0];
    assert_eq!(
        error.kind,
        LoweringErrorKind::Unsupported(Construct::InlineAssemblyOperand)
    );
    let span = error.source.expect("the error has a source");
    let diagnostic = error.to_diagnostic(&context, span);
    assert_eq!(
        diagnostic.message,
        "not yet supported by lowering: inline assembly operands of this register class or type"
    );
}

#[test]
fn unsupported_type_diagnostics_retain_the_actual_construct() {
    for (source, construct) in [
        (
            "typedef int Ext __attribute__((ext_vector_type(4))); Ext value;",
            "ext_vector_type types",
        ),
        (
            "__attribute__((ext_vector_type(4))) int value;",
            "ext_vector_type types",
        ),
    ] {
        let errors = lower_with(
            source,
            crate::configuration::CompilerConfiguration::new(
                crate::configuration::CStandard::C23,
                crate::configuration::ExtensionPolicy::Allow,
            )
            .with_gnu_extensions(true),
        )
        .expect_err("specific construct is unsupported");
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
        let message = &errors[0];
        assert_eq!(
            message,
            &format!("not yet supported by lowering: {construct}"),
            "{source}"
        );
    }
    // These supported constructs were listed in the old generic refusal note.
    // They must still compile beside an unrelated unsupported type.
    let message = refusal(
        "_Thread_local int tls; __typeof__(int) ordinary; __attribute__((ext_vector_type(4))) int \
         value;",
    );
    assert!(message.ends_with("ext_vector_type types"), "{message}");
}

/// GCC lays out a record with a variably modified member at run time, and
/// so does lowering; a use it does not implement, such as an `asm` operand,
/// whose checked facts analysis does not retain, or a volatile copy, is
/// refused by name.
#[test]
fn records_with_variably_modified_members_lower_under_gcc() {
    let gcc = || {
        crate::configuration::CompilerConfiguration::default()
            .with_gnu_extensions(true)
            .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc)
    };
    for source in [
        "int f(int n) { struct s { int a; int b[n]; int c; } s; s.c = 3; return s.c; }",
        "void *vp, *vq; long f(int n) { struct s { int b[n]; } *p = vp, *q = vq; return p - q; }",
        "void *vp; int f(int n) { struct s { int b[n]; } *p = vp; p++; return p != 0; }",
        "void *vp; int f(int n) { struct s { int b[n]; } *p = vp; void *v = p + 1; return v != 0; \
         }",
        "void *vp; int f(int n) { struct s { int b[n]; } *p = vp; return p[1].b[0]; }",
        "void *vp; int f(int n) { struct s { int b[n]; } *p = vp; return (int)sizeof *p; }",
    ] {
        if let Err(errors) = lower_with(source, gcc()) {
            panic!("{source}: {errors:?}");
        }
    }
    for source in [
        "char *p; void f(int n) { __asm__ volatile(\"\" : \"=m\"(*(struct { char x[n]; } *)p)); }",
        "int f(int n) { struct s { int a[n]; } s; volatile struct s *p = &s; struct s t; t = *p; \
         return t.a[0]; }",
    ] {
        let errors = lower_with(source, gcc()).expect_err("the use is unsupported");
        assert_eq!(
            errors,
            [
                "not yet supported by lowering: this use of a structure or union with a member of \
                 variable size"
            ],
            "{source}"
        );
    }
}

/// GCC gives a C23 `auto` object inferred from a bit-field the bit-field's
/// own type, which lowering has no type for; Clang rejects the operand.
#[test]
fn objects_inferred_from_bit_fields_are_refused_under_gcc() {
    // GCC keeps the field's type through parentheses, a comma, an
    // assignment, an update and a statement expression's result.
    for operand in [
        "s.u",
        "(s.u)",
        "(0, s.u)",
        "(s.u = 1)",
        "++s.u",
        "s.u++",
        "s.u--",
        "({ s.u; })",
    ] {
        let errors = lower_with(
            &format!(
                "struct s {{ unsigned u : 2; }} s; int f(void) {{ auto y = {operand}; return y; }}"
            ),
            crate::configuration::CompilerConfiguration::new(
                crate::configuration::CStandard::C23,
                crate::configuration::ExtensionPolicy::Allow,
            )
            .with_gnu_extensions(true)
            .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc),
        )
        .expect_err("a bit-field's type is unsupported");
        assert_eq!(
            errors,
            ["not yet supported by lowering: types inferred from bit-fields"],
            "{operand}"
        );
    }
}

/// File-scope basic assembly reaches the module in source order, with
/// concatenated literals joined, between whatever functions and objects
/// surround it (GCC manual, "Basic Asm").
#[test]
fn file_scope_asm_reaches_the_module_in_source_order() {
    let ir = lowered(
        "__asm__(\".globl s\\ns: ret\");\nint f(void) { return 1; }\n__asm__(\"# two\" \" \
         joined\");\nint x = 3;\n__asm__(\"# \\\"three\\\"\");",
    );
    let lines: Vec<&str> = ir
        .lines()
        .filter(|line| line.starts_with("module asm"))
        .collect();
    assert_eq!(
        lines,
        [
            "module asm \".globl s\\u{a}s: ret\"",
            "module asm \"# two joined\"",
            "module asm \"# \\u{22}three\\u{22}\"",
        ],
        "{ir}"
    );
}

/// Clang rejects qualifiers, operands and wide or Unicode templates at file
/// scope; lowering reports each in Clang's words, as invalid rather than as
/// valid C it cannot translate. A template with NUL or bytes that are not
/// UTF-8 is valid but cannot reach the assembler as written, so it is
/// unsupported. None is dropped.
#[test]
fn file_scope_asm_that_cannot_be_carried_is_reported() {
    for (source, message) in [
        (
            "__asm__ volatile(\"nop\");",
            "meaningless 'volatile' on asm outside function",
        ),
        (
            "__asm__ inline(\"nop\");",
            "meaningless 'inline' on asm outside function",
        ),
        (
            "__asm__(\"nop\" : );",
            "file-scope asm cannot have operands, clobbers or labels",
        ),
        (
            "__asm__(L\"nop\");",
            "cannot use wide string literal in 'asm'",
        ),
        (
            "__asm__(\"a\\0b\");",
            "not yet supported by lowering: file-scope assembly templates containing NUL or bytes \
             that are not UTF-8",
        ),
        (
            "__asm__(\"\\xff\");",
            "not yet supported by lowering: file-scope assembly templates containing NUL or bytes \
             that are not UTF-8",
        ),
    ] {
        assert_eq!(lower(source), Err(vec![message.to_owned()]), "{source}");
    }
}

/// An invalid file-scope asm renders as an error at its syntax without the
/// note that calls unsupported code valid C.
#[test]
fn invalid_file_scope_asm_does_not_claim_to_be_valid_c() {
    let tu = Bump::new();
    let source = tu.alloc_str("__asm__ volatile(\"nop\");\n");
    let mut context = Context::new(&tu);
    let unit = parse_translation_unit(
        &mut context,
        Path::new("<test>"),
        source,
        HeaderSearch::default(),
    );
    let sema = analyze_translation_unit(&mut context, &unit);
    let arena = Bump::new();
    let mut scratch = Bump::new();
    let errors = lower_translation_unit(
        &context,
        &unit,
        &sema,
        Target::LinuxGnu,
        &arena,
        &mut scratch,
    )
    .expect_err("volatile file-scope asm is invalid");
    let error = errors.errors[0];
    let span = error.source.expect("the error has a source");
    let diagnostic = error.to_diagnostic(&context, span);
    assert_eq!(
        diagnostic.message,
        "meaningless 'volatile' on asm outside function"
    );
    let rendered = format!("{diagnostic:?}");
    assert!(!rendered.contains("valid C"), "{rendered}");
}

#[test]
fn objects_of_four_gib_or_more_are_refused_rather_than_missing_facts() {
    // C99 §6.2.4p5 permits any complete automatic object; the IR's stack
    // slots and dense static images hold less than 4 GiB.
    for source in [
        "int f(void) { char s[0x100000000]; s[0] = 1; return s[0]; }",
        "int f(void) { return ((char[0x100000000]){0})[0]; }",
    ] {
        assert_eq!(
            refusal(source),
            "not yet supported by lowering: automatic objects of 4 GiB or more",
            "{source}"
        );
    }
    assert_eq!(
        // Within Clang's limit of 61 bits for an object's size.
        refusal("struct s { char a[0x1ffffffffffffff0], tail[]; }; struct s object = { { 0 } };"),
        "not yet supported by lowering: this static initializer"
    );
}

/// A `__builtin_` library alias names the symbol of its library function:
/// where the unit keeps an internal function of that spelling, the call
/// reaches it, as GCC's and Clang's `call strlen` binds to the local
/// symbol. An internal function of another type cannot take the builtin's
/// arguments, and stays refused.
/// C99: §7.1.3p1, p. 166; PDF p. 178. GNU extension: GCC manual, "Other
/// Builtins".
#[test]
fn builtin_aliases_call_the_internal_function_of_their_spelling() {
    let text = lower(
        "static __attribute__((used)) unsigned long strlen(const char *s) { return 70 + (s[0] == \
         'h'); } unsigned long f(const char *s) { return __builtin_strlen(s); }",
    )
    .unwrap_or_else(|error| panic!("{error:?}"));
    assert!(text.contains("function @strlen("), "{text}");
    assert!(text.contains("internal"), "{text}");
    let caller = text.split("function @f(").nth(1).expect("f is defined");
    assert!(caller.contains("call @strlen("), "{text}");
    assert_eq!(
        refusal(
            "static __attribute__((used)) int strlen(int x) { return x; } unsigned long f(const \
             char *s) { return __builtin_strlen(s); }"
        ),
        "not yet supported by lowering: this builtin"
    );
    // An unused internal function is not kept: the call is the library's.
    let text = lower(
        "static unsigned long strlen(const char *s) { return 70 + (s[0] == 'h'); } unsigned long \
         f(const char *s) { return __builtin_strlen(s); }",
    )
    .unwrap_or_else(|error| panic!("{error:?}"));
    assert!(text.contains("function @strlen(ptr"), "{text}");
    assert!(text.contains("external"), "{text}");
}

/// A conversion between a `_BitInt` wider than 128 bits and a decimal
/// floating type, which GCC computes with libgcc's routines, is refused by
/// name, either way (GCC's `bitint-10.c`), rather than stopping lowering as
/// a missing fact.
#[test]
fn wide_bit_int_decimal_conversions_are_refused_by_name() {
    let gcc = crate::configuration::CompilerConfiguration::default()
        .with_gnu_extensions(true)
        .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc);
    for source in [
        "void f(_BitInt(129) *x, _Decimal64 *y) { x[0] = y[0]; }",
        "void f(unsigned _BitInt(300) *x, _Decimal128 *y) { y[0] = x[0]; }",
    ] {
        let errors = lower_with(source, gcc).expect_err("the conversion is unsupported");
        assert_eq!(
            errors,
            [
                "not yet supported by lowering: a conversion between a _BitInt wider than 128 \
                 bits and a decimal floating type"
            ],
            "{source}"
        );
    }
}

/// A GNU vector of 8 GiB is aligned to its size, past the 2^31 bytes the
/// IR's alignment holds: refused by name rather than as a missing fact.
#[test]
fn vectors_aligned_past_the_ir_are_refused_by_name() {
    let message = refusal("typedef __attribute__((vector_size(1LL << 33))) int v;\nv g;");
    assert_eq!(
        message,
        "not yet supported by lowering: an object aligned to more than 2^31 bytes"
    );
}
