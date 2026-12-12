//! Emitting a retained initializer plan as leaves. Semantic analysis chose
//! every subobject; this replays its operations in source order, repeating a
//! range's operations for each of its elements with an explicit cursor, so
//! nothing proportional to a range's extent is retained before emission.
//! A union selection replaces the previously selected member's bytes, which
//! appears as a reset [`Leaf::Zero`] when the member changes; a whole copy
//! replaces the selections inside it with those of its value where a static
//! object's value has known members, and forgets them otherwise. Lowering
//! refuses a destination type it cannot represent where the plan reaches it.
//!
//! A range's first element is replayed as above. When its leaves write one
//! contiguous run of whole bytes whatever the element held before, and
//! selected no union member, every later element would get the same bytes:
//! one [`Leaf::Replicate`] copies the run instead (`replication`), so the
//! leaves of `{ [0 ... 999][0 ... 999] = 0 }` are one store and two
//! replications. Any other range is replayed element by element.
//!
//! C99: §6.7.8 paragraphs 17-21, pp. 126-127; PDF pp. 138-139.
//! GNU extension: GCC manual, "Designated Initializers" (ranges).
//! <https://gcc.gnu.org/onlinedocs/gcc/Designated-Inits.html>

use super::{
    Construct,
    Leaf,
    LoweringError,
    at,
    types::{
        self,
        Repr,
        repr,
    },
};
use crate::{
    float_parsing::LongDouble,
    ir::Type,
    lowering::work::BitFieldBits,
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            Expression,
            ExpressionType,
            UnaryOperator,
        },
        semantic_analysis::{
            InitOperation,
            InitializerPlan,
            Integer,
            SemanticTranslationUnit,
            TypeId,
            TypeKind,
            UnionSelections,
        },
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The stores of `plan`, in source order, as leaves at byte offsets from the
/// object's start, for an object of `storage` duration.
/// C99: §6.7.8 paragraphs 14-19, pp. 126-127; PDF pp. 138-139.
pub(super) fn plan_leaves<'tu, 's>(
    sema: &SemanticTranslationUnit<'tu>,
    plan: &InitializerPlan<'tu>,
    storage: Storage,
    arena: &'s Bump,
) -> Result<ArenaVec<'s, Leaf<'tu>>, LoweringError> {
    // Only a later selection reads what a static copy selects.
    let last_select = plan
        .operations
        .iter()
        .rposition(|operation| matches!(operation, InitOperation::Select { .. }))
        .unwrap_or(0);
    let reach = SelectionReach::new_in(plan.operations, arena);
    replay(sema, plan, storage, (last_select, Some(&reach)), arena).map(|(leaves, _)| leaves)
}

