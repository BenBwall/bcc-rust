//! The program's binary floating environment: its rounding mode and its
//! exception flags, which `<fenv.h>`'s functions read and set
//! (`host/fenv.rs`).
//!
//! The interpreter keeps the environment only for a program that can see
//! it: a module whose floating environment is accessible (`#pragma STDC
//! FENV_ACCESS ON`, `-frounding-math`, `-ftrapping-math` given,
//! `-fsignaling-nans`) or that calls one of `<fenv.h>`'s functions. For
//! such a program, while it runs ([`Session`]), every `float`, `double`
//! and x87 `long double` operation runs on the host processor's own unit
//! with the program's mode and the program's flags installed, and the
//! flags it raises are collected (`hardware.rs`): one `asm!` block loads
//! the program's control register, runs the instruction, stores the
//! status and restores the host's control register, so no other code of
//! the compiler or interpreter ever runs in the program's mode, and the
//! results are the processor's own, bit for bit and flag for flag as the
//! native back end's code computes them. Conversions the processor has no
//! instruction for (128-bit integers, unsigned 64-bit integers to `float`
//! and `double`) round in software in the program's mode
//! (`software.rs`), as libgcc's soft-float routines do. Calls of the host's
//! `float` and `double` math functions run with the program's mode and
//! flags installed too (`host/math.rs`), so they give glibc's results in
//! each mode, with glibc's flags.
//!
//! What the interpreter cannot compute in another mode it refuses by name
//! in a mode other than to nearest: `__float128`, `_Float16` and `__bf16`
//! arithmetic and conversions, whose software models round to nearest
//! only, and the x87 `long double` math functions, which compute glibc's
//! algorithms on the x87 model. Their flags are not modelled either: after
//! one runs, reading the flags (`fetestexcept`, `fegetexceptflag`,
//! `fegetenv`, ...) stops the program by name until the program clears
//! or replaces them.
//!
//! On a host without the x86-64 processor's units (and in the explorer's
//! WebAssembly build) the environment is not kept, and the program's
//! `<fenv.h>` calls stop it by name, as before.
//!
//! C99: §7.6, pp. 186-195; PDF pp. 198-207; §F.7, pp. 448-451; PDF
//! pp. 460-463.

// The processor's units, and the conversions done in software
#[cfg(all(target_arch = "x86_64", feature = "native"))]
mod hardware;
mod software;

#[cfg(all(target_arch = "x86_64", feature = "native"))]
use hardware as unit;

/// Without the processor's units the environment is never kept
/// ([`supported`]), so nothing reaches these.
#[cfg(not(all(target_arch = "x86_64", feature = "native")))]
mod unit {
    use super::{
        RuntimeValue,
        Type,
    };
    use crate::ir::Opcode;

    pub(super) fn on_program<T>(_: u8, call: impl FnOnce() -> T) -> (T, u8) {
        (call(), 0)
    }

    pub(super) const fn binary(
        _: u8,
        _: Opcode,
        _: RuntimeValue,
        _: RuntimeValue,
    ) -> Option<(RuntimeValue, u8)> {
        None
    }

    pub(super) const fn narrow(_: u8, _: Type, _: RuntimeValue) -> Option<(RuntimeValue, u8)> {
        None
    }

    pub(super) const fn sqrt(_: u8, _: RuntimeValue) -> Option<(RuntimeValue, u8)> {
        None
    }
}

use std::cell::Cell;

use super::{
    trap::{
        Fault,
        Unsupported,
    },
    value::RuntimeValue,
};
use crate::{
    float_parsing::{
        RoundingScope,
        SoftRounding,
    },
    ir::{
        Module,
        Opcode,
        Type,
    },
    x87::X87,
};

/// The program's environment, while a [`Session`] keeps it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct State {
    /// The x86 rounding control: 0 to nearest, 1 downward, 2 upward, 3
    /// toward zero, as glibc's `FE_TONEAREST` ... `FE_TOWARDZERO` shifted
    /// right by 10.
    pub(crate) rounding: u8,
    /// The exception flags in x86's order: invalid (1), division by zero
    /// (4), overflow (8), underflow (16) and inexact (32).
    pub(crate) flags:    u8,
    /// The last operation since the flags were last cleared or set whose
    /// flags the interpreter does not model.
    pub(crate) unknown:  Option<&'static str>,
}

/// The exception flags glibc's `FE_ALL_EXCEPT` names.
pub(crate) const ALL_EXCEPT: u8 = 0x3D;

/// The default environment: to nearest, no flags.
const DEFAULT: State = State {
    rounding: 0,
    flags:    0,
    unknown:  None,
};

std::thread_local! {
    /// The running program's environment, if it is kept.
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
}

