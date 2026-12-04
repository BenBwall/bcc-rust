//! The NaN an invalid floating operation folds to ([`NanSource`]): the
//! positive quiet NaN GCC's and Clang's arithmetic give in the initializer
//! of an object with static storage duration, which both compute at
//! translation time, and the x86-64 default NaN, sign bit set, in a function
//! body, where bcc computes every invalid operation as the hardware does.
//! C99: §6.7.8 paragraph 4, p. 125; PDF p. 137; §F.7.4 paragraph 1,
//! p. 449; PDF p. 461; §F.7.5 paragraph 1, p. 450; PDF p. 462.
//!
//! [`NanSource`]: super::super::constants::NanSource

use super::*;
use crate::{
    configuration::{
        CStandard,
        CompilerConfiguration,
        CompilerIdentity,
        ExtensionPolicy,
        RelaxedFloatingPoint,
    },
    ir::Type,
};

const POSITIVE: u128 = 0x7FF8_0000_0000_0000;
const NEGATIVE: u128 = 0xFFF8_0000_0000_0000;

/// The identities and options the NaN depends on.
#[derive(Clone, Copy, Debug)]
enum Rules {
    Clang,
    /// Clang's `-ftrapping-math`: strict exception behavior.
    ClangTrappingMath,
    Gcc,
    GccNoTrappingMath,
    /// GCC's `-fno-trapping-math -fcx-limited-range`.
    GccLimitedComplex,
}

impl Rules {
    fn configuration(self) -> CompilerConfiguration {
        let identity = match self {
            | Self::Clang | Self::ClangTrappingMath => CompilerIdentity::Clang,
            | Self::Gcc | Self::GccNoTrappingMath | Self::GccLimitedComplex =>
                CompilerIdentity::Gcc,
        };
        let configuration = CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow)
            .with_gnu_extensions(true)
            .with_compiler_identity(identity);
        match self {
            | Self::Clang | Self::Gcc => configuration,
            | Self::ClangTrappingMath => configuration
                .with_relaxed_floating_point(RelaxedFloatingPoint::NoTrappingMath, false),
            | Self::GccNoTrappingMath => configuration
                .with_relaxed_floating_point(RelaxedFloatingPoint::NoTrappingMath, true),
            | Self::GccLimitedComplex => configuration
                .with_relaxed_floating_point(RelaxedFloatingPoint::NoTrappingMath, true)
                .with_relaxed_floating_point(RelaxedFloatingPoint::CxLimitedRange, true),
        }
    }
}

const ALL_RULES: [Rules; 5] = [
    Rules::Clang,
    Rules::ClangTrappingMath,
    Rules::Gcc,
    Rules::GccNoTrappingMath,
    Rules::GccLimitedComplex,
];

/// The `double` bits of the real part of every folded `operator`
/// expression in `source`, in order of analysis.
fn folded(source: &str, rules: Rules, operator: BinaryOperator) -> Vec<u128> {
    folded_in(source, rules.configuration(), operator)
}

/// [`folded`] under `configuration`.
fn folded_in(
    source: &str,
    configuration: CompilerConfiguration,
    operator: BinaryOperator,
) -> Vec<u128> {
    let mut bits = Vec::new();
    with_configuration(source, configuration, |context, unit| {
        assert_eq!(context.pending_error_count(), 0, "{source}");
        bits.extend(
            unit.expressions
                .iter()
                .filter(|info| {
                    matches!(info.expression.kind, ExpressionType::Binary { operator: o, .. } if o == operator)
                })
                .map(|info| {
                    let value = info.floating().expect("a folded value");
                    crate::float_parsing::bits::constant_bits(&value.real, Type::F64).unwrap()
                }),
        );
    });
    bits
}

