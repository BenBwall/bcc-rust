use std::path::{
    Path,
    PathBuf,
};

use super::with_tokens_of;
use crate::{
    configuration::{
        CStandard,
        CompilerConfiguration,
        CompilerIdentity,
        ExtensionPolicy,
    },
    test_support::TempDir,
    translation_phases::{
        Context,
        ErrorSeverity,
        GetSeverity,
        TranslationError,
        preprocessing::{
            Preprocessor,
            errors::{
                PreprocessorError,
                PreprocessorErrorType,
            },
            token::{
                IntegerTokenType,
                StringTokenType,
                Token,
                TokenType,
            },
        },
    },
    util::shared::SharedVec,
};
fn with_directive_tokens_at_path<R>(
    source: &str,
    path: &Path,
    inspect: impl FnOnce(&[Token], &mut Context<'_>) -> R,
) -> R {
    with_configured_directive_tokens(source, path, CompilerConfiguration::default(), inspect)
}

fn with_configured_directive_tokens<R>(
    source: &str,
    path: &Path,
    configuration: CompilerConfiguration,
    inspect: impl FnOnce(&[Token], &mut Context<'_>) -> R,
) -> R {
    let tu = crate::util::bump::Bump::new();
    let mut context = Context::with_configuration(&tu, configuration);
    let preprocess_arena = crate::util::bump::Bump::new();
    let mut preprocessor = Preprocessor::new(
        &preprocess_arena,
        &mut context,
        path.to_path_buf().into_boxed_path(),
        source,
        SharedVec::default(),
        SharedVec::default(),
    );
    let tokens = preprocessor.preprocess_all(&mut context);
    inspect(&tokens, &mut context)
}

fn with_directive_tokens_with_system_directory<R>(
    source: &str,
    path: &Path,
    system_directory: &Path,
    inspect: impl FnOnce(&[Token], &mut Context<'_>) -> R,
) -> R {
    let tu = crate::util::bump::Bump::new();
    // These tests observe where the missing final newline is reported.
    let mut context = Context::with_configuration(
        &tu,
        CompilerConfiguration::default().with_default_off_groups(),
    );
    let preprocess_arena = crate::util::bump::Bump::new();
    let mut preprocessor = Preprocessor::new(
        &preprocess_arena,
        &mut context,
        path.to_path_buf().into_boxed_path(),
        source,
        SharedVec::default(),
        SharedVec::from(vec![system_directory.to_path_buf()]),
    );
    let tokens = preprocessor.preprocess_all(&mut context);
    inspect(&tokens, &mut context)
}

#[test]
fn pragma_destringizing_preserves_non_special_escapes() {
    for (literal, expected) in [
        (r#""unknown \n""#, "unknown \\n\n"),
        (r#""unknown \t""#, "unknown \\t\n"),
        (r#""unknown \"quote\" \\""#, "unknown \"quote\" \\\n"),
        (r#"L"unknown café""#, "unknown café\n"),
        (r#""""#, "\n"),
    ] {
        let tu = crate::util::bump::Bump::new();
        let mut context = Context::new(&tu);
        let preprocess_arena = crate::util::bump::Bump::new();
        let mut preprocessor = Preprocessor::new(
            &preprocess_arena,
            &mut context,
            PathBuf::from("<pragma-test>").into_boxed_path(),
            "",
            SharedVec::default(),
            SharedVec::default(),
        );
        let literal = context.string_cache.intern(literal);
        let prepared = preprocessor.run(&mut context, |preprocessor| {
            std::ops::ControlFlow::Break(
                crate::translation_phases::preprocessing::Expander::prepare_pragma_operator_string(
                    preprocessor.context,
                    literal,
                )
                .to_string(),
            )
        });
        assert_eq!(prepared, expected);
    }
}

#[test]
fn enormous_line_number_diagnoses_without_panicking_and_retains_its_digits() {
    let digits = "9".repeat(1000);
    let source = format!("#line {digits}\nafter\n");
    with_tokens_of(&source, "<directive-test>", |tokens, context| {
        assert_eq!(tokens.len(), 1);
        assert_eq!(context.string_cache.at(tokens[0].contents), "after");
        let errors = context.take_pending_errors();
        assert!(matches!(
            errors.as_slice(),
            [TranslationError::Preprocessing(PreprocessorError {
                error_type: PreprocessorErrorType::LineDirectiveNumberTooLarge(..),
                ..
            })]
        ));
        assert_eq!(
            errors[0].to_string(),
            format!("line number {digits} is out of range")
        );
    });
}

#[test]
fn missing_line_number_preserves_the_following_line() {
    for (source, directive_line) in [
        ("#line\nint kept;\n", 1),
        ("#define EMPTY\n#line EMPTY\nint kept;\n", 2),
        ("#line wrong discarded\nint kept;\n", 1),
    ] {
        with_directive_tokens_at_path(source, Path::new("main.c"), |tokens, context| {
            assert_eq!(
                tokens
                    .iter()
                    .map(|token| context.string_cache.at(token.contents))
                    .collect::<Vec<_>>(),
                ["int", "kept", ";"],
                "{source:?}"
            );
            let kept = context.first_source_vector(tokens[0].source_vectors);
            assert_eq!(kept.line, directive_line + 1, "{source:?}");
            let errors = context.take_pending_errors();
            let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                panic!("{source:?}: {errors:#?}");
            };
            assert!(matches!(
                error.error_type,
                PreprocessorErrorType::MissingNumberInLineDirective(_)
            ));
            let location = context.first_source_vector(error.source_vectors);
            assert_eq!(location.line, directive_line, "{source:?}");
        });
    }
}

#[test]
fn pragma_expectations_preserve_tokens_across_source_boundaries() {
    let headers = TempDir::new("directive");
    headers.write(
        "macros.h",
        "#define BAD 123\n#define TEXT \"STDC FP_CONTRACT ON\"\n#define OPEN (\n#define CLOSE \
         )\n#define P _Pragma\n#define EMPTY\n",
    );
    for (operand, recovered, expected_errors, error_in_header) in [
        ("_Pragma(BAD)\n", vec!["123", ")"], 1, true),
        ("_Pragma BAD\n", vec!["123"], 2, true),
        ("_Pragma(TEXT BAD\n", vec!["123"], 1, true),
        ("_Pragma(EMPTY)\n", vec![")"], 1, false),
        ("_Pragma(\n", vec![], 1, false),
        ("_Pragma(TEXT\n", vec![], 1, false),
        ("_Pragma(TEXT ", vec![], 1, false),
        ("_Pragma ", vec![], 2, false),
        ("_Pragma(\"STDC FP_CONTRACT ON\")\n", vec![], 0, false),
        ("P OPEN TEXT CLOSE\n", vec![], 0, false),
    ] {
        let source = format!("#include \"macros.h\"\n{operand}int after;\n");
        with_directive_tokens_at_path(&source, &headers.join("main.c"), |tokens, context| {
            let mut expected = recovered;
            expected.extend(["int", "after", ";"]);
            assert_eq!(
                tokens
                    .iter()
                    .map(|token| {
                        context
                            .string_cache
                            .at(token.contents)
                            .trim_end_matches('\0')
                    })
                    .collect::<Vec<_>>(),
                expected,
                "{source:?}"
            );
            let after = context.first_source_vector(tokens[tokens.len() - 2].source_vectors);
            assert_eq!(
                context.get_source_file(after.source_file_index),
                headers.join("main.c").as_path(),
                "{source:?}"
            );
            assert_eq!(after.line, if operand.ends_with('\n') { 3 } else { 2 });
            let errors = context.take_pending_errors();
            assert_eq!(errors.len(), expected_errors, "{source:?}: {errors:#?}");
            for error in errors {
                let TranslationError::Preprocessing(error) = error else {
                    panic!("{source:?}: {error:#?}");
                };
                assert!(matches!(
                    error.error_type,
                    PreprocessorErrorType::MissingOpeningParenthesisInPragmaOperator(_)
                        | PreprocessorErrorType::MissingStringLiteralInPragmaOperator(_)
                        | PreprocessorErrorType::MissingClosingParenthesisInPragmaOperator(_)
                ));
                let location = context.first_source_vector(error.source_vectors);
                let expected_file = headers.join(if error_in_header {
                    "macros.h"
                } else {
                    "main.c"
                });
                assert_eq!(
                    context.get_source_file(location.source_file_index),
                    expected_file.as_path()
                );
                assert_eq!(location.line, if error_in_header { 1 } else { 2 });
            }
        });
    }
}

#[test]
fn unfinished_pragma_expectations_terminate_at_end_of_input() {
    for source in ["_Pragma", "_Pragma(", "_Pragma(\"STDC FP_CONTRACT ON\""] {
        with_tokens_of(source, "<directive-test>", |tokens, context| {
            assert!(tokens.is_empty(), "{source:?}: {tokens:#?}");
            assert!(!context.take_pending_errors().is_empty(), "{source:?}");
        });
    }
}

#[test]
fn line_directive_applies_to_the_following_line_and_strips_file_delimiters() {
    for source in [
        "#line 10 \"logical.c\"\n__FILE__; __LINE__\n",
        "#define NUMBER 10\n#define FILE \"logical.c\"\n#line NUMBER FILE\n__FILE__; __LINE__\n",
    ] {
        with_tokens_of(source, "<directive-test>", |tokens, context| {
            assert_eq!(tokens.len(), 3, "{tokens:#?}");
            let TokenType::String(StringTokenType::String(contents)) = tokens[0].kind else {
                panic!("expected __FILE__ string: {tokens:#?}");
            };
            assert_eq!(
                context
                    .literal_text_in(context.tu_arena(), contents, false)
                    .expect("UTF-8 test literal"),
                "logical.c"
            );
            assert_eq!(
                tokens[2].kind,
                TokenType::Integer(IntegerTokenType::Int(10))
            );
            let vector = context
                .get_source_vectors(tokens[0].source_vectors)
                .first()
                .unwrap();
            assert_eq!(vector.line, 10);
            assert_eq!(
                context.get_source_file(vector.source_file_index),
                PathBuf::from("logical.c").as_path()
            );
            assert!(context.take_pending_errors().is_empty());
        });
    }
}

#[test]
fn direct_pragmas_consume_the_entire_directive_line() {
    for source in [
        "#pragma unknown token token2\nafter\n",
        "#pragma STDC unknown token token2\nafter\n",
        "#pragma STDC FP_CONTRACT bad token2\nafter\n",
        "#pragma STDC FP_CONTRACT ON\nafter\n",
        "_Pragma(\"unknown token token2\")\nafter\n",
    ] {
        with_tokens_of(source, "<directive-test>", |tokens, context| {
            assert_eq!(
                tokens.len(),
                1,
                "pragma leaked tokens: {source:?}: {tokens:#?}"
            );
            assert_eq!(context.string_cache.at(tokens[0].contents), "after");
            let source = context
                .get_source_vectors(tokens[0].source_vectors)
                .first()
                .unwrap();
            assert_eq!(source.line, 2);
            assert_eq!(source.column, 1);
        });
    }
}

#[test]
fn repeated_line_directives_replace_the_presumed_line() {
    with_tokens_of(
        "#line 30\n__LINE__\n#line 70\n__LINE__\n",
        "<directive-test>",
        |tokens, context| {
            assert_eq!(tokens.len(), 2);
            assert_eq!(
                tokens[0].kind,
                TokenType::Integer(IntegerTokenType::Int(30))
            );
            assert_eq!(
                tokens[1].kind,
                TokenType::Integer(IntegerTokenType::Int(70))
            );
            assert!(context.take_pending_errors().is_empty());
        },
    );
}

#[test]
fn line_filename_escapes_follow_string_literal_rules() {
    with_tokens_of(
        "#line 10 \"dir\\\\file.c\"\n__FILE__\n",
        "<directive-test>",
        |tokens, context| {
            let TokenType::String(StringTokenType::String(contents)) = tokens[0].kind else {
                panic!("expected file name: {tokens:#?}");
            };
            assert_eq!(
                context
                    .literal_text_in(context.tu_arena(), contents, false)
                    .expect("UTF-8 test literal"),
                "dir\\file.c"
            );
            assert!(context.take_pending_errors().is_empty());
        },
    );
}

#[test]
fn line_filename_may_be_generated_by_stringification() {
    with_directive_tokens_at_path(
        "#define S(x) #x\n#line 20 S(logical.c)\n__FILE__; __LINE__\n",
        Path::new("<directive-test>"),
        |tokens, context| {
            assert_eq!(tokens.len(), 3);
            let TokenType::String(StringTokenType::String(contents)) = tokens[0].kind else {
                panic!("expected __FILE__ string: {tokens:#?}");
            };
            assert_eq!(
                context
                    .literal_text_in(context.tu_arena(), contents, false)
                    .expect("UTF-8 test literal"),
                "logical.c"
            );
            assert_eq!(
                tokens[2].kind,
                TokenType::Integer(IntegerTokenType::Int(20))
            );
            assert!(context.take_pending_errors().is_empty());
        },
    );
}

#[test]
fn malformed_undef_tail_is_diagnosed_and_not_emitted_as_code() {
    with_directive_tokens_at_path(
        "#define X 1\n#undef X bad tail\nX after\n",
        Path::new("<directive-test>"),
        |tokens, context| {
            let names: Vec<_> = tokens
                .iter()
                .map(|token| context.string_cache.at(token.contents))
                .collect();
            assert_eq!(names, ["X", "after"]);
            let errors = context.take_pending_errors();
            let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                panic!("expected one undef diagnostic: {errors:#?}");
            };
            assert!(matches!(
                error.error_type,
                PreprocessorErrorType::ExpectedNewlineAfterUndefDirective(..)
            ));
            let vector = &context.get_source_vectors(error.source_vectors)[0];
            assert_eq!((vector.line, vector.column), (2, 10));
        },
    );
}

#[test]
fn malformed_line_tails_do_not_escape_or_remap_the_directive_line() {
    for source in [
        "#line 30 bad tail\nafter\n",
        "#line 30 \"fake.c\" bad tail\nafter\n",
    ] {
        with_directive_tokens_at_path(source, Path::new("<directive-test>"), |tokens, context| {
            assert_eq!(tokens.len(), 1);
            assert_eq!(context.string_cache.at(tokens[0].contents), "after");
            let errors = context.take_pending_errors();
            let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                panic!("expected one line directive diagnostic: {errors:#?}");
            };
            assert!(matches!(
                error.error_type,
                PreprocessorErrorType::MissingNewlineAfterLineDirective(..)
            ));
            let vector = &context.get_source_vectors(error.source_vectors)[0];
            assert_eq!(vector.line, 1);
            assert_eq!(
                context.get_source_file(vector.source_file_index),
                Path::new("<directive-test>")
            );
            let after = &context.get_source_vectors(tokens[0].source_vectors)[0];
            assert_eq!(after.line, 2);
        });
    }
}

#[test]
fn extra_tokens_after_pragma_once_are_reported_at_the_first_extra_token() {
    with_directive_tokens_at_path(
        "#pragma once  extra 1\nafter\n",
        Path::new("<directive-test>"),
        |tokens, context| {
            assert_eq!(tokens.len(), 1);
            assert_eq!(context.string_cache.at(tokens[0].contents), "after");
            let errors = context.take_pending_errors();
            let extra = errors
                .iter()
                .filter_map(|error| match error {
                    | TranslationError::Preprocessing(
                        error @ PreprocessorError {
                            error_type: PreprocessorErrorType::ExtraTokensAfterPragmaOnce(..),
                            ..
                        },
                    ) => Some(error),
                    | _ => None,
                })
                .collect::<Vec<_>>();
            let [error] = extra.as_slice() else {
                panic!("expected one extra-token diagnostic: {errors:#?}");
            };
            let vector = &context.get_source_vectors(error.source_vectors)[0];
            assert_eq!((vector.line, vector.column, vector.length), (1, 15, 5));
        },
    );
}

#[test]
fn recursive_include_reports_limit_once_and_preserves_surviving_input() {
    let headers = TempDir::new("directive");
    headers.write("loop.h", "#include \"loop.h\"\nheader_after\n");
    with_directive_tokens_at_path(
        "#include \"loop.h\"\ncaller_after\n",
        &headers.join("main.c"),
        |tokens, context| {
            assert_eq!(
                tokens.len(),
                201,
                "expected 200 included files and the caller"
            );
            assert!(
                tokens[..200]
                    .iter()
                    .all(|token| context.string_cache.at(token.contents) == "header_after")
            );
            assert_eq!(
                context.string_cache.at(tokens[200].contents),
                "caller_after"
            );
            let errors = context.take_pending_errors();
            assert_eq!(errors.len(), 1, "{errors:#?}");
            assert!(
                errors[0].to_string().contains("include nesting"),
                "{}",
                errors[0]
            );
        },
    );
}

/// An `#include` whose extra tokens run to the end of its file, with no
/// newline, still reads the header: as an ordinary include (the preprocessor
/// once popped the includer first and panicked on the empty stack), and as a
/// file that includes itself, whose nesting the limit still stops (a first
/// repair that let the includer go first never deepened the stack, and the
/// self-inclusion ran forever).
#[test]
fn include_tails_ending_the_file_keep_the_includer() {
    let headers = TempDir::new("directive");
    headers.write("plain.h", "from_header\n");
    headers.write("loop.h", "header_before\n#include \"loop.h\" x");
    with_directive_tokens_at_path(
        "caller_before\n#include \"plain.h\" x",
        &headers.join("main.c"),
        |tokens, context| {
            let spellings: Vec<_> = tokens
                .iter()
                .map(|token| context.string_cache.at(token.contents))
                .collect();
            assert_eq!(spellings, ["caller_before", "from_header"]);
            let errors = context.take_pending_errors();
            assert_eq!(errors.len(), 1, "{errors:#?}");
        },
    );
    with_directive_tokens_at_path(
        "#include \"loop.h\" x",
        &headers.join("main.c"),
        |tokens, context| {
            assert_eq!(tokens.len(), 200, "one token from each included file");
            let errors = context.take_pending_errors();
            assert_eq!(
                errors
                    .iter()
                    .filter(|error| error.to_string().contains("include nesting"))
                    .count(),
                1,
                "{errors:#?}"
            );
        },
    );
}

/// An `#embed` line that ends its file without a new-line read past the
/// file's end, which popped the file's frame before the embedded tokens'
/// was pushed above it, and the preprocessor panicked on the empty stack
/// (`#embed __FILE__` at the end of a file, from the malformed-input sweep).
/// The resource's bytes still follow.
#[test]
fn an_embed_line_ending_the_file_keeps_its_bytes() {
    let headers = TempDir::new("directive");
    headers.write("data.bin", "AB");
    let configuration = CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow);
    with_configured_directive_tokens(
        "first\n#embed \"data.bin\"",
        &headers.join("main.c"),
        configuration,
        |tokens, context| {
            let spellings: Vec<_> = tokens
                .iter()
                .map(|token| {
                    context
                        .string_cache
                        .at(token.contents)
                        .trim_end_matches('\0')
                })
                .collect();
            assert_eq!(spellings, ["first", "65", ",", "66"]);
            assert!(context.take_pending_errors().is_empty());
        },
    );
}

/// GNU's `, ## __VA_ARGS__` deletes the comma alone when the variable
/// arguments are left out, so a `##` before the comma pastes its left
/// operand with nothing: `x ## , ## __VA_ARGS__` of `A(1)` is `1`, as GCC's
/// `cpp/pr30805.c` expects and Clang agrees. bcc dropped the comma and the
/// parameter both and pasted `x` with the next token of the file.
#[test]
fn an_elided_gnu_comma_leaves_a_placemarker() {
    let headers = TempDir::new("directive");
    let configuration = CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
        .with_gnu_extensions(true);
    with_configured_directive_tokens(
        "#define A(x,...) x##,##__VA_ARGS__\nA(1) | A(2, 3)\n",
        &headers.join("main.c"),
        configuration,
        |tokens, context| {
            let spellings: Vec<_> = tokens
                .iter()
                .map(|token| {
                    context
                        .string_cache
                        .at(token.contents)
                        .trim_end_matches('\0')
                })
                .collect();
            assert_eq!(spellings[..2], ["1", "|"]);
            let errors = context.take_pending_errors();
            // `2 ## ,` is no token, as GCC and Clang report too.
            assert_eq!(errors.len(), 1, "{errors:#?}");
        },
    );
}

#[test]
fn include_nesting_supports_at_least_fifteen_header_levels() {
    let headers = TempDir::new("directive");
    for level in 0..15 {
        let source = if level == 14 {
            format!("level_{level}\n")
        } else {
            format!("#include \"level{}.h\"\nlevel_{level}\n", level + 1)
        };
        headers.write(format!("level{level}.h"), &source);
    }
    with_directive_tokens_at_path(
        "#include \"level0.h\"\ncaller_after\n",
        &headers.join("main.c"),
        |tokens, context| {
            let actual: Vec<_> = tokens
                .iter()
                .map(|token| context.string_cache.at(token.contents).to_owned())
                .collect();
            let mut expected: Vec<_> = (0..15)
                .rev()
                .map(|level| format!("level_{level}"))
                .collect();
            expected.push("caller_after".to_owned());
            assert_eq!(actual, expected);
            assert!(context.take_pending_errors().is_empty());
        },
    );
}

#[test]
fn repeated_nonrecursive_includes_do_not_count_toward_nesting_limit() {
    let headers = TempDir::new("directive");
    headers.write("plain.h", "included\n");
    let source = format!("{}caller_after\n", "#include \"plain.h\"\n".repeat(250));
    with_directive_tokens_at_path(&source, &headers.join("main.c"), |tokens, context| {
        assert_eq!(tokens.len(), 251);
        assert!(
            tokens[..250]
                .iter()
                .all(|token| context.string_cache.at(token.contents) == "included")
        );
        assert_eq!(
            context.string_cache.at(tokens[250].contents),
            "caller_after"
        );
        assert!(context.take_pending_errors().is_empty());
    });
}

#[test]
fn conditional_arms_reject_duplicate_else_and_late_elif() {
    for (source, expected) in [
        (
            "#if 0\n#else\nyes\n#else\nwrong\n#endif\nafter\n",
            "`#else` after `#else`",
        ),
        (
            "#if 1\nyes\n#else\n#else\nwrong\n#endif\nafter\n",
            "`#else` after `#else`",
        ),
        (
            "#if 0\n#else\nyes\n#elif 1\nwrong\n#endif\nafter\n",
            "`#elif` after `#else`",
        ),
    ] {
        super::preprocess(source, |identifiers, errors| {
            assert_eq!(identifiers, ["yes", "after"]);
            assert_eq!(errors.len(), 1, "{source}: {errors:#?}");
            assert_eq!(errors[0].to_string(), expected);
        });
    }
}

#[test]
fn conditional_tails_diagnose_without_leaking_tokens() {
    for source in [
        "#if 0\n#else extra\nyes\n#endif\nafter\n",
        "#if 1\nyes\n#endif extra\nafter\n",
    ] {
        super::preprocess(source, |identifiers, errors| {
            assert_eq!(identifiers, ["yes", "after"]);
            assert_eq!(errors.len(), 1, "{source}: {errors:#?}");
        });
    }
}

#[test]
fn null_and_undef_directives_preserve_start_of_line() {
    let source = "#\n#define A 1\n#undef A\n#ifdef A\nwrong\n#else\nyes\n#endif\nafter\n";
    super::preprocess(source, |identifiers, errors| {
        assert_eq!(identifiers, ["yes", "after"]);
        assert!(errors.is_empty(), "{errors:#?}");
    });
}

#[test]
fn line_remapping_preserves_physical_include_lookup_and_pragma_once() {
    let headers = TempDir::new("directive");
    headers.write(
        "header.h",
        "#line 30 \"virtual/header.c\"\n#pragma once\nfirst\n",
    );
    let source =
        "#line 10 \"virtual/main.c\"\n#include \"header.h\"\n#include \"header.h\"\nafter\n";
    with_directive_tokens_at_path(source, &headers.join("main.c"), |tokens, context| {
        let names = tokens
            .iter()
            .filter(|token| token.kind == TokenType::Identifier)
            .map(|token| context.string_cache.at(token.contents))
            .collect::<Vec<_>>();
        assert_eq!(names, ["first", "after"], "");
        assert!(context.take_pending_errors().is_empty());
    });
}

#[test]
fn stringified_include_operands_resolve_headers_and_consume_their_tail() {
    let headers = TempDir::new("directive");
    std::fs::write(headers.join("generated.h"), "inside\n").unwrap();
    let source = "#define S(x) #x\n#include S(generated.h)\nafter\n";
    with_directive_tokens_at_path(source, &headers.join("main.c"), |tokens, context| {
        assert!(context.take_pending_errors().is_empty());
        assert_eq!(
            tokens
                .iter()
                .map(|token| context.string_cache.at(token.contents))
                .collect::<Vec<_>>(),
            ["inside", "after"]
        );
    });
}

#[test]
fn macro_include_tails_are_checked_in_the_callers_source_file() {
    let headers = TempDir::new("directive");
    headers.write("a.h", "int inside;\n");
    for (definitions, operand) in [
        ("#define H \"a.h\"\n", "H"),
        ("#define H <a.h>\n", "H"),
        ("#define H \"a.h\"\n#define ALIAS H\n", "ALIAS"),
        ("#define S(x) #x\n", "S(a.h)"),
    ] {
        for tail in [" int injected;", " EMPTY", ""] {
            let source =
                format!("#define EMPTY\n{definitions}#include {operand}{tail}\nint after;\n");
            with_directive_tokens_with_system_directory(
                &source,
                &headers.join("main.c"),
                headers.path(),
                |tokens, context| {
                    assert_eq!(
                        tokens
                            .iter()
                            .map(|token| context.string_cache.at(token.contents))
                            .collect::<Vec<_>>(),
                        ["int", "inside", ";", "int", "after", ";"],
                        "{source:?}"
                    );
                    let errors = context.take_pending_errors();
                    if tail != " int injected;" {
                        assert!(errors.is_empty(), "{source:?}: {errors:#?}");
                        return;
                    }
                    let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                        panic!("{source:?}: {errors:#?}");
                    };
                    assert!(matches!(
                        error.error_type,
                        PreprocessorErrorType::ExtraTokensAfterIncludeDirective
                    ));
                    let location = context.first_source_vector(error.source_vectors);
                    assert_eq!(location.line as usize, definitions.lines().count() + 2);
                    assert_eq!(location.column as usize, operand.len() + 11);
                    assert_eq!(
                        context.get_source_file(location.source_file_index),
                        headers.join("main.c").as_path()
                    );
                },
            );
        }
    }
}
#[test]
fn unfinished_include_does_not_consume_the_following_line() {
    with_directive_tokens_at_path(
        "#include <bcc_missing_header\nafter\n",
        Path::new("test.c"),
        |tokens, context| {
            assert_eq!(tokens.len(), 1, "");
            assert_eq!(context.string_cache.at(tokens[0].contents), "after");
            assert!(
                !context
                    .take_pending_errors()
                    .iter()
                    .any(|error| error.to_string().contains("extra tokens"))
            );
        },
    );
}

#[test]
fn terminal_angle_include_stays_in_its_source_file() {
    let headers = TempDir::new("directive");
    headers.write("a.h", "from_header\n");
    for (nested, found) in [(false, true), (false, false), (true, true), (true, false)] {
        let name = if found { "a.h" } else { "missing.h" };
        let terminal = format!("#include <{name}>");
        let source = if nested {
            headers.write("middle.h", &terminal);
            "#include \"middle.h\"\nparent_after\n".to_owned()
        } else {
            terminal
        };
        with_directive_tokens_with_system_directory(
            &source,
            &headers.join("main.c"),
            headers.path(),
            |tokens, context| {
                let names: Vec<_> = tokens
                    .iter()
                    .map(|token| context.string_cache.at(token.contents))
                    .collect();
                let expected = match (nested, found) {
                    | (false, true) => vec!["from_header"],
                    | (false, false) => vec![],
                    | (true, true) => vec!["from_header", "parent_after"],
                    | (true, false) => vec!["parent_after"],
                };
                assert_eq!(names, expected, "nested={nested}, found={found}");
                let errors = context.take_pending_errors();
                assert_eq!(
                    errors
                        .iter()
                        .filter(|error| error.to_string().contains("no newline at end of file"))
                        .count(),
                    1,
                    "nested={nested}, found={found}: {errors:#?}"
                );
                assert_eq!(
                    errors
                        .iter()
                        .filter(|error| error.to_string().contains("cannot find header"))
                        .count(),
                    usize::from(!found),
                    "nested={nested}, found={found}: {errors:#?}"
                );
                assert!(
                    errors.iter().all(|error| {
                        !error.to_string().contains("unexpected end of file")
                            && !error.to_string().contains("extra tokens")
                    }),
                    "nested={nested}, found={found}: {errors:#?}"
                );
            },
        );
    }
}

#[test]
fn terminal_include_variants_stay_in_their_source_file() {
    let headers = TempDir::new("directive");
    headers.write("a.h", "from_header\n");
    for found in [true, false] {
        let name = if found { "a.h" } else { "missing.h" };
        for (operand, prefix) in [
            (format!("<{name}> "), String::new()),
            (format!("\"{name}\" "), String::new()),
            ("H".to_owned(), format!("#define H <{name}>\n")),
        ] {
            for nested in [false, true] {
                let terminal = format!("{prefix}#include {operand}");
                let source = if nested {
                    headers.write("middle.h", &terminal);
                    "#include \"middle.h\"\nparent_after\n".to_owned()
                } else {
                    terminal
                };
                with_directive_tokens_with_system_directory(
                    &source,
                    &headers.join("main.c"),
                    headers.path(),
                    |tokens, context| {
                        let names: Vec<_> = tokens
                            .iter()
                            .map(|token| context.string_cache.at(token.contents))
                            .collect();
                        let mut expected = if found { vec!["from_header"] } else { vec![] };
                        if nested {
                            expected.push("parent_after");
                        }
                        assert_eq!(names, expected, "{operand:?}, nested={nested}");
                        let errors = context.take_pending_errors();
                        assert_eq!(
                            errors
                                .iter()
                                .filter(|error| error
                                    .to_string()
                                    .contains("no newline at end of file"))
                                .count(),
                            1,
                            "{operand:?}, nested={nested}: {errors:#?}"
                        );
                        assert_eq!(
                            errors
                                .iter()
                                .filter(|error| error.to_string().contains("cannot find header"))
                                .count(),
                            usize::from(!found),
                            "{operand:?}, nested={nested}: {errors:#?}"
                        );
                        assert!(
                            errors.iter().all(|error| {
                                !error.to_string().contains("unexpected end of file")
                                    && !error.to_string().contains("extra tokens")
                            }),
                            "{operand:?}, nested={nested}: {errors:#?}"
                        );
                    },
                );
            }
        }
    }
}

#[test]
fn line_number_zero_is_applied_and_diagnosed_only_under_pedantic() {
    // C99 §6.10.4p3: zero is out of range, so the behavior is undefined.
    // Clang applies it and reports it only under -pedantic; a file name in
    // the same directive applies as well.
    let source = "#line 0\n__LINE__\n#line 00 \"named.c\"\n__LINE__\n";
    let expected = [
        TokenType::Integer(IntegerTokenType::Int(0)),
        TokenType::Integer(IntegerTokenType::Int(0)),
    ];
    with_directive_tokens_at_path(source, Path::new("main.c"), |tokens, context| {
        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            expected
        );
        assert!(context.take_pending_errors().is_empty());
    });
    with_configured_directive_tokens(
        source,
        Path::new("main.c"),
        CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Warn),
        |tokens, context| {
            assert_eq!(
                tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
                expected
            );
            let vector = context.first_source_vector(tokens[1].source_vectors);
            assert_eq!(
                context.get_source_file(vector.source_file_index),
                Path::new("named.c")
            );
            let errors = context.take_pending_errors();
            let [
                TranslationError::Preprocessing(first),
                TranslationError::Preprocessing(second),
            ] = errors.as_slice()
            else {
                panic!("{errors:#?}");
            };
            assert!(matches!(
                first.error_type,
                PreprocessorErrorType::LineDirectiveNumberZero("0", ErrorSeverity::Warning)
            ));
            assert!(matches!(
                second.error_type,
                PreprocessorErrorType::LineDirectiveNumberZero("00", ErrorSeverity::Warning)
            ));
            assert_eq!(first.severity(), ErrorSeverity::Warning);
        },
    );
}

#[test]
fn line_numbers_beyond_the_c99_range_follow_clang() {
    // C99 §6.10.4p3 allows at most 2147483647. Clang applies a number up to
    // 4294967295, reported only under -pedantic, and wraps the next line;
    // it rejects a larger number and keeps the current line.
    let source = "#line 4294967295\n__LINE__\n__LINE__\n#line 4294967296\n__LINE__\n";
    let numbers = |tokens: &[Token], context: &Context<'_>| {
        tokens
            .iter()
            .map(|token| {
                let spelling = context.string_cache.at(token.contents);
                spelling.trim_end_matches('\0').to_owned()
            })
            .collect::<Vec<_>>()
    };
    with_directive_tokens_at_path(source, Path::new("main.c"), |tokens, context| {
        assert_eq!(numbers(tokens, context), ["4294967295", "0", "2"]);
        let errors = context.take_pending_errors();
        let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
            panic!("{errors:#?}");
        };
        assert!(matches!(
            error.error_type,
            PreprocessorErrorType::LineDirectiveNumberTooLarge("4294967296", ErrorSeverity::Error)
        ));
    });
    with_configured_directive_tokens(
        "#line 2147483648\n__LINE__\n",
        Path::new("main.c"),
        CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Warn),
        |tokens, context| {
            assert_eq!(numbers(tokens, context), ["2147483648"]);
            let errors = context.take_pending_errors();
            let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                panic!("{errors:#?}");
            };
            assert!(matches!(
                error.error_type,
                PreprocessorErrorType::LineDirectiveNumberTooLarge(
                    "2147483648",
                    ErrorSeverity::Warning
                )
            ));
        },
    );
}