/// [`plan_leaves`], with the member of each union the plan leaves selected.
/// A static copy at an operation before `last_select` records the members
/// its value selects ([`copied_selections`]); one after it leaves them
/// unknown, as no selection reads them, so that its range may still copy
/// its first element. So may a range whose elements no selection of the
/// plan reaches (`reach`); without `reach`, every element's selections are
/// read, as an enclosing plan reads those of a copied compound literal's.
fn replay<'tu, 's>(
    sema: &SemanticTranslationUnit<'tu>,
    plan: &InitializerPlan<'tu>,
    storage: Storage,
    (last_select, reach): (usize, Option<&SelectionReach<'_>>),
    arena: &'s Bump,
) -> Result<(ArenaVec<'s, Leaf<'tu>>, UnionSelections<'s>), LoweringError> {
    let operations = plan.operations;
    let mut leaves = ArenaVec::with_capacity_in(operations.len(), arena);
    // The leaf of each brace pair's zero scope, by operation index.
    let mut scopes = ArenaVec::with_capacity_in(operations.len(), arena);
    scopes.resize(operations.len(), usize::MAX);
    // Brace pairs whose list has not ended: their end and their leaf.
    let mut open: ArenaVec<'_, (usize, usize)> = ArenaVec::new_in(arena);
    let mut repeats: ArenaVec<'_, Repeat> = ArenaVec::new_in(arena);
    let mut selected = UnionSelections::new_in(arena);
    // Union selections, static copies that recorded the members their value
    // selects, and whole copies replayed so far.
    let mut selections = 0_usize;
    let mut recorded_copies = 0_usize;
    let mut copies = 0_usize;
    let mut shift = 0_u64;
    let mut index = 0;
    loop {
        #[cfg(test)]
        STEPS.set(STEPS.get() + 1);
        if let Some(repeat) = repeats.last_mut()
            && index == repeat.end
        {
            close(&mut leaves, &mut open, repeat.open);
            if repeat.position == 0 && repeat.count > 1 {
                let first = Element {
                    leaves:        repeat.leaves,
                    selected:      selections != repeat.selections,
                    copy_selected: recorded_copies != repeat.recorded_copies,
                    copied:        copies != repeat.copies,
                };
                if let Some(rest) = replication(
                    sema,
                    &leaves,
                    first,
                    repeat,
                    (&selected, reach),
                    storage,
                    arena,
                ) {
                    if let Rest::Copied(leaf) = rest {
                        leaves.push(leaf);
                    }
                    shift = repeat.shift;
                    _ = repeats.pop();
                    continue;
                }
            }
            repeat.position += 1;
            if repeat.position < repeat.count {
                shift += repeat.stride;
                index = repeat.start;
            } else {
                shift = repeat.shift;
                _ = repeats.pop();
            }
            continue;
        }
        while let Some(&(end, leaf)) = open.last()
            && end <= index
        {
            set_end(&mut leaves, leaf);
            _ = open.pop();
        }
        let Some(&operation) = operations.get(index) else {
            break;
        };
        index += 1;
        let place = |offset: u64, source: SourceVectors| {
            offset
                .checked_add(shift)
                .ok_or_else(|| LoweringError::unsupported(Construct::Initializer, source))
        };
        // A wide bit-precise integer is a scalar held in memory, and a
        // vector is stored whole by a vector expression.
        let check = |ty: TypeId, source: SourceVectors| {
            repr(&sema.types, ty)
                .map(|representation| {
                    representation.is_scalar()
                        || super::super::wide_bit_int::wide_bit_int(&sema.types, ty).is_some()
                        || super::super::vectors::shape(&sema.types, ty).is_some()
                })
                .map_err(|kind| at(kind, source))
        };
        let size = |ty: TypeId, source: SourceVectors| {
            types::layout(&sema.types, ty)
                .map(|layout| layout.size)
                .map_err(|kind| at(kind, source))
        };
        match operation {
            | InitOperation::Zero {
                destination,
                end,
                source,
            } => {
                _ = check(destination.ty, source)?;
                let leaf = leaves.len();
                leaves.push(Leaf::Zero {
                    offset: place(destination.offset, source)?,
                    size:   size(destination.ty, source)?,
                    ty:     destination.ty,
                    end:    usize::MAX,
                    scope:  leaf,
                });
                scopes[index - 1] = leaf;
                open.push((end as usize, leaf));
            },
            | InitOperation::Select {
                destination,
                member,
                scope,
                source,
            } => {
                let offset = place(destination.offset, source)?;
                selections += 1;
                let previous = selected.select(offset, destination.ty.index, member);
                if previous.is_some_and(|previous| previous != member) {
                    let scope = scopes
                        .get(scope as usize)
                        .copied()
                        .filter(|&scope| scope != usize::MAX)
                        .ok_or_else(|| {
                            LoweringError::missing("a union selection has no brace scope", source)
                        })?;
                    leaves.push(Leaf::Zero {
                        offset,
                        size: size(destination.ty, source)?,
                        ty: destination.ty,
                        end: usize::MAX,
                        scope,
                    });
                }
            },
            | InitOperation::Store {
                value,
                destination,
                bit_field,
                reverse,
                source,
            } => {
                if !check(destination.ty, source)? {
                    return Err(LoweringError::missing(
                        "an initializer stores a value into a non-scalar",
                        source,
                    ));
                }
                // GCC has no reverse access for the x87 extended format;
                // a static object's bytes are reversed whole.
                if reverse
                    && storage != Storage::Static
                    && matches!(
                        repr(&sema.types, destination.ty),
                        Ok(Repr::Float { ty: Type::F80 }
                            | Repr::Complex {
                                component: Type::F80,
                            })
                    )
                {
                    return Err(LoweringError::unsupported(
                        Construct::ReverseStorageOrder,
                        source,
                    ));
                }
                leaves.push(Leaf::Scalar {
                    offset: place(destination.offset, source)?,
                    ty: destination.ty,
                    expression: plan.values[value.0 as usize].expression,
                    value,
                    bit_field: bit_field.map(|bits| BitFieldBits {
                        bit_offset: bits.bit_offset,
                        width: bits.width,
                        reverse,
                    }),
                    reverse,
                });
            },
            | InitOperation::Copy {
                value,
                destination,
                enclosing_unions,
            } => {
                let expression = plan.values[value.0 as usize].expression;
                let source = expression.source_vectors;
                _ = check(destination.ty, source)?;
                let offset = place(destination.offset, source)?;
                let end = offset + size(destination.ty, source)?;
                copies += 1;
                // C99 §6.7.8p19: the copy replaces every member selected
                // inside it; the unions it is a member of keep theirs.
                let work = selected.forget(offset, end, enclosing_unions);
                #[cfg(test)]
                STEPS.set(STEPS.get() + work);
                #[cfg(not(test))]
                {
                    _ = work;
                }
                // A static copy selects the members its constant value does,
                // so a later designator for another member replaces them, as
                // GCC folds the copy into the object's constant. This keeps a
                // range's elements from being copied from its first where a
                // selection may reach them.
                if storage == Storage::Static
                    && index - 1 < last_select
                    && copied_selections(
                        sema,
                        expression,
                        (offset, destination.ty),
                        &mut selected,
                        arena,
                    )?
                {
                    recorded_copies += 1;
                }
                leaves.push(Leaf::Copy {
                    offset,
                    ty: destination.ty,
                    expression,
                    value,
                });
            },
            | InitOperation::String {
                literal,
                destination,
            } => {
                let source = literal.source_vectors;
                _ = check(destination.ty, source)?;
                leaves.push(Leaf::String {
                    ty: destination.ty,
                    offset: place(destination.offset, source)?,
                    size: sema
                        .types
                        .layout(destination.ty)
                        .ok_or_else(|| LoweringError::missing("an array has no size", source))?
                        .size,
                    literal,
                });
            },
            | InitOperation::Repeat {
                count,
                stride,
                length,
            } =>
                if length > 0 && count > 0 {
                    repeats.push(Repeat {
                        start: index,
                        end: index + length as usize,
                        count,
                        stride,
                        position: 0,
                        shift,
                        open: open.len(),
                        leaves: leaves.len(),
                        selections,
                        recorded_copies,
                        copies,
                    });
                } else {
                    index += length as usize;
                },
            | InitOperation::EmptyScalar {
                destination,
                bit_field,
                source,
            } => {
                // C23 (N3220) §6.7.11p11: an empty initializer initializes
                // the scalar as an object with static storage duration is,
                // to zero; it is a brace scope holding nothing but itself.
                // A bit-field's leaf would clear its whole storage unit, so
                // it stays refused.
                if bit_field {
                    return Err(LoweringError::unsupported(Construct::Initializer, source));
                }
                // GCC zero-initializes an atomic structure, union or complex
                // object given `{}` as well, whose representation lowering
                // does not see as a scalar.
                let atomic = matches!(sema.types.kind(destination.ty), TypeKind::Atomic(_));
                if !atomic && !check(destination.ty, source)? {
                    return Err(LoweringError::missing(
                        "an empty scalar initializer names a non-scalar",
                        source,
                    ));
                }
                let leaf = leaves.len();
                leaves.push(Leaf::Zero {
                    offset: place(destination.offset, source)?,
                    size:   size(destination.ty, source)?,
                    ty:     destination.ty,
                    end:    leaf + 1,
                    scope:  leaf,
                });
            },
            | InitOperation::Unmodeled {
                destination,
                source,
            } => {
                _ = check(destination.ty, source)?;
                return Err(LoweringError::missing(
                    "an initializer places a value inside an unmodeled subobject",
                    source,
                ));
            },
        }
    }
    close(&mut leaves, &mut open, 0);
    #[cfg(test)]
    STEPS.set(STEPS.get() + selected.looked_at());
    Ok((leaves, selected))
}

/// Records in `selected` the union members that the value of a static copy,
/// `expression`, selects in the structure or union of type `ty` at `offset`
/// it initializes: those its compound literal's or whole named constant's
/// own initializer leaves selected, or the member a cast to a union type
/// initializes, through nested casts. Nothing is recorded for another
/// value, whose members stay unknown. Returns whether any member was.
///
/// GCC folds a static copy into the object's constant, whose union keeps one
/// member: a later designator for another member replaces the union's bytes
/// as it would replace a braced member's. Clang refuses such an initializer.
/// C99: §6.7.8 paragraphs 17 and 19, pp. 126-127; PDF pp. 138-139.
/// GNU extension: GCC manual, "Compound Literals", "Cast to a Union Type".
/// <https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html>
fn copied_selections<'tu, 's>(
    sema: &SemanticTranslationUnit<'tu>,
    mut expression: &'tu Expression<'tu>,
    (offset, ty): (u64, TypeId),
    selected: &mut UnionSelections<'s>,
    arena: &'s Bump,
) -> Result<bool, LoweringError> {
    let literal = if let Some(place) = sema.named_constant(expression) {
        // A named constant's subobject is left alone: the constant's unions
        // that enclose it are not told apart from those inside it.
        if place.offset != 0 {
            return Ok(false);
        }
        place.initializer
    } else {
        loop {
            expression = match expression.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                | ExpressionType::CompoundLiteral { initializer, .. } => break initializer,
                | ExpressionType::Cast {
                    operand_expression, ..
                } => {
                    // The member semantic analysis chose: under GCC's rules
                    // the first of the operand's type that is no narrower
                    // bit-field, which a bit-field of that type may precede.
                    let Some(index) = sema.union_cast_member(expression) else {
                        return Ok(false);
                    };
                    let Some(member) = sema
                        .types
                        .tag(ty)
                        .zip(usize::try_from(index).ok())
                        .and_then(|(tag, index)| tag.members.get().get(index))
                        .map(|member| member.ty.unqualified())
                    else {
                        return Ok(false);
                    };
                    _ = selected.select(offset, ty.index, index);
                    _ = copied_selections(
                        sema,
                        operand_expression,
                        (offset, member),
                        selected,
                        arena,
                    )?;
                    return Ok(true);
                },
                | _ => return Ok(false),
            };
        }
    };
    let Some(plan) = sema
        .initializers
        .plan(literal)
        .filter(|plan| plan.ty.index == ty.index)
    else {
        return Ok(false);
    };
    let (_, inner) = replay(sema, plan, Storage::Static, (usize::MAX, None), arena)?;
    for (at, union, member) in inner.iter() {
        let at = at.checked_add(offset).ok_or_else(|| {
            LoweringError::unsupported(Construct::Initializer, expression.source_vectors)
        })?;
        _ = selected.select(at, union, member);
    }
    Ok(!inner.is_empty())
}

