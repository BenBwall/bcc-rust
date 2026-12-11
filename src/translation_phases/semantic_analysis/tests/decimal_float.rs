//! The decimal floating types under the GCC identity on x86-64 Linux: their
//! place in the usual arithmetic conversions, their constants and folding,
//! GCC's constraints, and the refusals of the Clang identity and of the
//! targets without them.

use super::*;
use crate::{
    configuration::{
        CStandard,
        CompilerConfiguration,
        CompilerIdentity,
        ExtensionPolicy,
    },
    target::Target,
};

fn gcc(standard: CStandard, policy: ExtensionPolicy) -> CompilerConfiguration {
    CompilerConfiguration::new(standard, policy)
        .with_compiler_identity(CompilerIdentity::Gcc)
        .with_target(Target::LinuxGnu)
}

fn messages(context: &mut Context<'_>) -> Vec<String> {
    context
        .take_pending_errors()
        .iter()
        .map(|error| format!("{error:?}"))
        .collect()
}

/// C23 §6.3.1.8p1: the wider decimal type wins and an integer operand
/// converts to it; constants fold with libgcc's results, keeping their
/// quantum, and a cast of a decimal constant to an integer type is an
/// integer constant expression in every mode.
#[test]
fn decimal_types_convert_and_fold() {
    let source = r#"
#define T(x) _Generic((x), _Decimal32: 1, _Decimal64: 2, _Decimal128: 3, int: 4, default: 0)
_Decimal32 a; _Decimal64 b; _Decimal128 c;
_Static_assert(T(a) == 1 && T(1.0df) == 1 && T(1.0DD) == 2 && T(1.0dl) == 3, "suffixes");
_Static_assert(T(a + 1) == 1 && T(a + b) == 2 && T(b * c) == 3 && T(-a) == 1, "conversions");
_Static_assert(T(a < b) == 4 && T(!a) == 4 && T(1 ? a : c) == 3, "results");
_Static_assert(sizeof(_Decimal32) == 4 && _Alignof(_Decimal128) == 16, "layout");
_Static_assert(!__builtin_types_compatible_p(_Decimal64, double), "distinct");
_Static_assert((int)2.5dd == 2 && (int)2.5dl == 2 && (_Bool)0.0e10df == 0, "casts");
enum { E = (int)3.9dd };
int bound[(int)2.0df];
_Static_assert(__DEC64_MANT_DIG__ == 16 && __DECIMAL_BID_FORMAT__ == 1, "characteristics");
static _Decimal64 quantum = 1.0dd + 2.00dd;
static _Decimal32 narrowed = 1.0;
static double widened = 0.1dd;
static unsigned saturated = 1e30dd;
"#;
    for standard in [CStandard::C11, CStandard::C23] {
        with_configuration(
            source,
            gcc(standard, ExtensionPolicy::Allow),
            |context, unit| {
                assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context));
                let quantum = unit
                    .bindings
                    .iter()
                    .find(|binding| context.string_cache.at(binding.name.name) == "quantum")
                    .unwrap();
                assert_eq!(
                    unit.types.nodes[quantum.ty.index],
                    TypeKind::Decimal(crate::decimal_float::DecimalFormat::Decimal64)
                );
            },
        );
    }
}