#[test]
fn wide_line_file_name_is_diagnosed_and_ignored() {
    // C99 §6.10.4p1: the file name must be a character string literal. The
    // line number still applies.
    for source in [
        "#line 10 L\"logical.c\"\n__LINE__\n",
        "#define NAME L\"logical.c\"\n#line 10 NAME\n__LINE__\n",
    ] {
        with_directive_tokens_at_path(source, Path::new("main.c"), |tokens, context| {
            assert_eq!(
                tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
                [TokenType::Integer(IntegerTokenType::Int(10))],
                "{source:?}"
            );
            let vector = context.first_source_vector(tokens[0].source_vectors);
            assert_eq!(
                context.get_source_file(vector.source_file_index),
                Path::new("main.c"),
                "{source:?}"
            );
            let errors = context.take_pending_errors();
            let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                panic!("{source:?}: {errors:#?}");
            };
            assert!(
                matches!(
                    error.error_type,
                    PreprocessorErrorType::WideStringInLineDirective
                ),
                "{source:?}: {error:#?}"
            );
            assert_eq!(error.severity(), ErrorSeverity::Error);
        });
    }
}

#[test]
fn undefining_a_predefined_macro_is_diagnosed_and_keeps_it() {
    // C99 §6.10.8p4: predefined macro names cannot be undefined.
    for name in ["__LINE__", "__FILE__", "__STDC__", "__STDC_VERSION__"] {
        let source = format!("#undef {name}\n#ifdef {name}\nkept\n#endif\n");
        with_tokens_of(&source, "<directive-test>", |tokens, context| {
            assert_eq!(
                tokens
                    .iter()
                    .map(|token| context.string_cache.at(token.contents))
                    .collect::<Vec<_>>(),
                ["kept"],
                "{name}"
            );
            let errors = context.take_pending_errors();
            let [TranslationError::Preprocessing(error)] = errors.as_slice() else {
                panic!("{name}: {errors:#?}");
            };
            assert!(
                matches!(
                    error.error_type,
                    PreprocessorErrorType::UndefinitionOfBuiltInMacro(undefined)
                        if undefined == name
                ),
                "{name}: {error:#?}"
            );
            assert_eq!(error.severity(), ErrorSeverity::Warning);
        });
    }
    with_tokens_of(
        "#define M 1\n#undef M\nM\n",
        "<directive-test>",
        |tokens, context| {
            assert_eq!(context.string_cache.at(tokens[0].contents), "M");
            assert!(context.take_pending_errors().is_empty());
        },
    );
}

