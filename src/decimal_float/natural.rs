//! Natural numbers of a fixed capacity, for exact intermediate values.
//!
//! A decimal128 product has 68 digits and a quotient's dividend 69, which
//! four 64-bit limbs hold; a conversion to or from a binary format builds
//! the exact integer `significand × 5^k` or `coefficient × 10^k`, up to
//! about 38,700 bits for the smallest binary128 subnormal, which
//! [`Long`] holds. The capacity is a constant of the type, so a value lives
//! on the stack and nothing allocates.
//!
//! Division by another natural is only needed for a decimal quotient (at
//! most 256 bits by 113), so it subtracts and shifts; every other division
//! is by a 64-bit power of ten or five, one limb at a time.

use std::cmp::Ordering;

/// The largest power of ten in a limb, `10^19`.
pub(super) const TEN_19: u64 = 10_000_000_000_000_000_000;
/// The largest power of five in a limb, `5^27`.
pub(super) const FIVE_27: u64 = 7_450_580_596_923_828_125;

/// A natural number in at most `N` little-endian 64-bit limbs.
#[derive(Clone, Copy, Debug)]
pub(super) struct Natural<const N: usize> {
    limbs: [u64; N],
    /// The limbs in use; the top one is nonzero.
    len:   usize,
}

/// The arithmetic operations' width: a 69-digit dividend is 230 bits.
pub(super) type Short = Natural<4>;
/// The conversions' width: `(2^113 - 1) × 5^16494` is 38,412 bits, and
/// `(10^34 - 1) × 10^6111` shifted to leave a 116-bit quotient is shorter.
pub(super) type Long = Natural<608>;

#[expect(
    clippy::cast_possible_truncation,
    reason = "A limb is the low 64 bits of a 128-bit product, sum or quotient, and a limb count \
              is at most a few hundred."
)]
impl<const N: usize> Natural<N> {
    pub(super) const fn new(value: u128) -> Self {
        let mut limbs = [0; N];
        limbs[0] = value as u64;
        limbs[1] = (value >> 64) as u64;
        let len = if limbs[1] != 0 {
            2
        } else if limbs[0] != 0 {
            1
        } else {
            0
        };
        Self { limbs, len }
    }

    pub(super) const fn is_zero(&self) -> bool {
        self.len == 0
    }

    pub(super) const fn is_odd(&self) -> bool {
        self.limbs[0] & 1 == 1
    }

    /// The low 128 bits.
    pub(super) const fn low(&self) -> u128 {
        self.limbs[0] as u128 | (self.limbs[1] as u128) << 64
    }

    /// The position of the highest set bit, plus one; 0 for zero.
    pub(super) const fn bits(&self) -> u32 {
        if self.len == 0 {
            0
        } else {
            self.len as u32 * 64 - self.limbs[self.len - 1].leading_zeros()
        }
    }

    /// Bit `index`, counting from the least significant.
    pub(super) const fn bit(&self, index: u32) -> bool {
        let limb = (index / 64) as usize;
        limb < self.len && self.limbs[limb] >> (index % 64) & 1 == 1
    }

    /// Whether any bit below `index` is set.
    pub(super) fn any_below(&self, index: u32) -> bool {
        let whole = ((index / 64) as usize).min(self.len);
        self.limbs[..whole].iter().any(|&limb| limb != 0)
            || (whole < self.len
                && !index.is_multiple_of(64)
                && self.limbs[whole] & (u64::MAX >> (64 - index % 64)) != 0)
    }

    fn trim(&mut self) {
        while self.len > 0 && self.limbs[self.len - 1] == 0 {
            self.len -= 1;
        }
    }

    pub(super) fn mul_small(&mut self, multiplier: u64) {
        let mut carry = 0u64;
        for limb in &mut self.limbs[..self.len] {
            let product = u128::from(*limb) * u128::from(multiplier) + u128::from(carry);
            *limb = product as u64;
            carry = (product >> 64) as u64;
        }
        if carry != 0 {
            self.limbs[self.len] = carry;
            self.len += 1;
        }
        self.trim();
    }

    pub(super) fn add_small(&mut self, addend: u64) {
        let mut carry = addend;
        let mut index = 0;
        while carry != 0 {
            let (sum, overflow) = self.limbs[index].overflowing_add(carry);
            self.limbs[index] = sum;
            carry = u64::from(overflow);
            index += 1;
        }
        self.len = self.len.max(index);
    }

    /// Divides by `divisor` and returns the remainder.
    pub(super) fn div_small(&mut self, divisor: u64) -> u64 {
        let mut remainder = 0u64;
        for limb in self.limbs[..self.len].iter_mut().rev() {
            let dividend = u128::from(remainder) << 64 | u128::from(*limb);
            *limb = (dividend / u128::from(divisor)) as u64;
            remainder = (dividend % u128::from(divisor)) as u64;
        }
        self.trim();
        remainder
    }

