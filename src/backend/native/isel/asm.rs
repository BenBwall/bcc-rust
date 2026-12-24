//! Inline assembly: each operand of an `asm` instruction gets a fixed
//! location before selection emits it, so the allocator sees only
//! physical registers at the statement, as at a call.
//!
//! Register operands take the register their constraint names, or a free
//! one of their class, chosen most constrained operand first with
//! backtracking (`choose_registers`); every operand gets its own register,
//! except that an output may share an input's fixed register when it is not
//! early-clobber (GCC's `cpuid` idiom, `"=a"(eax) : "a"(leaf)`) and a tied
//! input shares its output's. `%rsp`, `%rbp` (the frame pointer) and the
//! allocator's spill scratch registers (`%xmm14`, `%xmm15`, and `%r10` and
//! `%r11` unless an operand fixes either, `spill_scratch`) are never
//! assigned, except that a `%ymm` or `%zmm` operand, loaded from and stored
//! to its object right beside the statement, may take `%xmm14` or `%xmm15`
//! when no other register is free. Inputs are
//! materialized first and then copied into their registers; a memory
//! operand in a frame object or at a defined symbol is written as that
//! operand, any other passes its address in a register (shared by operands
//! at one address, as a `+m` output and its read), and immediates are
//! written into the template. The [`MInst::InlineAsm`] reads the input
//! registers and writes the output and clobbered ones; right after it, flag
//! outputs are read with `setcc`, register outputs are copied into virtual
//! registers, and each is stored to its output pointer.
//!
//! An x87 operand (`t`, `u`, `f`) takes no allocated register: the x87
//! stack is empty between instructions, so the statement's
//! [`X87Plan`] says where each one sits. The inputs are pushed from the
//! scratch bytes before the statement, deepest first; the template names
//! each by its position (`%st`, `%st(1)`); after it the outputs are popped
//! into their output pointers, top first, and then the inputs the template
//! did not pop, which leaves the stack empty again. Operands that repeat
//! one value in one register share its place.
//!
//! A statement with goto labels reaches those pops on every path, its
//! labels being stubs inside the template, so the template leaves the
//! same stack on each exit, as GCC assumes. The exception is an output
//! pushed without any x87 input (`"=t"` after `fld1`): the template may
//! jump before it pushes, so the code after the template pops the
//! output only when `%st` holds a value ([`Selector::x87_optional_output`]).
//! That holds for one output, on the stack at every exit or at none; two
//! such outputs, one beside an x87 input (`fsincos`) and one beside a
//! flag output are refused.
//!
//! The listing writes the template with each operand substituted
//! (`emit.rs`). The direct object encoder reads only the emitter's own
//! vocabulary, so a module with inline assembly is assembled by the bundled
//! clang, as one with file-scope assembly is.
//!
//! GNU extension: GCC manual, "Extended Asm", "Constraints for asm
//! Operands", "x86 Operand Modifiers", "Flag Output Operands" and "x86
//! Floating-Point asm Operands".

use std::fmt::Write as _;

use super::{
    AddrBase,
    Construct,
    Selector,
    ValueKind,
    class_of,
    width,
};
use crate::{
    backend::native::{
        conv::{
            SCRATCH,
            SCRATCH_XMM,
        },
        mir::{
            AsmLocation,
            AsmMachine,
            Base,
            Cond,
            FrameObject,
            MInst,
            Mem,
            Operand,
            PReg,
            PRegSet,
            Reg,
            RegClass,
            SymbolRef,
            VectorForm,
            Width,
        },
    },
    ir::{
        ASM_CONDITIONS,
        AsmConstraint,
        AsmTemplatePiece as TemplatePiece,
        Body,
        InstData,
        Module,
        Value,
        X87Fault,
        X87Plan,
        asm_template_pieces as template_pieces,
    },
    util::bump::{
        ArenaString,
        ArenaVec,
        Bump,
    },
};