/// The offsets at which a plan's union selections may select a member: each
/// [`InitOperation::Select`]'s union offset, shifted by every element of the
/// ranges around it. A static copy's recorded members matter to a range
/// only where a selection may compare with them (§6.7.8p19).
struct SelectionReach<'s> {
    /// The first and last offset of each selection, sorted by the first,
    /// with the last raised to the largest last offset so far.
    spans: ArenaVec<'s, (u64, u64)>,
}

impl<'s> SelectionReach<'s> {
    fn new_in(operations: &[InitOperation<'_>], arena: &'s Bump) -> Self {
        let mut spans = ArenaVec::new_in(arena);
        // The open ranges: their end, and how far their later elements
        // together with the ranges around them shift an operation.
        let mut open: ArenaVec<'_, (usize, u64)> = ArenaVec::new_in(arena);
        for (index, operation) in operations.iter().enumerate() {
            while open.last().is_some_and(|&(end, _)| end <= index) {
                _ = open.pop();
            }
            let spread = open.last().map_or(0, |&(_, spread)| spread);
            match *operation {
                | InitOperation::Repeat {
                    count,
                    stride,
                    length,
                } => open.push((
                    index + 1 + length as usize,
                    spread.saturating_add(count.saturating_sub(1).saturating_mul(stride)),
                )),
                | InitOperation::Select { destination, .. } => spans.push((
                    destination.offset,
                    destination.offset.saturating_add(spread),
                )),
                | _ => {},
            }
        }
        spans.sort_unstable();
        let mut last = 0;
        for span in &mut spans {
            last = last.max(span.1);
            span.1 = last;
        }
        Self { spans }
    }

    /// Whether a selection may select a member of a union at an offset in
    /// `start..end`.
    fn any_within(&self, start: u64, end: u64) -> bool {
        let before = self.spans.partition_point(|&(first, _)| first < end);
        before > 0 && self.spans[before - 1].1 >= start
    }
}

/// Where the object an initializer stores into lives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lowering) enum Storage {
    /// Static storage duration: the leaves become bytes and relocations.
    Static,
    /// Automatic storage duration: the leaves become stores.
    Automatic,
}

