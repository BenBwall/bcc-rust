//! Whole-translation-unit syntax trees, inspection, and truncation.

use std::path::PathBuf;

use proptest::prelude::*;

use super::{
    Parsed,
    parser_errors,
    syntax_tree,
    with_parse,
    with_parsed,
};
use crate::{
    configuration::CompilerConfiguration,
    translation_phases::{
        Context,
        GetSourceVectors,
        SourceVector,
        TranslationError,
        parsing::{
            Parser,
            declaration_syntax::DirectDeclarator,
            errors::ParserErrorType,
            inspection::InspectionOptions,
            syntax::ExternalDeclaration,
        },
        preprocessing::Preprocessor,
    },
    util::shared::SharedVec,
};

#[test]
fn complete_syntax_tree_accepts_parser_issued_empty_lists() {
    with_parsed(
        "int f(); int (*pointer)(); int g(void);\n",
        |unit, context| {
            assert_eq!(unit.external_declarations().len(), 3);
            assert!(
                context
                    .take_pending_errors()
                    .iter()
                    .all(|error| { !matches!(error, TranslationError::Parsing(_)) })
            );
            let output = unit.inspect(context.tu_arena(), context, InspectionOptions::default());
            for name in ["f", "pointer", "g"] {
                assert!(output.contains(&format!("declarator {name}")), "{output}");
            }
        },
    );
}

#[test]
fn complete_translation_unit_retains_roots_already_streamed() {
    let tu = crate::util::bump::Bump::new();
    let mut context = Context::new(&tu);
    let preprocess_arena = crate::util::bump::Bump::new();
    let parse_arena = crate::util::bump::Bump::new();
    let preprocessor = Preprocessor::new(
        &preprocess_arena,
        &mut context,
        PathBuf::from("<mixed-parser-consumption-test>").into_boxed_path(),
        "int first; int second;\n",
        SharedVec::default(),
        SharedVec::default(),
    );
    let mut parser = Parser::new(preprocessor, &mut context, &parse_arena);

    assert!(matches!(
        parser.next_item(),
        Some(ExternalDeclaration::Declaration(_))
    ));
    let unit = parser.parse_translation_unit();

    assert_eq!(unit.external_declarations().len(), 2);
    let names = unit
        .external_declarations()
        .iter()
        .map(|root| {
            let ExternalDeclaration::Declaration(index) = *root else {
                panic!("expected a declaration root")
            };
            let declarator = index.init_declarators[0].declarator;
            let identifier = declarator
                .kind
                .iter()
                .find_map(|direct| match direct {
                    | DirectDeclarator::Identifier(identifier) => Some(*identifier),
                    | _ => None,
                })
                .expect("named declaration");
            context.string_cache.at(identifier.name)
        })
        .collect::<Vec<_>>();
    assert_eq!(names, ["first", "second"]);
}

