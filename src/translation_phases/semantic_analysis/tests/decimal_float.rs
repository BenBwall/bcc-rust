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
