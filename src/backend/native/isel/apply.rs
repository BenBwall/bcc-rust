//! GCC's untyped calls: `apply_args`, `apply` and `apply_return`
//! (`__builtin_apply_args`, `__builtin_apply`, `__builtin_return`), with
//! the registers themselves, as GCC expands them on x86-64. The blocks'
//! layout is GCC's (`abi::apply`).
//!
//! A function with an `apply_args` saves every argument register, `%rax`
//! and the address of its stack arguments into a 192-byte frame slot
//! before its entry sequence touches a register, and each `apply_args` is
//! that slot's address. `apply` lowers `%rsp` by the byte count rounded up
//! to 16, copies that many bytes of stack arguments there, reloads the
//! argument registers from the block, sets `%al` and calls; then it
//! stores `%rax`, `%rdx`, both x87 results (two pops, as GCC emits, the
//! second of an empty register when the callee returned at most one) and
//! `%xmm0` and `%xmm1` into a 96-byte slot of its own, and puts `%rsp`
//! back. Since it moves `%rsp`, the function addresses its frame from
//! `%rbp`, as one with a `dyn_alloca` does. `apply_return` reloads `%rax`,
//! `%rdx`, `%xmm0` and `%xmm1` whatever the function returns, and the x87
//! registers its own result uses, as GCC's register-stack pass leaves
//! them, then returns.
//!
//! System V only: ABI lowering refuses the other conventions.
//! GNU extension: GCC manual, "Constructing Calls".
//! <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>

use super::{
    Selector,
    calls::ResultArea,
};
use crate::{
    abi::apply,
    backend::native::mir::{
        AluOp,
        Base,
        Callee,
        FrameObject,
        FrameSlotData,
        MInst,
        Mem,
        Operand,
        PReg,
        PRegSet,
        Reg,
        Width,
        X87Format,
    },
    ir::{
        Type,
        Value,
    },
};

/// The vector argument registers, in order.
const VECTOR_ARGUMENTS: [PReg; 8] = [
    PReg::Xmm0,
    PReg::Xmm1,
    PReg::Xmm2,
    PReg::Xmm3,
    PReg::Xmm4,
    PReg::Xmm5,
    PReg::Xmm6,
    PReg::Xmm7,
];

fn word(offset: u32) -> i32 {
    i32::try_from(offset).expect("a block is under 200 bytes")
}

