//! Copying a finished draft into the module.
//!
//! Emission keeps only the blocks reachable from the entry and lays them out
//! in reverse post-order, so every value is defined before the text uses it.
//! A labeled block nothing reaches still exists, since a label names it, as
//! an `unreachable` stub after them: no computed goto can reach it.
//! Before that it removes the block parameters SSA construction made
//! redundant: a parameter whose incoming arguments, ignoring itself, are all
//! one value is that value (Braun et al., section 3.1). The check repeats
//! until nothing changes, so parameters made redundant by an earlier removal
//! go too. Edges then pass only the arguments of the parameters that remain.

use super::{
    LoweringError,
    ssa::{
        Def,
        Draft,
        Edge,
        Op,
        Terminator,
    },
};
use crate::{
    ir::{
        Block,
        DeclaredVariable,
        Entity,
        FuncId,
        FunctionBuilder,
        InstData,
        Module,
        Opcode,
        Type,
        Value,
        VariablePlace,
    },
    util::bump::ArenaVec,
};

/// Inserts `inst` into an ILP32 module, where a pointer object is four
/// bytes: a load or store of a `ptr` accesses an `i32` and converts it, so
/// that every memory access the optimizer and the back end see has the
/// size of the object in memory. Atomic pointer operations go through the
/// atomic lowering's integer bits already. Returns the instruction's
/// result.
/// C99: §6.2.5 paragraph 20, pp. 35-36; PDF pp. 47-48 (a pointer type's
/// representation is the implementation's).
fn narrow_pointer_access(builder: &mut FunctionBuilder<'_, '_>, inst: InstData) -> Option<Value> {
    match inst {
        | InstData::Load {
            ty: Type::Ptr,
            flags,
            align,
            tag,
            addr,
        } => {
            let load = builder.insert(InstData::Load {
                ty: Type::I32,
                flags,
                align,
                tag,
                addr,
            });
            let bits = builder.inst_result(load).expect("a load has a result");
            Some(builder.convert(Opcode::Inttoptr, Type::Ptr, bits))
        },
        | InstData::Store {
            ty: Type::Ptr,
            flags,
            align,
            tag,
            args: [value, addr],
        } => {
            let bits = builder.convert(Opcode::Ptrtoint, Type::I32, value);
            _ = builder.insert(InstData::Store {
                ty: Type::I32,
                flags,
                align,
                tag,
                args: [bits, addr],
            });
            None
        },
        | _ => {
            let inst = builder.insert(inst);
            builder.inst_result(inst)
        },
    }
}

