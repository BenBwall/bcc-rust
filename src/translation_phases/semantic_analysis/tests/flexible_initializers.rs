//! Initializing a flexible array member (GNU extension, #59): only a static
//! object's own structure may, under the extension policy as in Clang's
//! `-Wgnu-flexible-array-initializer`; elsewhere it is an error as in GCC
//! and Clang, except that GCC lets a string initialize the member of a
//! structure nested in a static object.

use std::fmt::Write as _;

use super::*;
use crate::{
    configuration::{
        CStandard,
        CompilerConfiguration,
        CompilerIdentity,
        ExtensionPolicy,
    },
    translation_phases::{
        ErrorSeverity,
        GetSeverity,
    },
};

/// A diagnostic's kind, line and column, and those of the source it
/// refers to.
type Positioned = (SemanticErrorKind, (u32, u32), Option<(u32, u32)>);

/// `(errors, extension diagnostics)` of `source` under `policy`.
fn diagnostics(source: &str, policy: ExtensionPolicy) -> (Vec<SemanticErrorKind>, usize) {
    let mut result = (Vec::new(), 0);
    with_configuration(
        source,
        CompilerConfiguration::new(CStandard::C11, policy),
        |context, _| {
            for error in context.take_pending_errors() {
                match error {
                    | TranslationError::Semantic(e) => result.0.push(e.kind),
                    | TranslationError::Extension(_) => result.1 += 1,
                    | other => panic!("{source}: unexpected {other:?}"),
                }
            }
        },
    );
    result
}

const STATIC: &str = r#"struct F { int n; int v[]; };
    static struct F f = { 3, { 1, 2, 3 } };
    struct S { short len; char text[]; } const msg = { 5, "hello" };
    struct F elided = { 1, 2, 3 };
    struct F designated = { .v = { [4] = 1 } };
    void g(void) { static struct F local = { 1, { 2 } }; (void)local; }
    _Static_assert(sizeof f == sizeof(struct F), "sizeof is the structure's");"#;

#[test]
fn static_objects_initialize_their_flexible_array_member_as_an_extension() {
    // Clang: accepted silently by default, warned with -pedantic, an error
    // with -pedantic-errors; one diagnostic per initialized member.
    assert_eq!(diagnostics(STATIC, ExtensionPolicy::Allow), (vec![], 0));
    assert_eq!(diagnostics(STATIC, ExtensionPolicy::Warn), (vec![], 5));
    assert_eq!(diagnostics(STATIC, ExtensionPolicy::Deny), (vec![], 5));
    with_configuration(
        STATIC,
        CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow),
        |context, s| {
            assert!(context.take_pending_errors().is_empty());
            let size = |name: &str| {
                let binding = s
                    .bindings
                    .iter()
                    .position(|b| context.string_cache.at(b.name.name) == name)
                    .unwrap();
                s.flexible_object_size(binding)
            };
            assert_eq!(size("f"), Some(16));
            assert_eq!(size("msg"), Some(8));
            assert_eq!(size("elided"), Some(12));
            assert_eq!(size("designated"), Some(24));
            assert_eq!(size("local"), Some(8));
        },
    );
}

#[test]
fn other_flexible_array_member_initializers_are_errors() {
    for source in [
        // Automatic storage.
        "struct F { int n; int v[]; }; void g(void) { struct F a = { 1, { 2 } }; (void)a; }",
        // A structure nested in another object, braced or by brace elision.
        "struct F { int n; int v[]; }; struct G { struct F f; int after; } g = { { 1, { 2 } } };",
        "struct F { int n; int v[]; }; struct G { struct F f; int after; } g = { 1, 3 };",
        "struct F { int n; int v[]; }; struct F a[2] = { 1, 2 };",
        // A designated list for a member that is not the object's own.
        "struct F { int n; int v[]; }; struct G { struct F f; } g = { .f.v = { 1 } };",
        // Compound literals.
        "struct F { int n; int v[]; }; struct F *p = &(struct F){ 1, { 2 } };",
    ] {
        assert_eq!(
            diagnostics(source, ExtensionPolicy::Allow).0,
            [SemanticErrorKind::FlexibleArrayInitializer],
            "{source}"
        );
    }
    // Initializers that leave the member empty stay valid.
    assert_eq!(
        diagnostics(
            "struct F { int n; int v[]; }; void g(void) { struct F a = { 1 }; (void)a; } struct G \
             { struct F f; int after; } outer = { { 1 }, 2 };",
            ExtensionPolicy::Allow
        ),
        (vec![], 0)
    );
}

