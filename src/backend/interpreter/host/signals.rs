//! `signal`, and what the C library does with a signal the program raises.
//!
//! The host keeps each signal's disposition, the signal mask and the
//! pending signals, and answers the machine, which runs `raise` and `abort`
//! (`interpreter/signals.rs`) because a handler is an interpreted function.
//! Raising a signal only makes it pending ([`Signals::send`]); the machine
//! then takes every pending signal that is not blocked
//! ([`Signals::take`]), which is ignored, ends the program or calls a
//! handler, as the kernel does when a system call returns. Only the program
//! raises signals; nothing arrives from outside it, and a computational
//! exception (a division by zero, an invalid access) stays the undefined
//! behaviour the interpreter reports rather than a `SIGFPE` or `SIGSEGV`.
//!
//! GNU/Linux follows glibc and musl, whose `signal` has BSD semantics: the
//! handler stays installed, and its signal is blocked while it runs. A
//! blocked signal stays pending whatever its disposition, once for a
//! standard signal and once per `raise` for a real-time one, and is taken
//! when a handler's return or a `siglongjmp` restores a mask without it.
//! The kernel takes the lowest of the signals a fault raises
//! synchronously first, then the lowest, and a handler taken later runs
//! first, since it builds every handler's frame before the program
//! continues. Raising `SIGCONT` discards the pending stop signals, and a
//! stop signal a pending `SIGCONT`, whatever their dispositions. The mask is
//! per process, so a handler left by a `longjmp` that restores no mask leaves
//! its signal blocked. Signals 1 to 64 exist, with Linux's default actions;
//! `SIGKILL`, `SIGSTOP` and the real-time signals the C library keeps (32 and
//! 33 in glibc; 32 to 34 in musl) cannot be given a disposition. Windows
//! follows the Universal CRT: six signals, no mask, and a handler is reset to
//! `SIG_DFL` before it is called.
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

/// Whether the C library accepted a raised signal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Sent {
    /// It did: the signal is pending unless it was discarded, and `raise`
    /// returns zero once the machine has taken what is not blocked.
    Accepted,
    /// `abort` unblocked a `SIGABRT` that was pending, which is delivered
    /// before `abort` raises its own: the machine asks again after it.
    Again,
    /// There is no such signal: `raise` fails, and `errno` is set.
    Invalid,
    /// The host keeps no dispositions: `abort` ends the program.
    Unprovided,
}

/// What a pending signal that is not blocked does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Delivery {
    /// It calls `function` with `signal`; the handler's return restores
    /// the signal mask `mask`.
    Handler {
        function: RuntimeValue,
        signal:   i32,
        mask:     u64,
    },
    /// The default action ends the program; `abort` says whether the
    /// signal is `SIGABRT`.
    Terminate { signal: i32, abort: bool },
    /// The default action ends the program at once with this status, as
    /// the Universal CRT's `_exit (3)` does.
    Exit(i32),
    /// The default action stops the process until another continues it.
    Stop,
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

/// The dispositions of the signals, the signal mask and the pending
/// signals.
pub(super) struct Signals {
    dispositions: [Disposition; SIGNALS + 1],
    /// The signal mask. Bit `signal - 1`: blocked, since its handler is
    /// running or was left by a `longjmp` that restored no mask.
    blocked:      u64,
    /// How often each signal is pending: at most once for a standard
    /// signal, once per `raise` for a real-time one (`signal(7)`).
    pending:      [u32; SIGNALS + 1],
}