/// What a range's first element replayed: its first leaf, and whether it
/// selected a union member, recorded the members a static copy's value
/// selects, or copied a whole structure or union.
#[derive(Clone, Copy)]
struct Element {
    leaves:        usize,
    selected:      bool,
    copy_selected: bool,
    copied:        bool,
}

/// The fewest elements an automatic range copies its first element into;
/// a shorter range keeps one store per element.
const AUTOMATIC_REPLICATION: u64 = 16;

/// How a range continues after its first element, whose leaves are
/// `leaves[first.leaves..]`, if not by replaying each later element.
///
/// A range's values are evaluated once (GNU), so each element's leaves write
/// the same values at offsets `stride` apart, inside the element. They give
/// every element the same bytes and relocations, whatever it held before,
/// when:
/// - they select no union member, since a selection resets the member depending
///   on the element's earlier selection, and later selections compare with it;
/// - no selection of the plan reaches the elements if a static copy among them
///   records its value's members, which such a selection would compare with
///   ([`SelectionReach`]);
/// - any whole copy among them, which forgets the selections inside it, finds
///   none recorded in a later element;
/// - they write one run of whole bytes, which includes every byte whose
///   relocations a bit-field store discards.
///
/// The bytes outside the run keep their earlier values in every element. An
/// automatic copy also needs the run to be the whole element, no volatile
/// leaf, and at least [`AUTOMATIC_REPLICATION`] elements.
/// C99: §6.7.8 paragraphs 19 and 21, p. 127; PDF p. 139.
/// GNU extension: GCC manual, "Designated Initializers" (ranges).
fn replication<'tu>(
    sema: &SemanticTranslationUnit<'tu>,
    leaves: &[Leaf<'tu>],
    first: Element,
    repeat: &Repeat,
    (selected, reach): (&UnionSelections<'_>, Option<&SelectionReach<'_>>),
    storage: Storage,
    arena: &Bump,
) -> Option<Rest<'tu>> {
    if first.selected || repeat.count < minimum_count(storage) {
        return None;
    }
    let body = &leaves[first.leaves..];
    // Bit ranges written, bytes whose relocations are discarded, and the
    // extents of earlier copies whose runs are not adjacent.
    let mut runs = ArenaVec::with_capacity_in(body.len(), arena);
    let mut contained = ArenaVec::new_in(arena);
    let mut zero = true;
    for &leaf in body {
        if storage == Storage::Automatic && volatile(sema, leaf.ty()) {
            return None;
        }
        match leaf {
            | Leaf::Replicate {
                offset,
                size,
                stride,
                count,
                zero: copied_zero,
                ..
            } => {
                zero &= copied_zero;
                let end = offset.checked_add(count.checked_mul(stride)?.checked_add(size)?)?;
                if size == stride {
                    runs.push((8 * (offset + size), 8 * end));
                } else {
                    contained.push((8 * (offset + stride), 8 * end));
                }
            },
            | _ => {
                let (start, stop) = leaf.bits(&sema.types).ok()?;
                runs.push((start, stop));
                if let Leaf::Scalar {
                    offset,
                    bit_field: Some(bits),
                    ..
                } = leaf
                {
                    let written = u64::from((bits.bit_offset + bits.width).div_ceil(8));
                    contained.push((8 * offset, 8 * (offset + written)));
                }
                zero &= zero_leaf(sema, leaf);
            },
        }
    }
    runs.retain(|&(start, stop)| start < stop);
    runs.sort_unstable();
    let Some((&(start, mut stop), rest)) = runs.split_first() else {
        return Some(Rest::Unchanged);
    };
    for &(next, end) in rest {
        if next > stop {
            return None;
        }
        stop = stop.max(end);
    }
    let all_inside = contained
        .iter()
        .all(|&(from, to)| from >= start && to <= stop);
    if !all_inside || start % 8 != 0 || stop % 8 != 0 {
        return None;
    }
    let (offset, size, stride) = (start / 8, (stop - start) / 8, repeat.stride);
    if size > stride || (storage == Storage::Automatic && size != stride) {
        return None;
    }
    // The later elements lie between the run's end and the last element's.
    let end = offset.checked_add(repeat.count.checked_mul(stride)?)?;
    if first.copied && selected.any_within(offset + size, end) {
        return None;
    }
    if first.copy_selected && reach.is_none_or(|reach| reach.any_within(offset, end)) {
        return None;
    }
    Some(Rest::Copied(Leaf::Replicate {
        offset,
        size,
        stride,
        count: repeat.count - 1,
        ty: body[0].ty(),
        zero,
    }))
}

