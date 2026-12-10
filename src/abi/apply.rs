//! The blocks of GCC's untyped calls on System V x86-64: what
//! `__builtin_apply_args` saves, what `__builtin_apply` reloads and
//! returns, and what `__builtin_return` reloads (`apply_args`, `apply` and
//! `apply_return` in the IR).
//!
//! GCC documents both blocks as opaque. bcc lays them out as GCC 13 does
//! for x86-64 (`apply_args_size` and `apply_result_size` in GCC's
//! `builtins.cc`, checked against `gcc -S`), so that the three operations
//! agree in every back end and a block may cross between them:
//!
//! ```text
//! argument block, 192 bytes, aligned to 16
//!   0  the address of the stack arguments   48 .. 176  %xmm0 .. %xmm7
//!   8  %rax    16  %rdx    24  %rcx        176  %r8
//!  32  %rsi    40  %rdi                    184  %r9
//!
//! result block, 96 bytes, aligned to 16
//!   0  %rax     8  %rdx    16  %rsi    24  %rdi
//!  32  %st(0)  48  %st(1)  64  %xmm0   80  %xmm1
//! ```
//!
//! The native back end saves and reloads the registers themselves. The
//! LLVM back end and the interpreter have no registers to read, so they
//! place each parameter of a post-ABI signature where the convention
//! passes it: [`Assigner`] walks a signature's parameters and names the
//! block word or the stack offset of each, and [`result_parts`] names the
//! result block words of a signature's result.
//!
//! GNU extension: GCC manual, "Constructing Calls".
//! <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>
//! System V AMD64 psABI 1.0, §3.2.3, "Parameter Passing" and "Returning of
//! Values".

use super::sysv::ArgumentRegisters;
use crate::ir::{
    ParamAbi,
    Signature,
    Type,
};

/// The argument block's size and alignment in bytes.
pub(crate) const ARGS_SIZE: u32 = 192;
pub(crate) const BLOCK_ALIGN: u32 = 16;
/// The argument block's first word: the address of the stack arguments.
pub(crate) const ARG_POINTER: u32 = 0;
/// `%rax` as the function was entered with it, which GCC saves and never
/// reloads: `__builtin_apply` sets `%al` itself.
pub(crate) const ARGS_RAX: u32 = 8;
/// The six general argument registers' words, in argument order: `%rdi`,
/// `%rsi`, `%rdx`, `%rcx`, `%r8`, `%r9`.
pub(crate) const ARGS_GP: [u32; 6] = [40, 32, 16, 24, 176, 184];
/// `%xmm0`'s 16 bytes; the seven others follow.
pub(crate) const ARGS_SSE: u32 = 48;

/// The result block's size in bytes.
pub(crate) const RESULT_SIZE: u32 = 96;
pub(crate) const RESULT_RAX: u32 = 0;
pub(crate) const RESULT_RDX: u32 = 8;
/// `%rsi` and `%rdi`, which GCC saves after the call because its own
/// Microsoft-convention code returns in them; nothing here reads them.
pub(crate) const RESULT_RSI: u32 = 16;
pub(crate) const RESULT_RDI: u32 = 24;
pub(crate) const RESULT_ST0: u32 = 32;
pub(crate) const RESULT_ST1: u32 = 48;
pub(crate) const RESULT_XMM0: u32 = 64;
pub(crate) const RESULT_XMM1: u32 = 80;

/// The upper bound on vector registers `%al` gives a variadic callee.
/// psABI §3.2.3, "Passing": `%al` is an upper bound on the number of vector
/// registers used.
pub(crate) const VECTOR_REGISTERS: u8 = 8;

/// The argument block word of vector register `index`.
pub(crate) const fn sse_word(index: u32) -> u32 {
    ARGS_SSE + 16 * index
}

/// Where the convention passes one parameter of a post-ABI signature.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    /// At this byte of the argument block: a general register's word or a
    /// vector register's 16 bytes.
    Block(u32),
    /// An `i128` in two general registers' words, low half first.
    Pair(u32, u32),
    /// At this byte offset from the first stack argument.
    Stack(u64),
    /// A `byval` aggregate of this many bytes, whose stack copy starts at
    /// this byte offset from the first stack argument.
    Memory(u64, u64),
    /// Not in the block: a `registers` return area, which is not passed,
    /// the static chain, which arrives in `%r10`, and a vector in a YMM
    /// register, whose upper half the block has no room for.
    Absent,
}

/// Hands out the places of one signature's parameters, in order.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Assigner {
    registers: ArgumentRegisters,
    stack:     u64,
}

impl Assigner {
    /// The place of fixed parameter `index` of `signature`.
    pub(crate) fn param(&mut self, signature: Signature<'_>, index: usize) -> Place {
        if signature.chain_param() == Some(index) {
            return Place::Absent;
        }
        match signature.param_abi(index) {
            | Some(ParamAbi::Registers(_)) => Place::Absent,
            | Some(ParamAbi::VectorRegister(_)) => {
                _ = self.registers.take(0, 1);
                Place::Absent
            },
            | Some(ParamAbi::ByVal(layout)) => self.aggregate(layout),
            | _ => self.scalar(signature.params[index]),
        }
    }