#[test]
fn typed_identifier_provenance_survives_macros_and_includes() {
    let tu = crate::util::bump::Bump::new();
    let mut context = Context::new(&tu);
    let include_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("parser");
    let preprocess_arena = crate::util::bump::Bump::new();
    let parse_arena = crate::util::bump::Bump::new();
    let preprocessor = Preprocessor::new(
        &preprocess_arena,
        &mut context,
        PathBuf::from("<identifier-provenance-test>").into_boxed_path(),
        "#define DECL_NAME generated\nint DECL_NAME;\n#include \"identifier-provenance.h\"\n",
        vec![include_directory.clone()].into(),
        SharedVec::default(),
    );
    let unit = Parser::new(preprocessor, &mut context, &parse_arena).parse_translation_unit();

    assert!(context.take_pending_errors().is_empty());
    assert_eq!(unit.external_declarations().len(), 2);
    let identifiers = unit
        .external_declarations()
        .iter()
        .map(|root| {
            let ExternalDeclaration::Declaration(index) = *root else {
                panic!("expected a declaration root")
            };
            let declarator = index.init_declarators[0].declarator;
            declarator
                .kind
                .iter()
                .find_map(|direct| match direct {
                    | DirectDeclarator::Identifier(identifier) => Some(*identifier),
                    | _ => None,
                })
                .expect("named declaration")
        })
        .collect::<Vec<_>>();

    assert_eq!(context.string_cache.at(identifiers[0].name), "generated");
    let macro_vectors = context.get_source_vectors(identifiers[0].source_vectors);
    assert!(
        macro_vectors
            .iter()
            .all(|vector| vector.source_file_index == 0)
    );
    assert_eq!((macro_vectors[0].line, macro_vectors[0].column), (1, 19));

    assert_eq!(
        context.string_cache.at(identifiers[1].name),
        "included_name"
    );
    let include_vectors = context.get_source_vectors(identifiers[1].source_vectors);
    assert_ne!(include_vectors, []);
    assert!(
        include_vectors
            .iter()
            .all(|vector| context.get_source_file(vector.source_file_index)
                == include_directory.join("identifier-provenance.h"))
    );
    assert_eq!((include_vectors[0].line, include_vectors[0].column), (1, 5));

    let inspected = unit.inspect(
        context.tu_arena(),
        &context,
        InspectionOptions {
            show_locations: true,
        },
    );
    assert!(
        inspected.contains("declarator generated @1:19"),
        "{inspected}"
    );
    // Locations outside the main file name their file.
    let header = include_directory.join("identifier-provenance.h");
    assert!(
        inspected.contains(&format!(
            "declarator included_name @{}:1:5",
            header.display()
        )),
        "{inspected}"
    );
}

#[test]
fn deterministic_inspection_uses_spellings_and_marks_recovery() {
    let (first, second) = with_parsed("int good = 1; } int after;\n", |unit, context| {
        let first = unit.inspect(context.tu_arena(), context, InspectionOptions::default());
        let second = unit.inspect(context.tu_arena(), context, InspectionOptions::default());
        (first.to_owned(), second.to_owned())
    });

    assert_eq!(first, second);
    let good = first.find("declarator good").expect("good declaration");
    let error = first.find("root[1] error").expect("error root");
    let after = first
        .find("declarator after")
        .expect("following declaration");
    assert!(good < error && error < after, "{first}");
    assert!(!first.contains("StringCacheId"), "{first}");
    assert!(!first.contains("Index("), "{first}");
}

#[test]
fn inspection_traverses_declarators_tags_parameters_and_designations() {
    let output = syntax_tree(
        "struct S { int member : 3; }; int values[2] = { [1] = 7 }; int f(int arg);\n",
        CompilerConfiguration::default(),
        InspectionOptions::default(),
    );

    for expected in [
        "struct S",
        "member bit-field",
        "width: constant",
        "array static=false",
        "array-designator",
        "index: constant",
        "function variadic=false",
        "parameter type=int",
        "identifier arg",
    ] {
        assert!(output.contains(expected), "missing {expected:?}:\n{output}");
    }

    let multi = syntax_tree(
        "int a = 1, b = 2;\n",
        CompilerConfiguration::default(),
        InspectionOptions::default(),
    );
    let a = multi.find("declarator a").expect("first declarator");
    let one = multi.find("constant 1 (int)").expect("first initializer");
    let b = multi.find("declarator b").expect("second declarator");
    let two = multi.find("constant 2 (int)").expect("second initializer");
    assert!(a < one && one < b && b < two, "{multi}");
}

#[test]
fn inspection_has_a_stable_statement_expression_and_missing_slot_golden() {
    let output = with_parsed(
        "int f(void) { if (x) return a + 1; else return 0; if () ; switch (x) { case : ; } }\n",
        |unit, context| {
            unit.inspect(context.tu_arena(), context, InspectionOptions::default())
                .to_owned()
        },
    );

    let expected = [
        "recovered-function-definition f recovered type=int storage=none qualifiers=none \
         function-specifiers=none",
        "  declarator: declarator pointer-levels=0",
        "    identifier f",
        "    function variadic=false",
        "      parameter type=void storage=none qualifiers=none function-specifiers=none",
        "  body: compound recovered",
        "    block-item: if",
        "      condition: identifier x",
        "      then: return",
        "        return-value: binary +",
        "          lhs: identifier a",
        "          rhs: constant 1 (int)",
        "      else: return",
        "        return-value: constant 0 (int)",
        "    block-item: if recovered",
        "      condition: missing",
        "      then: null",
        "    block-item: switch recovered",
        "      condition: identifier x",
        "      body: compound recovered",
        "        block-item: case recovered",
        "          case-value: missing",
        "          labeled: null",
        "",
    ]
    .join("\n");
    assert_eq!(output, expected);
}

