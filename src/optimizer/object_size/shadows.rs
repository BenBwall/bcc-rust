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
    Object,
    Objects,
    UNKNOWN_SUBOBJECT,
    WALK_LIMIT,
    WHOLE_SUBOBJECT,
    allocation,
    returned,
};
use crate::{
    ir::{
        Block,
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
                let mut incoming = false;
                for from in draft.alive_blocks() {
                    for edge in draft.block(from).term.edges() {
                        if edge.target == block {
                            let Some(&arg) = edge.args.get(index as usize) else {
                                return false;
                            };
                            stack.push(arg);
                            incoming = true;
                        }
                    }
                }
                if !incoming {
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
                    let unknown = !matches!(
                        draft.constant(size),
                        Some(Constant::Int(_, bytes)) if bytes != u128::from(UNKNOWN_SUBOBJECT)
                    );
                    if query.subobject() && unknown {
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
    block: Block,
    inst: Inst,
    ptr: Value,
    query: ObjectSizeQuery,
) {
    let mut shadows = Shadows {
        known:     ArenaVec::new_in(draft.scratch),
        subobject: query.subobject(),
    };
    let [size, offset, sub_size, sub_offset] = shadows.of(draft, objects, ptr);
    let position = position(draft, block, inst);
    let mut at = Emitter { block, position };
    let zero = at.constant(draft, 0);
    let mut answer = at.left(draft, size, offset, zero);
    if query.subobject() {
        let sub = at.left(draft, sub_size, sub_offset, zero);
        let smaller = at.compare(draft, crate::ir::IntCC::Ult, sub, answer);
        answer = at.select(draft, smaller, sub, answer);
    }
    let result = draft.inst_result(inst).expect("a query has a result");
    draft.replace(result, answer);
    draft.remove_inst(inst);
}

/// The shadows made so far, by pointer value: the object's size and the
/// pointer's offset in it, then the closest subobject's (made only for a
/// subobject query; otherwise the object's again).
struct Shadows<'s> {
    known:     ArenaVec<'s, (Value, [Value; 4])>,
    subobject: bool,
}

impl Shadows<'_> {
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
                let mut incoming = ArenaVec::new_in(draft.scratch);
                for from in draft.alive_blocks() {
                    for (number, edge) in draft.block(from).term.edges().enumerate() {
                        if edge.target == block {
                            incoming.push((from, number, edge.args[index as usize]));
                        }
                    }
                }
                let width = if self.subobject { 4 } else { 2 };
                for (from, number, arg) in incoming {
                    let arg_shadow = self.of(draft, objects, arg);
                    let edge = draft
                        .block_mut(from)
                        .term
                        .edges_mut()
                        .nth(number)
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
                    match draft.constant(size) {
                        | Some(Constant::Int(_, bytes))
                            if self.subobject && bytes != u128::from(WHOLE_SUBOBJECT) =>
                        {
                            let zero = draft.add_constant(Constant::Int(Type::I64, 0));
                            [base[0], base[1], size, zero]
                        },
                        | _ => base,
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
                        let step = draft.add_constant(Constant::Int(
                            Type::I64,
                            step.expect("a traceable call returns a known offset")
                                .cast_unsigned()
                                & Type::I64.mask(),
                        ));
                        self.moved(draft, inst, arg, step)
                    },
                    | None => {
                        let size = match allocation(draft, objects, inst, true) {
                            | Object::Bytes(bytes) =>
                                draft.add_constant(Constant::Int(Type::I64, u128::from(bytes))),
                            | Object::Runtime(size) => size,
                            | Object::Range { .. } | Object::Unknown => {
                                let (strlen, source) = copied_string(draft, objects, inst)
                                    .expect("a traceable pointer reaches a sized object");
                                string_size(draft, inst, strlen, source)
                            },
                        };
                        let zero = draft.add_constant(Constant::Int(Type::I64, 0));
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
        &self,
        draft: &mut Draft<'_, '_>,
        inst: Inst,
        base: [Value; 4],
        delta: Value,
    ) -> [Value; 4] {
        let add = |draft: &mut Draft<'_, '_>, offset: Value| {
            after(
                draft,
                inst,
                InstData::Binary {
                    opcode: Opcode::Iadd,
                    ty:     Type::I64,
                    flags:  InstFlags::empty(),
                    args:   [offset, delta],
                },
            )
        };
        let offset = add(draft, base[1]);
        let sub_offset = if self.subobject && base[3] != base[1] {
            add(draft, base[3])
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
    let InstData::Call { func, args } = *draft.inst(inst) else {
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
/// right after that call `inst`, while the string is what it copied.
/// C23: §7.26.2.6, p. 368 (`strdup`).
fn string_size(
    draft: &mut Draft<'_, '_>,
    inst: Inst,
    strlen: crate::ir::FuncId,
    source: Value,
) -> Value {
    let length = after(
        draft,
        inst,
        InstData::Call {
            func: strlen,
            args: crate::ir::ValueList::EMPTY,
        },
    );
    let ValueDef::Result(call) = draft.value_def(length) else {
        unreachable!("a call has a result");
    };
    draft.set_call_args(call, &[source]);
    let one = draft.add_constant(Constant::Int(Type::I64, 1));
    after(
        draft,
        call,
        InstData::Binary {
            opcode: Opcode::Iadd,
            ty:     Type::I64,
            flags:  InstFlags::empty(),
            args:   [length, one],
        },
    )
}

/// Inserts `data`, of type `i64`, right after `inst`, and returns its
/// result.
fn after(draft: &mut Draft<'_, '_>, inst: Inst, data: InstData) -> Value {
    let block = block_of(draft, inst);
    let position = position(draft, block, inst) + 1;
    draft
        .add_inst(block, position, data, Some(Type::I64))
        .expect("arithmetic has a result")
}

/// The block holding `inst`.
fn block_of(draft: &Draft<'_, '_>, inst: Inst) -> Block {
    draft
        .alive_blocks()
        .find(|&block| draft.block(block).insts.contains(&inst))
        .expect("an instruction on a traced path is in a block")
}

/// Where `inst` is in `block`.
fn position(draft: &Draft<'_, '_>, block: Block, inst: Inst) -> usize {
    draft
        .block(block)
        .insts
        .iter()
        .position(|&other| other == inst)
        .expect("the instruction is in its block")
}