impl Selector<'_, '_, '_> {
    /// Selects an `asm` instruction.
    pub(super) fn inline_asm(&mut self, data: InstData) -> Result<(), Construct> {
        let InstData::InlineAsm { asm, args } = data else {
            return Err(Construct::Opcode(data.opcode()));
        };
        let descriptor = *self.module.inline_asm(asm);
        let values = self.body.value_list(args);
        let operands = descriptor.operands;
        let clobbers = descriptor.clobbers;
        let clobbered =
            PRegSet::from_bits(u32::from(clobbers.general) | ((clobbers.sse & 0xFFFF) << 16));
        if clobbered.contains(PReg::Rsp) || clobbered.contains(PReg::Rbp) {
            return Err(Construct::InlineAsm("a clobbered %rsp or %rbp"));
        }
        // The x87 operands' places on the register stack, which is empty
        // between instructions (`isel/x87.rs`).
        let x87 = match descriptor.x87_plan(values) {
            | Some(Ok(plan)) => Some(plan),
            | Some(Err(fault)) => return Err(Construct::InlineAsm(x87_refusal(fault))),
            | None => None,
        };
        let stack_position = |index: usize| {
            let operand = u32::try_from(descriptor.x87_shared(values, index)).ok()?;
            x87.and_then(|plan| plan.position(operand))
        };
        // With goto labels, outputs that replace no input may be missing
        // after a jump.
        let optional = x87.filter(|plan| descriptor.jumps && plan.tied() < plan.exit().len());
        if let Some(plan) = optional {
            if !plan.entry().is_empty() {
                return Err(Construct::InlineAsm(
                    "x87 outputs beside x87 inputs in a statement with goto labels",
                ));
            }
            if operands
                .iter()
                .any(|operand| matches!(operand.constraint, AsmConstraint::Flag(_)))
            {
                return Err(Construct::InlineAsm(
                    "x87 outputs beside flag outputs in a statement with goto labels",
                ));
            }
            // One test of `%st` cannot tell which of two outputs a path
            // pushed.
            if plan.exit().len() > 1 {
                return Err(Construct::InlineAsm(
                    "more than one x87 output in a statement with goto labels",
                ));
            }
        }
        // The registers no operand may take, and those outputs and inputs
        // hold.
        let reserved = clobbered
            .with(PReg::Rsp)
            .with(PReg::Rbp)
            .with(self.func.scratch[0])
            .with(self.func.scratch[1])
            .with(SCRATCH_XMM[0])
            .with(SCRATCH_XMM[1]);
        let mut outputs = PRegSet::EMPTY;
        let mut inputs = PRegSet::EMPTY;
        let mut early = PRegSet::EMPTY;
        let mut registers = ArenaVec::with_capacity_in(operands.len(), self.arena);
        registers.resize(operands.len(), None);
        // Whether a scalar output of the statement is copied out of an SSE
        // register into a virtual one, which may need the SSE spill scratch
        // registers; 16-byte and vector outputs are stored from theirs.
        let sse_outputs = operands.iter().any(|operand| {
            operand.output
                && matches!(
                    operand.constraint,
                    AsmConstraint::Sse | AsmConstraint::SseRegister(_)
                )
                && !matches!(operand.ty, crate::ir::Type::I128 | crate::ir::Type::F128)
        });
        // Fixed registers first, so the free choices avoid them.
        for (index, operand) in operands.iter().enumerate() {
            let register = match operand.constraint {
                | AsmConstraint::General(mask) if mask.is_power_of_two() =>
                    PReg::ALL[mask.trailing_zeros() as usize],
                // A local register variable's SSE register.
                | AsmConstraint::SseRegister(number)
                | AsmConstraint::Vector {
                    register: Some(number),
                    ..
                } => {
                    if number >= 16 {
                        return Err(Construct::InlineAsm(
                            "an operand in a register variable in %xmm16-%xmm31",
                        ));
                    }
                    let register = PReg::ALL[16 + usize::from(number)];
                    // A vector or 16-byte value moves between memory and
                    // the register right beside the statement, so it may
                    // hold a spill scratch register, as a vector may when
                    // chosen freely; a scalar is copied from a virtual
                    // register, which may need one.
                    if SCRATCH_XMM.contains(&register) {
                        let moved = matches!(operand.constraint, AsmConstraint::Vector { .. })
                            || matches!(operand.ty, crate::ir::Type::I128 | crate::ir::Type::F128);
                        if !moved || sse_outputs {
                            return Err(Construct::InlineAsm(
                                "a scalar operand, or an operand beside a scalar SSE output, in a \
                                 register variable in %xmm14 or %xmm15",
                            ));
                        }
                        if clobbered.contains(register)
                            || outputs.contains(register)
                            || inputs.contains(register)
                        {
                            return Err(Construct::InlineAsm(
                                "operands that need the same register",
                            ));
                        }
                        registers[index] = Some(register);
                        if operand.output {
                            outputs = outputs.with(register);
                            if operand.early_clobber {
                                early = early.with(register);
                            }
                        } else {
                            inputs = inputs.with(register);
                        }
                        continue;
                    }
                    register
                },
                | _ => continue,
            };
            // Two inputs that are one value hold one fixed register: a
            // global register variable named twice (`"r" (x), "r" (x)`).
            let repeated = !operand.output
                && self.func.fixed.contains(register)
                && (0..index).any(|earlier| {
                    registers[earlier] == Some(register)
                        && !operands[earlier].output
                        && values[earlier] == values[index]
                });
            let taken = if operand.output {
                outputs.contains(register) || (operand.early_clobber && inputs.contains(register))
            } else {
                (inputs.contains(register) && !repeated) || early.contains(register)
            };
            if reserved.contains(register) || taken {
                return Err(Construct::InlineAsm("operands that need the same register"));
            }
            registers[index] = Some(register);
            if operand.output {
                outputs = outputs.with(register);
                if operand.early_clobber {
                    early = early.with(register);
                }
            } else {
                inputs = inputs.with(register);
            }
        }
        // The operands that take a free register of their class, with the
        // registers each may take, most constrained first.
        let taken = outputs.union(inputs);
        let mut pending = ArenaVec::new_in(self.arena);
        for (index, (operand, &value)) in operands.iter().zip(values).enumerate() {
            if registers[index].is_some() {
                continue;
            }
            let (class, mask) = match operand.constraint {
                | AsmConstraint::General(mask) => (RegClass::Gpr, mask),
                | AsmConstraint::Sse
                | AsmConstraint::SseRegister(_)
                | AsmConstraint::Vector { .. } => (RegClass::Xmm, u16::MAX),
                // A frame object or a defined symbol is addressed directly,
                // and operands at one address (a `+m` output and its read)
                // share the register that holds it.
                | AsmConstraint::Memory
                    if self.direct_memory(value).is_some()
                        || shared_address(operands, values, index).is_some() =>
                    continue,
                // The address of a memory operand.
                | AsmConstraint::Memory => (RegClass::Gpr, AsmConstraint::ANY_GENERAL),
                | AsmConstraint::Tied(_)
                | AsmConstraint::Immediate
                | AsmConstraint::Flag(_)
                | AsmConstraint::X87(_) => continue,
            };
            let order = match class {
                | RegClass::Gpr => self.conv.allocation,
                | RegClass::Xmm => self.conv.float_allocation,
            };
            let allowed = |register: PReg| {
                (class == RegClass::Xmm || mask & (1 << register.index()) != 0)
                    && !reserved.contains(register)
                    && !self.func.fixed.contains(register)
            };
            let mut candidates = ArenaVec::new_in(self.arena);
            candidates.extend(
                order
                    .iter()
                    .copied()
                    .filter(|&register| allowed(register) && !taken.contains(register)),
            );
            let primary = candidates.len();
            // Tried after the allocation order, so that a statement that has
            // an assignment without them keeps it: the default scratch
            // registers where the function gave them up, and, for an output
            // that is not early-clobber, the registers fixed inputs hold,
            // since the statement reads its inputs before it writes.
            // A vector moves between its object and its register with no
            // other instruction that could need the spill scratch registers
            // between them, so it may take `%xmm14` or `%xmm15` once the
            // allocation order is exhausted, unless another output of the
            // statement is copied out of an SSE register.
            if matches!(operand.constraint, AsmConstraint::Vector { .. }) && !sse_outputs {
                candidates.extend(SCRATCH_XMM.into_iter().filter(|&register| {
                    !clobbered.contains(register) && !taken.contains(register)
                }));
            }
            if class == RegClass::Gpr {
                if self.func.scratch != SCRATCH {
                    candidates.extend(
                        SCRATCH
                            .into_iter()
                            .filter(|&register| allowed(register) && !taken.contains(register)),
                    );
                }
                if operand.output
                    && !operand.early_clobber
                    && operand.constraint != AsmConstraint::Memory
                {
                    let shared = inputs
                        .iter()
                        .filter(|&register| !outputs.contains(register) && allowed(register));
                    candidates.extend(shared);
                }
            }
            pending.push((index, candidates, primary));
        }
        pending.sort_by_key(|&(_, _, primary)| primary);
        let chosen = choose_registers(&pending, self.arena).ok_or(Construct::InlineAsm(
            "more register operands than free registers",
        ))?;
        for (&(index, _, _), &register) in pending.iter().zip(&chosen) {
            registers[index] = Some(register);
            let operand = operands[index];
            if operand.output && operand.constraint != AsmConstraint::Memory {
                outputs = outputs.with(register);
            } else {
                inputs = inputs.with(register);
            }
        }
        // Tied inputs and shared addresses take their operand's register.
        for (index, operand) in operands.iter().enumerate() {
            match operand.constraint {
                | AsmConstraint::Tied(_) if stack_position(index).is_some() => {},
                | AsmConstraint::Tied(output) => {
                    let register = registers[output as usize]
                        .ok_or(Construct::InlineAsm("a tied input without a register"))?;
                    inputs = inputs.with(register);
                    registers[index] = Some(register);
                },
                | AsmConstraint::Memory if registers[index].is_none() =>
                    if let Some(earlier) = shared_address(operands, values, index) {
                        registers[index] = registers[earlier];
                    },
                | _ => {},
            }
        }
        // Inputs and addresses are materialized before any register is set.
        let mut moves = ArenaVec::with_capacity_in(operands.len(), self.arena);
        // The 16-byte inputs of SSE registers, each stored to a temporary
        // from which `movups` loads its register.
        let mut quadwords = ArenaVec::new_in(self.arena);
        // The vector inputs of `%ymm` and `%zmm` registers, loaded from
        // their objects with `vmovups`.
        let mut vectors = ArenaVec::new_in(self.arena);
        let mut locations = ArenaVec::with_capacity_in(operands.len(), self.arena);
        for (index, (operand, &value)) in operands.iter().zip(values).enumerate() {
            let register = registers[index];
            let location = match operand.constraint {
                | AsmConstraint::Memory => match self.direct_memory(value) {
                    | Some(mem) => AsmLocation::Mem(mem),
                    | None => {
                        let register = register.expect("a memory operand has an address register");
                        if shared_address(operands, values, index).is_none() {
                            moves.push((register, Operand::Reg(self.reg(value))));
                        }
                        AsmLocation::Mem(Mem::new(Base::Reg(Reg::Phys(register)), 0))
                    },
                },
                | AsmConstraint::Immediate => self.immediate(value)?,
                | AsmConstraint::Flag(_) => AsmLocation::None,
                | AsmConstraint::X87(_) | AsmConstraint::Tied(_)
                    if stack_position(index).is_some() =>
                    AsmLocation::X87(stack_position(index).unwrap_or(0)),
                // A vector, or an input tied to one, in the register of its
                // width; an input is loaded from the object at its `ptr`.
                | AsmConstraint::Vector { .. } | AsmConstraint::Tied(_)
                    if let Some(bytes) = vector_bytes(operands, index, bytes_of(operand)) =>
                {
                    let register = register.expect("a vector operand has a register");
                    if !operand.output {
                        vectors.push((register, vector_form(bytes), self.address(value)));
                    }
                    AsmLocation::Vector(register, bytes)
                },
                | _ => {
                    let register = register.expect("a register operand has a register");
                    if !operand.output && sse_quadword(register, operand.ty) {
                        let mem = self.wide_temporary();
                        self.pair_store(operand.ty, value, mem);
                        quadwords.push((register, mem));
                    } else if !operand.output {
                        let source = if class_of(operand.ty) == RegClass::Xmm {
                            Operand::Reg(self.reg(value))
                        } else {
                            self.operand(value, Width::B64)
                        };
                        moves.push((register, source));
                    }
                    AsmLocation::Reg(register, width(operand.ty))
                },
            };
            locations.push(location);
        }
        let template = match optional {
            | Some(plan) => self.x87_optional_output(&plan, &descriptor, values, &mut locations)?,
            | None => self.arena.alloc_str(descriptor.template),
        };
        check_template(template, &locations)?;
        let index = u32::try_from(self.func.asm.len()).expect("asm statements fit u32");
        self.func.asm.push(AsmMachine {
            template,
            operands: locations.leak(),
        });
        // The x87 inputs are pushed deepest first, before any register is
        // set: the pushes read virtual registers and the scratch bytes.
        if let Some(plan) = x87 {
            for &input in plan.entry().iter().rev() {
                self.x87_push_float(values[input as usize]);
            }
        }
        for &(register, source) in &moves {
            if let Operand::Reg(Reg::Virt(vreg)) = source {
                self.func.hint(vreg, Reg::Phys(register));
            }
            let inst = if register.class() == RegClass::Xmm {
                MInst::XMov {
                    width: Width::B64,
                    dst:   Reg::Phys(register),
                    src:   source,
                }
            } else {
                MInst::Mov {
                    width: Width::B64,
                    dst:   Reg::Phys(register),
                    src:   source,
                }
            };
            self.emit(inst);
        }
        for &(register, mem) in &quadwords {
            self.emit(MInst::VectorMove {
                form: VectorForm::Sse,
                load: true,
                reg: Reg::Phys(register),
                mem,
            });
        }
        for &(register, form, mem) in &vectors {
            self.emit(MInst::VectorMove {
                form,
                load: true,
                reg: Reg::Phys(register),
                mem,
            });
        }
        let used = moves
            .iter()
            .map(|&(register, _)| register)
            .chain(quadwords.iter().map(|&(register, _)| register))
            .chain(vectors.iter().map(|&(register, ..)| register))
            .fold(PRegSet::EMPTY, PRegSet::with);
        let defined = registers
            .iter()
            .zip(operands)
            .filter(|(_, operand)| operand.output && operand.constraint != AsmConstraint::Memory)
            .filter_map(|(&register, _)| register)
            .fold(clobbered, PRegSet::with);
        self.emit(MInst::InlineAsm {
            index,
            uses: used,
            defs: defined,
        });
        // Flags first: nothing may run between the statement and `setcc`.
        let mut results = ArenaVec::with_capacity_in(operands.len(), self.arena);
        for (index, (operand, &pointer)) in operands.iter().zip(values).enumerate() {
            if !operand.output {
                continue;
            }
            match operand.constraint {
                | AsmConstraint::Flag(condition) => {
                    let dst = self.vreg();
                    self.set_condition(condition_code(condition), dst);
                    results.push((dst, pointer, operand.ty));
                },
                | AsmConstraint::Memory | AsmConstraint::X87(_) => {},
                // A vector output is stored to its object from its register.
                | AsmConstraint::Vector { bytes, .. } => {
                    let register = registers[index].expect("a vector output has a register");
                    let mem = self.address(pointer);
                    self.emit(MInst::VectorMove {
                        form: vector_form(bytes),
                        load: false,
                        reg: Reg::Phys(register),
                        mem,
                    });
                },
                // A 16-byte output is stored from its register with `movups`.
                | _ if let Some(register) = registers[index]
                    && sse_quadword(register, operand.ty) =>
                {
                    let mem = self.address(pointer);
                    self.emit(MInst::VectorMove {
                        form: VectorForm::Sse,
                        load: false,
                        reg: Reg::Phys(register),
                        mem,
                    });
                },
                | _ => {
                    let register = registers[index].expect("a register output has a register");
                    let dst = self.vreg_for(operand.ty);
                    self.copy(dst, Reg::Phys(register));
                    results.push((dst, pointer, operand.ty));
                },
            }
        }
        // The statement left values in the upper halves of the vector
        // registers, and its outputs are stored: `vzeroupper` spares the
        // SSE code after it the transition, as GCC and Clang do before
        // returning. It keeps the low 128 bits, where any scalar lives.
        if operands
            .iter()
            .any(|operand| matches!(operand.constraint, AsmConstraint::Vector { .. }))
        {
            self.emit(MInst::VZero { all: false });
        }
        if let Some(plan) = x87
            && optional.is_none()
        {
            self.x87_results(&plan, operands, values);
        }
        for (register, pointer, ty) in results {
            let mem = self.address(pointer);
            let inst = if ty.is_float() {
                MInst::XStore {
                    width: width(ty),
                    dst:   mem,
                    src:   register,
                }
            } else {
                MInst::Store {
                    width: width(ty),
                    dst:   mem,
                    src:   Operand::Reg(register),
                }
            };
            self.emit(inst);
        }
        Ok(())
    }

    /// Empties the x87 stack after a statement: each output is popped
    /// into its output pointer, top first, and then each input the
    /// template left is popped. `fstp` changes no flag (Intel SDM Vol. 2,
    /// FST/FSTP), so the flag outputs may be read before or after.
    /// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
    fn x87_results(
        &mut self,
        plan: &X87Plan,
        operands: &[crate::ir::AsmOperand],
        values: &[Value],
    ) {
        for &output in plan.exit() {
            let mem = self.address(values[output as usize]);
            self.x87_pop_float(operands[output as usize].ty, mem);
        }
        for _ in 0..plan.remaining() {
            self.emit(MInst::X87Pop);
        }
    }
}

