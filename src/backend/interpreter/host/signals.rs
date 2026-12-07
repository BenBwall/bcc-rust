//! `signal`, and what the C library does with a signal the program raises.
//!
//! The host keeps each signal's disposition and answers the machine, which
//! runs `raise` and `abort` (`interpreter/signals.rs`) because a handler is
//! an interpreted function: [`Signals::deliver`] says whether the signal is
//! ignored, ends the program or calls a handler. Only the program raises
//! signals; nothing arrives from outside it, and a computational exception
//! (a division by zero, an invalid access) stays the undefined behaviour the
//! interpreter reports rather than a `SIGFPE` or `SIGSEGV`.
//!
//! GNU/Linux follows glibc and musl, whose `signal` has BSD semantics: the
//! handler stays installed, and its signal is blocked while it runs, so an
//! instance raised meanwhile is delivered when it returns. The mask is
//! per process, so a handler left by `longjmp` leaves its signal blocked,
//! as it does there (`setjmp` saves no mask). Signals 1 to 64 exist, with
//! Linux's default actions; `SIGKILL`, `SIGSTOP` and glibc's two internal
//! real-time signals cannot be given a disposition. Windows follows the
//! Universal CRT: six signals, no mask, and a handler is reset to `SIG_DFL`
//! before it is called.
//!
//! C99: §7.14.1.1, pp. 247-248; PDF pp. 259-260 (`signal`); §7.14.2.1,
//! p. 248; PDF p. 260 (`raise`); §7.20.4.1, p. 315; PDF p. 327 (`abort`).
//! POSIX.1-2017 `signal`, `raise`; Linux `signal(7)`; Microsoft, "signal".

use super::{
    DefaultHost,
    Fault,
    HostCall,
    HostReturn,
    Memory,
    Pointer,
    RuntimeValue,
    Target,
    Type,
    errno,
    integer,
};
use crate::backend::interpreter::arithmetic::sext;

/// The functions this module runs; the machine runs `raise` and `abort`.
pub(super) const FUNCTIONS: &[&str] = &["signal"];

/// What the program raises.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Raised {
    /// `raise (signal)`.
    Signal(i32),
    /// `abort ()`, which raises `SIGABRT`.
    Abort,
}

/// What the C library does with a raised signal.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Delivery {
    /// It calls `function` with `signal`.
    Handler {
        function: RuntimeValue,
        signal:   i32,
    },
    /// Nothing now: the signal is ignored, or blocked and left pending.
    Ignored,
    /// The default action ends the program; `abort` says whether the
    /// signal is `SIGABRT`.
    Terminate { signal: i32, abort: bool },
    /// The default action ends the program at once with this status, as
    /// the Universal CRT's `_exit (3)` does.
    Exit(i32),
    /// The default action stops the process until another continues it.
    Stop,
    /// There is no such signal: `raise` fails, and `errno` is set.
    Invalid,
    /// The host keeps no dispositions: `abort` ends the program.
    Unprovided,
}

/// A signal's disposition.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Disposition {
    /// `SIG_DFL`.
    Default,
    /// `SIG_IGN`.
    Ignore,
    /// A handler, as the program passed it.
    Handler(Pointer),
}

/// The dispositions of the signals, and those blocked and pending.
pub(super) struct Signals {
    dispositions: [Disposition; SIGNALS + 1],
    /// Bit `signal - 1`: its handler is running, or was left by `longjmp`.
    blocked:      u64,
    /// Bit `signal - 1`: raised while blocked.
    pending:      u64,
}

/// Linux's highest signal number, `SIGRTMAX`.
const SIGNALS: usize = 64;

/// `SIG_IGN` and `SIG_ERR` as addresses: 1 and -1 in glibc, musl and the
/// Universal CRT alike; `SIG_DFL` is null.
const SIG_IGN: u64 = 1;
const SIG_ERR: u64 = u64::MAX;

impl Signals {
    /// Every signal at its default disposition, none blocked.
    pub(super) const fn new() -> Self {
        Self {
            dispositions: [Disposition::Default; SIGNALS + 1],
            blocked:      0,
            pending:      0,
        }
    }

    /// What raising `raised` does on `target`, taking a handler's call into
    /// account: its signal is then blocked (GNU/Linux) or back at its
    /// default disposition (Windows).
    pub(super) fn deliver(&mut self, raised: Raised, target: Target) -> Delivery {
        let windows = windows(target);
        let signal = match raised {
            | Raised::Signal(signal) => signal,
            | Raised::Abort if windows => 22,
            | Raised::Abort => 6,
        };
        let Some(index) = index(signal, target) else {
            return Delivery::Invalid;
        };
        let abort = signal == 6;
        match self.dispositions[index] {
            | Disposition::Ignore => Delivery::Ignored,
            | Disposition::Default => match default_action(signal, windows) {
                | Action::Terminate if windows => Delivery::Exit(3),
                | Action::Terminate => Delivery::Terminate { signal, abort },
                | Action::Ignore => Delivery::Ignored,
                | Action::Stop => Delivery::Stop,
            },
            | Disposition::Handler(function) => {
                if windows {
                    self.dispositions[index] = Disposition::Default;
                } else {
                    let bit = 1_u64 << (index - 1);
                    if self.blocked & bit != 0 {
                        self.pending |= bit;
                        return Delivery::Ignored;
                    }
                    self.blocked |= bit;
                }
                Delivery::Handler {
                    function: RuntimeValue::Ptr(function),
                    signal,
                }
            },
        }
    }

