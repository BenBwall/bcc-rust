//! Loading a module and moving between frames and blocks: the entry call,
//! calls to defined and host functions, returns, and branches.

use super::{
    Machine,
    host::{
        Host,
        HostCall,
        HostReturn,
        HostVaList,
        va_list_operand,
    },
    memory::{
        Memory,
        ObjectKind,
    },
    outcome::{
        Limits,
        Termination,
    },
    startup::IndirectRelocation,
    trap::{
        EntryError,
        Fault,
        Location,
        Trap,
        UbKind,
        Unsupported,
    },
    value::{
        Pointer,
        RuntimeValue,
    },
};
use crate::{
    ir::{
        AggregateFlags,
        Align,
        Block,
        BlockCall,
        Body,
        Entity,
        EntryConvention,
        FuncId,
        GlobalInit,
        Inst,
        InstData,
        Linkage,
        Module,
        ParamAbi,
        RelocationTarget,
        Signature,
        Symbol,
        Type,
        Value,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// One activation of a defined function on the call stack.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub(super) func:               FuncId,
    pub(super) block:              Block,
    /// The position in `block` of the next instruction to execute.
    pub(super) next:               usize,
    /// Where this frame's values start in the value stack.
    pub(super) values:             usize,
    /// Where this frame's slot objects start in the slot stack.
    pub(super) slots:              usize,
    pub(super) dynamic_slots:      usize,
    /// Where this frame's variadic arguments start, and how many there are.
    pub(super) varargs:            usize,
    pub(super) varargs_len:        usize,
    /// Lazily prepared incoming argument areas, owned by this frame.
    pub(super) va_backing:         Option<super::varargs::VaBacking>,
    /// The frame's `apply_args` block: made on the first use, or the copy
    /// of the block `apply` entered the frame with.
    pub(super) apply_args:         Option<Pointer>,
    /// In a frame `apply` pushed: the caller's result block, which the
    /// frame's return fills.
    pub(super) apply_result:       Option<Pointer>,
    /// A number no other activation shares, so a `va_list` cursor can tell
    /// whether its frame is still the one that made it.
    pub(super) activation:         u64,
    /// Where the frame begins: above every object its callers allocated and
    /// below its own slots.
    pub(super) start:              u64,
    /// The value in the caller that receives this call's result.
    pub(super) caller_value:       Option<Value>,
    /// Who entered the frame, when no call instruction of the frame below
    /// did.
    pub(super) host_caller:        Option<HostCaller>,
    /// Caller destination and private callee area for a register result.
    pub(super) register_result:    Option<(RuntimeValue, Pointer)>,
    /// In a signal handler's frame ([`HostCaller::Signal`]): the signal
    /// mask its return restores.
    pub(super) signal_mask:        u64,
    /// In a signal handler's frame: the floating environment of the
    /// interrupted code, which the kernel saved in the signal frame and its
    /// return restores (`floating_environment.rs`).
    pub(super) signal_environment: Option<super::floating_environment::State>,
    /// The frame's `abort` call raised `SIGABRT` and runs again when the
    /// handlers above the frame have returned, to end the program
    /// (`signals.rs`).
    pub(super) abort_raised:       bool,
}

/// The places outside the program that call its functions: the startup code
/// and the C library. Each returns to code of its own, so a function sees a
/// different return address from each of them, and from every call site of
/// the program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HostCaller {
    /// The caller of `main`, or of the entry function a test names.
    Entry,
    /// The startup code that runs constructors.
    Constructors,
    /// The dynamic linker, calling a GNU indirect function's resolver.
    Loader,
    /// The exit code that runs destructors.
    Destructors,
    /// `exit`, calling an `atexit` handler.
    AtExit,
    /// `exit`, calling an `on_exit` handler.
    OnExit,
    /// `quick_exit`, calling an `at_quick_exit` handler.
    AtQuickExit,
    /// `qsort`, calling its comparison function.
    Qsort,
    /// `bsearch`, calling its comparison function.
    Bsearch,
    /// The unwinder, calling a stop function or an exception's cleanup
    /// (`unwind.rs`).
    Unwinder,
    /// The C library's signal trampoline, calling a handler: the same for
    /// every `raise` and `abort` that delivers a signal.
    Signal,
}

impl HostCaller {
    /// How many there are: the first numbers of the return sites.
    pub(super) const COUNT: u64 = Self::Signal as u64 + 1;
}

/// The first return address, above every address memory hands out. The gap
/// keeps an offset from a frame address just below the limit out of the
/// range too.
const RETURN_SITES: u64 = super::memory::ADDRESS_LIMIT + 0x1_0000;
/// The distance between two return addresses, so that a small offset from
/// one, as an unwinder's "address within the call" is, names no other.
const RETURN_SITE_SPACING: u64 = 16;

/// The stack pointer before the first frame ([`Machine::stack_pointer`]),
/// and how far each frame lowers it. The frames the depth limit allows
/// stay far above the return sites.
pub(super) const STACK_TOP: u64 = 0xFFFF_FFFF_FFFF_F000;
pub(super) const STACK_FRAME: u64 = 0x1000;