impl<'a> Selector<'a, '_, '_> {
    /// The template of a statement with goto labels whose one x87 output
    /// replaces no input, followed by the code that pops it unless `%st`
    /// is empty; the output's object becomes a further operand of the
    /// template. The template may jump to a label before it pushes the
    /// output (GCC manual, "Goto Labels": an output a path neither sets
    /// nor uses is fine), and GCC programs push it on every path and read
    /// it at the label, so the stack is not known here.
    ///
    /// The contract is that each exit of the template, the labels
    /// included, leaves the x87 stack empty or holding the output alone.
    /// A statement with two such outputs is refused: a path may push
    /// either, both or neither, which the test of `%st` cannot tell
    /// apart.
    ///
    /// `fxam` sets C3 and C0 and clears C2 for an empty `%st` (Intel SDM
    /// Vol. 2, FXAM), bits 14, 8 and 10 of the status word `fnstsw`
    /// stores; none of the three instructions faults on an empty register.
    /// The status word is stored in the output's object, which the pop
    /// then overwrites or the path leaves without a value. The comparison
    /// writes the flags, which every x86 statement clobbers. For `asm goto
    /// ("jne %l1; fld1" : "=t" (x) : ...)`, with `x` a `double` at
    /// `-8(%rbp)`, the code after the label stubs is:
    ///
    /// ```text
    ///     fxam
    ///     fnstsw -8(%rbp)
    ///     andw $0x4500, -8(%rbp)
    ///     cmpw $0x4100, -8(%rbp)
    ///     je .Lbcc_x87_empty0
    ///     fstpl -8(%rbp)
    /// .Lbcc_x87_empty0:
    /// ```
    /// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
    #[inline(never)]
    fn x87_optional_output(
        &self,
        plan: &X87Plan,
        descriptor: &crate::ir::InlineAsm<'_>,
        values: &[Value],
        locations: &mut ArenaVec<'_, AsmLocation>,
    ) -> Result<&'a str, Construct> {
        let mut text = ArenaString::new_in(self.arena);
        text.push_str(descriptor.template);
        let &[output] = plan.exit() else {
            return Err(Construct::InlineAsm(
                "more than one x87 output in a statement with goto labels",
            ));
        };
        let mem = self
            .direct_memory(values[output as usize])
            .ok_or(Construct::InlineAsm(
                "an x87 output outside the frame in a statement with goto labels",
            ))?;
        let object = locations.len();
        locations.push(AsmLocation::Mem(mem));
        let suffix = match descriptor.operands[output as usize].ty {
            | crate::ir::Type::F32 => 's',
            | crate::ir::Type::F64 => 'l',
            | _ => 't',
        };
        _ = write!(
            text,
            "\n\tfxam\n\tfnstsw ${object}\n\tandw $$0x4500, ${object}\n\tcmpw $$0x4100, \
             ${object}\n\tje {X87_EMPTY}${{:uid}}\n\tfstp{suffix} ${object}"
        );
        _ = write!(text, "\n{X87_EMPTY}${{:uid}}:");
        Ok(text.into_str())
    }
}