/// A range's later elements, when its first element's leaves give them all
/// its bytes.
enum Rest<'tu> {
    /// The first element's leaves write nothing, so neither would theirs.
    Unchanged,
    /// The leaf that copies the first element's bytes into them.
    Copied(Leaf<'tu>),
}

/// Whether a leaf writes only zero bytes: an implicit zero, a scalar
/// integer constant zero converted to an integer, pointer or floating type
/// (positive zero, all of whose bits are zero), or a positive floating zero.
/// C99: §6.6 paragraph 6, p. 95; PDF p. 107; §6.3.1.4 paragraph 2, p. 43;
/// PDF p. 55.
pub(super) fn zero_leaf<'tu>(sema: &SemanticTranslationUnit<'tu>, leaf: Leaf<'tu>) -> bool {
    match leaf {
        | Leaf::Zero { .. } => true,
        | Leaf::Replicate { zero, .. } => zero,
        | Leaf::Scalar { expression, ty, .. } => {
            let Some(info) = sema.expression_info(expression) else {
                return false;
            };
            let integer_zero = info.ice && info.integer.is_some_and(Integer::is_zero);
            // GNU: a hardbool leaf stores the pattern for the truth.
            if let Some(patterns) = sema.types.hardbool(ty) {
                return info.ice
                    && info
                        .integer
                        .is_some_and(|value| patterns.pattern(!value.is_zero()) == 0);
            }
            match repr(&sema.types, ty) {
                | Ok(Repr::Int { .. } | Repr::Bool | Repr::Pointer) => integer_zero,
                | Ok(Repr::Float { .. } | Repr::Complex { .. }) =>
                    integer_zero
                        || info.floating().is_some_and(|value| {
                            value.real == LongDouble::ZERO && value.imag == LongDouble::ZERO
                        }),
                | _ => false,
            }
        },
        | Leaf::String { .. } | Leaf::Copy { .. } => false,
    }
}

