//! GCC's closest surrounding subobject of a pointer that `&` or an array's
//! decay forms, which `__builtin_object_size` modes 1 and 3 bound the
//! pointer by. Read [`Analyzer::subobject_extent`] first, then
//! [`Analyzer::stands_for_whole`] and [`Analyzer::flexible_array_member`].
//!
//! A member or an element of an array of arrays narrows the object the
//! pointer may reach: `&s.b` designates `s.b`, and the decayed `s.a` (as in
//! `&s.a[3]`) the array `s.a`. GCC keeps the narrowest such subobject
//! (`addr_object_size` in `tree-object-size.cc`), except that a trailing
//! array reached through a pointer may run past its declared bound, as a
//! flexible array member does: under `-fstrict-flex-arrays=N` and a
//! member's `strict_flex_array (N)` the arrays its level admits do, and the
//! complete object then bounds the pointer. A structure whose last member
//! is (or ends in) a C99 flexible array member counts the same way as a
//! member of an enclosing one.
//!
//! GNU extension: GCC manual, "Object Size Checking", `-fstrict-flex-arrays`
//! and "Common Variable Attributes", `strict_flex_array`. C99: §6.2.5
//! paragraph 20, p. 35; PDF p. 47 (members and elements are subobjects);
//! §6.7.2.1 paragraph 16, p. 103; PDF p. 115 (flexible array members).

use super::super::{
    Analyzer,
    BinaryOperator,
    Expression,
    ExpressionType,
    SubobjectExtent,
    TagKind,
    TypeKind,
    UnaryOperator,
    types::ArrayBound,
};
use crate::util::bump::ArenaVec;

/// How a pointer that may narrow its object is formed
/// ([`Analyzer::retain_subobject_extent`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::translation_phases::semantic_analysis) enum Formation {
    /// By `&`.
    Address,
    /// By an array's decay to a pointer to its first element.
    Decay,
    /// By the decay of a subscript's array operand.
    SubscriptBase,
}

/// How an object-size operand forms its pointer
/// ([`Analyzer::formed_pointer`]).
#[derive(Clone, Copy)]
struct Formed {
    /// The closest subobject the address designates, `None` when it
    /// designates its complete object.
    extent:     Option<SubobjectExtent>,
    /// The pointer's offset from the subobject's (or object's) start.
    offset:     Option<i128>,
    /// Whether pointer arithmetic with a nonzero offset applies to the
    /// address, which GCC answers in modes 1 and 3 only when optimizing.
    arithmetic: bool,
}

/// The complete object an lvalue is part of
/// ([`Analyzer::designated_root`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    /// One a pointer points to, which GCC sizes from the pointer, or a
    /// variable length array, sized at run time.
    Pointer,
    /// A declared object (or string literal, compound literal), of this
    /// size when known.
    Declared(Option<u64>),
}

/// Where a step out of unions ends ([`Analyzer::skip_unions`]).
#[derive(Clone, Copy)]
enum Reached<'tu> {
    /// At the object a pointer points to.
    Pointer,
    /// At a member of a structure.
    Member(&'tu Expression<'tu>),
    /// At a declared object or an element, short of any pointer.
    Short,
}

