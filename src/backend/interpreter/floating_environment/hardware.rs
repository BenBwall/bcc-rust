//! The host processor's SSE and x87 units in the program's environment.
//! Each operation is one `asm!` block: it saves the host's MXCSR or x87
//! control word, loads the program's mode with every exception masked and
//! no flag set, runs the instruction, stores the status, and restores the
//! host's register, so the instruction rounds in the program's mode and
//! reports exactly the flags it raised, while nothing else ever runs in
//! that mode. x87 operations run at the 64-bit precision glibc's default
//! control word sets, with the stack empty on entry and exit, as the
//! calling convention wants it.
//! Intel SDM vol. 1, §10.2.3 (MXCSR) and §8.1.5 (x87 control word).

use core::arch::asm;

use super::super::value::RuntimeValue;
use crate::{
    ir::{
        Opcode,
        Type,
    },
    x87::X87,
};

/// MXCSR with every exception masked, no flag set and rounding `mode`.
const fn mxcsr(mode: u8) -> u32 {
    0x1F80 | (mode as u32 & 3) << 13
}

/// The x87 control word with every exception masked, 64-bit precision and
/// rounding `mode`, as glibc's `fesetround` leaves it.
const fn control_word(mode: u8) -> u16 {
    0x037F | (mode as u16 & 3) << 10
}

/// Runs `call` with the program's rounding `mode` in both units and no
/// flag set, and returns its result with the flags it raised in either.
///
/// Rust and LLVM assume the default floating-point environment, in which a
/// C library function LLVM knows, such as `rint`, reads no memory and has
/// no effect, so nothing ties such a call to the two `asm!` blocks that
/// change the mode: an optimized build moved it out of the program's mode
/// (`rint` of 2.5 in `FE_UPWARD` gave 2, without `FE_INEXACT`). The call is
/// kept between them by its data instead. The first block receives the
/// address of `call`, the closure holding everything the call reads, and
/// the second the address of `value`, where its result goes. Neither
/// block is `nomem`, so the compiler must assume the first may rewrite the
/// closure, whose contents the call may therefore read only after it, and
/// that the second reads the result, which must therefore be written
/// before it. Rust's inline assembly guarantees both: a block without
/// `nomem` or `readonly` may read and write any memory its operands point
/// to. The blocks name these operands only in an assembler comment.
///
/// Only what the closure holds is hidden so: a function its code names is
/// known to the optimizer, which may evaluate a call of it on constants at
/// compile time, in the default mode. So `call` calls the host through a
/// function pointer it holds, which after the first block may be any
/// function: the optimizer can neither evaluate nor move a call it cannot
/// identify.
pub(super) fn on_program<T>(mode: u8, call: impl FnOnce() -> T) -> (T, u8) {
    let control = mxcsr(mode);
    let word = control_word(mode);
    let mut saved_csr = 0_u32;
    let mut saved_word = 0_u16;
    let mut call = Some(call);
    // SAFETY: The block reads and writes only the named locals and the
    // two control registers, which it leaves in the program's mode for the
    // call below; the block after the call restores them. It does not touch
    // `call`, whose address it takes only to order the call after it.
    unsafe {
        asm!(
            "# the call reads {call} after this block",
            "stmxcsr dword ptr [{saved_csr}]",
            "fnstcw word ptr [{saved_word}]",
            "ldmxcsr dword ptr [{control}]",
            "fnclex",
            "fldcw word ptr [{word}]",
            call = in(reg) &raw mut call,
            saved_csr = in(reg) &raw mut saved_csr,
            saved_word = in(reg) &raw mut saved_word,
            control = in(reg) &raw const control,
            word = in(reg) &raw const word,
            options(nostack, preserves_flags),
        );
    }
    let value = call.take().map(|call| call());
    let mut status_csr = 0_u32;
    let mut status_word = 0_u16;
    // SAFETY: As above; this restores the host's registers. It does not
    // touch `value`, whose address it takes only to order the call before
    // it.
    unsafe {
        asm!(
            "# the call wrote {value} before this block",
            "stmxcsr dword ptr [{status_csr}]",
            "fnstsw word ptr [{status_word}]",
            "fnclex",
            "ldmxcsr dword ptr [{saved_csr}]",
            "fldcw word ptr [{saved_word}]",
            value = in(reg) &raw const value,
            status_csr = in(reg) &raw mut status_csr,
            status_word = in(reg) &raw mut status_word,
            saved_csr = in(reg) &raw const saved_csr,
            saved_word = in(reg) &raw const saved_word,
            options(nostack, preserves_flags),
        );
    }
    let flags = (status_csr | u32::from(status_word)) & 0x3F;
    (
        value.expect("the call ran between the blocks"),
        u8::try_from(flags).unwrap_or(0),
    )
}