/// The storage sizes semantic analysis records for objects whose
/// initializer gives their flexible array member elements.
fn flexible_sizes(source: &str) -> Vec<u64> {
    let mut sizes = Vec::new();
    with_configuration(
        source,
        CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow),
        |context, s| {
            assert!(context.take_pending_errors().is_empty(), "{source}");
            sizes = (0..s.bindings.len())
                .filter_map(|binding| s.flexible_object_size(binding))
                .collect();
        },
    );
    sizes
}

#[test]
fn empty_lists_initialize_any_flexible_array_member_as_an_extension() {
    // Clang accepts an empty list for every flexible array member, with one
    // extension diagnostic each; GCC rejects the automatic ones.
    const EMPTY: &str = "struct F { int n; int v[]; };
        void g(void) { struct F a = { 1, {} }; struct F b = { .v = {}, .n = 2 }; (void)a; (void)b; \
                         }
        struct G { struct F f; int after; } outer = { { 1, {} }, 2 };
        struct F *p = &(struct F){ 1, {} };
        static struct F s = { 1, {} };";
    assert_eq!(diagnostics(EMPTY, ExtensionPolicy::Allow), (vec![], 0));
    // Five flexible array initializations, five C23 empty initializers and
    // a structure with a flexible array member inside another.
    assert_eq!(diagnostics(EMPTY, ExtensionPolicy::Warn), (vec![], 11));
    // Only the static object's own member records an extent.
    assert_eq!(flexible_sizes(EMPTY), [4]);
}

#[test]
fn brace_elision_into_flexible_array_elements_counts_each_element() {
    // Clang: the elided pair gives one element, and the braced list four.
    assert_eq!(
        flexible_sizes(
            "struct Q { int n; struct { short a, b; } v[]; };
             static struct Q one = { 1, 2 };
             static struct Q four = { 1, { { 4, 5 }, 6, 7, [3].b = 8 } };"
        ),
        [8, 20]
    );
}

/// Each semantic diagnostic of `source` with its line and column, and the
/// line and column of the source it refers to.
fn positioned(source: &str) -> Vec<Positioned> {
    let mut result = Vec::new();
    with_configuration(
        source,
        CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow),
        |context, _| {
            for error in context.take_pending_errors() {
                let TranslationError::Semantic(error) = error else {
                    panic!("{source}: unexpected {error:?}");
                };
                let at = |source: SourceVectors| {
                    let position =
                        crate::translation_phases::GetPosition::position(&source, context);
                    (position.line, position.column)
                };
                result.push((error.kind, at(error.source_vectors), error.previous.map(at)));
            }
        },
    );
    result
}