/// A decimal operand beside a standard floating, complex or vector one is
/// a constraint violation (C23 §6.3.1.8p1), as are the integer operators,
/// bit-fields of decimal type and conversions with pointers; assignment
/// converts, as GCC lets it.
#[test]
fn gcc_constraints_on_decimal_operands() {
    let errors = |source: &str| {
        let mut found = Vec::new();
        with_configuration(
            source,
            gcc(CStandard::C23, ExtensionPolicy::Allow),
            |context, _| found = messages(context),
        );
        found
    };
    for (source, kind) in [
        (
            "_Decimal64 d; double x; void f(void) { d + x; }",
            "MixedDecimalOperands(Floating)",
        ),
        (
            "_Decimal64 d; _Complex double z; void f(void) { d * z; }",
            "MixedDecimalOperands(Complex)",
        ),
        (
            "_Decimal32 d; float x; int i; void f(void) { i ? d : x; }",
            "MixedDecimalOperands(Floating)",
        ),
        (
            "_Decimal64 d; double x; void f(void) { d += x; }",
            "MixedDecimalOperands(Floating)",
        ),
        (
            "_Decimal64 d; void f(void) { d % 2; }",
            "InvalidArithmeticOperands",
        ),
        (
            "_Decimal64 d; void f(void) { d << 1; }",
            "InvalidIntegerOperands",
        ),
        ("_Decimal64 d; void f(void) { ~d; }", "InvalidUnaryOperand"),
        ("_Decimal64 d; void f(void) { (void *)d; }", "InvalidCast"),
    ] {
        let found = errors(source);
        assert!(
            found.iter().any(|error| error.contains(kind)),
            "{source}: {found:?}"
        );
    }
    for source in [
        "struct S { _Decimal64 x : 3; };",
        "_Decimal64 d; void f(void) { switch (d) {} }",
        "unsigned _Decimal64 d;",
        "_Complex _Decimal32 d;",
    ] {
        assert!(!errors(source).is_empty(), "{source}");
    }
    let found = errors(
        "_Decimal64 d; double x; _Complex double z; void f(void) { d = x; x = d; z = d; d = 1; }",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// Constants: no decimal suffix on a hexadecimal constant, the suffix's
/// letters in one case, and a value beyond the type's range or one that
/// rounds to zero warns. `-pedantic` reports the types and constants
/// before C23.
#[test]
fn decimal_constants_and_pedantic_reports() {
    for source in [
        "_Decimal64 x = 0x1p3dd;",
        "_Decimal64 x = 1.0Dd;",
        "_Decimal64 x = 1.0ddi;",
    ] {
        with_configuration(
            source,
            gcc(CStandard::C23, ExtensionPolicy::Allow),
            |context, _| assert!(context.pending_error_count() > 0, "{source}"),
        );
    }
    with_configuration(
        "_Decimal64 big = 1e400dd; _Decimal32 tiny = 0.5e-101df;",
        gcc(CStandard::C23, ExtensionPolicy::Allow),
        |context, _| {
            let found = messages(context);
            assert_eq!(found.len(), 2, "{found:?}");
            assert!(
                found
                    .iter()
                    .all(|error| error.contains("FloatConstantOutOfRange")),
                "{found:?}"
            );
        },
    );
    with_configuration(
        "_Decimal32 x = 1.0df;",
        gcc(CStandard::C11, ExtensionPolicy::Warn),
        |context, _| {
            let found = messages(context);
            assert_eq!(found.len(), 2, "the type and the constant: {found:?}");
        },
    );
    with_configuration(
        "_Decimal32 x = 1.0df;",
        gcc(CStandard::C23, ExtensionPolicy::Deny),
        |context, _| assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context)),
    );
}

/// The Clang identity refuses the types as Clang does on x86-64, and the
/// targets without them refuse them by name.
#[test]
fn decimal_types_are_refused_where_absent() {
    with_configuration(
        "_Decimal64 x;",
        CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow)
            .with_compiler_identity(CompilerIdentity::Clang)
            .with_target(Target::LinuxGnu),
        |context, _| assert!(context.pending_error_count() > 0),
    );
    for target in [Target::WindowsGnu, Target::Wasm32Wasi] {
        with_configuration(
            "_Decimal64 x;\n#ifdef __DEC64_MANT_DIG__\n#error characteristics\n#endif",
            gcc(CStandard::C23, ExtensionPolicy::Allow).with_target(target),
            |context, _| {
                let found = messages(context);
                assert_eq!(found.len(), 1, "{target:?}: {found:?}");
                assert!(
                    found[0].contains("UnsupportedDecimal"),
                    "{target:?}: {found:?}"
                );
            },
        );
    }
}

