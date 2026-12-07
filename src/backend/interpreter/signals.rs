//! `raise` and `abort`: delivering a signal the program raises itself.
//!
//! The host's C library keeps the dispositions `signal` sets and says what
//! a raised signal does (`host/signals.rs`); the machine runs these two
//! functions because a handler is an ordinary interpreted function, as it
//! runs `qsort`'s comparisons and the exit handlers. `raise` calls the
//! handler on top of the frames still live and returns zero when the
//! handler returns; a signal at its default disposition ends the program
//! ([`Termination::Signaled`]) or is ignored, as Linux and the Universal
//! CRT define. `abort` calls a `SIGABRT` handler first and ends the program
//! when it returns. A handler may leave by `longjmp` to a frame below it:
//! the call that raised the signal then never returns. Nothing is delivered
//! asynchronously, and no computational exception raises a signal.
//!
//! C99: §7.14.1.1 paragraphs 3-5, pp. 247-248; PDF pp. 259-260 (handlers);
//! §7.14.2.1, p. 248; PDF p. 260 (`raise`); §7.20.4.1, p. 315; PDF p. 327
//! (`abort`).

use super::{
    Machine,
    callbacks::Callback,
    host::{
        Delivery,
        Host,
        Raised,
    },
    outcome::Termination,
    trap::{
        Fault,
        UbKind,
        Unsupported,
    },
    value::RuntimeValue,
};
use crate::ir::Type;

/// The functions this module runs.
pub(crate) const FUNCTIONS: [&str; 2] = ["raise", "abort"];

/// How a call of `raise` or `abort` went on.
pub(super) enum Raise {
    /// `raise` returns this value; `abort` goes on to end the program.
    Returned(i32),
    /// The program ended: a default action, or the handler ended it.
    Ended(Termination),
    /// The handler left by `longjmp`: the call does not return.
    Escaped,
}

/// How a handler's call ended.
enum Handled {
    Returned,
    Ended(Termination),
    Escaped,
}

impl Machine<'_, '_, '_> {
    /// Runs `raise` or `abort`, declared with the result type `result`,
    /// with the call's arguments. A call through an incompatible
    /// declaration is undefined.
    pub(super) fn raise_function(
        &mut self,
        name: &str,
        result: Option<Type>,
        host: &mut dyn Host,
    ) -> Result<Raise, Fault> {
        let types: &[Type] = &self.argument_types;
        let raised = if name == "abort" {
            if !types.is_empty() || result.is_some() {
                return Err(UbKind::SignatureMismatch.into());
            }
            Raised::Abort
        } else {
            if types != [Type::I32] || result != Some(Type::I32) {
                return Err(UbKind::SignatureMismatch.into());
            }
            let signal = self.arguments[0]
                .as_int()
                .ok_or(Fault::Ub(UbKind::PoisonInHostCall))?;
            #[expect(clippy::cast_possible_truncation, reason = "The signal is an int.")]
            Raised::Signal(signal as u32 as i32)
        };
        loop {
            match host.raise_signal(raised, &mut self.memory)? {
                | Delivery::Handler { function, signal } => {
                    match self.call_signal_handler(function, signal, host)? {
                        | Handled::Returned => {},
                        | Handled::Ended(termination) => return Ok(Raise::Ended(termination)),
                        | Handled::Escaped => return Ok(Raise::Escaped),
                    }
                    // An instance raised while the handler ran is delivered
                    // before `raise` returns; `abort` ends the program.
                    if !host.handler_returned(signal) || raised == Raised::Abort {
                        return Ok(Raise::Returned(0));
                    }
                },
                | Delivery::Ignored | Delivery::Unprovided => return Ok(Raise::Returned(0)),
                // `abort` ends the program whatever `SIGABRT`'s disposition.
                | Delivery::Terminate { .. }
                | Delivery::Exit(_)
                | Delivery::Stop
                | Delivery::Invalid
                    if raised == Raised::Abort =>
                    return Ok(Raise::Returned(0)),
                | Delivery::Exit(status) => {
                    self.end_immediately();
                    return Ok(Raise::Ended(Termination::Exited(status)));
                },
                | Delivery::Terminate { abort: true, .. } =>
                    return Ok(Raise::Ended(Termination::Aborted)),
                | Delivery::Terminate { signal, .. } =>
                    return Ok(Raise::Ended(Termination::Signaled(signal))),
                | Delivery::Stop => return Err(Fault::Unsupported(Unsupported::StopSignal)),
                | Delivery::Invalid => return Ok(Raise::Returned(-1)),
            }
        }
    }

    /// Calls the handler `function` with `signal` on top of the frames
    /// still live, and runs it to its return, the program's end or its
    /// `longjmp` to a frame below it. The handler must be a function the
    /// program defines, of type `void (int)`.
    /// C99: §7.14.1.1 paragraph 2, p. 247; PDF p. 259; §6.5.2.2p9, p. 72;
    /// PDF p. 84.
    fn call_signal_handler(
        &mut self,
        function: RuntimeValue,
        signal: i32,
        host: &mut dyn Host,
    ) -> Result<Handled, Fault> {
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
        let floor = self.frames.len();
        let outer = self.callback.replace(Callback::Waiting(floor));
        let entered = self
            .check_arguments(signature)
            .and_then(|()| self.push_frame(func, None));
        let result = entered.and_then(|()| {
            loop {
                if let Some(Callback::Returned(_)) = self.callback {
                    break Ok(Handled::Returned);
                }
                if self.frames.len() <= floor {
                    break Ok(Handled::Escaped);
                }
                match self.step(host) {
                    | Ok(None) => {},
                    | Ok(Some(termination)) => break Ok(Handled::Ended(termination)),
                    | Err(trap) => break Err(Fault::Nested(trap)),
                }
            }
        });
        self.callback = outer;
        result
    }
}
