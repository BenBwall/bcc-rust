//! Run-time answers of dynamic object-size queries whose pointer may point
//! into one of several objects, or move by a loop: each pointer value on
//! the way gets a shadow pair of `i64` values, the size of the object it
//! points into and its offset in that object, computed where the pointer
//! is (GCC's dynamic object-size pass builds the same phis), and for modes
//! 1 and 3 a second pair for the closest subobject a `subobject` hint
//! names (the object's own pair where none does). Read [`traceable`],
//! then [`emit`].
//!
//! For `p = c ? malloc (n) : buf + 4` the shadow of `p` is
//! `select c, (n, 0), (16, 4)`; a block parameter gets two new parameters,
//! whose arguments on each incoming edge are the shadows of its argument,
//! so a loop that steps `p` steps its offset. The query is then
//! `offset <= size ? size - offset : 0`.
//!
//! GNU extension: GCC manual, "Object Size Checking"
//! (`__builtin_dynamic_object_size`).

use super::{
    Emitter,
    Hint,
    Object,
    Objects,
    WALK_LIMIT,
    allocation,
    edge_arg,
    incoming,
    placement::Placement,
    returned,
};
use crate::{
    ir::{
        Inst,
        InstData,
        InstFlags,
        ObjectSizeQuery,
        Opcode,
        Type,
        Value,
        ValueDef,
    },
    optimizer::draft::{
        Constant,
        Draft,
    },
    util::bump::ArenaVec,
};

/// Whether [`emit`] can answer the dynamic `query` of `ptr`: every way back
/// from it passes `ptr_add`s, `select`s, block parameters (not the
/// function's), the library calls that return their destination at a
/// known offset, and hints of no narrower subobject than the object, to
/// objects whose size is known here or at run time.
pub(super) fn traceable(
    draft: &Draft<'_, '_>,
    objects: Objects<'_, '_>,
    ptr: Value,
    query: ObjectSizeQuery,
) -> bool {
    let mut stack = ArenaVec::new_in(draft.scratch);
    let mut seen = ArenaVec::new_in(draft.scratch);
    stack.push(ptr);
    let mut steps = 0;
    while let Some(value) = stack.pop() {
        let value = draft.resolve(value);
        if seen.contains(&value) {
            continue;
        }
        seen.push(value);
        steps += 1;
        if steps > WALK_LIMIT * 4 {
            return false;
        }
        match draft.value_def(value) {
            | ValueDef::Param(block, index) if block != Draft::entry() => {
                let mut any = false;
                for (from, number) in incoming(objects, block) {
                    let Some(arg) = edge_arg(draft, from, number, index) else {
                        return false;
                    };
                    stack.push(arg);
                    any = true;
                }
                if !any {
                    return false;
                }
            },
            | ValueDef::Param(..) => return false,
            | ValueDef::Result(inst) if draft.inst_constant(inst).is_some() => return false,
            | ValueDef::Result(inst) => match *draft.inst(inst) {
                | InstData::Binary {
                    opcode: Opcode::PtrAdd,
                    args: [base, _],
                    ..
                } => stack.push(base),
                // An unknown subobject has no size to carry.
                | InstData::Binary {
                    opcode: Opcode::Subobject,
                    args: [base, size],
                    ..
                } => {
                    let known = match draft.constant(size) {
                        | Some(Constant::Int(_, bytes)) => u64::try_from(bytes)
                            .is_ok_and(|bytes| Hint::of(bytes).bytes(query).is_ok()),
                        | _ => false,
                    };
                    if query.subobject() && !known {
                        return false;
                    }
                    stack.push(base);
                },
                | InstData::Select {
                    args: [_, yes, no], ..
                } => {
                    stack.push(yes);
                    stack.push(no);
                },
                | InstData::Call { .. } => match returned(draft, objects, inst) {
                    | Some((arg, Some(_))) => stack.push(arg),
                    | Some((_, None)) => return false,
                    | None =>
                        if !matches!(
                            allocation(draft, objects, inst, true),
                            Object::Bytes(_) | Object::Runtime(_)
                        ) && copied_string(draft, objects, inst).is_none()
                        {
                            return false;
                        },
                },
                | _ =>
                    if !matches!(
                        allocation(draft, objects, inst, true),
                        Object::Bytes(_) | Object::Runtime(_)
                    ) {
                        return false;
                    },
            },
        }
    }
    true
}

