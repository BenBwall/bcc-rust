//! The base unwinder of the Itanium ABI, as libgcc implements it, over the
//! interpreter's frames: `_Unwind_ForcedUnwind`, `_Unwind_RaiseException`,
//! `_Unwind_Resume` (the IR's `resume`), `_Unwind_DeleteException` and the
//! context queries `_Unwind_GetCFA`, `_Unwind_GetIP` and `_Unwind_GetIPInfo`.
//!
//! Every interpreted frame is C code, whose personality routine
//! (`__gcc_personality_v0`) has no handler to find: a frame stopped at a call
//! that a `try` guards runs its landing block, and any other frame has
//! nothing to do. So `_Unwind_RaiseException`'s search phase never finds a
//! handler and returns `_URC_END_OF_STACK` without running a cleanup, as
//! libgcc does when only C frames are on the stack, and forced unwinding is
//! the one way to run landing blocks.
//!
//! Forced unwinding (libgcc's `_Unwind_ForcedUnwind_Phase2`) visits the
//! frames from the caller of `_Unwind_ForcedUnwind` outward. For each it
//! calls the program's stop function with `_UA_FORCE_UNWIND |
//! _UA_CLEANUP_PHASE`, then, if the frame is at a guarded call, frees the
//! frames above it and continues it at its landing block, whose
//! `landing_pad` gives the exception object. The landing block's `resume`
//! starts the same walk again at its own frame, so the stop function sees
//! that frame twice, as libgcc's `_Unwind_Resume` makes it. After the frame
//! the program's entry function runs in, the stop function is called once
//! more with `_UA_END_OF_STACK` as well, standing for the C library's startup
//! frames, which the interpreter does not have: a program that unwinds past
//! `main` sees fewer frames than on the machine. A stop function that
//! returns anything but `_URC_NO_REASON` makes `_Unwind_ForcedUnwind` return
//! `_URC_FATAL_PHASE2_ERROR`, and so does one that returns at the end of the
//! stack (`_URC_END_OF_STACK`); in a `resume` either ends the program as
//! libgcc's failed assertion does, with `abort`. A stop function may also
//! leave by `longjmp` or end the program, as glibc's thread cancellation
//! does.
//!
//! A frame a C library function entered (an exit handler, a signal handler,
//! a `qsort` comparison) is the end of what the walk can cross: the library's
//! own frames are not modelled, so unwinding past one is refused.
//!
//! Itanium C++ ABI, "Exception Handling", level I ("Base ABI"): §1.2
//! (`_Unwind_RaiseException`, `_Unwind_ForcedUnwind`, `_Unwind_Resume`,
//! `_Unwind_DeleteException`), §1.4 (the stop function), §1.6 (the
//! personality routine's actions); LSB Core, "Interfaces for libgcc_s".

use super::{
    Machine,
    callbacks::Callback,
    host::Host,
    machine::HostCaller,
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
};
use crate::ir::{
    Align,
    Entity,
    InstData,
    Type,
};

/// The unwinder's functions the machine runs.
pub(crate) const FUNCTIONS: [&str; 7] = [
    "_Unwind_ForcedUnwind",
    "_Unwind_RaiseException",
    "_Unwind_Resume",
    "_Unwind_DeleteException",
    "_Unwind_GetCFA",
    "_Unwind_GetIP",
    "_Unwind_GetIPInfo",
];

/// `_Unwind_Reason_Code` values (`unwind.h`).
const NO_REASON: u128 = 0;
const FOREIGN_EXCEPTION_CAUGHT: u128 = 1;
const FATAL_PHASE2_ERROR: u128 = 2;
const END_OF_STACK: u128 = 5;
/// `_Unwind_Action` bits.
const CLEANUP_PHASE: u128 = 2;
const FORCE_UNWIND: u128 = 8;
const END_OF_STACK_ACTION: u128 = 16;

/// Offsets in `struct _Unwind_Exception` (x86-64): the exception class,
/// the cleanup function, and the two private words, where forced
/// unwinding keeps the stop function and its argument.
const CLASS: u128 = 0;
const CLEANUP: u128 = 8;
const PRIVATE_1: u128 = 16;
const PRIVATE_2: u128 = 24;

