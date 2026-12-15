//! Sibling calls: a call the IR marks `tail` or `musttail`, which a
//! `return` of its result follows, becomes the epilogue and a jump to the
//! callee ([`MInst::TailCall`]), so that the callee returns straight to this
//! function's caller and the stack does not grow.
//!
//! The callee finds its arguments where a call from this function's caller
//! would have put them: in registers, and on the stack from the place this
//! function's own stack arguments start (psABI §3.2.3, "Parameter Passing":
//! the stack arguments begin at `8(%rsp)` on entry, in 8-byte-aligned slots
//! from a 16-byte-aligned address; Microsoft Learn, "x64 calling
//! convention": after the 32-byte home area). So a sibling call is made only
//! when the callee's stack arguments fit in this function's own incoming
//! argument area, whose size its caller allocated: no slot above 16 bytes of
//! alignment, which that area does not promise. The arguments are computed
//! into registers before any is stored there, and a `byval` copy, which may
//! read an incoming argument, is staged in the frame first
//! ([`Selector::chained_call_sequence`]).
//!
//! The epilogue restores the callee-saved registers and releases the frame,
//! dynamic allocations included, before the jump; a guarded frame checks its
//! stack protector's guard first, as before a `ret`. The jump goes through
//! the PLT or the import stub as the call would. An indirect callee's
//! address is in `%r11` on System V and `%rax` on Win64, neither of which
//! the epilogue restores nor an argument uses.
//!
//! What stays an ordinary call (`tail`), or is refused by name (`musttail`,
//! which must never become an ordinary call):
//!
//! - an interrupt handler, a naked function, or one that preserves every
//!   register, whose exits are not the ordinary epilogue;
//! - a callee that may return twice;
//! - more stack arguments than this function received, or one aligned above 16
//!   bytes;
//! - an argument that is the address of this function's own stack object (other
//!   than a `byval` source, which is copied, and the return area it hands on),
//!   which the callee could not use once the frame is gone: a Win64 `long
//!   double`, `__float128` or `__int128` passed by reference among them;
//! - a structure result that does not come back as this function's own (another
//!   return area or `sret` pointer), an `f80` result on the x87 stack that this
//!   function does not return, or a result of another narrow-integer extension;
//! - an indirect call with a static chain, whose two registers the spill code
//!   could not both keep, and a guarded frame whose sibling call leaves none of
//!   `%r11`, `%r10` and `%rax` free for the guard's check.

use super::{
    Selector,
    calls::ResultArea,
};
use crate::{
    backend::native::{
        conv::ConvKind,
        support::Construct,
    },
    ir::{
        EntryConvention,
        Inst,
        InstData,
        Opcode,
        ParamAbi,
        Signature,
        TailCall,
        Type,
        Value,
        ValueDef,
    },
};

/// Why the native back end makes a marked call an ordinary one, or refuses
/// a `musttail` call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SiblingRefusal {
    /// The function is an interrupt handler, naked, or preserves every
    /// register.
    Entry,
    /// The callee may return twice.
    ReturnsTwice,
    /// The callee takes more stack arguments than the function received.
    StackArguments,
    /// A stack argument is aligned above 16 bytes.
    Alignment,
    /// An argument addresses the function's own frame.
    FrameAddress,
    /// The function runs `va_start`: a `va_list` may address the variable
    /// arguments it received, which the callee's frame takes over.
    VariableArguments,
    /// The result does not come back as the function's own.
    Result,
    /// An indirect call with a static chain, or a guard with no register
    /// left for its check.
    Registers,
    /// The call may unwind into a landing pad of the calling function,
    /// whose cleanups run after it.
    Guarded,
}

impl SiblingRefusal {
    pub(crate) const fn description(self) -> &'static str {
        match self {
            | Self::Entry =>
                "the calling function is an interrupt handler, naked, or preserves every register",
            | Self::ReturnsTwice => "the callee may return twice",
            | Self::StackArguments =>
                "the callee takes more stack arguments than the calling function received",
            | Self::Alignment => "a stack argument is aligned above 16 bytes",
            | Self::FrameAddress =>
                "an argument addresses the calling function's frame, which the call releases",
            | Self::VariableArguments =>
                "the calling function's variable arguments, which a va_list may address, go with \
                 its frame",
            | Self::Result => "the result does not come back as the calling function's own",
            | Self::Registers =>
                "the call needs more of %r10, %r11 and %rax than a sibling call leaves",
            | Self::Guarded => "the call may unwind into a cleanup of the calling function",
        }
    }
}

