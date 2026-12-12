//! Retained initializer placement plans. The current-object checker in
//! `initializers.rs` emits one plan for each initializer it accepts, keyed by
//! the initializer's syntax identity, so that automatic and static lowering
//! store into the subobjects semantic analysis chose instead of walking the
//! braces again.
//!
//! A plan is a source-ordered list of operations. Offsets are absolute byte
//! offsets from the start of the initialized object; types are the completed,
//! qualified destination types. A brace pair opens a [`InitOperation::Zero`]
//! scope for the bytes its elements omit; a union member chosen by an element
//! is a [`InitOperation::Select`]; an expression initializes a scalar
//! ([`InitOperation::Store`]) or a whole structure or union
//! ([`InitOperation::Copy`]) from an [`InitValue`] that belongs to this
//! initializer occurrence; a string literal fills a character array
//! ([`InitOperation::String`]). A GNU range designator is one
//! [`InitOperation::Repeat`] over the operations of its element, stored at the
//! range's first element: the plan never expands a range, so its size follows
//! the written initializer, not the object's extent, and a value stored by a
//! range is evaluated once.
//!
//! For `struct { int x, y; } a[4] = { [1 ... 2] = { 5 }, [3].y = n }` the
//! plan is `Zero(a, end 5)`, `Repeat(2 × 8 bytes, 2 operations)`,
//! `Zero(a[1], end 4)`, `Store(a[1].x, value 0)`, `Store(a[3].y, value 1)`.
//!
//! C99: §6.7.8 paragraphs 9-22, pp. 126-127; PDF pp. 138-139.
//! GNU extension: GCC manual, "Designated Initializers" (ranges).
//! <https://gcc.gnu.org/onlinedocs/gcc/Designated-Inits.html>

use hashbrown::hash_map::Entry;
use rustc_hash::FxBuildHasher;

use crate::{
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::Initializer,
            syntax::Expression,
        },
        semantic_analysis::TypeId,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

/// Every retained plan, by the address of the initializer it places.
#[derive(Debug)]
pub(crate) struct InitializerFacts<'tu> {
    pub(in crate::translation_phases::semantic_analysis) plans:
        ArenaMap<'tu, usize, InitializerPlan<'tu>>,
    /// The values of automatic initializers that later ones override
    /// entirely, by expression address.
    pub(in crate::translation_phases::semantic_analysis) overridden: ArenaMap<'tu, usize, ()>,
}

impl<'tu> InitializerFacts<'tu> {
    pub(in crate::translation_phases::semantic_analysis) fn new(arena: &'tu Bump) -> Self {
        Self {
            plans:      ArenaMap::with_hasher_in(FxBuildHasher, arena),
            overridden: ArenaMap::with_hasher_in(FxBuildHasher, arena),
        }
    }

    /// Whether `value`, a value of an automatic object's initializer, is
    /// overridden entirely by the initializers after it, so that none of its
    /// bits reaches the object. Such a value need not be evaluated (C11
    /// footnote 151), and GCC and Clang do not evaluate it: in
    /// `{ [1] = f(1), [1] = 5 }`, `f` is not called. A value holding a
    /// label is never counted, since a jump may enter it.
    /// C99: §6.7.8 paragraph 19, p. 127; PDF p. 139. C11: §6.7.9
    /// paragraph 19 and footnote 151, p. 141; PDF p. 159.
    pub(crate) fn overridden(&self, value: &Expression<'tu>) -> bool {
        self.overridden
            .contains_key(&std::ptr::from_ref(value).addr())
    }

    /// The plan semantic analysis accepted for `initializer`, an object
    /// definition's, an automatic declaration's or a compound literal's.
    /// `None` when the initializer was rejected or is unmodeled.
    pub(crate) fn plan(&self, initializer: &Initializer<'tu>) -> Option<&InitializerPlan<'tu>> {
        self.plans.get(&std::ptr::from_ref(initializer).addr())
    }

    /// The number of retained plans and their operations, for measurement.
    #[cfg(test)]
    pub(crate) fn totals(&self) -> (usize, usize) {
        (
            self.plans.len(),
            self.plans.values().map(|plan| plan.operations.len()).sum(),
        )
    }
}

/// The placement of one accepted initializer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InitializerPlan<'tu> {
    /// The completed type of the initialized object: an array of unknown
    /// size has the extent its initializer gives it (§6.7.8p22).
    pub(crate) ty:         TypeId,
    pub(crate) operations: &'tu [InitOperation<'tu>],
    /// Indexed by [`InitValueId`].
    pub(crate) values:     &'tu [InitValue<'tu>],
}