/// One step up from a component towards the object it is part of.
#[derive(Clone, Copy)]
enum Up<'tu> {
    /// The enclosing lvalue: a member's structure or union, an element's
    /// array.
    Within(&'tu Expression<'tu>),
    /// The object a pointer points to (`p->m`, `*p`, `p[i]`), which GCC
    /// calls `pt_var` and sizes from the pointer.
    Pointer,
    /// A declared object, string literal or other complete object of its
    /// own, whose size the declaration gives.
    Declared,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// GCC's answer to `__builtin_object_size (pointer, mode)` or its
    /// dynamic form in the subobject modes 1 and 3, as far as semantic
    /// analysis gives it: the fewer of the bytes left in the closest
    /// subobject ([`Self::subobject_extent`]) and in the complete object
    /// when the operand names a declared object; otherwise `None`, and the
    /// query is deferred to the middle end, where the `subobject` hints
    /// lowering emits find the subobject of a pointer held in a variable.
    /// Without optimization GCC answers no pointer arithmetic on an
    /// address in these modes (`a + 1`), and neither does bcc; with it, a
    /// pointer that moved before its subobject (mode 3) has none of it left
    /// and mode 1 is then unknown.
    /// GNU extension: GCC manual, "Object Size Checking".
    pub(in crate::translation_phases::semantic_analysis) fn gcc_subobject_size(
        &self,
        pointer: &'tu Expression<'tu>,
        mode: u8,
        dynamic: bool,
    ) -> Option<super::super::ObjectSize<'tu>> {
        use super::super::ObjectSize;
        let unknown = ObjectSize::Constant(if mode >= 2 { 0 } else { u64::MAX });
        let formed = self.formed_pointer(pointer);
        let optimized = self.context.configuration.optimization().0;
        if !optimized && formed.is_some_and(|formed| formed.arithmetic) {
            return Some(unknown);
        }
        let whole = self.infer_object_size(pointer, mode & 2, dynamic);
        let formed = formed?;
        let declared = match formed.extent {
            | None => Ok(None),
            | Some(extent) => extent_bytes(extent, mode),
        };
        let Ok(declared) = declared else {
            return Some(unknown);
        };
        let within = |bytes: u64| {
            formed
                .offset
                .map(|offset| (0..=i128::from(bytes)).contains(&offset))
        };
        let ObjectSize::Constant(whole) = whole else {
            // A variable length array's runtime extent answers the whole
            // object; its members are what the program indexes.
            return match (declared, whole) {
                | (_, ObjectSize::Unknown | ObjectSize::Deferred { .. }) => None,
                | (None, whole) => Some(whole),
                | (Some(bytes), whole) => match (within(bytes)?, formed.offset) {
                    // The fewer of the subobject's bytes and the object's,
                    // at run time.
                    | (true, Some(offset)) => Some(
                        whole
                            .capped(super::remaining(bytes, offset))
                            .unwrap_or(ObjectSize::Constant(super::remaining(bytes, offset))),
                    ),
                    // Outside the subobject (`container_of`) the object
                    // answers the most, and none of it is left.
                    | _ if mode < 2 => Some(whole),
                    | _ => Some(ObjectSize::Constant(0)),
                },
            };
        };
        Some(match declared {
            | None => ObjectSize::Constant(whole),
            | Some(bytes) => match (within(bytes)?, formed.offset) {
                | (true, Some(offset)) =>
                    ObjectSize::Constant(super::remaining(bytes, offset).min(whole)),
                | _ if mode < 2 => ObjectSize::Constant(whole),
                | _ => ObjectSize::Constant(0),
            },
        })
    }

    /// GCC's answer in subobject `mode` for an operand the middle end is
    /// not asked about, whose complete object is unknown: the bytes left in
    /// the closest subobject its syntax designates, as GCC trusts the type
    /// of an object reached through a pointer; otherwise unknown.
    /// GNU extension: GCC manual, "Object Size Checking".
    pub(in crate::translation_phases::semantic_analysis) fn gcc_subobject_bound(
        &self,
        pointer: &'tu Expression<'tu>,
        mode: u8,
    ) -> super::super::ObjectSize<'tu> {
        // Without optimization GCC answers no object it reaches through a
        // pointer.
        if !self.context.configuration.optimization().0 {
            return super::super::ObjectSize::Constant(if mode >= 2 { 0 } else { u64::MAX });
        }
        match self.formed_pointer(pointer) {
            | Some(Formed {
                extent: Some(extent),
                offset: Some(offset),
                ..
            }) if !matches!(extent, SubobjectExtent::Widened(_)) =>
                match extent_bytes(extent, mode) {
                    | Ok(Some(bytes)) if (0..=i128::from(bytes)).contains(&offset) =>
                        super::super::ObjectSize::Constant(super::remaining(bytes, offset)),
                    | _ => super::super::ObjectSize::Constant(if mode >= 2 { 0 } else { u64::MAX }),
                },
            | _ => super::super::ObjectSize::Constant(if mode >= 2 { 0 } else { u64::MAX }),
        }
    }

    /// The pointer operand the lvalue `node` dereferences: `p` of `p->m`,
    /// `*p` or `p[i]`.
    fn dereferenced(&self, node: &'tu Expression<'tu>) -> Option<&'tu Expression<'tu>> {
        match node.kind {
            | ExpressionType::IndirectMember {
                base_expression, ..
            }
            | ExpressionType::Unary {
                operator: UnaryOperator::Indirection,
                operand_expression: base_expression,
            } => Some(base_expression),
            | ExpressionType::Binary {
                operator: BinaryOperator::Subscript,
                left_expression,
                right_expression,
            } => {
                let left = self.expression_info(left_expression);
                Some(
                    if matches!(self.types.nodes[left.ty.index], TypeKind::Pointer(_)) {
                        left_expression
                    } else {
                        right_expression
                    },
                )
            },
            | _ => None,
        }
    }

    /// The declared object (or string literal) `pointer` is the address of
    /// or points into, as its syntax shows (through casts when `casts`,
    /// pointer arithmetic, `&`, decay, members and elements of arrays,
    /// never a pointer's value).
    fn declared_base(
        &self,
        pointer: &'tu Expression<'tu>,
        casts: bool,
    ) -> Option<&'tu Expression<'tu>> {
        let mut node = pointer;
        let mut lvalue = false;
        for _ in 0..4096 {
            node = self.selected_designator(node);
            let info = self.expression_info(node);
            if !lvalue && matches!(self.types.nodes[info.ty.index], TypeKind::Array(..)) {
                lvalue = true;
                continue;
            }
            if lvalue {
                match self.up(node) {
                    | Up::Within(outer) => {
                        node = outer;
                        continue;
                    },
                    | Up::Pointer => return None,
                    | Up::Declared =>
                        return matches!(
                            node.kind,
                            ExpressionType::Identifier(_) | ExpressionType::StringLiteral(_)
                        )
                        .then_some(node),
                }
            }
            match node.kind {
                | ExpressionType::Cast {
                    operand_expression, ..
                } if casts => node = operand_expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } => {
                    node = operand_expression;
                    lvalue = true;
                },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Addition | BinaryOperator::Subtraction,
                    left_expression,
                    right_expression,
                } => {
                    let left = self.expression_info(left_expression);
                    node = if matches!(
                        self.types.nodes[left.ty.index],
                        TypeKind::Pointer(_) | TypeKind::Array(..)
                    ) {
                        left_expression
                    } else {
                        right_expression
                    };
                },
                | _ => return None,
            }
        }
        None
    }

    /// How `pointer` forms its address, as far as its syntax shows: from
    /// `&` or an array's decay, through casts and pointer arithmetic, with
    /// the closest subobject the address designates and the pointer's
    /// constant offset from its start (`None` when an offset is a runtime
    /// value). `None` when the pointer is the value of a variable, a call
    /// or anything else whose object only the middle end may know.
    fn formed_pointer(&self, pointer: &'tu Expression<'tu>) -> Option<Formed> {
        let mut node = pointer;
        let mut offset = Some(0_i128);
        let mut arithmetic = false;
        loop {
            node = self.selected_designator(node);
            let info = self.expression_info(node);
            if matches!(self.types.nodes[info.ty.index], TypeKind::Array(..)) {
                return Some(Formed {
                    extent: self.subobject_extent(self.out_of_element(node)),
                    offset,
                    arithmetic,
                });
            }
            match node.kind {
                | ExpressionType::Cast {
                    operand_expression, ..
                } => node = operand_expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } => {
                    let lvalue = self.selected_designator(operand_expression);
                    match lvalue.kind {
                        | ExpressionType::DirectMember { .. }
                        | ExpressionType::IndirectMember { .. }
                        | ExpressionType::Unary {
                            operator: UnaryOperator::Real | UnaryOperator::Imag,
                            ..
                        } =>
                            return Some(Formed {
                                extent: self.subobject_extent(lvalue),
                                offset,
                                arithmetic,
                            }),
                        | ExpressionType::Binary {
                            operator: BinaryOperator::Subscript,
                            ..
                        } => {
                            let Up::Within(array) = self.up(lvalue) else {
                                return None;
                            };
                            let offset = offset
                                .zip(self.element_offset(lvalue))
                                .and_then(|(offset, step)| offset.checked_add(step));
                            return Some(Formed {
                                extent: self.subobject_extent(array),
                                offset,
                                arithmetic,
                            });
                        },
                        | ExpressionType::Unary {
                            operator: UnaryOperator::Indirection,
                            ..
                        } => return None,
                        | _ =>
                            return Some(Formed {
                                extent: None,
                                offset,
                                arithmetic,
                            }),
                    }
                },
                | ExpressionType::Binary {
                    operator: operator @ (BinaryOperator::Addition | BinaryOperator::Subtraction),
                    left_expression,
                    right_expression,
                } => {
                    let left = self.expression_info(left_expression);
                    let (base, index) = if matches!(
                        self.types.nodes[left.ty.index],
                        TypeKind::Pointer(_) | TypeKind::Array(..)
                    ) {
                        (left_expression, right_expression)
                    } else {
                        (right_expression, left_expression)
                    };
                    let index = self.expression_info(index);
                    let step = index
                        .integer
                        .filter(|_| index.ice)
                        .and_then(super::super::Integer::to_i128)
                        .zip(self.pointee_size(base))
                        .and_then(|(index, size)| index.checked_mul(size))
                        .map(|step| {
                            if operator == BinaryOperator::Subtraction {
                                -step
                            } else {
                                step
                            }
                        });
                    arithmetic |= step != Some(0);
                    offset = offset
                        .zip(step)
                        .and_then(|(offset, step)| offset.checked_add(step));
                    node = base;
                },
                | _ => return None,
            }
        }
    }

    /// The byte offset of the element `element` (`a[i]`) in its array, or
    /// `None` when the index is no constant.
    fn element_offset(&self, element: &'tu Expression<'tu>) -> Option<i128> {
        let ExpressionType::Binary {
            left_expression,
            right_expression,
            ..
        } = element.kind
        else {
            return None;
        };
        let left = self.expression_info(left_expression);
        let index = if matches!(
            self.types.nodes[left.ty.index],
            TypeKind::Pointer(_) | TypeKind::Array(..)
        ) {
            right_expression
        } else {
            left_expression
        };
        let index = self.expression_info(index);
        let size = self
            .types
            .layout(self.expression_info(element).ty)
            .map(|layout| i128::from(layout.size))?;
        index
            .integer
            .filter(|_| index.ice)
            .and_then(super::super::Integer::to_i128)?
            .checked_mul(size)
    }

    /// The size of what the pointer or array `operand` points to.
    fn pointee_size(&self, operand: &'tu Expression<'tu>) -> Option<i128> {
        let ty = self.expression_info(operand).ty;
        let (TypeKind::Pointer(target) | TypeKind::Array(target, _)) =
            self.types.nodes[self.types.non_atomic(ty).index]
        else {
            return None;
        };
        self.types
            .layout(target)
            .map(|layout| i128::from(layout.size))
    }

    /// Retains the subobject extent of the pointer `formed` gives, by
    /// `formed` (`FunctionExtensions::subobject_extents`), under GCC's
    /// rules: `designated` is `&`'s operand or the array that decays, and
    /// `formation` says which. GCC's C front end takes a decayed array `x`
    /// as `&x`, and `addr_object_size` steps out of one array element, so
    /// `&a[i]`, a decayed `a[i]` (a row) and a decayed `a` all designate the
    /// array `a`; the base of a subscript, which `&x[i]` steps into,
    /// designates `x` itself, so `&a[1][2]` designates the row `a[1]`.
    /// `&` of an element is hinted at its array's decay, before the index
    /// moves the pointer, so `&` hints only a member's address. Only a
    /// query of the unit reads the hints, so a unit that names no
    /// object-size builtin keeps none.
    pub(in crate::translation_phases::semantic_analysis) fn retain_subobject_extent(
        &mut self,
        formed: &'tu Expression<'tu>,
        designated: &'tu Expression<'tu>,
        formation: Formation,
    ) {
        if !self.object_size_queries
            || self.context.configuration.flexible_array_rules()
                != crate::configuration::RuleSet::Gcc
        {
            return;
        }
        let designated = self.selected_designator(designated);
        let var = match formation {
            | Formation::Address
                if !matches!(
                    designated.kind,
                    ExpressionType::DirectMember { .. }
                        | ExpressionType::IndirectMember { .. }
                        | ExpressionType::Unary {
                            operator: UnaryOperator::Real | UnaryOperator::Imag,
                            ..
                        }
                ) =>
                return,
            | Formation::Address | Formation::SubscriptBase => designated,
            | Formation::Decay => self.out_of_element(designated),
        };
        let key = std::ptr::from_ref(formed).addr();
        match self.subobject_extent(var) {
            | Some(extent) => {
                _ = self
                    .function_extensions
                    .subobject_extents
                    .insert(key, extent);
            },
            | None => {
                _ = self.function_extensions.subobject_extents.remove(&key);
            },
        }
    }

    /// [`Self::retain_subobject_extent`] for the operand `base` of a
    /// subscript, when it is an array that decays.
    pub(in crate::translation_phases::semantic_analysis) fn retain_subscript_base_extent(
        &mut self,
        base: &'tu Expression<'tu>,
    ) {
        if self.object_size_queries
            && matches!(
                self.types.nodes[self.expression_info(base).ty.index],
                TypeKind::Array(..)
            )
        {
            self.retain_subobject_extent(base, base, Formation::SubscriptBase);
        }
    }

    /// The array `node` is an element of (`a` for `a[i]`), or `node` itself
    /// when it is no element of an array object.
    fn out_of_element(&self, node: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
        match (node.kind, self.up(node)) {
            | (
                ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    ..
                },
                Up::Within(array),
            ) => self.selected_designator(array),
            | _ => node,
        }
    }

    /// The closest surrounding subobject of a pointer to the start of the
    /// lvalue `designated`, if `designated` narrows its complete object: a
    /// member access, or an element of an array of arrays. A pointer into
    /// an array element (`&a[i]`) designates the array, whose decay forms
    /// it; a pointer the C expression dereferences (`*p`, `p[i]`) narrows
    /// nothing.
    pub(super) fn subobject_extent(
        &self,
        designated: &'tu Expression<'tu>,
    ) -> Option<SubobjectExtent> {
        let var = self.selected_designator(designated);
        if !self.narrows(var) {
            return None;
        }
        let ty = self.expression_info(var).ty;
        let root = self.designated_root(var);
        // A declared object of unknown size (`extern struct A a[];`) gives
        // GCC no answer in any mode.
        if root == Root::Declared(None) {
            return Some(SubobjectExtent::Unknown);
        }
        let Some(size) = self.types.layout(ty).map(|layout| layout.size) else {
            // GNU: a member of variable size has a size known only at run
            // time. GCC lets the complete object stand in for it, which
            // bounds its most bytes; its fewest are not known here, as a
            // trailing array widened from no declared bytes.
            if self.variably_modified(ty) {
                return Some(SubobjectExtent::Widened(0));
            }
            return Some(SubobjectExtent::Whole);
        };
        if root == Root::Pointer && self.stands_for_whole(var) {
            // A trailing array with a bound may run past it; a structure
            // that ends in a flexible array member is the rest of the
            // object.
            return Some(
                if matches!(self.types.nodes[ty.index], TypeKind::Array(..)) {
                    SubobjectExtent::Widened(size)
                } else {
                    SubobjectExtent::Whole
                },
            );
        }
        Some(SubobjectExtent::Bytes(size))
    }

    /// Whether the lvalue `var` is a subobject of an enclosing object: a
    /// member, or an element of an array object (not one reached by
    /// dereferencing a pointer).
    fn narrows(&self, var: &'tu Expression<'tu>) -> bool {
        match var.kind {
            | ExpressionType::DirectMember { .. }
            | ExpressionType::IndirectMember { .. }
            | ExpressionType::Unary {
                operator: UnaryOperator::Real | UnaryOperator::Imag,
                ..
            } => true,
            | ExpressionType::Binary {
                operator: BinaryOperator::Subscript,
                ..
            } => matches!(self.up(var), Up::Within(_)),
            | _ => false,
        }
    }

    /// The complete object `var` is part of. GCC folds a dereference of a
    /// declared object's address (`extc->a` of an array `extc`, `(&s)->m`)
    /// to that object, unless a cast reinterprets it
    /// (`((struct S *) buf)->m`).
    fn designated_root(&self, var: &'tu Expression<'tu>) -> Root {
        let mut node = var;
        loop {
            match self.up(node) {
                | Up::Within(outer) => node = self.selected_designator(outer),
                | Up::Pointer => {
                    return match self
                        .dereferenced(node)
                        .and_then(|p| self.declared_base(p, false))
                    {
                        | Some(object) => {
                            let ty = self.expression_info(object).ty;
                            Root::Declared(self.types.layout(ty).map(|layout| layout.size))
                        },
                        | None => Root::Pointer,
                    };
                },
                | Up::Declared => {
                    let ty = self.expression_info(node).ty;
                    // A variable length array's size is a runtime value,
                    // not an unknown one: its elements are what the
                    // program indexes.
                    if self.variably_modified(ty) {
                        return Root::Pointer;
                    }
                    return Root::Declared(self.types.layout(ty).map(|layout| layout.size));
                },
            }
        }
    }

    /// The step from the lvalue `node` to what it is part of.
    fn up(&self, node: &'tu Expression<'tu>) -> Up<'tu> {
        match node.kind {
            | ExpressionType::DirectMember {
                base_expression, ..
            }
            // GNU: a part of a complex lvalue is half of it.
            | ExpressionType::Unary {
                operator: UnaryOperator::Real | UnaryOperator::Imag,
                operand_expression: base_expression,
            } => Up::Within(base_expression),
            | ExpressionType::IndirectMember { .. }
            | ExpressionType::Unary {
                operator: UnaryOperator::Indirection,
                ..
            } => Up::Pointer,
            | ExpressionType::Binary {
                operator: BinaryOperator::Subscript,
                left_expression,
                right_expression,
            } => {
                let left = self.expression_info(left_expression);
                let array = if matches!(
                    self.types.nodes[left.ty.index],
                    TypeKind::Pointer(_) | TypeKind::Array(..)
                ) {
                    left_expression
                } else {
                    right_expression
                };
                if matches!(
                    self.types.nodes[self.expression_info(array).ty.index],
                    TypeKind::Array(..)
                ) {
                    Up::Within(array)
                } else {
                    Up::Pointer
                }
            },
            | _ => Up::Declared,
        }
    }

    /// The structure or union a member access `member` selects from, and
    /// the member's index among its fields.
    fn container(&self, member: &'tu Expression<'tu>) -> Option<(usize, usize)> {
        let (base_expression, name, indirect) = match member.kind {
            | ExpressionType::DirectMember {
                base_expression,
                member,
            } => (base_expression, member.name, false),
            | ExpressionType::IndirectMember {
                base_expression,
                member,
            } => (base_expression, member.name, true),
            | _ => return None,
        };
        let base = self.expression_info(base_expression).ty;
        let record = if indirect {
            self.pointer_target(base)?
        } else {
            base
        };
        let TypeKind::Tag(id) = self.types.nodes[record.index] else {
            return None;
        };
        let index = *self.member_indices.get(&(id, name))?;
        Some((id, index))
    }

    /// Whether a member access ends its structure: it is the last field of
    /// a structure, or any member of a union, as GCC's C front end counts
    /// every member of a union as its last field.
    fn ends_record(&self, member: &'tu Expression<'tu>) -> bool {
        self.container(member).is_some_and(|(id, index)| {
            let tag = &self.types.tags[id];
            tag.kind == TagKind::Union || index + 1 == tag.fields.get().len()
        })
    }

    /// Whether the container of `member` is a union.
    fn in_union(&self, member: &'tu Expression<'tu>) -> bool {
        matches!(
            member.kind,
            ExpressionType::DirectMember { .. } | ExpressionType::IndirectMember { .. }
        ) && self
            .container(member)
            .is_some_and(|(id, _)| self.types.tags[id].kind == TagKind::Union)
    }

    /// GCC's test for a subobject of an object reached through a pointer
    /// (the walk over `v` in `addr_object_size`): whether the complete
    /// object stands in for the subobject `var`, because `var` is, or is
    /// an element of, a trailing array that may extend past its bound or a
    /// trailing structure that ends in a flexible array member, and only
    /// union members lie between it and the object the pointer points to.
    fn stands_for_whole(&self, var: &'tu Expression<'tu>) -> bool {
        let mut v = var;
        loop {
            v = self.selected_designator(v);
            let ty = self.expression_info(v).ty;
            match v.kind {
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    ..
                } => match self.up(v) {
                    | Up::Within(array) => {
                        // An element of an array with a bound is sized by
                        // its element type.
                        let array_ty = self.expression_info(array).ty;
                        if matches!(
                            self.types.nodes[array_ty.index],
                            TypeKind::Array(_, ArrayBound::Constant(_))
                        ) {
                            return false;
                        }
                        v = array;
                    },
                    | Up::Pointer => return true,
                    | Up::Declared => return false,
                },
                | ExpressionType::DirectMember { .. } | ExpressionType::IndirectMember { .. } => {
                    match self.types.nodes[ty.index] {
                        | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum => {
                            if !self.includes_flexible_array(id) {
                                return false;
                            }
                            match self.up(v) {
                                | Up::Within(outer) => v = outer,
                                | Up::Pointer => return true,
                                | Up::Declared => return false,
                            }
                        },
                        | TypeKind::Array(..) => {
                            let flexible = self.flexible_array_member(v);
                            // Through enclosing unions, then the structure
                            // the array ends if it is flexible, then unions
                            // again: the pointed-to object must be reached.
                            let node = match self.skip_unions(Some(v)) {
                                | Reached::Short => return false,
                                | Reached::Pointer => None,
                                | Reached::Member(_) if !flexible => return false,
                                | Reached::Member(member) => match self.up(member) {
                                    | Up::Within(outer) => Some(self.selected_designator(outer)),
                                    | Up::Pointer => None,
                                    | Up::Declared => return false,
                                },
                            };
                            return matches!(self.skip_unions(node), Reached::Pointer);
                        },
                        | _ => return false,
                    }
                },
                // `(*p).m` reaches the pointed-to object as `p->m` does.
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    ..
                } => return true,
                | _ => return false,
            }
        }
    }

    /// Whether the record or union `id` includes a C99 flexible array
    /// member at its end: its last member (any member of a union) is one,
    /// or is a structure or union that includes one (GCC's
    /// `TYPE_INCLUDES_FLEXARRAY`). An `[0]` or `[1]` array does not count.
    fn includes_flexible_array(&self, id: usize) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(id);
        // Complete types cannot contain themselves, so the walk ends; the
        // count bounds it all the same.
        let mut steps = 0_usize;
        while let Some(id) = work.pop() {
            steps += 1;
            if steps > 4096 {
                return false;
            }
            let tag = &self.types.tags[id];
            let members = tag.members.get();
            let ends: &[_] = if tag.kind == TagKind::Union {
                members
            } else {
                members.last().map_or(&[], std::slice::from_ref)
            };
            for member in ends {
                match self.types.nodes[member.ty.index] {
                    | TypeKind::Array(_, ArrayBound::Incomplete) => return true,
                    | TypeKind::Tag(inner) if self.types.tags[inner].kind != TagKind::Enum =>
                        work.push(inner),
                    | _ => {},
                }
            }
        }
        false
    }

    /// GCC's `array_ref_flexible_size_p` for the array member access
    /// `member` of an object reached through a pointer: the member ends
    /// each structure between it and that object (union members end
    /// theirs), no array element lies between, and its own level admits
    /// its bound as flexible ([`Self::flexible_level_admits`]).
    fn flexible_array_member(&self, member: &'tu Expression<'tu>) -> bool {
        let Some((id, index)) = self.container(member) else {
            return false;
        };
        let ty = self.expression_info(member).ty;
        let TypeKind::Array(_, bound) = self.types.nodes[ty.index] else {
            return false;
        };
        let name = self.types.tags[id].fields.get()[index].name.name;
        let level = self
            .member_flex_levels
            .get(&(id, name))
            .copied()
            .unwrap_or_else(|| self.context.configuration.strict_flex_arrays());
        if !self.ends_record(member) || !flexible_level_admits(level, bound) {
            return false;
        }
        let mut node = member;
        loop {
            match node.kind {
                | ExpressionType::DirectMember { .. } | ExpressionType::IndirectMember { .. } =>
                    if !self.ends_record(node) {
                        return false;
                    },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    ..
                } if matches!(self.up(node), Up::Within(_)) => return false,
                | _ => {},
            }
            match self.up(node) {
                | Up::Within(outer) => node = self.selected_designator(outer),
                | Up::Pointer | Up::Declared => return true,
            }
        }
    }

    /// Steps from `node` (`None`: the pointed-to object) out of the unions
    /// that contain it.
    fn skip_unions(&self, mut node: Option<&'tu Expression<'tu>>) -> Reached<'tu> {
        while let Some(member) = node
            && self.in_union(member)
        {
            node = match self.up(member) {
                | Up::Within(outer) => Some(self.selected_designator(outer)),
                | Up::Pointer => None,
                | Up::Declared => return Reached::Short,
            };
        }
        // Only a member access is a step GCC takes; a dereference (`*p`,
        // `p[0]`) is the pointed-to object, and any other lvalue (an
        // element, a declared object) ends the walk short of the pointer.
        match node {
            | None => Reached::Pointer,
            | Some(object) if self.dereferenced(object).is_some() && !self.narrows(object) =>
                Reached::Pointer,
            | Some(member)
                if matches!(
                    member.kind,
                    ExpressionType::DirectMember { .. } | ExpressionType::IndirectMember { .. }
                ) =>
                Reached::Member(member),
            | Some(_) => Reached::Short,
        }
    }
}