#[test]
fn directives_inside_macro_arguments_execute_before_argument_expansion() {
    for (source, expected) in [
        ("#define ID(x) x\nID(\n#define VALUE 42\nVALUE)\n", 42),
        (
            "#define ID(x) x\n#define VALUE 1\nID(\n#undef VALUE\n#define VALUE 43\nVALUE)\n",
            43,
        ),
        (
            "#define ID(x) x\nID(\n#if 0\n100\n#else\n44\n#endif\n)\n",
            44,
        ),
        ("#define ID(x) x\nID(\n#line 45\n__LINE__)\n", 45),
    ] {
        with_directive_tokens_at_path(source, Path::new("macro-directive.c"), |tokens, context| {
            assert_eq!(
                context.pending_error_count(),
                0,
                "{source}: {:?}",
                context.take_pending_errors()
            );
            assert_eq!(tokens.len(), 1, "{source}: {tokens:?}");
            assert_eq!(
                tokens[0].kind,
                TokenType::Integer(IntegerTokenType::Int(expected))
            );
        });
    }
}

#[test]
fn unknown_stdc_pragma_is_a_warning_and_preserves_the_following_declaration() {
    with_directive_tokens_at_path(
        "#pragma STDC FOO\nint following;\n",
        Path::new("pragma.c"),
        |tokens, context| {
            let errors = context.take_pending_errors();
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].severity(), ErrorSeverity::Warning);
            assert_eq!(tokens.len(), 3, "{tokens:?}");
        },
    );
}

