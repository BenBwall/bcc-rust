//! Direct post-ABI instruction construction. Blocks retain layout order;
//! instructions are built in reverse postorder so dominating values exist.
//! Every labeled block exists, reachable or not, because `blockaddress`
//! names it; one the entry does not reach holds only `unreachable`.
use std::fmt::Write as _;

use llvm_sys::{
    LLVMIntPredicate,
    LLVMOpcode,
    LLVMRealPredicate,
};

use super::{
    EmitError,
    Emitter,
    api::{
        self,
        IndexedAttribute,
        Session,
        Ty,
        Val,
    },
    square_roots,
};
use crate::{
    diagnostics::format_in,
    ir::{
        AggregateLayout,
        Block,
        BlockCall,
        Body,
        ControlFlowGraph,
        DominatorTree,
        Entity,
        EntryConvention,
        Extension,
        FloatCC,
        FuncId,
        Inst,
        InstData,
        InstFlags,
        IntCC,
        Intrinsic,
        IntrinsicOperand,
        Module,
        Opcode,
        ParamAbi,
        ResultRegisters,
        Signature,
        TailCall,
        Type,
        Value,
        VariablePlace,
    },
    target::Target,
    util::bump::{
        ArenaString,
        ArenaVec,
        Bump,
    },
};

impl<'a, 'id, 'm> Emitter<'a, 'id, 'm, '_> {
    /// Emits the body of `id`, if it has one, and returns the LLVM block of
    /// each of its labels, in label order, for relocations in globals.
    pub(super) fn function(&self, id: FuncId) -> Result<&'a [api::Block<'id>], EmitError<'m>> {
        let function = self.module.function(id);
        let Some(body) = &function.body else {
            return Ok(&[]);
        };
        let api = self.api;
        let signature = self.module.signature(function.signature);
        let entry = body.entry_block().ok_or(std::fmt::Error)?;
        let edges = IncomingEdges::compute(body, self.arena);
        let mut blocks = ArenaVec::new_in(self.arena);
        blocks.resize(body.block_count(), None);
        let mut labeled = ArenaVec::new_in(self.arena);
        labeled.resize(body.block_count(), false);
        for (_, block) in body.labels() {
            labeled[block.index()] = true;
        }
        // Blocks that only trap (`-ftrapv`'s overflow checks) share one
        // LLVM block: LLVM's branch folding merges identical blocks in
        // quadratic time, and thousands of them made a long function's
        // compilation take tens of seconds.
        let mut trap = None;
        let mut duplicate = ArenaVec::new_in(self.arena);
        duplicate.resize(body.block_count(), false);
        for block in body.blocks() {
            if edges.reachable[block.index()] || labeled[block.index()] {
                let traps = !labeled[block.index()] && only_traps(body, block);
                if traps && let Some(shared) = trap {
                    blocks[block.index()] = Some(shared);
                    duplicate[block.index()] = true;
                    continue;
                }
                let llvm = api.block(
                    self.functions[id.index()],
                    api.name(&named(block, self.arena)),
                );
                if traps {
                    trap = Some(llvm);
                }
                blocks[block.index()] = Some(llvm);
            }
        }
        for block in body.blocks() {
            if labeled[block.index()] && !edges.reachable[block.index()] {
                api.position(blocks[block.index()].ok_or(std::fmt::Error)?);
                _ = api.unreachable();
            }
        }
        // A function with landing blocks gets the personality routine of C,
        // which runs them, as Clang gives one under `-fexceptions`.
        if body.has_landing_pads() {
            let personality = match self.target {
                | Target::LinuxGnu | Target::LinuxMusl => c"__gcc_personality_v0",
                | Target::WindowsGnu => c"__gcc_personality_seh0",
                | Target::WindowsMsvc | Target::Wasm32Unknown | Target::Wasm32Wasi =>
                    return Err(EmitError::LandingPads {
                        function: function.name,
                        target:   self.target.triple(),
                    }),
            };
            api.personality(self.functions[id.index()], personality);
        }
        let mut values = ArenaVec::new_in(self.arena);
        values.resize(body.value_count(), None);
        api.position(blocks[entry.index()].ok_or(std::fmt::Error)?);
        if let Some(debug) = self.debug {
            debug.attach(id, self.functions[id.index()]);
        }
        let mut slots = ArenaVec::new_in(self.arena);
        let protection = crate::ir::stack_protection(api.stack_protector(), function, body);
        // LLVM 23 lays out a handler's frame 8 bytes off when the processor
        // pushed an error code and the handler realigns its stack, so that an
        // object aligned to 16 bytes or more misses its alignment (Clang 23's
        // code for GCC's `pr98219-2.c` aborts at -O0): align such a slot here.
        let misaligning =
            function.entry == EntryConvention::Interrupt && signature.params.len() == 2;
        for (slot, data) in body.stack_slots() {
            let align = data.align.bytes();
            let value = if misaligning && align >= 16 {
                let area =
                    api.alloca(api.array(api.ty(Type::I8), u64::from(data.size) + align - 1));
                let last = api.gep(area, api.bits(Type::I64, u128::from(align - 1)), true);
                let (mask, ty) =
                    api.intrinsic("llvm.ptrmask", &[api.ty(Type::Ptr), api.ty(Type::I64)]);
                api.call(
                    ty,
                    mask,
                    &[last, api.bits(Type::I64, u128::from(align.wrapping_neg()))],
                )
            } else {
                let value = api.alloca(slot_type(api, data, protection));
                api.alignment(value, align);
                value
            };
            api.set_name(value, &named(slot, self.arena));
            slots.push(value);
        }
        let mut index = 0;
        for (ir_index, &param) in body.block_params(entry).iter().enumerate() {
            let value = if let Some(ParamAbi::Registers(registers)) = signature.param_abi(ir_index)
            {
                let area = api.alloca(api.array(api.ty(Type::I8), registers.area_bytes()));
                api.alignment(area, registers.align.bytes().max(8));
                area
            } else if let Some(ParamAbi::VectorRegister(layout)) = signature.param_abi(ir_index) {
                // The parameter object is the slot the register lands in.
                let register = api.param(self.functions[id.index()], index);
                index += 1;
                let slot = api.alloca(api.array(api.ty(Type::I8), layout.size));
                api.alignment(slot, layout.align.bytes());
                let store = api.store(register, slot);
                api.alignment(store, layout.align.bytes());
                slot
            } else {
                let param = api.param(self.functions[id.index()], index);
                index += 1;
                param
            };
            api.set_name(value, &named(param, self.arena));
            values[param.index()] = Some(value);
        }
        // What the program gives up of IEC 60559 semantics, which every
        // floating operation carries, as in Clang; none where operations
        // keep their exceptions.
        let fast_math = if self.strict {
            llvm_sys::LLVMFastMathNone
        } else {
            api::fast_math_bits(self.module.fast_math())
        };
        for block in body.blocks() {
            if block == entry || !edges.reachable[block.index()] {
                continue;
            }
            api.position(blocks[block.index()].ok_or(std::fmt::Error)?);
            // A phi's copies run where the block starts, so they report the
            // block's first line rather than line 0 between two statements.
            if let Some(debug) = self.debug {
                let first = body.block_insts(block).first();
                debug.set_location(id, first.and_then(|&inst| body.inst_location(inst)), false);
            }
            for &param in body.block_params(block) {
                let value = api.phi(api.ty(body.value_type(param)));
                if fast_math != llvm_sys::LLVMFastMathNone {
                    api.fast_math(value, fast_math);
                }
                api.set_name(value, &named(param, self.arena));
                values[param.index()] = Some(value);
            }
        }
        // A variable's record names its storage, which exists by now unless
        // an instruction computes it: a `dyn_alloca`.
        let mut later_variables = ArenaVec::new_in(self.arena);
        if let Some(debug) = self.debug {
            api.set_debug_location(None);
            let entry_block = blocks[entry.index()].ok_or(std::fmt::Error)?;
            for &declared in body.declared_variables() {
                match declared.place {
                    | VariablePlace::Slot(slot) =>
                        debug.declare(declared, slots[slot.index()], entry_block),
                    | VariablePlace::Address(value) => match values[value.index()] {
                        | Some(storage) => debug.declare(declared, storage, entry_block),
                        | None => later_variables.push((value, declared)),
                    },
                }
            }
        }
        // GCC's untyped calls: the argument block is filled here, where the
        // parameters are, and each `apply` gets a result block of its own,
        // as GCC gives each call (`apply.rs`). The two functions whose
        // registers LLVM IR cannot name are refused rather than given
        // other values.
        let mut apply_args = None;
        let mut apply_results = ArenaVec::new_in(self.arena);
        let mut mxcsr = None;
        api.position(blocks[entry.index()].ok_or(std::fmt::Error)?);
        for block in body.blocks() {
            for &inst in body.block_insts(block) {
                match body.inst(inst).opcode() {
                    | Opcode::ApplyArgs if function.unprototyped =>
                        return Err(EmitError::ApplyArgsUnprototyped(function.name)),
                    | Opcode::ApplyReturn
                        if crate::abi::apply::ResultKind::of(signature)
                            == crate::abi::apply::ResultKind::None =>
                        return Err(EmitError::ApplyReturnVoid(function.name)),
                    | Opcode::ApplyArgs if apply_args.is_none() => {
                        let params =
                            body.block_params(entry)
                                .iter()
                                .enumerate()
                                .map(|(index, param)| {
                                    matches!(
                                        signature.param_abi(index),
                                        None | Some(ParamAbi::Sret(_) | ParamAbi::ByVal(_))
                                    )
                                    .then(|| values[param.index()])
                                    .flatten()
                                });
                        apply_args = Some(super::apply::save_arguments(api, signature, params));
                    },
                    // `stmxcsr` stores to memory: one entry-block slot.
                    | Opcode::DenormalsAreZero if mxcsr.is_none() => {
                        let slot = api.alloca(api.ty(Type::I32));
                        api.alignment(slot, 4);
                        mxcsr = Some(slot);
                    },
                    | Opcode::Apply => apply_results.push((
                        inst,
                        super::apply::block(api, crate::abi::apply::RESULT_SIZE),
                    )),
                    | _ => {},
                }
            }
        }
        let cfg = ControlFlowGraph::compute(body, self.arena);
        let dom = DominatorTree::compute(body, &cfg, self.arena);
        let naked_frame = naked_frame(function.entry, body);
        let mut builder = BodyBuilder {
            apply_args,
            apply_results,
            mxcsr,
            tail_result: std::cell::Cell::new(None),
            name: function.name,
            emitter: self,
            body,
            signature,
            entry: function.entry,
            naked_frame,
            function: self.functions[id.index()],
            avx: api.avx(function.target),
            half_libcalls: api.half_libcalls(function.target),
            blocks: &blocks,
            slots: &slots,
            values,
            current: std::cell::Cell::new(entry),
            invokes: std::cell::RefCell::new({
                let mut invokes = ArenaVec::new_in(self.arena);
                invokes.resize(body.block_count(), None);
                invokes
            }),
        };
        let mut ends = ArenaVec::new_in(self.arena);
        ends.resize(body.block_count(), None);
        for &block in dom.reverse_post_order() {
            if duplicate[block.index()] {
                continue;
            }
            api.position(blocks[block.index()].ok_or(std::fmt::Error)?);
            builder.current.set(block);
            if block == entry && naked_frame > 0 {
                // LLVM addresses a naked function's frame upwards from `%rsp`,
                // as if the prologue it omits had moved it, and would write
                // over what the caller left there. Make room for the frame, as
                // that prologue would have.
                let ty = api.signature(api.void(), &[], false);
                let template = if api.intel_syntax() {
                    format_in!(self.arena, "lea rsp, [rsp - {naked_frame}]")
                } else {
                    format_in!(self.arena, "leaq -{naked_frame}(%rsp), %rsp")
                };
                let asm = api.inline_asm(ty, template, "", true);
                _ = api.call(ty, asm, &[]);
            }
            for &inst in body.block_insts(block) {
                if let Some(debug) = self.debug {
                    let call = matches!(
                        body.inst(inst),
                        InstData::Call { .. } | InstData::CallIndirect { .. }
                    );
                    debug.set_location(id, body.inst_location(inst), call);
                }
                let value = builder.inst(inst)?;
                if fast_math != llvm_sys::LLVMFastMathNone
                    && let Some(value) = value
                {
                    api.fast_math(value, fast_math);
                }
                if let (Some(result), Some(value)) = (body.inst_result(inst), value) {
                    // LLVM may constant-fold builder operations. Constants and
                    // addresses have no SSA name; naming
                    // globals here would rename their symbols.
                    if !folds(self.module, body.inst(inst)) {
                        api.set_name(value, &named(result, self.arena));
                    }
                    builder.values[result.index()] = Some(value);
                    if let Some(debug) = self.debug {
                        for &(storage, declared) in &later_variables {
                            if storage == result {
                                debug.declare(
                                    declared,
                                    value,
                                    blocks[block.index()].ok_or(std::fmt::Error)?,
                                );
                            }
                        }
                    }
                }
            }
            ends[block.index()] = Some(api.insert_block());
        }
        for block in body.blocks() {
            if block == entry || !edges.reachable[block.index()] {
                continue;
            }
            for (index, &param) in body.block_params(block).iter().enumerate() {
                let phi = builder.value(param)?;
                for edge in edges.incoming(block) {
                    let arg = builder.value(body.block_call(edge.call).1[index])?;
                    // An unwind edge leaves the block of the `invoke`, and
                    // any other edge the block the IR block's code ended
                    // in, after the `invoke`'s normal destination.
                    let unwinds = body.terminator(edge.pred).is_some_and(|terminator| {
                        matches!(*body.inst(terminator), InstData::Try { dests: [_, unwind] }
                            if unwind == edge.call)
                    });
                    let pred = if unwinds {
                        builder.invokes.borrow()[edge.pred.index()]
                    } else {
                        ends[edge.pred.index()]
                    };
                    let pred = pred.or(blocks[edge.pred.index()]).ok_or(std::fmt::Error)?;
                    api.incoming(phi, arg, pred);
                }
            }
        }
        if self.debug.is_some() {
            api.set_debug_location(None);
        }
        if self.strict {
            api.strict_calls(self.functions[id.index()]);
        }
        let mut labels = ArenaVec::with_capacity_in(body.label_count(), self.arena);
        for (_, block) in body.labels() {
            labels.push(blocks[block.index()].ok_or(std::fmt::Error)?);
        }
        Ok(self.arena.alloc_slice_copy(&labels))
    }
}