/// Replaces the dynamic query `inst` in `block`, of a pointer [`traceable`]
/// accepted, by the bytes its shadow leaves: `size - offset` when the
/// offset does not exceed the size (unsigned, so a negative offset does),
/// else none.
pub(super) fn emit(
    draft: &mut Draft<'_, '_>,
    objects: Objects<'_, '_>,
    placement: &mut Placement<'_>,
    inst: Inst,
    ptr: Value,
    query: ObjectSizeQuery,
) {
    let mut shadows = Shadows {
        known: ArenaVec::new_in(draft.scratch),
        subobject: query.subobject(),
        query,
        placement,
    };
    let [size, offset, sub_size, sub_offset] = shadows.of(draft, objects, ptr);
    let mut at = Emitter {
        anchor:    inst,
        placement: shadows.placement,
    };
    let sub = (query.subobject() && (sub_size, sub_offset) != (size, offset))
        .then_some((sub_size, sub_offset));
    let answer = at.answer(draft, query, Some((size, offset)), sub);
    let result = draft.inst_result(inst).expect("a query has a result");
    draft.replace(result, answer);
    draft.remove_inst(inst);
}

/// The shadows made so far, by pointer value: the object's size and the
/// pointer's offset in it, then the closest subobject's (made only for a
/// subobject query; otherwise the object's again).
struct Shadows<'s, 'p, 'q> {
    known:     ArenaVec<'s, (Value, [Value; 4])>,
    subobject: bool,
    query:     ObjectSizeQuery,
    placement: &'p mut Placement<'q>,
}

impl Shadows<'_, '_, '_> {
    /// The shadow of `value`, made where `value` is defined.
    fn of(
        &mut self,
        draft: &mut Draft<'_, '_>,
        objects: Objects<'_, '_>,
        value: Value,
    ) -> [Value; 4] {
        let value = draft.resolve(value);
        if let Some(&(_, shadow)) = self.known.iter().find(|(seen, _)| *seen == value) {
            return shadow;
        }
        let shadow = match draft.value_def(value) {
            | ValueDef::Param(block, index) => {
                let size = draft.add_block_param(block, Type::I64);
                let offset = draft.add_block_param(block, Type::I64);
                let shadow = if self.subobject {
                    let sub_size = draft.add_block_param(block, Type::I64);
                    let sub_offset = draft.add_block_param(block, Type::I64);
                    [size, offset, sub_size, sub_offset]
                } else {
                    [size, offset, size, offset]
                };
                // Recorded first, so a loop's back edge finds it.
                self.known.push((value, shadow));
                let width = if self.subobject { 4 } else { 2 };
                for (from, number) in incoming(objects, block) {
                    let arg = edge_arg(draft, from, number, index)
                        .expect("a traceable parameter receives an argument on every edge");
                    let arg_shadow = self.of(draft, objects, arg);
                    let edge = draft
                        .block_mut(from)
                        .term
                        .edges_mut()
                        .nth(number as usize)
                        .expect("the edge is still there");
                    edge.args.extend_from_slice(&arg_shadow[..width]);
                }
                return shadow;
            },
            | ValueDef::Result(inst) => match *draft.inst(inst) {
                | InstData::Binary {
                    opcode: Opcode::PtrAdd,
                    args: [base, delta],
                    ..
                } => {
                    let base = self.of(draft, objects, base);
                    self.moved(draft, inst, base, delta)
                },
                | InstData::Binary {
                    opcode: Opcode::Subobject,
                    args: [base, size],
                    ..
                } => {
                    let base = self.of(draft, objects, base);
                    let declared = match draft.constant(size) {
                        | Some(Constant::Int(_, bytes)) if self.subobject => u64::try_from(bytes)
                            .ok()
                            .and_then(|bytes| Hint::of(bytes).bytes(self.query).ok().flatten()),
                        | _ => None,
                    };
                    match declared {
                        | Some(bytes) => {
                            let size = Placement::constant(draft, i128::from(bytes));
                            let zero = Placement::constant(draft, 0);
                            [base[0], base[1], size, zero]
                        },
                        // The object stands in for the subobject.
                        | None => [base[0], base[1], base[0], base[1]],
                    }
                },
                | InstData::Select {
                    args: [condition, yes, no],
                    ..
                } => {
                    let yes = self.of(draft, objects, yes);
                    let no = self.of(draft, objects, no);
                    let mut shadow = yes;
                    let width = if self.subobject { 4 } else { 2 };
                    for part in 0..width {
                        shadow[part] = after(
                            draft,
                            self.placement,
                            inst,
                            InstData::Select {
                                ty:   Type::I64,
                                args: [condition, yes[part], no[part]],
                            },
                        );
                    }
                    if !self.subobject {
                        shadow[2] = shadow[0];
                        shadow[3] = shadow[1];
                    }
                    shadow
                },
                | _ => match returned(draft, objects, inst) {
                    | Some((arg, step)) => {
                        let arg = self.of(draft, objects, arg);
                        let step = Placement::constant(
                            draft,
                            step.expect("a traceable call returns a known offset"),
                        );
                        self.moved(draft, inst, arg, step)
                    },
                    | None => {
                        let size = match allocation(draft, objects, inst, true) {
                            | Object::Bytes(bytes) => Placement::constant(draft, i128::from(bytes)),
                            | Object::Runtime(size) => {
                                let placement = &mut *self.placement;
                                size.value(draft, self.query, &mut |draft, data, ty| {
                                    placement
                                        .after(draft, inst, data, Some(ty))
                                        .expect("arithmetic has a result")
                                })
                            },
                            | Object::Range { .. } | Object::Unknown => {
                                let (strlen, source) = copied_string(draft, objects, inst)
                                    .expect("a traceable pointer reaches a sized object");
                                let size = objects.module.function_signature(strlen).result;
                                string_size(draft, self.placement, inst, (strlen, size), source)
                            },
                        };
                        let zero = Placement::constant(draft, 0);
                        [size, zero, size, zero]
                    },
                },
            },
        };
        self.known.push((value, shadow));
        shadow
    }

    /// The shadow of a pointer `delta` bytes past one shadowed by `base`,
    /// made after `inst`.
    fn moved(
        &mut self,
        draft: &mut Draft<'_, '_>,
        inst: Inst,
        base: [Value; 4],
        delta: Value,
    ) -> [Value; 4] {
        let add = |offset: Value| InstData::Binary {
            opcode: Opcode::Iadd,
            ty:     Type::I64,
            flags:  InstFlags::empty(),
            args:   [offset, delta],
        };
        let offset = after(draft, self.placement, inst, add(base[1]));
        let sub_offset = if self.subobject && base[3] != base[1] {
            after(draft, self.placement, inst, add(base[3]))
        } else {
            offset
        };
        [base[0], offset, base[2], sub_offset]
    }
}