/// GCC's decimal builtins exist where the types do: under the GCC identity
/// on x86-64 Linux, not on Windows and not under Clang's. Their constants
/// fold, so that they initialize static objects, and so do the
/// classifications of a constant, `__builtin_isinf` of a negative infinity
/// to -1 as GCC folds it; `__builtin_isnormal` and `__builtin_fpclassify`,
/// on which GCC 13 fails, fold to their C23 meaning. `<float.h>` spells
/// C23's decimal special values with them.
#[test]
fn decimal_builtins_fold_where_the_types_exist() {
    let source = r#"
#include <float.h>
_Static_assert(__has_builtin(__builtin_infd32) && __has_builtin(__builtin_nansd128)
               && __has_builtin(__builtin_isnand64) && __has_builtin(__builtin_tgmath), "exist");
_Static_assert(__builtin_isinf(__builtin_infd64()) == 1, "isinf");
_Static_assert(__builtin_isinf(-__builtin_infd64()) == -1, "GCC's isinf fold");
_Static_assert(__builtin_isinf_sign(-__builtin_infd128()) == -1, "isinf_sign");
_Static_assert(__builtin_isnan(__builtin_nand32("")) && __builtin_isnan(DEC_NAN), "isnan");
_Static_assert(__builtin_issignaling(__builtin_nansd64("")) && __builtin_issignaling(DEC128_SNAN)
               && !__builtin_issignaling(__builtin_nand64("1")), "issignaling");
_Static_assert(__builtin_isnormal(1E-95df) && !__builtin_isnormal(9E-96df)
               && !__builtin_isnormal(0.0dd) && __builtin_isnormal(1E-383dd), "isnormal");
_Static_assert(__builtin_fpclassify(0, 1, 2, 3, 4, 1E-96df) == 3
               && __builtin_fpclassify(0, 1, 2, 3, 4, -0.0dl) == 4
               && __builtin_fpclassify(0, 1, 2, 3, 4, DEC_INFINITY) == 1
               && __builtin_fpclassify(0, 1, 2, 3, 4, 2.5dd) == 2, "fpclassify");
_Static_assert(__builtin_signbit(-0.0df) && __builtin_signbitd64(-1.0dd)
               && !__builtin_isnand32(1) && __builtin_finited128(1.0dl)
               && !__builtin_isinfd32(1.0df) && !__builtin_isfinite(DEC_INFINITY), "fixed");
_Static_assert(__builtin_constant_p(__builtin_infd32()), "constant");
static _Decimal32 infinity = DEC_INFINITY;
static _Decimal64 nan = DEC64_SNAN;
static _Decimal128 magnitude = __builtin_fabsd128(-1.5dl);
static long expected = __builtin_expect(2.5df != 0, 1);
"#;
    with_configuration(
        source,
        gcc(CStandard::C23, ExtensionPolicy::Allow),
        |context, _| assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context)),
    );
    let absent = "#if __has_builtin(__builtin_infd32) || \
                  __has_builtin(__builtin_fabsd128)\n#error present\n#endif";
    for configuration in [
        gcc(CStandard::C23, ExtensionPolicy::Allow).with_target(Target::WindowsGnu),
        CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow)
            .with_compiler_identity(CompilerIdentity::Clang)
            .with_target(Target::LinuxGnu),
    ] {
        with_configuration(absent, configuration, |context, _| {
            assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context));
        });
    }
}

/// `__builtin_tgmath` calls the function of the type `<tgmath.h>`'s rules
/// select, decimal ones among them, and refuses what GCC refuses in its
/// words.
#[test]
fn tgmath_selects_a_function() {
    let source = r#"
float f(float); double d(double); long double l(long double);
_Decimal32 d32(_Decimal32); _Decimal64 d64(_Decimal64); _Decimal128 d128(_Decimal128);
_Complex double cd(_Complex double);
#define T(x) _Generic((x), float: 1, double: 2, long double: 3, _Decimal32: 4, \
                      _Decimal64: 5, _Decimal128: 6, _Complex double: 7, default: 0)
#define G(x) __builtin_tgmath(f, d, l, cd, d32, d64, d128, x)
_Static_assert(T(G(1.0f)) == 1 && T(G(1)) == 2 && T(G(1.0L)) == 3 && T(G(1.0df)) == 4
               && T(G(1.0dd)) == 5 && T(G(1.0dl)) == 6 && T(G(1.0i)) == 7, "selection");
_Decimal32 n64(_Decimal64); _Decimal32 n128(_Decimal128);
_Static_assert(T(__builtin_tgmath(n64, n128, 1.0df)) == 4, "narrowing");
double r(void) { return __builtin_tgmath(f, d, l, 2); }
_Static_assert(__builtin_tgmath(__builtin_isnand32, __builtin_isnand64, __builtin_isnand128,
                                __builtin_nand128("")) == 1, "a selected builtin folds");