    /// The handler of `signal` returned: the signal is unblocked. Whether
    /// an instance raised meanwhile is now to be delivered.
    pub(super) fn returned(&mut self, signal: i32) -> bool {
        let Some(bit) = usize::try_from(signal)
            .ok()
            .filter(|index| (1..=SIGNALS).contains(index))
            .map(|index| 1_u64 << (index - 1))
        else {
            return false;
        };
        self.blocked &= !bit;
        let pending = self.pending & bit != 0;
        self.pending &= !bit;
        pending
    }
}

impl DefaultHost<'_> {
    pub(super) fn signal_functions(
        &mut self,
        call: HostCall<'_>,
        memory: &mut Memory<'_>,
    ) -> Option<Result<HostReturn, Fault>> {
        FUNCTIONS
            .contains(&call.name)
            .then(|| self.signal(call, memory))
    }

    /// `signal (sig, func)`: gives `sig` the disposition `func` and returns
    /// the one it had, or `SIG_ERR` with `errno` set to `EINVAL` for a
    /// signal that has none to set.
    /// C99: §7.14.1.1 paragraphs 2 and 8, pp. 247-248; PDF pp. 259-260.
    fn signal(&mut self, call: HostCall<'_>, memory: &mut Memory<'_>) -> Result<HostReturn, Fault> {
        let arg = |index: usize| {
            call.args
                .get(index)
                .copied()
                .unwrap_or(RuntimeValue::Poison)
        };
        let signal = i32::try_from(sext(Type::I32, integer(arg(0))?)).expect("an int");
        let RuntimeValue::Ptr(function) = arg(1) else {
            return Err(super::UbKind::PoisonInHostCall.into());
        };
        let pointer = |address| {
            HostReturn::Value(Some(RuntimeValue::Ptr(Pointer {
                address,
                provenance: None,
            })))
        };
        let Some(index) = index(signal, self.target).filter(|_| settable(signal, self.target))
        else {
            self.set_errno(memory, errno::EINVAL)?;
            return Ok(pointer(SIG_ERR));
        };
        let new = match function {
            | Pointer {
                address: 0,
                provenance: None,
            } => Disposition::Default,
            | Pointer {
                address: SIG_IGN,
                provenance: None,
            } => Disposition::Ignore,
            | function => Disposition::Handler(function),
        };
        // POSIX: setting a pending signal's action to `SIG_IGN`, or to
        // `SIG_DFL` where that ignores it, discards the pending signal.
        if new == Disposition::Ignore
            || (new == Disposition::Default
                && default_action(signal, windows(self.target)) == Action::Ignore)
        {
            self.signals.pending &= !(1_u64 << (index - 1));
        }
        let old = std::mem::replace(&mut self.signals.dispositions[index], new);
        Ok(match old {
            | Disposition::Default => pointer(0),
            | Disposition::Ignore => pointer(SIG_IGN),
            | Disposition::Handler(function) =>
                HostReturn::Value(Some(RuntimeValue::Ptr(function))),
        })
    }
}

/// A signal's default action.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Terminate,
    Ignore,
    Stop,
}

/// Linux's default action for `signal` (`signal(7)`): `SIGCHLD`, `SIGURG`
/// and `SIGWINCH` are ignored, as is `SIGCONT` in a process that is not
/// stopped; `SIGSTOP`, `SIGTSTP`, `SIGTTIN` and `SIGTTOU` stop it; every
/// other ends it. The Universal CRT ends the program for each of its
/// signals.
const fn default_action(signal: i32, windows: bool) -> Action {
    if windows {
        return Action::Terminate;
    }
    match signal {
        | 17 | 18 | 23 | 28 => Action::Ignore,
        | 19..=22 => Action::Stop,
        | _ => Action::Terminate,
    }
}

/// The index of `signal` in the table if `target` has such a signal: 1 to
/// 64 on Linux; `SIGINT`, `SIGILL`, `SIGABRT_COMPAT`, `SIGFPE`, `SIGSEGV`,
/// `SIGTERM`, `SIGBREAK` and `SIGABRT` in the Universal CRT.
fn index(signal: i32, target: Target) -> Option<usize> {
    let index = usize::try_from(signal).ok()?;
    if windows(target) {
        matches!(signal, 2 | 4 | 6 | 8 | 11 | 15 | 21 | 22).then_some(index)
    } else {
        (1..=SIGNALS).contains(&index).then_some(index)
    }
}

/// Whether `signal` may be given a disposition: not `SIGKILL` or
/// `SIGSTOP`, which the kernel refuses, nor the real-time signals 32 and
/// 33 glibc keeps for its threads.
fn settable(signal: i32, target: Target) -> bool {
    windows(target) || !matches!(signal, 9 | 19 | 32 | 33)
}

const fn windows(target: Target) -> bool {
    matches!(target, Target::WindowsGnu | Target::WindowsMsvc)
}
