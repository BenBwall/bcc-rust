//! GCC's untyped calls: `apply_args`, `apply` and `apply_return`
//! (`__builtin_apply_args`, `__builtin_apply`, `__builtin_return`).
//!
//! The interpreter has no registers, so it fills and reads the blocks of
//! `abi::apply` as the System V x86-64 convention places the values of a
//! post-ABI signature. `apply_args` makes the frame's argument block once:
//! each parameter and variadic argument goes to its register's word, or
//! into an object standing for the stack arguments, whose address is the
//! block's first word. A frame `apply` pushed has the block it was entered
//! with instead, copied at the call. `apply` reads each parameter of the
//! callee's own signature from the block the same way and pushes its frame; a
//! variadic callee's `va_list` areas are the block's register words and the
//! rest of the stack object. When that frame returns, its result goes to the
//! words of a fresh result block, which `apply_return` reads back by the
//! returning function's signature.
//!
//! What a machine would read and the interpreter cannot: a register that
//! carried no argument is zero, not what the caller left there, and the
//! stack object holds exactly the stack arguments, so a callee that takes
//! more than the block's function received stops as an out-of-bounds read.
//! `apply`'s byte count is not used: the callee's signature says what it
//! reads. A callee the host provides, a nested function and a pre-ABI
//! module are refused.
//!
//! GNU extension: GCC manual, "Constructing Calls".
//! <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>

use super::{
    Machine,
    outcome::Termination,
    trap::{
        Fault,
        UbKind,
        Unsupported,
    },
    value::{
        Pointer,
        RuntimeValue,
    },
    varargs::VaBacking,
};
use crate::{
    abi::{
        apply::{
            self,
            Assigner,
            Place,
            ResultKind,
        },
        sysv::va_list,
    },
    ir::{
        Align,
        Block,
        Entity,
        Extension,
        FuncId,
        ParamAbi,
        Profile,
        Signature,
        Type,
        Value,
    },
    target::Target,
};

const WORD: Align = Align::BYTE;

fn block_align() -> Align {
    Align::from_bytes(u64::from(apply::BLOCK_ALIGN)).expect("16 is a power of two")
}

fn at(base: Pointer, bytes: u64) -> RuntimeValue {
    RuntimeValue::Ptr(Pointer {
        address:    base.address + bytes,
        provenance: base.provenance,
    })
}