impl Selector<'_, '_, '_> {
    /// The memory operand of a frame object or a symbol the function
    /// addresses directly (`%rip`-relative), which needs no register.
    fn direct_memory(&self, value: Value) -> Option<Mem> {
        match self.kind(value) {
            | ValueKind::Addr(AddrBase::Slot(slot), disp)
                if disp.unsigned_abs() < MAX_DIRECT.unsigned_abs() =>
                Some(Mem::new(
                    Base::Frame(FrameObject::Slot(slot)),
                    i32::try_from(disp).ok()?,
                )),
            | ValueKind::Addr(AddrBase::Symbol(symbol), disp)
                if disp.unsigned_abs() < MAX_DIRECT.unsigned_abs() && self.direct(symbol) =>
                Some(Mem::new(
                    Base::Symbol(SymbolRef::Ir(symbol)),
                    i32::try_from(disp).ok()?,
                )),
            | _ => None,
        }
    }

    /// The location of an immediate: an integer, or a symbol's address
    /// with an offset.
    fn immediate(&mut self, value: Value) -> Result<AsmLocation, Construct> {
        let ty = self.ty(value);
        match self.kind(value) {
            | ValueKind::Const(bits) => {
                let shift = 64 - ty.bits();
                Ok(AsmLocation::Imm((bits.cast_signed() << shift) >> shift))
            },
            | ValueKind::Addr(AddrBase::Symbol(symbol), disp) =>
                Ok(AsmLocation::Symbol(SymbolRef::Ir(symbol), disp)),
            | _ => Err(Construct::InlineAsm(
                "an immediate that is not a constant or symbol",
            )),
        }
    }
}

