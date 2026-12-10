//! Where a pointer comes from: the value its chain of `ptr_add`s starts at
//! and the constant offset the chain adds, remembered per value.
//!
//! `sroa` and `gvn` both ask, for every address a function uses, which
//! object it points into and at which offset. Following the chain back for
//! each use costs the length of the chain, so a function that steps one
//! pointer `n` times (`p += 1; *p = ...`) would cost `n^2`. [`Addresses`]
//! records the answer for every value on a chain it walks, so each `ptr_add`
//! is stepped over once.
//!
//! In
//!
//! ```text
//! v1 = stack_addr slot0
//! v3 = ptr_add v1, v2        ; v2 = iconst.i64 8
//! v5 = ptr_add v3, v4        ; v4 = iconst.i64 -4
//! ```
//!
//! `v5` has the root `v1` and the offset 4.
//!
//! An answer is remembered as the draft stood when it was computed. A pass
//! that edits the draft between queries may remember only chains its edits
//! leave alone; [`Addresses::peek`] reads what is remembered without adding
//! to it, for a chain that may still change.

use super::draft::{
    Constant,
    Draft,
};
use crate::{
    ir::{
        Entity,
        InstData,
        Opcode,
        Type,
        Value,
        ValueDef,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The remembered origins of the pointers of one draft.
pub(super) struct Addresses<'s> {
    /// The origin of each value a walk has passed, by value index.
    known:          ArenaVec<'s, Option<Origin>>,
    /// The `ptr_add` results of the walk in progress, from the use down.
    chain:          ArenaVec<'s, (Value, Option<Sum>)>,
    /// Whether a `ptr_add` folded to a constant still continues a chain.
    through_folded: bool,
}

/// The value a pointer's chain of `ptr_add`s starts at, and what the chain
/// adds to it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Origin {
    /// The resolved value that is not the result of a `ptr_add`.
    pub(super) root: Value,
    sum:             Option<Sum>,
}

/// The offsets of a chain, added from the use towards the root as a walk
/// meets them.
#[derive(Clone, Copy, Debug)]
struct Sum {
    total: i128,
    /// The least and the greatest partial sum, zero included.
    low:   i128,
    high:  i128,
}

impl<'s> Addresses<'s> {
    /// An empty record for the values `draft` has now. With `through_folded`
    /// a `ptr_add` that a pass folded to a constant is stepped over like any
    /// other; without it such an instruction is a root.
    pub(super) fn new(draft: &Draft<'_, '_>, through_folded: bool, scratch: &'s Bump) -> Self {
        let mut known = ArenaVec::with_capacity_in(draft.value_count(), scratch);
        known.resize(draft.value_count(), None);
        Self {
            known,
            chain: ArenaVec::new_in(scratch),
            through_folded,
        }
    }

    /// The origin of `addr`, remembered for it and for every `ptr_add`
    /// between it and its root.
    pub(super) fn origin(&mut self, draft: &Draft<'_, '_>, addr: Value) -> Origin {
        self.chain.clear();
        let mut value = draft.resolve(addr);
        let mut origin = loop {
            if let Some(known) = self.known.get(value.index()).copied().flatten() {
                break known;
            }
            let Some((base, sum)) = self.step(draft, value) else {
                break Origin {
                    root: value,
                    sum:  Some(Sum::NONE),
                };
            };
            self.chain.push((value, sum));
            value = draft.resolve(base);
        };
        while let Some((value, sum)) = self.chain.pop() {
            origin.sum = Sum::then(sum, origin.sum);
            if let Some(entry) = self.known.get_mut(value.index()) {
                *entry = Some(origin);
            }
        }
        origin
    }

    /// The origin of `addr` without remembering it: a walk that stops at the
    /// first remembered value.
    pub(super) fn peek(&self, draft: &Draft<'_, '_>, addr: Value) -> Origin {
        let mut value = draft.resolve(addr);
        let mut above = Some(Sum::NONE);
        loop {
            if let Some(known) = self.known.get(value.index()).copied().flatten() {
                return Origin {
                    root: known.root,
                    sum:  Sum::then(above, known.sum),
                };
            }
            let Some((base, sum)) = self.step(draft, value) else {
                return Origin {
                    root: value,
                    sum:  above,
                };
            };
            above = Sum::then(above, sum);
            value = draft.resolve(base);
        }
    }

    /// Forgets every origin, for a draft that changed.
    pub(super) fn forget(&mut self) {
        self.known.fill(None);
    }

    /// The base of the `ptr_add` that defines `value` and the constant it
    /// adds (`None` for a variable one), or `None` if `value` is a root.
    fn step(&self, draft: &Draft<'_, '_>, value: Value) -> Option<(Value, Option<Sum>)> {
        let ValueDef::Result(inst) = draft.value_def(value) else {
            return None;
        };
        if !self.through_folded && draft.inst_constant(inst).is_some() {
            return None;
        }
        let InstData::Binary {
            opcode: Opcode::PtrAdd,
            args: [base, delta],
            ..
        } = *draft.inst(inst)
        else {
            return None;
        };
        let sum = match draft.constant(delta) {
            | Some(Constant::Int(Type::I64, bits)) => u64::try_from(bits)
                .ok()
                .map(|bits| Sum::of(i64::from_ne_bytes(bits.to_ne_bytes()))),
            | _ => None,
        };
        Some((base, sum))
    }
}

impl Origin {
    /// The constant offset from the root, or `None` if a `ptr_add` of the
    /// chain adds a variable or a partial sum, taken from the use towards the
    /// root, leaves the range of `i64`.
    pub(super) fn offset(self) -> Option<i64> {
        let sum = self.sum?;
        (sum.low >= i128::from(i64::MIN) && sum.high <= i128::from(i64::MAX))
            .then(|| i64::try_from(sum.total).expect("the total is a partial sum"))
    }
}

impl Sum {
    /// The sum of no offsets.
    const NONE: Self = Self {
        total: 0,
        low:   0,
        high:  0,
    };

    fn of(delta: i64) -> Self {
        let delta = i128::from(delta);
        Self {
            total: delta,
            low:   delta.min(0),
            high:  delta.max(0),
        }
    }

    /// The offsets of `first` followed by those of `rest`, the part of the
    /// chain nearer the root. The partial sums of `rest` continue from the
    /// total of `first`; an `i128` holds any sum of `i64`s a body can have.
    fn then(first: Option<Self>, rest: Option<Self>) -> Option<Self> {
        let (first, rest) = (first?, rest?);
        Some(Self {
            total: first.total + rest.total,
            low:   first.low.min(first.total + rest.low),
            high:  first.high.max(first.total + rest.high),
        })
    }
}
