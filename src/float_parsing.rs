//! Floating-constant conversion checks that the conversion routines consume
//! the complete spelling and reports overflow or underflow. `long double`
//! values keep their object representation, including zeroed padding, for
//! later arithmetic and comparison. The compiler's conversions and arithmetic
//! come from a software floating library (`soft.rs`), so a constant folds to
//! the same bits on every host.
//!
//! For `1.5L`, supplied with a NUL terminator, conversion reads 1.5.
//! The suffix check accepts `L`, and the finite nonzero result needs no range
//! diagnostic.
//!
//! Read [`string_to_long_double`], [`string_to_double`], and
//! [`range::range_error`], then [`LongDouble`].
//!
//! Files by role:
//! - Target constant bits shared by semantic checks and lowering: `bits.rs`.
//! - Other floating carriers: `conversion.rs`.
//! - The `long double` carrier: `representation.rs`.
//! - Classification and conversion errors: `range.rs`.
//! - The software floating library: `soft.rs`.
//! - Generated bindings to the host's C library and floating unit, for what the
//!   interpreter computes at run time: `ffi.rs`.
//! - Conversion fixtures: `tests.rs`.
//!
//! C99: phase 7, §5.1.1.2 paragraph 1, p. 10; PDF p. 22.
//! Floating constants: §6.4.4.2 paragraphs 1-7, pp. 57-58;
//! PDF pp. 69-70. Conversion interfaces: §7.20.1.3 paragraphs 1-10,
//! pp. 308-310; PDF pp. 320-322.

// Target object representations
pub(crate) mod bits;

// Conversion
mod complex;
mod conversion;
mod range;

// Representations and the library that computes with them
mod representation;
mod soft;

// The host's C library and floating unit, for the interpreter's run-time
// `strtod` family and complex routines; native tests compare `soft` with it.
// Without the C toolchain (the explorer's WebAssembly build) the software
// library stands in.
#[cfg(feature = "native")]
mod ffi;
use std::ffi::c_char;

pub(crate) use complex::{
    complex_f32,
    complex_f64,
};
#[cfg(feature = "native")]
pub(crate) use conversion::{
    host_strtod,
    host_strtof,
    host_strtold,
};
pub(crate) use conversion::{
    string_to_binary64_long_double,
    string_to_double,
    string_to_float,
};
#[cfg(feature = "native")]
use ffi as host;
pub(crate) use range::{
    FloatRangeError,
    ParseFloatError,
};
use range::{
    consumed_whole_spelling,
    range_error,
};
pub(crate) use representation::LongDouble;
#[cfg(not(feature = "native"))]
use soft as host;
pub(crate) use soft::{
    ExceptionWatch,
    RoundingScope,
    SoftRounding,
    raise_exception,
    raise_rounded_to_nearest,
    soft_rounding,
    take_rounded_to_nearest,
};

use crate::translation_phases::preprocessing::FloatTokenType;

/// Converts a NUL-terminated `long double` constant spelling (with its `L`
/// suffix) to the x87 `long double`.
/// C99: type suffix §6.4.4.2p4, p. 58; PDF p. 70; `strtold` §7.20.1.3p1-4,
/// pp. 308-309; PDF pp. 320-321.
pub(crate) fn string_to_long_double(s: &str) -> Result<LongDouble, ParseFloatError> {
    assert!(
        s.ends_with('\0'),
        "string_to_long_double: string must end with null byte. Was: {s:?}"
    );
    let mut endptr = std::ptr::null_mut();
    // SAFETY: The string is NUL-terminated and the end pointer is writable.
    let long_double =
        unsafe { soft::string_to_long_double(s.as_ptr().cast::<c_char>(), &raw mut endptr) };
    if !consumed_whole_spelling(s, endptr, 1) {
        return Err(ParseFloatError::Invalid(FloatTokenType::LongDouble(
            LongDouble::ZERO,
        )));
    }
    let ret = LongDouble {
        // SAFETY: The library initializes every byte of the union.
        value: unsafe { long_double.bytes },
    };
    match range_error(ret.classify(), s) {
        | Some(error) => Err(ParseFloatError::OutOfRange(
            FloatTokenType::LongDouble(ret),
            error,
        )),
        | None => Ok(ret),
    }
}

// Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
mod tests;