/// The general spill scratch registers of a function (`MFunction::scratch`):
/// `%r11` and `%r10`, or, when an operand of its inline assembly is fixed in
/// either (a local register variable, as musl passes a system call's fourth
/// argument in `%r10`), the last two callee-saved registers of the
/// allocation order that no operand of the function's inline assembly is
/// fixed in, none clobbers, and no global register variable holds. They stay
/// out of the allocator's pools there, and the prologue saves them once spill
/// code writes them, like any callee-saved register. A clobbered `%r10` or
/// `%r11` keeps the usual pair: a scratch register holds a value only within
/// the one instruction it is loaded for, never across a statement. A function
/// that fixes operands in every candidate is refused.
/// GNU extension: GCC manual, "Specifying Registers for Local Variables".
pub(super) fn spill_scratch(
    module: &Module<'_>,
    body: &Body<'_>,
    fixed: PRegSet,
) -> Result<[PReg; 2], Construct> {
    let mut pinned = PRegSet::EMPTY;
    let mut clobbered = PRegSet::EMPTY;
    for block in body.blocks() {
        for &inst in body.block_insts(block) {
            if let InstData::InlineAsm { asm, .. } = *body.inst(inst) {
                let descriptor = module.inline_asm(asm);
                clobbered =
                    clobbered.union(PRegSet::from_bits(u32::from(descriptor.clobbers.general)));
                for operand in descriptor.operands {
                    if let AsmConstraint::General(mask) = operand.constraint
                        && mask.is_power_of_two()
                    {
                        pinned = pinned.with(PReg::ALL[mask.trailing_zeros() as usize]);
                    }
                }
            }
        }
    }
    if !SCRATCH.iter().any(|&register| pinned.contains(register)) {
        return Ok(SCRATCH);
    }
    let mut free = ALTERNATE_SCRATCH.into_iter().filter(|&register| {
        !pinned.contains(register) && !clobbered.contains(register) && !fixed.contains(register)
    });
    match (free.next(), free.next()) {
        | (Some(first), Some(second)) => Ok([first, second]),
        | _ => Err(Construct::InlineAsm(
            "operands fixed in %r10 or %r11 and fewer than two of %rbx and %r12-%r15 free for \
             spill code",
        )),
    }
}

