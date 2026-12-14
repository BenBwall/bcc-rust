//! `<fenv.h>`'s binary functions over the program's environment
//! (`floating_environment.rs`), with glibc's x86-64 constants and layouts:
//! the modes `FE_TONEAREST` (0), `FE_DOWNWARD` (0x400), `FE_UPWARD`
//! (0x800) and `FE_TOWARDZERO` (0xC00); the flags `FE_INVALID` (1),
//! `FE_DIVBYZERO` (4), `FE_OVERFLOW` (8), `FE_UNDERFLOW` (0x10) and
//! `FE_INEXACT` (0x20); `fexcept_t` an `unsigned short`; `fenv_t` the x87
//! environment `fnstenv` stores (28 bytes) followed by MXCSR, 32 bytes;
//! `femode_t` the x87 control word, two reserved bytes and MXCSR; and
//! `FE_DFL_ENV` and `FE_DFL_MODE` the pointer `-1`. The x87 unit and SSE
//! share one mode and one set of flags here, as every function of glibc's
//! sets both and reads their union. A program that asks for a floating
//! exception to trap (`feenableexcept`, `FE_NOMASK_ENV`, an environment
//! with an exception unmasked) stops by name: the trap would raise
//! `SIGFPE`.
//!
//! C99: §7.6.2-§7.6.4, pp. 190-195; PDF pp. 202-207. C23 (N3220):
//! §7.6.4.4-§7.6.4.5 (`fesetexcept`, `fetestexceptflag`), §7.6.6.1 and
//! §7.6.6.5 (`fegetmode`, `fesetmode`). glibc: `sysdeps/x86/fpu/bits/fenv.h`
//! and `sysdeps/x86_64/fpu/fesetenv.c`.

use super::{
    Fault,
    HostCall,
    HostReturn,
    Memory,
    RuntimeValue,
    Type,
    UbKind,
    Unsupported,
};
use crate::{
    backend::interpreter::floating_environment::{
        self,
        ALL_EXCEPT,
        State,
    },
    ir::Align,
};

/// The size of glibc's x86-64 `fenv_t`.
const ENVIRONMENT_BYTES: u64 = 32;
/// Where `fenv_t` keeps the x87 control word, the x87 status word and
/// MXCSR.
const CONTROL: u64 = 0;
const STATUS: u64 = 4;
const TAGS: u64 = 8;
const MXCSR: u64 = 28;
/// Where `femode_t` keeps MXCSR.
const MODE_MXCSR: u64 = 4;

/// Runs the `<fenv.h>` function `call` names in the kept environment;
/// `None` for another function.
pub(super) fn call(
    call: HostCall<'_>,
    memory: &mut Memory<'_>,
) -> Option<Result<HostReturn, Fault>> {
    let state = floating_environment::current()?;
    Some(run(call, memory, state).map(|value| {
        HostReturn::Value(Some(RuntimeValue::int(
            Type::I32,
            u128::from(value.cast_unsigned()),
        )))
    }))
}