/// Linux's highest signal number, `SIGRTMAX`.
const SIGNALS: usize = 64;
/// Linux's first real-time signal, which queues every instance.
const REAL_TIME: usize = 32;
/// `SIGCONT` on Linux, and its stop signals: `SIGSTOP`, `SIGTSTP`,
/// `SIGTTIN` and `SIGTTOU`.
const SIGCONT: usize = 18;
const STOPS: std::ops::RangeInclusive<usize> = 19..=22;
/// The signals a fault raises synchronously, which Linux takes before the
/// others: `SIGILL`, `SIGTRAP`, `SIGBUS`, `SIGFPE`, `SIGSEGV` and `SIGSYS`
/// (kernel `SYNCHRONOUS_MASK`, `next_signal`).
const SYNCHRONOUS: u64 = bit(4) | bit(5) | bit(7) | bit(8) | bit(11) | bit(31);
/// `SIGABRT` on Linux, and the Universal CRT's `SIGABRT_COMPAT`.
const SIGABRT: i32 = 6;
/// The Universal CRT's `SIGABRT`.
const WINDOWS_SIGABRT: i32 = 22;

/// `SIG_IGN` and `SIG_ERR` as addresses: 1 and -1 in glibc, musl and the
/// Universal CRT alike; `SIG_DFL` is null.
const SIG_IGN: u64 = 1;
const SIG_ERR: u64 = u64::MAX;

impl Signals {
    /// Every signal at its default disposition, none blocked or pending.
    pub(super) const fn new() -> Self {
        Self {
            dispositions: [Disposition::Default; SIGNALS + 1],
            blocked:      0,
            pending:      [0; SIGNALS + 1],
        }
    }

    /// Raises `raised` on `target`: the signal becomes pending, for
    /// [`Self::take`] to act on once it is not blocked.
    ///
    /// `raise (0)` only checks that the thread exists on Linux and
    /// succeeds; glibc's `raise` refuses its two internal signals. `abort`
    /// in glibc up to 2.40 unblocks `SIGABRT` before it raises it; musl's
    /// (and newer glibc's) raises it first and unblocks it only to end
    /// the program. The Universal CRT's `abort` raises `SIGABRT` only when
    /// it is not at `SIG_DFL`.
    pub(super) fn send(&mut self, raised: Raised, target: Target) -> Sent {
        let signal = match raised {
            | Raised::Signal(0) if !windows(target) => return Sent::Accepted,
            | Raised::Signal(32 | 33) if target == Target::LinuxGnu => return Sent::Invalid,
            | Raised::Signal(signal) => signal,
            | Raised::Abort if windows(target) => {
                if self.dispositions[slot(WINDOWS_SIGABRT, target)] == Disposition::Default {
                    return Sent::Accepted;
                }
                WINDOWS_SIGABRT
            },
            | Raised::Abort => {
                if target == Target::LinuxGnu && self.blocked & bit(SIGABRT) != 0 {
                    self.blocked &= !bit(SIGABRT);
                    if self.pending[slot(SIGABRT, target)] != 0 {
                        return Sent::Again;
                    }
                }
                SIGABRT
            },
        };
        let Some(index) = index(signal, target) else {
            return Sent::Invalid;
        };
        // Linux: `SIGCONT` discards the pending stop signals, and a stop
        // signal a pending `SIGCONT`, before either is blocked or ignored
        // (`signal(7)`; kernel `prepare_signal`).
        if !windows(target) {
            if index == SIGCONT {
                self.pending[STOPS].fill(0);
            } else if STOPS.contains(&index) {
                self.pending[SIGCONT] = 0;
            }
        }
        self.pending[index] = if index < REAL_TIME {
            1
        } else {
            self.pending[index].saturating_add(1)
        };
        Sent::Accepted
    }

