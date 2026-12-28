//! Tests for the declaration semantic phase, C99 §6.2 and §6.7.

use std::path::Path;

use super::{
    types::{
        Layout,
        TagKind,
    },
    *,
};
use crate::translation_phases::TranslationError;

mod array_compound_literals;
mod assembly;
mod atomics;
mod attributes;
mod bfloat16;
mod bit_field_alignment;
mod bit_field_results;
mod bit_int_types;
mod bit_int_widths;
mod bits;
mod builtin_names;
mod checked_builtins;
mod clang_constants;
mod clear_padding;
mod compound_literal_statics;
mod compound_literal_storage;
mod constexpr_objects;
mod control_facts;
mod conventions;
mod conversion_walk;
mod correspondence;
mod decimal_float;
mod diagnostic_parity;
mod effects;
mod emission_work;
mod extra_warnings;
mod float128;
mod float_integer_conversions;
mod folded_nans;
mod fortify;
mod gcc_declaration_merging;
mod half_precision;
mod imaginary_constants;
mod inference;
mod initializer_plans;
mod int128;
mod int_float_text;
mod interchange_floats;
mod labels_as_values;
mod library_modes;
mod machine_entry;
mod main_function;
mod math_builtins;
mod mingw_inline;
mod parameter_notes;
mod pointer_integer_casts;
mod pointers;
mod pragma_pack;
mod predefined_identifiers;
mod prototypes;
mod record_layout;
mod registry;
mod resolved;
mod scalar_builtins;
mod statement_expressions;
mod storage_half;
mod targets;
mod transparent_unions;
mod type_generic;
mod unused;
mod vectors;

/// Takes the pending diagnostics, which must all be Clang's
/// `-Wimplicit-const-int-float-conversion`, and counts them.
fn int_float_warnings(context: &mut Context<'_>) -> usize {
    let warnings = context.take_pending_errors();
    for warning in &warnings {
        assert!(
            matches!(
                warning,
                TranslationError::Semantic(e) if e.kind == SemanticErrorKind::ValueWarning(
                    crate::configuration::DiagnosticGroup::ImplicitConstIntFloatConversion
                )
            ),
            "{warnings:?}"
        );
    }
    warnings.len()
}

fn with_source(source: &str, run: impl FnOnce(&mut Context<'_>, &SemanticTranslationUnit<'_>)) {
    with_configuration(
        source,
        crate::configuration::CompilerConfiguration::default(),
        run,
    );
}

#[test]
fn all_freestanding_headers_check_their_target_values() {
    with_source(
        include_str!("../../../tests/fixtures/freestanding/conformance.c"),
        |context, _| {
            assert_eq!(
                context.pending_error_count(),
                0,
                "{:?}",
                context.take_pending_errors()
            );
        },
    );
}

#[test]
fn builtin_va_list_is_complete_and_parameters_decay() {
    with_source(
        "__builtin_va_list ap; void f(__builtin_va_list parameter) { int \
         value=__builtin_va_arg(parameter,int); __builtin_va_end(parameter); }",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            let ap = s
                .bindings
                .iter()
                .find(|b| context.string_cache.at(b.name.name) == "ap")
                .unwrap();
            assert!(matches!(
                s.types.nodes[ap.ty.index],
                TypeKind::Array(_, ArrayBound::Constant(1))
            ));
            assert_eq!(
                s.types.layout(ap.ty),
                Some(crate::target::TargetLayout::LP64.va_list)
            );
            let parameter = s
                .bindings
                .iter()
                .find(|b| context.string_cache.at(b.name.name) == "parameter")
                .unwrap();
            assert!(matches!(
                s.types.nodes[parameter.ty.index],
                TypeKind::Pointer(_)
            ));
            let value = s.expressions.iter().find(|info| matches!(info.expression.kind, ExpressionType::Builtin(b) if b.keyword == super::super::preprocessing::KeywordTokenType::BuiltinVaArg)).unwrap();
            assert_eq!(s.types.nodes[value.ty.index], TypeKind::Scalar(Scalar::Int));
        },
    );
}