#[test]
fn a_designated_flexible_array_member_needs_braces_and_no_inner_designator() {
    use SemanticErrorKind::{
        FlexibleArrayBraces as Braces,
        FlexibleArrayDesignator as Inner,
    };
    // Clang 23's diagnostics and positions, each with a note at the member;
    // `.v[1] = 2` gets both. A string literal or a list is accepted, and an
    // element brace elision reaches stays valid without a designator.
    let source = "struct F { int n; int v[]; };
struct F h = { .v = 5 };
struct F d = { .v[1] = 2 };
struct F e = { .v[1] = { 2 } };
static struct F l = { .v = { 1, 2, 3 }, .v[0] = 4 };
struct S { short len; char text[]; } const s = { .text = \"hi\", .len = 2 };
static struct F elided = { 1, 2 };
void f(void) { struct F a = { .v = 5 }; (void)a; }";
    let member = Some((1, 23));
    assert_eq!(
        positioned(source),
        [
            (Braces, (2, 21), member),
            (Inner, (3, 18), member),
            (Braces, (3, 24), member),
            (Inner, (4, 18), member),
            (Inner, (5, 43), member),
            (Braces, (5, 49), member),
            (Braces, (8, 36), member),
        ]
    );
}

#[test]
fn the_last_initializer_of_a_flexible_array_member_sets_its_extent() {
    use SemanticErrorKind::InitializerOverride as Overrides;
    // §6.7.8p19: a later list or string replaces the whole member, so the
    // object ends with it, as Clang 23 allocates it (8 bytes for `twice`,
    // where it warns at `{ 4 }` with a note at `{ 1, 2, 3 }`). An element
    // brace elision reaches replaces only that element (`elided` keeps
    // three), and a later, longer list extends the member.
    let source = "struct F { int n; int v[]; };
static struct F twice = { .v = { 1, 2, 3 }, .n = 1, .v = { 4 } };
static struct F longer = { .v = { 1 }, .n = 1, .v = { 4, 5, 6 } };
static struct F emptied = { .v = { 1, 2 }, .n = 1, .v = {} };
static struct F elided = { .v = { 1 }, .n = 1, 4, 5, 6 };
static struct S { int n; char t[]; } shorter = { .t = \"hello\", .t = \"x\" };";
    assert_eq!(
        positioned(source),
        [
            (Overrides, (2, 58), Some((2, 32))),
            (Overrides, (3, 53), Some((3, 33))),
            (Overrides, (4, 57), Some((4, 34))),
            (Overrides, (5, 48), Some((5, 35))),
            (Overrides, (6, 69), Some((6, 55))),
        ]
    );
    with_configuration(
        source,
        CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow),
        |context, s| {
            drop(context.take_pending_errors());
            let size = |name: &str| {
                let binding = s
                    .bindings
                    .iter()
                    .position(|b| context.string_cache.at(b.name.name) == name)
                    .unwrap();
                s.flexible_object_size(binding)
            };
            assert_eq!(size("twice"), Some(8));
            assert_eq!(size("longer"), Some(16));
            assert_eq!(size("emptied"), Some(4));
            assert_eq!(size("elided"), Some(16));
            assert_eq!(size("shorter"), Some(6));
        },
    );
}

/// The errors of `source` and the storage size recorded for each object
/// whose initializer fills a flexible array member, under `identity`.
/// Clang's `-Winitializer-overrides` warnings are left out.
fn nested(source: &str, identity: CompilerIdentity) -> (Vec<SemanticErrorKind>, Vec<u64>) {
    let mut result = (Vec::new(), Vec::new());
    with_configuration(
        source,
        CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow)
            .with_compiler_identity(identity),
        |context, s| {
            for error in context.take_pending_errors() {
                if error.severity() == ErrorSeverity::Error
                    && let TranslationError::Semantic(e) = error
                {
                    result.0.push(e.kind);
                }
            }
            result.1 = (0..s.bindings.len())
                .filter_map(|binding| s.flexible_object_size(binding))
                .collect();
        },
    );
    result
}

/// GCC 14 lets a string initialize the flexible array member of a
/// structure nested in a static object (gcc.c-torture/execute/pr28865.c)
/// and writes it where the member begins; the object keeps its type's size
/// where the string fits and extends to the string's end where it does
/// not. Clang 23 refuses each of these.
#[test]
fn gcc_strings_initialize_nested_flexible_array_members() {
    const PRELUDE: &str = "struct A { int a; char b[]; }; union B { struct A a; char b[36]; }; ";
    for (object, size) in [
        // In a union member, inside the union (pr28865) and past it.
        (
            "union B o = { { 1, \"123456789012345678901234567890\" } };",
            36,
        ),
        (
            "union { struct A a; int x; } o = { { 3, \"0123456789\" } };",
            15,
        ),
        // Designated, by brace elision, and empty.
        (
            "union { int x; struct A a; } o = { .a = { 4, \"xyz\" } };",
            8,
        ),
        ("union B o = { 9, \"elided\" };", 36),
        ("union B o = { { 1, \"\" } };", 36),
        // At the end of a structure, and through both.
        (
            "struct { int n; struct A a; } o = { 5, { 6, \"nested\" } };",
            15,
        ),
        (
            "struct { int w; union B u; } o = { 7, { { 8, \"wrapped\" } } };",
            40,
        ),
        (
            "void f(void) { static union B o = { { 1, \"local\" } }; (void)o; }",
            36,
        ),
    ] {
        let source = format!("{PRELUDE}{object}");
        assert_eq!(
            nested(&source, CompilerIdentity::Gcc),
            (vec![], vec![size]),
            "{source}"
        );
        assert_eq!(
            nested(&source, CompilerIdentity::Clang),
            (vec![SemanticErrorKind::FlexibleArrayInitializer], vec![]),
            "{source}"
        );
    }
}