/// The identifiers and integers `source` preprocesses to, spelled.
fn spellings(source: &str) -> Vec<String> {
    with_tokens_of(source, "<directive-test>", |tokens, context| {
        assert!(
            context.take_pending_errors().is_empty(),
            "{source:?} reported errors"
        );
        tokens
            .iter()
            .map(|token| match token.kind {
                | TokenType::Integer(IntegerTokenType::Int(value)) => value.to_string(),
                | _ => context.string_cache.at(token.contents).to_owned(),
            })
            .collect()
    })
}

#[test]
fn push_and_pop_macro_restore_definitions_in_stack_order() {
    // GCC manual, "Push/Pop Macro Pragmas": each pop restores the state of
    // the matching push, including "not defined".
    assert_eq!(
        spellings(
            "#define X 1\nX\n#pragma push_macro(\"X\")\n#undef X\n#define X 2\nX\n#pragma \
             push_macro(\"X\")\n#undef X\nX\n#pragma pop_macro(\"X\")\nX\n#pragma \
             pop_macro(\"X\")\nX\n"
        ),
        ["1", "2", "X", "2", "1"]
    );
    // A name that was not a macro becomes undefined again, and a function-
    // like definition comes back whole.
    assert_eq!(
        spellings(
            "#pragma push_macro(\"Y\")\n#define Y 3\nY\n#pragma pop_macro(\"Y\")\nY\n#define F(a) \
             a a\n#pragma push_macro(\"F\")\n#undef F\nF(4)\n#pragma pop_macro(\"F\")\nF(5)\n"
        ),
        ["3", "Y", "F", "(", "4", ")", "5", "5"]
    );
}