/// Analyzes `source` under `configuration`, without Clang's by-default
/// warnings about a discarded value and about functions without a
/// prototype, since these tests' statements and K&R definitions exist to be
/// analyzed: `unused.rs` and `tests/prototypes.rs` pin those warnings.
fn with_configuration(
    source: &str,
    configuration: crate::configuration::CompilerConfiguration,
    run: impl FnOnce(&mut Context<'_>, &SemanticTranslationUnit<'_>),
) {
    with_exact_configuration(
        source,
        configuration
            .with_warning_option(
                crate::configuration::DiagnosticGroup::UnusedValue,
                crate::configuration::WarningOption::Enable(false),
            )
            .with_warning_option(
                crate::configuration::DiagnosticGroup::DeprecatedNonPrototype,
                crate::configuration::WarningOption::Enable(false),
            ),
        run,
    );
}

fn with_exact_configuration(
    source: &str,
    configuration: crate::configuration::CompilerConfiguration,
    run: impl FnOnce(&mut Context<'_>, &SemanticTranslationUnit<'_>),
) {
    let tu = Bump::new();
    let source = tu.alloc_str(&format!("{source}\n"));
    let mut context = Context::with_configuration(&tu, configuration);
    let unit = crate::pipeline::parse_translation_unit(
        &mut context,
        Path::new("<input>"),
        source,
        crate::headers::HeaderSearch::default(),
    );
    let semantic = analyze(&mut context, &unit);
    run(&mut context, &semantic);
}

#[test]
fn canonical_types_and_declarator_precedence() {
    with_source(
        "int a; signed int b; int *p[3]; int (*q)[3]; int f(void);",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert_eq!(s.bindings[0].ty, s.bindings[1].ty);
            assert!(matches!(
                s.types.nodes[s.bindings[2].ty.index],
                TypeKind::Array(_, ArrayBound::Constant(3))
            ));
            assert!(matches!(
                s.types.nodes[s.bindings[3].ty.index],
                TypeKind::Pointer(_)
            ));
            assert_eq!(
                s.types.layout(s.bindings[2].ty),
                Some(Layout {
                    size:  24,
                    align: 8,
                })
            );
        },
    );
}

#[test]
fn enum_constants_array_sizes_and_layout() {
    with_source(
        "enum E { A=2, B=A*3, C=0 ? 1/0 : B+1 }; struct S {char c; int i; short s;}; int a[C];",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            let tag = s
                .types
                .tags
                .iter()
                .find(|t| t.kind == TagKind::Struct)
                .unwrap();
            assert_eq!(
                tag.layout.get(),
                Some(Layout {
                    size:  12,
                    align: 4,
                })
            );
            assert_eq!(
                tag.members
                    .get()
                    .iter()
                    .map(|m| m.offset)
                    .collect::<Vec<_>>(),
                [0, 4, 8]
            );
            assert_eq!(
                s.types.layout(s.bindings.last().unwrap().ty),
                Some(Layout {
                    size:  28,
                    align: 4,
                })
            );
        },
    );
}

#[test]
fn linkage_shadowing_and_composites() {
    with_source(
        "static int x; extern int x; extern int a[]; int a[4]; void f(int p) {int x; {int x;} \
         extern int a[4];}",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert_eq!(s.bindings[1].linkage, Linkage::Internal);
            assert_eq!(
                s.types.layout(s.bindings[3].ty),
                Some(Layout {
                    size:  16,
                    align: 4,
                })
            );
            assert_eq!(
                s.bindings
                    .iter()
                    .filter(|b| b.kind == BindingKind::Parameter
                        && s.scopes[b.scope].kind == ScopeKind::Function)
                    .count(),
                1
            );
        },
    );
}

