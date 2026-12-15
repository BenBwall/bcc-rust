//! Writing a draft back as a body.

use super::{
    Constant,
    Draft,
    Edge,
    PROVISIONAL_LOCATIONS,
    Term,
};
use crate::{
    ir::{
        Bits64,
        Block,
        DebugLoc,
        DeclaredVariable,
        Entity,
        FuncId,
        FunctionBuilder,
        Inst,
        InstData,
        Module,
        Opcode,
        SlotScope,
        StackSlot,
        Type,
        Value,
        VariablePlace,
    },
    util::bump::ArenaVec,
};

/// How the draft's blocks, values and stack slots are named in the new body.
struct Numbering<'s> {
    blocks: ArenaVec<'s, Option<Block>>,
    values: ArenaVec<'s, Option<Value>>,
    slots:  ArenaVec<'s, Option<StackSlot>>,
}

impl<'s> Draft<'_, 's> {
    /// Makes the draft the body of `func`, replacing the body it has. Live
    /// blocks keep their layout order and are renumbered without gaps; so are
    /// the values, in the order the textual form lists them: each block's
    /// parameters, then its instructions' results. Stack slots that remain
    /// keep their order.
    pub(in crate::optimizer) fn lower(&self, module: &mut Module<'_>, func: FuncId) {
        let inlined = self.resolve_inlined_locations(module.debug_info_mut().0);
        let finished = |location: Option<DebugLoc>| match location {
            | Some(id) if id.index() >= PROVISIONAL_LOCATIONS =>
                inlined[id.index() - PROVISIONAL_LOCATIONS],
            | location => location,
        };
        let mut builder = FunctionBuilder::new(module, func);
        let mut numbering = Numbering {
            blocks: ArenaVec::with_capacity_in(self.blocks.len(), self.scratch),
            values: ArenaVec::with_capacity_in(self.value_count(), self.scratch),
            slots:  ArenaVec::with_capacity_in(self.stack_slot_count(), self.scratch),
        };
        for index in 0..self.stack_slot_count() {
            let slot = StackSlot::new(index);
            let data = self.stack_slot(slot);
            numbering
                .slots
                .push((!self.is_stack_slot_removed(slot)).then(|| {
                    let new = builder.create_guarded_stack_slot(data);
                    let scope = self.slot_scope(slot);
                    if scope != SlotScope::TEMPORARY {
                        builder.set_slot_scope(new, scope);
                    }
                    new
                }));
        }
        builder.set_scope_extent(self.scope_extent());
        numbering.blocks.resize(self.blocks.len(), None);
        numbering.values.resize(self.value_count(), None);
        for block in self.alive_blocks() {
            numbering.blocks[block.index()] = Some(builder.create_block());
        }
        // Labels keep their numbers, so `block_addr` and relocations in
        // globals still name the same blocks.
        for &block in self.labels() {
            _ = builder.create_label(numbering.block(block));
        }
        // Reserve every value first, in listing order, so that an operand
        // defined in a later block (one the draft's layout puts after its
        // user) already has its number.
        for block in self.alive_blocks() {
            for &param in &self.block(block).params {
                numbering.values[param.index()] = Some(builder.reserve_value());
            }
            for &inst in &self.block(block).insts {
                if !self.is_removed(inst)
                    && let Some(result) = self.inst_result(inst)
                {
                    numbering.values[result.index()] = Some(builder.reserve_value());
                }
            }
        }
        for block in self.alive_blocks() {
            let new_block = numbering.block(block);
            for &param in &self.block(block).params {
                builder.define_block_param(
                    new_block,
                    numbering.values[param.index()].expect("reserved above"),
                    self.value_type(param),
                );
            }
        }
        for declared in self.variables() {
            let place = match declared.place {
                | VariablePlace::Slot(slot) =>
                    numbering.slots[slot.index()].map(VariablePlace::Slot),
                | VariablePlace::Address(value) =>
                    numbering.values[self.resolve(value).index()].map(VariablePlace::Address),
            };
            if let (Some(place), Some(location)) = (place, finished(Some(declared.location))) {
                builder.declare_variable(DeclaredVariable {
                    variable: declared.variable,
                    place,
                    location,
                });
            }
        }
        for block in self.alive_blocks() {
            builder.switch_to_block(numbering.block(block));
            let data = self.block(block);
            for &inst in &data.insts {
                if !self.is_removed(inst) {
                    builder.set_location(finished(self.location(inst)));
                    self.emit_inst(&mut builder, &numbering, inst);
                }
            }
            builder.set_location(finished(data.term_location));
            let guards_call = self.guarded_call(block).is_some();
            self.emit_terminator(&mut builder, &numbering, &data.term, guards_call);
        }
        builder.finish();
    }

    /// Appends `inst` with its operands renumbered.
    fn emit_inst(
        &self,
        builder: &mut FunctionBuilder<'_, '_>,
        numbering: &Numbering<'_>,
        inst: Inst,
    ) {
        let map = |value: Value| numbering.value(self.resolve(value));
        let result = self.inst_result(inst).map(|result| numbering.value(result));
        let original = *self.inst(inst);
        let data = if let Some(constant) = self.folded[inst.index()] {
            match constant {
                | Constant::Int(ty, bits) => constant_record(builder, Opcode::Iconst, ty, bits),
                | Constant::Poison(ty) => InstData::Nullary {
                    opcode: Opcode::Poison,
                    ty,
                },
            }
        } else {
            match original {
                | InstData::Binary {
                    opcode,
                    ty,
                    flags,
                    args: [a, b],
                } => InstData::Binary {
                    opcode,
                    ty,
                    flags,
                    args: [map(a), map(b)],
                },
                | InstData::VaArgAggregate { sig, list } => InstData::VaArgAggregate {
                    sig,
                    list: map(list),
                },
                | InstData::DynAlloca { ty, size, align } => InstData::DynAlloca {
                    ty,
                    size: map(size),
                    align,
                },
                | InstData::ObjectSize { ty, query, ptr } => InstData::ObjectSize {
                    ty,
                    query,
                    ptr: map(ptr),
                },
                | InstData::IsConstant { arg } => InstData::IsConstant { arg: map(arg) },
                | InstData::Unary { opcode, ty, arg } => InstData::Unary {
                    opcode,
                    ty,
                    arg: map(arg),
                },
                | InstData::IntCompare {
                    cond,
                    ty,
                    args: [a, b],
                } => InstData::IntCompare {
                    cond,
                    ty,
                    args: [map(a), map(b)],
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
                    args: [map(a), map(b)],
                },
                | InstData::Select {
                    ty,
                    args: [cond, a, b],
                } => InstData::Select {
                    ty,
                    args: [map(cond), map(a), map(b)],
                },
                | InstData::Apply { args } => InstData::Apply {
                    args: args.map(map),
                },
                | InstData::Const { opcode, ty, .. } | InstData::WideConst { opcode, ty, .. } =>
                    constant_record(
                        builder,
                        opcode,
                        ty,
                        self.const_bits(inst).unwrap_or_default(),
                    ),
                | InstData::StackAddr { slot } => InstData::StackAddr {
                    slot: numbering.slot(slot),
                },
                | InstData::Nullary { .. }
                | InstData::LandingPad
                | InstData::GlobalAddr { .. }
                | InstData::FuncAddr { .. }
                | InstData::BlockAddr { .. } => original,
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
                    addr: map(addr),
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
                    args: [map(value), map(addr)],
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
                    args: [map(a), map(b), map(c)],
                },
                | InstData::Atomic { args, .. } => {
                    let values = self.mapped(self.call_operands(inst, args), &map);
                    let mut data = original;
                    if let InstData::Atomic { args, .. } = &mut data {
                        *args = builder.value_list(&values);
                    }
                    data
                },
                | InstData::Call { func, args, tail } => {
                    let args = self.mapped(self.call_operands(inst, args), &map);
                    InstData::Call {
                        func,
                        args: builder.value_list(&args),
                        tail,
                    }
                },
                | InstData::CallIndirect { sig, args, tail } => {
                    let args = self.mapped(self.call_operands(inst, args), &map);
                    InstData::CallIndirect {
                        sig,
                        args: builder.value_list(&args),
                        tail,
                    }
                },
                | InstData::InlineAsm { asm, args } => {
                    let args = self.mapped(self.call_operands(inst, args), &map);
                    InstData::InlineAsm {
                        asm,
                        args: builder.value_list(&args),
                    }
                },
                | InstData::Intrinsic {
                    intrinsic,
                    immediate,
                    args,
                } => {
                    let args = self.mapped(self.call_operands(inst, args), &map);
                    InstData::Intrinsic {
                        intrinsic,
                        immediate,
                        args: builder.value_list(&args),
                    }
                },
                | InstData::Jump { .. }
                | InstData::Brif { .. }
                | InstData::Switch { .. }
                | InstData::Return { .. }
                | InstData::IndirectBr { .. }
                | InstData::Try { .. }
                | InstData::Resume { .. }
                | InstData::Unreachable => unreachable!("terminators are not in a block's list"),
            }
        };
        let emitted = builder.insert_with_result(data, result);
        if matches!(data, InstData::Call { .. } | InstData::CallIndirect { .. })
            && let Some(id) = self.call_diagnostic(inst)
        {
            builder.set_call_diagnostic(emitted, id);
        }
    }

    /// Appends a block's terminator with its edges renumbered.
    fn emit_terminator(
        &self,
        builder: &mut FunctionBuilder<'_, '_>,
        numbering: &Numbering<'_>,
        term: &Term<'_>,
        guards_call: bool,
    ) {
        let map = |value: Value| numbering.value(self.resolve(value));
        let edge_args = |edge: &Edge<'_>| self.mapped(&edge.args, &map);
        match term {
            | Term::Jump(edge) => builder.jump(numbering.block(edge.target), &edge_args(edge)),
            | Term::Brif {
                cond,
                then,
                otherwise,
            } => builder.brif(
                map(*cond),
                (numbering.block(then.target), &edge_args(then)),
                (numbering.block(otherwise.target), &edge_args(otherwise)),
            ),
            | Term::Switch {
                value,
                default,
                cases,
            } => {
                let mut case_args: ArenaVec<'s, &'s [Value]> =
                    ArenaVec::with_capacity_in(cases.len(), self.scratch);
                for (_, edge) in cases {
                    case_args.push(
                        &*self
                            .scratch
                            .alloc_slice_fill_iter(edge.args.iter().map(|&arg| map(arg))),
                    );
                }
                let mut lowered = ArenaVec::with_capacity_in(cases.len(), self.scratch);
                for ((bits, edge), &args) in cases.iter().zip(&case_args) {
                    lowered.push((*bits as i128, numbering.block(edge.target), args));
                }
                builder.switch(
                    map(*value),
                    (numbering.block(default.target), &edge_args(default)),
                    &lowered,
                );
            },
            | Term::Return(value) => builder.ret(value.map(map)),
            | Term::IndirectBr { addr, dests } => {
                let mut lowered = ArenaVec::with_capacity_in(dests.len(), self.scratch);
                for edge in dests {
                    let args: &[Value] = self
                        .scratch
                        .alloc_slice_fill_iter(edge.args.iter().map(|&arg| map(arg)));
                    lowered.push((numbering.block(edge.target), args));
                }
                builder.indirect_br(map(*addr), &lowered);
            },
            | Term::Unreachable => builder.unreachable(),
            | Term::Resume(value) => builder.resume(map(*value)),
            | Term::Try { normal, unwind } if guards_call => builder.try_call(
                (numbering.block(normal.target), &edge_args(normal)),
                (numbering.block(unwind.target), &edge_args(unwind)),
            ),
            // The call was inlined or removed: nothing is left to unwind.
            | Term::Try { normal, .. } =>
                builder.jump(numbering.block(normal.target), &edge_args(normal)),
        }
    }

    /// `values` after replacement and renumbering.
    fn mapped(&self, values: &[Value], map: &impl Fn(Value) -> Value) -> ArenaVec<'s, Value> {
        let mut mapped = ArenaVec::with_capacity_in(values.len(), self.scratch);
        mapped.extend(values.iter().map(|&value| map(value)));
        mapped
    }
}

impl Numbering<'_> {
    fn block(&self, block: Block) -> Block {
        self.blocks[block.index()].expect("an edge leads to a live block")
    }

    fn value(&self, value: Value) -> Value {
        self.values[value.index()].expect("an operand is defined by a live instruction or block")
    }

    fn slot(&self, slot: StackSlot) -> StackSlot {
        self.slots[slot.index()].expect("a `stack_addr` names a stack slot that remains")
    }
}

/// The record of an integer or floating constant, with bits wider than 64 in
/// the constant pool.
fn constant_record(
    builder: &mut FunctionBuilder<'_, '_>,
    opcode: Opcode,
    ty: Type,
    bits: u128,
) -> InstData {
    match u64::try_from(bits) {
        | Ok(narrow) if ty.bits() <= 64 => InstData::Const {
            opcode,
            ty,
            bits: Bits64::new(narrow),
        },
        | _ => InstData::WideConst {
            opcode,
            ty,
            constant: builder.wide_constant(bits),
        },
    }
}