/// Keeps the program's environment while the interpreter runs it, and
/// drops it when the program ends, however it ends.
pub(crate) struct Session {
    previous: Option<State>,
}

impl Session {
    /// Starts keeping the environment of `module`'s program if it can see
    /// it and the host can compute in it.
    pub(crate) fn start(module: &Module<'_>) -> Self {
        let kept = supported() && observes(module);
        Self {
            previous: STATE.replace(kept.then_some(DEFAULT)),
        }
    }
}

impl Session {
    /// Keeps `state` as the environment on this thread until dropped, for
    /// tests.
    #[cfg(test)]
    pub(crate) fn kept(state: State) -> Self {
        Self {
            previous: STATE.replace(Some(state)),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        STATE.set(self.previous);
    }
}

/// Whether the host computes in the program's environment: an x86-64
/// processor, with the native build's runtime.
const fn supported() -> bool {
    cfg!(all(target_arch = "x86_64", feature = "native"))
}

/// Whether this host keeps a program's environment at all; elsewhere the
/// `<fenv.h>` functions and constant rounding modes stop the program by
/// name, saying so, and every operation runs to nearest without flags,
/// whatever the host's own registers hold (the compiler installs the
/// default environment, `util/host_floating.rs`, on x86-64, the only
/// host with registers it could inherit).
pub(crate) const fn host_keeps_environment() -> bool {
    supported()
}

/// Whether `module`'s program can see its floating environment.
fn observes(module: &Module<'_>) -> bool {
    module.floating_environment_access()
        || module.functions().any(|(_, function)| {
            function.body.is_none() && super::host::FLOATING_ENVIRONMENT.contains(&function.name)
        })
}

/// The program's environment, if it is kept.
pub(crate) fn current() -> Option<State> {
    STATE.get()
}

/// Replaces the kept environment.
pub(crate) fn set(state: State) {
    if STATE.get().is_some() {
        STATE.set(Some(state));
    }
}

/// Enters a signal handler: returns the interrupted code's environment and
/// installs the initial one (MXCSR `0x1F80` and the x87 control word
/// `0x37F` on Linux: to nearest, no flag), or `None` where the
/// environment is not kept.
/// Linux: `arch/x86/kernel/signal.c` (`fpu__clear_user_states`).
pub(crate) fn enter_signal_handler() -> Option<State> {
    let interrupted = STATE.get()?;
    STATE.set(Some(DEFAULT));
    Some(interrupted)
}

/// Returns from a signal handler: restores the interrupted code's
/// environment `interrupted`, as `sigreturn` does.
pub(crate) fn leave_signal_handler(interrupted: Option<State>) {
    if let Some(state) = interrupted {
        set(state);
    }
}

/// The current rounding mode as `FLT_ROUNDS` gives it: 0 toward zero, 1
/// to nearest, 2 upward, 3 downward; to nearest where the environment is
/// not kept, as nothing can have changed it.
/// C99: §5.2.4.2.2 paragraph 7, p. 24; PDF p. 36.
pub(crate) fn flt_rounds() -> u8 {
    match STATE.get().map_or(0, |state| state.rounding) {
        | 0 => 1,
        | 1 => 3,
        | 2 => 2,
        | _ => 0,
    }
}

/// Installs the rounding mode `mode`, numbered as [`flt_rounds`] numbers
/// it, as `set_rounding` does (a constant rounding mode's bracket,
/// `lowering/static_rounding.rs`). Where the environment is not kept (a
/// host other than x86-64, such as the explorer's WebAssembly build) only
/// to nearest can be installed; another mode stops the program by name.
/// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
pub(crate) fn set_flt_rounds(mode: u128) -> Result<(), Fault> {
    let rounding = match mode {
        | 0 => 3,
        | 1 => 0,
        | 2 => 2,
        | 3 => 1,
        | _ => return Err(Fault::Unsupported(Unsupported::ConstantRounding)),
    };
    match STATE.get() {
        | Some(mut state) => {
            state.rounding = rounding;
            STATE.set(Some(state));
            Ok(())
        },
        | None if rounding == 0 => Ok(()),
        | None => Err(Fault::Unsupported(Unsupported::ConstantRounding)),
    }
}

/// Raises "invalid" for `value` if it is a signaling NaN, as glibc's
/// `printf` does when it tests the value it formats.
pub(crate) fn raise_for_signaling(value: RuntimeValue) {
    if STATE.get().is_some() && classify(value) == Some(Kind::Signaling) {
        raise(1);
    }
}

/// Raises `flags` in the kept environment.
pub(crate) fn raise(flags: u8) {
    if let Some(mut state) = STATE.get()
        && flags & ALL_EXCEPT != 0
    {
        state.flags |= flags & ALL_EXCEPT;
        STATE.set(Some(state));
    }
}

/// Notes that `operation` ran, whose flags the interpreter does not model,
/// and refuses it in a mode other than to nearest, which its model does
/// not compute in.
pub(crate) fn unmodelled(operation: &'static str) -> Result<(), Fault> {
    let Some(mut state) = STATE.get() else {
        return Ok(());
    };
    state.unknown = Some(operation);
    STATE.set(Some(state));
    if state.rounding == 0 {
        Ok(())
    } else {
        Err(Fault::Unsupported(Unsupported::RoundingMode(operation)))
    }
}

/// The program's mode for an operation on values of `ty` that the
/// interpreter computes in software (`__float128`, `_Float16` and
/// `__bf16`, whose binary128 and x87 rounding cores take the direction
/// the software floating library installs): installed until the value is
/// dropped, where the mode is not to nearest. The operation's flags are
/// not modelled, which reading them afterwards refuses ([`unmodelled`]).
/// libgcc's soft-float routines, which compiled code calls, read the mode
/// from MXCSR (`FP_INIT_ROUNDMODE` in `config/i386/sfp-machine.h`).
/// C99: §7.6.3, pp. 193-194; PDF pp. 205-206.
pub(crate) fn type_rounding(ty: Type) -> Option<RoundingScope> {
    match ty {
        | Type::F128 => modelled("__float128 arithmetic"),
        | Type::F16 | Type::BF16 => modelled("_Float16 and __bf16 conversions"),
        | _ => None,
    }
}

/// [`type_rounding`] for a conversion from `from` to `to` that involves
/// `__float128`, `_Float16` or `__bf16`, in either direction.
pub(crate) fn conversion_rounding(opcode: Opcode, from: Type, to: Type) -> Option<RoundingScope> {
    if !from.is_float() && !to.is_float() || opcode == Opcode::Bitcast {
        return None;
    }
    if to == Type::F128 || from == Type::F128 {
        return modelled("a __float128 conversion");
    }
    if [from, to]
        .iter()
        .any(|ty| matches!(ty, Type::F16 | Type::BF16))
    {
        return modelled("a _Float16 or __bf16 conversion");
    }
    None
}

/// Notes that `operation` ran, whose flags the interpreter does not model,
/// and installs the program's mode for the software model that computes it
/// in, unless that is to nearest.
pub(crate) fn modelled(operation: &'static str) -> Option<RoundingScope> {
    let mut state = STATE.get()?;
    state.unknown = Some(operation);
    STATE.set(Some(state));
    Some(RoundingScope::install(match state.rounding {
        | 0 => return None,
        | 1 => SoftRounding::Downward,
        | 2 => SoftRounding::Upward,
        | _ => SoftRounding::TowardZero,
    }))
}

/// The x86 rounding control of the kept environment's mode, 0 to nearest
/// where none is kept.
pub(crate) fn rounding_control() -> u8 {
    STATE.get().map_or(0, |state| state.rounding)
}

/// Runs `call`, a call of the host's C library, in the program's
/// environment: with its mode, and with the flags the call raises added to
/// the program's. `call` must reach the host through a function pointer it
/// holds, not one its code names, so that the optimizer cannot evaluate the
/// call outside the mode (`hardware::on_program`).
pub(crate) fn on_program<T>(call: impl FnOnce() -> T) -> T {
    let Some(state) = STATE.get() else {
        return call();
    };
    let (value, flags) = unit::on_program(state.rounding, call);
    raise(flags);
    value
}

/// `fadd` through `fdiv` of `float`, `double` and x87 values in the kept
/// environment; `None` when it is not kept or for another operation, which
/// [`super::arithmetic::float_binary`] computes as before.
pub(crate) fn binary(opcode: Opcode, a: RuntimeValue, b: RuntimeValue) -> Option<RuntimeValue> {
    let state = STATE.get()?;
    if opcode == Opcode::Frem {
        // `fmod` is exact; it raises "invalid" for an infinite dividend or
        // a zero divisor, and for a signaling NaN (C99 §F.9.7.1).
        raise(remainder_flags(a, b));
        return None;
    }
    let (value, flags) = unit::binary(state.rounding, opcode, a, b)?;
    raise(flags);
    Some(value)
}

/// The square root of a `float` or `double` in the kept environment, as
/// `sqrtss` and `sqrtsd` round it; `None` when it is not kept.
pub(crate) fn sqrt(value: RuntimeValue) -> Option<RuntimeValue> {
    let state = STATE.get()?;
    let (value, flags) = unit::sqrt(state.rounding, value)?;
    raise(flags);
    Some(value)
}

/// A comparison of `a` with `b` of type `ty`, whose `result` the caller
/// computes, raising its flags: "invalid" for a NaN
/// operand if it is `signaling` (C's relational operators), and for a
/// signaling NaN (or an x87 encoding the processor refuses) in any case.
/// C99: §F.3 paragraph 1, pp. 445-447; PDF pp. 457-459; §7.12.14
/// paragraph 1, p. 240; PDF p. 252.
pub(crate) fn compare(
    signaling: bool,
    ty: Type,
    [a, b]: [RuntimeValue; 2],
    result: impl FnOnce(RuntimeValue, RuntimeValue) -> RuntimeValue,
) -> RuntimeValue {
    // A comparison rounds nothing; only its flags go unmodelled.
    drop(type_rounding(ty));
    if STATE.get().is_some() {
        compare_flags(signaling, a, b);
    }
    result(a, b)
}

/// The flags of a comparison of `a` with `b`; see [`compare`].
fn compare_flags(signaling: bool, a: RuntimeValue, b: RuntimeValue) {
    let invalid = [a, b].into_iter().any(|value| match classify(value) {
        | Some(Kind::Quiet) => signaling,
        | Some(Kind::Signaling) => true,
        | _ => false,
    });
    raise(u8::from(invalid));
}

/// A conversion in the kept environment; `None` when it is not kept or for
/// a conversion [`super::arithmetic::convert`] computes as before, raising
/// its flags here.
pub(crate) fn convert(
    opcode: Opcode,
    from: Type,
    to: Type,
    a: RuntimeValue,
) -> Option<RuntimeValue> {
    let state = STATE.get()?;
    match opcode {
        | Opcode::Fptosi | Opcode::Fptoui => {
            raise(software::truncation_flags(a));
            None
        },
        | Opcode::Fpext if matches!(classify(a), Some(Kind::Signaling)) => {
            raise(1);
            None
        },
        | Opcode::Sitofp | Opcode::Uitofp => {
            let RuntimeValue::Int(bits) = a else {
                return None;
            };
            let signed = opcode == Opcode::Sitofp;
            let value = if signed {
                super::arithmetic::sext(from, bits)
            } else {
                bits.cast_signed()
            };
            let (negative, magnitude) = if signed {
                (value < 0, value.unsigned_abs())
            } else {
                (false, bits)
            };
            let (converted, flags) =
                software::from_integer(state.rounding, negative, magnitude, to)?;
            raise(flags);
            Some(converted)
        },
        | Opcode::Fptrunc => {
            let (value, flags) = unit::narrow(state.rounding, to, a)?;
            raise(flags);
            Some(value)
        },
        | _ => None,
    }
}

/// What kind of value a floating operand is, for its flags.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Infinite,
    Zero,
    Quiet,
    /// A signaling NaN, or an x87 encoding the processor refuses.
    Signaling,
}