#[test]
fn constraints_are_structured_and_source_backed() {
    with_source(
        "int x; double x; void f(void) {int y; int y;} enum E {A=-1,B=18446744073709551615ULL};",
        |context, _| {
            let kinds = context
                .take_pending_errors()
                .iter()
                .filter_map(|e| match e {
                    | TranslationError::Semantic(e) => Some(e.kind),
                    | _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                kinds,
                [
                    SemanticErrorKind::IncompatibleDeclaration,
                    SemanticErrorKind::DuplicateDeclaration,
                    SemanticErrorKind::EnumeratorRange
                ]
            );
        },
    );
}

#[test]
fn deeply_nested_pointer_and_blocks_do_not_recurse() {
    crate::test_support::on_compilation_stack(|| {
        let pointers = format!("int {}p;", "*".repeat(100_000));
        with_source(&pointers, |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert_eq!(
                s.types.layout(s.bindings[0].ty),
                Some(Layout { size: 8, align: 8 })
            );
        });
        let blocks = format!(
            "void f(void) {{{}int x;{}}}",
            "{".repeat(10_000),
            "}".repeat(10_000)
        );
        with_source(&blocks, |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert!(s.scopes.len() > 10_000);
        });
    });
}

#[test]
fn interning_compatibility_and_layout_are_iterative() {
    let tu = Bump::new();
    let scratch = Bump::new();
    let mut types = TypeInterner::new(&tu, &scratch, &crate::target::TargetLayout::LP64);
    let int = types.scalar(Scalar::Int);
    let long = types.scalar(Scalar::Long);
    let a = types.intern(TypeKind::Array(int, ArrayBound::Incomplete));
    let b = types.intern(TypeKind::Array(int, ArrayBound::Constant(3)));
    assert_eq!(types.composite(a, b), Some(b));
    assert_eq!(types.composite(int, long), None);
    let mut x = a;
    let mut y = b;
    for _ in 0..100_000 {
        x = types.intern(TypeKind::Pointer(x));
        y = types.intern(TypeKind::Pointer(y));
    }
    assert_eq!(types.composite(x, y), Some(y));
}

#[test]
fn integer_operations_apply_width_signedness_and_short_circuit_rules() {
    assert_eq!(Integer::int(i128::from(i32::MAX)).increment(), None);
    assert_eq!(
        Integer {
            value:  i128::from(u32::MAX),
            bits:   32,
            signed: false,
            wide:   None,
        }
        .binary(BinaryOperator::Addition, Integer::int(1))
        .unwrap()
        .value,
        0
    );
    assert_eq!(
        Integer::int(1).binary(BinaryOperator::LeftShift, Integer::int(32)),
        None
    );
    assert_eq!(Integer::int(-1).cast(32, false).value, i128::from(u32::MAX));
}

#[test]
fn integer_division_truncates_toward_zero_across_the_64_bit_range() {
    let divide = |op, l, r| Integer::int(l).binary(op, Integer::int(r)).unwrap().value;
    for (l, r, quotient, remainder) in [
        (7, 2, 3, 1),
        (-7, 2, -3, -1),
        (7, -2, -3, 1),
        (-7, -2, 3, -1),
    ] {
        assert_eq!(divide(BinaryOperator::Division, l, r), quotient);
        assert_eq!(divide(BinaryOperator::Modulo, l, r), remainder);
    }
    let unsigned_max = Integer {
        value:  i128::from(u64::MAX),
        bits:   64,
        signed: false,
        wide:   None,
    };
    let three = Integer {
        value:  3,
        bits:   64,
        signed: false,
        wide:   None,
    };
    assert_eq!(
        unsigned_max
            .binary(BinaryOperator::Division, three)
            .unwrap()
            .value,
        i128::from(u64::MAX / 3)
    );
    let long_min = Integer {
        value:  i128::from(i64::MIN),
        bits:   64,
        signed: true,
        wide:   None,
    };
    assert_eq!(
        long_min
            .binary(BinaryOperator::Modulo, Integer::int(3))
            .unwrap()
            .value,
        i128::from(i64::MIN % 3)
    );
    assert_eq!(
        long_min.binary(BinaryOperator::Division, Integer::int(-1)),
        None
    );
}

