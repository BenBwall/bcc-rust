//! The decimal routines against libgcc's. Fixed vectors pin constants as
//! GCC 13 encodes them and a sample of libgcc's results, on every host;
//! where an x86-64 Linux host has GCC 13 with decimal support,
//! [`every_routine_matches_libgcc_bit_for_bit`] compiles
//! `libgcc_harness.c` and compares every directed case and a random sweep.

use std::{
    cmp::Ordering,
    process::Command,
};

use super::{
    BinaryFormat,
    Cohort,
    Decimal,
    DecimalFormat,
    Environment,
    Flags,
    Rounding,
    parse,
};
use crate::test_support::{
    TempDir,
    native::run_native,
};

const D32: DecimalFormat = DecimalFormat::Decimal32;
const D64: DecimalFormat = DecimalFormat::Decimal64;
const D128: DecimalFormat = DecimalFormat::Decimal128;

/// Constants and the encodings GCC 13 gives them on x86-64: the coefficient
/// as written (`1.0` and `1.00` differ), rounding to nearest even past the
/// precision, a value beyond the greatest finite one as an infinity, and
/// subnormals and zeros at the least exponent.
const LITERALS: [(&str, DecimalFormat, u128); 34] = [
    ("1.0", D64, 0x31A0_0000_0000_000A),
    ("1.00", D64, 0x3180_0000_0000_0064),
    ("0.", D64, 0x31C0_0000_0000_0000),
    ("0e300", D64, 0x5740_0000_0000_0000),
    ("0e-500", D64, 0x0000_0000_0000_0000),
    ("123.456e7", D64, 0x3240_0000_0001_E240),
    ("1.2345678901234567", D64, 0x2FE4_62D5_3C8A_BAC1),
    ("1.2345678901234565", D64, 0x2FE4_62D5_3C8A_BAC0),
    ("1.2345678901234575", D64, 0x2FE4_62D5_3C8A_BAC2),
    ("9.999999999999999E384", D64, 0x77FB_86F2_6FC0_FFFF),
    ("9.9999999999999995E384", D64, 0x7800_0000_0000_0000),
    ("1E-398", D64, 0x0000_0000_0000_0001),
    ("0.5E-398", D64, 0x0000_0000_0000_0000),
    ("1.5E-398", D64, 0x0000_0000_0000_0002),
    ("1E-383", D64, 0x01E0_0000_0000_0001),
    ("12345678901234567890.", D64, 0x3244_62D5_3C8A_BAC1),
    (
        ".000000000000000000000000000000000000000000000001",
        D64,
        0x2BC0_0000_0000_0001,
    ),
    ("1e369", D64, 0x5FE0_0000_0000_0001),
    ("1e384", D64, 0x5FE3_8D7E_A4C6_8000),
    ("100e383", D64, 0x7800_0000_0000_0000),
    ("1.0", D32, 0x3200_000A),
    ("9.999999E96", D32, 0x77F8_967F),
    ("1E-101", D32, 0x0000_0001),
    ("1.5", D32, 0x3200_000F),
    ("1234567.5", D32, 0x3292_D688),
    ("1234568.5", D32, 0x3292_D688),
    ("0.1", D32, 0x3200_0001),
    ("7e90", D32, 0x5F80_0007),
    ("1.0", D128, 0x303E_0000_0000_0000_0000_0000_0000_000A),
    ("0.1", D128, 0x303E_0000_0000_0000_0000_0000_0000_0001),
    (
        "1.234567890123456789012345678901234567",
        D128,
        0x2FFE_3CDE_6FFF_9732_DE82_5CD0_7E96_AFF3,
    ),
    ("1E-6176", D128, 0x0000_0000_0000_0000_0000_0000_0000_0001),
    (
        "9.999999999999999999999999999999999E6144",
        D128,
        0x5FFF_ED09_BEAD_87C0_378D_8E63_FFFF_FFFF,
    ),
    ("0.00", D128, 0x303C_0000_0000_0000_0000_0000_0000_0000),
];