/// The kind of a `float`, `double` or x87 operand; `None` for any other.
fn classify(value: RuntimeValue) -> Option<Kind> {
    let ieee = |bits: u64, exponent_bits: u32, fraction_bits: u32| {
        let all = (1 << exponent_bits) - 1;
        let exponent = (bits >> fraction_bits) & all;
        let fraction = bits & ((1 << fraction_bits) - 1);
        let quiet = 1 << (fraction_bits - 1);
        match (exponent, fraction) {
            | (0, 0) => Kind::Zero,
            | (e, 0) if e == all => Kind::Infinite,
            | (e, f) if e == all && f & quiet != 0 => Kind::Quiet,
            | (e, _) if e == all => Kind::Signaling,
            | _ => Kind::Number,
        }
    };
    Some(match value {
        | RuntimeValue::F32(value) => ieee(u64::from(value.to_bits()), 8, 23),
        | RuntimeValue::F64(value) => ieee(value.to_bits(), 11, 52),
        | RuntimeValue::F80(value) => x87_kind(value),
        | _ => return None,
    })
}

/// The kind of an x87 value.
fn x87_kind(value: X87) -> Kind {
    use crate::x87::Class;
    match value.class() {
        | Class::Zero => Kind::Zero,
        | Class::Finite { .. } => Kind::Number,
        | Class::Infinite => Kind::Infinite,
        | Class::Nan { signaling: false } => Kind::Quiet,
        | Class::Nan { signaling: true } | Class::Unsupported => Kind::Signaling,
    }
}

/// The flags of `fmod (a, b)`: "invalid" for an infinite dividend or a
/// zero divisor that is no NaN, and for a signaling NaN.
fn remainder_flags(a: RuntimeValue, b: RuntimeValue) -> u8 {
    match (classify(a), classify(b)) {
        | (Some(Kind::Signaling), _) | (_, Some(Kind::Signaling)) => 1,
        | (Some(Kind::Quiet), _) | (_, Some(Kind::Quiet)) => 0,
        | (Some(Kind::Infinite), _) | (_, Some(Kind::Zero)) => 1,
        | _ => 0,
    }
}

#[cfg(test)]
mod tests;
