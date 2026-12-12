//! The exact rules of the math folding, value by value.

use super::{
    Exact,
    Folded,
    Format,
    Operand,
    fold,
};

fn real(value: f64) -> Operand {
    Operand::Real(exact(value))
}

fn exact(value: f64) -> Exact {
    Exact::from_long_double(crate::float_parsing::LongDouble::from_double(value)).unwrap()
}

fn folds_to(function: &str, operands: &[Operand], expected: f64) {
    match fold(function, operands) {
        | Some(Folded::Real(value)) => assert_eq!(value, exact(expected), "{function}"),
        | _ => panic!("{function} does not fold"),
    }
}

/// The exact cases fold to their values, signed zeros included.
#[test]
fn exact_cases_fold() {
    folds_to("cbrt", &[real(27.0)], 3.0);
    folds_to("cbrt", &[real(-0.125)], -0.5);
    folds_to("sqrt", &[real(0.25)], 0.5);
    folds_to("sin", &[real(-0.0)], -0.0);
    folds_to("cos", &[real(-0.0)], 1.0);
    folds_to("acosh", &[real(1.0)], 0.0);
    folds_to("log2", &[real(0.125)], -3.0);
    folds_to("log10", &[real(1000.0)], 3.0);
    folds_to("exp2", &[real(-3.0)], 0.125);
    folds_to("hypot", &[real(3.0), real(-4.0)], 5.0);
    folds_to("fmod", &[real(7.5), real(2.0)], 1.5);
    folds_to("fmod", &[real(-7.5), real(2.0)], -1.5);
    folds_to("fmod", &[real(-4.0), real(2.0)], -0.0);
    folds_to("remainder", &[real(7.0), real(4.0)], -1.0);
    folds_to("remainder", &[real(5.0), real(2.0)], 1.0);
    folds_to("remainder", &[real(6.0), real(4.0)], -2.0);
    folds_to("remainder", &[real(1e30), real(3.0)], 1.0);
    folds_to("fdim", &[real(1.0), real(3.0)], 0.0);
    folds_to("fdim", &[real(3.0), real(1.0)], 2.0);
    folds_to("round", &[real(-2.5)], -3.0);
    folds_to("roundeven", &[real(2.5)], 2.0);
    folds_to("trunc", &[real(-0.5)], -0.0);
    folds_to("floor", &[real(-0.5)], -1.0);
    folds_to("ceil", &[real(-0.5)], -0.0);
    folds_to("pow", &[real(1.0), real(0.3)], 1.0);
    folds_to("pow", &[real(-3.0), real(3.0)], -27.0);
    folds_to("pow", &[real(-0.0), real(3.0)], -0.0);
    folds_to("ldexp", &[real(1.5), Operand::Integer(-4)], 0.093_75);
    folds_to("fma", &[real(2.0), real(3.0), real(-6.0)], 0.0);
    // A zero product plus a zero of the other sign is +0 (IEEE 754 §6.3).
    folds_to("fma", &[real(0.0), real(1.0), real(-0.0)], 0.0);
    folds_to("fma", &[real(-0.0), real(1.0), real(0.0)], 0.0);
    folds_to("fma", &[real(-0.0), real(1.0), real(-0.0)], -0.0);
    folds_to("fma", &[real(-1.0), real(0.0), real(-0.0)], -0.0);
    folds_to("tgamma", &[real(5.0)], 24.0);
    folds_to("atan2", &[real(-0.0), real(2.0)], -0.0);
    assert!(matches!(
        fold("ilogb", &[real(0.1)]),
        Some(Folded::Integer(-4))
    ));
    assert!(matches!(
        fold("lround", &[real(-42.5)]),
        Some(Folded::Integer(-43))
    ));
}

/// Inexact results, and arguments outside the exact cases, do not fold.
#[test]
fn inexact_cases_stay_calls() {
    for (function, operands) in [
        ("cbrt", &[real(2.0)][..]),
        ("sqrt", &[real(2.0)][..]),
        ("sqrt", &[real(-4.0)][..]),
        ("exp", &[real(1.0)][..]),
        ("log", &[real(2.0)][..]),
        ("log10", &[real(2.0)][..]),
        ("acos", &[real(0.0)][..]),
        ("atan2", &[real(0.0), real(-1.0)][..]),
        ("hypot", &[real(1.0), real(1.0)][..]),
        ("pow", &[real(2.0), real(0.5)][..]),
        ("fmod", &[real(1.0), real(0.0)][..]),
        ("fmax", &[real(0.0), real(-0.0)][..]),
        ("nextafter", &[real(0.0), real(1.0)][..]),
        ("logb", &[real(0.0)][..]),
        ("rint", &[real(2.0)][..]),
        ("lrint", &[real(2.0)][..]),
        ("lgamma", &[real(1.0)][..]),
    ] {
        assert!(fold(function, operands).is_none(), "{function}");
    }
    // A result the format cannot hold exactly is not folded.
    let double = Format {
        precision: 53,
        minimum:   -1022,
        maximum:   1023,
    };
    let Some(Folded::Real(fdim)) = fold("fdim", &[real(1.0), real(-f64::powi(2.0, -60))]) else {
        panic!("fdim folds exactly");
    };
    assert!(!fdim.fits(double));
    let Some(Folded::Real(huge)) = fold("ldexp", &[real(1.0), Operand::Integer(1024)]) else {
        panic!("ldexp scales exactly");
    };
    assert!(!huge.fits(double));
    let Some(Folded::Real(subnormal)) = fold("ldexp", &[real(1.0), Operand::Integer(-1074)]) else {
        panic!("ldexp scales exactly");
    };
    assert!(subnormal.fits(double));
    assert!(subnormal.to_long_double().is_some());
}

/// The least subnormals of the x87 and binary128 formats encode exactly,
/// the x87 one without its integer bit.
#[test]
fn extended_subnormals_encode() {
    let least_x87 = Exact::new(false, 1, -16445).unwrap();
    let carrier = least_x87.to_long_double().unwrap();
    assert_eq!(carrier.x87_parts(), Some((false, 0, 1)));
    assert_eq!(Exact::from_long_double(carrier), Some(least_x87));
    let largest_x87 = Exact::new(true, (1 << 63) - 1, -16445).unwrap();
    assert_eq!(
        largest_x87.to_long_double().unwrap().x87_parts(),
        Some((true, 0, (1 << 63) - 1))
    );
    let least_quad = Exact::new(false, 1, -16494).unwrap();
    let quad = least_quad.to_binary128().unwrap();
    assert_eq!(quad.to_bits(), 1);
    assert_eq!(Exact::from_binary128(quad), Some(least_quad));
    // Below the least subnormal, nothing encodes.
    assert!(
        Exact::new(false, 1, -16495)
            .unwrap()
            .to_binary128()
            .is_none()
    );
    assert!(
        Exact::new(false, 1, -16446)
            .unwrap()
            .to_long_double()
            .is_none()
    );
}

/// Values convert to and from both carriers exactly.
#[test]
fn carriers_round_trip() {
    for value in [0.0, -0.0, 1.0, -3.0, 0.1, 1e300, 5e-324, f64::MAX] {
        let exact = exact(value);
        let back = Exact::from_long_double(exact.to_long_double().unwrap()).unwrap();
        assert_eq!(back, exact, "{value}");
        let quad = Exact::from_binary128(exact.to_binary128().unwrap()).unwrap();
        assert_eq!(quad, exact, "{value}");
    }
}
