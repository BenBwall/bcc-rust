//! `raise` and `abort`: delivering a signal the program raises itself.
//!
//! The host's C library keeps the dispositions `signal` sets, the signal
//! mask and the pending signals (`host/signals.rs`); the machine runs these
//! two functions because a handler is an ordinary interpreted function.
//! `raise` makes the signal pending, stores its result, and then delivers
//! every pending signal that is not blocked ([`Machine::deliver_signals`]):
//! a signal at its default disposition ends the program
//! ([`Termination::Signaled`]) or is ignored, as Linux and the Universal
//! CRT define, and a handler gets a frame on top of the frames still live,
//! as the kernel builds a handler's frame on the interrupted stack. The
//! machine's loop then simply runs that frame, so handlers nest without
//! native recursion, as deep as the frame limit allows. When a handler's
//! frame returns, the signal mask of its entry is restored and whatever
//! that unblocks is delivered ([`Machine::signal_handler_returned`]);
//! execution then continues after the `raise`. A handler starts in the
//! initial floating environment, to nearest with no flag, and its return
//! gives the interrupted code its own environment back, as Linux saves the
//! FPU state in the signal frame and `sigreturn` restores it; a `longjmp`
//! out of a handler keeps the handler's environment, as it does on Linux
//! (and as C17 §7.13.2.1 leaves it). libgcc's decimal environment is a
//! variable of the program's, which no signal saves. A handler may instead
//! leave by `longjmp` to a frame below it, which discards its frame as any
//! other.
//!
//! `abort` raises `SIGABRT` and ends the program when that returns: a call
//! that entered handlers runs again once they have returned, and ends the
//! program then. Nothing is delivered asynchronously, and no
//! computational exception raises a signal.
//!
//! C99: §7.14.1.1 paragraphs 3-5, pp. 247-248; PDF pp. 259-260 (handlers);
//! §7.14.2.1, p. 248; PDF p. 260 (`raise`); §7.20.4.1, p. 315; PDF p. 327
//! (`abort`).

use super::{
    Machine,
    host::{
        Delivery,
        Host,
        Raised,
        Sent,
    },
    machine::HostCaller,
    outcome::Termination,
    trap::{
        Fault,
        UbKind,
        Unsupported,
    },
    value::RuntimeValue,
};
use crate::ir::{
    Type,
    Value,
};

/// The functions this module runs.
pub(crate) const FUNCTIONS: [&str; 2] = ["raise", "abort"];

/// How a call of `raise` or `abort` went on.
pub(super) enum Raise {
    /// Execution continues: `raise` returned, or handlers run first.
    Continues,
    /// The program ended: a signal's default action.
    Ended(Termination),
    /// `abort` goes on to end the program.
    Aborts,
}

