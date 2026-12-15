//! Landing pads: the edges of `try`, the exception object of
//! `landing_pad`, and `resume` (`-fexceptions`).
//!
//! A guarded call is the last call of its block, and `try` ends the block
//! with `MInst::Try`: a `jmp` to the normal edge's block, and the landing
//! pad the call-site table names for the call (`emit/exceptions.rs`). The
//! personality routine enters the pad with `%rsp` and the callee-saved
//! registers as they were at the call, the exception object in `%rax` and
//! the selector in `%rdx`; the caller-saved registers hold nothing of the
//! function's (Itanium C++ ABI, "Exception Handling", §1.6.4; AMD64 psABI
//! §3.7, where `__builtin_eh_return_data_regno` 0 and 1 are `%rax` and
//! `%rdx`). The register allocator keeps every value live into a pad in
//! one location for its whole life, which the call's clobbers make a
//! callee-saved register or a spill slot (`regalloc.rs`,
//! `mark_unsplittable`), so no move runs between the call and the pad.
//!
//! The pad is the landing block itself when it has no parameters: its
//! `landing_pad` copies `%rax` first. Otherwise each unwind edge gets a pad
//! of its own that copies `%rax` into the `landing_pad`'s register before
//! the edge's parallel copy can overwrite it, then assigns the parameters
//! and jumps to the landing block, whose `landing_pad` then emits nothing.
//!
//! `resume` calls `_Unwind_Resume` with the exception object; it does not
//! return. `%rsp` is the call site's, 16-byte aligned for the call.

use super::{
    Selector,
    calls::Passed,
};
use crate::{
    backend::native::mir::{
        Callee,
        MBlock,
        MInst,
        PReg,
        Reg,
        SymbolRef,
        Width,
    },
    ir::{
        Block,
        BlockCall,
        Entity,
        Value,
    },
    util::bump::ArenaVec,
};

impl Selector<'_, '_, '_> {
    /// `try normal(args), unwind landing(args)`: `jmp` to the normal edge
    /// (through a block for its copies), with the unwind edge's pad.
    pub(super) fn try_edges(&mut self, normal: BlockCall, unwind: BlockCall) {
        let mut pending = ArenaVec::new_in(self.arena);
        let normal = self.edge_target(normal, &mut pending);
        let pad = self.landing_pad_block(unwind);
        self.emit(MInst::Try {
            normal,
            unwind: pad,
        });
        self.fill_edges(&pending);
    }

    /// The machine block the personality enters for an unwind edge.
    fn landing_pad_block(&mut self, edge: BlockCall) -> MBlock {
        let (block, _) = self.body.block_call(edge);
        let target = self.target_block(edge);
        if self.body.block_params(block).is_empty() {
            return target;
        }
        let pad = self.func.block(self.arena);
        let current = self.current;
        self.current = pad;
        self.take_exception(block);
        self.jump(edge);
        self.current = current;
        pad
    }

    /// `landing_pad`: the exception object from `%rax`, unless each unwind
    /// edge's own pad took it (the block has parameters).
    pub(super) fn landing_pad(&mut self) {
        if self.body.block_params(self.ir_block).is_empty() {
            self.take_exception(self.ir_block);
        }
    }

    /// Copies `%rax` into the register of `landing`'s `landing_pad`.
    fn take_exception(&mut self, landing: Block) {
        let first = self.body.block_insts(landing)[0];
        let dst = self.result_reg(self.body.inst_result(first));
        self.copy(dst, Reg::Phys(PReg::Rax));
    }

    /// `resume exception`: `_Unwind_Resume(exception)`, which does not
    /// return.
    pub(super) fn resume(&mut self, exception: Value) {
        let operand = self.operand(exception, Width::B64);
        self.call_sequence(
            Callee::Symbol(SymbolRef::Runtime("_Unwind_Resume")),
            &[Passed::Scalar(operand)],
            false,
        );
        self.emit(MInst::Ud2);
    }

    /// Marks the call just selected as the one its block's `try` guards.
    pub(super) fn mark_guarded(&mut self) {
        if let Some(MInst::Call { guarded, .. }) =
            self.func.blocks[self.current.index()].insts.last_mut()
        {
            *guarded = true;
        }
    }
}
