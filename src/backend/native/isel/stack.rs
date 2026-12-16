//! Dynamic stack allocation: `dyn_alloca`, `stack_save` and
//! `stack_restore`.
//!
//! A function that moves `%rsp` at run time addresses its fixed frame from
//! `%rbp` (`MFunction::dynamic`). `dyn_alloca` rounds the size up to 16
//! bytes, lowers `%rsp` by it, and returns the address right above the
//! outgoing argument area, which stays at the bottom of the stack for the
//! calls that follow. On Windows the new pages are probed first, through
//! `___chkstk_ms` (MinGW) or `__chkstk` (MSVC), which read the size in
//! `%rax` and change no register ("x64 stack usage"). The frame keeps `%rsp`
//! 16-byte aligned, so the block starts aligned to 16; an alignment above 16
//! allocates `align - 16` extra bytes and rounds the address up within them,
//! never down into the outgoing arguments a callee may write.
//! Under `-fsplit-stack` a checked function's allocation compares the
//! lowered `%rsp` with the stack segment's limit first and, past it, takes
//! the block from libgcc's `__morestack_allocate_stack_space`, leaving `%rsp`
//! where it was ([`crate::backend::native::mir::Callee::SplitStackAllocate`]).
//! `stack_save` reads `%rsp`; `stack_restore` writes it back, releasing
//! every later allocation (C99 §6.2.4p6, p. 32; PDF p. 44).
//!
//! GCC's `__builtin_setjmp` and `__builtin_longjmp` (`sjlj_setjmp`,
//! `sjlj_longjmp`) pass the buffer in `%rdi` to [`MInst::SjljSetjmp`] and
//! [`MInst::SjljLongjmp`], whose sequences use LLVM's buffer layout: the
//! frame address, the resume address and `%rsp`, which lowering's
//! `frame_address` and `stack_save` store in words 0 and 2 (GCC manual,
//! "Nonlocal Gotos"). The `setjmp` result comes back in `%eax`.

use super::{
    Selector,
    ValueKind,
};
use crate::{
    backend::native::mir::{
        AluOp,
        Base,
        Callee,
        FrameObject,
        MInst,
        Mem,
        Operand,
        PReg,
        PRegSet,
        Reg,
        SymbolRef,
        Width,
    },
    ir::{
        Align,
        EntryConvention,
        Type,
        Value,
    },
    target::Target,
};