/// One SSE instruction on two operands of type `$ty` in `$mode`.
macro_rules! sse {
    ($name:ident, $ty:ty, $instruction:literal) => {
        fn $name(mode: u8, a: $ty, b: $ty) -> ($ty, u8) {
            let control = mxcsr(mode);
            let mut saved = 0_u32;
            let mut status = 0_u32;
            let mut value = a;
            // SAFETY: The block reads and writes only the named locals and
            // MXCSR, which it restores.
            unsafe {
                asm!(
                    "stmxcsr dword ptr [{saved}]",
                    "ldmxcsr dword ptr [{control}]",
                    concat!($instruction, " {value}, {other}"),
                    "stmxcsr dword ptr [{status}]",
                    "ldmxcsr dword ptr [{saved}]",
                    saved = in(reg) &raw mut saved,
                    control = in(reg) &raw const control,
                    status = in(reg) &raw mut status,
                    value = inout(xmm_reg) value,
                    other = in(xmm_reg) b,
                    options(nostack, preserves_flags),
                );
            }
            (value, u8::try_from(status & 0x3F).unwrap_or(0))
        }
    };
}

sse!(addss, f32, "addss");
sse!(subss, f32, "subss");
sse!(mulss, f32, "mulss");
sse!(divss, f32, "divss");
sse!(addsd, f64, "addsd");
sse!(subsd, f64, "subsd");
sse!(mulsd, f64, "mulsd");
sse!(divsd, f64, "divsd");
sse!(sqrtss, f32, "sqrtss");
sse!(sqrtsd, f64, "sqrtsd");

/// The square root of a `float` or `double` in `mode`.
pub(super) fn sqrt(mode: u8, value: RuntimeValue) -> Option<(RuntimeValue, u8)> {
    Some(match value {
        | RuntimeValue::F32(x) => {
            let (root, flags) = sqrtss(mode, x, x);
            (RuntimeValue::F32(root), flags)
        },
        | RuntimeValue::F64(x) => {
            let (root, flags) = sqrtsd(mode, x, x);
            (RuntimeValue::F64(root), flags)
        },
        | _ => return None,
    })
}

/// `cvtsd2ss`: a `double` rounded to `float` in `mode`.
fn cvtsd2ss(mode: u8, a: f64) -> (f32, u8) {
    let control = mxcsr(mode);
    let mut saved = 0_u32;
    let mut status = 0_u32;
    let value: f32;
    // SAFETY: As in `sse!`.
    unsafe {
        asm!(
            "stmxcsr dword ptr [{saved}]",
            "ldmxcsr dword ptr [{control}]",
            "cvtsd2ss {value}, {other}",
            "stmxcsr dword ptr [{status}]",
            "ldmxcsr dword ptr [{saved}]",
            saved = in(reg) &raw mut saved,
            control = in(reg) &raw const control,
            status = in(reg) &raw mut status,
            value = out(xmm_reg) value,
            other = in(xmm_reg) a,
            options(nostack, preserves_flags),
        );
    }
    (value, u8::try_from(status & 0x3F).unwrap_or(0))
}

/// One x87 arithmetic instruction, `st(0) op= st(1)` with `a` in `st(0)`
/// and `b` in `st(1)`, in `$mode`.
macro_rules! x87 {
    ($name:ident, $instruction:literal) => {
        fn $name(mode: u8, a: X87, b: X87) -> (X87, u8) {
            let word = control_word(mode);
            let mut saved = 0_u16;
            let mut status = 0_u16;
            let left = a.to_bits().to_le_bytes();
            let right = b.to_bits().to_le_bytes();
            let mut result = [0_u8; 16];
            // SAFETY: The block reads the two operands' ten bytes, writes
            // the result's, and leaves the x87 stack empty and the control
            // word as it found it.
            unsafe {
                asm!(
                    "fnstcw word ptr [{saved}]",
                    "fldcw word ptr [{word}]",
                    "fnclex",
                    "fld tbyte ptr [{right}]",
                    "fld tbyte ptr [{left}]",
                    concat!($instruction, " st(0), st(1)"),
                    "fstp tbyte ptr [{result}]",
                    "fstp st(0)",
                    "fnstsw word ptr [{status}]",
                    "fnclex",
                    "fldcw word ptr [{saved}]",
                    saved = in(reg) &raw mut saved,
                    word = in(reg) &raw const word,
                    status = in(reg) &raw mut status,
                    left = in(reg) left.as_ptr(),
                    right = in(reg) right.as_ptr(),
                    result = in(reg) result.as_mut_ptr(),
                    out("st(0)") _,
                    out("st(1)") _,
                    out("st(2)") _,
                    out("st(3)") _,
                    out("st(4)") _,
                    out("st(5)") _,
                    out("st(6)") _,
                    out("st(7)") _,
                    options(nostack, preserves_flags),
                );
            }
            (
                X87::from_bits(u128::from_le_bytes(result)),
                u8::try_from(status & 0x3F).unwrap_or(0),
            )
        }
    };
}

x87!(fadd, "fadd");
x87!(fsub, "fsub");
x87!(fmul, "fmul");
x87!(fdiv, "fdiv");