fn run(call: HostCall<'_>, memory: &mut Memory<'_>, mut state: State) -> Result<i32, Fault> {
    let integer = |index: usize| -> Result<u8, Fault> {
        let value = call
            .args
            .get(index)
            .ok_or(Fault::from(UbKind::SignatureMismatch))?
            .as_int()
            .ok_or(Fault::from(UbKind::PoisonInHostCall))?;
        // Only the flag bits count, as glibc masks with `FE_ALL_EXCEPT`.
        Ok(u8::try_from(value & u128::from(ALL_EXCEPT)).unwrap_or(0))
    };
    let pointer = |index: usize| -> Result<RuntimeValue, Fault> {
        match call.args.get(index) {
            | Some(&value @ RuntimeValue::Ptr(_)) => Ok(value),
            | Some(RuntimeValue::Poison) => Err(UbKind::PoisonInHostCall.into()),
            | _ => Err(UbKind::SignatureMismatch.into()),
        }
    };
    let known = |state: State| match state.unknown {
        | Some(operation) => Err(Fault::Unsupported(Unsupported::UnknownFlags(operation))),
        | None => Ok(state.flags),
    };
    match call.name {
        | "feclearexcept" => {
            let excepts = integer(0)?;
            state.flags &= !excepts;
            if excepts == ALL_EXCEPT {
                state.unknown = None;
            }
        },
        | "fetestexcept" => return Ok(i32::from(known(state)? & integer(0)?)),
        | "feraiseexcept" | "fesetexcept" => state.flags |= integer(0)?,
        | "fegetexceptflag" => {
            let flags = known(state)? & integer(1)?;
            memory.store(
                Type::I16,
                RuntimeValue::int(Type::I16, u128::from(flags)),
                pointer(0)?,
                Align::from_bytes(2).expect("a power of two"),
            )?;
            return Ok(0);
        },
        | "fesetexceptflag" => {
            let excepts = integer(1)?;
            let saved = u8::try_from(load(memory, Type::I16, pointer(0)?, 0)? & 0xFF).unwrap_or(0);
            state.flags = (state.flags & !excepts) | (saved & excepts);
            if excepts == ALL_EXCEPT {
                state.unknown = None;
            }
        },
        | "fetestexceptflag" => {
            let saved = u8::try_from(load(memory, Type::I16, pointer(0)?, 0)? & 0xFF).unwrap_or(0);
            return Ok(i32::from(saved & integer(1)?));
        },
        | "fegetround" => return Ok(i32::from(state.rounding) << 10),
        | "fesetround" => {
            let mode = call
                .args
                .first()
                .and_then(|value| value.as_int())
                .ok_or(Fault::from(UbKind::PoisonInHostCall))?;
            // glibc refuses anything but the four modes, and changes
            // nothing then.
            if mode & !0xC00 != 0 {
                return Ok(1);
            }
            state.rounding = u8::try_from(mode >> 10).unwrap_or(0);
        },
        | "fegetenv" | "feholdexcept" => {
            let flags = known(state)?;
            store_environment(memory, pointer(0)?, state.rounding, flags)?;
            if call.name == "feholdexcept" {
                state.flags = 0;
            }
        },
        | "fesetenv" | "feupdateenv" => {
            let raised = state.flags;
            let unknown = state.unknown;
            state = load_environment(memory, pointer(0)?)?;
            if call.name == "feupdateenv" {
                state.flags |= raised;
                state.unknown = unknown;
            }
        },
        | "fegetmode" => {
            let address = pointer(0)?;
            let control = 0x037F | u128::from(state.rounding) << 10;
            memory.store(
                Type::I16,
                RuntimeValue::int(Type::I16, control),
                address,
                Align::from_bytes(2).expect("a power of two"),
            )?;
            store_at(
                memory,
                address,
                MODE_MXCSR,
                Type::I32,
                u128::from(0x1F80 | u32::from(state.rounding) << 13 | u32::from(state.flags)),
            )?;
            return Ok(0);
        },
        | "fesetmode" => {
            let address = pointer(0)?;
            state.rounding = if is_default(address) {
                0
            } else {
                let mxcsr = load(memory, Type::I32, address, MODE_MXCSR)?;
                let control = load(memory, Type::I16, address, 0)?;
                if mxcsr & 0x1F80 != 0x1F80 || control & 0x3F != 0x3F {
                    return Err(Fault::Unsupported(Unsupported::FloatingTrap));
                }
                u8::try_from((mxcsr >> 13) & 3).unwrap_or(0)
            };
        },
        // No exception traps: none is enabled, and enabling one would raise
        // `SIGFPE`.
        | "fegetexcept" | "fedisableexcept" => return Ok(0),
        | "feenableexcept" => {
            if integer(0)? != 0 {
                return Err(Fault::Unsupported(Unsupported::FloatingTrap));
            }
            return Ok(0);
        },
        | _ =>
            return Err(Fault::Unsupported(Unsupported::FloatingEnvironment(
                super::FLOATING_ENVIRONMENT
                    .iter()
                    .position(|name| *name == call.name)
                    .and_then(|index| u8::try_from(index).ok())
                    .unwrap_or(0),
            ))),
    }
    floating_environment::set(state);
    Ok(0)
}