/// A static initializer folds as the compiler's arithmetic does, positive,
/// under every option: at file scope, for a block-scope static or
/// thread-local object, and in an aggregate or a file-scope compound
/// literal.
#[test]
fn a_static_initializer_folds_the_positive_nan() {
    for rules in ALL_RULES {
        for source in [
            "double d = 0.0 / 0.0;",
            "static double d = (1.0 / 0.0 - 1.0 / 0.0) / 1.0;",
            "void f(void) { static double d = 0.0 / 0.0; (void)d; }",
            "void f(void) { static _Thread_local double d = 0.0 / 0.0; (void)d; }",
            "_Thread_local double d = 0.0 / 0.0;",
            "struct S { double d; } s = { 0.0 / 0.0 };",
            "double *p = &(double){ 0.0 / 0.0 };",
            "_Complex double z = (0.0 + 0.0i) / (0.0 + 0.0i);",
        ] {
            let bits = folded(source, rules, BinaryOperator::Division);
            assert_eq!(bits.last(), Some(&POSITIVE), "{rules:?}: {source}");
        }
    }
}

/// In a function body every invalid operation keeps the hardware's
/// negative default NaN, as if computed at run time, under every option:
/// GCC and Clang fold some of these too, but a NaN folded there would take
/// the wrong sign wherever it later meets one computed at run time.
#[test]
fn a_function_keeps_the_hardware_nan() {
    for rules in ALL_RULES {
        for source in [
            "void f(void) { double d = 0.0 / 0.0; (void)d; }",
            "double f(void) { return 0.0 / 0.0; }",
            "void g(double); void f(void) { g(0.0 / 0.0); }",
            "void f(void) { double a[2] = { 0.0 / 0.0, 1.0 }; (void)a; }",
            "double f(void) { return (double){ 0.0 / 0.0 }; }",
            "void f(void) { _Complex double z = (0.0 + 0.0i) / (0.0 + 0.0i); (void)z; }",
            "void f(void) { static double s = 1.0; double d = 0.0 / 0.0; (void)s; (void)d; }",
        ] {
            assert_eq!(
                folded(source, rules, BinaryOperator::Division),
                [NEGATIVE],
                "{rules:?}: {source}"
            );
        }
        // A complex product folds each part the same way.
        let product = "(__builtin_inf() + 0.0i) * (0.0 + 1.0i)";
        assert_eq!(
            folded(
                &format!("_Complex double z = {product};"),
                rules,
                BinaryOperator::Multiplication
            )
            .last(),
            Some(&POSITIVE),
            "{rules:?}"
        );
        assert_eq!(
            folded(
                &format!("void f(void) {{ _Complex double z = {product}; (void)z; }}"),
                rules,
                BinaryOperator::Multiplication
            )
            .last(),
            Some(&NEGATIVE),
            "{rules:?}"
        );
    }
}