static _Decimal64 magnitude = __builtin_tgmath(__builtin_fabsd32, __builtin_fabsd64,
                                               __builtin_fabsd128, -2.5dd);
_Decimal64 m(_Decimal64 x) {
    return __builtin_tgmath(__builtin_fabsd32, __builtin_fabsd64, __builtin_fabsd128, x);
}
_Decimal32 a(_Decimal32 x) {
    return __builtin_tgmath(&__builtin_fabsd32, (&__builtin_fabsd64), x);
}
static _Decimal32 address = __builtin_tgmath(&__builtin_fabsd32, __builtin_fabsd64, -1.5df);
"#;
    with_configuration(
        source,
        gcc(CStandard::C23, ExtensionPolicy::Allow),
        |context, _| assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context)),
    );
    for (source, text) in [
        (
            "double d(double); void t(void) { __builtin_tgmath(d, 1.0); }",
            "too few arguments to '__builtin_tgmath'",
        ),
        (
            "double d(double); long double l(long double, ...); void t(void) { \
             __builtin_tgmath(d, l, 1.0); }",
            "argument 2 of '__builtin_tgmath' has variable arguments",
        ),
        (
            "double d(double); void t(void) { __builtin_tgmath(d, d, 1.0); }",
            "function arguments of '__builtin_tgmath' all have the same type",
        ),
        (
            "float f(float); double d(double); void t(void) { __builtin_tgmath(f, d, 1.0df); }",
            "decimal floating-point argument 1 to binary-only type-generic function",
        ),
        (
            "double f(double, int); long double g(long double, long double); int h(void) { return \
             __builtin_tgmath(f, g, 1, 2); }",
            "invalid type-generic type for argument 2 of argument 1 of '__builtin_tgmath'",
        ),
        (
            "double f(double); int g(int); void t(void) { __builtin_tgmath(f, g, 1.0); }",
            "invalid type-generic return type for argument 2 of '__builtin_tgmath'",
        ),
        (
            "float f(float); double d(double); void t(long double x) { __builtin_tgmath(f, d, x); \
             }",
            "no matching function for type-generic call",
        ),
    ] {
        with_configuration(
            source,
            gcc(CStandard::C23, ExtensionPolicy::Allow),
            |context, _| {
                let errors = context.take_pending_errors();
                let refused = errors.iter().any(|error| {
                    matches!(
                        error,
                        TranslationError::Semantic(error)
                            if matches!(
                                error.kind,
                                SemanticErrorKind::CompilerRefusal(refusal)
                                    if context.string_cache.at(refusal) == text
                            )
                    )
                });
                assert!(refused, "{source}: {errors:?}");
            },
        );
    }
}