/// Installs `draft` as the body of `func`.
pub(super) fn emit<'s>(
    mut draft: Draft<'s>,
    module: &mut Module<'_>,
    func: FuncId,
    diagnostics: &mut ArenaVec<'_, super::CallDiagnostic>,
) -> Result<(), LoweringError> {
    let scratch = draft.scratch();
    let order = reverse_post_order(&draft);
    let mut reachable = ArenaVec::with_capacity_in(draft.blocks.len(), scratch);
    reachable.resize(draft.blocks.len(), false);
    for &block in &order {
        reachable[block.index()] = true;
    }
    remove_redundant_params(&mut draft, &order, &reachable);

    let narrow_pointers = module.pointer_bytes() == 4;
    let mut builder = FunctionBuilder::new(module, func);
    for &slot in &draft.slots {
        _ = builder.create_guarded_stack_slot(slot);
    }
    let mut blocks = ArenaVec::with_capacity_in(draft.blocks.len(), scratch);
    blocks.resize(draft.blocks.len(), None);
    for (position, &block) in order.iter().enumerate() {
        blocks[block.index()] = Some(if position == 0 {
            builder.create_entry_block()
        } else {
            builder.create_block()
        });
    }
    for &label in &draft.labels {
        if blocks[label.index()].is_none() {
            let stub = builder.create_block();
            blocks[label.index()] = Some(stub);
            builder.switch_to_block(stub);
            builder.unreachable();
        }
        _ = builder.create_label(blocks[label.index()].expect("labels have blocks"));
    }
    let mut values: ArenaVec<'_, Option<Value>> =
        ArenaVec::with_capacity_in(draft.values.len(), scratch);
    values.resize(draft.values.len(), None);
    let mut edge_poison = [None; Type::ALL.len()];
    let missing = || LoweringError {
        kind:   super::LoweringErrorKind::MissingFact("a value is used where it is not defined"),
        source: None,
    };
    for (position, &block) in order.iter().enumerate() {
        let target = blocks[block.index()].expect("reachable blocks are created");
        builder.switch_to_block(target);
        let data = &draft.blocks[block.index()];
        if position == 0 {
            let params = builder.body().block_params(target);
            for (&param, &value) in data.params.iter().zip(params) {
                values[param.index()] = Some(value);
            }
            // A read of an uninitialized variable is a fixed value and an
            // edge passes `poison`, as `optimizer/promote.rs` explains.
            let uses = undefined_uses(&draft, &order);
            for (index, &(read, passed)) in uses.iter().enumerate() {
                if !read && !passed {
                    continue;
                }
                let ty = draft.values[index].ty;
                let poison = *edge_poison[ty as usize].get_or_insert_with(|| builder.poison(ty));
                values[index] = Some(if draft.values[index].def == Def::Uninit && read {
                    builder.unary(Opcode::Freeze, poison)
                } else {
                    poison
                });
            }
        } else {
            for &param in &data.params {
                if draft.values[param.index()].alias.is_none() {
                    let ty = draft.values[param.index()].ty;
                    values[param.index()] = Some(builder.append_block_param(target, ty));
                }
            }
        }
        let map = |value: Value, values: &ArenaVec<'_, Option<Value>>| {
            values[draft.resolve(value).index()].ok_or_else(missing)
        };
        let mut call_diagnostic = None;
        let mut last_call = None;
        builder.set_location(None);
        for (index, (&(op, result), &line)) in data.insts.iter().zip(&data.lines).enumerate() {
            builder.set_line(line);
            builder.set_location(data.locations.get(index).copied().flatten());
            let emitted = match op {
                | Op::Inst(inst) => {
                    let inst = map_operands(inst, |value| map(value, &values))?;
                    if narrow_pointers {
                        narrow_pointer_access(&mut builder, inst)
                    } else {
                        let inst = builder.insert(inst);
                        builder.inst_result(inst)
                    }
                },
                | Op::Iconst(ty, constant) => Some(builder.iconst(ty, constant)),
                | Op::Fconst(ty, bits) => Some(builder.fconst(ty, bits)),
                | Op::Atomic(data, args) => {
                    let args = map_list(args, &values, &map, scratch)?;
                    let inst = builder.atomic(*data, &args);
                    builder.inst_result(inst)
                },
                | Op::Diagnostic(diagnostic) => {
                    call_diagnostic =
                        Some(u32::try_from(diagnostics.len()).expect("too many call diagnostics"));
                    diagnostics.push(*diagnostic);
                    None
                },
                | Op::Call(callee, args) => {
                    let args = map_list(args, &values, &map, scratch)?;
                    let inst = builder.call(callee, &args);
                    if let Some(id) = call_diagnostic.take() {
                        builder.set_call_diagnostic(inst, id);
                    }
                    last_call = Some(inst);
                    builder.inst_result(inst)
                },
                | Op::InlineAsm(asm, args) => {
                    let args = map_list(args, &values, &map, scratch)?;
                    _ = builder.inline_asm(asm, &args);
                    None
                },
                | Op::Intrinsic(intrinsic, immediate, args) => {
                    let args = map_list(args, &values, &map, scratch)?;
                    let args = builder.value_list(&args);
                    let inst = builder.insert(InstData::Intrinsic {
                        intrinsic,
                        immediate,
                        args,
                    });
                    builder.inst_result(inst)
                },
                | Op::CallIndirect(sig, callee, args) => {
                    let callee = map(callee, &values)?;
                    let args = map_list(args, &values, &map, scratch)?;
                    let inst = builder.call_indirect(sig, callee, &args);
                    if let Some(id) = call_diagnostic.take() {
                        builder.set_call_diagnostic(inst, id);
                    }
                    last_call = Some(inst);
                    builder.inst_result(inst)
                },
            };
            if let Some(result) = result {
                values[result.index()] = emitted;
            }
        }
        let edge_args = |edge: &Edge<'s>| -> Result<ArenaVec<'s, Value>, LoweringError> {
            let params = draft.block_params(edge.target);
            let mut args = ArenaVec::with_capacity_in(edge.args.len(), scratch);
            for (&param, &arg) in params.iter().zip(&edge.args) {
                if draft.values[param.index()].alias.is_none() {
                    let resolved = &draft.values[draft.resolve(arg).index()];
                    args.push(if resolved.def == Def::Uninit {
                        edge_poison[resolved.ty as usize].ok_or_else(missing)?
                    } else {
                        map(arg, &values)?
                    });
                }
            }
            Ok(args)
        };
        let target_of =
            |edge: &Edge<'_>| blocks[edge.target.index()].expect("successors are reachable");
        if data.terminator_line != 0 {
            builder.set_line(data.terminator_line);
        }
        if data.terminator_location.is_some() {
            builder.set_location(data.terminator_location);
        }
        match data.terminator.as_ref() {
            | Some(Terminator::Jump(edge)) => {
                let args = edge_args(edge)?;
                builder.jump(target_of(edge), &args);
            },
            | Some(Terminator::Brif(cond, [then, otherwise])) => {
                let cond = map(*cond, &values)?;
                let then_args = edge_args(then)?;
                let otherwise_args = edge_args(otherwise)?;
                builder.brif(
                    cond,
                    (target_of(then), &then_args),
                    (target_of(otherwise), &otherwise_args),
                );
            },
            | Some(Terminator::Switch {
                value,
                default,
                cases,
            }) => {
                let value = map(*value, &values)?;
                let default_args = edge_args(default)?;
                let mut case_args = ArenaVec::with_capacity_in(cases.len(), scratch);
                for (_, edge) in cases {
                    case_args.push(edge_args(edge)?);
                }
                let mut list = ArenaVec::with_capacity_in(cases.len(), scratch);
                for ((case, edge), args) in cases.iter().zip(&case_args) {
                    list.push((*case, target_of(edge), args.as_slice()));
                }
                builder.switch(value, (target_of(default), &default_args), &list);
            },
            | Some(Terminator::IndirectBr(addr, edges)) => {
                let addr = map(*addr, &values)?;
                let mut edge_list = ArenaVec::with_capacity_in(edges.len(), scratch);
                for edge in edges {
                    edge_list.push(edge_args(edge)?);
                }
                let mut list = ArenaVec::with_capacity_in(edges.len(), scratch);
                for (edge, args) in edges.iter().zip(&edge_list) {
                    list.push((target_of(edge), args.as_slice()));
                }
                builder.indirect_br(addr, &list);
            },
            | Some(Terminator::Return(value)) => {
                let value = value.map(|value| map(value, &values)).transpose()?;
                // The call a `musttail` attribute marks is the block's last
                // instruction (`Draft::end_with_musttail`).
                if data.musttail {
                    let call = last_call.ok_or_else(missing)?;
                    builder.set_tail_call(call, crate::ir::TailCall::MustTail);
                }
                builder.ret(value);
            },
            | Some(Terminator::Unreachable) | None => builder.unreachable(),
            | Some(Terminator::Try([normal, unwind])) => {
                let normal_args = edge_args(normal)?;
                let unwind_args = edge_args(unwind)?;
                builder.try_call(
                    (target_of(normal), &normal_args),
                    (target_of(unwind), &unwind_args),
                );
            },
            | Some(Terminator::Resume(exception)) => builder.resume(map(*exception, &values)?),
        }
    }
    for declared in &draft.declared {
        let place = match declared.place {
            | VariablePlace::Slot(slot) => Some(VariablePlace::Slot(slot)),
            | VariablePlace::Address(value) =>
                values[draft.resolve(value).index()].map(VariablePlace::Address),
        };
        // A place in code that was unreachable has no value.
        if let Some(place) = place {
            builder.declare_variable(DeclaredVariable { place, ..*declared });
        }
    }
    let (extent, scopes) = draft.slot_scopes();
    builder.set_scope_extent(extent);
    for (slot, scope) in scopes {
        builder.set_slot_scope(slot, scope);
    }
    builder.finish();
    Ok(())
}

