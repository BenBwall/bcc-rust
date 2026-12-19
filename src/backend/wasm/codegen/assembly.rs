//! Inline assembly whose template is empty, which programs write as an
//! optimization barrier (`asm ("" : "+r" (x))`, `asm volatile ("" :::
//! "memory")`).
//!
//! bcc does not assemble WebAssembly text, so a template with any
//! instruction in it is refused. An empty one runs nothing: each register
//! output tied to an input receives that input's value, as the shared
//! register would hold it, and any other register output, whose value
//! nothing writes, is zero, as a WebAssembly local nothing wrote reads.
//! Memory, immediate and clobber operands need no code. Clang's WebAssembly
//! target takes the same statements, since its constraints are the generic `r`,
//! `m`, `i`, `n`, `g` and digits; a constraint naming an x86 register or
//! register class is refused here, as Clang rejects it ("invalid output
//! constraint").
//!
//! GNU extension: GCC manual, "Extended Asm" ("the compiler ... does not
//! parse the assembler instruction template").
//! <https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html>

use super::{
    Codegen,
    memory::store_opcode,
};
use crate::{
    backend::wasm::{
        instr::Instr,
        u32_of,
    },
    ir::{
        Align,
        AsmConstraint,
        AsmId,
        ValueList,
    },
};

impl Codegen<'_, '_, '_, '_, '_> {
    /// Translates the `asm` instruction `asm` with operand values `args`.
    pub(super) fn inline_asm(&mut self, asm: AsmId, args: ValueList) {
        let asm = *self.module.inline_asm(asm);
        if !asm.template.trim().is_empty() {
            return self.refuse("inline assembly with instructions in its template");
        }
        let x86_register = asm.operands.iter().any(|operand| {
            !matches!(
                operand.constraint,
                AsmConstraint::General(AsmConstraint::ANY_GENERAL)
                    | AsmConstraint::Memory
                    | AsmConstraint::Immediate
                    | AsmConstraint::Tied(_)
            )
        });
        if x86_register {
            return self.refuse("inline assembly operands constrained to x86 registers");
        }
        let args = self.body.value_list(args);
        let outputs = asm.output_count();
        for (output, operand) in asm.operands[..outputs].iter().enumerate() {
            if operand.constraint == AsmConstraint::Memory {
                continue;
            }
            let tied = asm.operands[outputs..]
                .iter()
                .position(|input| input.constraint == AsmConstraint::Tied(u32_of(output)));
            if let Some(input) = tied {
                self.store(operand.ty, Align::BYTE, args[outputs + input], args[output]);
            } else {
                // A register of at most 64 bits: one store of zero.
                self.push(args[output]);
                self.zero(operand.ty);
                let (opcode, _) = store_opcode(operand.ty);
                self.emit(Instr::Memory {
                    opcode,
                    align: 0,
                    offset: 0,
                });
            }
        }
    }
}
