//! The tables that send an unwinding exception into a function's landing
//! pads (`-fexceptions`), on ELF.
//!
//! A function with landing pads names `__gcc_personality_v0`, libgcc's
//! personality for C, and its language-specific data area (LSDA) in its
//! call-frame information: `.cfi_personality` and `.cfi_lsda`, which make
//! its FDE's CIE a `zPLR` one (LSB 5.0 §10.6.1.1, "Augmentation String
//! Format"). Position-independent code (`-fpie`, the default, and `-fpic`)
//! reaches the personality through `DW.ref.__gcc_personality_v0`, a hidden
//! word in a COMDAT group of that name that holds its address, `pcrel` and
//! `indirect` (encoding 0x9b, the LSDA's 0x1b); `-fno-pic` code names both
//! by absolute 4-byte addresses (0x03), as GCC and Clang write them.
//!
//! The LSDA is the layout `__gcc_personality_v0` parses (`parse_lsda_header`
//! in GCC's `libgcc/unwind-c.c`; Itanium C++ ABI, "Exception Handling",
//! level I): no landing-pad base (0xff, so pads are relative to the
//! function's start), no type table (0xff: C catches nothing), call sites
//! in ULEB128 (0x01), the table's length, then one record per call: start
//! and length, the landing pad or 0 for none, and action 0 (cleanup), each
//! a ULEB128. Each call gets labels around it, and its record covers the
//! call instruction alone, never the code laid out between two calls:
//! GCC and Clang merge the calls of a region into one record, but a trap
//! in such a range under `-fnon-call-exceptions` (whose signal frame's
//! address the unwinder does not step back) would enter the pad from code
//! that may belong to no cleanup's scope. A call with no pad (one no `try`
//! guards, a library call of the back end's own, `_Unwind_Resume`) gets a
//! record with pad 0, as both compilers write them; `__gcc_personality_v0`
//! continues unwinding for it as for an address no record covers. The table
//! follows the function in `.gcc_except_table`, or in a COMDAT function's
//! group.

use super::{
    Emitter,
    Label,
    Name,
};
use crate::{
    backend::native::mir::{
        MBlock,
        MFunction,
        MInst,
    },
    ir::{
        Entity,
        FuncId,
    },
};

/// The symbol a position-independent unit's CIE reaches the personality
/// through.
const PERSONALITY_REFERENCE: &str = "DW.ref.__gcc_personality_v0";

/// libgcc's personality routine for C.
const PERSONALITY: &str = "__gcc_personality_v0";

/// Whether `func` has a landing pad, which its tables must name.
pub(super) fn has_landing_pads(func: &MFunction<'_>) -> bool {
    func.blocks
        .iter()
        .any(|block| matches!(block.insts.last(), Some(MInst::Try { .. })))
}

impl Emitter<'_, '_, '_> {
    /// After `.cfi_startproc`: the personality and the LSDA, and the label
    /// the call-site records count from.
    pub(super) fn begin_landing_pads(&mut self, id: FuncId) -> std::fmt::Result {
        self.call_sites.clear();
        self.personality_named = true;
        if self.indirect_personality {
            writeln!(
                self.out,
                "\t.cfi_personality 0x9b, {PERSONALITY_REFERENCE}\n\t.cfi_lsda 0x1b, {}",
                Lsda(id)
            )
        } else {
            writeln!(
                self.out,
                "\t.cfi_personality 0x3, {PERSONALITY}\n\t.cfi_lsda 0x3, {}",
                Lsda(id)
            )
        }
    }

    /// The label before a call of a function with landing pads.
    pub(super) fn call_site_start(&mut self, id: FuncId) -> std::fmt::Result {
        writeln!(self.out, "{}:", CallLabel(id, self.call_sites.len(), 'B'))
    }

    /// The label after that call, which unwinds into `pad`, if any.
    pub(super) fn call_site_end(&mut self, id: FuncId, pad: Option<MBlock>) -> std::fmt::Result {
        writeln!(self.out, "{}:", CallLabel(id, self.call_sites.len(), 'E'))?;
        self.call_sites.push(pad);
        Ok(())
    }

    /// The function's LSDA, after its code.
    pub(super) fn exception_table(
        &mut self,
        id: FuncId,
        name: Name<'_>,
        comdat: bool,
    ) -> std::fmt::Result {
        if comdat {
            self.comdat_section(None, ".gcc_except_table", "a", false, name)?;
        } else {
            writeln!(self.out, "\t.section\t.gcc_except_table,\"a\",@progbits")?;
        }
        let index = id.index();
        writeln!(self.out, "\t.p2align\t2\n{}:", Lsda(id))?;
        writeln!(self.out, "\t.byte\t255\n\t.byte\t255\n\t.byte\t1")?;
        writeln!(
            self.out,
            "\t.uleb128\t.LLSDACSE{index}-.LLSDACSB{index}\n.LLSDACSB{index}:"
        )?;
        // One record per call, covering the call alone: a record over the
        // code between two calls would send a trap there (a signal frame's
        // address, which the unwinder does not step back) into the pad.
        for (call, &pad) in self.call_sites.iter().enumerate() {
            let start = CallLabel(id, call, 'B');
            writeln!(
                self.out,
                "\t.uleb128\t{start}-{}\n\t.uleb128\t{}-{start}",
                FunctionStart(id),
                CallLabel(id, call, 'E')
            )?;
            match pad {
                | Some(pad) => writeln!(
                    self.out,
                    "\t.uleb128\t{}-{}",
                    Label(id, pad),
                    FunctionStart(id)
                )?,
                | None => writeln!(self.out, "\t.byte\t0")?,
            }
            writeln!(self.out, "\t.byte\t0")?;
        }
        writeln!(self.out, ".LLSDACSE{index}:")
    }

    /// The label at the function's start, which the call-site records
    /// count from.
    pub(super) fn function_start(&mut self, id: FuncId) -> std::fmt::Result {
        writeln!(self.out, "{}:", FunctionStart(id))
    }

    /// `DW.ref.__gcc_personality_v0`, once, if a position-independent
    /// function named it: a hidden weak word in a COMDAT group of its own
    /// name, so that every unit's copy becomes one, as GCC and Clang write
    /// it (GCC: `dw2_output_indirect_constant_1`).
    pub(super) fn personality_reference(&mut self) -> std::fmt::Result {
        if !self.personality_named || !self.indirect_personality {
            return Ok(());
        }
        let symbol = PERSONALITY_REFERENCE;
        writeln!(self.out, "\t.hidden\t{symbol}\n\t.weak\t{symbol}")?;
        writeln!(
            self.out,
            "\t.section\t.data.{symbol},\"awG\",@progbits,{symbol},comdat\n\t.p2align\t3"
        )?;
        writeln!(
            self.out,
            "\t.type\t{symbol},@object\n\t.size\t{symbol}, 8\n{symbol}:\n\t.quad\t{PERSONALITY}"
        )
    }
}

/// The label before (`B`) or after (`E`) call `n` of a function.
struct CallLabel(FuncId, usize, char);

impl std::fmt::Display for CallLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, ".LEH{}{}_{}", self.2, self.0.index(), self.1)
    }
}

/// A function's LSDA.
struct Lsda(FuncId);

impl std::fmt::Display for Lsda {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, ".LLSDA{}", self.0.index())
    }
}

/// The start of a function with landing pads.
struct FunctionStart(FuncId);

impl std::fmt::Display for FunctionStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, ".LEHF{}", self.0.index())
    }
}