/// How a reachable block uses each `poison` or uninitialized value, after
/// redundant parameters are resolved: as an operand, and as an edge's argument.
fn undefined_uses<'s>(draft: &Draft<'s>, order: &[Block]) -> ArenaVec<'s, (bool, bool)> {
    let mut used = ArenaVec::with_capacity_in(draft.values.len(), draft.scratch());
    used.resize(draft.values.len(), (false, false));
    let undefined = |value: Value| {
        let value = draft.resolve(value);
        matches!(draft.values[value.index()].def, Def::Poison | Def::Uninit)
            .then_some(value.index())
    };
    let mut mark = |value: Value| {
        if let Some(index) = undefined(value) {
            used[index].0 = true;
        }
    };
    for &block in order {
        let data = &draft.blocks[block.index()];
        for &(op, _) in &data.insts {
            match op {
                | Op::Inst(inst) => {
                    _ = map_operands(inst, |value| {
                        mark(value);
                        Ok(value)
                    });
                },
                | Op::Iconst(..) | Op::Fconst(..) | Op::Diagnostic(_) => {},
                | Op::Atomic(_, args)
                | Op::Call(_, args)
                | Op::InlineAsm(_, args)
                | Op::Intrinsic(_, _, args) =>
                    for &arg in args {
                        mark(arg);
                    },
                | Op::CallIndirect(_, callee, args) => {
                    mark(callee);
                    for &arg in args {
                        mark(arg);
                    }
                },
            }
        }
        let Some(terminator) = &data.terminator else {
            continue;
        };
        match *terminator {
            | Terminator::Brif(value, _)
            | Terminator::Switch { value, .. }
            | Terminator::IndirectBr(value, _)
            | Terminator::Resume(value)
            | Terminator::Return(Some(value)) => mark(value),
            | _ => {},
        }
    }
    for &block in order {
        let Some(terminator) = &draft.blocks[block.index()].terminator else {
            continue;
        };
        for edge in terminator.edges() {
            let params = draft.block_params(edge.target);
            for (&param, &arg) in params.iter().zip(&edge.args) {
                if draft.values[param.index()].alias.is_none()
                    && let Some(index) = undefined(arg)
                {
                    used[index].1 = true;
                }
            }
        }
    }
    used
}