/// What GCC 14 refuses of a nested flexible array member ("initialization
/// of flexible array member in a nested context", "non-static
/// initialization of a flexible array member"), and a member that other
/// members follow, where GCC writes the string over them.
#[test]
fn gcc_refuses_other_nested_flexible_array_initializers() {
    const PRELUDE: &str = "struct A { int a; char b[]; }; union B { struct A a; char b[36]; }; \
                           struct I { int a; int b[]; }; ";
    for object in [
        // A brace-enclosed list with elements.
        "union { struct I a; char c[4]; } o = { { 1, { 2, 3, 4 } } };",
        "union B o = { { 1, { 'a', 'b' } } };",
        // An array of the objects.
        "union B o[2] = { { { 1, \"abc\" } }, { { 2, \"def\" } } };",
        // Automatic storage.
        "void f(void) { union B o = { { 1, \"auto\" } }; (void)o; }",
        // Members after the structure.
        "struct { struct A a; int n; } o = { { 2, \"mid\" }, 3 };",
        "struct { union B u; int n; } o = { { { 2, \"mid\" } }, 3 };",
        // Both again in the union member the initializer selects, beside a
        // member that would be accepted: the path taken decides.
        "union { struct A a; struct A arr[1]; } o = { .arr[0] = { 1, \"abc\" } };",
        "union { struct A a; struct { struct A inner; int after; } b; } o = { .b.inner = { 1, \
         \"abcd\" } };",
    ] {
        let source = format!("{PRELUDE}{object}");
        let (errors, sizes) = nested(&source, CompilerIdentity::Gcc);
        assert!(
            !errors.is_empty()
                && errors
                    .iter()
                    .all(|&kind| kind == SemanticErrorKind::FlexibleArrayInitializer),
            "{source}: {errors:?}"
        );
        assert_eq!(sizes, [0_u64; 0], "{source}");
    }
}

/// A bare string of another character kind is reported once, as the
/// invalid initializer of the array it is, not as a flexible array member
/// that may not be initialized as well. In braces it is a list of one
/// element, a pointer for a `char`, which the nested member does not take.
#[test]
fn gcc_nested_flexible_string_of_another_kind_is_refused() {
    const PRELUDE: &str = "struct A { int a; char b[]; }; union B { struct A a; char b[36]; }; ";
    assert_eq!(
        nested(
            &format!("{PRELUDE}union B o = {{ {{ 1, L\"wide\" }} }};"),
            CompilerIdentity::Gcc
        ),
        (vec![SemanticErrorKind::InvalidInitializer], vec![])
    );
    let (errors, sizes) = nested(
        &format!("{PRELUDE}union B o = {{ {{ 1, {{ L\"wide\" }} }} }};"),
        CompilerIdentity::Gcc,
    );
    assert_eq!(
        errors.first(),
        Some(&SemanticErrorKind::FlexibleArrayInitializer),
        "{errors:?}"
    );
    assert_eq!(sizes, [0_u64; 0]);
}

