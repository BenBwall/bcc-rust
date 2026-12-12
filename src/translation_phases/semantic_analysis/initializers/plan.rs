//! Building the retained placement plan while the current-object checker
//! runs. The checker reports each placement decision as it makes it; this
//! builder records it as an [`InitOperation`] at the subobject's absolute
//! offset, wraps the operations of a GNU range element in a
//! [`InitOperation::Repeat`] stored at the range's first element, and closes
//! each brace pair's zero scope when its list ends. Nothing here chooses a
//! subobject: the checker's cursors do.
//!
//! C99: §6.7.8 paragraphs 17-22, pp. 126-127; PDF pp. 138-139.
//! GNU extension: GCC manual, "Designated Initializers" (ranges).
//! <https://gcc.gnu.org/onlinedocs/gcc/Designated-Inits.html>

mod flexible;

use flexible::TailStep;

use super::super::{
    Analyzer,
    BitRange,
    InitOperation,
    InitValue,
    InitValueId,
    InitializerPlan,
    Subobject,
    cl_warnings::ClTarget,
    types::{
        TagKind,
        TypeId,
        TypeKind,
    },
};
use crate::{
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::TypeQualifiers,
            syntax::Expression,
        },
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The operations of one initializer, before it is accepted.
pub(super) struct PlanBuilder<'tu, 's> {
    operations:   ArenaVec<'s, InitOperation<'tu>>,
    values:       ArenaVec<'s, InitValue<'tu>>,
    /// Open range repeats: the operation, its offset adjustment and whether
    /// it has more than one element.
    repeats:      ArenaVec<'s, (u32, u64, bool)>,
    /// Bytes from the subobjects the checker's cursors are at, the last
    /// element of each open range, to the first, where operations are stored.
    shift:        u64,
    /// Open repeats with more than one element.
    repeating:    u32,
    /// Operations whose destination is the root array of unknown size; their
    /// type is completed when the checker has seen every element.
    root_patches: ArenaVec<'s, u32>,
    /// What the operations do to the object's end and to a flexible array
    /// member there, in their order ([`Analyzer::resolve_flexible`]).
    tail:         ArenaVec<'s, TailStep>,
    /// Whether an operation fills a flexible array member.
    fills:        bool,
    valid:        bool,
}

/// Where an initializer of an array of unknown size stores its elements:
/// into the root object, into a flexible array member the initializer may
/// fill (a string of `extent` elements, or a list), or nowhere, for an empty
/// list of another flexible array member.
/// GNU extension: GCC manual, "Arrays of Length Zero".
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Completion {
    Complete,
    Root,
    Flexible,
    Skip,
}

impl<'tu, 's> PlanBuilder<'tu, 's> {
    /// The scope index of an operation outside any brace pair: a braced
    /// scalar's.
    pub(super) const NO_SCOPE: u32 = u32::MAX;

    pub(super) fn new_in(scratch: &'s Bump) -> Self {
        Self {
            operations:   ArenaVec::new_in(scratch),
            values:       ArenaVec::new_in(scratch),
            repeats:      ArenaVec::new_in(scratch),
            shift:        0,
            repeating:    0,
            root_patches: ArenaVec::new_in(scratch),
            tail:         ArenaVec::new_in(scratch),
            fills:        false,
            valid:        true,
        }
    }

    /// Forgets the previous initializer's operations, keeping the storage's
    /// capacity for the next.
    pub(super) fn reset(&mut self) {
        self.operations.clear();
        self.values.clear();
        self.repeats.clear();
        self.shift = 0;
        self.repeating = 0;
        self.root_patches.clear();
        self.tail.clear();
        self.fills = false;
        self.valid = true;
    }

    /// A brace pair initializes the aggregate at `destination`, which ends
    /// the object if `trailing`; returns its scope, or [`Self::NO_SCOPE`]
    /// for an empty list that stores nothing.
    pub(super) fn zero(
        &mut self,
        destination: Subobject,
        completion: Completion,
        trailing: bool,
        source: SourceVectors,
    ) -> u32 {
        if completion == Completion::Skip {
            return Self::NO_SCOPE;
        }
        let destination = self.at(destination);
        let operation = self.push_completed(
            InitOperation::Zero {
                destination,
                end: u32::MAX,
                source,
            },
            completion,
        );
        if completion == Completion::Flexible {
            self.fills = true;
            self.tail.push(TailStep::Fill {
                operation,
                extent: 0,
            });
        } else {
            self.replaces(operation, trailing);
        }
        operation
    }