/// Whether the module's floating operations keep their exceptions, as they
/// must where the floating environment is observable
/// (`Module::floating_environment_access`: `-fsignaling-nans`,
/// `-ftrapping-math` given, `#pragma STDC FENV_ACCESS ON`): its functions
/// are `strictfp`, and the operations are LLVM's constrained intrinsics with
/// strict exception behavior, as Clang's under the pragma or
/// `-ffp-exception-behavior=strict`. bcc's optimizer keeps those operations
/// there too, and the native back end runs what it leaves. Not in a module
/// with a `bf16` value: in a
/// `strictfp` function LLVM 23 lowers `bf16` conversions, its own ones for
/// arguments and results included, to calls of libgcc's `__truncsfbf2` and
/// `__extendbfsf2` that pass the value in a general register, where libgcc
/// takes and returns it in `%xmm0`, so they compute garbage (Clang's
/// `-ffp-exception-behavior=strict` shares the bug), and inlining a function
/// into a `strictfp` one makes its operations constrained. Such a module
/// keeps LLVM's ordinary floating semantics.
pub(super) fn strict(module: &Module<'_>) -> bool {
    module.floating_environment_access()
        && module.functions().all(|(_, function)| {
            function.body.as_ref().is_none_or(|body| {
                (0..body.value_count())
                    .all(|index| body.value_type(Value::new(index)) != Type::BF16)
            })
        })
}

/// The LLVM type of a stack slot's `alloca`: bytes, except in a guarded
/// function (`protection`, [`crate::ir::stack_protection`]) for an object
/// the guard need not sit next to. LLVM's stack protector places the
/// allocas it reads as arrays right below its guard and the others below
/// them (`StackProtector::requiresStackProtector`), and reads every byte
/// array as a character array, so such an object up to 512 bytes is a
/// packed structure of `i64` and `i8` members instead, the same size and
/// at the same alignment. A larger one stays bytes, which LLVM may place
/// among the arrays.
fn slot_type<'id>(
    api: &Session<'id>,
    data: crate::ir::StackSlotData,
    protection: Option<bool>,
) -> Ty<'id> {
    let bytes = || api.array(api.ty(Type::I8), u64::from(data.size));
    let Some(every_array) = protection else {
        return bytes();
    };
    if data.guard.rank(every_array) >= 2 || data.size > 512 {
        return bytes();
    }
    let (words, rest) = ((data.size / 8) as usize, (data.size % 8) as usize);
    let mut members = [api.ty(Type::I8); 64 + 7];
    for member in &mut members[..words] {
        *member = api.ty(Type::I64);
    }
    api.structure(&members[..words + rest], true)
}

/// The bytes to set aside for what LLVM may keep in a naked function's frame:
/// no more than every slot and every value spilled, in a multiple of 16 that
/// leaves the stack aligned as it was. None if the body only runs assembly,
/// which owns the stack and every register, and returns what C makes of its
/// missing value.
fn naked_frame(entry: EntryConvention, body: &Body<'_>) -> u64 {
    if entry != EntryConvention::Naked
        || body.blocks().all(|block| {
            body.block_insts(block).iter().all(|&inst| {
                matches!(
                    body.inst(inst).opcode(),
                    Opcode::InlineAsm
                        | Opcode::Return
                        | Opcode::Unreachable
                        | Opcode::Poison
                        | Opcode::Iconst
                )
            })
        })
    {
        return 0;
    }
    let slots: u64 = body
        .stack_slots()
        .map(|(_, data)| u64::from(data.size) + data.align.bytes())
        .sum();
    let values = 16 * u64::try_from(body.value_count()).expect("values fit u64");
    (slots + values).next_multiple_of(16)
}

/// Whether `block` takes no parameters and holds only `trap` and
/// `unreachable`.
fn only_traps(body: &Body<'_>, block: Block) -> bool {
    body.block_params(block).is_empty()
        && matches!(body.block_insts(block), &[trap, end]
            if matches!(*body.inst(trap), InstData::Nullary { opcode: Opcode::Trap, .. })
                && matches!(*body.inst(end), InstData::Unreachable))
}

pub(super) fn signature_type<'id>(
    api: &Session<'id>,
    signature: Signature<'_>,
    arena: &Bump,
) -> Ty<'id> {
    let mut types = ArenaVec::with_capacity_in(signature.params.len(), arena);
    for (index, &ty) in signature.params[..signature.fixed_count()]
        .iter()
        .enumerate()
    {
        if passed(signature, index) {
            types.push(match signature.param_abi(index) {
                | Some(ParamAbi::VectorRegister(layout)) => vector_register_type(api, layout),
                | _ => api.ty(ty),
            });
        }
    }
    api.signature(result_type(api, signature), &types, signature.variadic)
}

fn result_type<'id>(api: &Session<'id>, signature: Signature<'_>) -> Ty<'id> {
    match signature.result_param() {
        | Some(ParamAbi::Registers(registers)) => registers_type(api, registers),
        | _ => signature.result.map_or_else(|| api.void(), |ty| api.ty(ty)),
    }
}

/// The LLVM type of a vector that travels whole, as Clang's
/// `X86_64ABIInfo::GetByteVectorType` gives one. LLVM's X86 calling convention
/// puts the 256 bits in a YMM register or, when none is free, on the stack at
/// 32 bytes' alignment (`X86CallingConv.td`).
fn vector_register_type<'id>(api: &Session<'id>, layout: AggregateLayout<'_>) -> Ty<'id> {
    whole_vector_type(api, layout.size)
}

fn whole_vector_type<'id>(api: &Session<'id>, bytes: u64) -> Ty<'id> {
    api.vector(
        api.ty(Type::I64),
        u32::try_from(bytes / 8).unwrap_or(u32::MAX),
    )
}

fn registers_type<'id>(api: &Session<'id>, registers: ResultRegisters) -> Ty<'id> {
    // The verifier enforces the shared return-area layout, so an unpacked
    // LLVM structure places the second part at its explicit register offset.
    debug_assert!(registers.valid_layout(), "verified register return layout");
    // A result named as a function's narrower registers comes back
    // as that many vectors of their width, which LLVM's return convention
    // gives XMM0 or YMM0 and on (`RetCC_X86Common`), whatever the caller's
    // own features would split the whole vector into.
    if registers.whole != 0 && registers.piece != 0 {
        let piece = whole_vector_type(api, u64::from(registers.piece));
        let count = usize::from(registers.whole / registers.piece);
        return api.structure(&[piece; 4][..count], false);
    }
    if registers.whole != 0 {
        return whole_vector_type(api, u64::from(registers.whole));
    }
    match registers.second {
        | Some(second) => api.structure(
            &[
                register_part_type(api, registers.first),
                register_part_type(api, second),
            ],
            false,
        ),
        | None => register_part_type(api, registers.first),
    }
}

/// The LLVM type of one result register: an `i128` one is all of a vector
/// register (`<2 x i64>`), for Win64's `__int128` and GNU vector results.
fn register_part_type<'id>(api: &Session<'id>, ty: Type) -> Ty<'id> {
    if ty == Type::I128 {
        api.vector(api.ty(Type::I64), 2)
    } else {
        api.ty(ty)
    }
}

fn passed(signature: Signature<'_>, index: usize) -> bool {
    !matches!(signature.param_abi(index), Some(ParamAbi::Registers(_)))
}

/// The ABI attributes of `signature`'s result and parameters, for
/// [`Session::add_attributes`] to apply at once.
pub(super) fn attributes<'a, 'id>(
    api: &Session<'id>,
    signature: Signature<'_>,
    arena: &'a Bump,
) -> ArenaVec<'a, IndexedAttribute<'id>> {
    let mut attributes = ArenaVec::with_capacity_in(signature.params.len() + 1, arena);
    extension(api, &mut attributes, 0, signature.result_extension);
    if signature.result_noundef {
        attributes.push(api.indexed_attribute(0, "noundef", 0, None));
    }
    let mut llvm_index = 1;
    for index in 0..signature.params.len() {
        if !passed(signature, index) {
            continue;
        }
        match signature.param_abi(index) {
            | Some(ParamAbi::ByVal(layout) | ParamAbi::Sret(layout)) => {
                let name = if matches!(signature.param_abi(index), Some(ParamAbi::ByVal(_))) {
                    "byval"
                } else {
                    "sret"
                };
                attributes.push(api.indexed_attribute(
                    llvm_index,
                    name,
                    0,
                    Some(api.array(api.ty(Type::I8), layout.size)),
                ));
                attributes.push(api.indexed_attribute(
                    llvm_index,
                    "align",
                    layout.align.bytes(),
                    None,
                ));
            },
            | _ => {},
        }
        extension(
            api,
            &mut attributes,
            llvm_index,
            signature.param_extension(index),
        );
        if signature.param_noundef(index) {
            attributes.push(api.indexed_attribute(llvm_index, "noundef", 0, None));
        }
        // LLVM passes a `nest` parameter where trampolines put the static
        // chain (`r10` on x86-64, `ecx` on i386), as GCC does.
        if signature.chain_param() == Some(index) {
            attributes.push(api.indexed_attribute(llvm_index, "nest", 0, None));
        }
        llvm_index += 1;
    }
    attributes
}

/// Marks a function or call `returns_twice`, which keeps LLVM from
/// reusing stack slots or keeping state where the second return of a
/// `setjmp` cannot find it. LLVM's function attribute index is `~0`.
/// C99: §7.13.2.1 paragraphs 3-4, p. 244; PDF p. 256.
pub(super) fn returns_twice<'id>(api: &Session<'id>, value: Val<'id>, call: bool) {
    api.attribute(value, u32::MAX, "returns_twice", 0, None, call);
}

/// Maps the register extension only; poison remains legal at calls and returns.
/// C99: §6.2.5 paragraphs 2-6, p. 33; PDF p. 45 (integer types);
/// the extension convention and poison semantics are additional IR contracts.
fn extension<'id>(
    api: &Session<'id>,
    attributes: &mut ArenaVec<'_, IndexedAttribute<'id>>,
    index: u32,
    extension: Option<Extension>,
) {
    let name = match extension {
        | Some(Extension::Sign) => "signext",
        | Some(Extension::Zero) => "zeroext",
        | _ => return,
    };
    attributes.push(api.indexed_attribute(index, name, 0, None));
}