/// Whether a leaf's bytes are known without running code: an implicit
/// zero, a copy of earlier such leaves, a string literal, or an arithmetic
/// constant converted to a non-volatile arithmetic type.
/// C99: §6.6 paragraphs 6 and 8, p. 95; PDF p. 107.
pub(super) fn constant_leaf<'tu>(sema: &SemanticTranslationUnit<'tu>, leaf: Leaf<'tu>) -> bool {
    match leaf {
        | Leaf::Zero { .. } | Leaf::Replicate { .. } | Leaf::String { .. } => true,
        | Leaf::Scalar { expression, ty, .. } => {
            let Some(info) = sema.expression_info(expression) else {
                return false;
            };
            let integer = info.ice && info.integer.is_some();
            !volatile(sema, ty)
                && match repr(&sema.types, ty) {
                    | Ok(Repr::Int { .. } | Repr::Bool) => integer,
                    | Ok(Repr::Float { .. } | Repr::Complex { .. }) =>
                        integer || info.floating().is_some(),
                    | _ => false,
                }
        },
        | Leaf::Copy { .. } => false,
    }
}

/// Whether a leaf stores an x87 `f80` value, real or complex.
pub(super) fn x87_leaf<'tu>(sema: &SemanticTranslationUnit<'tu>, leaf: Leaf<'tu>) -> bool {
    matches!(
        leaf,
        Leaf::Scalar { ty, .. } if matches!(
            repr(&sema.types, ty),
            Ok(Repr::Float { ty: Type::F80 } | Repr::Complex { component: Type::F80 })
        )
    )
}