    /// The brace pair whose scope is `zero` has no more elements.
    pub(super) fn close_zero(&mut self, zero: u32) {
        let length = self.length();
        if let Some(InitOperation::Zero { end, .. }) = self.operations.get_mut(zero as usize) {
            *end = length;
        }
    }

    /// An element enters member `member` of the union at `destination`,
    /// which ends the object if `trailing`.
    pub(super) fn select(
        &mut self,
        destination: Subobject,
        member: u64,
        scope: u32,
        trailing: bool,
        source: SourceVectors,
    ) {
        let destination = self.at(destination);
        let Ok(member) = u32::try_from(member) else {
            self.valid = false;
            return;
        };
        let operation = self.push(InitOperation::Select {
            destination,
            member,
            scope,
            source,
        });
        self.replaces(operation, trailing);
    }

    pub(super) fn store(
        &mut self,
        expression: &'tu Expression<'tu>,
        destination: Subobject,
        bit_field: Option<BitRange>,
        reverse: bool,
        source: SourceVectors,
    ) {
        let value = self.value(expression);
        let destination = self.at(destination);
        _ = self.push(InitOperation::Store {
            value,
            destination,
            bit_field,
            reverse,
            source,
        });
    }

    /// An expression initializes the whole structure or union at
    /// `destination`, which ends the object if `trailing`.
    pub(super) fn copy(
        &mut self,
        expression: &'tu Expression<'tu>,
        destination: Subobject,
        enclosing_unions: &'tu [TypeId],
        trailing: bool,
    ) {
        let value = self.value(expression);
        let destination = self.at(destination);
        let operation = self.push(InitOperation::Copy {
            value,
            destination,
            enclosing_unions,
        });
        self.replaces(operation, trailing);
    }

    /// A string literal of `extent` elements, its terminator included,
    /// initializes the array at `destination`.
    pub(super) fn string(
        &mut self,
        literal: &'tu Expression<'tu>,
        destination: Subobject,
        completion: Completion,
        extent: u64,
    ) {
        if completion == Completion::Skip {
            return;
        }
        let destination = self.at(destination);
        let operation = self.push_completed(
            InitOperation::String {
                literal,
                destination,
            },
            completion,
        );
        if completion == Completion::Flexible {
            self.fills = true;
            self.tail.push(TailStep::Fill { operation, extent });
        }
    }

    pub(super) fn empty_scalar(
        &mut self,
        destination: Subobject,
        bit_field: bool,
        source: SourceVectors,
    ) {
        let destination = self.at(destination);
        _ = self.push(InitOperation::EmptyScalar {
            destination,
            bit_field,
            source,
        });
    }

    pub(super) fn unmodeled(&mut self, destination: Subobject, source: SourceVectors) {
        let destination = self.at(destination);
        _ = self.push(InitOperation::Unmodeled {
            destination,
            source,
        });
    }

    /// A range designator selects elements `lower..=upper` of an array whose
    /// elements are `stride` bytes; the checker's cursor is at `upper`. The
    /// element's operations follow until [`Self::close_repeats`].
    pub(super) fn open_repeat(&mut self, lower: u64, upper: u64, stride: u64) {
        let Some(delta) = (upper - lower).checked_mul(stride) else {
            self.valid = false;
            return;
        };
        let count = upper - lower + 1;
        let index = self.push(InitOperation::Repeat {
            count,
            stride,
            length: 0,
        });
        self.shift += delta;
        self.repeating += u32::from(count > 1);
        self.repeats.push((index, delta, count > 1));
    }

    /// Ends the innermost `count` repeats: the element that opened them has
    /// been checked.
    pub(super) fn close_repeats(&mut self, count: u32) {
        for _ in 0..count {
            let Some((index, delta, repeated)) = self.repeats.pop() else {
                return;
            };
            let length = self.length() - index - 1;
            if let InitOperation::Repeat { length: run, .. } = &mut self.operations[index as usize]
            {
                *run = length;
            }
            self.shift -= delta;
            self.repeating -= u32::from(repeated);
        }
    }