/// `__builtin_fpclassify`'s class codes are `int` arguments that GCC
/// requires to be constants: a folded class is the code converted to
/// `int`, and a code that is no constant is GCC's error for a decimal
/// operand as for a binary one.
#[test]
fn fpclassify_codes_are_constant_ints() {
    let source = r#"
_Static_assert(__builtin_fpclassify(0, 1, 4294967298LL, 3, 4, 2.5dd) == 2
               && __builtin_fpclassify(0, 1, 4294967298LL, 3, 4, 2.5) == 2
               && __builtin_fpclassify(0, 1, 2.9, 3, 4, 2.5df) == 2, "int codes");
static long long folded = __builtin_fpclassify(0, 1, 4294967297LL, 3, 4, 1.0dd);
_Static_assert(__builtin_fpclassify(0, 1, 2.5df, 3, 4, 1.0) == 2
               && __builtin_fpclassify(0, 1, -2.5dd, 3, 4, 1.0) == -2
               && __builtin_fpclassify(0, 1, 1e100, 3, 4, 1.0) == 2147483647
               && __builtin_fpclassify(0, 1, -__builtin_inf(), 3, 4, 1.0) == -2147483647 - 1
               && __builtin_fpclassify(0, 1, __builtin_nan(""), 3, 4, 1.0) == 0
               && __builtin_fpclassify(0, 1, 1e100dd, 3, 4, 1.0) == 2147483647
               && __builtin_fpclassify(0, 1, 1 ? 2 : (1, 3), 3, 4, 1.0) == 2
               && __builtin_fpclassify(0, 1, 0 && (1, 3), 3, 4, 1.0) == 0, "GCC's codes");
"#;
    with_configuration(
        source,
        gcc(CStandard::C23, ExtensionPolicy::Allow),
        |context, _| assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context)),
    );
    for (operand, argument) in [("_Decimal64", 2), ("double", 1)] {
        let codes = if argument == 1 { "k, 1" } else { "0, k" };
        let source = format!(
            "int k; int t({operand} x) {{ return __builtin_fpclassify({codes}, 2, 3, 4, x); }}"
        );
        let text = format!(
            "non-const integer argument {argument} in call to function '__builtin_fpclassify'"
        );
        with_configuration(
            &source,
            gcc(CStandard::C23, ExtensionPolicy::Allow),
            |context, _| {
                let errors = context.take_pending_errors();
                let refused = errors.iter().any(|error| {
                    matches!(
                        error,
                        TranslationError::Semantic(error)
                            if matches!(
                                error.kind,
                                SemanticErrorKind::CompilerRefusal(refusal)
                                    if context.string_cache.at(refusal) == text
                            )
                    )
                });
                assert!(refused, "{source}: {errors:?}");
            },
        );
    }
    // GCC folds a class code as it builds it: a comma, a subscript or an
    // indirection it evaluates is no constant there. bcc folds no address
    // comparison to an integer, so `&k != 0`, which GCC takes, is refused.
    for code in [
        "(1, 2)",
        "\"ab\"[0]",
        "*\"ab\"",
        "(1, 2) + 0",
        "1 ? (1, 2) : 3",
        "&k != 0",
    ] {
        let source = format!(
            "int k; int t(double x) {{ return __builtin_fpclassify(0, 1, {code}, 3, 4, x); }}"
        );
        with_configuration(
            &source,
            gcc(CStandard::C23, ExtensionPolicy::Allow),
            |context, _| {
                let errors = context.take_pending_errors();
                let refused = errors.iter().any(|error| {
                    matches!(
                        error,
                        TranslationError::Semantic(error)
                            if matches!(
                                error.kind,
                                SemanticErrorKind::CompilerRefusal(refusal)
                                    if context.string_cache.at(refusal)
                                        == "non-const integer argument 3 in call to function \
                                            '__builtin_fpclassify'"
                            )
                    )
                });
                assert!(refused, "{source}: {errors:?}");
            },
        );
    }
    // Clang evaluates them.
    with_configuration(
        "int k; int t(double x) { return __builtin_fpclassify(k, 1, 2, 3, 4, x); }",
        CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow)
            .with_compiler_identity(CompilerIdentity::Clang)
            .with_target(Target::LinuxGnu),
        |context, _| assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context)),
    );
}

/// `__builtin_expect` folds a decimal value converted to `long`.
#[test]
fn expect_converts_a_decimal_value() {
    let source = r#"
_Static_assert(__builtin_expect(2.5df, 1) == 2 && __builtin_expect(-7.9dl, 0) == -7, "folded");
static long truncated = __builtin_expect(2.5dd, 1);
"#;
    with_configuration(
        source,
        gcc(CStandard::C23, ExtensionPolicy::Allow),
        |context, _| assert_eq!(context.pending_error_count(), 0, "{:?}", messages(context)),
    );
}

/// An invalid function of `__builtin_tgmath` gets GCC's error alone, not
/// also the one for a builtin named outside a call.
#[test]
fn tgmath_reports_one_error_for_an_invalid_builtin() {
    let source =
        "float t(float x) { return __builtin_tgmath(__builtin_fabsf, __builtin_constant_p, x); }";
    with_configuration(
        source,
        gcc(CStandard::C23, ExtensionPolicy::Allow),
        |context, _| {
            let errors = context.take_pending_errors();
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert!(
                matches!(
                    &errors[0],
                    TranslationError::Semantic(error)
                        if matches!(
                            error.kind,
                            SemanticErrorKind::CompilerRefusal(refusal)
                                if context.string_cache.at(refusal)
                                    == "argument 2 of '__builtin_tgmath' is unprototyped"
                        )
                ),
                "{errors:?}"
            );
        },
    );
}