/// What the address of an `_Unwind_Context` the stop function gets names:
/// a frame by index, or the end of the stack.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    address: u64,
    frame:   Option<usize>,
}

/// How an unwinding walk ended.
pub(super) enum Unwound {
    /// It gave the caller this reason code.
    Returned(u128),
    /// Control went elsewhere: to a landing block, or where a stop
    /// function's `longjmp` went.
    Transferred,
    /// The program ended inside a stop function.
    Ended(Termination),
}

/// How a call the unwinder made into the program ended.
enum GuestEnd {
    Returned(Option<RuntimeValue>),
    /// A `longjmp` left it, past the unwinder.
    Escaped,
    Ended(Termination),
}

impl Machine<'_, '_, '_> {
    /// Runs the unwinder function `name` with the call's arguments,
    /// putting its result into `result` when control comes back.
    pub(super) fn unwinder_call(
        &mut self,
        name: &str,
        result: Option<crate::ir::Value>,
        host: &mut dyn Host,
    ) -> Result<Option<Termination>, Fault> {
        let arg = |machine: &Self, index: usize| {
            machine
                .arguments
                .get(index)
                .copied()
                .ok_or(Fault::Ub(UbKind::SignatureMismatch))
        };
        let value = match name {
            | "_Unwind_ForcedUnwind" => {
                let (exception, stop, argument) = (arg(self, 0)?, arg(self, 1)?, arg(self, 2)?);
                self.store_word(exception, PRIVATE_1, stop)?;
                self.store_word(exception, PRIVATE_2, argument)?;
                let first = self.frames.len() - 1;
                match self.unwind(exception, first, host)? {
                    | Unwound::Returned(code) => RuntimeValue::Int(code),
                    | Unwound::Transferred => return Ok(None),
                    | Unwound::Ended(termination) => return Ok(Some(termination)),
                }
            },
            // Every frame is C, whose personality has no handler: the
            // search phase reaches the end of the stack.
            | "_Unwind_RaiseException" => {
                self.store_word(arg(self, 0)?, PRIVATE_1, RuntimeValue::NULL)?;
                RuntimeValue::Int(END_OF_STACK)
            },
            | "_Unwind_Resume" => return self.resume_unwind(arg(self, 0)?, host),
            | "_Unwind_DeleteException" => {
                let exception = arg(self, 0)?;
                let cleanup = self.exception_word(exception, CLEANUP)?;
                if !matches!(cleanup, RuntimeValue::Ptr(Pointer { address: 0, .. })) {
                    let code = RuntimeValue::Int(FOREIGN_EXCEPTION_CAUGHT);
                    match self.call_guest(
                        cleanup,
                        &[code, exception],
                        &[Type::I32, Type::Ptr],
                        None,
                        host,
                    )? {
                        | GuestEnd::Returned(_) => {},
                        | GuestEnd::Escaped => return Ok(None),
                        | GuestEnd::Ended(termination) => return Ok(Some(termination)),
                    }
                }
                return Ok(None);
            },
            | "_Unwind_GetCFA" => {
                let frame = self.context_frame(arg(self, 0)?)?;
                RuntimeValue::Int(u128::from(frame.map_or(0, |index| self.frame_cfa(index))))
            },
            | "_Unwind_GetIP" | "_Unwind_GetIPInfo" => {
                let context = arg(self, 0)?;
                if name == "_Unwind_GetIPInfo" {
                    // Every frame stopped at a call, never at a signal.
                    self.memory.store(
                        Type::I32,
                        RuntimeValue::Int(0),
                        arg(self, 1)?,
                        Align::from_bytes(4).expect("a power of two"),
                    )?;
                }
                let ip = match self.context_frame(context)? {
                    | Some(index) => self.frame_ip(index)?,
                    | None => 0,
                };
                RuntimeValue::Int(u128::from(ip))
            },
            | _ => return Err(Fault::UnknownFunction),
        };
        if let Some(result) = result {
            self.set(result, value);
        }
        Ok(None)
    }

    /// `resume exception`: unwinds on from the executing frame, as
    /// `_Unwind_Resume` does.
    pub(super) fn resume_unwind(
        &mut self,
        exception: RuntimeValue,
        host: &mut dyn Host,
    ) -> Result<Option<Termination>, Fault> {
        if matches!(
            self.exception_word(exception, PRIVATE_1)?,
            RuntimeValue::Ptr(Pointer { address: 0, .. })
        ) {
            // `_Unwind_RaiseException` lands nowhere in C frames, so only a
            // forced unwind is resumed; anything else was not made here.
            return Err(Fault::Unsupported(Unsupported::Unwinding));
        }
        let first = self.frames.len() - 1;
        match self.unwind(exception, first, host)? {
            // libgcc asserts that resuming lands somewhere.
            | Unwound::Returned(_) => Ok(Some(Termination::Aborted)),
            | Unwound::Transferred => Ok(None),
            | Unwound::Ended(termination) => Ok(Some(termination)),
        }
    }

    /// The forced-unwinding walk from frame `first` outward; see the
    /// module docs.
    fn unwind(
        &mut self,
        exception: RuntimeValue,
        first: usize,
        host: &mut dyn Host,
    ) -> Result<Unwound, Fault> {
        let class = self.memory.load(
            Type::I64,
            self.memory
                .ptr_add(exception, RuntimeValue::Int(CLASS), false),
            Align::from_bytes(8).expect("a power of two"),
        )?;
        let stop = self.exception_word(exception, PRIVATE_1)?;
        let argument = self.exception_word(exception, PRIVATE_2)?;
        let mut frame = Some(first);
        loop {
            let mut actions = FORCE_UNWIND | CLEANUP_PHASE;
            if frame.is_none() {
                actions |= END_OF_STACK_ACTION;
            }
            let context = Context {
                address: frame.map_or(super::machine::STACK_TOP, |index| self.frame_cfa(index)),
                frame,
            };
            let outer = self.unwind_context.replace(context);
            let code = self.call_guest(
                stop,
                &[
                    RuntimeValue::Int(1),
                    RuntimeValue::Int(actions),
                    class,
                    exception,
                    RuntimeValue::Ptr(Pointer {
                        address:    context.address,
                        provenance: None,
                    }),
                    argument,
                ],
                &[
                    Type::I32,
                    Type::I32,
                    Type::I64,
                    Type::Ptr,
                    Type::Ptr,
                    Type::Ptr,
                ],
                Some(Type::I32),
                host,
            );
            self.unwind_context = outer;
            match code? {
                | GuestEnd::Returned(Some(RuntimeValue::Int(code)))
                    if code & 0xFFFF_FFFF == NO_REASON => {},
                | GuestEnd::Returned(Some(RuntimeValue::Int(_))) =>
                    return Ok(Unwound::Returned(FATAL_PHASE2_ERROR)),
                | GuestEnd::Returned(_) => return Err(UbKind::PoisonInHostCall.into()),
                | GuestEnd::Escaped => return Ok(Unwound::Transferred),
                | GuestEnd::Ended(termination) => return Ok(Unwound::Ended(termination)),
            }
            let Some(index) = frame else {
                return Ok(Unwound::Returned(END_OF_STACK));
            };
            // The personality routine: a call a `try` guards lands.
            let at = self.frames[index];
            let body = self.body(at.func);
            let stopped = at
                .next
                .checked_sub(1)
                .map(|position| body.block_insts(at.block)[position]);
            if let Some(call) = stopped
                && body.guarded_call(at.block) == Some(call)
                && let Some(terminator) = body.terminator(at.block)
                && let InstData::Try { dests: [_, unwind] } = *body.inst(terminator)
            {
                while self.frames.len() > index + 1 {
                    _ = self.pop_frame();
                }
                self.landing = Some(exception);
                self.branch(body, unwind);
                return Ok(Unwound::Transferred);
            }
            frame = match at.host_caller {
                | None => Some(index - 1),
                | Some(HostCaller::Entry) => None,
                // The C library's frames below are not modelled.
                | Some(_) => return Err(Fault::Unsupported(Unsupported::Unwinding)),
            };
        }
    }

    /// The canonical frame address of frame `index`: the stack pointer its
    /// caller had, one frame above its own ([`Machine::stack_pointer`]).
    fn frame_cfa(&self, index: usize) -> u64 {
        super::machine::STACK_TOP - super::machine::STACK_FRAME * index as u64
    }

    /// The return address into frame `index`, stopped at a call: the
    /// address after that call ([`Machine::return_address`]).
    fn frame_ip(&self, index: usize) -> Result<u64, Fault> {
        let frame = &self.frames[index];
        let call = self.body(frame.func).block_insts(frame.block)[frame.next - 1];
        self.call_sites[frame.func.index()]
            .checked_add(call.index() as u64)
            .and_then(|site| site.checked_add(HostCaller::COUNT))
            .and_then(super::machine::return_site_address)
            .ok_or(Fault::Unsupported(Unsupported::AddressSpace))
    }

    /// The frame an `_Unwind_Context` pointer names: one the stop function
    /// being called has, while it runs.
    fn context_frame(&self, context: RuntimeValue) -> Result<Option<usize>, Fault> {
        match (self.unwind_context, context) {
            | (Some(known), RuntimeValue::Ptr(pointer))
                if pointer.provenance.is_none() && pointer.address == known.address =>
                Ok(known.frame),
            | _ => Err(Fault::Unsupported(Unsupported::Unwinding)),
        }
    }

    /// Calls the program's function `function` with `args` of `types`, as
    /// the unwinder does, and runs it to its return.
    fn call_guest(
        &mut self,
        function: RuntimeValue,
        args: &[RuntimeValue],
        types: &[Type],
        result: Option<Type>,
        host: &mut dyn Host,
    ) -> Result<GuestEnd, Fault> {
        let (func, chain) = self.callee(function)?;
        let signature = self.module.function_signature(func);
        let own = signature.params.len() - usize::from(chain.is_some());
        if signature.params[..own] != *types
            || signature.result != result
            || self.module.function(func).body.is_none()
        {
            return Err(UbKind::SignatureMismatch.into());
        }
        self.arguments.clear();
        self.argument_types.clear();
        self.argument_abis.clear();
        for (&value, &ty) in args
            .iter()
            .zip(types)
            .chain(chain.as_ref().map(|chain| (chain, &Type::Ptr)))
        {
            self.arguments.push(value);
            self.argument_types.push(ty);
            self.argument_abis.push(None);
        }
        let floor = self.frames.len();
        let outer = self.callback.replace(Callback::Waiting(floor));
        let entered = self
            .check_arguments(signature)
            .and_then(|()| self.push_frame(func, None, Some(HostCaller::Unwinder)));
        let ended = entered.and_then(|()| {
            loop {
                if let Some(Callback::Returned(value)) = self.callback {
                    break Ok(GuestEnd::Returned(value));
                }
                if self.frames.len() <= floor {
                    break Ok(GuestEnd::Escaped);
                }
                match self.step(host) {
                    | Ok(None) => {},
                    | Ok(Some(termination)) => break Ok(GuestEnd::Ended(termination)),
                    | Err(trap) => break Err(Fault::Nested(trap)),
                }
            }
        });
        self.callback = outer;
        ended
    }

    /// The pointer-sized word at `offset` in the exception object.
    fn exception_word(&self, exception: RuntimeValue, offset: u128) -> Result<RuntimeValue, Fault> {
        let address = self
            .memory
            .ptr_add(exception, RuntimeValue::Int(offset), false);
        self.memory.load(
            Type::Ptr,
            address,
            Align::from_bytes(8).expect("a power of two"),
        )
    }

    fn store_word(
        &mut self,
        exception: RuntimeValue,
        offset: u128,
        value: RuntimeValue,
    ) -> Result<(), Fault> {
        let address = self
            .memory
            .ptr_add(exception, RuntimeValue::Int(offset), false);
        self.memory.store(
            Type::Ptr,
            value,
            address,
            Align::from_bytes(8).expect("a power of two"),
        )
    }
}