    /// Analysis cannot describe this initializer's placement; no plan is
    /// retained, and the object is not lowered.
    pub(super) fn invalidate(&mut self) {
        self.valid = false;
    }

    /// Completes the operations' types and copies the plan into `tu`: an
    /// array of unknown size gets `root`, the object's completed type. A
    /// flexible array member's operations have theirs already
    /// ([`Analyzer::resolve_flexible`]).
    pub(super) fn finish(&mut self, tu: &'tu Bump, root: TypeId) -> Option<InitializerPlan<'tu>> {
        if !self.valid {
            return None;
        }
        let operations = &mut self.operations;
        for &index in &self.root_patches {
            if let InitOperation::Zero { destination, .. }
            | InitOperation::String { destination, .. } = &mut operations[index as usize]
            {
                destination.ty = root;
            }
        }
        let mut retained = ArenaVec::with_capacity_in(operations.len(), tu);
        retained.extend(operations.iter().copied());
        let mut values = ArenaVec::with_capacity_in(self.values.len(), tu);
        values.extend(self.values.iter().copied());
        Some(InitializerPlan {
            ty:         root,
            operations: retained.leak(),
            values:     values.leak(),
        })
    }

    fn value(&mut self, expression: &'tu Expression<'tu>) -> InitValueId {
        let id = InitValueId(u32::try_from(self.values.len()).unwrap_or_else(|_| {
            self.valid = false;
            0
        }));
        self.values.push(InitValue {
            expression,
            repeated: self.repeating > 0,
        });
        id
    }

    /// `destination` at the first element of every open range.
    fn at(&mut self, destination: Subobject) -> Subobject {
        match destination.offset.checked_sub(self.shift) {
            | Some(offset) => Subobject {
                offset,
                ..destination
            },
            | None => {
                self.valid = false;
                destination
            },
        }
    }

    fn push_completed(&mut self, operation: InitOperation<'tu>, completion: Completion) -> u32 {
        let index = self.push(operation);
        if completion == Completion::Root {
            self.root_patches.push(index);
        }
        index
    }

    fn push(&mut self, operation: InitOperation<'tu>) -> u32 {
        let index = self.length();
        if index == u32::MAX {
            self.valid = false;
        }
        self.operations.push(operation);
        index
    }

    fn length(&self) -> u32 {
        u32::try_from(self.operations.len()).unwrap_or(u32::MAX)
    }
}

/// Where the checker's current subobject or list object is in the plan.
/// C99: §6.7.3 paragraph 8, p. 109; PDF p. 121 (a subobject has its
/// containers' qualifiers).
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent facts of the subobject's place: a flexible array member the initializer \
              fills, below a subobject of no size, at the end of the object, in its container's \
              own list; none is a state transition."
)]
pub(super) struct Site<'s> {
    /// Absolute byte offset, at the checker's position: the last element of
    /// an open range.
    pub(super) offset:        u64,
    /// The qualifiers of the subobject's containers.
    pub(super) qualifiers:    TypeQualifiers,
    pub(super) bits:          Option<BitRange>,
    /// The subobject's container stores its scalars in reverse byte order
    /// ([`Container::reverse`]).
    pub(super) reverse:       bool,
    /// The unions containing the subobject.
    pub(super) unions:        Option<&'s UnionLink<'s>>,
    /// The element that initializes the subobject.
    pub(super) source:        SourceVectors,
    /// Inside a braced scalar, the outer brace pair's element.
    pub(super) scalar_source: Option<SourceVectors>,
    /// The subobject is a flexible array member the initializer may fill:
    /// the object's own or, under GCC's rules, a nested one a string fills.
    pub(super) own_flexible:  bool,
    /// A subobject on the path from the object to this one, this one
    /// included, has no size ([`Container::empty`]); never for the object
    /// or its own flexible array member.
    pub(super) empty:         bool,
    /// Nothing of the object follows the subobject
    /// ([`Analyzer::ends_container`]).
    pub(super) trailing:      bool,
    /// The element is in a brace-enclosed list written for the subobject's
    /// container, not one brace elision or a designator reached inside
    /// ([`Analyzer::initializer_conversion`]).
    /// C99: §6.7.8p20, p. 127; PDF p. 139.
    pub(super) braced:        bool,
    /// Clang's context location for the element's conversion: where the
    /// list it belongs to begins.
    pub(super) context:       SourceVectors,
    /// The declaration whose written type `cl` names as the subobject's.
    pub(super) cl_target:     ClTarget,
}