/// The blocks reachable from the entry, in reverse post-order, by an
/// iterative depth-first search.
fn reverse_post_order<'s>(draft: &Draft<'s>) -> ArenaVec<'s, Block> {
    let scratch = draft.scratch();
    let count = draft.blocks.len();
    let mut visited = ArenaVec::with_capacity_in(count, scratch);
    visited.resize(count, false);
    let mut post_order = ArenaVec::with_capacity_in(count, scratch);
    let mut stack: ArenaVec<'_, (Block, usize)> = ArenaVec::new_in(scratch);
    let entry = Draft::entry();
    visited[entry.index()] = true;
    stack.push((entry, 0));
    // Successors are visited last to first, so the first of them comes
    // first in the reverse post-order: a `brif`'s true side before its
    // false side, a loop body before its exit.
    while let Some(&mut (block, ref mut visited_edges)) = stack.last_mut() {
        let successor = draft.blocks[block.index()]
            .terminator
            .as_ref()
            .and_then(|terminator| {
                let index = terminator.edge_count().checked_sub(*visited_edges + 1)?;
                terminator.edge(index)
            })
            .map(|edge| edge.target);
        *visited_edges += 1;
        match successor {
            | Some(successor) =>
                if !visited[successor.index()] {
                    visited[successor.index()] = true;
                    stack.push((successor, 0));
                },
            | None => {
                post_order.push(block);
                _ = stack.pop();
            },
        }
    }
    post_order.reverse();
    post_order
}