impl<'ir> Machine<'_, 'ir, '_> {
    /// `apply_args`: the executing frame's argument block, made on the
    /// first use.
    pub(super) fn apply_args(&mut self) -> Result<RuntimeValue, Fault> {
        if let Some(block) = self.frame().apply_args {
            return Ok(RuntimeValue::Ptr(block));
        }
        self.apply_convention()?;
        let frame = *self.frame();
        let signature = self.module.function_signature(frame.func);
        // The stack arguments' size, then the values.
        let mut stack_bytes = 0;
        let mut blocks = None;
        for fill in [false, true] {
            if fill {
                let block = self.frame_object(u64::from(apply::ARGS_SIZE), block_align())?;
                let stack = self.frame_object(stack_bytes, block_align())?;
                self.memory.store(
                    Type::Ptr,
                    RuntimeValue::Ptr(stack),
                    at(block, u64::from(apply::ARG_POINTER)),
                    WORD,
                )?;
                blocks = Some((block, stack));
            }
            let mut assigner = Assigner::default();
            let params = self.body(frame.func).block_params(Block::new(0));
            for (index, &param) in params.iter().enumerate() {
                let place = assigner.param(signature, index);
                if let Some((block, stack)) = blocks {
                    let value = self.values[frame.values + param.index()];
                    let ty = signature.params[index];
                    // A narrow integer arrives extended to 32 bits.
                    let (ty, value) = match (signature.param_extension(index), value) {
                        | (Some(Extension::Sign), RuntimeValue::Int(bits)) => {
                            let shift = 128 - 8 * ty.bytes();
                            #[expect(
                                clippy::cast_possible_wrap,
                                clippy::cast_sign_loss,
                                reason = "The shifts sign-extend the narrow integer's bits."
                            )]
                            let extended = ((bits << shift) as i128 >> shift) as u128;
                            (Type::I32, RuntimeValue::int(Type::I32, extended))
                        },
                        | (Some(Extension::Zero), RuntimeValue::Int(bits)) =>
                            (Type::I32, RuntimeValue::int(Type::I32, bits)),
                        | _ => (ty, value),
                    };
                    self.place_argument(block, stack, place, ty, value)?;
                }
            }
            for index in frame.varargs..frame.varargs + frame.varargs_len {
                let (ty, value, abi) = self.varargs[index];
                let place = match abi {
                    | Some(ParamAbi::ByVal(layout)) => assigner.aggregate(layout),
                    | _ => assigner.scalar(ty),
                };
                if let Some((block, stack)) = blocks {
                    self.place_argument(block, stack, place, ty, value)?;
                }
            }
            stack_bytes = assigner.stack_bytes();
        }
        let (block, _) = blocks.expect("the second pass made the blocks");
        self.frames
            .last_mut()
            .expect("a frame is executing")
            .apply_args = Some(block);
        Ok(RuntimeValue::Ptr(block))
    }

    /// Stores one incoming argument where the convention passed it.
    fn place_argument(
        &mut self,
        block: Pointer,
        stack: Pointer,
        place: Place,
        ty: Type,
        value: RuntimeValue,
    ) -> Result<(), Fault> {
        match place {
            | Place::Block(word) => self
                .memory
                .store(ty, value, at(block, u64::from(word)), WORD),
            | Place::Pair(low, high) => {
                let halves = match value {
                    | RuntimeValue::Int(bits) => [
                        RuntimeValue::int(Type::I64, bits),
                        RuntimeValue::int(Type::I64, bits >> 64),
                    ],
                    | _ => [RuntimeValue::Poison; 2],
                };
                for (word, half) in [low, high].into_iter().zip(halves) {
                    self.memory
                        .store(Type::I64, half, at(block, u64::from(word)), WORD)?;
                }
                Ok(())
            },
            | Place::Stack(offset) => self.memory.store(ty, value, at(stack, offset), WORD),
            | Place::Memory(offset, size) => self.memory.copy(
                at(stack, offset),
                value,
                RuntimeValue::Int(u128::from(size)),
                WORD,
                false,
            ),
            | Place::Absent => Ok(()),
        }
    }

    /// `apply callee, block, size`: pushes the callee's frame with the
    /// arguments its signature reads from `block`, and gives the result
    /// block its return fills.
    pub(super) fn apply(
        &mut self,
        callee: RuntimeValue,
        block: RuntimeValue,
        result: Option<Value>,
    ) -> Result<(), Fault> {
        self.apply_convention()?;
        let (func, chain) = self.callee(callee)?;
        if chain.is_some() || self.module.function(func).body.is_none() {
            return Err(Fault::Unsupported(Unsupported::ApplyCallee));
        }
        let RuntimeValue::Ptr(block) = block else {
            return Err(UbKind::PoisonAddress.into());
        };
        let signature = self.module.function_signature(func);
        let stack = self
            .memory
            .load(Type::Ptr, at(block, u64::from(apply::ARG_POINTER)), WORD)?;
        let RuntimeValue::Ptr(stack) = stack else {
            return Err(UbKind::PoisonAddress.into());
        };
        let result_block = self.frame_object(u64::from(apply::RESULT_SIZE), block_align())?;
        self.arguments.clear();
        self.argument_types.clear();
        self.argument_abis.clear();
        let mut assigner = Assigner::default();
        for (index, &ty) in signature.params.iter().enumerate() {
            let value = match assigner.param(signature, index) {
                | Place::Block(word) => self.memory.load(ty, at(block, u64::from(word)), WORD)?,
                | Place::Pair(low, high) => {
                    let low = self
                        .memory
                        .load(Type::I64, at(block, u64::from(low)), WORD)?;
                    let high = self
                        .memory
                        .load(Type::I64, at(block, u64::from(high)), WORD)?;
                    match (low, high) {
                        | (RuntimeValue::Int(low), RuntimeValue::Int(high)) =>
                            RuntimeValue::Int(low | (high << 64)),
                        | _ => RuntimeValue::Poison,
                    }
                },
                | Place::Stack(offset) => self.memory.load(ty, at(stack, offset), WORD)?,
                | Place::Memory(offset, _) => at(stack, offset),
                | Place::Absent => match signature.param_abi(index) {
                    // The area the callee's registers come back to, from
                    // which its return fills the result block.
                    | Some(ParamAbi::Registers(registers)) => RuntimeValue::Ptr(
                        self.frame_object(registers.area_bytes(), registers.align)?,
                    ),
                    | _ => return Err(Fault::Unsupported(Unsupported::ApplyCallee)),
                },
            };
            self.arguments.push(value);
            self.argument_types.push(ty);
            self.argument_abis.push(signature.param_abi(index));
        }
        // A variadic callee reads the registers and the stack as they are.
        let backing = if signature.variadic {
            let save = self.frame_object(va_list::SAVE_AREA_SIZE, block_align())?;
            for (index, word) in apply::ARGS_GP.into_iter().enumerate() {
                self.memory.copy(
                    at(save, 8 * index as u64),
                    at(block, u64::from(word)),
                    RuntimeValue::Int(8),
                    WORD,
                    false,
                )?;
            }
            self.memory.copy(
                at(save, va_list::GP_AREA_SIZE),
                at(block, u64::from(apply::ARGS_SSE)),
                RuntimeValue::Int(u128::from(va_list::SAVE_AREA_SIZE - va_list::GP_AREA_SIZE)),
                WORD,
                false,
            )?;
            Some(VaBacking::SystemV {
                save,
                overflow: Pointer {
                    address:    stack.address + assigner.stack_bytes(),
                    provenance: stack.provenance,
                },
            })
        } else {
            None
        };
        if let Some(result) = result {
            self.set(result, RuntimeValue::Ptr(result_block));
        }
        self.push_frame(func, None, None)?;
        // The callee was entered with the registers the block holds and the
        // stack arguments it points at, whatever its signature names: its
        // own `apply_args` gives a copy of them, made here in its frame, so
        // that a forwarder may forward to a forwarder any number of times.
        let entered = self.frame_object(u64::from(apply::ARGS_SIZE), block_align())?;
        self.memory.copy(
            RuntimeValue::Ptr(entered),
            RuntimeValue::Ptr(block),
            RuntimeValue::Int(u128::from(apply::ARGS_SIZE)),
            WORD,
            false,
        )?;
        let frame = self.frames.last_mut().expect("the callee's frame");
        frame.va_backing = backing;
        frame.apply_args = Some(entered);
        frame.apply_result = Some(result_block);
        Ok(())
    }

    /// Stores what a frame `apply` pushed returned into its result block:
    /// `value`, the registers of its return `area`, or the `sret` pointer
    /// it was passed, which a machine returns in `%rax`.
    pub(super) fn store_apply_result(
        &mut self,
        block: Pointer,
        func: FuncId,
        value: Option<RuntimeValue>,
        area: Option<RuntimeValue>,
        first_argument: Option<RuntimeValue>,
    ) -> Result<(), Fault> {
        let signature = self.module.function_signature(func);
        let (parts, kind) = apply::result_parts(signature);
        for part in parts.into_iter().flatten() {
            let word = at(block, u64::from(part.word));
            match kind {
                | ResultKind::None => {},
                | ResultKind::Memory =>
                    if let Some(pointer) = first_argument {
                        self.memory.store(Type::Ptr, pointer, word, WORD)?;
                    },
                | ResultKind::Scalar(Type::I128) => {
                    let half = match value {
                        | Some(RuntimeValue::Int(bits)) =>
                            RuntimeValue::int(Type::I64, bits >> (8 * part.from)),
                        | _ => RuntimeValue::Poison,
                    };
                    self.memory.store(Type::I64, half, word, WORD)?;
                },
                | ResultKind::Scalar(ty) =>
                    if let Some(value) = value {
                        self.memory.store(ty, value, word, WORD)?;
                    },
                | ResultKind::Area =>
                    if let Some(area) = area {
                        let from = self.memory.ptr_add(
                            area,
                            RuntimeValue::Int(u128::from(part.from)),
                            false,
                        );
                        self.memory.copy(
                            word,
                            from,
                            RuntimeValue::Int(u128::from(part.ty.bytes())),
                            WORD,
                            false,
                        )?;
                    },
            }
        }
        Ok(())
    }

    /// `apply_return block`: returns from the executing frame with the
    /// registers `block` holds that its signature's result uses.
    pub(super) fn apply_return(
        &mut self,
        block: RuntimeValue,
    ) -> Result<Option<Termination>, Fault> {
        self.apply_convention()?;
        let RuntimeValue::Ptr(block) = block else {
            return Err(UbKind::PoisonAddress.into());
        };
        let frame = *self.frame();
        let signature: Signature<'ir> = self.module.function_signature(frame.func);
        let (parts, kind) = apply::result_parts(signature);
        let mut value = None;
        for part in parts.into_iter().flatten() {
            let word = at(block, u64::from(part.word));
            match kind {
                | ResultKind::None | ResultKind::Memory => {},
                | ResultKind::Scalar(Type::I128) => {
                    let half = self.memory.load(Type::I64, word, WORD)?;
                    value = Some(match (value, half) {
                        | (None, half) => half,
                        | (Some(RuntimeValue::Int(low)), RuntimeValue::Int(high)) =>
                            RuntimeValue::Int(low | (high << 64)),
                        | _ => RuntimeValue::Poison,
                    });
                },
                | ResultKind::Scalar(ty) => value = Some(self.memory.load(ty, word, WORD)?),
                | ResultKind::Area =>
                    if let Some((_, area)) = frame.register_result {
                        self.memory.copy(
                            at(area, part.from),
                            word,
                            RuntimeValue::Int(u128::from(part.ty.bytes())),
                            WORD,
                            false,
                        )?;
                    },
            }
        }
        self.return_from(value)
    }

    /// The blocks hold System V x86-64 registers, and only a post-ABI
    /// signature says which a value travels in.
    fn apply_convention(&self) -> Result<(), Fault> {
        let system_v = matches!(
            Target::parse(self.module.triple()),
            Some(Target::LinuxGnu | Target::LinuxMusl)
        );
        if system_v && self.module.profile() == Profile::PostAbi {
            Ok(())
        } else {
            Err(Fault::Unsupported(Unsupported::ApplyConvention))
        }
    }
}