#[test]
fn every_representative_token_truncation_terminates_with_clean_state() {
    let fixtures = [
        "int f(int x) { if (x) return x; else return 0; }",
        "struct S { int x : 3; }; enum E { A = 1, B, };",
        "int a[4] = { [1] = 2, 3 };",
        "typedef int T; int f(void) { return ((T){ 1 }); }",
    ];
    for fixture in fixtures {
        for end in 0..=fixture.len() {
            if !fixture.is_char_boundary(end) {
                continue;
            }
            with_parse(&fixture[..end], |parsed| {
                assert_eq!(parsed.parser.depth, 0, "{fixture:?} at {end}");
                assert!(parsed.parser.failure.is_none(), "{fixture:?} at {end}");
                assert!(
                    parsed.parser.recovery.active.is_none(),
                    "{fixture:?} at {end}"
                );
                assert_eq!(parsed.parser.scopes.depth(), 0, "{fixture:?} at {end}");
                assert!(
                    parsed.parser.label_scopes.is_empty(),
                    "{fixture:?} at {end}"
                );
                assert!(
                    parsed.parser.switch_scopes.is_empty(),
                    "{fixture:?} at {end}"
                );
            });
        }
    }
}

#[test]
fn declaration_only_specifiers_in_struct_members_make_progress() {
    for specifier in ["typedef", "extern", "inline"] {
        let source = format!("struct {{ {specifier} int member; }}; int after;");
        with_parse(&source, |parsed| {
            assert!(parser_errors(parsed).any(|error| matches!(
                error,
                ParserErrorType::DeclarationSpecifierNotAllowedHere(_)
            )));
            assert_eq!(parsed.items.len(), 2, "{specifier}: {:#?}", parsed.items);
            assert_eq!(parsed.parser.depth, 0);
            assert!(parsed.parser.failure.is_none());
        });
    }

    with_parse("struct { typedef", |truncated| {
        assert_eq!(truncated.parser.depth, 0);
        assert!(truncated.parser.failure.is_none());
    });
}