#[test]
fn push_and_pop_macro_ignore_unmatched_and_malformed_operands() {
    // Clang and GCC ignore a pop without a push, and an operand that is not
    // `("name")`, keeping the following line intact.
    assert_eq!(
        spellings(
            "#define Z 6\n#pragma pop_macro(\"Z\")\nZ\n#pragma push_macro(Z)\n#pragma \
             push_macro(\"Z\"\n#pragma push_macro\nZ\n_Pragma(\"push_macro(\\\"Z\\\")\")\n#undef \
             Z\n_Pragma(\"pop_macro(\\\"Z\\\")\") Z\n"
        ),
        ["6", "6", "6"]
    );
}

#[test]
fn push_and_pop_macro_name_identifiers_beyond_ascii() {
    // GCC and Clang restore `café`; a name is identified by its canonical
    // spelling, as for the identifier `café`, and `$` where accepted.
    assert_eq!(
        spellings(
            "#define café 1\n#pragma push_macro(\"café\")\n#undef café\n#define café \
             2\ncafé\n#pragma pop_macro(\"café\")\ncafé\n#define caf\\u00e9x 3\n#pragma \
             push_macro(\"caféx\")\n#undef caféx\n#pragma pop_macro(\"caféx\")\ncaféx\n#define $d \
             4\n#pragma push_macro(\"$d\")\n#undef $d\n#define $d 5\n#pragma \
             pop_macro(\"$d\")\n$d\n"
        ),
        ["2", "1", "3", "4"]
    );
    // An operand that does not spell one identifier is ignored.
    assert_eq!(
        spellings(
            "#define N 7\n#pragma push_macro(\"N \")\n#pragma push_macro(\"9N\")\n#pragma \
             push_macro(\"\")\n#undef N\n#define N 8\n#pragma pop_macro(\"N\")\nN\n"
        ),
        ["8"]
    );
}

