//! Run-time classification of decimal values read from their BID fields
//! with integer operations: every class `__builtin_fpclassify` and
//! `__builtin_isnormal` give agrees with the software [`Decimal`] module
//! over the boundary encodings of each format (each cohort, both
//! coefficient forms, non-canonical coefficients and payloads, the
//! special values) and a deterministic random sweep, and the lowering
//! calls no libgcc routine, whose comparisons would raise the invalid
//! exception for a signaling NaN (C23 §F.3 paragraph 6, p. 515; PDF
//! p. 528).

use std::fmt::Write as _;

use super::*;
use crate::{
    configuration::{
        CStandard,
        ExtensionPolicy,
    },
    decimal_float::{
        Class,
        Decimal,
        DecimalFormat,
    },
};

const FORMATS: [DecimalFormat; 3] = [
    DecimalFormat::Decimal32,
    DecimalFormat::Decimal64,
    DecimalFormat::Decimal128,
];

#[test]
fn decimal_classification_reads_the_encoding_as_the_software_module() {
    for format in FORMATS {
        let encodings = encodings(format);
        let source = program(format, &encodings);
        for optimize in [false, true] {
            with_configured_module(
                &source,
                Target::LinuxGnu,
                optimize,
                Profile::PreAbi,
                CompilerConfiguration::new(CStandard::C23, ExtensionPolicy::Allow)
                    .with_compiler_identity(CompilerIdentity::Gcc)
                    .with_target(Target::LinuxGnu),
                |module, target| {
                    let Some(crate::ir::Symbol::Function(classify)) = module.symbol("classify")
                    else {
                        panic!("classify is not defined");
                    };
                    let text = module.display_function(classify).to_string();
                    assert!(!text.contains("call"), "{format:?} calls:\n{text}");
                    let (status, output) = interpret(module, target);
                    assert_eq!(status, 0);
                    for (index, (&bits, got)) in encodings.iter().zip(output.lines()).enumerate() {
                        assert_eq!(
                            got,
                            expected(Decimal { bits, format }),
                            "{format:?} #{index} {bits:#x} (optimized: {optimize})"
                        );
                    }
                    assert_eq!(output.lines().count(), encodings.len());
                },
            );
        }
    }
}

/// `fpclassify`'s class (0 NaN, 1 infinite, 2 normal, 3 subnormal, 4 zero)
/// and `isnormal` of `value`, as the program prints them.
fn expected(value: Decimal) -> String {
    let class = match value.class() {
        | Class::Nan { .. } => 0,
        | Class::Infinite => 1,
        | _ if value.is_zero() => 4,
        | _ if value.is_normal() => 2,
        | _ => 3,
    };
    format!("{class}{}", u8::from(class == 2))
}

/// A program that prints, for each of `encodings` in `format`, the line
/// [`expected`] gives, from the classification in `classify`.
fn program(format: DecimalFormat, encodings: &[u128]) -> String {
    let (ty, words) = match format {
        | DecimalFormat::Decimal32 => ("_Decimal32", 1),
        | DecimalFormat::Decimal64 => ("_Decimal64", 1),
        | DecimalFormat::Decimal128 => ("_Decimal128", 2),
    };
    let word = if format == DecimalFormat::Decimal32 {
        "unsigned int"
    } else {
        "unsigned long long"
    };
    let mut table = String::new();
    for &bits in encodings {
        for index in 0..words {
            let half = u64::try_from(bits >> (64 * index) & u128::from(u64::MAX)).unwrap();
            _ = write!(table, "{half:#x}u,");
        }
        table.push('\n');
    }
    format!(
        "int putchar(int);
typedef union {{ {word} w[{words}]; {ty} d; }} U;
static const {word} table[] = {{
{table}}};
int classify({ty} x) {{
  return __builtin_fpclassify(0, 1, 2, 3, 4, x) * 2 + !!__builtin_isnormal(x);
}}
int main(void) {{
  for (unsigned i = 0; i < sizeof table / sizeof table[0]; i += {words}) {{
    U u;
    for (unsigned j = 0; j < {words}; j++) u.w[j] = table[i + j];
    int c = classify(u.d);
    putchar('0' + c / 2);
    putchar('0' + c % 2);
    putchar('\\n');
  }}
  return 0;
}}
"
    )
}

/// The encodings of `format` to classify: every biased exponent near the
/// least normal one and at the ends, with the coefficients at each power
/// of ten and at the edges of both coefficient forms, in both signs; the
/// special values with canonical and non-canonical payloads; and random
/// encodings.
fn encodings(format: DecimalFormat) -> Vec<u128> {
    let width = format.bits();
    let precision = format.precision();
    let exponent_bits = match format {
        | DecimalFormat::Decimal32 => 8,
        | DecimalFormat::Decimal64 => 10,
        | DecimalFormat::Decimal128 => 14,
    };
    let coefficient_bits = width - 1 - exponent_bits;
    let greatest_exponent = (3_u128 << (exponent_bits - 2)) - 1;
    let sign = 1_u128 << (width - 1);
    let mut coefficients = vec![0, 1, 2, 9];
    for digits in 1..=precision {
        let power = 10_u128.pow(digits);
        coefficients.extend([power - 1, power, power + 1]);
    }
    coefficients.extend([(1 << coefficient_bits) - 1, 1 << coefficient_bits]);
    // The large form's implied `100` and every low bit set.
    let large = (1_u128 << coefficient_bits) | ((1 << (coefficient_bits - 2)) - 1);
    coefficients.push(large);
    let mut exponents: Vec<u128> = (0..u128::from(precision) + 3).collect();
    exponents.extend([greatest_exponent - 1, greatest_exponent, 200, 300]);
    exponents.retain(|&exponent| exponent <= greatest_exponent);
    let mut encodings = Vec::new();
    for &exponent in &exponents {
        for &coefficient in &coefficients {
            let bits = if coefficient >> coefficient_bits == 0 {
                exponent << coefficient_bits | coefficient
            } else if coefficient >> (coefficient_bits - 2) == 0b100 {
                0b11 << (width - 3)
                    | exponent << (coefficient_bits - 2)
                    | coefficient & ((1 << (coefficient_bits - 2)) - 1)
            } else {
                continue;
            };
            encodings.extend([bits, bits | sign]);
        }
    }
    // Infinities and NaNs, with stray low bits and payloads.
    let payload_limit = 10_u128.pow(precision - 1);
    for (pattern, payload) in [
        (0b11110, 0),
        (0b11110, 1),
        (0b11111, 0),
        (0b11111, payload_limit - 1),
        (0b11111, payload_limit),
        (0b11_1111, 0),
        (0b11_1111, 5),
    ] {
        let shift = if pattern > 0b1_1111 { 7 } else { 6 };
        let bits = pattern << (width - shift) | payload;
        encodings.extend([bits, bits | sign]);
    }
    // A deterministic xorshift sweep: raw encodings, and finite ones with
    // an exponent near the least normal one.
    let mask = if width == 128 {
        u128::MAX
    } else {
        (1 << width) - 1
    };
    let mut state = 0x2545_F491_4F6C_DD1D_u64 ^ u64::from(width);
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..1500 {
        let raw = (u128::from(next()) << 64 | u128::from(next())) & mask;
        encodings.push(raw);
        let exponent = u128::from(next()) % (u128::from(precision) + 2);
        let coefficient = (u128::from(next()) << 64 | u128::from(next()))
            % (1 << coefficient_bits)
            % 10_u128.pow(u32::try_from(next() % u64::from(precision)).unwrap() + 1);
        encodings.push(exponent << coefficient_bits | coefficient | (raw & sign));
    }
    encodings
}