impl<'m, 'ir> Machine<'m, 'ir, '_> {
    /// Calls `entry` with `args` as `caller` does: checks them against its
    /// signature and pushes its frame.
    pub(super) fn enter(
        &mut self,
        entry: &str,
        args: &[RuntimeValue],
        caller: HostCaller,
    ) -> Result<(), Trap> {
        let Some(Symbol::Function(func)) = self.module.symbol(entry) else {
            return Err(Trap::BadEntry(EntryError::NotFound));
        };
        let Some(body) = &self.module.function(func).body else {
            return Err(Trap::BadEntry(EntryError::NotDefined));
        };
        let signature = self.module.function_signature(func);
        if signature.params.len() != args.len() {
            return Err(Trap::BadEntry(EntryError::Arguments));
        }
        self.arguments.clear();
        self.argument_types.clear();
        for (&ty, &arg) in signature.params.iter().zip(args) {
            let arg = match (ty, arg) {
                | (ty, RuntimeValue::Int(bits)) if ty.is_int() => RuntimeValue::int(ty, bits),
                | (_, RuntimeValue::Poison)
                | (Type::F16, RuntimeValue::F16(_))
                | (Type::BF16, RuntimeValue::BF16(_))
                | (Type::F32, RuntimeValue::F32(_))
                | (Type::F64, RuntimeValue::F64(_))
                | (Type::F80, RuntimeValue::F80(_))
                | (Type::F128, RuntimeValue::F128(_))
                | (Type::Ptr, RuntimeValue::Ptr(_)) => arg,
                | _ => return Err(Trap::BadEntry(EntryError::Arguments)),
            };
            self.arguments.push(arg);
            self.argument_types.push(ty);
        }
        let location = Location {
            func,
            inst: body.block_insts(Block::new(0))[0],
        };
        self.check_arguments(signature)
            .and_then(|()| self.push_frame(func, None, Some(caller)))
            .map_err(|fault| self.trap(fault, location))
    }

    /// The next instruction of the executing frame, which this advances
    /// past it, with its location.
    pub(super) fn fetch(&mut self) -> (Location, Inst) {
        let module = self.module;
        let frame = self.frames.last_mut().expect("a frame is executing");
        let body = module
            .function(frame.func)
            .body
            .as_ref()
            .expect("frames run defined functions");
        let inst = body.block_insts(frame.block)[frame.next];
        frame.next += 1;
        (
            Location {
                func: frame.func,
                inst,
            },
            inst,
        )
    }

    /// Calls `func` with the values `args`, putting its result into
    /// `result`: pushes a frame for a defined function, or asks the host to
    /// run a declared one.
    pub(super) fn call(
        &mut self,
        body: &Body<'_>,
        func: FuncId,
        args: &[Value],
        result: Option<Value>,
        host: &mut dyn Host,
        signature: Signature<'ir>,
    ) -> Result<Option<Termination>, Fault> {
        let tail = std::mem::take(&mut self.tail_call);
        self.arguments.clear();
        self.argument_types.clear();
        self.argument_abis.clear();
        let dropped = self.dropped_chain.take();
        for (index, &arg) in args.iter().enumerate() {
            if dropped == Some(index) {
                continue;
            }
            self.argument_abis
                .push(signature.param_abi(self.arguments.len()));
            let value = self.value(arg);
            self.arguments.push(value);
            self.argument_types.push(body.value_type(arg));
        }
        // A trampoline passes the static chain as the last fixed argument.
        if let Some(chain) = self.pending_chain.take() {
            let index = signature.fixed_count().saturating_sub(1);
            self.arguments.insert(index, chain);
            self.argument_types.insert(index, Type::Ptr);
            self.argument_abis.insert(index, None);
        }
        self.check_arguments(signature)?;
        let returns_twice = self.module.returns_twice(func);
        // An alias runs its target's body, which the call reaches as an
        // indirect call through a compatible type would: `int f()` may alias
        // `int g(void)`. A weak declaration nothing defines has the null
        // address, and calling it is undefined.
        // A GNU indirect function runs what its resolver chose, likewise.
        // GNU extension: GCC manual, "Common Function Attributes",
        // alias/weak/ifunc.
        // C99: §6.5.2.2p9, p. 72; PDF p. 84; §6.7.5.3p15, pp. 119-120;
        // PDF pp. 131-132.
        let target = self.definition(func);
        if target != func && !self.admits(body, target, signature, args) {
            return Err(UbKind::SignatureMismatch.into());
        }
        let func = target;
        // An indirect function whose resolver chose nothing, or has not run.
        if self.functions[func.index()].provenance.is_none()
            || self.module.function(func).attributes.ifunc.is_some()
        {
            return Err(UbKind::CallThroughNonFunction.into());
        }
        let callee = self.module.function(func);
        // Fixed parameter contracts also apply to an open call resolved to
        // a prototype. Variadic contracts belong to the call site, whose
        // aggregate register parts may legitimately contain padding poison.
        let actual = self.module.function_signature(func);
        for (index, &arg) in self.arguments.iter().take(actual.params.len()).enumerate() {
            self.check_argument(actual, index, arg)?;
        }
        if callee.body.is_some() {
            if tail.is_marked() && self.replace_frame(func)? {
                return Ok(None);
            }
            if tail == crate::ir::TailCall::MustTail {
                return Err(Fault::Unsupported(Unsupported::MustTail));
            }
            self.push_frame(func, result, None)?;
            return Ok(None);
        }
        if super::unwind::FUNCTIONS.contains(&callee.name) {
            return self.unwinder_call(callee.name, result, host);
        }
        if let Some(contract) = crate::builtins::external_contract(callee.name) {
            let call_result = self.module.function_signature(func).result;
            return self.environment_call(contract, callee.name, call_result, result, host);
        }
        if returns_twice {
            return Err(Fault::Unsupported(Unsupported::ReturnsTwice));
        }
        if super::exit::FUNCTIONS.contains(&callee.name) && host.provides(callee.name) {
            let declared = self.module.function_signature(func).result;
            return match self.exit_function(callee.name, declared)? {
                | Ok(value) => {
                    if let (Some(result), Some(value)) = (result, value) {
                        self.set(result, value);
                    }
                    Ok(None)
                },
                | Err(termination) => Ok(Some(termination)),
            };
        }
        if super::signals::FUNCTIONS.contains(&callee.name) && host.provides(callee.name) {
            let declared = self.module.function_signature(func).result;
            match self.raise_function(callee.name, declared, result, host)? {
                // `abort` goes on to the host, which ends the program; a
                // handler's call replaced its (empty) argument list.
                | super::signals::Raise::Aborts => {
                    self.arguments.clear();
                    self.argument_types.clear();
                    self.argument_abis.clear();
                },
                | super::signals::Raise::Continues => return Ok(None),
                | super::signals::Raise::Ended(termination) => return Ok(Some(termination)),
            }
        }
        if super::callbacks::FUNCTIONS.contains(&callee.name) && host.provides(callee.name) {
            return match self.library_callback(callee.name, host)? {
                | Ok(value) => {
                    if let (Some(result), Some(value)) = (result, value) {
                        self.set(result, value);
                    }
                    Ok(None)
                },
                | Err(termination) => Ok(Some(termination)),
            };
        }
        let va_list = match self.host_va_list(callee.name)? {
            | Some(convention) => HostVaList::Target(convention),
            | None if va_list_operand(callee.name).is_some() =>
                HostVaList::Values(&self.host_varargs),
            | None => HostVaList::None,
        };
        let call = HostCall {
            name: callee.name,
            args: &self.arguments,
            arg_types: &self.argument_types,
            result: self.module.function_signature(func).result,
            va_list,
        };
        match host.call(call, &mut self.memory)? {
            | HostReturn::Value(value) => {
                // A host's value is untrusted, including custom hosts. Check
                // before it enters a typed SSA slot. C99 §6.5.2.2p9.
                let compatible = match (call.result, value) {
                    | (None, None) => true,
                    | (Some(ty), Some(value)) => value.matches_type(ty),
                    | _ => false,
                };
                if !compatible {
                    return Err(UbKind::SignatureMismatch.into());
                }
                if self.module.function_signature(func).result_noundef
                    && value.is_some_and(RuntimeValue::is_poison)
                {
                    return Err(UbKind::Noundef.into());
                }
                if let (Some(result), Some(value)) = (result, value) {
                    self.set(result, value);
                }
                Ok(None)
            },
            | HostReturn::Exit(status) => Ok(Some(Termination::Exited(status))),
            | HostReturn::Abort => Ok(Some(Termination::Aborted)),
            | HostReturn::NotProvided => Err(Fault::UnknownFunction),
        }
    }

    /// Enforces the signature's value contract before entering any callee,
    /// including host functions and unused parameters. A complex descriptor
    /// represents a scalar value: only its meaningful component bytes are
    /// covered. Ordinary aggregate pointers constrain only the address.
    /// The defined function a library callback or exit handler `pointer`
    /// names, with the static chain if a trampoline passes one: a GNU
    /// nested function's address is its trampoline.
    pub(super) fn callee(
        &self,
        pointer: RuntimeValue,
    ) -> Result<(FuncId, Option<RuntimeValue>), Fault> {
        if let Some((func, chain)) = self.memory.trampoline_at(pointer) {
            return Ok((func, Some(chain)));
        }
        let func = self.memory.function_at(pointer)?;
        Ok((self.definition(func), None))
    }

    /// The function a call to `func` runs: the definition an alias names,
    /// or the function an indirect function's resolver chose, once it has
    /// run; else `func` itself.
    /// GNU extension: GCC manual, "Common Function Attributes", alias/ifunc.
    pub(super) fn definition(&self, func: FuncId) -> FuncId {
        let func = self.module.function_definition(func);
        self.indirect[func.index()].unwrap_or(func)
    }

    pub(super) fn check_arguments(&self, signature: Signature<'_>) -> Result<(), Fault> {
        for (index, &arg) in self.arguments.iter().enumerate() {
            self.check_argument(signature, index, arg)?;
        }
        Ok(())
    }

    fn check_argument(
        &self,
        signature: Signature<'_>,
        index: usize,
        arg: RuntimeValue,
    ) -> Result<(), Fault> {
        if !signature.param_noundef(index) {
            return Ok(());
        }
        if arg.is_poison() {
            return Err(UbKind::Noundef.into());
        }
        if let Some(
            ParamAbi::Aggregate(layout) | ParamAbi::ByVal(layout) | ParamAbi::Indirect(layout),
        ) = signature.param_abi(index)
            && layout.flags.contains(AggregateFlags::COMPLEX)
        {
            for leaf in layout.scalars {
                // Byte reads cover x87's ten meaningful bytes without
                // requiring interpreter arithmetic for that real format.
                for byte in 0..leaf.ty.bytes() {
                    let offset = u128::from(leaf.offset) + u128::from(byte);
                    let address = self.memory.ptr_add(arg, RuntimeValue::Int(offset), false);
                    if self
                        .memory
                        .load(Type::I8, address, Align::BYTE)?
                        .is_poison()
                    {
                        return Err(UbKind::Noundef.into());
                    }
                }
            }
        }
        Ok(())
    }

    /// Pushes a frame for the defined function `func`, binding the entry
    /// block's parameters to the fixed arguments, keeping the rest as
    /// variadic arguments, and allocating its stack slots and private byval
    /// copies. `host_caller` is `None` for a call instruction of the
    /// executing frame. C99: §6.5.2.2 paragraph 4, p. 71; PDF p. 83
    /// (parameter assignment).
    pub(super) fn push_frame(
        &mut self,
        func: FuncId,
        caller_value: Option<Value>,
        host_caller: Option<HostCaller>,
    ) -> Result<(), Fault> {
        if self.frames.len() >= self.limits.stack_depth {
            return Err(Fault::StackDepthLimit);
        }
        self.push_frame_unchecked(func, caller_value, host_caller)
    }

    /// A tail call of the defined function `func`, whose arguments are
    /// ready: its frame takes the executing frame's place, so that it
    /// returns to the caller's caller and the stack does not grow, which a
    /// `musttail` call requires (Clang Attributes Reference, `musttail`).
    /// The caller's stack objects are freed first, as the frame a sibling
    /// call releases (a callee that reaches one is told so), after the
    /// callee's `byval` copies are made from them. A register result's
    /// area that the caller hands on becomes the caller's destination.
    /// Returns `false`, having changed nothing, for a frame an untyped
    /// call or a signal's `abort` needs back, or a register result the
    /// call does not hand on, which then take an ordinary call.
    pub(super) fn replace_frame(&mut self, func: FuncId) -> Result<bool, Fault> {
        let caller = *self.frame();
        // A frame with variable arguments: a `va_list` may address them.
        if caller.apply_result.is_some()
            || caller.abort_raised
            || caller.varargs_len != 0
            || caller.va_backing.is_some()
        {
            return Ok(false);
        }
        let signature = self.module.function_signature(func);
        // An argument that addresses one of the caller's objects, other than
        // a `byval` source the callee copies, would dangle: a copy the ABI
        // made for the call (Win64's `__int128` and larger structures) or
        // the caller's own local. Such a call stays an ordinary one.
        let fixed = signature.params.len();
        let objects = &self.slots[caller.slots..];
        let dynamic = &self.dynamic_slots[caller.dynamic_slots..];
        let dangles = self.arguments.iter().enumerate().any(|(index, argument)| {
            let RuntimeValue::Ptr(pointer) = *argument else {
                return false;
            };
            let copied = index < fixed
                && matches!(
                    signature.param_abi(index),
                    Some(ParamAbi::ByVal(_) | ParamAbi::Registers(_))
                );
            !copied
                && pointer.provenance.is_some()
                && objects
                    .iter()
                    .chain(dynamic)
                    .any(|object| object.provenance == pointer.provenance)
        });
        if dangles {
            return Ok(false);
        }
        if let Some(ParamAbi::Registers(_)) = signature.param_abi(0) {
            match (caller.register_result, self.arguments.first()) {
                | (Some((destination, area)), Some(&RuntimeValue::Ptr(passed))) if passed == area =>
                    self.arguments[0] = destination,
                | _ => return Ok(false),
            }
        }
        self.push_frame_unchecked(func, caller.caller_value, caller.host_caller)?;
        let below = self.frames.len() - 2;
        let pushed = self.frames[below + 1];
        for &slot in &self.slots[caller.slots..pushed.slots] {
            self.memory
                .free(slot.provenance.expect("slots have provenance"));
        }
        for &pointer in &self.dynamic_slots[caller.dynamic_slots..pushed.dynamic_slots] {
            self.memory
                .free(pointer.provenance.expect("stack allocation"));
        }
        drop(self.slots.drain(caller.slots..pushed.slots));
        drop(
            self.dynamic_slots
                .drain(caller.dynamic_slots..pushed.dynamic_slots),
        );
        drop(self.values.drain(caller.values..pushed.values));
        drop(self.varargs.drain(caller.varargs..pushed.varargs));
        _ = self.frames.remove(below);
        let frame = self.frames.last_mut().expect("the callee's frame");
        frame.slots = caller.slots;
        frame.dynamic_slots = caller.dynamic_slots;
        frame.values = caller.values;
        frame.varargs = caller.varargs;
        frame.signal_mask = caller.signal_mask;
        frame.signal_environment = caller.signal_environment;
        Ok(true)
    }

    /// [`Self::push_frame`] without the depth limit, which a frame that
    /// takes another's place does not deepen.
    fn push_frame_unchecked(
        &mut self,
        func: FuncId,
        caller_value: Option<Value>,
        host_caller: Option<HostCaller>,
    ) -> Result<(), Fault> {
        let body = self.body(func);
        let fixed = self.module.function_signature(func).params.len();
        let values = self.values.len();
        self.values
            .resize(values + body.value_count(), RuntimeValue::Poison);
        let entry = Block::new(0);
        let varargs = self.varargs.len();
        let extra_types = self.argument_types.get(fixed..).unwrap_or_default();
        let extra_values = self.arguments.get(fixed..).unwrap_or_default();
        self.varargs.extend(
            extra_types
                .iter()
                .copied()
                .zip(extra_values.iter().copied())
                .enumerate()
                .map(|(index, (ty, value))| {
                    (
                        ty,
                        value,
                        self.argument_abis.get(fixed + index).copied().flatten(),
                    )
                }),
        );
        let slots = self.slots.len();
        let frame_address = self.memory.next_address();
        for (_, data) in body.stack_slots() {
            let slot = self
                .memory
                .allocate(ObjectKind::Stack, u64::from(data.size), data.align)?;
            self.slots.push(slot);
        }
        let mut register_result = None;
        for (index, &param) in body.block_params(entry).iter().enumerate() {
            let mut arg = self.arguments[index];
            if let Some(ParamAbi::Registers(registers)) =
                self.module.function_signature(func).param_abi(index)
            {
                let area = self.memory.allocate(
                    ObjectKind::Stack,
                    registers.area_bytes(),
                    registers.align,
                )?;
                self.slots.push(area);
                register_result = Some((arg, area));
                arg = RuntimeValue::Ptr(area);
            }
            if let Some(ParamAbi::ByVal(layout)) =
                self.module.function_signature(func).param_abi(index)
            {
                let copy = self
                    .memory
                    .allocate(ObjectKind::Stack, layout.size, layout.align)?;
                self.slots.push(copy);
                self.memory.copy(
                    RuntimeValue::Ptr(copy),
                    arg,
                    RuntimeValue::Int(u128::from(layout.size)),
                    layout.align,
                    false,
                )?;
                arg = RuntimeValue::Ptr(copy);
            }
            self.values[values + param.index()] = arg;
        }
        self.frames.push(Frame {
            func,
            block: entry,
            next: 0,
            values,
            slots,
            dynamic_slots: self.dynamic_slots.len(),
            varargs,
            varargs_len: self.varargs.len() - varargs,
            va_backing: None,
            apply_args: None,
            apply_result: None,
            activation: self.activations,
            start: frame_address,
            caller_value,
            host_caller,
            register_result,
            signal_mask: 0,
            signal_environment: None,
            abort_raised: false,
        });
        self.activations += 1;
        Ok(())
    }

    /// Returns `value` from the executing frame: frees its slots, pops it,
    /// and stores the value into the caller, or ends the run if the entry
    /// function returned.
    /// C99: §6.8.6.4p3, p. 139; PDF p. 151. Register results transfer only
    /// their shared IR layout's fields, leaving caller padding untouched.
    pub(super) fn return_from(
        &mut self,
        value: Option<RuntimeValue>,
    ) -> Result<Option<Termination>, Fault> {
        let frame = self.frame();
        let signature = self.module.function_signature(frame.func);
        if signature.result_noundef && value.is_some_and(RuntimeValue::is_poison) {
            return Err(UbKind::Noundef.into());
        }
        if let Some((destination, area)) = frame.register_result
            && let Some(ParamAbi::Registers(registers)) =
                self.module.function_signature(frame.func).result_param()
        {
            for (offset, ty) in registers.parts() {
                // The area's alignment, as far as the part's offset keeps it:
                // a whole 64-byte vector's last part is at 48.
                let align = if offset == 0 {
                    registers.align
                } else {
                    Align::from_bytes(registers.align.bytes().min(1 << offset.trailing_zeros()))
                        .expect("a power-of-two alignment")
                };
                let offset = RuntimeValue::Int(u128::from(offset));
                let to = self.memory.ptr_add(destination, offset, false);
                let from = self.memory.ptr_add(RuntimeValue::Ptr(area), offset, false);
                if signature.result_noundef {
                    // Check each byte before packing; a poison byte in any
                    // register makes returning the value immediate UB.
                    for byte in 0..ty.bytes() {
                        let addr =
                            self.memory
                                .ptr_add(from, RuntimeValue::Int(u128::from(byte)), false);
                        if self
                            .memory
                            .load(Type::I8, addr, Align::from_bytes(1).unwrap())?
                            .is_poison()
                        {
                            return Err(UbKind::Noundef.into());
                        }
                    }
                }
                self.memory.copy(
                    to,
                    from,
                    RuntimeValue::Int(u128::from(ty.bytes())),
                    align,
                    false,
                )?;
            }
        }
        // An untyped call's result goes to its block, in the caller's frame.
        let frame = *self.frame();
        if let Some(block) = frame.apply_result {
            let first = self
                .module
                .function_signature(frame.func)
                .result_param()
                .and_then(|_| self.body(frame.func).block_params(Block::new(0)).first())
                .map(|param| self.values[frame.values + param.index()]);
            self.store_apply_result(
                block,
                frame.func,
                value,
                frame.register_result.map(|(destination, _)| destination),
                first,
            )?;
        }
        let frame = self.pop_frame();
        // A comparison function `qsort` called hands its value back to it.
        if let Some(super::callbacks::Callback::Waiting(floor)) = self.callback
            && self.frames.len() == floor
        {
            self.callback = Some(super::callbacks::Callback::Returned(value));
            return Ok(None);
        }
        if self.frames.is_empty() {
            return Ok(Some(Termination::Returned(value)));
        }
        if let (Some(result), Some(value)) = (frame.caller_value, value) {
            self.set(result, value);
        }
        Ok(None)
    }

    /// Pops the executing frame, freeing its stack objects and dropping its
    /// values and variadic arguments, and returns it.
    pub(super) fn pop_frame(&mut self) -> Frame {
        let frame = self.frames.pop().expect("a frame is executing");
        for &slot in &self.slots[frame.slots..] {
            self.memory
                .free(slot.provenance.expect("slots have provenance"));
        }
        self.slots.truncate(frame.slots);
        self.release_dynamic(frame.dynamic_slots);
        self.values.truncate(frame.values);
        self.varargs.truncate(frame.varargs);
        frame
    }

    /// Frees the dynamic stack objects from position `position` on.
    pub(super) fn release_dynamic(&mut self, position: usize) {
        for &pointer in &self.dynamic_slots[position..] {
            self.memory
                .free(pointer.provenance.expect("stack allocation"));
        }
        self.dynamic_slots.truncate(position);
    }

    /// Takes the edge `call`: assigns its arguments to the target block's
    /// parameters, all at once, and continues at the block's start.
    pub(super) fn branch(&mut self, body: &Body<'_>, call: BlockCall) {
        let (block, args) = body.block_call(call);
        self.arguments.clear();
        for &arg in args {
            let value = self.value(arg);
            self.arguments.push(value);
        }
        let frame = self.frames.last_mut().expect("a frame is executing");
        frame.block = block;
        frame.next = 0;
        let base = frame.values;
        for (&param, &arg) in body.block_params(block).iter().zip(&self.arguments) {
            self.values[base + param.index()] = arg;
        }
    }

    /// The trap `fault` becomes at `location`, the executing instruction.
    pub(super) fn trap(&self, fault: Fault, location: Location) -> Trap {
        match fault {
            | Fault::Ub(kind) => Trap::UndefinedBehavior(kind, location),
            | Fault::Unsupported(what) => Trap::Unsupported(what, location),
            | Fault::StackDepthLimit => Trap::StackDepthLimit(location),
            | Fault::UnknownGlobal(global) => Trap::UnknownGlobal(global, location),
            | Fault::Nested(trap) => trap,
            | Fault::UnknownFunction => {
                let body = self.body(location.func);
                let callee = match *body.inst(location.inst) {
                    | InstData::Call { func, .. } => func,
                    | InstData::CallIndirect { args, .. } => {
                        let callee = self.value(body.value_list(args)[0]);
                        self.memory
                            .function_at(callee)
                            .expect("the call resolved its callee before failing")
                    },
                    | _ => unreachable!("only calls call unknown functions"),
                };
                Trap::UnknownFunction(callee, location)
            },
        }
    }

    /// The executing frame.
    pub(super) fn frame(&self) -> &Frame {
        self.frames.last().expect("a frame is executing")
    }

    /// The return address of the executing frame, which names who called
    /// it: the call instruction of the frame below, which every activation
    /// entered from that call shares and no other call site has, or the
    /// [`HostCaller`]. A handler `exit` calls after `main` returned
    /// therefore differs from `main`, whose frame is gone by then.
    ///
    /// Return sites are numbered, the host callers first and then every
    /// instruction of the module in function order; [`return_site_address`]
    /// gives each its address.
    /// GNU extension: GCC manual, "Getting the Return or Frame Address of a
    /// Function" (`__builtin_return_address (0)`).
    pub(super) fn return_address(&self) -> Result<u64, Fault> {
        let site = match self.frame().host_caller {
            | Some(caller) => Some(caller as u64),
            | None => {
                let caller = &self.frames[self.frames.len() - 2];
                // The caller's `next` already names the instruction after
                // its call.
                let call = self.body(caller.func).block_insts(caller.block)[caller.next - 1];
                self.call_sites[caller.func.index()]
                    .checked_add(call.index() as u64)
                    .and_then(|site| site.checked_add(HostCaller::COUNT))
            },
        };
        site.and_then(return_site_address)
            .ok_or(Fault::Unsupported(Unsupported::AddressSpace))
    }

    /// The value a read of `%rsp` gives in the executing frame. The
    /// interpreter's objects are not laid out on a machine stack, so this
    /// is an address of none of them, from the top of the machine's own
    /// addresses ([`super::memory::ADDRESS_LIMIT`]): never null, aligned to
    /// 16 bytes as the psABI aligns the stack pointer, and lower in every
    /// deeper frame, as a stack that grows downward. It cannot be
    /// dereferenced.
    /// GNU extension: GCC manual, "Global Register Variables" and "Local
    /// Register Variables". System V AMD64 psABI 1.0, §3.2.2 "The Stack
    /// Frame".
    pub(super) fn stack_pointer(&self) -> u64 {
        STACK_TOP - STACK_FRAME * self.frames.len() as u64
    }

    /// Whether `address` lies in the two words at a frame address
    /// (`frame_address`) of an active frame, where a machine frame keeps its
    /// caller's frame address and its return address.
    pub(super) fn frame_record(&self, address: RuntimeValue) -> bool {
        let RuntimeValue::Ptr(pointer) = address else {
            return false;
        };
        pointer.provenance.is_none()
            && self
                .frames
                .iter()
                .any(|frame| pointer.address.wrapping_sub(frame.start) < 16)
    }

    /// The body of the defined function `func`.
    pub(super) fn body(&self, func: FuncId) -> &'m Body<'ir> {
        let module = self.module;
        module
            .function(func)
            .body
            .as_ref()
            .expect("only defined functions have frames")
    }

    /// The contents of `value` in the executing frame.
    pub(super) fn value(&self, value: Value) -> RuntimeValue {
        self.values[self.frame().values + value.index()]
    }

    /// Sets `value` in the executing frame.
    pub(super) fn set(&mut self, value: Value, contents: RuntimeValue) {
        let base = self.frame().values;
        self.values[base + value.index()] = contents;
    }
}

