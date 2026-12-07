//! The extent an initializer gives a flexible array member, read from its
//! finished plan. The checker only says where the plan touches the end of
//! the object ([`TailStep`]); which of those initializers still holds once
//! the later ones have overridden the earlier ones (§6.7.8p19) is decided
//! here, in plan order, so that a replaced union member, a list written
//! again for the structure and a repeated designator all discard the
//! member's bytes the same way.
//!
//! For `union { struct A a; int n; } u = { .a = { 1, "abc" }, .n = 2 }` the
//! steps are the brace pairs of `u` and `a`, the string that fills `a.s`,
//! and the selection of `n`, which replaces `a`: the string's destination
//! becomes an array of no elements, and the object ends where the union
//! does.
//!
//! C99: §6.7.8 paragraphs 17 and 19, pp. 126-127; PDF pp. 138-139;
//! §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
//! GNU extension: GCC manual, "Arrays of Length Zero".
//! <https://gcc.gnu.org/onlinedocs/gcc/Zero-Length.html>

use super::PlanBuilder;
use crate::{
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            Analyzer,
            FlexibleArray,
            InitOperation,
            types::{
                ArrayBound,
                TagKind,
                TypeId,
                TypeKind,
            },
        },
    },
    util::bump::ArenaVec,
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// The flexible array member `plan` leaves initialized, with the bytes
    /// the plan writes for it, once the destination of each list or string
    /// for such a member has its type: the extent of the one that holds at
    /// the end, and no elements for one a later initializer replaced, which
    /// then stores nothing. `Err` after reporting an extent too large for an
    /// object, at `source`.
    ///
    /// A step that replaces a subobject ending the object replaces the
    /// member it holds, bytes past the subobject's own size included. A
    /// union's member is replaced when another is selected, as lowering
    /// replays the plan's selections.
    /// C99: §6.7.8 paragraph 19, p. 127; PDF p. 139.
    pub(in super::super) fn resolve_flexible(
        &mut self,
        plan: &mut PlanBuilder<'tu, 's>,
        source: SourceVectors,
    ) -> Result<Option<FlexibleArray>, ()> {
        if !plan.fills {
            return Ok(None);
        }
        // Each union's selected member, by its offset and type.
        let mut selected: ArenaVec<'_, ((u64, usize), u32)> = ArenaVec::new_in(self.scratch);
        let mut live: Option<Filled> = None;
        // Where the bytes end that elements stored one by one, which no
        // retyped destination withholds.
        let mut stored = 0_u64;
        for position in 0..plan.tail.len() {
            let next = match plan.tail[position] {
                | TailStep::Replace(operation) => {
                    let replaces = match plan.operations[operation as usize] {
                        | InitOperation::Select {
                            destination,
                            member,
                            ..
                        } => {
                            let union = (destination.offset, destination.ty.index);
                            match selected.iter_mut().find(|(at, _)| *at == union) {
                                | Some((_, previous)) =>
                                    std::mem::replace(previous, member) != member,
                                | None => {
                                    selected.push((union, member));
                                    false
                                },
                            }
                        },
                        | InitOperation::Copy {
                            destination,
                            enclosing_unions,
                            ..
                        } => {
                            // The copy forgets the members selected inside it.
                            let size = self.types.layout(destination.ty).map_or(0, |l| l.size);
                            let end = destination.offset.saturating_add(size);
                            selected.retain(|&((at, ty), _)| {
                                at < destination.offset
                                    || at >= end
                                    || enclosing_unions.iter().any(|union| union.index == ty)
                            });
                            true
                        },
                        | _ => true,
                    };
                    if !replaces {
                        continue;
                    }
                    None
                },
                | TailStep::Fill { operation, extent } => {
                    let (InitOperation::Zero { destination, .. }
                    | InitOperation::String { destination, .. }) =
                        plan.operations[operation as usize]
                    else {
                        continue;
                    };
                    let TypeKind::Array(element, _) = self.types.nodes[destination.ty.index] else {
                        continue;
                    };
                    Some(Filled {
                        offset: destination.offset,
                        element,
                        extent,
                        fill: Some(operation),
                        stores: false,
                    })
                },
                | TailStep::Element {
                    offset,
                    element,
                    extent,
                } => {
                    let size = self.types.layout(element).map_or(0, |layout| layout.size);
                    stored = stored.max(offset.saturating_add(extent.saturating_mul(size)));
                    if let Some(member) = &mut live
                        && member.offset == offset
                    {
                        member.extent = member.extent.max(extent);
                        member.stores = true;
                        continue;
                    }
                    Some(Filled {
                        offset,
                        element,
                        extent,
                        fill: None,
                        stores: true,
                    })
                },
            };
            if let Some(replaced) = std::mem::replace(&mut live, next) {
                // Elements stored one by one stay in the plan. A list or
                // string for the same member covers them; nothing else
                // replaces the member they belong to, the object's own.
                if replaced.stores && live.is_none_or(|next| next.offset != replaced.offset) {
                    plan.invalidate();
                    return Ok(None);
                }
                if let Some(fill) = replaced.fill {
                    self.retype_fill(plan, fill, replaced.element, 0);
                }
            }
        }
        let Some(member) = live else {
            return Ok(None);
        };
        // The last list or string also replaces the elements written before
        // it, beyond its own extent, which the object's size then cuts off.
        let size = self.types.layout(member.element).map_or(0, |l| l.size);
        let covered = match stored.checked_sub(member.offset) {
            | Some(bytes) if size > 0 => bytes.div_ceil(size),
            | _ => 0,
        };
        let cleared = member.extent.max(covered);
        if cleared > 0 && !self.validate_array_size(member.element, i128::from(cleared), source) {
            return Err(());
        }
        if let Some(fill) = member.fill {
            self.retype_fill(plan, fill, member.element, cleared);
        }
        let end = member.offset.saturating_add(cleared.saturating_mul(size));
        Ok(Some(FlexibleArray {
            completed: self.types.intern(TypeKind::Array(
                member.element,
                ArrayBound::Constant(member.extent),
            )),
            offset:    member.offset,
            written:   stored.max(end),
        }))
    }

    /// Whether nothing follows subobject `index` of `container` inside it:
    /// a structure's last member, or any member of a union. An array's
    /// element never counts, so that no array holds a structure whose
    /// flexible array member an initializer fills.
    /// C99: §6.7.2.1 paragraphs 13-14 and 16, p. 103; PDF p. 115.
    pub(in super::super) fn ends_container(&self, container: TypeId, index: u64) -> bool {
        let TypeKind::Tag(id) = self.types.nodes[container.index] else {
            return false;
        };
        let tag = &self.types.tags[id];
        match tag.kind {
            | TagKind::Struct => u64::try_from(tag.members.get().len())
                .is_ok_and(|members| index.checked_add(1) == Some(members)),
            | TagKind::Union => true,
            | TagKind::Enum => false,
        }
    }

    /// Gives the list or string `fill` for a flexible array member of
    /// `element`s the destination type of `extent` elements, qualified as
    /// the checker qualified it.
    fn retype_fill(
        &mut self,
        plan: &mut PlanBuilder<'tu, 's>,
        fill: u32,
        element: TypeId,
        extent: u64,
    ) {
        let array = self
            .types
            .intern(TypeKind::Array(element, ArrayBound::Constant(extent)));
        if let InitOperation::Zero { destination, .. } | InitOperation::String { destination, .. } =
            &mut plan.operations[fill as usize]
        {
            destination.ty = array.qualified(destination.ty.qualifiers);
        }
    }
}