impl Selector<'_, '_, '_> {
    /// Saves what the function was entered with into its argument block,
    /// first of all in the entry block: nothing has changed a register
    /// yet.
    pub(super) fn save_apply_arguments(&mut self) {
        let block = self.apply_slot(apply::ARGS_SIZE);
        self.apply_args = Some(block);
        let at = |offset: u32| Mem::new(Base::Frame(FrameObject::Slot(block)), word(offset));
        let general = self
            .conv
            .arguments
            .iter()
            .copied()
            .zip(apply::ARGS_GP)
            .chain([(PReg::Rax, apply::ARGS_RAX)]);
        for (register, offset) in general {
            self.emit(MInst::Store {
                width: Width::B64,
                dst:   at(offset),
                src:   Operand::Reg(Reg::Phys(register)),
            });
        }
        // Without SSE (`-mgeneral-regs-only`) no argument is there.
        if !self.func.general_regs {
            for (index, register) in (0..).zip(VECTOR_ARGUMENTS) {
                self.emit(MInst::Move128 {
                    load: false,
                    reg:  Reg::Phys(register),
                    mem:  at(apply::sse_word(index)),
                });
            }
        }
        let stack = self.vreg();
        self.emit(MInst::Lea {
            dst:  stack,
            addr: Mem::new(Base::Frame(FrameObject::Incoming(0)), 0),
        });
        self.emit(MInst::Store {
            width: Width::B64,
            dst:   at(apply::ARG_POINTER),
            src:   Operand::Reg(stack),
        });
    }

    /// `dst = apply_args`.
    pub(super) fn apply_args(&mut self, dst: Reg) {
        let block = self
            .apply_args
            .expect("the entry sequence saved the arguments");
        self.emit(MInst::Lea {
            dst,
            addr: Mem::new(Base::Frame(FrameObject::Slot(block)), 0),
        });
    }

    /// `dst = apply callee, block, size`.
    pub(super) fn apply(&mut self, dst: Reg, callee: Value, block: Value, size: Value) {
        let rsp = Reg::Phys(PReg::Rsp);
        // Copies of the operands, which stay live while the argument
        // registers are loaded one by one.
        let (target, arguments, bytes) = (self.vreg(), self.vreg(), self.vreg());
        let callee = self.reg(callee);
        self.copy(target, callee);
        let block = self.reg(block);
        self.copy(arguments, block);
        let size = self.reg(size);
        self.copy(bytes, size);
        let saved = self.vreg();
        self.copy(saved, rsp);
        let rounded = self.vreg();
        self.emit(MInst::Lea {
            dst:  rounded,
            addr: Mem::new(Base::Reg(bytes), 15),
        });
        self.emit(MInst::Alu {
            op:    AluOp::And,
            width: Width::B64,
            dst:   rounded,
            src:   Operand::Imm(-16),
        });
        self.emit(MInst::Alu {
            op:    AluOp::Sub,
            width: Width::B64,
            dst:   rsp,
            src:   Operand::Reg(rounded),
        });
        // The stack arguments go where the callee looks for them, at
        // `%rsp`: below any outgoing area of the function's own calls.
        self.copy(Reg::Phys(PReg::Rdi), rsp);
        self.emit(MInst::Mov {
            width: Width::B64,
            dst:   Reg::Phys(PReg::Rsi),
            src:   Operand::Mem(Mem::new(Base::Reg(arguments), word(apply::ARG_POINTER))),
        });
        self.copy(Reg::Phys(PReg::Rcx), bytes);
        self.emit(MInst::RepMovsb);
        let mut uses = PRegSet::of(&[PReg::Rax]);
        if !self.func.general_regs {
            for (index, register) in (0..).zip(VECTOR_ARGUMENTS) {
                self.emit(MInst::Move128 {
                    load: true,
                    reg:  Reg::Phys(register),
                    mem:  Mem::new(Base::Reg(arguments), word(apply::sse_word(index))),
                });
                uses = uses.with(register);
            }
        }
        for (&register, offset) in self.conv.arguments.iter().zip(apply::ARGS_GP) {
            self.emit(MInst::Mov {
                width: Width::B64,
                dst:   Reg::Phys(register),
                src:   Operand::Mem(Mem::new(Base::Reg(arguments), word(offset))),
            });
            uses = uses.with(register);
        }
        // psABI §3.2.3: `%al` bounds the vector registers a variadic callee
        // reads, and every one may hold an argument.
        self.emit(MInst::Mov {
            width: Width::B32,
            dst:   Reg::Phys(PReg::Rax),
            src:   Operand::Imm(i32::from(apply::VECTOR_REGISTERS)),
        });
        self.emit(MInst::Call {
            callee: Callee::Reg(target),
            uses,
            clobbers: self.conv.caller_saved,
            returns_twice: false,
            guarded: false,
        });
        let result = self.apply_slot(apply::RESULT_SIZE);
        let at = |offset: u32| Mem::new(Base::Frame(FrameObject::Slot(result)), word(offset));
        let general = [
            (PReg::Rax, apply::RESULT_RAX),
            (PReg::Rdx, apply::RESULT_RDX),
            (PReg::Rsi, apply::RESULT_RSI),
            (PReg::Rdi, apply::RESULT_RDI),
        ];
        for (register, offset) in general {
            self.emit(MInst::Store {
                width: Width::B64,
                dst:   at(offset),
                src:   Operand::Reg(Reg::Phys(register)),
            });
        }
        if !self.func.general_regs {
            for offset in [apply::RESULT_ST0, apply::RESULT_ST1] {
                self.emit(MInst::X87Store {
                    format: X87Format::F80,
                    mem:    at(offset),
                });
            }
            for (register, offset) in [
                (PReg::Xmm0, apply::RESULT_XMM0),
                (PReg::Xmm1, apply::RESULT_XMM1),
            ] {
                self.emit(MInst::Move128 {
                    load: false,
                    reg:  Reg::Phys(register),
                    mem:  at(offset),
                });
            }
        }
        self.copy(rsp, saved);
        self.emit(MInst::Lea { dst, addr: at(0) });
    }

    /// `apply_return block`.
    pub(super) fn apply_return(&mut self, block: Value) {
        let source = self.vreg();
        let block = self.reg(block);
        self.copy(source, block);
        let at = |offset: u32| Mem::new(Base::Reg(source), word(offset));
        let mut uses = PRegSet::EMPTY;
        if !self.func.general_regs {
            // The x87 registers the function's own result uses; a complex
            // `long double` has its imaginary part in `%st(1)`, pushed
            // first.
            let x87 = match self.result {
                | ResultArea::Registers { registers, .. } if registers.first == Type::F80 =>
                    1 + u32::from(registers.second == Some(Type::F80)),
                | _ => u32::from(self.signature.result == Some(Type::F80)),
            };
            if x87 == 2 {
                self.emit(MInst::X87Load {
                    format: X87Format::F80,
                    mem:    at(apply::RESULT_ST1),
                });
            }
            if x87 >= 1 {
                self.emit(MInst::X87Load {
                    format: X87Format::F80,
                    mem:    at(apply::RESULT_ST0),
                });
            }
            for (register, offset) in [
                (PReg::Xmm0, apply::RESULT_XMM0),
                (PReg::Xmm1, apply::RESULT_XMM1),
            ] {
                self.emit(MInst::Move128 {
                    load: true,
                    reg:  Reg::Phys(register),
                    mem:  at(offset),
                });
                uses = uses.with(register);
            }
        }
        for (register, offset) in [
            (PReg::Rdx, apply::RESULT_RDX),
            (PReg::Rax, apply::RESULT_RAX),
        ] {
            self.emit(MInst::Mov {
                width: Width::B64,
                dst:   Reg::Phys(register),
                src:   Operand::Mem(at(offset)),
            });
            uses = uses.with(register);
        }
        self.emit(MInst::Ret { uses });
    }

    /// A fresh 16-aligned frame slot of `size` bytes.
    fn apply_slot(&mut self, size: u32) -> u32 {
        let slot = u32::try_from(self.func.slots.len()).expect("frame slots fit u32");
        self.func.slots.push(FrameSlotData {
            size,
            align: apply::BLOCK_ALIGN,
        });
        slot
    }
}