impl<'m, 'ir, 'a> Machine<'m, 'ir, 'a> {
    /// Loads `module` into fresh memory in `arena`: an object for each
    /// function and global, with definitions' initializers and relocations
    /// written. Declarations retain only an unresolved address, never storage.
    /// An alias shares its target's address. An undefined weak function or
    /// ordinary object has the null address. Undefined weak thread-locals
    /// resolve to offset zero in the thread's TLS block instead: they share
    /// one nonnull address, without acquiring storage for a definition.
    /// C99: §6.9 paragraph 5, p. 140; PDF p. 152 (external definitions);
    /// §6.9.2 paragraph 2, p. 143; PDF p. 155 (zero-initialized tentative
    /// definitions). GNU extension: GCC manual, "Common Function Attributes",
    /// alias and weak.
    pub(super) fn load(
        module: &'m Module<'ir>,
        arena: &'a Bump,
        limits: Limits,
        host: &dyn Host,
    ) -> Result<Self, Trap> {
        // File-scope assembly can define or change anything the program
        // reaches; running without it could silently differ.
        if !module.module_asm().is_empty() {
            return Err(Trap::BadEntry(EntryError::ModuleAsm));
        }
        // Only the processor enters a handler, and a naked body counts on the
        // machine's registers and stack, none of which the interpreter has.
        // A function with `no_caller_saved_registers` runs as any other: which
        // registers it saves is not visible here.
        for (_, function) in module.functions() {
            if function.body.is_some() {
                match function.entry {
                    | EntryConvention::Interrupt =>
                        return Err(Trap::BadEntry(EntryError::InterruptHandler)),
                    | EntryConvention::Naked =>
                        return Err(Trap::BadEntry(EntryError::NakedFunction)),
                    | EntryConvention::C | EntryConvention::PreserveRegisters => {},
                }
            }
        }
        let mut memory = Memory::new(arena, limits.max_object_size);
        let mut functions = ArenaVec::new_in(arena);
        for (func, function) in module.functions() {
            // A weak indirect function is defined by its resolver.
            let unresolved = function.linkage == Linkage::Weak
                && function.body.is_none()
                && function.attributes.ifunc.is_none()
                && !host.provides(function.name);
            let pointer = if function.attributes.alias.is_some() || unresolved {
                Pointer::NULL
            } else {
                memory
                    .allocate(ObjectKind::Function(func), 0, function_align(function))
                    .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?
            };
            functions.push(pointer);
        }
        for (func, _) in module.functions() {
            functions[func.index()] = functions[module.function_definition(func).index()];
        }
        let mut call_sites = ArenaVec::new_in(arena);
        let mut sites = 0_u64;
        for (_, function) in module.functions() {
            call_sites.push(sites);
            sites = sites.saturating_add(function.body.as_ref().map_or(0, Body::inst_count) as u64);
        }
        let mut labels = ArenaVec::new_in(arena);
        for (func, function) in module.functions() {
            let count = function.body.as_ref().map_or(0, Body::label_count);
            labels.push(if count == 0 {
                None
            } else {
                Some(
                    memory
                        .allocate(ObjectKind::Labels(func), count as u64, Align::BYTE)
                        .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?,
                )
            });
        }
        // GNU TLS extension: Drepper, "ELF Handling For Thread-Local
        // Storage", TLS relocations. An unresolved weak TLS symbol has
        // offset zero, not an absolute address of zero. Keep its thread
        // base distinct from defined objects and ordinary weak symbols.
        // Retain declared bounds for address arithmetic, but no backing
        // cells: reading an object with no definition still diagnoses it.
        let mut weak_tls_layout = (0, Align::BYTE);
        for (_, global) in module.globals() {
            if global.thread_local && global.linkage == Linkage::Weak && global.init.is_none() {
                weak_tls_layout.0 = weak_tls_layout.0.max(global.size);
                if global.align.bytes() > weak_tls_layout.1.bytes() {
                    weak_tls_layout.1 = global.align;
                }
            }
        }
        let mut weak_tls_base = None;
        let mut globals = ArenaVec::new_in(arena);
        for (id, global) in module.globals() {
            if global.attributes.alias.is_some() {
                globals.push(Pointer::NULL);
                continue;
            }
            if global.linkage == Linkage::Weak && global.init.is_none() {
                let pointer = if global.thread_local {
                    match weak_tls_base {
                        | Some(pointer) => pointer,
                        | None => {
                            let pointer = memory
                                .allocate(
                                    ObjectKind::UnresolvedGlobal(id),
                                    weak_tls_layout.0,
                                    weak_tls_layout.1,
                                )
                                .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
                            weak_tls_base = Some(pointer);
                            pointer
                        },
                    }
                } else {
                    Pointer::NULL
                };
                globals.push(pointer);
                continue;
            }
            // The C library's `stdin`, `stdout` and `stderr` hold pointers
            // to the host's stream objects.
            if global.init.is_none()
                && global.size >= 8
                && let Some(stream) = host.standard_stream(global.name)
            {
                let fail = |_| Trap::BadEntry(EntryError::GlobalTooLarge);
                let file = memory.standard_stream(stream).map_err(fail)?;
                let pointer = memory
                    .allocate(ObjectKind::Global, global.size, global.align)
                    .map_err(fail)?;
                memory.initialize(pointer, &[]);
                memory
                    .store(
                        Type::Ptr,
                        RuntimeValue::Ptr(file),
                        RuntimeValue::Ptr(pointer),
                        Align::BYTE,
                    )
                    .map_err(fail)?;
                globals.push(pointer);
                continue;
            }
            // libgcc's and compiler-rt's processor data, which their
            // `__cpu_indicator_init` would fill: the modeled processor's.
            if global.init.is_none()
                && let Some(bytes) = super::processor::runtime_object(global.name)
            {
                let pointer = memory
                    .allocate(ObjectKind::Global, global.size, global.align)
                    .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
                memory.initialize(pointer, &bytes);
                globals.push(pointer);
                continue;
            }
            // The C library's other objects, such as `signgam`, start at
            // zero, as glibc's do.
            if global.init.is_none()
                && global.size >= 4
                && let Some(object) = host.library_object(global.name)
            {
                let pointer = memory
                    .allocate(ObjectKind::Global, global.size, global.align)
                    .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
                memory.initialize(pointer, &[]);
                memory.set_library_object(object, pointer);
                globals.push(pointer);
                continue;
            }
            let kind = if global.init.is_none() {
                ObjectKind::UnresolvedGlobal(id)
            } else if global.constant {
                ObjectKind::ConstantGlobal
            } else {
                ObjectKind::Global
            };
            let pointer = memory
                .allocate(kind, global.size, global.align)
                .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
            globals.push(pointer);
        }
        for (id, _) in module.globals() {
            globals[id.index()] = globals[module.global_definition(id).index()];
        }
        let mut ifunc_relocs = ArenaVec::new_in(arena);
        for ((_, global), &pointer) in module.globals().zip(&globals) {
            if global.init.is_none() {
                continue;
            }
            let Some(GlobalInit::Bytes { bytes, relocations }) = global.init else {
                memory.initialize(pointer, &[]);
                continue;
            };
            memory.initialize(pointer, bytes);
            for relocation in relocations {
                let target: Pointer = match relocation.target {
                    | RelocationTarget::Symbol(Symbol::Function(func)) => {
                        let definition = module.function_definition(func);
                        if module.function(definition).attributes.ifunc.is_some() {
                            ifunc_relocs.push(IndirectRelocation {
                                func:   definition,
                                object: pointer,
                                offset: relocation.offset,
                                addend: relocation.addend,
                            });
                        }
                        functions[func.index()]
                    },
                    | RelocationTarget::Symbol(Symbol::Global(global)) => globals[global.index()],
                    | RelocationTarget::Label { func, label } => {
                        let base = labels[func.index()].expect("a labeled function");
                        Pointer {
                            address:    base.address + label.index() as u64,
                            provenance: base.provenance,
                        }
                    },
                    | RelocationTarget::LabelDifference {
                        label, base, width, ..
                    } => {
                        // Labels are bytes of one object, so their distance
                        // is the difference of their numbers. The verifier
                        // bounds the width; the bytes are sign-extended.
                        let distance = i128::from(
                            (label.index() as i64 - base.index() as i64)
                                .wrapping_add(relocation.addend),
                        );
                        let bytes = distance.to_le_bytes();
                        memory.initialize_bytes(
                            pointer,
                            relocation.offset,
                            &bytes[..(width.bytes() as usize).min(bytes.len())],
                        );
                        continue;
                    },
                };
                let value = Pointer {
                    address:    target.address.wrapping_add_signed(relocation.addend),
                    provenance: target.provenance,
                };
                memory
                    .relocate(pointer, relocation.offset, value)
                    .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
            }
        }
        Ok(Self {
            module,
            _environment: super::floating_environment::Session::start(module),
            limits,
            memory,
            frames: ArenaVec::new_in(arena),
            values: ArenaVec::new_in(arena),
            slots: ArenaVec::new_in(arena),
            dynamic_slots: ArenaVec::new_in(arena),
            registers: [RuntimeValue::Int(0); 16],
            varargs: ArenaVec::new_in(arena),
            argument_abis: ArenaVec::new_in(arena),
            arguments: ArenaVec::new_in(arena),
            argument_types: ArenaVec::new_in(arena),
            pending_chain: None,
            dropped_chain: None,
            tail_call: crate::ir::TailCall::None,
            host_varargs: ArenaVec::new_in(arena),
            indirect: {
                let mut indirect = ArenaVec::with_capacity_in(functions.len(), arena);
                indirect.resize(functions.len(), None);
                indirect
            },
            ifunc_relocs,
            functions,
            call_sites,
            labels,
            globals,
            steps: 0,
            activations: 0,
            timestamp: 0,
            callback: None,
            landing: None,
            unwind_context: None,
            exit: super::exit::Exit::new_in(arena),
        })
    }
}

/// The address of return site `site`, or `None` past the last address:
/// `RETURN_SITES + site * RETURN_SITE_SPACING`. Memory hands out no address
/// from `RETURN_SITES` up, so a return address is nonnull and equals no
/// pointer to an object, function, label or frame; a module with more
/// sites than the range holds is refused rather than wrapped into another
/// site's address.
pub(super) fn return_site_address(site: u64) -> Option<u64> {
    site.checked_mul(RETURN_SITE_SPACING)
        .and_then(|offset| RETURN_SITES.checked_add(offset))
}

/// The alignment of a function's address object: its requested code
/// alignment, else a byte.
fn function_align(function: &crate::ir::Function<'_>) -> Align {
    function.align.unwrap_or(Align::BYTE)
}
