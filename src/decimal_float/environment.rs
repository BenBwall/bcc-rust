//! The decimal floating environment: the rounding direction an operation
//! rounds in and the exception flags it raises, as libgcc's BID routines
//! keep them in `__bid_IDEC_glbround` and `__bid_IDEC_glbflags`
//! (`bid_decimal_globals.c`), which `__dfp_set_round`, `__dfp_get_round`,
//! `__dfp_clear_except`, `__dfp_test_except` and `__dfp_raise_except` read
//! and write.
//!
//! Semantic analysis folds constants in the default environment, which
//! rounds to nearest with ties to even and whose flags nobody reads; the
//! interpreter keeps one environment for the program and passes it to
//! every routine it runs.
//!
//! C23: §7.6 paragraph 1 (the floating-point environment), §7.6.3 (the
//! decimal rounding directions, `FE_DEC_*`). IEEE 754-2008: §4.3
//! (rounding-direction attributes), §7 (default exception handling).

use std::ops::BitOr;

/// A rounding direction, numbered as libgcc's BID routines number them
/// (`FE_DEC_TONEAREST` 0 to `FE_DEC_TONEARESTFROMZERO` 4 in GCC's
/// `dfp-round.h` for the BID format).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Rounding {
    /// roundTiesToEven, the default.
    #[default]
    NearestEven,
    /// roundTowardNegative.
    Downward,
    /// roundTowardPositive.
    Upward,
    /// roundTowardZero.
    TowardZero,
    /// roundTiesToAway.
    NearestAway,
}

impl Rounding {
    /// The direction libgcc's mode number `mode` names; `None` for a number
    /// it does not define, under which its routines read past their
    /// rounding tables.
    pub(crate) const fn from_libgcc(mode: i32) -> Option<Self> {
        Some(match mode {
            | 0 => Self::NearestEven,
            | 1 => Self::Downward,
            | 2 => Self::Upward,
            | 3 => Self::TowardZero,
            | 4 => Self::NearestAway,
            | _ => return None,
        })
    }

    /// Whether rounding a value of sign `negative` that discards
    /// `discarded` adds one unit to the kept magnitude, whose last digit
    /// or bit is odd when `odd`.
    /// IEEE 754-2008: §4.3.1-§4.3.2.
    pub(super) const fn increments(self, negative: bool, discarded: Discarded, odd: bool) -> bool {
        match (self, discarded) {
            | (_, Discarded::Zero) | (Self::TowardZero, _) => false,
            | (Self::NearestEven | Self::NearestAway, Discarded::BelowHalf) => false,
            | (Self::NearestEven | Self::NearestAway, Discarded::AboveHalf)
            | (Self::NearestAway, Discarded::Half) => true,
            | (Self::NearestEven, Discarded::Half) => odd,
            | (Self::Upward, _) => !negative,
            | (Self::Downward, _) => negative,
        }
    }

    /// Whether a result of sign `negative` beyond the greatest finite
    /// magnitude is an infinity rather than that magnitude.
    /// IEEE 754-2008: §7.4.
    pub(super) const fn overflows_to_infinity(self, negative: bool) -> bool {
        match self {
            | Self::NearestEven | Self::NearestAway => true,
            | Self::TowardZero => false,
            | Self::Upward => !negative,
            | Self::Downward => negative,
        }
    }
}

/// What a rounding discards, against half a unit of the last kept place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Discarded {
    Zero,
    BelowHalf,
    Half,
    AboveHalf,
}

impl Discarded {
    /// What discarding a leading digit `digit` and, when `rest`, a nonzero
    /// tail below it amounts to.
    pub(super) const fn from_digit(digit: u64, rest: bool) -> Self {
        match digit {
            | 0 if !rest => Self::Zero,
            | 0..5 => Self::BelowHalf,
            | 5 if !rest => Self::Half,
            | _ => Self::AboveHalf,
        }
    }

    /// What discarding a leading bit `half` and, when `rest`, a nonzero
    /// tail below it amounts to.
    pub(super) const fn from_bit(half: bool, rest: bool) -> Self {
        match (half, rest) {
            | (false, false) => Self::Zero,
            | (false, true) => Self::BelowHalf,
            | (true, false) => Self::Half,
            | (true, true) => Self::AboveHalf,
        }
    }
}

/// A set of exception flags, in libgcc's bits, which are also `<fenv.h>`'s
/// `FE_*` bits on x86-64.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Flags(u8);

impl Flags {
    pub(crate) const INVALID: Self = Self(0x01);
    pub(crate) const DIVIDE_BY_ZERO: Self = Self(0x04);
    pub(crate) const OVERFLOW: Self = Self(0x08);
    pub(crate) const UNDERFLOW: Self = Self(0x10);
    pub(crate) const INEXACT: Self = Self(0x20);
    /// Every flag the routines raise. libgcc's x87-style denormal flag
    /// (0x02) is never raised by a decimal routine.
    pub(crate) const ALL: Self = Self(0x3D);

    pub(crate) const fn empty() -> Self {
        Self(0)
    }

    /// The flags among `bits`; other bits are ignored.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Only the low six bits are kept."
    )]
    pub(crate) const fn from_bits(bits: u32) -> Self {
        Self(bits as u8 & Self::ALL.0)
    }

    pub(crate) const fn bits(self) -> u32 {
        self.0 as u32
    }

    pub(crate) const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl BitOr for Flags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// The rounding direction operations round in and the flags they have
/// raised.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Environment {
    pub(crate) rounding: Rounding,
    pub(crate) flags:    Flags,
}

impl Environment {
    /// An environment rounding in `rounding`, with no flags raised.
    pub(crate) const fn new(rounding: Rounding) -> Self {
        Self {
            rounding,
            flags: Flags::empty(),
        }
    }

    pub(super) fn raise(&mut self, flags: Flags) {
        self.flags = self.flags | flags;
    }
}
