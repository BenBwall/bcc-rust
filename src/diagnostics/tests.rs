use std::path::Path;

use super::{
    formatting::MAX_QUOTED_SPELLING,
    *,
};
use crate::translation_phases::{
    ErrorSeverity,
    SourceVectors,
};

fn with_context<R>(text: &str, inspect: impl FnOnce(&mut Context<'_>, u32) -> R) -> R {
    let tu = Bump::new();
    let mut context = Context::new(&tu);
    let file = context.intern_source_file(Path::new("example.c"));
    context.record_source_text(file, text);
    inspect(&mut context, file)
}

fn span(context: &mut Context<'_>, file: u32, text: &str, needle: &str) -> SourceVectors {
    let index = text.find(needle).expect("needle occurs in text");
    let line = text[..index].matches('\n').count() + 1;
    let column = index - text[..index].rfind('\n').map_or(0, |newline| newline + 1) + 1;
    context.create_source_vectors(
        crate::translation_phases::SourcePosition {
            index,
            line: u32::try_from(line).unwrap(),
            column: u32::try_from(column).unwrap(),
        },
        file,
        needle.len(),
    )
}

#[test]
fn renders_primary_and_secondary_labels_with_notes() {
    let text = "int x \"abc\";\n";
    with_context(text, |context, file| {
        let primary = span(context, file, text, "\"abc\"");
        let secondary = span(context, file, text, "x");
        let arena = Bump::new();
        let diagnostic = Explanation::new(&arena, "expected `;`, found string literal")
            .label("expected `;`")
            .note("a declaration ends with `;`")
            .help("add `;` after `x`")
            .at(ErrorSeverity::Error, primary)
            .secondary(secondary, "declarator");

        let mut renderer = Renderer::new(ColorChoice::Plain);
        let actual = renderer.render_text(&diagnostic, context).to_owned();

        assert_eq!(
            actual,
            "error: expected `;`, found string literal\n --> example.c:1:7\n  |\n1 | int x \
             \"abc\";\n  |     - ^^^^^ expected `;`\n  |     |\n  |     declarator\n  |\n  = \
             note: a declaration ends with `;`\n  = help: add `;` after `x`\n\n"
        );
        assert_eq!(renderer.render_text(&diagnostic, context), actual);
    });
}

#[test]
fn reused_renderer_uses_the_current_contexts_line_starts() {
    let mut renderer = Renderer::new(ColorChoice::Plain);
    with_context("first line", |context, file| {
        let source = span(context, file, "first line", "first");
        let arena = Bump::new();
        let diagnostic = Explanation::new(&arena, "first").at(ErrorSeverity::Error, source);
        _ = renderer.render_text(&diagnostic, context);
    });
    with_context("x\ny\n", |context, file| {
        let source = span(context, file, "x\ny\n", "y");
        let arena = Bump::new();
        let diagnostic = Explanation::new(&arena, "second").at(ErrorSeverity::Error, source);
        let output = renderer.render_text(&diagnostic, context);
        assert!(output.contains("2 | y"), "{output}");
    });
}

#[test]
fn per_diagnostic_scratch_does_not_scale_with_source_line_count() {
    let scratch_for = |lines| {
        with_context(&"int x;\n".repeat(lines), |context, file| {
            let source = span(context, file, "int x;\n", "x");
            let arena = Bump::new();
            let diagnostic = Explanation::new(&arena, "example").at(ErrorSeverity::Error, source);
            let mut renderer = Renderer::new(ColorChoice::Plain);
            let first = renderer.render_text(&diagnostic, context).to_owned();
            let used = context.tu_arena().used();
            for _ in 0..16 {
                assert_eq!(renderer.render_text(&diagnostic, context), first);
            }
            assert_eq!(context.tu_arena().used(), used);
            renderer.scratch.high_water()
        })
    };
    assert_eq!(scratch_for(32), scratch_for(8_192));
}

#[test]
fn replaced_source_text_uses_its_own_line_index() {
    with_context("first line", |context, file| {
        let mut renderer = Renderer::new(ColorChoice::Plain);
        let arena = Bump::new();
        let source = span(context, file, "first line", "first");
        let diagnostic = Explanation::new(&arena, "first").at(ErrorSeverity::Error, source);
        _ = renderer.render_text(&diagnostic, context);

        let text = "x\r\ny\rz\n";
        context.record_source_text(file, text);
        let source = context.create_source_vectors(
            crate::translation_phases::SourcePosition {
                index:  5,
                line:   3,
                column: 1,
            },
            file,
            1,
        );
        let diagnostic = Explanation::new(&arena, "second").at(ErrorSeverity::Error, source);
        let output = renderer.render_text(&diagnostic, context);
        assert_eq!(
            output,
            "error: second\n --> example.c:3:1\n  |\n3 | z\n  | ^\n\n"
        );
    });
}

#[test]
fn zero_length_ranges_point_after_the_line() {
    let text = "int x";
    with_context(text, |context, file| {
        let end = context.create_source_vectors(
            crate::translation_phases::SourcePosition {
                index:  5,
                line:   1,
                column: 6,
            },
            file,
            0,
        );
        let arena = Bump::new();
        let diagnostic =
            Explanation::new(&arena, "no newline at end of file").at(ErrorSeverity::Warning, end);

        let mut renderer = Renderer::new(ColorChoice::Plain);
        let output = renderer.render_text(&diagnostic, context);

        assert!(output.contains("1 | int x\n  |      ^\n"), "{output}");
    });
}

/// Renders `build`'s diagnostic about `text`, at the range `caret` spells,
/// in `format` with `presentation`.
fn render_fix_its(
    text: &str,
    caret: &str,
    format: crate::configuration::DiagnosticFormat,
    presentation: crate::configuration::DiagnosticPresentation,
    build: impl for<'d> FnOnce(Diagnostic<'d>, &mut dyn FnMut(&str) -> SourceVectors) -> Diagnostic<'d>,
) -> String {
    with_context(text, |context, file| {
        context.configuration = context
            .configuration
            .with_diagnostic_format(format)
            .with_diagnostic_presentation(presentation);
        let primary = span(context, file, text, caret);
        let arena = Bump::new();
        let diagnostic = Explanation::new(&arena, "e").at(ErrorSeverity::Error, primary);
        let diagnostic = build(diagnostic, &mut |needle| span(context, file, text, needle));
        let mut renderer = Renderer::new(ColorChoice::Plain);
        renderer.render_text(&diagnostic, context).to_owned()
    })
}

