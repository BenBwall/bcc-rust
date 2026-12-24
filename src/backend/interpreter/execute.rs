//! One instruction: reads its operands from the executing frame, applies
//! its semantics, and writes its result or transfers control.

use super::{
    Machine,
    arithmetic::{
        convert,
        float_binary,
        float_compare,
        float_negate,
        int_binary,
        int_compare,
    },
    host::Host,
    memory::truncate_u64,
    outcome::Termination,
    trap::{
        Fault,
        UbKind,
        Unsupported,
    },
    value::RuntimeValue,
};
use crate::{
    ir::{
        Body,
        Entity,
        FuncId,
        Inst,
        InstData,
        InstFlags,
        Opcode,
        Type,
        Value,
    },
    x87::X87,
};

impl Machine<'_, '_, '_> {
    /// Executes `inst`, the executing frame's current instruction, and says
    /// whether the program ended.
    #[expect(
        clippy::too_many_lines,
        reason = "One dispatch over every instruction form; each arm is short."
    )]
    pub(super) fn execute(
        &mut self,
        inst: Inst,
        host: &mut dyn Host,
    ) -> Result<Option<Termination>, Fault> {
        let body = self.body(self.frame().func);
        let result = body.inst_result(inst);
        let value = match *body.inst(inst) {
            | InstData::Binary {
                opcode,
                ty,
                flags,
                args: [a, b],
            } => {
                let (a, b) = (self.value(a), self.value(b));
                match opcode {
                    | _ if opcode.is_overflow() => match (a, b) {
                        | (RuntimeValue::Int(a), RuntimeValue::Int(b)) => RuntimeValue::Int(
                            u128::from(crate::ir::unsigned_overflow(opcode, ty, a, b)),
                        ),
                        | _ => RuntimeValue::Poison,
                    },
                    | Opcode::PtrAdd =>
                        self.memory
                            .ptr_add(a, b, flags.contains(InstFlags::INBOUNDS)),
                    // A size hint for `object_size`, which this interpreter
                    // answers without it.
                    | Opcode::Subobject | Opcode::Allocated => a,
                    | Opcode::VaCopy => {
                        self.va_copy(a, b)?;
                        return Ok(None);
                    },
                    | _ if opcode.is_int_binary() => int_binary(opcode, ty, flags, a, b)?,
                    | _ => {
                        let _mode = super::floating_environment::type_rounding(ty);
                        float_binary(opcode, ty, a, b)
                    },
                }
            },
            | InstData::Atomic {
                op,
                ty,
                args,
                align,
                ..
            } => {
                use crate::ir::{
                    AtomicOp as A,
                    IntCC,
                };
                if op.is_fence() {
                    return Ok(None);
                }
                if op.is_bytes() {
                    let args = body.value_list(args);
                    let mut values = [RuntimeValue::Poison; 4];
                    for (index, &arg) in args.iter().enumerate() {
                        values[index] = self.value(arg);
                    }
                    let value = self.memory.atomic_bytes(op, &values[..args.len()])?;
                    if let Some(result) = result {
                        self.set(result, value);
                    }
                    return Ok(None);
                }
                let args = body.value_list(args);
                let address = self.value(args[0]);
                if op == A::Store {
                    self.memory.store(ty, self.value(args[1]), address, align)?;
                    return Ok(None);
                }
                let old = self.memory.load(ty, address, align)?;
                if op != A::Load {
                    let operand = self.value(args[1]);
                    let updated = match op {
                        | A::Exchange => operand,
                        | A::CompareExchange => {
                            let expected = self.value(args[2]);
                            if old.is_poison() || expected.is_poison() {
                                return Err(UbKind::BranchOnPoison.into());
                            }
                            if old == expected { operand } else { old }
                        },
                        | A::Add | A::Sub | A::And | A::Or | A::Xor | A::Nand => {
                            let opcode = match op {
                                | A::Add => Opcode::Iadd,
                                | A::Sub => Opcode::Isub,
                                | A::And | A::Nand => Opcode::And,
                                | A::Or => Opcode::Or,
                                | _ => Opcode::Xor,
                            };
                            let value = int_binary(opcode, ty, InstFlags::empty(), old, operand)?;
                            if op == A::Nand {
                                int_binary(
                                    Opcode::Xor,
                                    ty,
                                    InstFlags::empty(),
                                    value,
                                    RuntimeValue::Int(ty.mask()),
                                )?
                            } else {
                                value
                            }
                        },
                        | A::Min | A::Max | A::Umin | A::Umax => {
                            let condition = match op {
                                | A::Min => IntCC::Slt,
                                | A::Max => IntCC::Sgt,
                                | A::Umin => IntCC::Ult,
                                | _ => IntCC::Ugt,
                            };
                            match int_compare(condition, ty, old, operand) {
                                | RuntimeValue::Int(1) => old,
                                | RuntimeValue::Int(_) => operand,
                                | _ => RuntimeValue::Poison,
                            }
                        },
                        | A::Fadd | A::Fsub => float_binary(
                            if op == A::Fadd {
                                Opcode::Fadd
                            } else {
                                Opcode::Fsub
                            },
                            ty,
                            old,
                            operand,
                        ),
                        | A::Fmin | A::Fmax => match (old, operand) {
                            | (RuntimeValue::F32(a), RuntimeValue::F32(b)) =>
                                RuntimeValue::F32(if op == A::Fmin { a.min(b) } else { a.max(b) }),
                            | (RuntimeValue::F64(a), RuntimeValue::F64(b)) =>
                                RuntimeValue::F64(if op == A::Fmin { a.min(b) } else { a.max(b) }),
                            | (RuntimeValue::F80(a), RuntimeValue::F80(b)) => RuntimeValue::F80(
                                super::arithmetic::extended_min_max(op == A::Fmin, a, b),
                            ),
                            | _ => RuntimeValue::Poison,
                        },
                        | _ => unreachable!("handled atomic operation"),
                    };
                    if op != A::CompareExchange || old == self.value(args[2]) {
                        self.memory.store(ty, updated, address, align)?;
                    }
                }
                old
            },
            // The middle end answers every query before a back end runs
            // (`optimizer::resolve_object_sizes`); one left in text gets the
            // answer for an unknown object, as the other back ends give it.
            | InstData::ObjectSize { ty, query, .. } => RuntimeValue::int(ty, query.unknown(ty)),
            // Only the optimizer finds a constant
            // (`optimizer::resolve_constant_queries`); one left in text gets
            // the answer that is always valid, as the other back ends give.
            | InstData::IsConstant { .. } => RuntimeValue::int(Type::I1, 0),
            | InstData::DynAlloca { size, align, .. } => {
                let RuntimeValue::Int(size) = self.value(size) else {
                    return Err(Fault::Ub(UbKind::PoisonAddress));
                };
                let pointer = self.memory.allocate(
                    super::memory::ObjectKind::Stack,
                    truncate_u64(size),
                    align,
                )?;
                self.dynamic_slots.push(pointer);
                RuntimeValue::Ptr(pointer)
            },
            | InstData::Unary { opcode, ty, arg } => {
                let value = self.value(arg);
                match opcode {
                    | _ if opcode.is_bit_unary() => match value {
                        | RuntimeValue::Int(bits) => crate::ir::bit_unary(opcode, ty, bits)
                            .map_or(RuntimeValue::Poison, |bits| RuntimeValue::int(ty, bits)),
                        | _ => RuntimeValue::Poison,
                    },
                    | Opcode::StackRestore => {
                        let RuntimeValue::Ptr(mark) = value else {
                            return Err(UbKind::PoisonAddress.into());
                        };
                        let position = usize::try_from(mark.address & u64::from(u32::MAX))
                            .map_err(|_| UbKind::PoisonAddress)?;
                        let frame = self.frame();
                        if mark.address >> 32 != frame.activation
                            || position < frame.dynamic_slots
                            || position > self.dynamic_slots.len()
                        {
                            return Err(UbKind::PoisonAddress.into());
                        }
                        self.release_dynamic(position);
                        return Ok(None);
                    },
                    // A constant rounding mode's bracket
                    // (`lowering/static_rounding.rs`).
                    | Opcode::SetRounding | Opcode::RestoreRounding => {
                        let RuntimeValue::Int(mode) = value else {
                            return Err(UbKind::PoisonInHostCall.into());
                        };
                        super::floating_environment::set_flt_rounds(mode)?;
                        return Ok(None);
                    },
                    | Opcode::SjljSetjmp => {
                        self.save_builtin_environment(value)?;
                        RuntimeValue::int(ty, 0)
                    },
                    | Opcode::SjljLongjmp => {
                        self.restore_builtin_environment(value)?;
                        return Ok(None);
                    },
                    | Opcode::ApplyReturn => {
                        let frame = self.frame();
                        let handler = (frame.host_caller
                            == Some(super::machine::HostCaller::Signal))
                        .then_some((frame.signal_mask, frame.signal_environment));
                        return match (self.apply_return(value)?, handler) {
                            | (None, Some((mask, environment))) => {
                                super::floating_environment::leave_signal_handler(environment);
                                self.signal_handler_returned(mask, host)
                            },
                            | (ended, _) => Ok(ended),
                        };
                    },
                    | Opcode::Fneg => float_negate(ty, value),
                    | Opcode::Freeze if value.is_poison() => RuntimeValue::zero(ty),
                    // A trampoline is called through its storage.
                    | Opcode::Freeze | Opcode::AdjustTrampoline => value,
                    | Opcode::VaStart => {
                        self.va_start(value)?;
                        return Ok(None);
                    },
                    | Opcode::VaEnd => {
                        self.va_end(value)?;
                        return Ok(None);
                    },
                    // A promise for the optimizer, which nothing checks.
                    | Opcode::Assume => return Ok(None),
                    | Opcode::VaArg => self.va_arg(ty, value)?,
                    | Opcode::Inttoptr => match value {
                        | RuntimeValue::Int(bits) =>
                            RuntimeValue::Ptr(self.memory.pointer_from_address(truncate_u64(bits))),
                        | _ => RuntimeValue::Poison,
                    },
                    | _ => {
                        let from = body.value_type(arg);
                        let _mode =
                            super::floating_environment::conversion_rounding(opcode, from, ty);
                        convert(opcode, from, ty, value)
                    },
                }
            },
            | InstData::IntCompare {
                cond,
                ty,
                args: [a, b],
            } => int_compare(cond, ty, self.value(a), self.value(b)),
            // A signaling comparison computes the same result, and raises
            // "invalid" for a quiet NaN too where the program keeps its
            // environment.
            | InstData::FloatCompare {
                cond,
                ty,
                flags,
                args: [a, b],
            } => super::floating_environment::compare(
                flags.contains(InstFlags::SIGNALING),
                ty,
                [self.value(a), self.value(b)],
                |a, b| float_compare(cond, ty, a, b),
            ),
            | InstData::Select {
                args: [cond, a, b], ..
            } => match self.value(cond) {
                | RuntimeValue::Int(1) => self.value(a),
                | RuntimeValue::Int(_) => self.value(b),
                | _ => RuntimeValue::Poison,
            },
            | data @ (InstData::Const { ty, .. } | InstData::WideConst { ty, .. }) => {
                let bits = body.const_bits(&data).expect("constants have bits");
                match ty {
                    | Type::F16 | Type::BF16 =>
                        RuntimeValue::half(ty, super::memory::truncate_u16(bits)),
                    | Type::F32 => {
                        #[expect(clippy::cast_possible_truncation, reason = "An f32 has 32 bits.")]
                        let bits = bits as u32;
                        RuntimeValue::F32(f32::from_bits(bits))
                    },
                    | Type::F64 => RuntimeValue::F64(f64::from_bits(truncate_u64(bits))),
                    | Type::F128 => RuntimeValue::F128(bits),
                    | Type::F80 => RuntimeValue::F80(X87::from_bits(bits)),
                    | _ => RuntimeValue::int(ty, bits),
                }
            },
            | InstData::Nullary {
                opcode: Opcode::ApplyArgs,
                ..
            } => self.apply_args()?,
            | InstData::Apply {
                args: [callee, block, _],
            } => {
                let (callee, block) = (self.value(callee), self.value(block));
                self.apply(callee, block, result)?;
                return Ok(None);
            },
            | InstData::Nullary {
                opcode: Opcode::StackSave,
                ..
            } => RuntimeValue::Ptr(super::value::Pointer {
                address:    (self.frame().activation << 32) | self.dynamic_slots.len() as u64,
                provenance: None,
            }),
            // Addresses without provenance. The frame address lies between
            // the callers' objects and this frame's own, as a machine frame
            // does. The interpreter has no code addresses, so the return
            // address is an opaque nonnull value that names the call site,
            // as the address after a call instruction does: two calls from
            // one site return to the same address, which no object has.
            | InstData::Nullary {
                opcode: Opcode::FrameAddress,
                ..
            } => RuntimeValue::Ptr(super::value::Pointer {
                address:    self.frame().start,
                provenance: None,
            }),
            | InstData::Nullary {
                opcode: Opcode::ReturnAddress,
                ..
            } => RuntimeValue::Ptr(super::value::Pointer {
                address:    self.return_address()?,
                provenance: None,
            }),
            // Without a debugger, a breakpoint ends the program as the
            // operating system's breakpoint exception does.
            | InstData::Nullary {
                opcode: Opcode::Trap | Opcode::DebugTrap,
                ..
            } => return Ok(Some(Termination::Aborted)),
            // A counter that increases with every read, as the time-stamp
            // counter does; its values say nothing about real time.
            // The program's rounding mode, as `FLT_ROUNDS` gives it.
            // The interpreter keeps one mode, which `save_rounding` saves
            // as `FLT_ROUNDS` numbers it.
            | InstData::Nullary {
                opcode: Opcode::GetRounding | Opcode::SaveRounding,
                ..
            } => RuntimeValue::int(
                Type::I32,
                u128::from(super::floating_environment::flt_rounds()),
            ),
            // The interpreter runs every SSE operation with MXCSR's
            // denormals-are-zero bit clear (`floating_environment/hardware.rs`)
            // and refuses the program's MXCSR writes, so the bit reads 0.
            | InstData::Nullary {
                opcode: Opcode::DenormalsAreZero,
                ..
            } => RuntimeValue::int(Type::I32, 0),
            | InstData::Nullary {
                opcode: Opcode::ReadTimestamp,
                ..
            } => {
                self.timestamp = self.timestamp.wrapping_add(1);
                RuntimeValue::Int(u128::from(self.timestamp))
            },
            | InstData::Nullary { opcode, .. } =>
                if opcode == Opcode::Null {
                    RuntimeValue::NULL
                } else {
                    RuntimeValue::Poison
                },
            | InstData::StackAddr { slot } =>
                RuntimeValue::Ptr(self.slots[self.frame().slots + slot.index()]),
            | InstData::GlobalAddr { global } => RuntimeValue::Ptr(self.globals[global.index()]),
            | InstData::FuncAddr { func } => RuntimeValue::Ptr(self.functions[func.index()]),
            | InstData::BlockAddr { label } => {
                let base = self.labels[self.frame().func.index()]
                    .expect("a function with block_addr has labels");
                RuntimeValue::Ptr(super::value::Pointer {
                    address:    base.address + label.index() as u64,
                    provenance: base.provenance,
                })
            },
            | InstData::Load {
                ty,
                flags,
                align,
                addr,
                ..
            } => {
                let address = self.value(addr);
                let loaded = if flags.contains(InstFlags::VOLATILE) {
                    self.memory.load_volatile(ty, address, align)
                } else {
                    self.memory.load(ty, address, align)
                };
                match loaded {
                    // A machine frame keeps its caller's frame address and
                    // its return address there; these frames do not.
                    | Err(Fault::Ub(UbKind::NoProvenance)) if self.frame_record(address) =>
                        return Err(Fault::Unsupported(Unsupported::FrameChain)),
                    | loaded => loaded?,
                }
            },
            | InstData::Store {
                ty,
                align,
                args: [value, addr],
                ..
            } => {
                let (value, addr) = (self.value(value), self.value(addr));
                self.memory.store(ty, value, addr, align)?;
                return Ok(None);
            },
            | InstData::MemoryRange {
                opcode,
                flags,
                align,
                args: [destination, source, size],
            } => {
                let destination = self.value(destination);
                let (source, size) = (self.value(source), self.value(size));
                if opcode == Opcode::Trampoline {
                    self.memory.make_trampoline(destination, source, size)?;
                } else if opcode == Opcode::Copy {
                    let may_overlap = flags.contains(InstFlags::MAY_OVERLAP);
                    self.memory
                        .copy(destination, source, size, align, may_overlap)?;
                } else {
                    self.memory.fill(destination, source, size, align)?;
                }
                return Ok(None);
            },
            | InstData::VaArgAggregate { sig, list } => {
                let layout = self
                    .module
                    .signature(sig)
                    .param_abi(0)
                    .and_then(crate::ir::ParamAbi::layout)
                    .expect("verified descriptor");
                self.va_arg_aggregate(layout, self.value(list))?
            },
            | InstData::Call { func, args, tail } => {
                self.tail_call = tail;
                return self.call(
                    body,
                    func,
                    body.value_list(args),
                    result,
                    host,
                    self.module.function_signature(func),
                );
            },
            // The machine code of inline assembly is outside the IR's
            // semantics; skipping it could silently change the program.
            // An empty template with no outputs runs no instruction: it is
            // a compiler barrier (`asm volatile("" ::: "memory")`), which
            // the interpreter's exact memory needs no help keeping. CPUID
            // and `xgetbv` run on the modeled processor (`processor.rs`).
            | InstData::InlineAsm { asm, args } => {
                let asm = self.module.inline_asm(asm);
                if self.modeled_asm(asm, body.value_list(args))? {
                    return Ok(None);
                }
                if !asm.template.trim().is_empty() || asm.output_count() != 0 {
                    return Err(Fault::Unsupported(Unsupported::InlineAsm));
                }
                return Ok(None);
            },
            | InstData::Intrinsic {
                intrinsic,
                immediate,
                args,
            } => match self.intrinsic(intrinsic, immediate, body.value_list(args))? {
                | Some(value) => value,
                | None => return Ok(None),
            },
            | InstData::CallIndirect { sig, args, tail } => {
                self.tail_call = tail;
                let (&callee, args) = body
                    .value_list(args)
                    .split_first()
                    .expect("call_indirect names its callee");
                let callee = self.value(callee);
                let expected = self.module.signature(sig);
                // A trampoline calls its nested function with the chain,
                // whose signature is the caller's with the chain last.
                // An explicit chain (`__builtin_call_with_static_chain`)
                // gives way to the trampoline's, which overwrites `%r10` on
                // the machine, as GCC's trampolines do.
                if let Some((func, chain)) = self.memory.trampoline_at(callee) {
                    let actual = self.module.function_signature(func);
                    let Some((_, unchained)) = actual.params.split_last() else {
                        return Err(UbKind::SignatureMismatch.into());
                    };
                    let explicit = expected.chain_param();
                    let params_match = match explicit {
                        | Some(index) =>
                            expected.params.len() == unchained.len() + 1
                                && expected.params[..index] == unchained[..index]
                                && expected.params[index + 1..] == unchained[index..],
                        | None => expected.params == unchained,
                    };
                    if !params_match
                        || expected.result != actual.result
                        || expected.variadic != actual.variadic
                    {
                        return Err(UbKind::SignatureMismatch.into());
                    }
                    self.dropped_chain = explicit;
                    self.pending_chain = Some(chain);
                    return self.call(body, func, args, result, host, actual);
                }
                let func = self.memory.function_at(callee)?;
                // `__builtin_call_with_static_chain` may call a function that
                // takes no chain, which ignores it, as on the machine: the
                // chain arrives in a register nothing else uses (`%r10`).
                // GNU extension: GCC manual, "Other Builtins".
                let actual = self.module.function_signature(func);
                if let Some(index) = expected.chain_param()
                    && !actual.chain
                    && expected.params.len() == actual.params.len() + 1
                    && expected.params[..index] == actual.params[..index]
                    && expected.params[index + 1..] == actual.params[index..]
                    && expected.result == actual.result
                    && expected.variadic == actual.variadic
                {
                    self.dropped_chain = Some(index);
                    return self.call(body, func, args, result, host, actual);
                }
                if !self.admits(body, func, expected, args) {
                    return Err(UbKind::SignatureMismatch.into());
                }
                for (index, &arg) in args.iter().enumerate() {
                    if expected.param_noundef(index) && self.value(arg).is_poison() {
                        return Err(UbKind::Noundef.into());
                    }
                }
                return self.call(body, func, args, result, host, expected);
            },
            | InstData::Jump { dest } => {
                self.branch(body, dest);
                return Ok(None);
            },
            | InstData::Brif { cond, dests } => {
                let taken = match self.value(cond) {
                    | RuntimeValue::Int(1) => dests[0],
                    | RuntimeValue::Int(_) => dests[1],
                    | _ => return Err(UbKind::BranchOnPoison.into()),
                };
                self.branch(body, taken);
                return Ok(None);
            },
            | InstData::Switch {
                value,
                default,
                cases,
            } => {
                let RuntimeValue::Int(bits) = self.value(value) else {
                    return Err(UbKind::SwitchOnPoison.into());
                };
                let taken = body
                    .switch_cases(cases)
                    .find(|&(case, _)| case == bits)
                    .map_or(default, |(_, dest)| dest);
                self.branch(body, taken);
                return Ok(None);
            },
            | InstData::Return { value } => {
                let value = value.map(|value| self.value(value));
                let frame = self.frame();
                let handler = (frame.host_caller == Some(super::machine::HostCaller::Signal))
                    .then_some((frame.signal_mask, frame.signal_environment));
                return match (self.return_from(value)?, handler) {
                    | (None, Some((mask, environment))) => {
                        super::floating_environment::leave_signal_handler(environment);
                        self.signal_handler_returned(mask, host)
                    },
                    | (ended, _) => Ok(ended),
                };
            },
            | InstData::IndirectBr { addr, dests } => {
                let label = self.memory.label_at(self.value(addr), self.frame().func)?;
                let block = body.label_block(crate::ir::BlockLabel::new(label));
                let taken = body
                    .block_list(dests)
                    .find(|&dest| Some(body.block_call(dest).0) == block)
                    .ok_or(UbKind::IndirectBranch)?;
                self.branch(body, taken);
                return Ok(None);
            },
            | InstData::Unreachable => return Err(UbKind::Unreachable.into()),
            // The guarded call returned (`unwind.rs` takes the other edge).
            | InstData::Try { dests: [normal, _] } => {
                self.branch(body, normal);
                return Ok(None);
            },
            | InstData::LandingPad => self
                .landing
                .take()
                .ok_or(Fault::Unsupported(Unsupported::Unwinding))?,
            | InstData::Resume { exception } =>
                return self.resume_unwind(self.value(exception), host),
        };
        if let Some(result) = result {
            self.set(result, value);
        }
        Ok(None)
    }

    /// Whether a call whose site has the signature `expected` and the
    /// operands `args` may run `func`, whose own signature may differ: the
    /// same signature, the same variadic prefix, an open host declaration,
    /// or an open call site whose promoted operands match a prototype. An
    /// indirect call and a call through an alias resolve this way.
    pub(super) fn admits(
        &self,
        body: &Body<'_>,
        func: FuncId,
        expected: crate::ir::Signature<'_>,
        args: &[Value],
    ) -> bool {
        let actual = self.module.function_signature(func);
        // A declared host function with an open external signature
        // represents a C declaration without a prototype. Its call
        // site supplies the default-promoted parameter types, also
        // through function pointers. C99: §6.5.2.2 paragraph 6, pp.
        // 71-72; PDF pp. 83-84.
        let open_host = self.module.function(func).body.is_none()
            && actual.variadic
            && actual.params.is_empty()
            && actual.result == expected.result
            && actual.result_extension == expected.result_extension;
        let open_host = open_host && actual.result_noundef == expected.result_noundef;
        // An open call site can also resolve to a prototype (for
        // example after a builtin declares the same host symbol).
        // Lowering already applied default argument promotions;
        // compare those operand types with the resolved parameters.
        // A variadic prototype cannot be called without a prototype.
        // C99: §6.5.2.2 paragraphs 6 and 9, pp. 71-72; PDF pp. 83-84.
        let compatible_open_call = expected.variadic
            && expected.params.is_empty()
            && !actual.variadic
            && actual.result == expected.result
            && actual.result_extension == expected.result_extension
            && actual.result_noundef == expected.result_noundef
            && crate::ir::same_aggregates_but_pieces(actual.aggregates, expected.aggregates)
            && actual.extensions == expected.extensions
            && actual.params.len() == args.len()
            && actual
                .params
                .iter()
                .zip(args)
                .all(|(&param, &arg)| param == body.value_type(arg));
        // `noundef` is no part of the function's type: `call` checks the
        // callee's and the call site checks its own. A transparent union's
        // parameter, once it takes its member's register, has none, and a
        // pointer taking the member says it has. GCC manual, "Common Type
        // Attributes".
        // Nor are the registers a whole vector result is named as
        // (`Signature::same_but_pieces`), which the interpreter keeps in
        // memory.
        crate::ir::Signature {
            noundef: actual.noundef,
            ..expected
        }
        .same_but_pieces(actual)
            || variadic_match(actual, expected)
            || open_host
            || compatible_open_call
    }
}

/// Call-site ABI descriptions after the ellipsis do not alter its function
/// type.
fn variadic_match(actual: crate::ir::Signature<'_>, expected: crate::ir::Signature<'_>) -> bool {
    let fixed = actual.fixed_count();
    actual.variadic
        && expected.variadic
        && fixed == expected.fixed_count()
        && actual.params[..fixed] == expected.params[..fixed]
        && actual.result == expected.result
        && actual.result_extension == expected.result_extension
        && actual.result_noundef == expected.result_noundef
        && actual
            .aggregates
            .iter()
            .filter(|p| (p.index as usize) < fixed)
            .eq(expected
                .aggregates
                .iter()
                .filter(|p| (p.index as usize) < fixed))
        && actual
            .extensions
            .iter()
            .filter(|p| (p.index as usize) < fixed)
            .eq(expected
                .extensions
                .iter()
                .filter(|p| (p.index as usize) < fixed))
        && actual
            .noundef
            .iter()
            .filter(|&&p| (p as usize) < fixed)
            .eq(expected.noundef.iter().filter(|&&p| (p as usize) < fixed))
}