impl Machine<'_, '_, '_> {
    /// Runs `raise` or `abort`, declared with the result type `declared`,
    /// with the call's arguments, putting the value `raise` returns into
    /// `result`. A call through an incompatible declaration is undefined.
    pub(super) fn raise_function(
        &mut self,
        name: &str,
        declared: Option<Type>,
        result: Option<Value>,
        host: &mut dyn Host,
    ) -> Result<Raise, Fault> {
        let types: &[Type] = &self.argument_types;
        if name == "abort" {
            if !types.is_empty() || declared.is_some() {
                return Err(UbKind::SignatureMismatch.into());
            }
            return self.abort(host);
        }
        if types != [Type::I32] || declared != Some(Type::I32) {
            return Err(UbKind::SignatureMismatch.into());
        }
        let signal = self.arguments[0]
            .as_int()
            .ok_or(Fault::Ub(UbKind::PoisonInHostCall))?;
        #[expect(clippy::cast_possible_truncation, reason = "The signal is an int.")]
        let raised = Raised::Signal(signal as u32 as i32);
        let status: i32 = match host.raise_signal(raised, &mut self.memory)? {
            | Sent::Accepted | Sent::Again | Sent::Unprovided => 0,
            | Sent::Invalid => -1,
        };
        // The handlers' frames go on top of this one, which then already
        // holds what `raise` returns.
        if let Some(result) = result {
            let status = u128::from(status.cast_unsigned());
            self.set(result, RuntimeValue::int(Type::I32, status));
        }
        Ok(match self.deliver_signals(host)? {
            | Some(termination) => Raise::Ended(termination),
            | None => Raise::Continues,
        })
    }

    /// Runs `abort`: raises `SIGABRT`, and ends the program unless that
    /// entered a handler. The call then runs again when the handlers have
    /// returned, as the instruction after `raise` in the C library's
    /// `abort` does, and ends the program: glibc and musl set `SIG_DFL`
    /// and raise the signal again there, and the Universal CRT exits.
    /// C99: §7.20.4.1, p. 315; PDF p. 327.
    fn abort(&mut self, host: &mut dyn Host) -> Result<Raise, Fault> {
        let caller = self.frames.len() - 1;
        while !self.frames[caller].abort_raised {
            let sent = host.raise_signal(Raised::Abort, &mut self.memory)?;
            if let Some(termination) = self.deliver_signals(host)? {
                return Ok(Raise::Ended(termination));
            }
            // `Sent::Again`: only a `SIGABRT` that was pending is
            // delivered so far, and `abort` has yet to raise its own.
            let raised = sent != Sent::Again;
            if self.frames.len() > caller + 1 {
                let frame = &mut self.frames[caller];
                frame.next -= 1;
                frame.abort_raised = raised;
                return Ok(Raise::Continues);
            }
            if raised {
                break;
            }
        }
        Ok(Raise::Aborts)
    }

    /// Delivers every pending signal that is not blocked, as the kernel
    /// does before the program continues: after a `raise`, and after a
    /// handler's return or a `siglongjmp` restored the signal mask. A
    /// default action may end the program; each handler gets a frame, and
    /// the one entered last runs first, as on Linux, which builds the
    /// frame of every signal it can deliver before the program continues.
    pub(super) fn deliver_signals(
        &mut self,
        host: &mut dyn Host,
    ) -> Result<Option<Termination>, Fault> {
        while let Some(delivery) = host.take_signal() {
            match delivery {
                | Delivery::Handler {
                    function,
                    signal,
                    mask,
                } => self.enter_signal_handler(function, signal, mask)?,
                | Delivery::Exit(status) => {
                    self.end_immediately();
                    return Ok(Some(Termination::Exited(status)));
                },
                | Delivery::Terminate { abort: true, .. } => return Ok(Some(Termination::Aborted)),
                | Delivery::Terminate { signal, .. } =>
                    return Ok(Some(Termination::Signaled(signal))),
                | Delivery::Stop => return Err(Fault::Unsupported(Unsupported::StopSignal)),
            }
        }
        Ok(None)
    }

    /// A signal handler's frame returned: restores the signal mask `mask`
    /// of its entry and delivers the pending signals that unblocks.
    pub(super) fn signal_handler_returned(
        &mut self,
        mask: u64,
        host: &mut dyn Host,
    ) -> Result<Option<Termination>, Fault> {
        host.set_signal_mask(mask);
        self.deliver_signals(host)
    }

    /// Enters the handler `function` with `signal` on top of the frames
    /// still live; its return restores the signal mask `mask`. The handler
    /// must be a function the program defines, of type `void (int)`.
    /// C99: §7.14.1.1 paragraph 2, p. 247; PDF p. 259; §6.5.2.2p9, p. 72;
    /// PDF p. 84.
    fn enter_signal_handler(
        &mut self,
        function: RuntimeValue,
        signal: i32,
        mask: u64,
    ) -> Result<(), Fault> {
        let (func, chain) = self.callee(function)?;
        let signature = self.module.function_signature(func);
        if self.module.function(func).body.is_none() {
            return Err(Fault::Unsupported(Unsupported::HostSignalHandler));
        }
        let own = signature.params.len() - usize::from(chain.is_some());
        if signature.params[..own] != [Type::I32] || signature.result.is_some() {
            return Err(UbKind::SignatureMismatch.into());
        }
        self.arguments.clear();
        self.argument_types.clear();
        self.argument_abis.clear();
        self.arguments.push(RuntimeValue::int(
            Type::I32,
            u128::from(signal.cast_unsigned()),
        ));
        self.argument_types.push(Type::I32);
        self.argument_abis.push(None);
        if let Some(chain) = chain {
            self.arguments.push(chain);
            self.argument_types.push(Type::Ptr);
            self.argument_abis.push(None);
        }
        self.check_arguments(signature)?;
        self.push_frame(func, None, Some(HostCaller::Signal))?;
        let frame = self.frames.last_mut().expect("the handler's frame");
        frame.signal_mask = mask;
        // Linux saves the interrupted floating state in the signal frame
        // and starts the handler in the initial one; `sigreturn` restores
        // the saved state, and a `longjmp` out of the handler does not.
        frame.signal_environment = super::floating_environment::enter_signal_handler();
        Ok(())
    }
}