#[test]
fn casts_conditional_conversions_and_array_qualification() {
    with_source(
        "enum E {A=(int)1.75, B=(int)2.5L, C=1?-1:0U}; typedef int T[2]; const T a;",
        |context, s| {
            // The unsigned common type makes C a wide enumerator, which the
            // default Allow policy accepts as an extension.
            let errors = context.take_pending_errors();
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(s.bindings[0].value.unwrap().value, 1);
            assert_eq!(s.bindings[1].value.unwrap().value, 2);
            assert_eq!(s.bindings[2].value.unwrap().value, i128::from(u32::MAX));
            let ty = s.bindings.last().unwrap().ty;
            let TypeKind::Array(element, _) = s.types.nodes[ty.index] else {
                panic!("qualified array typedef");
            };
            assert!(element.qualifiers.contains(TypeQualifiers::CONST));
        },
    );
}

#[test]
fn sysv_aggregate_layout_matches_linux_clang_probes() {
    with_source(
        "struct Basic {char c; int i; short s;}; struct Nested {char c; struct Basic s; double \
         d;}; union Choice {char c[9]; long l; double d;}; struct Bits {char c; unsigned a:3; \
         unsigned b:5; unsigned :0; short s;}; struct Mixed {unsigned char a:4; unsigned b:4; \
         char c;}; struct Flexible {char c; long n; int tail[];};",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert_eq!(
                s.types
                    .tags
                    .iter()
                    .map(|t| t.layout.get().unwrap())
                    .collect::<Vec<_>>(),
                [
                    Layout {
                        size:  12,
                        align: 4,
                    },
                    Layout {
                        size:  24,
                        align: 8,
                    },
                    Layout {
                        size:  16,
                        align: 8,
                    },
                    Layout { size: 8, align: 4 },
                    Layout { size: 4, align: 4 },
                    Layout {
                        size:  16,
                        align: 8,
                    }
                ]
            );
            assert_eq!(s.types.tags[1].members.get()[2].offset, 16);
            assert_eq!(s.types.tags[3].members.get()[4].offset, 4);
            assert_eq!(s.types.tags[4].members.get()[2].offset, 1);
            assert_eq!(s.types.tags[5].members.get()[2].offset, 16);
        },
    );
}

#[test]
fn parameter_tags_and_enumerators_reach_definition_bodies() {
    with_source(
        "void f(enum E {A=3} p) {int x[A]; struct Local {int a;}; struct Local l;}",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            let array = s
                .bindings
                .iter()
                .find(|b| context.string_cache.at(b.name.name) == "x")
                .unwrap();
            assert_eq!(
                s.types.layout(array.ty),
                Some(Layout {
                    size:  12,
                    align: 4,
                })
            );
        },
    );
}

#[test]
fn every_source_prefix_recovers_and_terminates() {
    let source = "typedef int T; struct S {T a; unsigned b:3;}; enum E {A=1,B=A+2}; int f(T \
                  p[static 3]) {for(int i=0;i<3;i++){T v[B];} return p[0];}";
    for end in 0..=source.len() {
        with_source(&source[..end], |_, _| {});
    }
}

#[test]
fn old_style_definitions_merge_promoted_parameters() {
    with_source(
        "int f(int, double); int f(a,b) short a; float b; {return a;} int f();",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            let f = s.bindings.last().unwrap();
            let TypeKind::Function {
                parameters,
                prototype,
                ..
            } = s.types.nodes[f.ty.index]
            else {
                panic!("function type")
            };
            assert!(prototype);
            assert_eq!(parameters.len(), 2);
            assert!(matches!(
                s.types.nodes[parameters[1].index],
                TypeKind::Scalar(Scalar::Double)
            ));
        },
    );
    // GCC, Clang and TCC accept a prototype's `float` for a K&R `float`
    // parameter, which Clang warns about.
    with_source("void g(float); void g(a) float a; {}", |context, _| {
        assert_eq!(context.pending_error_count(), 1);
        assert_eq!(context.error_count(), 0);
    });
    with_source(
        "int f(double); int f(a) int a; {return a;}",
        |context, _| {
            assert_eq!(context.pending_error_count(), 1);
        },
    );
}