    /// The place of a scalar argument of type `ty`, fixed or variadic.
    /// psABI §3.2.3, "Passing"; §3.5.7, "The `va_arg` Macro", steps 7-9,
    /// for the stack slots.
    pub(crate) fn scalar(&mut self, ty: Type) -> Place {
        let before = self.registers;
        if self.registers.take_scalar(ty) {
            if self.registers.sse > before.sse {
                return Place::Block(sse_word(before.sse));
            }
            let word = |index: u32| ARGS_GP[index as usize];
            return if ty == Type::I128 {
                Place::Pair(word(before.gp), word(before.gp + 1))
            } else {
                Place::Block(word(before.gp))
            };
        }
        let size = u64::from(ty.bytes());
        Place::Stack(self.memory(size, if size > 8 { 16 } else { 8 }))
    }

    /// The place of a `byval` aggregate argument, fixed or variadic.
    pub(crate) fn aggregate(&mut self, layout: crate::ir::AggregateLayout<'_>) -> Place {
        let offset = self.memory(layout.size, layout.align.bytes());
        Place::Memory(offset, layout.size)
    }

    /// The bytes of stack arguments so far.
    pub(crate) const fn stack_bytes(&self) -> u64 {
        self.stack
    }

    fn memory(&mut self, size: u64, align: u64) -> u64 {
        self.stack = self.stack.next_multiple_of(align.max(8));
        let offset = self.stack;
        self.stack += size.next_multiple_of(8);
        offset
    }
}

/// Where a post-ABI signature's result comes back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ResultKind {
    /// Nothing the signature names: `void`.
    None,
    /// The signature's scalar result, in the words [`result_parts`] names.
    Scalar(Type),
    /// In the registers a `registers` return area (parameter 0) describes.
    Area,
    /// In memory through the `sret` pointer (parameter 0), which comes
    /// back in `%rax`.
    Memory,
}

impl ResultKind {
    pub(crate) fn of(signature: Signature<'_>) -> Self {
        match (signature.result_param(), signature.result) {
            | (Some(ParamAbi::Registers(_)), _) => Self::Area,
            | (Some(ParamAbi::Sret(_)), _) => Self::Memory,
            | (_, Some(ty)) => Self::Scalar(ty),
            | (..) => Self::None,
        }
    }
}

/// One register of a result: where its bytes are in the value or return
/// area (`from`), where in the result block (`word`), and its type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ResultPart {
    pub(crate) from: u64,
    pub(crate) word: u32,
    pub(crate) ty:   Type,
}

/// The result block words of `signature`'s result: general registers in
/// the order `%rax`, `%rdx`, vector registers `%xmm0`, `%xmm1`, and x87
/// registers `%st(0)`, `%st(1)`, each class counted on its own. An `sret`
/// function returns its pointer in `%rax`; an `i128` is `%rax` and `%rdx`.
/// At most two parts; a vector result wider than two registers has only
/// its first two.
/// psABI §3.2.3, "Returning of Values".
pub(crate) fn result_parts(signature: Signature<'_>) -> ([Option<ResultPart>; 2], ResultKind) {
    let kind = ResultKind::of(signature);
    let mut parts = [None; 2];
    let (mut gp, mut sse, mut x87) = (0_u32, 0_u32, 0_u32);
    // In a return area's registers an `i128` is all of a vector register
    // (a GNU vector's half), unlike a scalar `i128` result.
    let mut place = |from: u64, ty: Type| {
        let word = match ty {
            | Type::F80 => {
                x87 += 1;
                [RESULT_ST0, RESULT_ST1][(x87 - 1).min(1) as usize]
            },
            | _ if ty.is_float() || ty == Type::I128 => {
                sse += 1;
                [RESULT_XMM0, RESULT_XMM1][(sse - 1).min(1) as usize]
            },
            | _ => {
                gp += 1;
                [RESULT_RAX, RESULT_RDX][(gp - 1).min(1) as usize]
            },
        };
        ResultPart { from, word, ty }
    };
    match kind {
        | ResultKind::None => {},
        | ResultKind::Memory => parts[0] = Some(place(0, Type::Ptr)),
        | ResultKind::Scalar(Type::I128) => {
            parts[0] = Some(place(0, Type::I64));
            parts[1] = Some(place(8, Type::I64));
        },
        | ResultKind::Scalar(ty) => parts[0] = Some(place(0, ty)),
        | ResultKind::Area => {
            let Some(ParamAbi::Registers(registers)) = signature.result_param() else {
                unreachable!("an area result has a registers parameter");
            };
            for (slot, (from, ty)) in parts.iter_mut().zip(registers.parts()) {
                *slot = Some(place(from, ty));
            }
        },
    }
    (parts, kind)
}