/// An expression a context requires to be constant is folded during
/// translation in every scope, so it folds the positive NaN in a function
/// as at file scope, and one such expression has one value everywhere, as
/// under GCC and Clang: an enumerator, case label, array designator, static
/// assertion, bit-field or `_BitInt` width, alignment, `__builtin_choose_expr`
/// condition, and an array bound, in a type name or a parameter's type too,
/// even one whose array turns out variable length.
#[test]
fn a_constant_context_folds_the_positive_nan_in_every_scope() {
    const SIGN: &str = "(int)__builtin_signbit(0.0 / 0.0)";
    const NAN: &str = "0.0 / 0.0";
    for rules in ALL_RULES {
        for source in [
            format!("enum {{ e = {SIGN} }};"),
            format!("void f(void) {{ enum {{ e = {SIGN} }}; }}"),
            format!("int f(int x) {{ switch (x) {{ case {SIGN}: return 1; }} return 0; }}"),
            format!("void f(void) {{ _Static_assert(!{SIGN}, \"positive\"); }}"),
            format!("void f(void) {{ struct {{ int b : 1 + {SIGN}; }} s; (void)s; }}"),
            format!("void f(void) {{ _Alignas(16 >> {SIGN}) char c; (void)c; }}"),
            format!("void f(void) {{ char a[1 + {SIGN}]; (void)a; }}"),
            format!(
                "int f(void) {{ return _Generic((char (*)[1 + {SIGN}])0, char (*)[1]: 0, default: \
                 1); }}"
            ),
            format!("void f(int n, char (*p)[n + {SIGN}]);"),
            format!("void f(int n, char (*p)[n + {SIGN}]) {{ (void)p; }}"),
            format!("void f(int n, void (*g)(char (*)[n + {SIGN}]));"),
            format!("void f(int n) {{ char a[n + {SIGN}]; (void)a; }}"),
            format!("void f(void) {{ int a[2] = {{ [{SIGN}] = 7 }}; (void)a; }}"),
            format!("void f(void) {{ unsigned _BitInt(2 + {SIGN}) b = 0; (void)b; }}"),
            format!("int f(void) {{ return __builtin_choose_expr({SIGN}, 11, 22); }}"),
            // A constant context nested in what runs at run time still folds.
            format!("int f(void) {{ return ({{ _Static_assert(!{SIGN}, \"positive\"); 0; }}); }}"),
            format!("int f(int x) {{ return (int[2]){{ [{SIGN}] = x }}[0]; }}"),
            // A builtin's arguments fold, however the call names it.
            format!(
                "int f(void) {{ char a[1 + !!_Generic(0, int: __builtin_signbit)({NAN})]; return \
                 sizeof a; }}"
            ),
        ] {
            assert_eq!(
                folded(&source, rules, BinaryOperator::Division),
                [POSITIVE],
                "{rules:?}: {source}"
            );
        }
        let same_value = format!(
            "enum {{ file_n = {SIGN} }};
             int f(void) {{
                 enum {{ block_n = {SIGN} }};
                 typedef char same_value[file_n == block_n ? 1 : -1];
                 return sizeof(same_value);
             }}"
        );
        assert_eq!(
            folded(&same_value, rules, BinaryOperator::Division),
            [POSITIVE, POSITIVE],
            "{rules:?}"
        );
    }
}

/// An operand of what stores or calls at run time keeps the hardware's NaN in
/// a function even in an array bound, which it makes variable length, as
/// GCC and Clang compute it under trapping math.
#[test]
fn a_bound_storing_at_run_time_keeps_the_hardware_nan() {
    for rules in ALL_RULES {
        for source in [
            "double out; int f(int n) { char a[(out = 0.0 / 0.0, n)]; return sizeof a; }",
            "void g(double); int f(int n) { char a[(g(0.0 / 0.0), n)]; return sizeof a; }",
            // A call through a pointer runs, whatever the pointer's name.
            "void g(double); int f(int n) { void (*__builtin_callback)(double) = g; char \
             a[(__builtin_callback(0.0 / 0.0), n)]; return sizeof a; }",
        ] {
            assert_eq!(
                folded(source, rules, BinaryOperator::Division),
                [NEGATIVE],
                "{rules:?}: {source}"
            );
        }
    }
}

/// A complex sum folds each part from that part of its operands: a NaN in
/// the real part keeps its sign without turning the imaginary part's new
/// NaN into the hardware's, as under GCC and Clang.
#[test]
fn a_complex_sum_folds_each_part_apart() {
    let source = "_Complex double z = __builtin_complex(-__builtin_nan(\"\"), __builtin_inf()) + \
                  __builtin_complex(1.0, -__builtin_inf());";
    for rules in ALL_RULES {
        let mut parts = Vec::new();
        with_configuration(source, rules.configuration(), |context, unit| {
            assert_eq!(context.pending_error_count(), 0, "{source}");
            parts.extend(
                unit.expressions
                    .iter()
                    .filter(|info| {
                        matches!(
                            info.expression.kind,
                            ExpressionType::Binary {
                                operator: BinaryOperator::Addition,
                                ..
                            }
                        )
                    })
                    .map(|info| {
                        let value = info.floating().expect("a folded value");
                        [value.real, value.imag].map(|part| {
                            crate::float_parsing::bits::constant_bits(&part, Type::F64).unwrap()
                        })
                    }),
            );
        });
        assert_eq!(parts, [[NEGATIVE, POSITIVE]], "{rules:?}");
    }
}