/// The spill scratch candidates of a function whose inline assembly fixes
/// an operand in `%r10` or `%r11`: callee-saved in both conventions, so a
/// call, the static chain and the argument registers leave them alone, and
/// last in the allocation order first, so the allocator loses the registers
/// it would have reached for last.
const ALTERNATE_SCRATCH: [PReg; 5] = [PReg::R15, PReg::R14, PReg::R13, PReg::R12, PReg::Rbx];

/// Gives each pending operand a distinct register from its candidates,
/// none in `taken`: a depth-first search over the operands, most
/// constrained first, that backtracks when one has no register left, as
/// GCC's allocator finds an assignment a greedy choice in operand order can
/// miss (an unrestricted output taking the one register a `Q` input
/// could use). Each operand's candidates already leave out the registers
/// fixed operands take, but for the fixed inputs' an output may share.
/// `None` when there is no assignment, or after a bounded number of steps.
fn choose_registers<'a>(
    pending: &[(usize, ArenaVec<'_, PReg>, usize)],
    arena: &'a Bump,
) -> Option<ArenaVec<'a, PReg>> {
    const MAX_STEPS: u32 = 1 << 16;
    let mut chosen = ArenaVec::with_capacity_in(pending.len(), arena);
    let mut next = ArenaVec::with_capacity_in(pending.len(), arena);
    next.resize(pending.len(), 0_usize);
    let mut used = PRegSet::EMPTY;
    let mut steps = 0;
    while chosen.len() < pending.len() {
        steps += 1;
        if steps > MAX_STEPS {
            return None;
        }
        let depth = chosen.len();
        let candidates = &pending[depth].1;
        let found = candidates[next[depth]..]
            .iter()
            .position(|&register| !used.contains(register));
        match found {
            | Some(offset) => {
                let register = candidates[next[depth] + offset];
                next[depth] += offset + 1;
                used = used.with(register);
                chosen.push(register);
                if let Some(slot) = next.get_mut(depth + 1) {
                    *slot = 0;
                }
            },
            | None => {
                let register = chosen.pop()?;
                used = used.without(register);
            },
        }
    }
    Some(chosen)
}