/// One placement step, in source order.
/// C99: §6.7.8 paragraphs 17-21, pp. 126-127; PDF pp. 138-139.
#[derive(Clone, Copy, Debug)]
pub(crate) enum InitOperation<'tu> {
    /// A brace-enclosed list initializes `destination`, an aggregate: its
    /// bytes that no operation before `end` (an exclusive operation index)
    /// stores are zero (§6.7.8p21), and it replaces whatever earlier
    /// operations stored there (§6.7.8p19). `source` is the list's element.
    Zero {
        destination: Subobject,
        end:         u32,
        source:      SourceVectors,
    },
    /// An element initializes member `member` of the union `destination`
    /// (§6.7.8p17). Selecting a member other than the one an earlier
    /// operation selected replaces that member's bytes; `scope` indexes the
    /// [`InitOperation::Zero`] of the list containing the element.
    Select {
        destination: Subobject,
        member:      u32,
        scope:       u32,
        source:      SourceVectors,
    },
    /// A scalar subobject receives `value` converted to its type, as by
    /// assignment (§6.7.8p11). `source` is the expression, or the outer
    /// brace pair of a braced scalar.
    Store {
        value:       InitValueId,
        destination: Subobject,
        bit_field:   Option<BitRange>,
        /// GCC's `scalar_storage_order`: the scalar is stored with its
        /// bytes reversed, and a bit-field's bits counted from the other
        /// end of its bytes.
        reverse:     bool,
        source:      SourceVectors,
    },
    /// A structure or union receives `value`, an expression of a compatible
    /// type (§6.7.8p13). Union selections inside it are forgotten; those of
    /// the enclosing unions `enclosing_unions` are not.
    Copy {
        value:            InitValueId,
        destination:      Subobject,
        enclosing_unions: &'tu [TypeId],
    },
    /// A character or wide array receives the elements of a string literal,
    /// and zeroes after them (§6.7.8p14-15, p21).
    String {
        literal:     &'tu Expression<'tu>,
        destination: Subobject,
    },
    /// The next `length` operations initialize the first of `count`
    /// subobjects `stride` bytes apart, and are repeated for each in order;
    /// a value they store is evaluated once (GNU range designator).
    Repeat {
        count:  u64,
        stride: u64,
        length: u32,
    },
    /// An empty brace pair initializes the scalar `destination`: a C23
    /// empty initializer, which C99 §6.7.8p1 does not allow. `bit_field`
    /// says the scalar is a bit-field, of which `destination` is the
    /// storage unit.
    EmptyScalar {
        destination: Subobject,
        bit_field:   bool,
        source:      SourceVectors,
    },
    /// An element initializes inside `destination`, whose layout the plan
    /// does not describe: a vector's lanes, or a type analysis could not
    /// model. Operations inside it are still listed.
    Unmodeled {
        destination: Subobject,
        source:      SourceVectors,
    },
}

/// A subobject at a byte offset from the start of the initialized object,
/// with its type qualified by its containers' qualifiers (§6.7.3p8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Subobject {
    pub(crate) offset: u64,
    pub(crate) ty:     TypeId,
}

/// The bits of a bit-field member, from its subobject's byte offset.
/// C99: §6.7.2.1 paragraph 10, p. 102; PDF p. 114.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BitRange {
    pub(crate) bit_offset: u32,
    pub(crate) width:      u32,
}

/// An expression of one initializer occurrence whose value an operation
/// stores. C11 §6.7.9p23 leaves the order of these evaluations unspecified;
/// lowering evaluates each at its first store, in plan order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InitValue<'tu> {
    pub(crate) expression: &'tu Expression<'tu>,
    /// A range stores the value into more than one subobject, so lowering
    /// keeps the converted value instead of evaluating it again.
    pub(crate) repeated:   bool,
}

/// Index of an [`InitValue`] in its plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct InitValueId(pub(crate) u32);