/// The `strlen` to size the copy the call `inst` makes with `strdup` of a
/// string that is not constant, and the string.
fn copied_string(
    draft: &Draft<'_, '_>,
    objects: Objects<'_, '_>,
    inst: Inst,
) -> Option<(crate::ir::FuncId, Value)> {
    let strlen = objects.strlen?;
    let InstData::Call { func, args, .. } = *draft.inst(inst) else {
        return None;
    };
    let function = objects.module.function(func);
    let duplicates = objects.library
        && function.body.is_none()
        && function.linkage == crate::ir::Linkage::External
        && function.name == "strdup";
    match draft.call_operands(inst, args) {
        | &[source] if duplicates => Some((strlen, source)),
        | _ => None,
    }
}

/// `strlen (source) + 1`, the bytes `strdup (source)` allocates, computed
/// right after that call `inst`, while the string is what it copied, in
/// `i64` whatever the width of `size_t`, `strlen`'s result type.
/// C23: §7.26.2.6, p. 368 (`strdup`).
fn string_size(
    draft: &mut Draft<'_, '_>,
    placement: &mut Placement<'_>,
    inst: Inst,
    (strlen, size): (crate::ir::FuncId, Option<Type>),
    source: Value,
) -> Value {
    let size = size.unwrap_or(Type::I64);
    let mut length = placement
        .after(
            draft,
            inst,
            InstData::Call {
                func: strlen,
                args: crate::ir::ValueList::EMPTY,
                tail: crate::ir::TailCall::None,
            },
            Some(size),
        )
        .expect("strlen has a result");
    let call = Placement::definition(draft, length);
    draft.set_call_args(call, &[source]);
    let mut last = call;
    if size != Type::I64 {
        length = after(
            draft,
            placement,
            call,
            InstData::Unary {
                opcode: Opcode::Zext,
                ty:     Type::I64,
                arg:    length,
            },
        );
        last = Placement::definition(draft, length);
    }
    let one = Placement::constant(draft, 1);
    after(
        draft,
        placement,
        last,
        InstData::Binary {
            opcode: Opcode::Iadd,
            ty:     Type::I64,
            flags:  InstFlags::empty(),
            args:   [length, one],
        },
    )
}

/// Places `data`, of type `i64`, after `inst`, and returns its result.
fn after(
    draft: &mut Draft<'_, '_>,
    placement: &mut Placement<'_>,
    inst: Inst,
    data: InstData,
) -> Value {
    placement
        .after(draft, inst, data, Some(Type::I64))
        .expect("arithmetic has a result")
}