#[test]
fn constants_keep_their_digits_as_gcc_encodes_them() {
    for (text, format, bits) in LITERALS {
        let parsed = parse(text, format).unwrap_or_else(|| panic!("{text}"));
        assert_eq!(parsed.value.bits, bits, "{text} as {format:?}");
    }
    for text in ["", ".", "1e", "1e+", "1.2.3", "0x1p3", "1f"] {
        assert!(parse(text, D64).is_none(), "{text}");
    }
    // A nonzero spelling that rounds to zero has underflowed.
    let tiny = parse("0.5E-398", D64).unwrap();
    assert!(tiny.nonzero && tiny.value.is_zero());
}

/// A sample of libgcc's results from the directed run
/// (`libgcc_harness directed`, GCC 13.3): operands and `__bid_add`,
/// `__bid_sub`, `__bid_mul` and `__bid_div` of each format. They cover the
/// preferred exponent of an exact result (`1.0 + 2.00`, `1.0 * 2.00`), a
/// zero sum's sign, ties to even, overflow to infinity, subnormal results,
/// NaN propagation with its payload and an invalid operation's NaN.
#[test]
fn arithmetic_keeps_libgcc_cohorts_and_specials() {
    let d64 = |bits| Decimal::from_bits(bits, D64);
    let one_point_zero = d64(0x31A0_0000_0000_000A);
    let two_point_zero_zero = d64(0x3180_0000_0000_00C8);
    assert_eq!(
        one_point_zero.add(two_point_zero_zero).bits,
        0x3180_0000_0000_012C
    );
    assert_eq!(
        one_point_zero.mul(two_point_zero_zero).bits,
        0x3160_0000_0000_07D0
    );
    // 1.0 - 1.00 is +0E-2; -1.0 + 1.00 too.
    assert_eq!(
        one_point_zero.sub(d64(0x3180_0000_0000_0064)).bits,
        0x3180_0000_0000_0000
    );
    assert_eq!(
        one_point_zero.negate().add(d64(0x3180_0000_0000_0064)).bits,
        0x3180_0000_0000_0000
    );
    // -0 + -0 is -0; 0 + -0 is +0.
    let (zero, negative_zero) = (Decimal::zero(D64, false), Decimal::zero(D64, true));
    assert_eq!(negative_zero.add(negative_zero).bits, negative_zero.bits);
    assert_eq!(zero.add(negative_zero).bits, zero.bits);
    // 1.0 / 3 rounds to 16 digits; 1 / 4 is exact at the preferred exponent.
    let three = d64(0x31C0_0000_0000_0003);
    assert_eq!(one_point_zero.div(three).bits, 0x2FCB_D7A6_2540_5555);
    assert_eq!(
        d64(0x31C0_0000_0000_0001)
            .div(d64(0x31C0_0000_0000_0004))
            .bits,
        0x3180_0000_0000_0019
    );
    // Invalid operations give the positive quiet NaN; a NaN operand keeps its
    // sign and payload, quieted, and `-` does not change a NaN's sign.
    let infinity = Decimal::infinity(D64, false);
    assert_eq!(infinity.sub(infinity).bits, 0x7C00_0000_0000_0000);
    assert_eq!(zero.mul(infinity).bits, 0x7C00_0000_0000_0000);
    assert_eq!(zero.div(zero).bits, 0x7C00_0000_0000_0000);
    let signaling = Decimal::nan(D64, true, true, 7);
    assert_eq!(signaling.add(one_point_zero).bits, 0xFC00_0000_0000_0007);
    let quiet = d64(0x7C00_0000_0000_007B);
    assert_eq!(one_point_zero.sub(quiet).bits, 0x7C00_0000_0000_007B);
    // Division by zero is an infinity of the quotient's sign.
    assert_eq!(three.div(negative_zero).bits, 0xF800_0000_0000_0000);
    // The greatest finite value plus one ulp of it overflows.
    let greatest = d64(0x77FB_86F2_6FC0_FFFF);
    assert!(greatest.add(greatest).is_infinite());
}