/// A parameter recovered where no token could start one is no unnamed
/// parameter of the definition to report, which would have no place:
/// `bounded_token_shaped_input_never_panics_or_leaks_state` found the first
/// source.
/// C99: §6.9.1 paragraph 5, p. 141; PDF p. 153.
#[test]
fn a_recovered_parameter_is_no_unnamed_parameter_to_report() {
    for source in ["x ( return ) {", "int x ( return ) { }"] {
        with_parse(source, |parsed| {
            assert_eq!(parsed.parser.depth, 0, "{source}");
            assert!(parsed.parser.failure.is_none(), "{source}");
            assert!(!parsed.errors.is_empty(), "{source}");
            for error in &parsed.errors {
                let vectors = error.source_vectors(parsed.parser.context);
                assert!(vectors.length() > 0, "{source}: {error:?}");
            }
        });
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn bounded_token_shaped_input_never_panics_or_leaks_state(
        pieces in prop::collection::vec(
            prop_oneof![
                Just("int"), Just("x"), Just("typedef"), Just("return"),
                Just("if"), Just("else"), Just("for"), Just("struct"),
                Just("enum"), Just("("), Just(")"), Just("["), Just("]"),
                Just("{"), Just("}"), Just(";"), Just(","), Just(":"),
                Just("?"), Just("="), Just("+"), Just("*"), Just("0")
            ],
            0..80,
        )
    ) {
        let source = pieces.join(" ");
        with_parse(&source, |parsed| {
            prop_assert_eq!(parsed.parser.depth, 0);
            prop_assert!(parsed.parser.failure.is_none());
            prop_assert!(parsed.parser.recovery.active.is_none());
            prop_assert_eq!(parsed.parser.scopes.depth(), 0);
            prop_assert!(parsed.parser.label_scopes.is_empty());
            prop_assert!(parsed.parser.switch_scopes.is_empty());
            for error in &parsed.errors {
                let vectors = error.source_vectors(parsed.parser.context);
                prop_assert!(vectors.length() > 0 || source.is_empty());
            }
            Ok(())
        })?;
    }
}

#[test]
fn pending_preprocessing_diagnostics_survive_arena_compaction() {
    fn preprocessing_vectors(parsed: &Parsed<'_, '_>) -> Vec<SourceVector> {
        parsed
            .errors
            .iter()
            .filter_map(|error| match error {
                | TranslationError::Preprocessing(error) => Some(error.source_vectors),
                | _ => None,
            })
            .flat_map(|source| parsed.parser.context.get_source_vectors(source).to_vec())
            .collect()
    }

    let short_vectors = with_parse("#undef\nint first;\n", |parsed| {
        preprocessing_vectors(parsed)
    });
    with_parse(
        &format!("#undef\nint first;\n{}", "int later;\n".repeat(200)),
        |long| {
            assert_ne!(short_vectors, []);
            assert_eq!(short_vectors, preprocessing_vectors(long));
            assert!(
                long.parser.context.source_vectors.0.len() < 16,
                "the parser left {} vectors in the preprocessor arena",
                long.parser.context.source_vectors.0.len()
            );
        },
    );
}

/// Under GCC's identity the parser records each name a declaration binds
/// outside file scope, wherever the declaration stands, and whether an
/// attribute named `copy` was parsed (`DeclarationFacts`), which GCC's
/// attribute order reads; under Clang's it records nothing.
#[test]
fn declaration_facts_record_nested_names_and_parsed_copy_attributes() {
    let gcc = CompilerConfiguration::default()
        .with_compiler_identity(crate::configuration::CompilerIdentity::Gcc);
    let facts = |configuration: CompilerConfiguration, source: &str| {
        super::with_parsed_in(source, configuration, |unit, context| {
            let facts = unit.declaration_facts();
            let nested = context
                .string_cache
                .get_id_from_string("f")
                .is_some_and(|f| facts.declared_outside_file_scope(f));
            (
                nested,
                facts.has_copy_attribute(),
                facts.has_unparsed_braces(),
            )
        })
    };
    // Statement expressions in a constant expression, a parameter list's
    // array bound and an asm operand; a prototype's parameter; an enumerator
    // and a nested definition.
    for source in [
        "void f(int); int g(void) { enum { A = sizeof(({ extern void f(int); 0; })) }; return A; }",
        "void f(int); int g(void) { int k(int p[sizeof(({ extern void f(int); 0; }))]); return 0; \
         }",
        "void f(int); void g(int a) { __asm__(\"\" : : \"r\"(({ extern void f(int); a; }))); }",
        "void f(int); void k(int f);",
        "void f(int); void g(void) { enum { f }; }",
        "void f(int); void g(void) { void f(int x) { (void)x; } }",
    ] {
        assert_eq!(facts(gcc, source), (true, false, false), "{source}");
        assert_eq!(
            facts(CompilerConfiguration::default(), source),
            (false, false, false),
            "{source}"
        );
    }
    assert_eq!(facts(gcc, "void f(int); int x;"), (false, false, false));
    // `copy` counts as a parsed attribute name, in any syntax or spelling;
    // not in an unused macro, a comment or a string.
    for source in [
        "void f(int); void g(int) __attribute__((copy(f)));",
        "void f(int); void g(int) __attribute__((__copy__(f)));",
        "void f(int); [[gnu::copy(f)]] void g(int);",
        "void f(int); [[__gnu__::__copy__(f)]] void g(int);",
    ] {
        assert_eq!(facts(gcc, source), (false, true, false), "{source}");
    }
    for source in [
        "#define C __attribute__((copy(f)))\nvoid f(int);",
        "void f(int); /* copy(f) */ const char *s = \"__copy__(f)\";",
    ] {
        assert_eq!(facts(gcc, source), (false, false, false), "{source}");
    }
    // Braces the parser keeps unparsed in a standard attribute's arguments.
    assert_eq!(
        facts(gcc, "void f(int); [[vendor::x({ 0; })]] int y;"),
        (false, false, true)
    );
}