struct BodyBuilder<'a, 'id, 'm, 'ir> {
    emitter:       &'a Emitter<'a, 'id, 'm, 'ir>,
    body:          &'m Body<'ir>,
    signature:     Signature<'ir>,
    entry:         EntryConvention,
    /// The bytes a naked function's body keeps below the entry `%rsp`.
    naked_frame:   u64,
    function:      Val<'id>,
    /// Whether the function has AVX, so that an instruction emitted as
    /// assembly takes its VEX form, as LLVM's own do there.
    avx:           bool,
    /// Whether `_Float16` converts through libgcc (`api::half_libcalls`).
    half_libcalls: bool,
    blocks:        &'a [Option<api::Block<'id>>],
    slots:         &'a [Val<'id>],
    values:        ArenaVec<'a, Option<Val<'id>>>,
    /// The function's `apply_args` block, which the entry block filled.
    apply_args:    Option<Val<'id>>,
    /// The result block of each `apply`, an entry-block `alloca`.
    apply_results: ArenaVec<'a, (Inst, Val<'id>)>,
    /// The entry-block slot `stmxcsr` stores to, if the body reads MXCSR.
    mxcsr:         Option<Val<'id>>,
    /// A tail call's register result, which the `return` right after it
    /// gives back as it is rather than through the return area.
    tail_result:   std::cell::Cell<Option<Val<'id>>>,
    /// The function's name, for errors.
    name:          &'m str,
    /// The IR block being emitted.
    current:       std::cell::Cell<Block>,
    /// The LLVM block holding each IR block's `invoke`, which its unwind
    /// edge leaves.
    invokes:       std::cell::RefCell<ArenaVec<'a, Option<api::Block<'id>>>>,
}

impl<'id, 'm> BodyBuilder<'_, 'id, 'm, '_> {
    fn value(&self, value: Value) -> Result<Val<'id>, EmitError<'m>> {
        if let Some(value) = self.values[value.index()] {
            return Ok(value);
        }
        // Constants need not have been visited, including constants in a block
        // that is unreachable but used on a reachable phi edge after
        // transforms.
        let crate::ir::ValueDef::Result(inst) = self.body.value_def(value) else {
            return Err(std::fmt::Error.into());
        };
        self.constant(self.body.inst(inst))
            .ok_or_else(|| std::fmt::Error.into())
    }