#[test]
fn gcc_underlines_a_replacement_its_caret_line_did_not_draw() {
    let output = render_fix_its(
        "int x = foo;\n",
        "x",
        crate::configuration::DiagnosticFormat::Gcc,
        crate::configuration::DiagnosticPresentation::default(),
        |diagnostic, at| diagnostic.fix_it(FixItPlace::Replace(at("foo")), "bar"),
    );
    assert!(
        output.ends_with(
            "    1 | int x = foo;\n      |     ^\n      |         ---\n      |         bar\n"
        ),
        "{output}"
    );
}

#[test]
fn gcc_joins_hints_whose_text_would_overlap() {
    // GCC's example in `diagnostic-show-locus.cc`: a C-style cast becomes
    // a `const_cast`.
    let output = render_fix_its(
        "foo *f = (foo *)ptr->field;\n",
        "field",
        crate::configuration::DiagnosticFormat::Gcc,
        crate::configuration::DiagnosticPresentation::default(),
        |diagnostic, at| {
            diagnostic
                .fix_it(FixItPlace::Replace(at("(")), "const_cast<")
                .fix_it(FixItPlace::Replace(at(")")), "> (")
                .fix_it(FixItPlace::Before(at(";")), ")")
        },
    );
    assert!(
        output.ends_with(
            "      |          -----------------\n      |          const_cast<foo *> (ptr->field)\n"
        ),
        "{output}"
    );
}