    pub(super) fn shl(&mut self, count: u32) {
        if self.len == 0 || count == 0 {
            return;
        }
        let (whole, part) = ((count / 64) as usize, count % 64);
        let top = self.len + whole + usize::from(part != 0);
        for index in (0..top).rev() {
            let high = index
                .checked_sub(whole)
                .filter(|&from| from < self.len)
                .map_or(0, |from| self.limbs[from]);
            let low = index
                .checked_sub(whole + 1)
                .filter(|&from| from < self.len)
                .map_or(0, |from| self.limbs[from]);
            self.limbs[index] = if part == 0 {
                high
            } else {
                high << part | low >> (64 - part)
            };
        }
        self.len = top;
        self.trim();
    }

    /// Shifts right by `count` bits and says whether a set bit was lost.
    pub(super) fn shr(&mut self, count: u32) -> bool {
        let lost = self.any_below(count);
        let (whole, part) = ((count / 64) as usize, count % 64);
        for index in 0..self.len {
            let low = self.limbs.get(index + whole).copied().unwrap_or(0);
            let high = self.limbs.get(index + whole + 1).copied().unwrap_or(0);
            self.limbs[index] = if index + whole >= self.len {
                0
            } else if part == 0 {
                low
            } else {
                low >> part
                    | if index + whole + 1 < self.len {
                        high << (64 - part)
                    } else {
                        0
                    }
            };
        }
        self.trim();
        lost
    }

    pub(super) fn add(&mut self, other: &Self) {
        let mut carry = false;
        let len = self.len.max(other.len);
        for index in 0..len {
            let (sum, first) = self.limbs[index].overflowing_add(other.limbs[index]);
            let (sum, second) = sum.overflowing_add(u64::from(carry));
            self.limbs[index] = sum;
            carry = first || second;
        }
        self.len = len;
        if carry {
            self.limbs[len] = 1;
            self.len += 1;
        }
    }

    /// Subtracts `other`, which is not greater.
    pub(super) fn sub(&mut self, other: &Self) {
        let mut borrow = false;
        for index in 0..self.len {
            let (difference, first) = self.limbs[index].overflowing_sub(other.limbs[index]);
            let (difference, second) = difference.overflowing_sub(u64::from(borrow));
            self.limbs[index] = difference;
            borrow = first || second;
        }
        debug_assert!(!borrow, "the subtrahend is not greater");
        self.trim();
    }

    pub(super) fn compare(&self, other: &Self) -> Ordering {
        self.len.cmp(&other.len).then_with(|| {
            self.limbs[..self.len]
                .iter()
                .rev()
                .cmp(other.limbs[..other.len].iter().rev())
        })
    }

    /// Multiplies by a value of at most 128 bits.
    pub(super) fn mul(&mut self, multiplier: u128) {
        let mut high = *self;
        high.mul_small((multiplier >> 64) as u64);
        high.shl(64);
        self.mul_small(multiplier as u64);
        self.add(&high);
    }

    /// Divides by `divisor`, which is nonzero, and returns the remainder.
    /// One subtraction per quotient bit: only short values come here.
    pub(super) fn div(&mut self, divisor: &Self) -> Self {
        let mut remainder = Self::new(0);
        let mut quotient = Self::new(0);
        for index in (0..self.bits()).rev() {
            remainder.shl(1);
            if self.bit(index) {
                remainder.add_small(1);
            }
            if remainder.compare(divisor) != Ordering::Less {
                remainder.sub(divisor);
                quotient.limbs[(index / 64) as usize] |= 1 << (index % 64);
                quotient.len = quotient.len.max((index / 64) as usize + 1);
            }
        }
        *self = quotient;
        remainder
    }

    /// Multiplies by `10^power`.
    pub(super) fn mul_pow10(&mut self, mut power: u32) {
        while power >= 19 {
            self.mul_small(TEN_19);
            power -= 19;
        }
        self.mul_small(10u64.pow(power));
    }

    /// Multiplies by `5^power`.
    pub(super) fn mul_pow5(&mut self, mut power: u32) {
        while power >= 27 {
            self.mul_small(FIVE_27);
            power -= 27;
        }
        self.mul_small(5u64.pow(power));
    }

    /// Divides by `5^power` and says whether the division left a remainder.
    pub(super) fn div_pow5(&mut self, mut power: u32) -> bool {
        let mut inexact = false;
        while power >= 27 {
            inexact |= self.div_small(FIVE_27) != 0;
            power -= 27;
        }
        inexact | (self.div_small(5u64.pow(power)) != 0)
    }

    /// Divides by `10^power` and says whether the division left a remainder.
    pub(super) fn div_pow10(&mut self, mut power: u32) -> bool {
        let mut inexact = false;
        while power >= 19 {
            inexact |= self.div_small(TEN_19) != 0;
            power -= 19;
        }
        inexact | (self.div_small(10u64.pow(power)) != 0)
    }

    /// The number of decimal digits; 0 for zero.
    pub(super) fn digits(&self) -> u32 {
        let mut rest = *self;
        let mut digits = 0;
        while rest.len > 1 {
            _ = rest.div_small(TEN_19);
            digits += 19;
        }
        match rest.limbs[0].checked_ilog10() {
            | Some(log) if rest.len == 1 => digits + log + 1,
            | _ => digits,
        }
    }
}