#[test]
fn comparisons_ignore_cohorts_and_order_nans_out() {
    let d64 = |bits| Decimal::from_bits(bits, D64);
    let (one_point_zero, one_point_zero_zero) =
        (d64(0x31A0_0000_0000_000A), d64(0x3180_0000_0000_0064));
    assert_eq!(
        one_point_zero.compare(one_point_zero_zero),
        Some(Ordering::Equal)
    );
    assert_eq!(
        Decimal::zero(D64, true).compare(d64(0x5740_0000_0000_0000)),
        Some(Ordering::Equal)
    );
    let nan = Decimal::default_nan(D64);
    assert_eq!(nan.compare(nan), None);
    assert_eq!(
        nan.libgcc_compare_in("ne", nan, &mut Environment::default()),
        1
    );
    assert_eq!(
        nan.libgcc_compare_in("eq", nan, &mut Environment::default()),
        1
    );
    assert_eq!(
        one_point_zero.libgcc_compare_in(
            "lt",
            d64(0x31C0_0000_0000_0002),
            &mut Environment::default()
        ),
        -1
    );
    assert_eq!(
        one_point_zero.libgcc_compare_in(
            "ge",
            d64(0x31C0_0000_0000_0002),
            &mut Environment::default()
        ),
        -1
    );
}

#[test]
fn conversions_round_once() {
    // GCC folds `(_Decimal64)1.0` to 10E-1 and libgcc gives 1E0.
    let one = u128::from(1.0_f64.to_bits());
    assert_eq!(
        Decimal::from_binary(D64, BinaryFormat::Binary64, one, Cohort::Compiler).bits,
        0x31A0_0000_0000_000A
    );
    assert_eq!(
        Decimal::from_binary(D64, BinaryFormat::Binary64, one, Cohort::Library).bits,
        0x31C0_0000_0000_0001
    );
    let tenth = Decimal::from_bits(0x31A0_0000_0000_0001, D64);
    assert_eq!(
        tenth.to_binary(BinaryFormat::Binary64),
        u128::from(0.1_f64.to_bits())
    );
    assert_eq!(
        tenth.to_binary(BinaryFormat::Binary32),
        u128::from(0.1_f32.to_bits())
    );
    assert_eq!(
        Decimal::from_bits(0x31A0_0000_0000_000F, D64).to_integer(true, 32),
        Some(1)
    );
    assert_eq!(
        Decimal::from_bits(0xB1A0_0000_0000_000F, D64).to_integer(true, 32),
        Some(u128::from(u32::MAX))
    );
    assert_eq!(
        Decimal::default_nan(D64).libgcc_fix_in(true, 32, &mut Environment::default()),
        0x8000_0000
    );
    // A decimal64 value with 16 digits converts to decimal32 with one
    // rounding.
    assert_eq!(
        Decimal::from_bits(0x2FE4_62D5_3C8A_BAC1, D64)
            .convert(D32)
            .bits,
        0x2F92_D688
    );
}