#[test]
fn clang_moves_a_hint_past_the_text_before_it() {
    let output = render_fix_its(
        "int y = x;\n",
        "y",
        crate::configuration::DiagnosticFormat::Clang,
        crate::configuration::DiagnosticPresentation::default(),
        |diagnostic, at| {
            diagnostic
                .fix_it(FixItPlace::Before(at("x")), "abcdef")
                .fix_it(FixItPlace::After(at("x")), ")")
        },
    );
    // The insertion after `x` reaches the caret line out to its column.
    assert_eq!(
        output,
        "example.c:1:5: error: e\n    1 | int y = x;\n      |     ^    \n      |         abcdef \
         )\n"
    );
}

#[test]
fn parseable_hints_escape_their_text() {
    let output = render_fix_its(
        "int y = x;\n",
        "y",
        crate::configuration::DiagnosticFormat::Gcc,
        crate::configuration::DiagnosticPresentation {
            caret: false,
            parseable: true,
            ..crate::configuration::DiagnosticPresentation::default()
        },
        |diagnostic, at| diagnostic.fix_it(FixItPlace::Before(at("x")), "a\"\\\t\u{e9}"),
    );
    assert_eq!(
        output,
        "example.c:1:5: error: e\nfix-it:\"example.c\":{1:9-1:9}:\"a\\\"\\\\\\t\\303\\251\"\n"
    );
}

fn c_quoted(prefix: &str, quote: char, value: &str) -> String {
    let mut out = String::new();
    write_c_quoted(&mut out, prefix, quote, value).expect("writing to a string cannot fail");
    out
}

#[test]
fn quoted_strings_use_c_escapes() {
    assert_eq!(c_quoted("L", '"', "a\n\"\u{1b}"), "L\"a\\n\\\"\\033\"");
    assert_eq!(c_quoted("", '\'', "'"), "'\\''");
    assert_eq!(quote_spelling("12\0").to_string(), "`12`");
    let long = "a".repeat(MAX_QUOTED_SPELLING);
    assert_eq!(quote_spelling(&long).to_string(), format!("`{long}`"));
    assert_eq!(
        quote_spelling(&format!("{long}é")).to_string(),
        format!("`{}…`", &long[1..])
    );
    assert_eq!(count_of(1, "error").to_string(), "1 error");
    assert_eq!(count_of(2, "error").to_string(), "2 errors");
}

/// A line longer than 4096 bytes is not quoted, as Clang quotes none
/// (`MaxLineLengthToPrint`): every diagnostic on such a line printed all of
/// it again, so a few thousand of them on one generated line wrote hundreds
/// of megabytes. A diagnostic with nothing left to quote prints its place
/// alone, without the snippet's empty gutter lines. A shorter line keeps
/// its snippet.
#[test]
fn lines_too_long_to_print_are_not_quoted() {
    for (length, quoted) in [(4000, true), (5000, false)] {
        let text = format!(
            "int x = {};\nint y \"abc\";\n",
            "1+".repeat(length / 2) + "1"
        );
        with_context(&text, |context, file| {
            let long = span(context, file, &text, "int x");
            let short = span(context, file, &text, "\"abc\"");
            let arena = Bump::new();
            let mut renderer = Renderer::new(ColorChoice::Plain);
            let diagnostic = Explanation::new(&arena, "on the long line")
                .label("here")
                .at(ErrorSeverity::Error, long);
            let actual = renderer.render_text(&diagnostic, context).to_owned();
            assert!(actual.contains(" --> example.c:1:1\n"), "{actual}");
            assert_eq!(actual.contains("1+1+1"), quoted, "{length}: {actual}");
            assert!(actual.len() < 9000, "{length}: {}", actual.len());
            if !quoted {
                assert!(
                    !actual.lines().any(|line| line.trim() == "|"),
                    "{length}: {actual}"
                );
            }
            let diagnostic = Explanation::new(&arena, "on the short line")
                .label("here")
                .at(ErrorSeverity::Error, short)
                .secondary(long, "the long line");
            let actual = renderer.render_text(&diagnostic, context).to_owned();
            assert!(actual.contains("2 | int y \"abc\";"), "{actual}");
            assert_eq!(actual.contains("1+1+1"), quoted, "{length}: {actual}");
        });
    }
}