/// A line number with a leading zero is decimal; Clang warns that it is
/// not octal, for `#line` and a GNU line marker, with or without digit
/// separators, unless it is zero; GCC says nothing.
/// C99: §6.10.4 paragraph 3, p. 158; PDF p. 170.
#[test]
fn line_numbers_with_a_leading_zero_are_decimal() {
    for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
        let configuration = CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow)
            .with_compiler_identity(identity);
        with_configured_directive_tokens(
            "#line 0123\n__LINE__\n#line 0'45\n__LINE__\n# 012 \"x.c\"\n__LINE__\n#line \
             00\n__LINE__\n",
            Path::new("main.c"),
            configuration,
            |tokens, context| {
                assert_eq!(
                    tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
                    [123, 45, 12, 0].map(|line| TokenType::Integer(IntegerTokenType::Int(line))),
                    "{identity:?}"
                );
                let warnings: Vec<_> = context
                    .take_pending_errors()
                    .into_iter()
                    .filter_map(|error| match error {
                        | TranslationError::Preprocessing(error) => match error.error_type {
                            | PreprocessorErrorType::LineNumberLeadingZero(marker) => Some(marker),
                            | _ => None,
                        },
                        | _ => None,
                    })
                    .collect();
                let expected: &[bool] = if identity == CompilerIdentity::Clang {
                    &[false, false, true]
                } else {
                    &[]
                };
                assert_eq!(warnings, expected, "{identity:?}");
            },
        );
    }
}