#[test]
fn outermost_parameter_arrays_and_flexible_member_constraints() {
    with_source(
        "void f(int a[static const 3][4]); extern void x; enum E {A=(int)(2.5)};",
        |context, _| {
            assert_eq!(context.pending_error_count(), 0);
        },
    );
    // Nesting and arrays of flexible structures are GNU extensions that the
    // strict policy rejects.
    with_configuration(
        "void x; void f(int a[3][static 4]); struct S {int a; int b[];}; struct T {struct S s;}; \
         struct S a[2];",
        crate::configuration::CompilerConfiguration::default()
            .with_extension_policy(crate::configuration::ExtensionPolicy::Deny),
        |context, _| {
            assert_eq!(context.pending_error_count(), 4);
        },
    );
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "diagnostic primary source range must be non-empty")]
fn semantic_diagnostic_positions_reject_empty_primary_ranges() {
    let tu = Bump::new();
    let context = Context::new(&tu);
    let error = SemanticError {
        extension_severity: None,
        gcc_werror:         false,
        kind:               SemanticErrorKind::UnknownTypedef,
        source_vectors:     SourceVectors::empty(),
        name:               None,
        previous:           None,
        highlights:         Default::default(),
        origin:             SourceVectors::default(),
        order:              ReportOrder::AtSite,
        parameter:          None,
        related:            RelatedNotes::default(),
        fix_it:             None,
        function_anchor:    SourceVectors::default(),
    };
    _ = crate::translation_phases::GetPosition::position(&error, &context);
}

#[test]
fn missing_typedef_binding_is_defensive_and_structured() {
    use crate::translation_phases::{
        GetPosition,
        SourcePosition,
    };

    let tu = Bump::new();
    let scratch = Bump::new();
    let mut context = Context::new(&tu);
    let file = context.add_synthetic_source_file(Path::new("<typedef>"), "\n  missing\n");
    let position = SourcePosition {
        index:  3,
        line:   2,
        column: 3,
    };
    let source = context.create_source_vectors(position, file, "missing".len());
    let name = Identifier::new(context.string_cache.intern("missing"), source);
    {
        let mut analyzer = Analyzer::new(&mut context, &scratch);
        analyzer.resolve_spec(
            TypeSpecifiers::TypedefName(name),
            TypeQualifiers::empty(),
            source,
            false,
        );
        while let Some(work) = analyzer.work.pop() {
            analyzer.step(work);
        }
        assert_eq!(analyzer.take_type(), analyzer.types.unknown());
    }
    let errors = context.take_pending_errors();
    assert!(matches!(
        errors[0],
        TranslationError::Semantic(SemanticError {
            kind: SemanticErrorKind::UnknownTypedef,
            ..
        })
    ));
    let TranslationError::Semantic(error) = &errors[0] else {
        unreachable!()
    };
    assert_eq!(error.source_vectors, source);
    assert_eq!(error.position(&context), position);
}

#[test]
fn unmodeled_extensions_suppress_dependent_constraints() {
    with_source(
        "int a[3uwb]; _Atomic(int) atomic; int b[sizeof(_Atomic(int))];",
        |context, _| {
            assert!(
                !context
                    .take_pending_errors()
                    .iter()
                    .any(|e| matches!(e, TranslationError::Semantic(_)))
            );
        },
    );
}

#[test]
fn unsigned_constant_multiplication_wraps_at_target_width() {
    with_source(
        "enum E {A=18446744073709551615ULL*18446744073709551615ULL}; int a[A];",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert_eq!(
                s.types.layout(s.bindings.last().unwrap().ty),
                Some(Layout { size: 4, align: 4 })
            );
        },
    );
}