/// The prefix of the local label after the pops of a goto statement's
/// optional x87 outputs; `.L` keeps it out of the symbol table.
const X87_EMPTY: &str = ".Lbcc_x87_empty";

/// The largest displacement a direct memory operand folds, leaving room
/// for the `H` modifier's eight bytes and the frame offset.
const MAX_DIRECT: i64 = 1 << 30;

/// An earlier memory operand at the same address as operand `index`.
fn shared_address(
    operands: &[crate::ir::AsmOperand],
    values: &[Value],
    index: usize,
) -> Option<usize> {
    (0..index).find(|&earlier| {
        operands[earlier].constraint == AsmConstraint::Memory && values[earlier] == values[index]
    })
}

/// Checks that the native listing can write every operand reference of
/// the template: the modifiers each location takes, and no reference to a
/// flag output, which has no location in the template.
fn check_template(template: &str, locations: &[AsmLocation]) -> Result<(), Construct> {
    for piece in template_pieces(template) {
        let Ok(TemplatePiece::Operand { operand, modifier }) = piece else {
            if piece.is_err() {
                return Err(Construct::InlineAsm("a malformed template"));
            }
            continue;
        };
        let location = locations
            .get(operand as usize)
            .copied()
            .unwrap_or(AsmLocation::None);
        if !location.writes(modifier) {
            return Err(Construct::InlineAsm(
                "an operand modifier the native listing does not write",
            ));
        }
    }
    Ok(())
}