    fn constant(&self, data: &InstData) -> Option<Val<'id>> {
        let api = self.emitter.api;
        Some(match *data {
            | InstData::Const { ty, .. } | InstData::WideConst { ty, .. } =>
                api.bits(ty, self.body.const_bits(data)?),
            | InstData::Nullary {
                opcode: Opcode::Null,
                ty,
            } => api.null(api.ty(ty)),
            | InstData::Nullary {
                opcode: Opcode::Poison,
                ty,
            } => api.poison(api.ty(ty)),
            | InstData::StackAddr { slot } => self.slots[slot.index()],
            | InstData::GlobalAddr { global } => self.emitter.globals[global.index()],
            | InstData::FuncAddr { func } => self.emitter.functions[func.index()],
            | InstData::BlockAddr { label } => api.block_address(
                self.function,
                self.blocks[self.body.label_block(label)?.index()]?,
            ),
            | _ => return None,
        })
    }

    fn destination(&self, call: BlockCall) -> Result<api::Block<'id>, EmitError<'m>> {
        self.blocks[self.body.block_call(call).0.index()].ok_or_else(|| std::fmt::Error.into())
    }

    fn inst(&self, inst: Inst) -> Result<Option<Val<'id>>, EmitError<'m>> {
        let data = self.body.inst(inst);
        if folds(self.emitter.module, data) {
            return Ok(self.constant(data));
        }
        let api = self.emitter.api;
        let opcode = data.opcode();
        let value = match *data {
            | InstData::Binary {
                ty,
                flags,
                args: [a, b],
                ..
            } => {
                let (a, b) = (self.value(a)?, self.value(b)?);
                match opcode {
                    | _ if opcode.is_overflow() => {
                        let name = if opcode == Opcode::UaddOverflow {
                            "llvm.uadd.with.overflow"
                        } else {
                            "llvm.umul.with.overflow"
                        };
                        let pair = self.intrinsic(name, &[a, b], &[api.ty(ty)]);
                        api.extract_value(pair, 1)
                    },
                    | Opcode::PtrAdd => api.gep(a, b, flags.contains(InstFlags::INBOUNDS)),
                    // A size hint for `object_size`; LLVM has no use for it.
                    | Opcode::Subobject | Opcode::Allocated => a,
                    | Opcode::VaCopy =>
                        self.intrinsic("llvm.va_copy", &[a, b], &[api.ty(Type::Ptr)]),
                    | Opcode::Fadd | Opcode::Fsub | Opcode::Fmul | Opcode::Fdiv | Opcode::Frem
                        if self.strict(&[ty]) =>
                    {
                        let name = match opcode {
                            | Opcode::Fadd => "llvm.experimental.constrained.fadd",
                            | Opcode::Fsub => "llvm.experimental.constrained.fsub",
                            | Opcode::Fmul => "llvm.experimental.constrained.fmul",
                            | Opcode::Fdiv => "llvm.experimental.constrained.fdiv",
                            | _ => "llvm.experimental.constrained.frem",
                        };
                        let b = if matches!(opcode, Opcode::Fadd | Opcode::Fsub) {
                            self.opaque_operand(b, ty)
                        } else {
                            b
                        };
                        self.constrained(name, &[a, b], true, &[api.ty(ty)])
                    },
                    | _ => {
                        let value = api.binary(binary_opcode(opcode), a, b);
                        api.flags(value, flags);
                        value
                    },
                }
            },
            | InstData::Atomic {
                op,
                ty,
                args,
                order,
                failure,
                align,
                flags,
            } => {
                let mut values = ArenaVec::new_in(self.emitter.arena);
                for &arg in self.body.value_list(args) {
                    values.push(self.value(arg)?);
                }
                if op.is_bytes() {
                    let value = api.atomic_bytes(op, &values, order, failure);
                    return Ok(op.has_result().then_some(value));
                }
                let Some(value) = api.atomic(op, ty, &values, order, failure) else {
                    return Ok(None);
                };
                if !op.is_fence() {
                    api.alignment(value, align.bytes());
                    api.volatile(value, flags.contains(InstFlags::VOLATILE));
                }
                if !op.has_result() {
                    return Ok(None);
                }
                if op == crate::ir::AtomicOp::CompareExchange {
                    api.extract_value(value, 0)
                } else {
                    value
                }
            },
            // The middle end answers every query before a back end runs
            // (`optimizer::resolve_object_sizes`), so that all back ends
            // agree; one left in text gets the answer for an unknown object.
            // `llvm.objectsize` would answer it after LLVM's inlining, but
            // differently from the interpreter, and it cannot tell modes 1
            // and 3 a member from its enclosing object.
            | InstData::ObjectSize { ty, query, .. } => api.bits(ty, query.unknown(ty)),
            // Likewise answered before a back end runs
            // (`optimizer::resolve_constant_queries`); `llvm.is.constant`
            // would answer one left in text after LLVM's own passes,
            // differently from the interpreter.
            | InstData::IsConstant { .. } => api.bits(Type::I1, 0),
            | InstData::DynAlloca { size, align, .. } => {
                let value = api.array_alloca(api.ty(Type::I8), self.value(size)?);
                api.alignment(value, align.bytes());
                value
            },
            // A `ret` of the function's own type from the block's words;
            // the `unreachable` that follows gets a block of its own.
            | InstData::Unary {
                opcode: Opcode::ApplyReturn,
                arg,
                ..
            } => {
                let block = self.value(arg)?;
                let result = match self.signature.result_param() {
                    | Some(ParamAbi::Registers(registers)) => Some(registers_type(api, registers)),
                    | _ => self.signature.result.map(|ty| api.ty(ty)),
                };
                let value = super::apply::result(
                    api,
                    self.signature,
                    result,
                    |ty| register_part_type(api, ty),
                    block,
                );
                let returned = match value {
                    | Some(value) => api.ret(value),
                    | None => api.ret_void(),
                };
                let dead = api.block(
                    self.function,
                    api.name(format_in!(self.emitter.arena, "{inst}.after")),
                );
                api.position(dead);
                returned
            },
            | InstData::Unary { ty, arg, .. } => {
                let from = self.body.value_type(arg);
                let arg = self.value(arg)?;
                match opcode {
                    | Opcode::Clz | Opcode::ClzDefined | Opcode::Ctz | Opcode::CtzDefined => {
                        let name = if matches!(opcode, Opcode::Clz | Opcode::ClzDefined) {
                            "llvm.ctlz"
                        } else {
                            "llvm.cttz"
                        };
                        self.intrinsic(
                            name,
                            &[
                                arg,
                                api.bits(
                                    Type::I1,
                                    u128::from(matches!(opcode, Opcode::Clz | Opcode::Ctz)),
                                ),
                            ],
                            &[api.ty(ty)],
                        )
                    },
                    | Opcode::Popcount => self.intrinsic("llvm.ctpop", &[arg], &[api.ty(ty)]),
                    | Opcode::Bswap => self.intrinsic("llvm.bswap", &[arg], &[api.ty(ty)]),
                    | Opcode::StackRestore =>
                        self.intrinsic("llvm.stackrestore", &[arg], &[api.ty(Type::Ptr)]),
                    // A constant rounding mode's bracket, as LLVM installs
                    // a mode (Clang emits none; `lowering/static_rounding.rs`).
                    // LLVM keeps one mode: a state split between the x87
                    // control word and MXCSR comes back as the x87 one.
                    | Opcode::SetRounding | Opcode::RestoreRounding =>
                        self.intrinsic("llvm.set.rounding", &[arg], &[]),
                    // GCC's builtin non-local jumps, as Clang emits them.
                    | Opcode::SjljSetjmp => self.sjlj_setjmp(arg),
                    | Opcode::SjljLongjmp => self.sjlj_longjmp(arg),
                    | Opcode::AdjustTrampoline =>
                        self.intrinsic("llvm.adjust.trampoline", &[arg], &[]),
                    | Opcode::Fneg => api.fneg(arg),
                    | Opcode::Freeze => api.freeze(arg),
                    | Opcode::VaArg => api.va_arg(arg, api.ty(ty)),
                    | Opcode::VaStart =>
                        self.intrinsic("llvm.va_start", &[arg], &[api.ty(Type::Ptr)]),
                    | Opcode::VaEnd => self.intrinsic("llvm.va_end", &[arg], &[api.ty(Type::Ptr)]),
                    | Opcode::Assume => self.intrinsic("llvm.assume", &[arg], &[]),
                    // The IR rounds an integer or a wide float to `bf16` once,
                    // as libgcc's `__floattibf` and `__truncdfbf2` do. LLVM
                    // rounds an integer conversion to `float` first, and
                    // folds `fptrunc (sitofp x)` into one when the middle
                    // type holds `x` exactly, so these call libgcc.
                    | Opcode::Sitofp | Opcode::Uitofp if ty == Type::BF16 && from == Type::I128 => {
                        let name = if opcode == Opcode::Sitofp {
                            c"__floattibf"
                        } else {
                            c"__floatuntibf"
                        };
                        api.runtime_call(name, Type::BF16, &[Type::I128], &[arg])
                    },
                    // GCC 14 calls libgcc where AVX-512 Foundation lacks the
                    // narrow conversions and F16C is off; LLVM would use
                    // F16C, which it keeps under AVX512F.
                    | Opcode::Fpext
                        if self.half_libcalls
                            && from == Type::F16
                            && matches!(ty, Type::F32 | Type::F64) =>
                    {
                        let name = if ty == Type::F32 {
                            c"__extendhfsf2"
                        } else {
                            c"__extendhfdf2"
                        };
                        api.runtime_call(name, ty, &[from], &[arg])
                    },
                    | Opcode::Fptrunc
                        if self.half_libcalls
                            && ty == Type::F16
                            && matches!(from, Type::F32 | Type::F64) =>
                    {
                        let name = if from == Type::F32 {
                            c"__truncsfhf2"
                        } else {
                            c"__truncdfhf2"
                        };
                        api.runtime_call(name, ty, &[from], &[arg])
                    },
                    | Opcode::Fptrunc if ty == Type::BF16 && from != Type::F32 => {
                        let name = match from {
                            | Type::F64 => c"__truncdfbf2",
                            | Type::F80 => c"__truncxfbf2",
                            | _ => c"__trunctfbf2",
                        };
                        api.runtime_call(name, Type::BF16, &[from], &[arg])
                    },
                    | Opcode::Fpext
                    | Opcode::Fptrunc
                    | Opcode::Sitofp
                    | Opcode::Uitofp
                    | Opcode::Fptosi
                    | Opcode::Fptoui
                        if self.strict(&[ty, from]) =>
                    {
                        let (name, rounds) = match opcode {
                            | Opcode::Fpext => ("llvm.experimental.constrained.fpext", false),
                            | Opcode::Fptrunc => ("llvm.experimental.constrained.fptrunc", true),
                            | Opcode::Sitofp => ("llvm.experimental.constrained.sitofp", true),
                            | Opcode::Uitofp => ("llvm.experimental.constrained.uitofp", true),
                            | Opcode::Fptosi => ("llvm.experimental.constrained.fptosi", false),
                            | _ => ("llvm.experimental.constrained.fptoui", false),
                        };
                        self.constrained(name, &[arg], rounds, &[api.ty(ty), api.ty(from)])
                    },
                    | _ => api.cast(cast_opcode(opcode), arg, api.ty(ty)),
                }
            },
            | InstData::IntCompare {
                cond, args: [a, b], ..
            } => api.icmp(int_condition(cond), self.value(a)?, self.value(b)?),
            | InstData::FloatCompare {
                cond,
                flags,
                args: [a, b],
                ..
            } => self.float_compare(cond, flags, a, b)?,
            | InstData::Select {
                args: [cond, a, b], ..
            } => api.select(self.value(cond)?, self.value(a)?, self.value(b)?),
            | InstData::Load {
                ty,
                flags,
                align,
                addr,
                ..
            } => {
                let value = api.load(api.ty(ty), self.value(addr)?);
                api.alignment(value, align.bytes());
                api.volatile(value, flags.contains(InstFlags::VOLATILE));
                value
            },
            | InstData::Store {
                flags,
                align,
                args: [value, addr],
                ..
            } => {
                let value = api.store(self.value(value)?, self.value(addr)?);
                api.alignment(value, align.bytes());
                api.volatile(value, flags.contains(InstFlags::VOLATILE));
                value
            },
            | InstData::MemoryRange {
                args: [storage, func, chain],
                ..
            } if opcode == Opcode::Trampoline => {
                // `llvm.adjust.trampoline` gives the storage itself on the
                // x86 targets, so the IR calls the storage. Using
                // `llvm.init.trampoline` also leaves out the module's
                // non-executable stack note, as GCC marks a module whose
                // trampolines live on the stack.
                self.intrinsic(
                    "llvm.init.trampoline",
                    &[self.value(storage)?, self.value(func)?, self.value(chain)?],
                    &[],
                )
            },
            | InstData::MemoryRange {
                flags,
                align,
                args: [dst, src, size],
                ..
            } => {
                let fill = opcode == Opcode::Fill;
                let name = if fill {
                    "llvm.memset"
                } else if flags.contains(InstFlags::MAY_OVERLAP) {
                    "llvm.memmove"
                } else {
                    "llvm.memcpy"
                };
                let ptr = api.ty(Type::Ptr);
                let overloads = if fill {
                    &[ptr, api.ty(Type::I64)][..]
                } else {
                    &[ptr, ptr, api.ty(Type::I64)][..]
                };
                let call = self.intrinsic(
                    name,
                    &[
                        self.value(dst)?,
                        self.value(src)?,
                        self.value(size)?,
                        api.bits(Type::I1, u128::from(flags.contains(InstFlags::VOLATILE))),
                    ],
                    overloads,
                );
                api.attribute(call, 1, "align", align.bytes(), None, true);
                if !fill {
                    api.attribute(call, 2, "align", align.bytes(), None, true);
                }
                call
            },
            | InstData::Call { func, args, .. } => {
                let call = self.call(
                    inst,
                    self.emitter.functions[func.index()],
                    self.emitter.module.function_signature(func),
                    self.body.value_list(args),
                )?;
                if let Some(id) = self.body.call_diagnostic(inst) {
                    api.call_diagnostic(call, id);
                }
                if self.emitter.module.returns_twice(func) {
                    returns_twice(api, call, true);
                }
                call
            },
            | InstData::CallIndirect { sig, args, .. } => {
                let (&callee, args) = self
                    .body
                    .value_list(args)
                    .split_first()
                    .ok_or(std::fmt::Error)?;
                let call = self.call(
                    inst,
                    self.value(callee)?,
                    self.emitter.module.signature(sig),
                    args,
                )?;
                if let Some(id) = self.body.call_diagnostic(inst) {
                    api.call_diagnostic(call, id);
                }
                if self.emitter.indirect_returns_twice {
                    returns_twice(api, call, true);
                }
                call
            },
            | InstData::InlineAsm { asm, args } => {
                self.inline_asm(
                    self.emitter.module.inline_asm(asm),
                    self.body.value_list(args),
                )?;
                return Ok(None);
            },
            | InstData::Intrinsic {
                intrinsic,
                immediate,
                args,
            } => match self.target_intrinsic(intrinsic, immediate, self.body.value_list(args))? {
                | Some(result) => result,
                | None => return Ok(None),
            },
            | InstData::Jump { dest } => api.jump(self.destination(dest)?),
            | InstData::Brif {
                cond,
                dests: [then, other],
            } => api.branch(
                self.value(cond)?,
                self.destination(then)?,
                self.destination(other)?,
            ),
            | InstData::Switch {
                value,
                default,
                cases,
            } => {
                let cases = self.body.switch_cases(cases);
                let switch = api.switch(
                    self.value(value)?,
                    self.destination(default)?,
                    u32::try_from(cases.len()).map_err(|_| std::fmt::Error)?,
                );
                for (bits, dest) in cases {
                    api.add_case(
                        switch,
                        api.bits(self.body.value_type(value), bits),
                        self.destination(dest)?,
                    );
                }
                switch
            },
            // Control running off a naked body has no epilogue to return
            // through; GCC ends such a function with `ud2`.
            | InstData::Return { .. } if self.entry == EntryConvention::Naked => {
                _ = self.intrinsic("llvm.trap", &[], &[]);
                api.unreachable()
            },
            | InstData::Return { value: Some(value) } => api.ret(self.value(value)?),
            | InstData::Return { value: None } =>
                if let Some(result) = self.tail_result.take() {
                    api.ret(result)
                } else if let Some(ParamAbi::Registers(registers)) = self.signature.result_param() {
                    let entry = self.body.entry_block().ok_or(std::fmt::Error)?;
                    let area = *self
                        .body
                        .block_params(entry)
                        .first()
                        .ok_or(std::fmt::Error)?;
                    let value = self.register_return(registers, self.value(area)?);
                    api.set_name(value, &return_name(inst, self.emitter.arena));
                    api.ret(value)
                } else {
                    api.ret_void()
                },
            | InstData::Nullary {
                opcode: Opcode::ApplyArgs,
                ..
            } => self.apply_args.ok_or(std::fmt::Error)?,
            // The assembly routine the module carries for it, declared and
            // appended at the first call.
            | InstData::Apply {
                args: [callee, block, size],
            } => {
                let result = self
                    .apply_results
                    .iter()
                    .find(|&&(site, _)| site == inst)
                    .ok_or(std::fmt::Error)?
                    .1;
                if api.named_function(super::apply::HELPER_NAME).is_none() {
                    api.append_att_module_asm(super::apply::HELPER);
                }
                let call = api.runtime_call(
                    super::apply::HELPER_NAME,
                    Type::Ptr,
                    &[Type::Ptr, Type::Ptr, Type::I64, Type::Ptr],
                    &[
                        self.value(callee)?,
                        self.value(block)?,
                        self.value(size)?,
                        result,
                    ],
                );
                if let Some(helper) = api.named_function(super::apply::HELPER_NAME) {
                    api.hidden(helper, false);
                }
                call
            },
            | InstData::Nullary {
                opcode: Opcode::StackSave,
                ..
            } => {
                let stack = self.intrinsic("llvm.stacksave", &[], &[api.ty(Type::Ptr)]);
                if self.naked_frame > 0 {
                    // What a register variable in `%rsp` reads: the entry
                    // `%rsp`.
                    let frame = u128::from(self.naked_frame);
                    api.gep(stack, api.bits(Type::I64, frame), true)
                } else {
                    stack
                }
            },
            | InstData::Nullary {
                opcode: Opcode::FrameAddress,
                ..
            } => {
                let level = api.bits(Type::I32, 0);
                self.intrinsic("llvm.frameaddress", &[level], &[api.ty(Type::Ptr)])
            },
            | InstData::Nullary {
                opcode: Opcode::ReturnAddress,
                ..
            } => {
                let level = api.bits(Type::I32, 0);
                self.intrinsic("llvm.returnaddress", &[level], &[api.ty(Type::Ptr)])
            },
            | InstData::Nullary {
                opcode: Opcode::Trap,
                ..
            } => self.intrinsic("llvm.trap", &[], &[]),
            | InstData::Nullary {
                opcode: Opcode::DebugTrap,
                ..
            } => self.intrinsic("llvm.debugtrap", &[], &[]),
            | InstData::Nullary {
                opcode: Opcode::ReadTimestamp,
                ..
            } => self.intrinsic("llvm.x86.rdtsc", &[], &[]),
            | InstData::Nullary {
                opcode: Opcode::GetRounding | Opcode::SaveRounding,
                ..
            } => self.intrinsic("llvm.get.rounding", &[], &[]),
            // MXCSR's bit 6, through `stmxcsr` as an `asm` with side
            // effects: LLVM moves `llvm.x86.sse.stmxcsr`, which only writes
            // the slot, across a program's `ldmxcsr` in an `asm` without a
            // memory clobber (`_mm_setcsr`), and so would read a stale bit.
            | InstData::Nullary {
                opcode: Opcode::DenormalsAreZero,
                ..
            } => {
                let slot = self.mxcsr.ok_or(std::fmt::Error)?;
                let ptr = api.ty(Type::Ptr);
                let signature = api.signature(api.void(), &[ptr], false);
                let store = api.inline_asm(signature, "stmxcsr $0", "=*m", true);
                let call = api.call(signature, store, &[slot]);
                api.attribute(call, 1, "elementtype", 0, Some(api.ty(Type::I32)), true);
                let i32 = api.ty(Type::I32);
                let csr = api.load(i32, slot);
                api.alignment(csr, 4);
                let shifted = api.binary(LLVMOpcode::LLVMLShr, csr, api.bits(Type::I32, 6));
                api.binary(LLVMOpcode::LLVMAnd, shifted, api.bits(Type::I32, 1))
            },
            | InstData::IndirectBr { addr, dests } => {
                let dests = self.body.block_list(dests);
                let branch = api.indirect_br(
                    self.value(addr)?,
                    u32::try_from(dests.len()).map_err(|_| std::fmt::Error)?,
                );
                for dest in dests {
                    api.add_destination(branch, self.destination(dest)?);
                }
                branch
            },
            | InstData::Unreachable => api.unreachable(),
            // The `invoke` went to a block of its own (`call`).
            | InstData::Try { dests: [normal, _] } => api.jump(self.destination(normal)?),
            | InstData::LandingPad => api.landing_pad(),
            | InstData::Resume { exception } => api.resume(self.value(exception)?),
            // The evaluating thread's copy, as Clang computes it; a bare use
            // of the global would let LLVM reuse one thread's address in
            // another.
            | InstData::GlobalAddr { global } => self.intrinsic(
                "llvm.threadlocal.address",
                &[self.emitter.globals[global.index()]],
                &[api.ty(Type::Ptr)],
            ),
            | _ => return Err(std::fmt::Error.into()),
        };
        Ok(Some(value))
    }

    /// Packs the same bytes `interpreter::return_from` copies independently.
    /// A scalar load would spread one poison byte over its defined neighbors.
    /// Byte-vector loads retain lane poison, and vector freeze freezes each
    /// byte separately before the bitcast combines them into a register.
    /// C99: §6.2.6.1 paragraph 4, p. 37; PDF p. 49 (object representation);
    /// register packing and poison refinement are additional IR contracts.
    fn register_return(&self, registers: ResultRegisters, area: Val<'id>) -> Val<'id> {
        let api = self.emitter.api;
        let result_ty = registers_type(api, registers);
        // Named registers: each piece from its bytes, as one whole vector's.
        if registers.whole != 0 && registers.piece != 0 {
            let piece = u64::from(registers.piece);
            let mut result = api.poison(result_ty);
            for index in 0..u32::from(registers.whole / registers.piece) {
                let offset = u64::from(index) * piece;
                let address = if offset == 0 {
                    area
                } else {
                    api.gep(area, api.bits(Type::I64, u128::from(offset)), true)
                };
                let align = registers.align.bytes().max(8).min(if offset == 0 {
                    u64::MAX
                } else {
                    offset.isolate_lowest_one()
                });
                let bytes = self.whole_vector_bytes(address, piece, align);
                let frozen = if self.signature.result_noundef {
                    bytes
                } else {
                    api.freeze(bytes)
                };
                let part = api.cast(
                    LLVMOpcode::LLVMBitCast,
                    frozen,
                    whole_vector_type(api, piece),
                );
                result = api.insert_value(result, part, index);
            }
            return result;
        }
        if registers.whole != 0 {
            let bytes = self.whole_vector_bytes(
                area,
                u64::from(registers.whole),
                registers.align.bytes().max(8),
            );
            let frozen = if self.signature.result_noundef {
                bytes
            } else {
                api.freeze(bytes)
            };
            return api.cast(LLVMOpcode::LLVMBitCast, frozen, result_ty);
        }
        let mut result = api.poison(result_ty);
        for ((offset, ty), index) in registers.parts().zip(0_u32..) {
            let addr = if offset == 0 {
                area
            } else {
                api.gep(area, api.bits(Type::I64, u128::from(offset)), true)
            };
            let bytes = api.load(api.vector(api.ty(Type::I8), ty.bytes()), addr);
            // The private return area is at least eight-byte aligned; each
            // explicit part offset refines that base guarantee.
            let align = registers.align.bytes().max(8);
            api.alignment(
                bytes,
                if offset == 0 {
                    align
                } else {
                    align.min(offset)
                },
            );
            let frozen = if self.signature.result_noundef || registers.complex {
                bytes
            } else {
                api.freeze(bytes)
            };
            let part_ty = if registers.second.is_some() {
                register_part_type(api, ty)
            } else {
                result_ty
            };
            let part = api.cast(LLVMOpcode::LLVMBitCast, frozen, part_ty);
            result = if registers.second.is_some() {
                api.insert_value(result, part, index)
            } else {
                part
            };
        }
        result
    }

    /// The bytes of a vector that travels whole, as a byte vector, which keeps
    /// each byte's poison as [`Self::register_return`] does.
    fn whole_vector_bytes(&self, address: Val<'id>, size: u64, align: u64) -> Val<'id> {
        let api = self.emitter.api;
        let bytes = api.load(
            api.vector(api.ty(Type::I8), u32::try_from(size).unwrap_or(u32::MAX)),
            address,
        );
        api.alignment(bytes, align);
        bytes
    }

    /// `llvm.eh.sjlj.setjmp` on the `buffer` lowering filled as Clang
    /// fills it. LLVM's `llvm.eh.sjlj.longjmp` reloads the frame pointer
    /// register from word 0, which the resume code addresses the frame
    /// through. On Windows x64 that register is not `llvm.frameaddress`:
    /// the prologue points `rbp` into the frame (`.seh_setframe %rbp, N`)
    /// while the frame address is the stack pointer after the prologue, so
    /// a resumed function read its locals and callee-saved registers
    /// N bytes off and crashed. There word 0 takes `rbp` itself, the
    /// function keeps a frame pointer, and the call is `returns_twice`,
    /// which keeps LLVM from inlining it into a caller that may have none.
    /// GNU extension: GCC manual, "Nonlocal Gotos".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html>
    fn sjlj_setjmp(&self, buffer: Val<'id>) -> Val<'id> {
        let api = self.emitter.api;
        let windows = matches!(
            self.emitter.target,
            Target::WindowsGnu | Target::WindowsMsvc
        );
        if windows {
            api.string_attribute(self.function, "frame-pointer", "all");
            let register = api.metadata_name("rbp");
            let frame = self.intrinsic("llvm.read_register", &[register], &[api.ty(Type::I64)]);
            let frame = api.cast(LLVMOpcode::LLVMIntToPtr, frame, api.ty(Type::Ptr));
            let store = api.store(frame, buffer);
            api.alignment(store, 8);
        }
        let call = self.intrinsic("llvm.eh.sjlj.setjmp", &[buffer], &[]);
        if windows {
            returns_twice(api, call, true);
        }
        call
    }

    /// `llvm.eh.sjlj.longjmp` on a `buffer` held in a register. The X86
    /// back end reloads the frame pointer from word 0 first and the other
    /// words after it, so a buffer in a frame that keeps a frame pointer,
    /// addressed from it, would have its stack pointer and resume address
    /// read through the new one; Clang 18 at `-O2 -fno-omit-frame-pointer`
    /// jumps nowhere that way. An empty `asm` hands the address over in a
    /// register. GNU extension: GCC manual, "Nonlocal Gotos".
    fn sjlj_longjmp(&self, buffer: Val<'id>) -> Val<'id> {
        let api = self.emitter.api;
        let ptr = api.ty(Type::Ptr);
        let ty = api.signature(ptr, &[ptr], false);
        let register = api.inline_asm(ty, "", "=r,0", false);
        let buffer = api.call(ty, register, &[buffer]);
        self.intrinsic("llvm.eh.sjlj.longjmp", &[buffer], &[])
    }

    /// `value`, of floating type `ty`, as the operand of a constrained
    /// addition or subtraction where the rounding mode may change, passed
    /// through an empty `asm` that LLVM cannot see into. LLVM 23 folds a
    /// constrained `fadd` or `fsub` of constants whose exact result is
    /// zero, like `-0.0 - -0.0` or `1.5 - 1.5`, to `+0`, the result to
    /// nearest, where rounding downward gives `-0` (Clang 18 at `-O2
    /// -ffp-model=strict` does too): with one operand unknown it folds
    /// nothing. The copy costs a register move at most. C99 §F.7.3p1, p.
    /// 449; IEEE 754-2008 §6.3.
    fn opaque_operand(&self, value: Val<'id>, ty: Type) -> Val<'id> {
        let constraint = match ty {
            | Type::F32 | Type::F64 | Type::F128 if self.emitter.dynamic_rounding => "=x,0",
            | Type::F80 if self.emitter.dynamic_rounding => "={st},0",
            | _ => return value,
        };
        let api = self.emitter.api;
        let llvm = api.ty(ty);
        let signature = api.signature(llvm, &[llvm], false);
        let copy = api.inline_asm(signature, "", constraint, false);
        api.call(signature, copy, &[value])
    }

    /// An `fcmp`. Where the floating environment is observable
    /// (`Module::floating_environment_access`), the comparison keeps its
    /// exceptions with `fpexcept.strict`, so LLVM neither removes nor moves
    /// it, as bcc's optimizer does not: a quiet one raises the invalid
    /// exception for a signaling NaN only, a signaling one for a quiet NaN
    /// too. That holds in a `bf16` module too, whose functions are not
    /// `strictfp` ([`strict`]): LLVM 23 keeps a strict constrained comparison
    /// there as well. Elsewhere, while traps
    /// are kept, a signaling comparison is LLVM's `constrained.fcmps` with
    /// `fpexcept.maytrap`, which x86 selects as `comisd` or `fcomi`. LLVM
    /// then neither speculates it nor keeps it when unused or decided by
    /// constants, as GCC does under `-ftrapping-math`, and the function's
    /// other operations stay ordinary ones, optimized as before: the
    /// function is not `strictfp`, which only orders constrained operations
    /// among themselves (`LangRef`, "Constrained Floating-Point
    /// Intrinsics"). A quiet comparison is a plain `fcmp`, which LLVM takes
    /// to raise nothing.
    fn float_compare(
        &self,
        cond: FloatCC,
        flags: InstFlags,
        a: Value,
        b: Value,
    ) -> Result<Val<'id>, EmitError<'m>> {
        let api = self.emitter.api;
        let ty = self.body.value_type(a);
        let signaling = flags.contains(InstFlags::SIGNALING);
        let (a, b) = (self.value(a)?, self.value(b)?);
        let module = self.emitter.module;
        let observable = module.floating_environment_access() && ty != Type::BF16;
        let traps = signaling && module.signaling_compares_trap() && ty != Type::BF16;
        if !(observable || traps) {
            return Ok(api.fcmp(float_condition(cond), a, b));
        }
        let operand = api.ty(ty);
        let strict = if observable {
            "fpexcept.strict"
        } else {
            "fpexcept.maytrap"
        };
        let compare = |name: &str, cond: FloatCC, behavior: &str| {
            let predicate = api.metadata_string(float_condition_name(cond));
            let behavior = api.metadata_string(behavior);
            self.intrinsic(name, &[a, b, predicate, behavior], &[operand])
        };
        Ok(if !signaling {
            compare(
                "llvm.experimental.constrained.fcmp",
                cond,
                "fpexcept.strict",
            )
        } else if ty == Type::F128
            && let Some((first, second, opcode)) = quad_signaling_halves(cond)
        {
            let fcmps = "llvm.experimental.constrained.fcmps";
            api.binary(
                opcode,
                compare(fcmps, first, strict),
                compare(fcmps, second, strict),
            )
        } else {
            compare("llvm.experimental.constrained.fcmps", cond, strict)
        })
    }

    /// Whether an operation on values of `types` is emitted as a constrained
    /// one, keeping its exceptions under `-fsignaling-nans` ([`strict`]).
    fn strict(&self, types: &[Type]) -> bool {
        self.emitter.strict && !types.contains(&Type::BF16)
    }

    /// A constrained floating operation, which keeps its exceptions under
    /// `-fsignaling-nans`: the operands, then the rounding mode if the
    /// operation `rounds` (the dynamic one where the program may change it),
    /// and the strict exception behavior.
    fn constrained(
        &self,
        name: &str,
        operands: &[Val<'id>],
        rounds: bool,
        overloads: &[Ty<'id>],
    ) -> Val<'id> {
        let api = self.emitter.api;
        let mut args = ArenaVec::with_capacity_in(operands.len() + 2, self.emitter.arena);
        args.extend_from_slice(operands);
        if rounds {
            args.push(api.metadata_string(if self.emitter.dynamic_rounding {
                "round.dynamic"
            } else {
                "round.tonearest"
            }));
        }
        args.push(api.metadata_string("fpexcept.strict"));
        self.intrinsic(name, &args, overloads)
    }

    fn intrinsic(&self, name: &str, args: &[Val<'id>], overloads: &[Ty<'id>]) -> Val<'id> {
        let api = self.emitter.api;
        let (function, ty) = api.intrinsic(name, overloads);
        api.call(ty, function, args)
    }

    /// A named target instruction: the LLVM intrinsic Clang calls for it,
    /// on the vectors its operands point to, with the result stored through
    /// the destination when it is a vector. The vectors are read and written
    /// with alignment 1, since a vector object may be a member of a packed
    /// record. Returns the scalar result, if the intrinsic has one.
    fn target_intrinsic(
        &self,
        intrinsic: Intrinsic,
        immediate: u8,
        args: &[Value],
    ) -> Result<Option<Val<'id>>, EmitError<'m>> {
        let api = self.emitter.api;
        let signature = intrinsic.signature();
        if matches!(
            intrinsic,
            Intrinsic::ReadRegister | Intrinsic::WriteRegister
        ) {
            return self.fixed_register(immediate, args);
        }
        if let Intrinsic::Vcvtph2ps | Intrinsic::Vcvtph2ps256 = intrinsic {
            return self.widen_halves(intrinsic, args).map(|()| None);
        }
        if intrinsic.random().is_some() {
            // `{ number, valid }`: the number is stored, the flag returned,
            // as Clang emits `__builtin_ia32_rdrand32_step`.
            let pair = self.intrinsic(signature.llvm, &[], &[]);
            let store = api.store(api.extract_value(pair, 0), self.value(args[0])?);
            api.alignment(store, 1);
            return Ok(Some(api.extract_value(pair, 1)));
        }
        let vector = |lane: Type, count: u8| api.vector(api.ty(lane), u32::from(count));
        let (destination, operands) = if signature.has_destination() {
            let (&destination, operands) = args.split_first().ok_or(std::fmt::Error)?;
            (Some(destination), operands)
        } else {
            (None, args)
        };
        let mut values = ArenaVec::with_capacity_in(operands.len() + 1, self.emitter.arena);
        for (&operand, &arg) in signature.operands.iter().zip(operands) {
            let value = self.value(arg)?;
            values.push(match operand {
                | IntrinsicOperand::Vector(lane, count) => {
                    let loaded = api.load(vector(lane, count), value);
                    api.alignment(loaded, 1);
                    loaded
                },
                | IntrinsicOperand::Scalar(_) => value,
            });
        }
        if let Some(ty) = signature.immediate {
            values.push(api.bits(ty, u128::from(immediate)));
        }
        let result = match signature.result {
            | Some(IntrinsicOperand::Scalar(ty)) if signature.overloaded => Some(api.ty(ty)),
            | Some(IntrinsicOperand::Vector(lane, count)) if signature.overloaded =>
                Some(vector(lane, count)),
            | _ => None,
        };
        let operand = match signature.operands.last() {
            | Some(&IntrinsicOperand::Scalar(ty)) if signature.overloaded_operand =>
                Some(api.ty(ty)),
            | _ => None,
        };
        let mut overloads = ArenaVec::with_capacity_in(2, self.emitter.arena);
        overloads.extend([result, operand].into_iter().flatten());
        let call = if !self.emitter.strict
            && let Some(call) =
                square_roots::call(api, self.emitter.square_roots, intrinsic, self.avx, &values)
        {
            call
        } else if self.emitter.strict
            && let Intrinsic::Vcvtps2ph | Intrinsic::Vcvtps2ph256 = intrinsic
        {
            narrowing_asm(api, self.emitter.arena, intrinsic, immediate, values[0])
        } else if let Some(mnemonic) = self.assembled(intrinsic) {
            instruction_asm(
                api,
                self.emitter.arena,
                intrinsic,
                mnemonic,
                self.avx,
                &values,
            )
        } else if let Some(constrained) = match signature.llvm {
            | "llvm.sqrt" => Some("llvm.experimental.constrained.sqrt"),
            | "llvm.fma" => Some("llvm.experimental.constrained.fma"),
            | _ => None,
        } && let Some(IntrinsicOperand::Scalar(lane) | IntrinsicOperand::Vector(lane, _)) =
            signature.result
            && self.strict(&[lane])
        {
            // `__builtin_elementwise_sqrt` and `__builtin_elementwise_fma`
            // keep their exceptions and round in the program's mode where
            // the floating environment is observable, as every floating
            // operation does there; LLVM would fold `llvm.fma` of constants
            // to nearest even at -O0.
            if constrained == "llvm.experimental.constrained.fma" && self.emitter.dynamic_rounding {
                // LLVM folds a constrained `fma` of constants whose exact
                // result is zero, like `0 * 0.75 - 0`, to `+0`, the result
                // to nearest, where rounding downward gives `-0`, as it
                // does a constrained `fadd` ([`opaque_operand`]): an addend
                // it cannot see through leaves nothing to fold. A vector
                // addend is read with a volatile load, which works at
                // every width.
                if let (Some(IntrinsicOperand::Vector(..)), Some(&addend)) =
                    (signature.operands.get(2), values.get(2))
                {
                    api.volatile(addend, true);
                } else if let (Some(&IntrinsicOperand::Scalar(lane)), Some(addend)) =
                    (signature.operands.get(2), values.get_mut(2))
                {
                    *addend = self.opaque_operand(*addend, lane);
                }
            }
            self.constrained(constrained, &values, true, &overloads)
        } else {
            self.intrinsic(signature.llvm, &values, &overloads)
        };
        match (signature.result, destination) {
            | (Some(IntrinsicOperand::Vector(..)), Some(destination)) => {
                let store = api.store(call, self.value(destination)?);
                api.alignment(store, 1);
                Ok(None)
            },
            | (Some(IntrinsicOperand::Scalar(_)), _) => Ok(Some(call)),
            | _ => Ok(None),
        }
    }

    /// `vcvtph2ps`: the low half-precision lanes of the vector `args[1]`
    /// points to, extended to `float` and stored through `args[0]`, as
    /// Clang converts them (`__builtin_convertvector` of `half` lanes),
    /// which LLVM selects as the instruction where the function has F16C;
    /// a constrained extension where the floating environment is
    /// observable.
    fn widen_halves(&self, intrinsic: Intrinsic, args: &[Value]) -> Result<(), EmitError<'m>> {
        let api = self.emitter.api;
        let count = if intrinsic == Intrinsic::Vcvtph2ps {
            4
        } else {
            8
        };
        let halves = api.load(api.vector(api.ty(Type::I16), count), self.value(args[1])?);
        api.alignment(halves, 1);
        let half = api.vector(api.ty(Type::F16), count);
        let half = api.cast(LLVMOpcode::LLVMBitCast, halves, half);
        let wide = api.vector(api.ty(Type::F32), count);
        let widened = if self.strict(&[Type::F32]) {
            self.constrained(
                "llvm.experimental.constrained.fpext",
                &[half],
                false,
                &[wide, api.vector(api.ty(Type::F16), count)],
            )
        } else {
            api.cast(LLVMOpcode::LLVMFPExt, half, wide)
        };
        let store = api.store(widened, self.value(args[0])?);
        api.alignment(store, 1);
        Ok(())
    }

    /// A read (no operand) or a write of the fixed general register with
    /// the hardware encoding `register`, which every function of the module
    /// reserves (`symbols::code_features`): a `mov` in assembly with side
    /// effects, which LLVM keeps where it is.
    ///
    /// `llvm.read_register` and `llvm.write_register`, which Clang calls for
    /// a global register variable, are not sound here: LLVM 23's coalescer
    /// joins the copy from a reserved register with the value read, so a
    /// read before a call is taken from the register after it, where the
    /// callee has assigned the variable (`long a = x; bump(); return a;`
    /// returns the new value from `clang -ffixed-r12 -O2` too).
    /// GNU extension: GCC manual, "Global Register Variables".
    fn fixed_register(
        &self,
        register: u8,
        args: &[Value],
    ) -> Result<Option<Val<'id>>, EmitError<'m>> {
        let api = self.emitter.api;
        let arena = self.emitter.arena;
        let name = crate::ir::FixedRegisters::NAMES[usize::from(register & 15)];
        let word = api.ty(Type::I64);
        let intel = api.intel_syntax();
        if let Some(&value) = args.first() {
            let template = if intel {
                format_in!(arena, "mov {name}, $0")
            } else {
                format_in!(arena, "movq $0, %{name}")
            };
            let ty = api.signature(api.void(), &[word], false);
            let asm = api.inline_asm(ty, template, "r", true);
            _ = api.call(ty, asm, &[self.value(value)?]);
            return Ok(None);
        }
        // What a register variable in `%rsp` reads in a naked function
        // is the entry `%rsp`, above the room made for the frame.
        let frame = self.naked_frame;
        let template = if register == crate::ir::FixedRegisters::STACK_POINTER && frame > 0 {
            if intel {
                format_in!(arena, "lea $0, [rsp + {frame}]")
            } else {
                format_in!(arena, "leaq {frame}(%rsp), $0")
            }
        } else if intel {
            format_in!(arena, "mov $0, {name}")
        } else {
            format_in!(arena, "movq %{name}, $0")
        };
        let ty = api.signature(word, &[], false);
        let asm = api.inline_asm(ty, template, "=r", true);
        Ok(Some(api.call(ty, asm, &[])))
    }

    /// The mnemonic of a named instruction the function runs as assembly,
    /// if it does: GCC's square roots always, since they keep their
    /// exceptions as GCC's do, and under `-fsignaling-nans` the conversions
    /// to integers too, which keep them there as the rest of the
    /// function's floating operations do ([`strict`]).
    ///
    /// LLVM deletes or moves an unused `llvm.sqrt` or conversion, together
    /// with its exceptions, since its default floating-point environment
    /// makes their flags unobservable (`LangRef`, "Floating-Point
    /// Environment"). Its constrained intrinsics keep them, but only in a
    /// `strictfp` function whose floating operations are all constrained
    /// (`LangRef`, "Constrained Floating-Point Intrinsics"), which would cost
    /// the rest of a function that takes a square root its optimization.
    /// The assembly computes the same result, and LLVM neither deletes it
    /// nor moves it past a call that may read the flags. Outside
    /// `-fsignaling-nans`, a square root runs it through a helper that
    /// folds a constant operand first ([`square_roots`]).
    const fn assembled(&self, intrinsic: Intrinsic) -> Option<&'static str> {
        let strict = self.emitter.strict;
        Some(match intrinsic {
            | Intrinsic::SqrtPsStrict => "sqrtps",
            | Intrinsic::SqrtPdStrict => "sqrtpd",
            | Intrinsic::SqrtSsStrict => "sqrtss",
            | Intrinsic::SqrtSdStrict => "sqrtsd",
            | Intrinsic::CvtPs2dq | Intrinsic::CvtPs2dq256 if strict => "cvtps2dq",
            | Intrinsic::CvttPs2dq | Intrinsic::CvttPs2dq256 if strict => "cvttps2dq",
            | Intrinsic::CvtPd2dq | Intrinsic::CvtPd2dq256 if strict => "cvtpd2dq",
            | Intrinsic::CvttPd2dq | Intrinsic::CvttPd2dq256 if strict => "cvttpd2dq",
            | Intrinsic::CvtSs2si | Intrinsic::CvtSs2si64 if strict => "cvtss2si",
            | Intrinsic::CvttSs2si | Intrinsic::CvttSs2si64 if strict => "cvttss2si",
            | Intrinsic::CvtSd2si | Intrinsic::CvtSd2si64 if strict => "cvtsd2si",
            | Intrinsic::CvttSd2si | Intrinsic::CvttSd2si64 if strict => "cvttsd2si",
            | _ => return None,
        })
    }

    fn call(
        &self,
        inst: Inst,
        function: Val<'id>,
        signature: Signature<'_>,
        args: &[Value],
    ) -> Result<Val<'id>, EmitError<'m>> {
        let api = self.emitter.api;
        let mut arguments = ArenaVec::with_capacity_in(args.len(), self.emitter.arena);
        for (index, &arg) in args.iter().enumerate() {
            if passed(signature, index) {
                arguments.push(match signature.param_abi(index) {
                    | Some(ParamAbi::VectorRegister(layout)) => {
                        let bytes = self.whole_vector_bytes(
                            self.value(arg)?,
                            layout.size,
                            layout.align.bytes(),
                        );
                        api.cast(
                            LLVMOpcode::LLVMBitCast,
                            api.freeze(bytes),
                            vector_register_type(api, layout),
                        )
                    },
                    | _ => self.value(arg)?,
                });
            }
        }
        let ty = signature_type(api, signature, self.emitter.arena);
        let block = self.current.get();
        let call = match self
            .body
            .terminator(block)
            .map(|terminator| *self.body.inst(terminator))
        {
            // The call a `try` guards is an `invoke`, whose normal
            // destination takes the rest of the block.
            | Some(InstData::Try { dests: [_, unwind] })
                if self.body.guarded_call(block) == Some(inst) =>
            {
                let landing = self.destination(unwind)?;
                let next = api.block(
                    self.function,
                    api.name(format_in!(self.emitter.arena, "{block}.returned")),
                );
                self.invokes.borrow_mut()[block.index()] = Some(api.insert_block());
                let invoke = api.invoke(ty, function, &arguments, next, landing);
                api.position(next);
                invoke
            },
            | _ => api.call(ty, function, &arguments),
        };
        let mut call_attributes = attributes(api, signature, self.emitter.arena);
        if signature.variadic_noundef {
            let fixed = signature
                .params
                .iter()
                .enumerate()
                .filter(|&(index, _)| passed(signature, index))
                .count();
            for index in 0..args.len().saturating_sub(signature.params.len()) {
                call_attributes.push(api.indexed_attribute(
                    u32::try_from(fixed + index + 1).map_err(|_| std::fmt::Error)?,
                    "noundef",
                    0,
                    None,
                ));
            }
        }
        api.add_attributes(call, &call_attributes, true);
        let tail = self.body.inst(inst).tail_call();
        if tail.is_marked() {
            if tail == TailCall::MustTail && !self.same_lowered_signature(signature) {
                return Err(EmitError::MustTailSignature(self.name));
            }
            api.tail_call(call, tail == TailCall::MustTail);
        }
        if let Some(ParamAbi::Registers(registers)) = signature.result_param() {
            api.set_name(call, &return_name(inst, self.emitter.arena));
            // A tail call hands on this function's own return area, so its
            // registers are this function's result as they stand.
            let own = self
                .body
                .entry_block()
                .and_then(|entry| self.body.block_params(entry).first().copied());
            if tail.is_marked() && args.first().copied() == own {
                self.tail_result.set(Some(call));
            } else if let Some(&area) = args.first() {
                let store = api.store(call, self.value(area)?);
                api.alignment(store, registers.align.bytes());
            }
        }
        Ok(call)
    }

    /// Whether a callee of `signature` takes the parameters this function
    /// takes and returns what it returns, as LLVM's `musttail` requires:
    /// the same types, variadic or not, and the same structure parameters.
    fn same_lowered_signature(&self, signature: Signature<'_>) -> bool {
        let own = self.signature;
        own.params == signature.params
            && own.result == signature.result
            && own.variadic == signature.variadic
            && own.chain == signature.chain
            && own.aggregates.len() == signature.aggregates.len()
            && own
                .aggregates
                .iter()
                .zip(signature.aggregates)
                .all(|(mine, theirs)| mine.index == theirs.index && mine.abi == theirs.abi)
    }
}

impl<'m> BodyBuilder<'_, '_, 'm, '_> {
    /// Calls an LLVM inline assembly value built as Clang builds it:
    /// register and flag outputs are the call's results, stored to their
    /// output pointers after it; memory operands pass their address with
    /// an `elementtype` (`=*m`, `*m`); every x86 statement clobbers the
    /// flags (`~{dirflag},~{fpsr},~{flags}`), and `memory` adds
    /// `~{memory}`.
    /// GNU extension: GCC manual, "Extended Asm". LLVM Language Reference,
    /// "Inline Asm Constraint String".
    fn inline_asm(
        &self,
        asm: &crate::ir::InlineAsm<'_>,
        args: &[Value],
    ) -> Result<(), EmitError<'m>> {
        use crate::ir::AsmConstraint as C;
        let api = self.emitter.api;
        let arena = self.emitter.arena;
        let mut constraints = ArenaString::new_in(arena);
        let mut results = ArenaVec::new_in(arena);
        let mut params = ArenaVec::new_in(arena);
        let mut values = ArenaVec::new_in(arena);
        let mut elements = ArenaVec::new_in(arena);
        for (operand, &arg) in asm.operands.iter().zip(args) {
            if !constraints.is_empty() {
                constraints.push(',');
            }
            if operand.output {
                constraints.push('=');
            }
            if operand.early_clobber {
                constraints.push('&');
            }
            // The vector type of a vector operand, or of an input tied to
            // one: the register's bytes as 64-bit lanes.
            let vector = match operand.constraint {
                | C::Vector { bytes, .. } => Some(bytes),
                | C::Tied(output) =>
                    match asm.operands.get(output as usize).map(|o| o.constraint) {
                        | Some(C::Vector { bytes, .. }) => Some(bytes),
                        | _ => None,
                    },
                | _ => None,
            }
            .map(|bytes| api.vector(api.ty(Type::I64), u32::from(bytes) / 8));
            // An `i128` in a named SSE register passes as `<2 x i64>`: LLVM
            // takes an `i128` in `x` but not in `{xmm3}`.
            let quadword = operand.ty == Type::I128
                && match operand.constraint {
                    | C::SseRegister(_) => true,
                    | C::Tied(output) => matches!(
                        asm.operands.get(output as usize).map(|o| o.constraint),
                        Some(C::SseRegister(_))
                    ),
                    | _ => false,
                };
            let quadword = quadword.then(|| api.vector(api.ty(Type::I64), 2));
            match operand.constraint {
                | C::Memory => {
                    constraints.push_str("*m");
                    let element = if operand.bytes == operand.ty.bytes() {
                        api.ty(operand.ty)
                    } else {
                        api.array(api.ty(Type::I8), u64::from(operand.bytes))
                    };
                    elements.push((values.len(), element));
                    params.push(api.ty(Type::Ptr));
                    values.push(self.value(arg)?);
                },
                | constraint => {
                    match constraint {
                        | C::General(mask) => constraints.push_str(
                            general_constraint(mask)
                                .ok_or(EmitError::AsmRegisterSet(operand.constraint))?,
                        ),
                        | C::Sse => constraints.push('x'),
                        // A local register variable's register, by the name
                        // of the operand's width, as Clang passes it.
                        | C::SseRegister(register) => write!(constraints, "{{xmm{register}}}")?,
                        | C::Vector {
                            bytes,
                            register: Some(register),
                            ..
                        } => write!(
                            constraints,
                            "{{{}mm{register}}}",
                            if bytes == 64 { 'z' } else { 'y' }
                        )?,
                        | C::Vector { extended, .. } =>
                            constraints.push(if extended { 'v' } else { 'x' }),
                        // Clang's spellings of GCC's `t`, `u` and `f`; LLVM's
                        // x87 stackifier keeps the stack balanced around them.
                        | C::X87(C::X87_TOP) => constraints.push_str("{st}"),
                        | C::X87(C::X87_SECOND) => constraints.push_str("{st(1)}"),
                        | C::X87(_) => constraints.push('f'),
                        | C::Immediate => constraints.push('i'),
                        | C::Tied(output) => write!(constraints, "{output}")?,
                        | C::Flag(condition) => write!(
                            constraints,
                            "{{@cc{}}}",
                            crate::ir::ASM_CONDITIONS[usize::from(condition)]
                        )?,
                        | C::Memory => unreachable!("matched above"),
                    }
                    match vector {
                        // The vector moves between its object and the
                        // register through unaligned accesses.
                        | Some(ty) if operand.output => results.push((ty, arg, 1)),
                        | Some(ty) => {
                            let load = api.load(ty, self.value(arg)?);
                            api.alignment(load, 1);
                            params.push(ty);
                            values.push(load);
                        },
                        | None if let Some(ty) = quadword =>
                            if operand.output {
                                results.push((ty, arg, operand.bytes));
                            } else {
                                params.push(ty);
                                values.push(api.cast(
                                    LLVMOpcode::LLVMBitCast,
                                    self.value(arg)?,
                                    ty,
                                ));
                            },
                        | None if operand.output =>
                            results.push((api.ty(operand.ty), arg, operand.bytes)),
                        | None => {
                            params.push(api.ty(operand.ty));
                            values.push(self.value(arg)?);
                        },
                    }
                },
            }
        }
        if !constraints.is_empty() {
            constraints.push(',');
        }
        constraints.push_str("~{dirflag},~{fpsr},~{flags}");
        let clobbers = asm.clobbers;
        if clobbers.memory {
            constraints.push_str(",~{memory}");
        }
        for (index, name) in LLVM_GENERAL_NAMES.iter().enumerate() {
            if clobbers.general & (1 << index) != 0 {
                write!(constraints, ",~{{{name}}}")?;
            }
        }
        for index in 0..32 {
            if clobbers.sse & (1 << index) != 0 {
                write!(constraints, ",~{{xmm{index}}}")?;
            }
        }
        // LLVM takes a clobbered x87 register that holds an input as popped
        // by the assembly, as GCC does, and requires the outputs and
        // clobbers together to be the top of the stack. GCC also takes a
        // clobber further down as scratch space; that set is widened to
        // the whole stack, which tells LLVM every input is popped, so the
        // template is given the pops of the inputs it leaves. Which those
        // are is unknown when two inputs of different values name one
        // register, so that statement is refused.
        let written =
            asm.operands
                .iter()
                .filter(|operand| operand.output)
                .fold(0_u8, |mask, operand| match operand.constraint {
                    | C::X87(C::X87_TOP) => mask | 1,
                    | C::X87(C::X87_SECOND) => mask | 2,
                    | _ => mask,
                });
        let top = written | clobbers.x87;
        let mut template = asm.template;
        let x87 = match clobbers.x87 {
            | 0 => 0,
            | named if top & top.wrapping_add(1) == 0 => named,
            | _ => {
                template = x87_widened_template(asm, args, api.intel_syntax(), arena)?;
                u8::MAX
            },
        };
        for index in 0..8 {
            if x87 & (1 << index) != 0 {
                write!(constraints, ",~{{st({index})}}")?;
            }
        }
        for index in 0..8 {
            if clobbers.mmx & (1 << index) != 0 {
                write!(constraints, ",~{{mm{index}}}")?;
            }
            if clobbers.mask & (1 << index) != 0 {
                write!(constraints, ",~{{k{index}}}")?;
            }
        }
        let result = match results.as_slice() {
            | [] => api.void(),
            | [(ty, ..)] => *ty,
            | many => {
                let types = arena.alloc_slice_fill_iter(many.iter().map(|&(ty, ..)| ty));
                api.structure(types, false)
            },
        };
        let ty = api.signature(result, &params, false);
        let callee = api.inline_asm(ty, template, &constraints, asm.side_effects);
        let call = api.call(ty, callee, &values);
        for &(index, element) in &elements {
            let index = u32::try_from(index + 1).map_err(|_| std::fmt::Error)?;
            api.attribute(call, index, "elementtype", 0, Some(element), true);
        }
        let single = results.len() == 1;
        for (index, &(_, address, bytes)) in results.iter().enumerate() {
            let value = if single {
                call
            } else {
                api.extract_value(call, u32::try_from(index).map_err(|_| std::fmt::Error)?)
            };
            let store = api.store(value, self.value(address)?);
            api.alignment(store, u64::from(bytes));
        }
        Ok(())
    }
}