/// A sample of libgcc's results and flags in each rounding mode (GCC 13.3,
/// `decimal_float_rounding.c`): `1 / 3`, the greatest value times ten,
/// which overflows to an infinity or to the greatest value as the mode
/// says, half the least subnormal, which rounds to zero or to it with the
/// underflow flag, and exact cancellation, negative only downward.
#[test]
fn each_rounding_mode_rounds_and_raises_as_libgcc() {
    const INEXACT: u32 = 0x20;
    const OVERFLOW: u32 = 0x08 | INEXACT;
    const UNDERFLOW: u32 = 0x10 | INEXACT;
    let d64 = |bits| Decimal::from_bits(bits, D64);
    let (one, three, ten, two) = (
        d64(0x31C0_0000_0000_0001),
        d64(0x31C0_0000_0000_0003),
        d64(0x31C0_0000_0000_000A),
        d64(0x31C0_0000_0000_0002),
    );
    let (greatest, least) = (d64(0x77FB_86F2_6FC0_FFFF), d64(0x0000_0000_0000_0001));
    // Per mode: 1/3, max*10, -max*10, least/2, -least/2, 1-1.
    let expected: [[u64; 6]; 5] = [
        [
            0x2FCB_D7A6_2540_5555,
            0x7800_0000_0000_0000,
            0xF800_0000_0000_0000,
            0,
            0x8000_0000_0000_0000,
            0x31C0_0000_0000_0000,
        ],
        [
            0x2FCB_D7A6_2540_5555,
            0x77FB_86F2_6FC0_FFFF,
            0xF800_0000_0000_0000,
            0,
            0x8000_0000_0000_0001,
            0xB1C0_0000_0000_0000,
        ],
        [
            0x2FCB_D7A6_2540_5556,
            0x7800_0000_0000_0000,
            0xF7FB_86F2_6FC0_FFFF,
            1,
            0x8000_0000_0000_0000,
            0x31C0_0000_0000_0000,
        ],
        [
            0x2FCB_D7A6_2540_5555,
            0x77FB_86F2_6FC0_FFFF,
            0xF7FB_86F2_6FC0_FFFF,
            0,
            0x8000_0000_0000_0000,
            0x31C0_0000_0000_0000,
        ],
        [
            0x2FCB_D7A6_2540_5555,
            0x7800_0000_0000_0000,
            0xF800_0000_0000_0000,
            1,
            0x8000_0000_0000_0001,
            0x31C0_0000_0000_0000,
        ],
    ];
    for (mode, expected) in (0..).zip(expected) {
        let rounding = Rounding::from_libgcc(mode).unwrap();
        let run = |operation: &dyn Fn(&mut Environment) -> Decimal| {
            let mut environment = Environment {
                rounding,
                flags: Flags::empty(),
            };
            let result = operation(&mut environment);
            (result.bits, environment.flags)
        };
        let results = [
            (run(&|environment| one.div_in(three, environment)), INEXACT),
            (
                run(&|environment| greatest.mul_in(ten, environment)),
                OVERFLOW,
            ),
            (
                run(&|environment| greatest.negate().mul_in(ten, environment)),
                OVERFLOW,
            ),
            (
                run(&|environment| least.div_in(two, environment)),
                UNDERFLOW,
            ),
            (
                run(&|environment| least.negate().div_in(two, environment)),
                UNDERFLOW,
            ),
            (run(&|environment| one.sub_in(one, environment)), 0),
        ];
        for ((actual, flags), bits) in results.into_iter().zip(expected) {
            assert_eq!(
                actual,
                (u128::from(bits), Flags::from_bits(flags)),
                "mode {mode}: {bits:#x}"
            );
        }
    }
    assert_eq!(Rounding::from_libgcc(5), None);
    assert_eq!(Rounding::from_libgcc(-1), None);
    // `__bid_floatsisd (INT_MIN)` narrows a signaling NaN.
    let mut environment = Environment::default();
    let minimum = Decimal::libgcc_float_in(D32, true, 32, 1 << 31, &mut environment);
    assert_eq!(
        (minimum.bits, environment.flags),
        (0xFC00_0000, Flags::INVALID)
    );
}