impl Selector<'_, '_, '_> {
    /// Makes the marked call `inst` a sibling call where the convention
    /// allows it and returns whether it did; the `return` after it then
    /// emits nothing. A `musttail` call it cannot make is refused.
    pub(super) fn sibling_call(&mut self, inst: Inst, data: InstData) -> Result<bool, Construct> {
        let Some(refusal) = self.sibling_refusal(inst, data) else {
            self.emit_sibling_call(data)?;
            self.sibling = true;
            return Ok(true);
        };
        if data.tail_call() == TailCall::MustTail {
            return Err(Construct::MustTail(refusal));
        }
        Ok(false)
    }

    /// The arguments in their places, then the jump.
    fn emit_sibling_call(&mut self, data: InstData) -> Result<(), Construct> {
        let body = self.body;
        let (callee, signature, args) = match data {
            | InstData::Call { func, args, .. } => (
                crate::backend::native::mir::Callee::Symbol(
                    crate::backend::native::mir::SymbolRef::Ir(crate::ir::Symbol::Function(func)),
                ),
                self.module.function_signature(func),
                body.value_list(args),
            ),
            | InstData::CallIndirect { sig, args, .. } => {
                let values = body.value_list(args);
                let (&callee, args) = values.split_first().expect("an indirect call has a callee");
                (
                    crate::backend::native::mir::Callee::Reg(self.reg(callee)),
                    self.module.signature(sig),
                    args,
                )
            },
            | _ => return Err(Construct::Opcode(data.opcode())),
        };
        let arguments = self.call_arguments(signature, args)?;
        self.chained_call_sequence(
            callee,
            &arguments.passed,
            signature.variadic,
            arguments.chain,
            true,
        );
        Ok(())
    }

    /// Why the marked call `inst` cannot be a sibling call (see the module
    /// documentation), or `None` when it can.
    fn sibling_refusal(&self, inst: Inst, data: InstData) -> Option<SiblingRefusal> {
        if self.function.entry != EntryConvention::C {
            return Some(SiblingRefusal::Entry);
        }
        if self.va_start != super::calls::VaStart::None {
            return Some(SiblingRefusal::VariableArguments);
        }
        let body = self.body;
        let (signature, args, indirect) = match data {
            | InstData::Call { func, args, .. } => {
                if self.module.returns_twice(func) {
                    return Some(SiblingRefusal::ReturnsTwice);
                }
                (
                    self.module.function_signature(func),
                    body.value_list(args),
                    false,
                )
            },
            | InstData::CallIndirect { sig, args, .. } => {
                if self.indirect_returns_twice {
                    return Some(SiblingRefusal::ReturnsTwice);
                }
                (
                    self.module.signature(sig),
                    &body.value_list(args)[1..],
                    true,
                )
            },
            | _ => return Some(SiblingRefusal::Entry),
        };
        let win64 = self.conv.kind == ConvKind::Win64;
        // The result: what the `return` after the call gives back.
        let returned = self.returned_after(inst);
        if let Some(refusal) = self.result_refusal(signature, args, returned, win64) {
            return Some(refusal);
        }
        // The arguments: no address of this frame but a `byval` source.
        for (index, &arg) in args.iter().enumerate() {
            let fixed = index < signature.params.len();
            let abi = signature.param_abi(index).filter(|_| fixed);
            if matches!(
                abi,
                Some(ParamAbi::ByVal(_) | ParamAbi::Registers(_) | ParamAbi::Sret(_))
            ) {
                continue;
            }
            if win64 && matches!(body.value_type(arg), Type::F80 | Type::F128 | Type::I128) {
                return Some(SiblingRefusal::FrameAddress);
            }
            if self.addresses_frame(arg) {
                return Some(SiblingRefusal::FrameAddress);
            }
        }
        // The stack arguments, in this function's own incoming area.
        let (bytes, align) = self.stack_area(signature, args);
        if align > 16 {
            return Some(SiblingRefusal::Alignment);
        }
        if bytes > self.incoming_bytes {
            return Some(SiblingRefusal::StackArguments);
        }
        // The registers the jump needs past the epilogue.
        let chain = signature.chain_param().is_some();
        if indirect && chain {
            return Some(SiblingRefusal::Registers);
        }
        let al = signature.variadic && !win64;
        let indirect_register = indirect && !win64;
        if self.func.stack_protector && indirect_register && chain && al {
            return Some(SiblingRefusal::Registers);
        }
        None
    }

    /// The value the `return` right after the call `inst` gives back, if
    /// any.
    fn returned_after(&self, inst: Inst) -> Option<Value> {
        let insts = self.body.block_insts(self.ir_block);
        let position = insts.iter().position(|&candidate| candidate == inst)?;
        match *self.body.inst(*insts.get(position + 1)?) {
            | InstData::Return { value } => value,
            | _ => None,
        }
    }

    /// Why the call's result cannot come back as this function's own.
    fn result_refusal(
        &self,
        signature: Signature<'_>,
        args: &[Value],
        returned: Option<Value>,
        win64: bool,
    ) -> Option<SiblingRefusal> {
        let own_area = self
            .body
            .entry_block()
            .and_then(|entry| self.body.block_params(entry).first().copied());
        match signature.param_abi(0) {
            | Some(ParamAbi::Registers(registers)) =>
                if !matches!(self.result, ResultArea::Registers { registers: mine, .. }
                    if mine == registers)
                    || args.first().copied() != own_area
                {
                    return Some(SiblingRefusal::Result);
                },
            | Some(ParamAbi::Sret(_)) =>
                if !matches!(self.result, ResultArea::Sret(_)) || args.first().copied() != own_area
                {
                    return Some(SiblingRefusal::Result);
                },
            | _ => {},
        }
        match signature.result {
            // A Win64 wide result comes back through a hidden area of this
            // frame.
            | Some(Type::F80 | Type::F128) if win64 => Some(SiblingRefusal::Result),
            // The x87 stack must be empty again where nothing is returned.
            | Some(Type::F80) if returned.is_none() => Some(SiblingRefusal::Result),
            | Some(_)
                if returned.is_some()
                    && signature.result_extension != self.signature.result_extension =>
                Some(SiblingRefusal::Result),
            | _ => None,
        }
    }

    /// Whether `value` may address this function's frame: a stack slot's
    /// or a dynamic allocation's address, a structure the function received
    /// by value (in its incoming argument area, which the callee's stack
    /// arguments overwrite) or in a YMM register (copied into the frame), or
    /// a pointer computed from one.
    fn addresses_frame(&self, mut value: Value) -> bool {
        let body = self.body;
        for _ in 0..64 {
            let inst = match body.value_def(value) {
                | ValueDef::Result(inst) => inst,
                | ValueDef::Param(block, index) => {
                    let entry = body.entry_block() == Some(block);
                    return entry
                        && matches!(
                            self.signature.param_abi(index as usize),
                            Some(ParamAbi::ByVal(_) | ParamAbi::VectorRegister(_))
                        );
                },
            };
            match *body.inst(inst) {
                | InstData::StackAddr { .. }
                | InstData::DynAlloca { .. }
                | InstData::Nullary {
                    opcode: Opcode::StackSave | Opcode::FrameAddress | Opcode::ApplyArgs,
                    ..
                } => return true,
                | InstData::Binary {
                    opcode: Opcode::PtrAdd | Opcode::Subobject | Opcode::Allocated,
                    args: [base, _],
                    ..
                } => value = base,
                | InstData::Select {
                    args: [_, a, b], ..
                } => return self.addresses_frame(a) || self.addresses_frame(b),
                | _ => return false,
            }
        }
        true
    }

    /// The bytes of stack arguments a call with `signature` and `args`
    /// passes, and the largest alignment among them, as
    /// [`Selector::chained_call_sequence`] places them.
    fn stack_area(&self, signature: Signature<'_>, args: &[Value]) -> (u32, u32) {
        let mut assigner = self.conv.assigner();
        let mut align = 8;
        let win64 = self.conv.kind == ConvKind::Win64;
        for (index, &arg) in args.iter().enumerate() {
            let fixed = index < signature.params.len();
            if signature.chain_param() == Some(index) {
                continue;
            }
            match signature.param_abi(index).filter(|_| fixed) {
                | Some(ParamAbi::Registers(_)) => {},
                | Some(ParamAbi::ByVal(layout)) => {
                    let bytes = u32::try_from(layout.size).unwrap_or(u32::MAX);
                    let alignment = u32::try_from(layout.align.bytes()).unwrap_or(1 << 31);
                    align = align.max(alignment);
                    _ = assigner.memory(bytes, alignment);
                },
                | Some(ParamAbi::VectorRegister(_)) => _ = assigner.vector(),
                | _ => match (win64, self.body.value_type(arg)) {
                    | (false, Type::I128) => _ = assigner.pair(),
                    | (false, Type::F80) => _ = assigner.memory(16, 16),
                    | (false, Type::F128) => _ = assigner.vector(),
                    | (_, ty) => _ = assigner.scalar(super::class_of(ty)),
                },
            }
        }
        (assigner.stack_bytes(), align)
    }
}