/// The template of a statement whose x87 clobbers are widened to all
/// eight registers, which LLVM reads as the assembly popping every x87
/// input: the template, then a pop of each input GCC's rules say it leaves
/// (`"t" (a), "u" (b) : "st(7)"` leaves both), from below the outputs.
/// `fstp %st(n)` stores the top in `%st(n)` and pops, which removes the
/// register below one output, and below two when the outputs are swapped
/// back. A statement that breaks GCC's rules keeps its template.
///
/// Two `t` (or `u`) inputs of different values are refused: GCC gives them
/// one register where it proves them equal, bcc's IR does not say whether
/// it would, and LLVM loads both, so how many registers the template
/// leaves is not known (`"t" (a), "t" (a * 1.0) : "st(7)"` leaked one a
/// call).
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
fn x87_widened_template<'a, 'm>(
    asm: &crate::ir::InlineAsm<'a>,
    args: &[Value],
    intel: bool,
    arena: &'a Bump,
) -> Result<&'a str, EmitError<'m>> {
    let plan = match asm.x87_plan(args) {
        | Some(Ok(plan)) if plan.remaining() != 0 => plan,
        | Some(Err(crate::ir::X87Fault::SharedInput(_))) => return Err(EmitError::AsmX87Scratch),
        | _ => return Ok(asm.template),
    };
    let outputs = plan.exit().len();
    let percent = if intel { "" } else { "%" };
    let mut text = ArenaString::new_in(arena);
    text.push_str(asm.template);
    for _ in 0..plan.remaining() {
        _ = write!(text, "\n\tfstp {percent}st({outputs})");
        if outputs == 2 {
            _ = write!(text, "\n\tfxch {percent}st(1)");
        }
    }
    Ok(text.into_str())
}