/// libgcc's results and flags (GCC 13.3) in each mode, as the harness
/// prints them, for cases a review found and the sweep missed: tininess
/// decided after rounding (a result that rounds up to the least normal
/// magnitude raises no underflow; `decimal_float_rounding.c` too), in
/// conversions to and from the binary formats, narrowing conversions and
/// arithmetic; a non-canonical coefficient that overflows a binary
/// format, which overflows in the mode's direction with the flags; and
/// the `_Float16` conversion through binary32, which rounds this midpoint
/// down where a single rounding would round it up.
const LIBGCC_VECTORS: [(i32, &str, u128, u128, u128, u32); 50] = [
    (0, "tob3264", 0x2C00_0000_0701_A97A, 0, 0x0080_0000, 0x20),
    (
        0,
        "conv128to32",
        0x2F72_0000_0000_0000_0000_0000_05F5_E0FB,
        0,
        0x000F_4240,
        0x20,
    ),
    (0, "fromb6432", 0x2C35_5C20_74F4_E734, 0, 0x000F_4240, 0x20),
    (0, "mul32", 0x600A_B75D, 0x3180_000B, 0x000F_4240, 0x20),
    (
        0,
        "mul64",
        0x00C0_0000_3B9A_C9FF,
        0x30A0_0000_3B9A_CA01,
        0x0003_8D7E_A4C6_8000,
        0x20,
    ),
    (
        0,
        "mul128",
        0x0022_0000_0000_0000_0DE0_B6B3_A763_FFFF,
        0x3018_0000_0000_0000_0DE0_B6B3_A764_0001,
        0x314D_C644_8D93_38C1_5B0A_0000_0000,
        0x20,
    ),
    (0, "tob3232", 0x70BF_FFFF, 0, 0x7F80_0000, 0x28),
    (
        0,
        "tob6464",
        0x75E7_FFFF_FFFF_FFFF,
        0,
        0x7FF0_0000_0000_0000,
        0x28,
    ),
    (0, "tob1664", 0x2FE3_8DF0_549B_18D1, 0, 0x3C00, 0x20),
    (
        0,
        "div64",
        0x6003_86F2_6FC0_FFFE,
        0x6BFB_86F2_6FC0_FFFF,
        0x0003_8D7E_A4C6_8000,
        0x30,
    ),
    (1, "tob3264", 0x2C00_0000_0701_A97A, 0, 0x007F_FFFF, 0x30),
    (
        1,
        "conv128to32",
        0x2F72_0000_0000_0000_0000_0000_05F5_E0FB,
        0,
        0x000F_423F,
        0x30,
    ),
    (1, "fromb6432", 0x2C35_5C20_74F4_E734, 0, 0x000F_423F, 0x30),
    (1, "mul32", 0x600A_B75D, 0x3180_000B, 0x000F_423F, 0x30),
    (
        1,
        "mul64",
        0x00C0_0000_3B9A_C9FF,
        0x30A0_0000_3B9A_CA01,
        0x0003_8D7E_A4C6_7FFF,
        0x30,
    ),
    (
        1,
        "mul128",
        0x0022_0000_0000_0000_0DE0_B6B3_A763_FFFF,
        0x3018_0000_0000_0000_0DE0_B6B3_A764_0001,
        0x314D_C644_8D93_38C1_5B09_FFFF_FFFF,
        0x30,
    ),
    (1, "tob3232", 0x70BF_FFFF, 0, 0x7F7F_FFFF, 0x28),
    (
        1,
        "tob6464",
        0x75E7_FFFF_FFFF_FFFF,
        0,
        0x7FEF_FFFF_FFFF_FFFF,
        0x28,
    ),
    (1, "tob1664", 0x2FE3_8DF0_549B_18D1, 0, 0x3C00, 0x20),
    (
        1,
        "div64",
        0x6003_86F2_6FC0_FFFE,
        0x6BFB_86F2_6FC0_FFFF,
        0x0003_8D7E_A4C6_7FFF,
        0x30,
    ),
    (2, "tob3264", 0x2C00_0000_0701_A97A, 0, 0x0080_0000, 0x20),
    (
        2,
        "conv128to32",
        0x2F72_0000_0000_0000_0000_0000_05F5_E0FB,
        0,
        0x000F_4240,
        0x20,
    ),
    (2, "fromb6432", 0x2C35_5C20_74F4_E734, 0, 0x000F_4240, 0x20),
    (2, "mul32", 0x600A_B75D, 0x3180_000B, 0x000F_4240, 0x20),
    (
        2,
        "mul64",
        0x00C0_0000_3B9A_C9FF,
        0x30A0_0000_3B9A_CA01,
        0x0003_8D7E_A4C6_8000,
        0x20,
    ),
    (
        2,
        "mul128",
        0x0022_0000_0000_0000_0DE0_B6B3_A763_FFFF,
        0x3018_0000_0000_0000_0DE0_B6B3_A764_0001,
        0x314D_C644_8D93_38C1_5B0A_0000_0000,
        0x20,
    ),
    (2, "tob3232", 0x70BF_FFFF, 0, 0x7F80_0000, 0x28),
    (
        2,
        "tob6464",
        0x75E7_FFFF_FFFF_FFFF,
        0,
        0x7FF0_0000_0000_0000,
        0x28,
    ),
    (2, "tob1664", 0x2FE3_8DF0_549B_18D1, 0, 0x3C01, 0x20),
    (
        2,
        "div64",
        0x6003_86F2_6FC0_FFFE,
        0x6BFB_86F2_6FC0_FFFF,
        0x0003_8D7E_A4C6_8000,
        0x30,
    ),
    (3, "tob3264", 0x2C00_0000_0701_A97A, 0, 0x007F_FFFF, 0x30),
    (
        3,
        "conv128to32",
        0x2F72_0000_0000_0000_0000_0000_05F5_E0FB,
        0,
        0x000F_423F,
        0x30,
    ),
    (3, "fromb6432", 0x2C35_5C20_74F4_E734, 0, 0x000F_423F, 0x30),
    (3, "mul32", 0x600A_B75D, 0x3180_000B, 0x000F_423F, 0x30),
    (
        3,
        "mul64",
        0x00C0_0000_3B9A_C9FF,
        0x30A0_0000_3B9A_CA01,
        0x0003_8D7E_A4C6_7FFF,
        0x30,
    ),
    (
        3,
        "mul128",
        0x0022_0000_0000_0000_0DE0_B6B3_A763_FFFF,
        0x3018_0000_0000_0000_0DE0_B6B3_A764_0001,
        0x314D_C644_8D93_38C1_5B09_FFFF_FFFF,
        0x30,
    ),
    (3, "tob3232", 0x70BF_FFFF, 0, 0x7F7F_FFFF, 0x28),
    (
        3,
        "tob6464",
        0x75E7_FFFF_FFFF_FFFF,
        0,
        0x7FEF_FFFF_FFFF_FFFF,
        0x28,
    ),
    (3, "tob1664", 0x2FE3_8DF0_549B_18D1, 0, 0x3C00, 0x20),
    (
        3,
        "div64",
        0x6003_86F2_6FC0_FFFE,
        0x6BFB_86F2_6FC0_FFFF,
        0x0003_8D7E_A4C6_7FFF,
        0x30,
    ),
    (4, "tob3264", 0x2C00_0000_0701_A97A, 0, 0x0080_0000, 0x20),
    (
        4,
        "conv128to32",
        0x2F72_0000_0000_0000_0000_0000_05F5_E0FB,
        0,
        0x000F_4240,
        0x20,
    ),
    (4, "fromb6432", 0x2C35_5C20_74F4_E734, 0, 0x000F_4240, 0x20),
    (4, "mul32", 0x600A_B75D, 0x3180_000B, 0x000F_4240, 0x20),
    (
        4,
        "mul64",
        0x00C0_0000_3B9A_C9FF,
        0x30A0_0000_3B9A_CA01,
        0x0003_8D7E_A4C6_8000,
        0x20,
    ),
    (
        4,
        "mul128",
        0x0022_0000_0000_0000_0DE0_B6B3_A763_FFFF,
        0x3018_0000_0000_0000_0DE0_B6B3_A764_0001,
        0x314D_C644_8D93_38C1_5B0A_0000_0000,
        0x20,
    ),
    (4, "tob3232", 0x70BF_FFFF, 0, 0x7F80_0000, 0x28),
    (
        4,
        "tob6464",
        0x75E7_FFFF_FFFF_FFFF,
        0,
        0x7FF0_0000_0000_0000,
        0x28,
    ),
    (4, "tob1664", 0x2FE3_8DF0_549B_18D1, 0, 0x3C00, 0x20),
    (
        4,
        "div64",
        0x6003_86F2_6FC0_FFFE,
        0x6BFB_86F2_6FC0_FFFF,
        0x0003_8D7E_A4C6_8000,
        0x30,
    ),
];