/// GCC emits no bytes for a subobject of size zero (`output_constant`), so
/// it drops a string for a nested member below one, braced or not: the
/// object keeps its type's size, as GCC 13 and 14 emit it. The object's own
/// member, and a nested one below no such subobject, keep their string.
#[test]
fn gcc_drops_a_nested_string_below_a_subobject_of_no_size() {
    const PRELUDE: &str = "struct S { char z[0]; char a[]; }; struct A { int n; char a[]; }; ";
    for (object, size) in [
        (
            "struct { char h; struct S s; } o = { .h = 1, .s.a = \"abc\" };",
            1,
        ),
        (
            "struct { char h; struct S s; } o = { 1, { .a = { \"abc\" } } };",
            1,
        ),
        (
            "struct { char h; union { struct S s; int alt; } u; } o = { .h = 1, .u.s.a = \"abc\" \
             };",
            8,
        ),
        (
            "struct { int h; struct { int k; struct S in; } w; } o = { .h = 1, .w.in.a = \
             \"abcdef\" };",
            8,
        ),
        (
            "struct { int h; struct { struct S in; } w; } o = { .h = 1, .w.in.a = \"abcdef\" };",
            4,
        ),
        (
            "struct { char h; struct A s; } o = { .h = 1, .s.a = \"abc\" };",
            12,
        ),
        ("struct S o = { .a = \"abc\" };", 4),
    ] {
        let source = format!("{PRELUDE}{object}");
        assert_eq!(
            nested(&source, CompilerIdentity::Gcc),
            (vec![], vec![size]),
            "{source}"
        );
    }
}

/// C99 §6.7.8p14 lets braces enclose the string, as GCC 14 accepts them
/// around a nested member's too, positional or designated.
#[test]
fn gcc_nested_flexible_strings_take_optional_braces() {
    const PRELUDE: &str = "struct A { int a; char b[]; }; union B { struct A a; char b[16]; }; ";
    for (object, size) in [
        ("union B o = { { 1, { \"abc\" } } };", 16),
        ("union B o = { .a.b = { \"abc\" } };", 16),
        (
            "union { struct A a; int x; } o = { .a = { .b = { \"abcdef\" } } };",
            11,
        ),
    ] {
        let source = format!("{PRELUDE}{object}");
        assert_eq!(
            nested(&source, CompilerIdentity::Gcc),
            (vec![], vec![size]),
            "{source}"
        );
    }
}

/// A later initializer for a subobject that holds the member overrides the
/// string with the rest of the subobject (§6.7.8p19; for a union, the whole
/// member initialized before, §6.7.8p17), so the object ends as the last
/// initializer leaves it: with no string, or with the one written last,
/// wherever its member begins. The sizes are those of the bytes GCC 14.2
/// emits.
#[test]
fn gcc_nested_flexible_strings_follow_overriding_initializers() {
    const PRELUDE: &str = "struct A { int a; char b[]; }; union U { struct A a; int n; }; union V \
                           { struct A a; unsigned char bytes[16]; }; union P { struct A a; struct \
                           { int pad; struct A a; } b; }; ";
    for (object, sizes) in [
        // Another union member, and the same structure again.
        ("union U o = { .a = { 1, \"abcdef\" }, .n = 2 };", &[][..]),
        ("union V o = { .a = { 1, \"abcdef\" }, .a = { 2 } };", &[]),
        (
            "struct { int k; union U u; } o = { .u.a = { 1, \"abcdef\" }, .u = { .n = 2 } };",
            &[],
        ),
        // A string again after the replacement, shorter or elsewhere.
        (
            "union U o = { .a = { 1, \"abcdef\" }, .n = 2, .a = { 3, \"xy\" } };",
            &[7],
        ),
        (
            "union P o = { .a = { 1, \"abcdef\" }, .b = { 2, { 3, \"x\" } } };",
            &[10],
        ),
        (
            "union P o = { .b = { 2, { 3, \"abcdef\" } }, .a = { 1, \"x\" } };",
            &[8],
        ),
        ("union U o = { .a.b = \"abcdef\", .a.b = \"x\" };", &[6]),
        // What does not replace the structure keeps its string.
        ("union U o = { .a = { 1, \"abcdef\" }, .a.a = 9 };", &[11]),
        ("union U o = { .a.b = \"abcdef\", .a.a = 9 };", &[11]),
    ] {
        let source = format!("{PRELUDE}{object}");
        assert_eq!(
            nested(&source, CompilerIdentity::Gcc),
            (vec![], sizes.to_vec()),
            "{source}"
        );
    }
}