/// The declared bytes of the subobject `extent` that bound a query of
/// `mode`: `Ok(None)` when the complete object alone does (the most bytes
/// of a widened trailing array, a flexible array member's), `Err(())` when
/// nothing is known.
const fn extent_bytes(extent: SubobjectExtent, mode: u8) -> Result<Option<u64>, ()> {
    match extent {
        | SubobjectExtent::Bytes(bytes) => Ok(Some(bytes)),
        | SubobjectExtent::Widened(bytes) if mode >= 2 => Ok(Some(bytes)),
        | SubobjectExtent::Widened(_) | SubobjectExtent::Whole => Ok(None),
        | SubobjectExtent::Unknown => Err(()),
    }
}

/// Whether a trailing array of `bound` counts as a flexible array member at
/// `-fstrict-flex-arrays` level `level` (GCC's `is_flexible_array_member_p`
/// in `c-decl.cc`): at 0 any, at 1 `[1]`, `[0]` and `[]`, at 2 `[0]` and
/// `[]`, at 3 only `[]`.
/// GNU extension: GCC manual, `-fstrict-flex-arrays`.
pub(super) const fn flexible_level_admits(level: u8, bound: ArrayBound) -> bool {
    match bound {
        | ArrayBound::Incomplete => true,
        | ArrayBound::Constant(0) => level <= 2,
        | ArrayBound::Constant(1) => level <= 1,
        | _ => level == 0,
    }
}