#[test]
fn review_vectors_match_libgcc() {
    for (mode, op, a, b, result, flags) in LIBGCC_VECTORS {
        let rounding = Rounding::from_libgcc(mode).unwrap();
        assert_eq!(
            evaluate(op, a, b, rounding),
            (result, Flags::from_bits(flags)),
            "mode {mode} {op} {a:#x} {b:#x}"
        );
    }
}

/// What bcc's routines give for one line of the harness's output, and the
/// flags they raise, in `rounding`.
fn evaluate(op: &str, a: u128, b: u128, rounding: Rounding) -> (u128, Flags) {
    let mut environment = Environment {
        rounding,
        flags: Flags::empty(),
    };
    let result = evaluate_in(op, a, b, &mut environment);
    (result, environment.flags)
}

#[expect(
    clippy::many_single_char_names,
    reason = "The operands read as the harness's `a` and `b` and the format `f`."
)]
fn evaluate_in(op: &str, a: u128, b: u128, environment: &mut Environment) -> u128 {
    let format = |name: &str| -> (DecimalFormat, usize) {
        if name.ends_with("128") {
            (D128, 3)
        } else if name.ends_with("64") {
            (D64, 2)
        } else {
            (D32, 2)
        }
    };
    let binary = |name: &str| match name {
        | "b16" => BinaryFormat::Binary16,
        | "b32" => BinaryFormat::Binary32,
        | "b64" => BinaryFormat::Binary64,
        | "x87" => BinaryFormat::X87,
        | _ => BinaryFormat::Binary128,
    };
    if let Some(rest) = op.strip_prefix("conv") {
        let (from, to) = rest.split_once("to").unwrap();
        return Decimal::from_bits(a, format(from).0)
            .convert_in(format(to).0, environment)
            .bits;
    }
    let (f, width) = format(op);
    let name = &op[..op.len() - width];
    if let Some(source) = name.strip_prefix("from") {
        return Decimal::libgcc_from_binary_in(f, binary(source), a, environment).bits;
    }
    if let Some(target) = name.strip_prefix("to") {
        return Decimal::from_bits(a, f).libgcc_to_binary_in(binary(target), environment);
    }
    let (x, y) = (Decimal::from_bits(a, f), Decimal::from_bits(b, f));
    let mut integer = |signed: bool, value: u128, bits: u32| {
        Decimal::libgcc_float_in(f, signed, bits, value, environment).bits
    };
    match name {
        | "floatsi" => return integer(true, a, 32),
        | "floatunssi" => return integer(false, a, 32),
        | "floatdi" => return integer(true, a, 64),
        | "floatunsdi" => return integer(false, a, 64),
        | _ => {},
    }
    match name {
        | "add" => x.add_in(y, environment).bits,
        | "sub" => x.sub_in(y, environment).bits,
        | "mul" => x.mul_in(y, environment).bits,
        | "div" => x.div_in(y, environment).bits,
        | "cmp" => {
            // The seven comparisons, which raise what `eq` raises.
            _ = x.libgcc_compare_in("eq", y, environment);
            let order = x.compare(y);
            let (eq, lt, gt) = (
                order == Some(Ordering::Equal),
                order == Some(Ordering::Less),
                order == Some(Ordering::Greater),
            );
            [eq, !eq, lt, lt || eq, gt, gt || eq, order.is_none()]
                .into_iter()
                .enumerate()
                .map(|(bit, set)| u128::from(set) << bit)
                .sum()
        },
        | "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "unord" =>
            u128::from(x.libgcc_compare_in(name, y, environment).cast_unsigned()),
        | "fixsi" => x.libgcc_fix_in(true, 32, environment),
        | "fixunssi" => x.libgcc_fix_in(false, 32, environment),
        | "fixdi" => x.libgcc_fix_in(true, 64, environment),
        | "fixunsdi" => x.libgcc_fix_in(false, 64, environment),
        | _ => panic!("unknown case {op}"),
    }
}