/// A NaN operand passes through with its sign, as GCC's `const_binop` and
/// LLVM's `APFloat` return it, and a negation flips the folded NaN.
#[test]
fn a_nan_operand_keeps_its_sign() {
    for rules in [Rules::Clang, Rules::Gcc] {
        assert_eq!(
            folded(
                "double a = -(0.0 / 0.0) + 1.0, b = (0.0 / 0.0) + 1.0, c = -(0.0 / 0.0) + (0.0 / \
                 0.0);",
                rules,
                BinaryOperator::Addition
            ),
            [NEGATIVE, POSITIVE, NEGATIVE],
            "{rules:?}"
        );
        assert_eq!(
            folded(
                "double a = 1.0 - (0.0 / 0.0), b = 1.0 - -(0.0 / 0.0);",
                rules,
                BinaryOperator::Subtraction
            ),
            [POSITIVE, NEGATIVE],
            "{rules:?}"
        );
        // Of two NaN operands the first passes through, at every precision,
        // where x87 would keep the one with the greater significand.
        assert_eq!(
            folded(
                "float a = -__builtin_nanf(\"\") + (0.0f / 0.0f); long double b = \
                 -__builtin_nanl(\"\") + (0.0L / 0.0L), c = (0.0L / 0.0L) + -__builtin_nanl(\"\");",
                rules,
                BinaryOperator::Addition
            ),
            [NEGATIVE, NEGATIVE, POSITIVE],
            "{rules:?}"
        );
    }
}

/// `float` and `long double` fold their own positive NaNs.
#[test]
fn every_standard_format_folds_the_positive_nan() {
    let source = "float f = 0.0f / 0.0f; long double l = 0.0L / 0.0L;";
    with_configuration(
        source,
        CompilerConfiguration::new(CStandard::C17, ExtensionPolicy::Allow),
        |context, unit| {
            assert_eq!(context.pending_error_count(), 0);
            let bits: Vec<_> = unit
                .expressions
                .iter()
                .filter(|info| {
                    matches!(
                        info.expression.kind,
                        ExpressionType::Binary {
                            operator: BinaryOperator::Division,
                            ..
                        }
                    )
                })
                .map(|info| info.floating().unwrap().real.x87_parts().unwrap())
                .collect();
            assert_eq!(
                bits,
                [(false, 0x7FFF, 0xC000_0000_0000_0000); 2],
                "the carrier's sign, exponent and significand"
            );
        },
    );
}

/// Binary128 folds the same way: positive in a static initializer, and
/// libgcc's negative default NaN in a function.
#[test]
fn binary128_folds_the_positive_nan_only_in_a_static_initializer() {
    for (source, negative) in [
        ("__float128 q = 0.0Q / 0.0Q;", false),
        (
            "void f(void) { static __float128 q = 0.0Q / 0.0Q; (void)q; }",
            false,
        ),
        (
            "void f(void) { __float128 q = 0.0Q / 0.0Q; (void)q; }",
            true,
        ),
        ("__float128 f(void) { return 0.0Q / 0.0Q; }", true),
    ] {
        for rules in ALL_RULES {
            with_configuration(source, rules.configuration(), |context, unit| {
                assert_eq!(context.pending_error_count(), 0, "{source}");
                let value = unit
                    .expressions
                    .iter()
                    .find(|info| {
                        matches!(
                            info.expression.kind,
                            ExpressionType::Binary {
                                operator: BinaryOperator::Division,
                                ..
                            }
                        )
                    })
                    .expect("a division")
                    .binary128()
                    .expect("a folded binary128 value");
                assert!(value.real.is_nan(), "{source}");
                assert_eq!(value.real.is_negative(), negative, "{rules:?}: {source}");
            });
        }
    }
}

/// The `long double` bits of the real and imaginary parts of the last
/// folded `operator` expression in `source`.
fn last_complex(source: &str, rules: Rules, operator: BinaryOperator) -> [u128; 2] {
    let mut parts = None;
    with_configuration(source, rules.configuration(), |context, unit| {
        assert_eq!(context.pending_error_count(), 0, "{source}");
        let value = unit
            .expressions
            .iter()
            .rfind(|info| {
                matches!(info.expression.kind, ExpressionType::Binary { operator: o, .. } if o == operator)
            })
            .and_then(ExpressionInfo::floating)
            .expect("a folded value");
        parts = Some(
            [value.real, value.imag]
                .map(|part| crate::float_parsing::bits::constant_bits(&part, Type::F80).unwrap()),
        );
    });
    parts.expect("analyzed")
}