/// The member each union has selected as a plan's operations are replayed,
/// by the union's offset and type, which tells nested unions at one offset
/// apart: a later [`InitOperation::Select`] of another member replaces the
/// union's bytes, and an [`InitOperation::Copy`] forgets the selections
/// inside the subobject it replaces (§6.7.8p19). Lowering replays a plan
/// with it, and semantic analysis resolves a flexible array member's extent.
///
/// A selection is found by its offset and type at once, however many
/// unions of other types begin at the offset. The unions with a selection
/// are also listed by offset, so that forgetting those a copy replaces
/// looks at no more offsets than the copy has bytes or the store has
/// offsets with a selection: a copy of a small union after many selections
/// elsewhere costs little.
pub(crate) struct UnionSelections<'a> {
    /// The selected member of each union, by its offset and type index.
    members:   ArenaMap<'a, (u64, usize), u32>,
    /// The type indices of the unions at each offset that have a selection.
    by_offset: ArenaMap<'a, u64, ArenaVec<'a, usize>>,
    arena:     &'a Bump,
    /// Selections looked at, for the scaling tests.
    #[cfg(test)]
    looked_at: usize,
}

impl<'a> UnionSelections<'a> {
    pub(crate) fn new_in(arena: &'a Bump) -> Self {
        Self {
            members: ArenaMap::with_hasher_in(FxBuildHasher, arena),
            by_offset: ArenaMap::with_hasher_in(FxBuildHasher, arena),
            arena,
            #[cfg(test)]
            looked_at: 0,
        }
    }

    /// Member `member` of the union of type `union` (its index) at `offset`
    /// is selected; returns the member selected before, if any.
    pub(crate) fn select(&mut self, offset: u64, union: usize, member: u32) -> Option<u32> {
        #[cfg(test)]
        {
            self.looked_at += 1;
        }
        match self.members.entry((offset, union)) {
            | Entry::Occupied(mut selected) => Some(std::mem::replace(selected.get_mut(), member)),
            | Entry::Vacant(entry) => {
                _ = entry.insert(member);
                let arena = self.arena;
                self.by_offset
                    .entry(offset)
                    .or_insert_with(|| ArenaVec::new_in(arena))
                    .push(union);
                None
            },
        }
    }

    /// A copy replaces the bytes `start..end`: forgets the selections of
    /// the unions there, but for those whose type is among `enclosing`, the
    /// unions the copied subobject is a member of, which begin where it
    /// does. Returns the selections and offsets it looked at, for the
    /// scaling tests.
    pub(crate) fn forget(&mut self, start: u64, end: u64, enclosing: &[TypeId]) -> usize {
        let members = &mut self.members;
        let mut keep = |offset: u64, unions: &mut ArenaVec<'_, usize>| {
            unions.retain(|&ty| {
                let kept = enclosing.iter().any(|union| union.index == ty);
                if !kept {
                    _ = members.remove(&(offset, ty));
                }
                kept
            });
        };
        let bytes = end.saturating_sub(start);
        if bytes <= self.by_offset.len() as u64 {
            let mut work = 0;
            for offset in start..end {
                work += 1;
                if let Some(unions) = self.by_offset.get_mut(&offset) {
                    work += unions.len();
                    keep(offset, unions);
                    if unions.is_empty() {
                        drop(self.by_offset.remove(&offset));
                    }
                }
            }
            return work;
        }
        let mut work = 0;
        self.by_offset.retain(|&offset, unions| {
            work += 1;
            if (start..end).contains(&offset) {
                work += unions.len();
                keep(offset, unions);
            }
            !unions.is_empty()
        });
        work
    }

    /// Whether a union in `start..end` has a selected member.
    pub(crate) fn any_within(&self, start: u64, end: u64) -> bool {
        if end.saturating_sub(start) <= self.by_offset.len() as u64 {
            (start..end).any(|offset| self.by_offset.contains_key(&offset))
        } else {
            self.by_offset
                .keys()
                .any(|offset| (start..end).contains(offset))
        }
    }

    /// The selections [`Self::select`] has looked at, for the scaling
    /// tests.
    #[cfg(test)]
    pub(crate) fn looked_at(&self) -> usize {
        self.looked_at
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Each selected member, with its union's offset and type index.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (u64, usize, u32)> + '_ {
        self.members
            .iter()
            .map(|(&(offset, union), &member)| (offset, union, member))
    }
}