    /// Takes the next pending signal that is not blocked and has an
    /// effect ([`Self::next_pending`]), discarding those that are ignored:
    /// what it does, or `None` when no such signal is left. A handler's
    /// signal is then blocked (GNU/Linux) or back at its default
    /// disposition (Windows).
    pub(super) fn take(&mut self, target: Target) -> Option<Delivery> {
        let windows = windows(target);
        while let Some(index) = self.next_pending(windows) {
            let signal = i32::try_from(index).expect("at most 64");
            self.pending[index] -= 1;
            let slot = slot(signal, target);
            match self.dispositions[slot] {
                | Disposition::Ignore => {},
                | Disposition::Default => match default_action(signal, windows) {
                    | Action::Terminate if windows => return Some(Delivery::Exit(3)),
                    | Action::Terminate =>
                        return Some(Delivery::Terminate {
                            signal,
                            abort: signal == SIGABRT,
                        }),
                    | Action::Ignore => {},
                    | Action::Stop => return Some(Delivery::Stop),
                },
                | Disposition::Handler(function) => {
                    let mask = self.blocked;
                    if windows {
                        self.dispositions[slot] = Disposition::Default;
                    } else {
                        self.blocked |= bit(signal);
                    }
                    return Some(Delivery::Handler {
                        function: RuntimeValue::Ptr(function),
                        signal,
                        mask,
                    });
                },
            }
        }
        None
    }

    /// The pending signal that is not blocked which comes next: on Linux
    /// the lowest of those a fault raises synchronously, then the lowest
    /// (kernel `next_signal`).
    fn next_pending(&self, windows: bool) -> Option<usize> {
        let ready = |index: &usize| {
            let signal = i32::try_from(*index).expect("at most 64");
            self.pending[*index] != 0 && self.blocked & bit(signal) == 0
        };
        let synchronous = |index: &usize| {
            let signal = i32::try_from(*index).expect("at most 64");
            !windows && SYNCHRONOUS & bit(signal) != 0
        };
        (1..=SIGNALS)
            .filter(synchronous)
            .find(ready)
            .or_else(|| (1..=SIGNALS).find(ready))
    }

    /// The signal mask, which Linux has.
    pub(super) fn mask(&self, target: Target) -> Option<u64> {
        (!windows(target)).then_some(self.blocked)
    }

    /// Replaces the signal mask, as a handler's return and `siglongjmp` do.
    pub(super) const fn set_mask(&mut self, mask: u64) {
        self.blocked = mask;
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
    /// signal that has none to set, or for `SIG_ERR` as the handler in
    /// glibc.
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
        // glibc's `signal` refuses `SIG_ERR` as a handler; musl and the
        // Universal CRT install it as any other address.
        let refused = self.target == Target::LinuxGnu
            && function
                == Pointer {
                    address:    SIG_ERR,
                    provenance: None,
                };
        let Some(index) =
            index(signal, self.target).filter(|_| settable(signal, self.target) && !refused)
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
            self.signals.pending[index] = 0;
        }
        let slot = slot(signal, self.target);
        let old = std::mem::replace(&mut self.signals.dispositions[slot], new);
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

/// Where the disposition of `signal` is kept: the Universal CRT has one
/// for `SIGABRT` and `SIGABRT_COMPAT` (ucrt `misc/signal.cpp`,
/// `get_global_action_nolock`), and the handler receives the number raised.
fn slot(signal: i32, target: Target) -> usize {
    let signal = if windows(target) && signal == SIGABRT {
        WINDOWS_SIGABRT
    } else {
        signal
    };
    usize::try_from(signal).expect("a signal the target has")
}

/// Whether `signal` may be given a disposition: not `SIGKILL` or
/// `SIGSTOP`, which the kernel refuses, nor the real-time signals the C
/// library keeps for its threads: 32 and 33 in glibc, 32 to 34 in musl
/// (`sigaction`), which answer `EINVAL` themselves.
fn settable(signal: i32, target: Target) -> bool {
    match target {
        | Target::LinuxGnu => !matches!(signal, 9 | 19 | 32 | 33),
        | Target::WindowsGnu | Target::WindowsMsvc => true,
        | _ => !matches!(signal, 9 | 19 | 32..=34),
    }
}

/// The bit of `signal`, from 1 to 64, in a signal mask.
const fn bit(signal: i32) -> u64 {
    1 << (signal - 1)
}

const fn windows(target: Target) -> bool {
    matches!(target, Target::WindowsGnu | Target::WindowsMsvc)
}