/// Whether `ty` or its array elements are volatile.
/// C99: §6.7.3 paragraphs 6 and 8, p. 109; PDF p. 121.
fn volatile(sema: &SemanticTranslationUnit<'_>, mut ty: TypeId) -> bool {
    loop {
        if types::is_volatile(ty) {
            return true;
        }
        match sema.types.kind(ty) {
            | TypeKind::Array(element, _) => ty = element,
            | _ => return false,
        }
    }
}

/// The fewest elements a range of `storage` copies its first element into.
fn minimum_count(storage: Storage) -> u64 {
    #[cfg(test)]
    if let Some(minimum) = MINIMUM.get() {
        return minimum;
    }
    match storage {
        | Storage::Static => 2,
        | Storage::Automatic => AUTOMATIC_REPLICATION,
    }
}

#[cfg(test)]
thread_local! {
    /// Replay steps on this thread, for the scaling tests.
    #[cfg_attr(
        windows,
        expect(
            clippy::missing_const_for_thread_local,
            reason = "The const initializer still trips the lint in the Windows std expansion."
        )
    )]
    pub(in crate::lowering) static STEPS: std::cell::Cell<usize> = const {
        std::cell::Cell::new(0)
    };
    /// Replaces [`minimum_count`] for both storage durations; `u64::MAX`
    /// replays every element.
    #[cfg_attr(
        windows,
        expect(
            clippy::missing_const_for_thread_local,
            reason = "The const initializer still trips the lint in the Windows std expansion."
        )
    )]
    pub(in crate::lowering) static MINIMUM: std::cell::Cell<Option<u64>> = const {
        std::cell::Cell::new(None)
    };
}

/// A range repeat being emitted: its operations, its elements, and the
/// state to restore after it.
struct Repeat {
    start:           usize,
    end:             usize,
    count:           u64,
    stride:          u64,
    position:        u64,
    /// The shift before the repeat.
    shift:           u64,
    /// The open brace pairs before the repeat.
    open:            usize,
    /// The leaves, union selections, static copies that recorded their
    /// value's selections, and whole copies before the repeat.
    leaves:          usize,
    selections:      usize,
    recorded_copies: usize,
    copies:          usize,
}

/// Ends every brace pair above the first `keep`.
fn close(leaves: &mut [Leaf<'_>], open: &mut ArenaVec<'_, (usize, usize)>, keep: usize) {
    while open.len() > keep {
        let (_, leaf) = open.pop().expect("an open brace pair");
        set_end(leaves, leaf);
    }
}

fn set_end(leaves: &mut [Leaf<'_>], leaf: usize) {
    let length = leaves.len();
    if let Leaf::Zero { end, .. } = &mut leaves[leaf] {
        *end = length;
    }
}