/// C23 §6.10.6p4: the line number is read as a decimal digit sequence
/// ignoring its digit separators, as GCC and Clang read it (GCC's
/// gcc.dg/c23-digit-separators-1.c); a separator not between digits
/// leaves it no digit sequence.
#[test]
fn line_numbers_ignore_c23_digit_separators() {
    let configuration = CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Warn);
    with_configured_directive_tokens(
        "#line 0'123\n__LINE__\n#line 4'56'7'8'9\n__LINE__\n",
        Path::new("main.c"),
        configuration,
        |tokens, context| {
            assert_eq!(
                tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
                [
                    TokenType::Integer(IntegerTokenType::Int(123)),
                    TokenType::Integer(IntegerTokenType::Int(456_789)),
                ]
            );
            // Only Clang's note that the leading zero is not octal.
            let errors = context.take_pending_errors();
            assert!(
                errors.iter().all(|error| matches!(
                    error,
                    TranslationError::Preprocessing(error) if matches!(
                        error.error_type,
                        PreprocessorErrorType::LineNumberLeadingZero(false)
                    )
                )),
                "{errors:#?}"
            );
        },
    );
    with_configured_directive_tokens(
        "#line 1'a\n__LINE__\n",
        Path::new("main.c"),
        configuration,
        |_, context| {
            let errors = context.take_pending_errors();
            assert!(
                errors.iter().any(|error| matches!(
                    error,
                    TranslationError::Preprocessing(error) if matches!(
                        error.error_type,
                        PreprocessorErrorType::LineDirectiveIsNotASimpleDigitSequence
                    )
                )),
                "{errors:#?}"
            );
        },
    );
}