impl PlanBuilder<'_, '_> {
    /// An element initializes the first `extent` elements, of type
    /// `element`, of the flexible array member at `offset`: brace elision
    /// or the member's own list reached them. No array holds the member, so
    /// every open range designator is inside it and leaves `offset` alone.
    pub(in super::super) fn flexible_element(&mut self, offset: u64, element: TypeId, extent: u64) {
        self.fills = true;
        self.tail.push(TailStep::Element {
            offset,
            element,
            extent,
        });
    }

    /// `operation` replaces a subobject, which ends the object if
    /// `trailing`.
    pub(super) fn replaces(&mut self, operation: u32, trailing: bool) {
        if trailing {
            self.tail.push(TailStep::Replace(operation));
        }
    }
}

/// A step of an initializer that decides which bytes a flexible array member
/// holds once every initializer has overridden the ones before it.
/// C99: §6.7.8 paragraph 19, p. 127; PDF p. 139.
#[derive(Clone, Copy)]
pub(super) enum TailStep {
    /// The operation replaces a subobject that ends the object: a brace
    /// pair's `Zero`, a `Copy`, or the `Select` of a union's member, which
    /// replaces when the member changes.
    Replace(u32),
    /// The operation, a `Zero` or a `String`, initializes a whole flexible
    /// array member, a string with `extent` elements.
    Fill { operation: u32, extent: u64 },
    /// An element initializes the first `extent` elements, of type
    /// `element`, of the flexible array member at `offset`.
    Element {
        offset:  u64,
        element: TypeId,
        extent:  u64,
    },
}

/// A flexible array member as the steps so far leave it: where it begins,
/// its element type and extent, the list or string that initializes it
/// whole, and whether elements were stored into it one by one.
#[derive(Clone, Copy)]
struct Filled {
    offset:  u64,
    element: TypeId,
    extent:  u64,
    fill:    Option<u32>,
    stores:  bool,
}