/// Why the native back end refuses a statement whose x87 operands break
/// a rule of GCC's, which semantic analysis reports first under the GCC
/// identity.
fn x87_refusal(fault: X87Fault) -> &'static str {
    match fault {
        | X87Fault::Impossible(_) => "x87 operands that need the same register",
        | X87Fault::OutputClass(_) => "an x87 output in no single register (`=f`)",
        | X87Fault::OutputsNotAtTop => "x87 outputs that are not the top of the stack",
        | X87Fault::PoppedNotAtTop => "popped x87 inputs that are not the top of the stack",
        | X87Fault::UsedNotAtTop => "`t` and `u` inputs that are not the top of the stack",
        | X87Fault::EarlyClobber(_) => "an x87 output in the register of an input not tied to it",
        | X87Fault::SharedInput(_) => "x87 inputs of different values in one register",
        | X87Fault::FloatingInput(_) => "an `f` input with no x87 register apart from the outputs'",
    }
}

/// The condition code of a flag output.
fn condition_code(condition: u8) -> Cond {
    match ASM_CONDITIONS[usize::from(condition)] {
        | "a" | "nbe" => Cond::A,
        | "ae" | "nb" | "nc" => Cond::Ae,
        | "b" | "c" | "nae" => Cond::B,
        | "be" | "na" => Cond::Be,
        | "e" | "z" => Cond::E,
        | "g" | "nle" => Cond::G,
        | "ge" | "nl" => Cond::Ge,
        | "l" | "nge" => Cond::L,
        | "le" | "ng" => Cond::Le,
        | "ne" | "nz" => Cond::Ne,
        | "no" => Cond::No,
        | "np" | "po" => Cond::Np,
        | "ns" => Cond::Ns,
        | "o" => Cond::O,
        | "p" | "pe" => Cond::P,
        | _ => Cond::S,
    }
}

/// Whether an operand of IR type `ty` in `register` is one of the 16-byte
/// values an SSE register holds whole (`__int128`, `__float128`, a vector),
/// which a temporary passes in and out, as GCC moves it with `movdqa`.
/// GNU extension: GCC manual, "Machine Constraints", x86 family (`x`).
/// The bytes of the vector register operand `index` takes: its own, or for
/// an input tied to a vector output that output's; `None` for any other
/// operand. `own` is the operand's own width if it is a vector.
fn vector_bytes(operands: &[crate::ir::AsmOperand], index: usize, own: Option<u8>) -> Option<u8> {
    match operands[index].constraint {
        | AsmConstraint::Vector { .. } => own,
        | AsmConstraint::Tied(output) => match operands.get(output as usize)?.constraint {
            | AsmConstraint::Vector { bytes, .. } => Some(bytes),
            | _ => None,
        },
        | _ => None,
    }
}

/// A vector operand's own width.
fn bytes_of(operand: &crate::ir::AsmOperand) -> Option<u8> {
    match operand.constraint {
        | AsmConstraint::Vector { bytes, .. } => Some(bytes),
        | _ => None,
    }
}

/// The form of a move of a vector of `bytes`: `vmovups` of a `%ymm` or,
/// with AVX-512F, a `%zmm` register.
fn vector_form(bytes: u8) -> VectorForm {
    if bytes == 64 {
        VectorForm::Evex512
    } else {
        VectorForm::Vex256
    }
}

fn sse_quadword(register: PReg, ty: crate::ir::Type) -> bool {
    register.class() == RegClass::Xmm && matches!(ty, crate::ir::Type::I128 | crate::ir::Type::F128)
}