/// Compiles the harness with the host's GCC 13 ([`libgcc_13`]) and compares
/// every directed case, a band of results near each least normal
/// magnitude and a random sweep with bcc's routines, results and exception
/// flags, in each of libgcc's five rounding modes. A host
/// without one, or whose GCC has no decimal support, skips it.
#[test]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "The test reads a child process's output and collects mismatches for its report."
)]
fn every_routine_matches_libgcc_bit_for_bit() {
    let directory = TempDir::new("decimal-libgcc");
    let source = directory.join("harness.c");
    std::fs::write(&source, include_str!("libgcc_harness.c")).unwrap();
    let harness = directory.join("harness");
    let Some(gcc) = libgcc_13() else {
        return;
    };
    let compiled = run_native(
        Command::new(gcc)
            .args(["-O1", "-w", "-o"])
            .arg(&harness)
            .arg(&source),
    );
    if !compiled.is_ok_and(|output| output.status.success()) {
        return;
    }
    let mut cases = 0_usize;
    let mut mismatches = std::collections::BTreeMap::new();
    for (number, mode) in (0..).zip(["0", "1", "2", "3", "4"]) {
        let rounding = Rounding::from_libgcc(number).unwrap();
        for arguments in [
            &["directed", mode][..],
            &["tiny", mode],
            &["400", "11", mode],
        ] {
            let output = run_native(Command::new(&harness).args(arguments)).unwrap();
            assert!(output.status.success());
            for line in String::from_utf8(output.stdout).unwrap().lines() {
                let mut fields = line.split(' ');
                let op = fields.next().unwrap();
                let [a, b, expected, flags] =
                    [(); 4].map(|()| u128::from_str_radix(fields.next().unwrap(), 16).unwrap());
                let expected = (expected, Flags::from_bits(u32::try_from(flags).unwrap()));
                cases += 1;
                let actual = evaluate(op, a, b, rounding);
                if actual != expected {
                    // One example of each kind of mismatch, with a count.
                    let kind = (
                        mode,
                        String::from(op),
                        actual.0 == expected.0,
                        expected.1.bits() ^ actual.1.bits(),
                    );
                    mismatches
                        .entry(kind)
                        .or_insert_with(|| {
                            (
                                0,
                                format!(
                                    "mode {mode} {op} {a:#x} {b:#x}: libgcc {:#x} {:#x}, bcc \
                                     {:#x} {:#x}",
                                    expected.0,
                                    expected.1.bits(),
                                    actual.0,
                                    actual.1.bits()
                                ),
                            )
                        })
                        .0 += 1;
                }
            }
        }
    }
    assert!(cases > 50_000, "{cases} cases");
    let report: Vec<String> = mismatches
        .values()
        .map(|(count, example)| format!("{count} like {example}"))
        .collect();
    assert!(report.is_empty(), "{}", report.join("\n"));
}

/// The GCC whose libgcc bcc's routines copy, where the host has it:
/// `gcc-13`, or a `gcc` of that release, on x86-64 Linux, the decimal
/// targets bcc builds for, whose programs link that libgcc. Another
/// release's libgcc may differ in the cases the routines copy: MinGW-Builds
/// GCC 15.2's on the Windows runner keeps the payload of a `_Decimal32` NaN
/// operand that GCC 13's, computing through `_Decimal64`, does not.
fn libgcc_13() -> Option<&'static str> {
    if !cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        return None;
    }
    ["gcc-13", "gcc"].into_iter().find(|name| {
        run_native(Command::new(name).arg("-dumpversion")).is_ok_and(|output| {
            std::str::from_utf8(&output.stdout)
                .is_ok_and(|version| version.trim().split('.').next() == Some("13"))
        })
    })
}