/// Of two NaN operands a translation-time fold keeps the first, as GCC and
/// Clang do: in each part of a complex sum, in a product of a real and a
/// complex value, whose operands keep their order, and in binary128.
#[test]
fn a_translation_time_fold_keeps_the_first_of_two_nans() {
    const X87_SIGN: u128 = 1 << 79;
    for rules in ALL_RULES {
        let [real, imag] = last_complex(
            "_Complex long double s = __builtin_complex(-__builtin_nanl(\"\"), \
             -__builtin_nanl(\"\")) + __builtin_complex(0.0L / 0.0L, 0.0L / 0.0L);",
            rules,
            BinaryOperator::Addition,
        );
        assert!(real & X87_SIGN != 0 && imag & X87_SIGN != 0, "{rules:?}");
        let [real, imag] = last_complex(
            "_Complex long double m = __builtin_nanl(\"0x33\") * __builtin_complex(0.0L, \
             -__builtin_nanl(\"\"));",
            rules,
            BinaryOperator::Multiplication,
        );
        assert_eq!(real, imag, "{rules:?}");
        assert_eq!(real & X87_SIGN, 0, "{rules:?}");
        // In a function the hardware's order stays: the complex part first.
        let [_, imag] = last_complex(
            "_Complex double f(void) { return __builtin_nan(\"0x33\") * __builtin_complex(0.0, \
             0.0 / 0.0); }",
            rules,
            BinaryOperator::Multiplication,
        );
        assert_eq!(imag, 0xFFFF_C000_0000_0000_0000, "{rules:?}");
        for operator in [BinaryOperator::Subtraction, BinaryOperator::Division] {
            let symbol = if operator == BinaryOperator::Subtraction {
                '-'
            } else {
                '/'
            };
            let source = format!("__float128 q = -__builtin_nanf128(\"\") {symbol} (0.0Q / 0.0Q);");
            with_configuration(&source, rules.configuration(), |context, unit| {
                assert_eq!(context.pending_error_count(), 0, "{source}");
                let value = unit
                    .expressions
                    .iter()
                    .rfind(|info| {
                        matches!(info.expression.kind, ExpressionType::Binary { operator: o, .. } if o == operator)
                    })
                    .and_then(ExpressionInfo::binary128)
                    .expect("a folded binary128 value");
                assert!(
                    value.real.is_nan() && value.real.is_negative(),
                    "{rules:?}: {source}"
                );
            });
        }
    }
}

/// The tcc and msvc identities accept GCC's `-fno-trapping-math` and
/// `-fcx-limited-range` but fold no NaN for them: TCC 0.9.27 computes every
/// invalid operation at run time and rejects one in a static initializer,
/// and there is no `cl` to compare with, so every NaN has the hardware's
/// sign, in a function and in a static initializer alike.
#[test]
fn tcc_and_msvc_keep_every_nan_at_run_time() {
    for identity in [CompilerIdentity::Tcc, CompilerIdentity::Msvc] {
        for rules in [
            Rules::Gcc,
            Rules::GccNoTrappingMath,
            Rules::GccLimitedComplex,
        ] {
            let configuration = rules.configuration().with_compiler_identity(identity);
            for source in [
                "double f(void) { return 0.0 / 0.0; }",
                "void g(double); void f(void) { g(0.0 / 0.0); }",
                "void f(void) { double d = 0.0 / 0.0; (void)d; }",
                "void f(void) { static double d = 0.0 / 0.0; (void)d; }",
                "double d = 0.0 / 0.0;",
                "void f(void) { _Complex double z = (0.0 + 0.0i) / (0.0 + 0.0i); (void)z; }",
            ] {
                assert_eq!(
                    folded_in(source, configuration, BinaryOperator::Division),
                    [NEGATIVE],
                    "{identity:?} {rules:?}: {source}"
                );
            }
        }
    }
}