/// The LLVM constraint that allows exactly the general registers of
/// `mask` (never `%rsp`): one register by Clang's name, `r` for all of them,
/// `Q` for `%rax`-`%rbx` and `R` for the eight legacy registers; `None` for
/// a set LLVM has no constraint for.
fn general_constraint(mask: u16) -> Option<&'static str> {
    const SINGLE: [&str; 16] = [
        "{ax}", "{cx}", "{dx}", "{bx}", "{sp}", "{bp}", "{si}", "{di}", "{r8}", "{r9}", "{r10}",
        "{r11}", "{r12}", "{r13}", "{r14}", "{r15}",
    ];
    let mask = mask & crate::ir::AsmConstraint::ANY_GENERAL;
    match mask {
        | crate::ir::AsmConstraint::ANY_GENERAL => Some("r"),
        | 0b1111 => Some("Q"),
        | 0b1110_1111 => Some("R"),
        | _ if mask.is_power_of_two() => Some(SINGLE[mask.trailing_zeros() as usize]),
        | _ => None,
    }
}

/// The general registers by hardware encoding, as Clang names them in
/// clobbers.
const LLVM_GENERAL_NAMES: [&str; 16] = [
    "ax", "cx", "dx", "bx", "sp", "bp", "si", "di", "r8", "r9", "r10", "r11", "r12", "r13", "r14",
    "r15",
];