impl Selector<'_, '_, '_> {
    /// `dst = dyn_alloca size, align`.
    pub(super) fn dyn_alloca(&mut self, dst: Reg, size: Value, align: Align) {
        let extra = align.bytes().saturating_sub(16);
        let bytes = self.vreg();
        match self.kind(size) {
            | ValueKind::Const(size) => {
                let rounded = size.saturating_add(extra).saturating_add(15) & !15;
                self.constant(bytes, rounded, Type::I64);
            },
            | _ => {
                let size = self.reg(size);
                self.copy(bytes, size);
                let addend = self.vreg();
                self.constant(addend, extra + 15, Type::I64);
                self.emit(MInst::Alu {
                    op:    AluOp::Add,
                    width: Width::B64,
                    dst:   bytes,
                    src:   Operand::Reg(addend),
                });
                self.emit(MInst::Alu {
                    op:    AluOp::And,
                    width: Width::B64,
                    dst:   bytes,
                    src:   Operand::Imm(-16),
                });
            },
        }
        if self.split_stack {
            self.copy(Reg::Phys(PReg::Rdi), bytes);
            self.func.calls = true;
            self.emit(MInst::Call {
                callee:        Callee::SplitStackAllocate,
                uses:          PRegSet::of(&[PReg::Rdi]),
                clobbers:      self.conv.caller_saved,
                returns_twice: false,
                guarded:       false,
            });
            self.copy(dst, Reg::Phys(PReg::Rax));
            self.align_block(dst, extra, align);
            return;
        }
        if matches!(self.target, Target::WindowsGnu | Target::WindowsMsvc) {
            let probe = if self.target == Target::WindowsMsvc {
                "__chkstk"
            } else {
                "___chkstk_ms"
            };
            self.emit(MInst::Mov {
                width: Width::B64,
                dst:   Reg::Phys(PReg::Rax),
                src:   Operand::Reg(bytes),
            });
            self.emit(MInst::Call {
                callee:        Callee::Symbol(SymbolRef::Runtime(probe)),
                uses:          PRegSet::of(&[PReg::Rax]),
                clobbers:      PRegSet::of(&[PReg::R10, PReg::R11]),
                returns_twice: false,
                guarded:       false,
            });
        }
        let rsp = Reg::Phys(PReg::Rsp);
        self.emit(MInst::Alu {
            op:    AluOp::Sub,
            width: Width::B64,
            dst:   rsp,
            src:   Operand::Reg(bytes),
        });
        self.emit(MInst::Lea {
            dst,
            addr: Mem::new(Base::Frame(FrameObject::OutgoingEnd), 0),
        });
        self.align_block(dst, extra, align);
    }

    /// Rounds the address of a dynamic block with `extra` spare bytes up to
    /// `align`.
    fn align_block(&mut self, dst: Reg, extra: u64, align: Align) {
        if extra > 0 {
            // The block starts 16-byte aligned and has `extra` spare bytes,
            // so the next multiple of `align` is at most `extra` above it.
            self.emit(MInst::Alu {
                op: AluOp::Add,
                width: Width::B64,
                dst,
                src: Operand::Imm(i32::try_from(extra).expect("the IR bounds alignments by 2^31")),
            });
            let mask = i32::try_from(-i64::try_from(align.bytes()).expect("alignments fit i64"))
                .expect("the IR bounds alignments by 2^31");
            self.emit(MInst::Alu {
                op: AluOp::And,
                width: Width::B64,
                dst,
                src: Operand::Imm(mask),
            });
        }
    }

    /// `dst = stack_save`.
    pub(super) fn stack_save(&mut self, dst: Reg) {
        if self.function.entry == EntryConvention::Naked {
            self.emit(MInst::Lea {
                dst,
                addr: Mem::new(Base::Frame(FrameObject::EntryStack), 0),
            });
            return;
        }
        self.emit(MInst::Mov {
            width: Width::B64,
            dst,
            src: Operand::Reg(Reg::Phys(PReg::Rsp)),
        });
    }

    /// `stack_restore position`.
    pub(super) fn stack_restore(&mut self, position: Value) {
        let src = self.reg(position);
        self.emit(MInst::Mov {
            width: Width::B64,
            dst:   Reg::Phys(PReg::Rsp),
            src:   Operand::Reg(src),
        });
    }

    /// `dst = sjlj_setjmp buffer`.
    pub(super) fn builtin_setjmp(&mut self, dst: Reg, buffer: Value) {
        let buffer = self.reg(buffer);
        self.copy(Reg::Phys(PReg::Rdi), buffer);
        // Every register but `%rsp` changes on a second return, and `%rbp`
        // too unless it holds a frame pointer, which the sequence restores.
        let mut clobbers = PReg::ALL
            .into_iter()
            .fold(PRegSet::EMPTY, PRegSet::with)
            .without(PReg::Rsp);
        if self.func.frame_pointer() {
            clobbers = clobbers.without(PReg::Rbp);
        }
        self.emit(MInst::SjljSetjmp { clobbers });
        self.emit(MInst::Mov {
            width: Width::B32,
            dst,
            src: Operand::Reg(Reg::Phys(PReg::Rax)),
        });
    }

    /// `sjlj_longjmp buffer`.
    pub(super) fn builtin_longjmp(&mut self, buffer: Value) {
        let buffer = self.reg(buffer);
        self.copy(Reg::Phys(PReg::Rdi), buffer);
        self.emit(MInst::SjljLongjmp);
    }
}