/// Whether a nested member may take its string is read off the path the
/// initializer took to it, never searched for in the object's type: a
/// union member the initializer leaves alone costs nothing, however many
/// subobjects it has. Here it has 2^64, which a search of the type that
/// stopped at the selected member only afterwards would have to visit.
#[test]
fn an_unselected_union_member_costs_a_nested_flexible_string_nothing() {
    let mut source = String::from("struct A { int a; char b[]; }; union L0 { int x; }; ");
    for level in 1..=64 {
        let below = level - 1;
        write!(source, "union L{level} {{ union L{below} x, y; }}; ").unwrap();
    }
    source.push_str("union { union L64 dead; struct A a; } o = { .a = { 1, \"abc\" } };");
    assert_eq!(
        nested(&source, CompilerIdentity::Gcc),
        (vec![], vec![8]),
        "{source}"
    );
}

/// The plan work of resolving the extent GCC's string gives the nested
/// member, of `source` under GCC's identity.
fn gcc_plan_work(source: &str) -> usize {
    let tu = Bump::new();
    let scratch = Bump::new();
    let source = tu.alloc_str(&format!("{source}\n"));
    let mut context = Context::with_configuration(
        &tu,
        CompilerConfiguration::new(CStandard::C11, ExtensionPolicy::Allow)
            .with_compiler_identity(CompilerIdentity::Gcc),
    );
    let unit = crate::pipeline::parse_translation_unit(
        &mut context,
        Path::new("<input>"),
        source,
        crate::headers::HeaderSearch::default(),
    );
    let mut analyzer = Analyzer::new(&mut context, &scratch);
    for &root in unit.external_declarations().iter().rev() {
        analyzer.work.push(Work::Root(root));
    }
    while let Some(work) = analyzer.work.pop() {
        analyzer.step(work);
    }
    // Each later member warns as Clang's `-Winitializer-overrides` does.
    let errors = analyzer
        .context
        .take_pending_errors()
        .into_iter()
        .filter(|error| error.severity() == ErrorSeverity::Error)
        .count();
    assert_eq!(errors, 0, "{source}");
    analyzer.review_steps.get()[3]
}

/// Each union an initializer selects a member of is looked up by its offset
/// and type, never searched for among the others: after a string fills
/// `v0.a.s`, selecting a member of each of `n` distinct union types costs
/// work in proportion to `n` (64k unions took 10 s when each selection
/// scanned the earlier ones).
#[test]
fn selections_of_many_unions_resolve_a_nested_string_in_linear_work() {
    let source = |n: usize| {
        let mut source = String::from("struct A { int n; char s[]; };\n");
        for i in 0..n {
            writeln!(source, "union V{i} {{ struct A a; int n; }};").unwrap();
        }
        source.push_str("union U {\n");
        for i in 0..n {
            writeln!(source, "union V{i} v{i};").unwrap();
        }
        source.push_str("} u = { .v0.a.s = \"abc\",\n");
        for i in 1..n {
            writeln!(source, ".v{i}.n = 2,").unwrap();
        }
        source + "};"
    };
    let small = gcc_plan_work(&source(256));
    let large = gcc_plan_work(&source(2_048));
    assert!(
        large <= 9 * small,
        "{small} steps for 2^8 unions, {large} for 2^11"
    );
}

/// A range designator inside the object's own member repeats its element
/// from the range's first element, while the member's extent follows the
/// last (GNU "Designated Initializers").
#[test]
fn a_range_inside_the_own_member_extends_it_to_its_last_element() {
    assert_eq!(
        nested(
            "struct F { int n; int v[]; }; static struct F f = { 1, { [1 ... 3] = 7 } };",
            CompilerIdentity::Clang
        ),
        (vec![], vec![20])
    );
}