#[test]
fn packed_enum_attributes_retain_the_selected_compatible_type() {
    with_source(
        "enum __attribute__((packed)) E {A}; extern enum E x; extern unsigned char x;",
        |context, s| {
            assert!(
                !context
                    .take_pending_errors()
                    .iter()
                    .any(|e| matches!(e, TranslationError::Semantic(_)))
            );
            assert_eq!(s.types.tags[0].compatible.get(), Scalar::UnsignedChar);
            assert_eq!(
                s.types.tags[0].layout.get(),
                Some(Layout { size: 1, align: 1 })
            );
        },
    );
}

#[test]
fn deeply_nested_conditional_constants_use_cached_models() {
    crate::test_support::on_compilation_stack(|| {
        let source = format!("enum E {{A={}1}}; int a[A];", "0?0:".repeat(25_000));
        with_source(&source, |context, _| {
            assert_eq!(context.pending_error_count(), 0);
        });
    });
}

#[test]
fn unselected_type_names_declare_tags_and_enumerators() {
    with_source(
        "enum E {A=0?(enum X {Q=3})1:2, B=Q, C=(1?(enum X)-1:0UL)<0}; int a[B];",
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            assert_eq!(
                s.bindings
                    .iter()
                    .find(|b| context.string_cache.at(b.name.name) == "C")
                    .unwrap()
                    .value
                    .unwrap()
                    .value,
                0
            );
            assert_eq!(
                s.types.layout(s.bindings.last().unwrap().ty),
                Some(Layout {
                    size:  12,
                    align: 4,
                })
            );
        },
    );
}

#[test]
fn opaque_type_operands_preserve_nested_declaration_names() {
    with_source(
        "_Atomic(enum E {A=3}) atom; int a[A]; enum F : unsigned long {B=3}; int b[B];",
        |context, s| {
            assert!(
                !context
                    .take_pending_errors()
                    .iter()
                    .any(|e| matches!(e, TranslationError::Semantic(_)))
            );
            let a = s
                .bindings
                .iter()
                .find(|b| context.string_cache.at(b.name.name) == "a")
                .unwrap();
            assert_eq!(
                s.types.layout(a.ty),
                Some(Layout {
                    size:  12,
                    align: 4,
                })
            );
            // C23: a fixed underlying type gives the enumeration its layout.
            assert_eq!(
                s.types.tags[1].layout.get(),
                Some(Layout { size: 8, align: 8 })
            );
        },
    );
}

#[test]
fn enum_composites_retain_nominal_identity() {
    with_source(
        "enum E {A}; enum F {B}; extern enum E e; extern unsigned int e; extern enum F e;",
        |context, _| {
            let errors = context.take_pending_errors();
            assert_eq!(
                errors
                    .iter()
                    .filter(|e| matches!(e, TranslationError::Semantic(_)))
                    .count(),
                1
            );
        },
    );
}

#[test]
fn function_typedef_qualifiers_warn_without_qualifying_function() {
    with_source(
        "typedef int Function(void); const Function f; Function *const p;",
        |context, s| {
            let errors = context.take_pending_errors();
            assert_eq!(errors.len(), 1);
            assert!(matches!(
                errors[0],
                TranslationError::Semantic(SemanticError {
                    kind: SemanticErrorKind::QualifiedFunction,
                    ..
                })
            ));
            assert_eq!(s.bindings[0].ty, s.bindings[1].ty);
            assert!(s.bindings[2].ty.qualifiers.contains(TypeQualifiers::CONST));
        },
    );
}

#[test]
fn gnu_void_and_function_size_constants_remain_accepted() {
    with_configuration(
        "int a[sizeof(void)]; int b[sizeof(int(void))];",
        crate::configuration::CompilerConfiguration::default().with_gnu_extensions(true),
        |context, s| {
            assert_eq!(context.pending_error_count(), 0);
            for binding in s.bindings {
                assert_eq!(
                    s.types.layout(binding.ty),
                    Some(Layout { size: 4, align: 4 })
                );
            }
        },
    );
}

mod declaration_regressions;
mod declarations;
mod dll_storage;
mod encoded_literals;
mod entity_attributes;
mod expression_regressions;
mod expressions;
mod flexible_initializers;
mod function_regressions;
mod initializer_overrides;
mod operand_regressions;
mod statements;