/// An x87 value stored as a `double` (`fstp qword`) or a `float` (`fstp
/// dword`) in `mode`, with the flags of the rounding.
fn x87_narrow(mode: u8, a: X87, single: bool) -> (RuntimeValue, u8) {
    let word = control_word(mode);
    let mut saved = 0_u16;
    let mut status = 0_u16;
    let value = a.to_bits().to_le_bytes();
    let mut result = [0_u8; 8];
    if single {
        // SAFETY: As in `x87!`.
        unsafe {
            asm!(
                "fnstcw word ptr [{saved}]",
                "fldcw word ptr [{word}]",
                "fnclex",
                "fld tbyte ptr [{value}]",
                "fstp dword ptr [{result}]",
                "fnstsw word ptr [{status}]",
                "fnclex",
                "fldcw word ptr [{saved}]",
                saved = in(reg) &raw mut saved,
                word = in(reg) &raw const word,
                status = in(reg) &raw mut status,
                value = in(reg) value.as_ptr(),
                result = in(reg) result.as_mut_ptr(),
                out("st(0)") _,
                out("st(1)") _,
                out("st(2)") _,
                out("st(3)") _,
                out("st(4)") _,
                out("st(5)") _,
                out("st(6)") _,
                out("st(7)") _,
                options(nostack, preserves_flags),
            );
        }
    } else {
        // SAFETY: As in `x87!`.
        unsafe {
            asm!(
                "fnstcw word ptr [{saved}]",
                "fldcw word ptr [{word}]",
                "fnclex",
                "fld tbyte ptr [{value}]",
                "fstp qword ptr [{result}]",
                "fnstsw word ptr [{status}]",
                "fnclex",
                "fldcw word ptr [{saved}]",
                saved = in(reg) &raw mut saved,
                word = in(reg) &raw const word,
                status = in(reg) &raw mut status,
                value = in(reg) value.as_ptr(),
                result = in(reg) result.as_mut_ptr(),
                out("st(0)") _,
                out("st(1)") _,
                out("st(2)") _,
                out("st(3)") _,
                out("st(4)") _,
                out("st(5)") _,
                out("st(6)") _,
                out("st(7)") _,
                options(nostack, preserves_flags),
            );
        }
    }
    let flags = u8::try_from(status & 0x3F).unwrap_or(0);
    let value = if single {
        let mut bytes = [0; 4];
        bytes.copy_from_slice(&result[..4]);
        RuntimeValue::F32(f32::from_le_bytes(bytes))
    } else {
        RuntimeValue::F64(f64::from_le_bytes(result))
    };
    (value, flags)
}

/// `fadd` through `fdiv` of two `float`, `double` or x87 operands in
/// `mode`; `None` for another operation or type.
pub(super) fn binary(
    mode: u8,
    opcode: Opcode,
    a: RuntimeValue,
    b: RuntimeValue,
) -> Option<(RuntimeValue, u8)> {
    Some(match (a, b) {
        | (RuntimeValue::F32(a), RuntimeValue::F32(b)) => {
            let (value, flags) = match opcode {
                | Opcode::Fadd => addss(mode, a, b),
                | Opcode::Fsub => subss(mode, a, b),
                | Opcode::Fmul => mulss(mode, a, b),
                | Opcode::Fdiv => divss(mode, a, b),
                | _ => return None,
            };
            (RuntimeValue::F32(value), flags)
        },
        | (RuntimeValue::F64(a), RuntimeValue::F64(b)) => {
            let (value, flags) = match opcode {
                | Opcode::Fadd => addsd(mode, a, b),
                | Opcode::Fsub => subsd(mode, a, b),
                | Opcode::Fmul => mulsd(mode, a, b),
                | Opcode::Fdiv => divsd(mode, a, b),
                | _ => return None,
            };
            (RuntimeValue::F64(value), flags)
        },
        | (RuntimeValue::F80(a), RuntimeValue::F80(b)) => {
            let (value, flags) = match opcode {
                | Opcode::Fadd => fadd(mode, a, b),
                | Opcode::Fsub => fsub(mode, a, b),
                | Opcode::Fmul => fmul(mode, a, b),
                | Opcode::Fdiv => fdiv(mode, a, b),
                | _ => return None,
            };
            (RuntimeValue::F80(value), flags)
        },
        | _ => return None,
    })
}

/// `fptrunc` of `a` to `to` in `mode`: `double` to `float`, and x87 to
/// either; `None` for another conversion.
pub(super) fn narrow(mode: u8, to: Type, a: RuntimeValue) -> Option<(RuntimeValue, u8)> {
    Some(match (a, to) {
        | (RuntimeValue::F64(a), Type::F32) => {
            let (value, flags) = cvtsd2ss(mode, a);
            (RuntimeValue::F32(value), flags)
        },
        | (RuntimeValue::F80(a), Type::F32) => x87_narrow(mode, a, true),
        | (RuntimeValue::F80(a), Type::F64) => x87_narrow(mode, a, false),
        | _ => return None,
    })
}