fn named(value: impl std::fmt::Display, arena: &Bump) -> ArenaString<'_> {
    let mut text = ArenaString::new_in(arena);
    write!(text, "{value}").expect("arena formatting succeeds");
    text
}
fn return_name(inst: Inst, arena: &Bump) -> ArenaString<'_> {
    let mut text = named(inst, arena);
    text.push_str(".ret");
    text
}
/// Whether an instruction becomes an LLVM constant rather than an
/// instruction. A thread-local global's address is computed per thread.
fn folds(module: &Module<'_>, data: &InstData) -> bool {
    match *data {
        | InstData::GlobalAddr { global } => !module.global(global).thread_local,
        | _ => matches!(
            data,
            InstData::Const { .. }
                | InstData::WideConst { .. }
                | InstData::Nullary {
                    opcode: Opcode::Poison | Opcode::Null,
                    ..
                }
                | InstData::StackAddr { .. }
                | InstData::FuncAddr { .. }
                | InstData::BlockAddr { .. }
        ),
    }
}

fn binary_opcode(value: Opcode) -> LLVMOpcode {
    match value {
        | Opcode::Iadd => LLVMOpcode::LLVMAdd,
        | Opcode::Isub => LLVMOpcode::LLVMSub,
        | Opcode::Imul => LLVMOpcode::LLVMMul,
        | Opcode::Sdiv => LLVMOpcode::LLVMSDiv,
        | Opcode::Udiv => LLVMOpcode::LLVMUDiv,
        | Opcode::Srem => LLVMOpcode::LLVMSRem,
        | Opcode::Urem => LLVMOpcode::LLVMURem,
        | Opcode::Shl => LLVMOpcode::LLVMShl,
        | Opcode::Lshr => LLVMOpcode::LLVMLShr,
        | Opcode::Ashr => LLVMOpcode::LLVMAShr,
        | Opcode::And => LLVMOpcode::LLVMAnd,
        | Opcode::Or => LLVMOpcode::LLVMOr,
        | Opcode::Xor => LLVMOpcode::LLVMXor,
        | Opcode::Fadd => LLVMOpcode::LLVMFAdd,
        | Opcode::Fsub => LLVMOpcode::LLVMFSub,
        | Opcode::Fmul => LLVMOpcode::LLVMFMul,
        | Opcode::Fdiv => LLVMOpcode::LLVMFDiv,
        | Opcode::Frem => LLVMOpcode::LLVMFRem,
        | _ => unreachable!("verified instruction category"),
    }
}