/// Whether `address` is `FE_DFL_ENV` or `FE_DFL_MODE`, the pointer `-1`.
fn is_default(address: RuntimeValue) -> bool {
    matches!(address, RuntimeValue::Ptr(pointer) if pointer.address == u64::MAX)
}

/// Writes glibc's `fenv_t` for `rounding` and `flags` through `address`:
/// the x87 control word with every exception masked and 64-bit precision,
/// the status word holding the flags, every register tagged empty, and
/// MXCSR with every exception masked and the flags.
fn store_environment(
    memory: &mut Memory<'_>,
    address: RuntimeValue,
    rounding: u8,
    flags: u8,
) -> Result<(), Fault> {
    for offset in (0..ENVIRONMENT_BYTES).step_by(4) {
        store_at(memory, address, offset, Type::I32, 0)?;
    }
    store_at(
        memory,
        address,
        CONTROL,
        Type::I16,
        0x037F | u128::from(rounding) << 10,
    )?;
    store_at(memory, address, STATUS, Type::I16, u128::from(flags))?;
    store_at(memory, address, TAGS, Type::I16, 0xFFFF)?;
    store_at(
        memory,
        address,
        MXCSR,
        Type::I32,
        u128::from(0x1F80 | u32::from(rounding) << 13 | u32::from(flags)),
    )
}

/// Reads glibc's `fenv_t` through `address`, `FE_DFL_ENV` included: its
/// mode (MXCSR's, which glibc's `fesetround` keeps equal to the x87
/// one's) and the union of its flags. An environment with an exception
/// unmasked would trap.
fn load_environment(memory: &Memory<'_>, address: RuntimeValue) -> Result<State, Fault> {
    if is_default(address) {
        return Ok(State {
            rounding: 0,
            flags:    0,
            unknown:  None,
        });
    }
    if matches!(address, RuntimeValue::Ptr(pointer) if pointer.address == u64::MAX - 1) {
        return Err(Fault::Unsupported(Unsupported::FloatingTrap));
    }
    let control = load(memory, Type::I16, address, CONTROL)?;
    let status = load(memory, Type::I16, address, STATUS)?;
    let mxcsr = load(memory, Type::I32, address, MXCSR)?;
    if control & 0x3D != 0x3D || mxcsr & 0x1E80 != 0x1E80 {
        return Err(Fault::Unsupported(Unsupported::FloatingTrap));
    }
    Ok(State {
        rounding: u8::try_from((mxcsr >> 13) & 3).unwrap_or(0),
        flags:    u8::try_from((status | mxcsr) & u32::from(ALL_EXCEPT)).unwrap_or(0),
        unknown:  None,
    })
}

/// The integer of type `ty` `offset` bytes past `address`.
fn load(memory: &Memory<'_>, ty: Type, address: RuntimeValue, offset: u64) -> Result<u32, Fault> {
    let address = memory.ptr_add(
        address,
        RuntimeValue::int(Type::I64, u128::from(offset)),
        true,
    );
    let value = memory
        .load(ty, address, Align::BYTE)?
        .as_int()
        .ok_or(Fault::from(UbKind::PoisonInHostCall))?;
    Ok(u32::try_from(value).unwrap_or(0))
}

/// Stores the integer `value` of type `ty` `offset` bytes past `address`.
fn store_at(
    memory: &mut Memory<'_>,
    address: RuntimeValue,
    offset: u64,
    ty: Type,
    value: u128,
) -> Result<(), Fault> {
    let address = memory.ptr_add(
        address,
        RuntimeValue::int(Type::I64, u128::from(offset)),
        true,
    );
    memory.store(ty, RuntimeValue::int(ty, value), address, Align::BYTE)
}