/// Aliases each parameter whose reachable incoming arguments are, apart
/// from itself, a single value, repeating until none is found.
fn remove_redundant_params(draft: &mut Draft<'_>, order: &[Block], reachable: &[bool]) {
    let entry = Draft::entry();
    loop {
        let mut changed = false;
        for &block in order {
            if block == entry {
                continue;
            }
            for index in 0..draft.blocks[block.index()].params.len() {
                let param = draft.blocks[block.index()].params[index];
                if draft.values[param.index()].alias.is_some() {
                    continue;
                }
                let mut same = None;
                let mut redundant = true;
                for &(pred, edge) in &draft.blocks[block.index()].preds {
                    if !reachable[pred.index()] {
                        continue;
                    }
                    let terminator = draft.blocks[pred.index()]
                        .terminator
                        .as_ref()
                        .expect("a predecessor ends in a branch");
                    let arg = terminator
                        .edge(edge as usize)
                        .expect("the edge exists")
                        .args[index];
                    let arg = draft.resolve(arg);
                    if arg == param || Some(arg) == same {
                        continue;
                    }
                    if same.is_some() {
                        redundant = false;
                        break;
                    }
                    same = Some(arg);
                }
                if redundant {
                    let ty = draft.values[param.index()].ty;
                    let to = same.unwrap_or_else(|| draft.uninit(ty));
                    draft.alias(param, to);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn map_list<'s>(
    args: &[Value],
    values: &ArenaVec<'_, Option<Value>>,
    map: &impl Fn(Value, &ArenaVec<'_, Option<Value>>) -> Result<Value, LoweringError>,
    scratch: &'s crate::util::bump::Bump,
) -> Result<ArenaVec<'s, Value>, LoweringError> {
    let mut list = ArenaVec::with_capacity_in(args.len(), scratch);
    for &arg in args {
        list.push(map(arg, values)?);
    }
    Ok(list)
}

/// `inst` with each operand replaced; only formats without pool operands
/// reach here.
fn map_operands(
    inst: InstData,
    mut map: impl FnMut(Value) -> Result<Value, LoweringError>,
) -> Result<InstData, LoweringError> {
    Ok(match inst {
        | InstData::Binary {
            opcode,
            ty,
            flags,
            args: [a, b],
        } => InstData::Binary {
            opcode,
            ty,
            flags,
            args: [map(a)?, map(b)?],
        },
        | InstData::VaArgAggregate { sig, list } => InstData::VaArgAggregate {
            sig,
            list: map(list)?,
        },
        | InstData::DynAlloca { ty, size, align } => InstData::DynAlloca {
            ty,
            size: map(size)?,
            align,
        },
        | InstData::ObjectSize { ty, query, ptr } => InstData::ObjectSize {
            ty,
            query,
            ptr: map(ptr)?,
        },
        | InstData::IsConstant { arg } => InstData::IsConstant { arg: map(arg)? },
        | InstData::Unary { opcode, ty, arg } => InstData::Unary {
            opcode,
            ty,
            arg: map(arg)?,
        },
        | InstData::IntCompare {
            cond,
            ty,
            args: [a, b],
        } => InstData::IntCompare {
            cond,
            ty,
            args: [map(a)?, map(b)?],
        },
        | InstData::FloatCompare {
            cond,
            flags,
            ty,
            args: [a, b],
        } => InstData::FloatCompare {
            cond,
            flags,
            ty,
            args: [map(a)?, map(b)?],
        },
        | InstData::Select {
            ty,
            args: [c, a, b],
        } => InstData::Select {
            ty,
            args: [map(c)?, map(a)?, map(b)?],
        },
        | InstData::Load {
            ty,
            flags,
            align,
            tag,
            addr,
        } => InstData::Load {
            ty,
            flags,
            align,
            tag,
            addr: map(addr)?,
        },
        | InstData::Store {
            ty,
            flags,
            align,
            tag,
            args: [value, addr],
        } => InstData::Store {
            ty,
            flags,
            align,
            tag,
            args: [map(value)?, map(addr)?],
        },
        | InstData::MemoryRange {
            opcode,
            flags,
            align,
            args: [a, b, c],
        } => InstData::MemoryRange {
            opcode,
            flags,
            align,
            args: [map(a)?, map(b)?, map(c)?],
        },
        | InstData::Apply { args: [a, b, c] } => InstData::Apply {
            args: [map(a)?, map(b)?, map(c)?],
        },
        | other => other,
    })
}