fn cast_opcode(value: Opcode) -> LLVMOpcode {
    match value {
        | Opcode::Trunc => LLVMOpcode::LLVMTrunc,
        | Opcode::Zext => LLVMOpcode::LLVMZExt,
        | Opcode::Sext => LLVMOpcode::LLVMSExt,
        | Opcode::Fptrunc => LLVMOpcode::LLVMFPTrunc,
        | Opcode::Fpext => LLVMOpcode::LLVMFPExt,
        | Opcode::Fptoui => LLVMOpcode::LLVMFPToUI,
        | Opcode::Fptosi => LLVMOpcode::LLVMFPToSI,
        | Opcode::Uitofp => LLVMOpcode::LLVMUIToFP,
        | Opcode::Sitofp => LLVMOpcode::LLVMSIToFP,
        | Opcode::Ptrtoint => LLVMOpcode::LLVMPtrToInt,
        | Opcode::Inttoptr => LLVMOpcode::LLVMIntToPtr,
        | Opcode::Bitcast => LLVMOpcode::LLVMBitCast,
        | _ => unreachable!("verified instruction category"),
    }
}

fn int_condition(value: IntCC) -> LLVMIntPredicate {
    match value {
        | IntCC::Eq => LLVMIntPredicate::LLVMIntEQ,
        | IntCC::Ne => LLVMIntPredicate::LLVMIntNE,
        | IntCC::Slt => LLVMIntPredicate::LLVMIntSLT,
        | IntCC::Sle => LLVMIntPredicate::LLVMIntSLE,
        | IntCC::Sgt => LLVMIntPredicate::LLVMIntSGT,
        | IntCC::Sge => LLVMIntPredicate::LLVMIntSGE,
        | IntCC::Ult => LLVMIntPredicate::LLVMIntULT,
        | IntCC::Ule => LLVMIntPredicate::LLVMIntULE,
        | IntCC::Ugt => LLVMIntPredicate::LLVMIntUGT,
        | IntCC::Uge => LLVMIntPredicate::LLVMIntUGE,
    }
}

/// A signaling binary128 condition LLVM 23 would compute with a quiet
/// libgcc routine (`__eqtf2`, `__netf2`, `__unordtf2`), even for
/// `constrained.fcmps`, as the two ordering conditions whose `and` or `or`
/// it is: LLVM calls `__letf2`, `__lttf2` and their siblings for those,
/// which raise the invalid exception for any NaN. `oeq` is `ole` and `oge`,
/// `ord` is `ole` or `ogt`, and so on.
const fn quad_signaling_halves(cond: FloatCC) -> Option<(FloatCC, FloatCC, LLVMOpcode)> {
    Some(match cond {
        | FloatCC::Oeq => (FloatCC::Ole, FloatCC::Oge, LLVMOpcode::LLVMAnd),
        | FloatCC::Une => (FloatCC::Ult, FloatCC::Ugt, LLVMOpcode::LLVMOr),
        | FloatCC::Ueq => (FloatCC::Ule, FloatCC::Uge, LLVMOpcode::LLVMAnd),
        | FloatCC::One => (FloatCC::Olt, FloatCC::Ogt, LLVMOpcode::LLVMOr),
        | FloatCC::Ord => (FloatCC::Ole, FloatCC::Ogt, LLVMOpcode::LLVMOr),
        | FloatCC::Uno => (FloatCC::Ule, FloatCC::Ugt, LLVMOpcode::LLVMAnd),
        | _ => return None,
    })
}

/// The predicate's name as a constrained comparison spells it.
fn float_condition_name(value: FloatCC) -> &'static str {
    match value {
        | FloatCC::Oeq => "oeq",
        | FloatCC::One => "one",
        | FloatCC::Olt => "olt",
        | FloatCC::Ole => "ole",
        | FloatCC::Ogt => "ogt",
        | FloatCC::Oge => "oge",
        | FloatCC::Ord => "ord",
        | FloatCC::Ueq => "ueq",
        | FloatCC::Une => "une",
        | FloatCC::Ult => "ult",
        | FloatCC::Ule => "ule",
        | FloatCC::Ugt => "ugt",
        | FloatCC::Uge => "uge",
        | FloatCC::Uno => "uno",
    }
}

fn float_condition(value: FloatCC) -> LLVMRealPredicate {
    match value {
        | FloatCC::Oeq => LLVMRealPredicate::LLVMRealOEQ,
        | FloatCC::One => LLVMRealPredicate::LLVMRealONE,
        | FloatCC::Olt => LLVMRealPredicate::LLVMRealOLT,
        | FloatCC::Ole => LLVMRealPredicate::LLVMRealOLE,
        | FloatCC::Ogt => LLVMRealPredicate::LLVMRealOGT,
        | FloatCC::Oge => LLVMRealPredicate::LLVMRealOGE,
        | FloatCC::Ord => LLVMRealPredicate::LLVMRealORD,
        | FloatCC::Ueq => LLVMRealPredicate::LLVMRealUEQ,
        | FloatCC::Une => LLVMRealPredicate::LLVMRealUNE,
        | FloatCC::Ult => LLVMRealPredicate::LLVMRealULT,
        | FloatCC::Ule => LLVMRealPredicate::LLVMRealULE,
        | FloatCC::Ugt => LLVMRealPredicate::LLVMRealUGT,
        | FloatCC::Uge => LLVMRealPredicate::LLVMRealUGE,
        | FloatCC::Uno => LLVMRealPredicate::LLVMRealUNO,
    }
}

/// The edges into each block from blocks reachable from the entry block,
/// grouped by target in the order the terminators list them.
struct IncomingEdges<'s> {
    reachable: ArenaVec<'s, bool>,
    /// Every edge leaving a reachable block, in layout and terminator order.
    edges:     ArenaVec<'s, Edge>,
    /// Indices into `edges`, grouped by target block.
    order:     ArenaVec<'s, u32>,
    /// Where each block's group starts in `order`; one more entry than there
    /// are blocks.
    starts:    ArenaVec<'s, u32>,
}

/// One edge: the block whose terminator branches, and the branch.
#[derive(Clone, Copy)]
struct Edge {
    pred:   Block,
    target: Block,
    call:   BlockCall,
}

impl<'s> IncomingEdges<'s> {
    /// Marks the reachable blocks with an explicit stack, then groups their
    /// outgoing edges by target with a counting sort, which keeps each
    /// group in layout and terminator order.
    fn compute(body: &Body<'_>, scratch: &'s Bump) -> Self {
        let count = body.block_count();
        let mut reachable = ArenaVec::with_capacity_in(count, scratch);
        reachable.resize(count, false);
        let mut stack = ArenaVec::new_in(scratch);
        if let Some(entry) = body.entry_block() {
            reachable[entry.index()] = true;
            stack.push(entry);
        }
        while let Some(block) = stack.pop() {
            let Some(terminator) = body.terminator(block) else {
                continue;
            };
            body.visit_destinations(terminator, |call| {
                let target = body.block_call(call).0;
                if !reachable[target.index()] {
                    reachable[target.index()] = true;
                    stack.push(target);
                }
            });
        }
        let mut edges = ArenaVec::new_in(scratch);
        for block in body.blocks() {
            if let Some(terminator) = body.terminator(block)
                && reachable[block.index()]
            {
                body.visit_destinations(terminator, |call| {
                    edges.push(Edge {
                        pred: block,
                        target: body.block_call(call).0,
                        call,
                    });
                });
            }
        }
        let mut starts = ArenaVec::with_capacity_in(count + 1, scratch);
        starts.resize(count + 1, 0_u32);
        for edge in &edges {
            starts[edge.target.index() + 1] += 1;
        }
        for index in 0..count {
            starts[index + 1] += starts[index];
        }
        let mut next = ArenaVec::with_capacity_in(count, scratch);
        next.extend_from_slice(&starts[..count]);
        let mut order = ArenaVec::with_capacity_in(edges.len(), scratch);
        order.resize(edges.len(), 0_u32);
        for (index, edge) in edges.iter().enumerate() {
            let slot = &mut next[edge.target.index()];
            order[*slot as usize] = u32::try_from(index).expect("too many edges");
            *slot += 1;
        }
        Self {
            reachable,
            edges,
            order,
            starts,
        }
    }

    /// The edges into `block`.
    fn incoming(&self, block: Block) -> impl Iterator<Item = Edge> + '_ {
        let start = self.starts[block.index()] as usize;
        let end = self.starts[block.index() + 1] as usize;
        self.order[start..end]
            .iter()
            .map(|&index| self.edges[index as usize])
    }
}

/// The instruction `mnemonic` on the loaded `operands`, as assembly
/// with side effects that touch only memory nothing else names, as a
/// constrained intrinsic's do: its VEX form where the function has AVX
/// or the operand is 32 bytes. `sqrtss` and `sqrtsd` work in the
/// operand's own register, whose other lanes they keep.
pub(super) fn instruction_asm<'id>(
    api: &Session<'id>,
    arena: &Bump,
    intrinsic: Intrinsic,
    mnemonic: &str,
    avx: bool,
    operands: &[Val<'id>],
) -> Val<'id> {
    let signature = intrinsic.signature();
    let wide = signature
        .operands
        .iter()
        .any(|operand| operand.vector_bytes().is_some_and(|bytes| bytes > 16));
    let v = if avx || wide { "v" } else { "" };
    let merges = matches!(intrinsic, Intrinsic::SqrtSsStrict | Intrinsic::SqrtSdStrict);
    let (template, constraints) = match (merges, api.intel_syntax()) {
        | (true, _) if v.is_empty() => (format_in!(arena, "{mnemonic} $0, $0"), "=x,0"),
        | (true, _) => (format_in!(arena, "v{mnemonic} $0, $0, $0"), "=x,0"),
        | (false, false) => (
            format_in!(arena, "{v}{mnemonic} $1, $0"),
            result_constraint(signature.result),
        ),
        | (false, true) => (
            format_in!(arena, "{v}{mnemonic} $0, $1"),
            result_constraint(signature.result),
        ),
    };
    let vector = |lane: Type, count: u8| api.vector(api.ty(lane), u32::from(count));
    let result = match signature.result {
        | Some(IntrinsicOperand::Vector(lane, count)) => vector(lane, count),
        | Some(IntrinsicOperand::Scalar(ty)) => api.ty(ty),
        | None => api.void(),
    };
    let mut parameters = ArenaVec::with_capacity_in(signature.operands.len(), arena);
    parameters.extend(signature.operands.iter().map(|&operand| match operand {
        | IntrinsicOperand::Vector(lane, count) => vector(lane, count),
        | IntrinsicOperand::Scalar(ty) => api.ty(ty),
    }));
    let ty = api.signature(result, &parameters, false);
    let asm = api.inline_asm(ty, template, constraints, true);
    let call = api.call(ty, asm, operands);
    // `memory(inaccessiblemem: readwrite)`: read-write (3) for the
    // inaccessible location, LLVM's second, and no other effect.
    let effects = [
        api.indexed_attribute(u32::MAX, "nounwind", 0, None),
        api.indexed_attribute(u32::MAX, "memory", 3 << 2, None),
    ];
    api.add_attributes(call, &effects, true);
    call
}

/// `vcvtps2ph` with its rounding immediate, as assembly with side effects
/// on inaccessible memory, for a function where the floating environment is
/// observable: LLVM's `llvm.x86.vcvtps2ph` is `memory(none)`, so it would
/// delete a conversion whose result goes unused, with its exceptions, and
/// merge two of the same operand across a change of MXCSR's mode, which an
/// immediate with bit 2 set reads. Intel SDM Vol. 2C, "VCVTPS2PH".
fn narrowing_asm<'id>(
    api: &Session<'id>,
    arena: &Bump,
    intrinsic: Intrinsic,
    immediate: u8,
    operand: Val<'id>,
) -> Val<'id> {
    let count = if intrinsic == Intrinsic::Vcvtps2ph {
        4
    } else {
        8
    };
    let template = if api.intel_syntax() {
        format_in!(arena, "vcvtps2ph $0, $1, {immediate}")
    } else {
        // `$$` is a literal `$` in LLVM's assembly template.
        format_in!(arena, "vcvtps2ph $${immediate}, $1, $0")
    };
    let result = api.vector(api.ty(Type::I16), 8);
    let ty = api.signature(result, &[api.vector(api.ty(Type::F32), count)], false);
    let asm = api.inline_asm(ty, template, "=x,x", true);
    let call = api.call(ty, asm, &[operand]);
    let effects = [
        api.indexed_attribute(u32::MAX, "nounwind", 0, None),
        api.indexed_attribute(u32::MAX, "memory", 3 << 2, None),
    ];
    api.add_attributes(call, &effects, true);
    call
}

/// The constraints of an instruction emitted as assembly on its operand in
/// an XMM or YMM register: its result in one too, or in a general register
/// for a conversion to an integer.
const fn result_constraint(result: Option<IntrinsicOperand>) -> &'static str {
    match result {
        | Some(IntrinsicOperand::Scalar(_)) => "=r,x",
        | _ => "=x,x",
    }
}