impl Site<'_> {
    pub(super) fn root(source: SourceVectors) -> Self {
        Self {
            offset: 0,
            qualifiers: TypeQualifiers::empty(),
            bits: None,
            reverse: false,
            unions: None,
            source,
            scalar_source: None,
            own_flexible: false,
            empty: false,
            trailing: true,
            braced: false,
            context: SourceVectors::default(),
            cl_target: ClTarget::Unknown,
        }
    }

    /// The elements a string of `extent` elements fills at the subobject:
    /// none for a nested flexible array member below a subobject of no
    /// size, whose string GCC emits none of ([`Container::empty`]).
    pub(super) fn string_extent(&self, extent: u64) -> u64 {
        if self.own_flexible && self.empty {
            0
        } else {
            extent
        }
    }

    pub(super) fn destination(&self, ty: TypeId) -> Subobject {
        Subobject {
            offset: self.offset,
            ty:     ty.qualified(self.qualifiers),
        }
    }
}

/// A container of the current subobject that is a union, innermost first.
#[derive(Clone, Copy)]
pub(super) struct UnionLink<'s> {
    pub(super) ty:   TypeId,
    pub(super) next: Option<&'s UnionLink<'s>>,
}

/// A container's position in the plan: its absolute offset, its qualifiers
/// with its containers', the unions among it and its containers, whether
/// nothing of the object follows it, and whether it lies in a subobject of
/// no size.
#[derive(Clone, Copy)]
pub(super) struct Container<'s> {
    pub(super) offset:     u64,
    pub(super) qualifiers: TypeQualifiers,
    pub(super) unions:     Option<&'s UnionLink<'s>>,
    pub(super) cl_target:  ClTarget,
    pub(super) trailing:   bool,
    /// A subobject on the path from the object to the container, the
    /// container included, has no size. GCC emits no bytes for a subobject
    /// of size zero (`output_constant` in `varasm.cc`), so a string for a
    /// nested flexible array member inside one is dropped: in
    /// `struct O { char h; struct S { char z[0]; char a[]; } s; } x =
    /// { .h = 1, .s.a = "abc" };` GCC's `x` is the one byte of `h`.
    /// GNU extension: GCC manual, "Arrays of Length Zero".
    pub(super) empty:      bool,
    /// GCC's `scalar_storage_order`: the container is a record in reverse
    /// storage order, or an array member of one however deeply nested in
    /// arrays, so its scalar subobjects are stored with their bytes
    /// reversed (`attributes/storage_order.rs`).
    pub(super) reverse:    bool,
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// The plan position of an aggregate of type `ty` at `site`, as the
    /// container of its own subobjects.
    pub(super) fn plan_container(&self, site: &Site<'s>, ty: TypeId) -> Container<'s> {
        let qualifiers = ty.qualifiers | site.qualifiers;
        Container {
            offset: site.offset,
            qualifiers,
            unions: self.union_link(ty.qualified(site.qualifiers), site.unions),
            cl_target: site.cl_target,
            trailing: site.trailing,
            empty: site.empty,
            reverse: self.container_reverse(ty, site.reverse),
        }
    }

    /// Whether a container of type `ty` stores its scalars in reverse byte
    /// order, in a container that does if `outer`: a record has its own
    /// order, and an array its container's.
    fn container_reverse(&self, ty: TypeId, outer: bool) -> bool {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum =>
                self.types.tags[id].reverse_storage.get(),
            | _ => outer,
        }
    }

    /// Whether an initializer stores the scalar of type `ty` at `site` with
    /// its bytes reversed.
    pub(super) fn reverse_store(&self, site: &Site<'s>, ty: TypeId) -> bool {
        site.reverse && self.reverses_scalar(ty)
    }

    /// The plan position of subobject `index` of `container`, whose own type
    /// is `child`, as a container in turn; `None` if its offset overflows.
    pub(super) fn plan_child(
        &self,
        container: TypeId,
        at: &Container<'s>,
        index: u64,
        child: TypeId,
    ) -> Option<Container<'s>> {
        let (offset, _) = self.subobject_position(container, index)?;
        Some(Container {
            offset:     at.offset.checked_add(offset)?,
            qualifiers: child.qualifiers | at.qualifiers,
            unions:     self.union_link(child.qualified(at.qualifiers), at.unions),
            cl_target:  self.cl_subobject(container, at.cl_target, index),
            trailing:   at.trailing && self.ends_container(container, index),
            empty:      at.empty
                || self
                    .types
                    .layout(child)
                    .is_some_and(|layout| layout.size == 0),
            reverse:    self.container_reverse(child, at.reverse),
        })
    }

    /// The site of subobject `index` of `container` at `at`.
    pub(super) fn plan_site(
        &self,
        container: TypeId,
        at: &Container<'s>,
        index: u64,
        source: SourceVectors,
    ) -> Option<Site<'s>> {
        let (offset, bits) = self.subobject_position(container, index)?;
        Some(Site {
            offset: at.offset.checked_add(offset)?,
            qualifiers: at.qualifiers,
            bits,
            reverse: at.reverse,
            unions: at.unions,
            source,
            scalar_source: None,
            own_flexible: false,
            empty: at.empty
                || self
                    .subobject(container, index)
                    .and_then(|child| self.types.layout(child))
                    .is_some_and(|layout| layout.size == 0),
            trailing: at.trailing && self.ends_container(container, index),
            braced: false,
            context: SourceVectors::default(),
            cl_target: self.cl_subobject(container, at.cl_target, index),
        })
    }

    /// The site of an initializer's whole object, which names the binding
    /// being initialized, if one is, as `cl`'s target.
    pub(super) fn cl_root_site(&self, source: SourceVectors) -> Site<'s> {
        Site {
            cl_target: self
                .cl_initialized
                .map_or(ClTarget::Unknown, |binding| ClTarget::Binding(binding, 0)),
            ..Site::root(source)
        }
    }

    /// The target of subobject `index` of `container`, whose own is
    /// `target`: an element is one deeper in its array's declaration, and a
    /// named member is its own.
    fn cl_subobject(&self, container: TypeId, target: ClTarget, index: u64) -> ClTarget {
        match self.types.nodes[container.index] {
            | TypeKind::Array(..) => target.element(),
            | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum => self.types.tags[id]
                .members
                .get()
                .get(usize::try_from(index).unwrap_or(usize::MAX))
                .and_then(|member| member.name)
                .map_or(ClTarget::Unknown, |name| ClTarget::Member(id, name.name, 0)),
            | _ => target,
        }
    }

    /// The union types containing a subobject, outermost last, for a copy
    /// into it to keep their selections.
    pub(super) fn enclosing_unions(&self, site: &Site<'s>) -> &'tu [TypeId] {
        let mut unions = ArenaVec::new_in(self.types.tu);
        let mut link = site.unions;
        while let Some(union) = link {
            unions.push(union.ty);
            link = union.next;
        }
        unions.leak()
    }

    /// Whether `ty` is a union type.
    pub(super) fn union_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[ty.index],
            TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Union
        )
    }

    /// The byte offset of subobject `index` in `container` and, for a
    /// bit-field member, its bits: an element's index times the element
    /// size, a member's offset, or zero for a braced scalar.
    /// C99: §6.7.2.1 paragraphs 10-13, pp. 102-103; PDF pp. 114-115.
    fn subobject_position(&self, container: TypeId, index: u64) -> Option<(u64, Option<BitRange>)> {
        match self.types.nodes[container.index] {
            | TypeKind::Array(element, _) | TypeKind::Vector { element, .. } =>
                Some((index.checked_mul(self.types.layout(element)?.size)?, None)),
            | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum => {
                let member = self.types.tags[id]
                    .members
                    .get()
                    .get(usize::try_from(index).ok()?)?;
                Some((
                    member.offset,
                    member.width.map(|width| BitRange {
                        bit_offset: member.bit_offset,
                        width,
                    }),
                ))
            },
            | _ => Some((0, None)),
        }
    }

    fn union_link(&self, ty: TypeId, next: Option<&'s UnionLink<'s>>) -> Option<&'s UnionLink<'s>> {
        if self.union_type(ty) {
            Some(self.scratch.alloc(UnionLink { ty, next }))
        } else {
            next
        }
    }
}
