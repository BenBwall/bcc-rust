//! AT&T assembly text for LLVM's integrated assembler (bundled clang).
//!
//! Functions get a prologue that pushes the callee-saved registers they
//! write and allocates the frame, and an epilogue before every `ret`, with
//! unwind directives the assembler turns into tables: `.cfi_*` into ELF's
//! `.eh_frame` (LSB 5.0 §10.6), `.seh_*` into COFF's `.pdata` and `.xdata`
//! (Microsoft Learn, "x64 exception handling"). Each epilogue has the shape
//! the Windows unwinder recognizes ("x64 prolog and epilog": `add rsp`,
//! `pop`s, `ret`); on ELF, `.cfi_remember_state` and `.cfi_restore_state`
//! keep the rules after an early return correct. Without unwind tables
//! ([`Unwind`]) the directives are left out, or on ELF under `-g` go to
//! `.debug_frame`; the instructions do not change.
//!
//! A Windows frame of 4096 bytes or more probes its pages through
//! `___chkstk_ms` (MinGW) or `__chkstk` (MSVC) before moving `%rsp`
//! ("x64 stack usage"), as Clang does. Win64's callee-saved SSE registers
//! are saved with `movaps` after the allocation (`.seh_savexmm`). A Win64
//! function whose stack moves sets `%rbp` to `%rsp` after the allocation
//! (`.seh_setframe %rbp, 0`) and its epilogue starts with `lea size(%rbp),
//! %rsp`, the frame-pointer epilogue form. A System V frame pointer is set
//! right after its push, first (`.cfi_def_cfa_register %rbp`), and the CFA
//! returns to `%rsp` only when the epilogue pops it, as in GCC's and Clang's
//! epilogues. A System V leaf frame in the red zone (`frame.rs`) needs
//! neither the `sub` nor the `add`, and its CFA stays where the pushes left
//! it.
//!
//! Each function's read-only constants follow it in `.rodata` (`.rdata` on
//! COFF), 16 bytes each so that `xorps` may read them, and then its jump
//! tables (`Emitter::jump_tables`); a COFF COMDAT function's tables come
//! first, in its own section.
//!
//! An IR block label is the local symbol `.LBA<function>_<label>` at the
//! block its address names; `block_addr` takes it RIP-relative, and global
//! relocations write it (`.quad`) or a difference of two such labels in one
//! function (`.long a-b`), as Clang does for GCC's "Labels as Values".
//! Thread-local globals go in `.tdata`/`.tbss` on ELF and `.tls$` on COFF.
//!
//! The GNU symbol attributes (GCC manual, "Common Function Attributes" and
//! "Common Variable Attributes") become what Clang writes: `.weak` for weak
//! definitions and declarations, `name = target` for aliases, the requested
//! section and alignment, `.hidden`/`.protected` on ELF, and constructors
//! and destructors in `.init_array`/`.fini_array` (ELF), `.ctors`/`.dtors`
//! (MinGW) or `.CRT$XC*`/`.CRT$XT*` (MSVC), suffixed by priority. COFF
//! reaches a weak declaration, and MinGW data the module does not define,
//! through a `.refptr` stub. `used` needs nothing, since every symbol is
//! emitted.

mod exceptions;

use std::{
    cell::Cell,
    fmt::{
        self,
        Write,
    },
};

use super::{
    debug_info::DebugWriter,
    frame::Frame,
    imported,
    mir::{
        AsmLocation,
        AsmMachine,
        Base,
        Callee,
        DynamicTls,
        FrameObject,
        InstSource,
        JumpTable,
        MBlock,
        MFunction,
        MInst,
        Mem,
        Operand,
        PReg,
        PRegSet,
        Reg,
        ShiftAmount,
        SplitStack,
        SymbolRef,
        TlsOffset,
        VectorForm,
        Width,
    },
    through_stub,
    weak_declaration,
};
use crate::{
    ir::{
        AsmTemplatePiece,
        DllStorage,
        Entity,
        EntryConvention,
        FuncId,
        GlobalInit,
        InitKind,
        Linkage,
        Module,
        Relocation,
        RelocationTarget,
        Symbol,
        Visibility,
        asm_template_pieces,
    },
    target::{
        Target,
        sections::{
            ElfSectionKind,
            family as elf_section_family,
        },
    },
    util::bump::{
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

/// The comment that opens an inline assembly statement in a listing, as GCC
/// and Clang write it.
pub(crate) const INLINE_ASM_START: &str = "#APP";

/// The comment that opens the file-scope assembly in a listing, as Clang
/// writes it.
pub(crate) const MODULE_ASM_START: &str = "# Start of file scope inline assembly";

/// Where glibc keeps the thread's stack limit for split stacks: the
/// `__private_ss` word of `tcbhead_t`, at `%fs:0x70`, which libgcc's
/// `__morestack` sets for each new segment.
/// glibc `sysdeps/x86_64/nptl/tls.h`; libgcc `config/i386/morestack.S`
/// (`X86_64_SAVE_NEW_STACK_BOUNDARY`).
const STACK_LIMIT: u32 = 0x70;

/// A frame that takes fewer bytes than this compares `%rsp` itself with the
/// stack limit: `__morestack` leaves at least as many free below the limit
/// it sets (GCC's `SPLIT_STACK_AVAILABLE`, LLVM's `kSplitStackAvailable`).
const SPLIT_STACK_AVAILABLE: u32 = 256;

/// Whether `-fsplit-stack` applies, and whether the unit has a function
/// written with its stack-limit check and one without, which the object's
/// notes say (`Emitter::split_stack_notes`).
#[derive(Clone, Copy, Default)]
struct SplitNotes {
    on:        bool,
    checked:   bool,
    unchecked: bool,
}

/// Writes one module's assembly.
#[expect(
    clippy::struct_excessive_bools,
    reason = "The object format, the relocation model, the personality's encoding and what the \
              unit has written so far are independent facts."
)]
pub(crate) struct Emitter<'o, 'm, 'ir> {
    pub(crate) module:       &'m Module<'ir>,
    pub(crate) out:          &'o mut dyn Write,
    elf:                     bool,
    /// Whether the code is for a shared library, whose calls reach a
    /// preemptible function through its PLT stub.
    pic:                     bool,
    target:                  Target,
    /// The symbols code reaches through a `.refptr` stub on COFF, whose
    /// stubs follow the data.
    stubs:                   ArenaSet<'o, Symbol>,
    /// Whether the file-scope assembly is Intel syntax (`-masm=intel`),
    /// which the listing brackets with `.intel_syntax noprefix`.
    pub(crate) intel_syntax: bool,
    /// The next number an inline assembly `${:uid}` (GCC's `%=`) takes,
    /// unique in the listing.
    asm_uid:                 u32,
    /// The next number a [`MInst::SjljSetjmp`]'s resume labels take, unique
    /// in the listing.
    resume_uid:              u32,
    /// The next number a stack protector's check label takes, unique in
    /// the listing.
    guard_uid:               u32,
    /// The next number a split-stack allocation's labels take, after its
    /// function's number.
    split_uid:               u32,
    /// What `-fsplit-stack` asks and what the unit's functions did.
    split_stack:             SplitNotes,
    /// What each listing line of a function is for, when asked.
    recorder:                Option<ListingRecorder<'o>>,
    /// The debug information `-g` asks for.
    debug:                   Option<DebugWriter<'o, 'm, 'ir>>,
    /// Where the unwind directives go, if anywhere.
    unwind:                  Unwind,
    /// Whether `.cfi_sections .debug_frame` is written.
    cfi_sections_written:    bool,
    /// Whether a function's CIE reaches the personality through
    /// `DW.ref.__gcc_personality_v0` (position-independent code), rather
    /// than by its absolute address (`-fno-pic`).
    indirect_personality:    bool,
    /// Whether a function named the personality, so the unit defines
    /// `DW.ref.__gcc_personality_v0` if it is reached through that.
    personality_named:       bool,
    /// The landing pad of each call of the function being written, if it
    /// has landing pads, in order (`emit/exceptions.rs`).
    call_sites:              ArenaVec<'o, Option<MBlock>>,
}

/// What becomes of each function's call-frame information: the same
/// directives, exact at every instruction, in the unwind tables or in the
/// debug information, or none at all (`-fno-asynchronous-unwind-tables`,
/// [`crate::target::CodeOptions::omit_unwind_tables`]). The instructions are
/// the same in all three.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Unwind {
    /// `.eh_frame` on ELF (LSB 5.0 §10.6; AMD64 psABI §3.7, §4.2.4), `.pdata`
    /// and `.xdata` on COFF.
    Tables,
    /// ELF's `.debug_frame` (DWARF 5 §6.4), as GCC and Clang write it for
    /// `-g` without unwind tables: `.cfi_sections .debug_frame`.
    DebugFrame,
    /// No directives.
    None,
}

/// One line of a listing that a function's code wrote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ListingLine {
    /// The 0-based line in the listing.
    pub(crate) line:     u32,
    pub(crate) function: FuncId,
    pub(crate) source:   InstSource,
}

/// Where the emitter records [`ListingLine`]s, and how many lines
/// [`LineCounter`] has seen.
pub(crate) struct ListingRecorder<'o> {
    pub(crate) lines:   &'o Cell<u32>,
    pub(crate) listing: &'o mut dyn FnMut(ListingLine),
}

/// Forwards what is written, counting its lines.
pub(crate) struct LineCounter<'o> {
    pub(crate) out:   &'o mut dyn Write,
    pub(crate) lines: &'o Cell<u32>,
}

impl Write for LineCounter<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let lines = s.bytes().filter(|&byte| byte == b'\n').count();
        self.lines
            .set(self.lines.get() + u32::try_from(lines).map_err(|_| fmt::Error)?);
        self.out.write_str(s)
    }
}

impl<'o, 'm, 'ir> Emitter<'o, 'm, 'ir> {
    pub(crate) fn new(
        module: &'m Module<'ir>,
        target: Target,
        pic: bool,
        out: &'o mut dyn Write,
        arena: &'o Bump,
    ) -> Self {
        Self {
            module,
            out,
            elf: matches!(target, Target::LinuxGnu | Target::LinuxMusl),
            pic,
            target,
            stubs: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, arena),
            intel_syntax: false,
            asm_uid: 0,
            resume_uid: 0,
            guard_uid: 0,
            split_uid: 0,
            split_stack: SplitNotes::default(),
            recorder: None,
            debug: None,
            unwind: Unwind::Tables,
            cfi_sections_written: false,
            indirect_personality: true,
            personality_named: false,
            call_sites: ArenaVec::new_in(arena),
        }
    }

    /// Names the personality by its absolute address (`-fno-pic`) rather
    /// than through `DW.ref.__gcc_personality_v0`.
    pub(crate) const fn absolute_personality(&mut self) {
        self.indirect_personality = false;
    }

    /// Writes the code of `-fsplit-stack`: each function's stack-limit
    /// check and the object's notes.
    pub(crate) const fn split_stack(&mut self) {
        self.split_stack.on = true;
    }

    /// Writes the call-frame information `unwind` says, rather than the
    /// unwind tables.
    pub(crate) const fn unwind(&mut self, unwind: Unwind) {
        self.unwind = unwind;
    }

    /// Writes an ELF call-frame directive, unless there are none.
    fn cfi(&mut self, directive: fmt::Arguments<'_>) -> fmt::Result {
        if self.elf && self.unwind != Unwind::None {
            writeln!(self.out, "\t{directive}")?;
        }
        Ok(())
    }

    /// Writes a COFF unwind directive, unless there are none.
    fn seh(&mut self, directive: fmt::Arguments<'_>) -> fmt::Result {
        if !self.elf && self.unwind != Unwind::None {
            writeln!(self.out, "\t{directive}")?;
        }
        Ok(())
    }

    /// Writes the debug information `debug` describes with the code.
    pub(crate) fn describe(&mut self, debug: DebugWriter<'o, 'm, 'ir>) {
        self.debug = Some(debug);
    }

    /// The debug information's sections, after everything else.
    pub(crate) fn debug_sections(&mut self) -> fmt::Result {
        match &mut self.debug {
            | Some(debug) => debug.finish(self.out),
            | None => Ok(()),
        }
    }

    /// Records what each line of each function is for, as the function is
    /// written.
    pub(crate) fn record_listing(&mut self, recorder: ListingRecorder<'o>) {
        self.recorder = Some(recorder);
    }

    /// How many lines are written, for [`Self::record`].
    fn written(&self) -> u32 {
        self.recorder
            .as_ref()
            .map_or(0, |recorder| recorder.lines.get())
    }

    /// The lines written since `from` are `function`'s code for `source`.
    fn record(&mut self, from: u32, function: FuncId, source: InstSource) {
        if let Some(recorder) = &mut self.recorder {
            for line in from..recorder.lines.get() {
                (recorder.listing)(ListingLine {
                    line,
                    function,
                    source,
                });
            }
        }
    }

    /// Validate named BSS contents before either output path writes a file.
    /// GNU extension: GCC Common Variable Attributes, `section`.
    pub(crate) fn header(&mut self) -> Result<(), super::NativeError<'m>> {
        if self.elf {
            for (_, function) in self.module.functions() {
                if function.body.is_some()
                    && let Some(section) = function.attributes.section
                    && elf_section_type(section) == "nobits"
                {
                    return Err(SectionError {
                        section,
                        fixups: false,
                    }
                    .into());
                }
            }
            for (_, global) in self.module.globals() {
                if let Some(section) = global.attributes.section
                    && elf_section_type(section) == "nobits"
                    && let Some(GlobalInit::Bytes { bytes, relocations }) = global.init
                    && (!relocations.is_empty() || bytes.iter().any(|&byte| byte != 0))
                {
                    return Err(SectionError {
                        section,
                        fixups: !relocations.is_empty(),
                    }
                    .into());
                }
            }
        }
        writeln!(self.out, "\t.text")?;
        if let Some(debug) = &mut self.debug {
            debug.header(self.out)?;
        }
        // File-scope assembly follows verbatim, in source order and before
        // every function and object as Clang places it, in the syntax
        // `-masm` names (Intel's switched on for it), then AT&T syntax again.
        // GNU extension: GCC manual, "Basic Asm".
        let blocks = self.module.module_asm();
        if blocks.is_empty() {
            return Ok(());
        }
        writeln!(self.out, "{MODULE_ASM_START}")?;
        if self.intel_syntax {
            writeln!(self.out, "\t.intel_syntax noprefix")?;
        }
        for text in blocks {
            self.out.write_str(text)?;
            if !text.ends_with('\n') {
                writeln!(self.out)?;
            }
        }
        writeln!(self.out, "# End of file scope inline assembly")?;
        writeln!(self.out, "\t.att_syntax")?;
        Ok(())
    }

    /// One function: label, prologue, blocks, and the end of its unwind
    /// information. `arena` holds the function's scratch data.
    pub(crate) fn function(
        &mut self,
        id: FuncId,
        func: &MFunction<'_>,
        frame: &Frame<'_>,
        arena: &Bump,
    ) -> fmt::Result {
        let function = self.module.function(id);
        let name = Name(function.name);
        let align = function.align.map_or(4, |align| align.log2().max(4));
        // The support check and `native::emit` refuse landing pads where
        // there are no ELF unwind tables to name them in.
        let pads = self.elf && exceptions::has_landing_pads(func);
        match function.attributes.section {
            | _ if function.linkage.comdat() => self.comdat_section(
                function.attributes.section,
                ".text",
                if self.elf { "ax" } else { "xr" },
                false,
                name,
            )?,
            | Some(section) if self.elf => {
                let kind = elf_section_type(section);
                let flags = elf_section_flags(section, true, false);
                writeln!(
                    self.out,
                    "\t.section\t{},\"{flags}\",@{kind}",
                    Name(section)
                )?;
            },
            | Some(section) => writeln!(self.out, "\t.section\t{},\"xr\"", Name(section))?,
            | None => writeln!(self.out, "\t.text")?,
        }
        if self.elf {
            self.binding(name, function.linkage, function.attributes.visibility)?;
            writeln!(self.out, "\t.p2align\t{align}, 0x90")?;
            writeln!(self.out, "\t.type\t{name},@function")?;
            writeln!(self.out, "{name}:")?;
            if pads {
                self.function_start(id)?;
            }
            if let Some(debug) = &mut self.debug {
                let in_text = function.attributes.section.is_none() && !function.linkage.comdat();
                debug.begin_function(self.out, id, in_text)?;
            }
            // A handler has no caller to unwind to.
            if function.entry != EntryConvention::Interrupt {
                // Where LLVM selects `.debug_frame`: once, before the first
                // procedure, so after file-scope assembly, whose own
                // `.cfi_sections` the assembler's last one overrides.
                if self.unwind == Unwind::DebugFrame && !self.cfi_sections_written {
                    self.cfi_sections_written = true;
                    writeln!(self.out, "\t.cfi_sections .debug_frame")?;
                }
                self.cfi(format_args!(".cfi_startproc"))?;
                if pads {
                    self.begin_landing_pads(id)?;
                }
            }
        } else {
            self.coff_function(name, function.linkage)?;
            self.binding(name, function.linkage, function.attributes.visibility)?;
            writeln!(self.out, "\t.p2align\t{align}, 0x90")?;
            writeln!(self.out, "{name}:")?;
            self.seh(format_args!(".seh_proc\t{name}"))?;
        }
        if !self.elf {
            self.stubs.extend(func.indirect_symbols.iter().copied());
        }
        if let Some(debug) = &mut self.debug {
            debug.prologue(self.out, !frame.writes_prologue())?;
        }
        let from = self.written();
        if self.split_stack.on {
            if func.split_stack.is_some() {
                self.split_stack.checked = true;
            } else {
                self.split_stack.unchecked = true;
            }
        }
        if function.entry == EntryConvention::Interrupt {
            self.handler_prologue(frame)?;
        } else {
            if let Some(split) = func.split_stack {
                self.split_stack_check(id, frame, split)?;
            }
            self.prologue(frame, func.split_stack)?;
        }
        self.record(from, id, InstSource::Entry);
        let aligned = aligned_blocks(func, arena);
        for (index, block) in func.blocks.iter().enumerate() {
            let block_id = MBlock::new(index);
            if aligned[index] {
                writeln!(self.out, "{LOOP_ALIGNMENT}")?;
            }
            writeln!(self.out, "{}:", Label(id, block_id))?;
            for &(label, _) in func.labels.iter().filter(|&&(_, at)| at == block_id) {
                writeln!(self.out, "{}:", BlockLabel(id, label))?;
            }
            let next = (index + 1 < func.blocks.len()).then(|| MBlock::new(index + 1));
            debug_assert!(
                !func.tracks_sources || block.sources.len() == block.insts.len(),
                "each instruction keeps its source"
            );
            for (position, inst) in block.insts.iter().enumerate() {
                if let Some(debug) = &mut self.debug {
                    let source = block.sources.get(position).copied();
                    debug.instruction(self.out, id, source, index > 0 && position == 0)?;
                }
                let from = self.written();
                let call = pads && matches!(inst, MInst::Call { .. });
                if call {
                    self.call_site_start(id)?;
                }
                if let MInst::InlineAsm { index, .. } = *inst {
                    self.inline_asm(&func.asm[index as usize], id, frame)?;
                } else {
                    self.instruction(id, inst, frame, next)?;
                }
                if call {
                    let pad = match (inst, block.insts.last()) {
                        | (MInst::Call { guarded: true, .. }, Some(&MInst::Try { unwind, .. })) =>
                            Some(unwind),
                        | _ => None,
                    };
                    self.call_site_end(id, pad)?;
                }
                if let Some(&source) = block.sources.get(position) {
                    self.record(from, id, source);
                }
            }
        }
        if self.elf {
            if function.entry != EntryConvention::Interrupt {
                self.cfi(format_args!(".cfi_endproc"))?;
            }
            if let Some(debug) = &mut self.debug {
                debug.end_function(self.out, id, frame)?;
            }
            writeln!(self.out, "\t.size\t{name}, .-{name}")?;
        } else {
            self.seh(format_args!(".seh_endproc"))?;
        }
        // A COFF COMDAT function's tables stay in its section, so they are
        // written before the constants leave it.
        let after_code = !self.elf && function.linkage.comdat();
        if after_code {
            self.jump_tables(id, func)?;
        }
        if !func.constants.is_empty() {
            let section = if self.elf {
                "\t.section\t.rodata"
            } else {
                "\t.section\t.rdata,\"dr\""
            };
            writeln!(self.out, "{section}\n\t.p2align\t4")?;
            for (index, &bits) in func.constants.iter().enumerate() {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The constant is written as two 64-bit halves."
                )]
                let (low, high) = (bits as u64, (bits >> 64) as u64);
                writeln!(
                    self.out,
                    "{}:\n\t.quad\t{low:#x}\n\t.quad\t{high:#x}",
                    ConstantLabel(id, index)
                )?;
            }
        }
        if !after_code {
            self.jump_tables(id, func)?;
        }
        if pads {
            self.exception_table(id, name, function.linkage.comdat())?;
        }
        Ok(())
    }

    /// The jump tables of `func`, each entry the distance of its block from
    /// the table's start (`.long .LBB-.LJTI`), which is how GCC and LLVM
    /// write position-independent tables: an ELF `R_X86_64_PC32` or a COFF
    /// `IMAGE_REL_AMD64_REL32` against the code, resolved when the object is
    /// linked. They go in `.rodata` (`.rdata` on COFF). A table refers to
    /// its function's code, so it has to be discarded with a COMDAT
    /// function, or the linker meets a reference to a section it dropped:
    /// on ELF it joins the function's group, as LLVM's does (System V gABI,
    /// "Section Groups"), and on COFF it follows the code in the function's
    /// own section, where MSVC puts its tables; the caller writes it there
    /// before any other section starts (Microsoft Learn, "PE Format",
    /// COMDAT sections).
    ///
    /// An ELF function with a `section` attribute is in a section
    /// `--gc-sections` may drop apart from the rest, and a table in the
    /// shared `.rodata` would keep it: the section stays for any live
    /// function's table, and this one's entries refer to the code. Its
    /// tables go in `.rodata.<function>`, the name `-ffunction-sections`
    /// gives, which only the function refers to. A COFF linker collects
    /// COMDAT sections alone (LLD marks every other section live, and
    /// Microsoft's `/OPT:REF` removes unreferenced COMDATs), so there the
    /// shared `.rdata` keeps nothing more than the linker keeps anyway.
    fn jump_tables(&mut self, id: FuncId, func: &MFunction<'_>) -> fmt::Result {
        if func.tables.iter().all(|table| table.entries.is_empty()) {
            return Ok(());
        }
        let function = self.module.function(id);
        match (function.linkage.comdat(), self.elf) {
            | (true, true) =>
                self.comdat_section(None, ".rodata", "a", false, Name(function.name))?,
            // The function's section is still the current one.
            | (true, false) => {},
            | (false, true) if function.attributes.section.is_some() => {
                let name = Name(function.name);
                if name.plain() {
                    writeln!(self.out, "\t.section\t.rodata.{},\"a\",@progbits", name.0)?;
                } else {
                    writeln!(
                        self.out,
                        "\t.section\t\".rodata.{}\",\"a\",@progbits",
                        name.0
                    )?;
                }
            },
            | (false, true) => writeln!(self.out, "\t.section\t.rodata")?,
            | (false, false) => writeln!(self.out, "\t.section\t.rdata,\"dr\"")?,
        }
        writeln!(self.out, "\t.p2align\t2")?;
        let live = |(_, table): &(usize, &JumpTable<'_>)| !table.entries.is_empty();
        for (index, table) in func.tables.iter().enumerate().filter(live) {
            let label = JumpTableLabel(id, u32::try_from(index).expect("jump tables fit u32"));
            writeln!(self.out, "{label}:")?;
            for &entry in &table.entries {
                let block = table.targets[entry as usize];
                writeln!(self.out, "\t.long\t{}-{label}", Label(id, block))?;
            }
        }
        Ok(())
    }

    /// An inline assembly statement between `#APP` and `#NO_APP`, as GCC and
    /// Clang mark it: the template's AT&T alternative with each operand
    /// written as its modifier asks.
    /// GNU extension: GCC manual, "Extended Asm" and "x86 Operand
    /// Modifiers".
    fn inline_asm(
        &mut self,
        machine: &AsmMachine<'_>,
        func: FuncId,
        frame: &Frame<'_>,
    ) -> fmt::Result {
        let uid = self.asm_uid;
        self.asm_uid += 1;
        let module = self.module;
        let elf = self.elf;
        let memory = |mem: Mem| Op {
            operand: Operand::Mem(mem),
            width: Width::B64,
            frame,
            module,
            func,
            elf,
        };
        let out = &mut *self.out;
        writeln!(out, "{INLINE_ASM_START}")?;
        out.write_char('\t')?;
        let mut skip = false;
        for piece in asm_template_pieces(machine.template) {
            // Selection checked the template.
            let Ok(piece) = piece else { break };
            match piece {
                | AsmTemplatePiece::DialectOpen | AsmTemplatePiece::DialectClose => skip = false,
                | AsmTemplatePiece::DialectNext => skip = true,
                | _ if skip => {},
                | AsmTemplatePiece::Text(text) => out.write_str(text)?,
                | AsmTemplatePiece::UniqueId => write!(out, "{uid}")?,
                | AsmTemplatePiece::Operand { operand, modifier } =>
                    match machine.operands[operand as usize] {
                        | AsmLocation::Mem(mem) => {
                            let disp = if modifier == Some(b'H') { 8 } else { 0 };
                            write!(out, "{}", memory(mem.offset(disp)))?;
                        },
                        | location => write_asm_operand(out, module, location, modifier)?,
                    },
            }
        }
        writeln!(out, "\n#NO_APP")
    }

    /// The COMDAT section of a `selectany` or `linkonce` definition `name`:
    /// the requested section or `base`, keyed by the symbol, as Clang writes
    /// it. ELF names a group (`.text.f`, `"axG"`, `comdat`); COFF selects any
    /// one definition (`discard`), in a section MinGW suffixes with `$f`.
    /// ELF: System V gABI, "COMDAT Group"; COFF: Microsoft Learn, "PE
    /// Format", COMDAT sections.
    fn comdat_section(
        &mut self,
        section: Option<&str>,
        base: &str,
        flags: &str,
        nobits: bool,
        name: Name<'_>,
    ) -> fmt::Result {
        let suffix = match self.target {
            | Target::LinuxGnu | Target::LinuxMusl | Target::Wasm32Unknown | Target::Wasm32Wasi =>
                ".",
            | Target::WindowsGnu => "$",
            | Target::WindowsMsvc => "",
        };
        write!(self.out, "\t.section\t")?;
        match section {
            | Some(section) => write!(self.out, "{}", Name(section))?,
            | None if suffix.is_empty() => write!(self.out, "{base}")?,
            | None if name.plain() => write!(self.out, "{base}{suffix}{}", name.0)?,
            | None => write!(self.out, "\"{base}{suffix}{}\"", name.0)?,
        }
        if self.elf {
            let kind = section.map_or(if nobits { "nobits" } else { "progbits" }, elf_section_type);
            let flags = section.map_or(flags, |section| {
                elf_section_flags(section, flags.contains('x'), !flags.contains('w'))
            });
            writeln!(self.out, ",\"{flags}G\",@{kind},{name},comdat")
        } else {
            writeln!(self.out, ",\"{flags}\",discard,{name}")
        }
    }

    /// A common symbol (`-fcommon`): `.comm` with its size and alignment,
    /// in bytes on ELF and as a power of two on COFF, as Clang writes it,
    /// after its type and visibility on ELF.
    fn common(&mut self, name: Name<'_>, global: &crate::ir::Global<'_>) -> fmt::Result {
        if self.elf {
            self.binding(name, Linkage::Internal, global.attributes.visibility)?;
            writeln!(self.out, "\t.type\t{name},@object")?;
            writeln!(
                self.out,
                "\t.comm\t{name},{},{}",
                global.size,
                global.align.bytes()
            )
        } else {
            // Microsoft's linker aligns a communal symbol by its size, so
            // LLVM rounds the size up to the alignment on the MSVC target.
            let size = if self.target == Target::WindowsMsvc {
                global.size.max(global.align.bytes())
            } else {
                global.size
            };
            writeln!(self.out, "\t.comm\t{name},{size},{}", global.align.log2())?;
            // A COFF common symbol carries no alignment; MinGW's linker
            // reads it from an `-aligncomm` directive, as LLVM writes one
            // for any alignment above a byte.
            if self.target == Target::WindowsGnu && global.align.log2() != 0 {
                writeln!(
                    self.out,
                    "\t.section\t.drectve,\"yni\"\n\t.ascii\t\" -aligncomm:{},{}\"",
                    name.0,
                    global.align.log2()
                )?;
            }
            Ok(())
        }
    }

    /// A symbol's binding and, on ELF, its visibility: `.globl` for an
    /// external one, `.weak` for a weak one, nothing for an internal one.
    /// A COMDAT definition is global on COFF, where its section selects one
    /// copy, and weak on ELF, as Clang writes it.
    fn binding(&mut self, name: Name<'_>, linkage: Linkage, visibility: Visibility) -> fmt::Result {
        match linkage {
            | Linkage::Weak => writeln!(self.out, "\t.weak\t{name}")?,
            | Linkage::SelectAny | Linkage::LinkOnce if self.elf =>
                writeln!(self.out, "\t.weak\t{name}")?,
            | Linkage::External | Linkage::SelectAny | Linkage::LinkOnce | Linkage::Common =>
                writeln!(self.out, "\t.globl\t{name}")?,
            | Linkage::Internal => {},
        }
        match visibility {
            | Visibility::Hidden if self.elf => writeln!(self.out, "\t.hidden\t{name}"),
            | Visibility::Protected if self.elf => writeln!(self.out, "\t.protected\t{name}"),
            | _ => Ok(()),
        }
    }

    /// The COFF symbol record of a function: external storage class 2, or
    /// static 3, and the function type 32.
    fn coff_function(&mut self, name: Name<'_>, linkage: Linkage) -> fmt::Result {
        let class = if linkage == Linkage::Internal { 3 } else { 2 };
        writeln!(
            self.out,
            "\t.def\t{name};\n\t.scl\t{class};\n\t.type\t32;\n\t.endef"
        )
    }

    /// The `-fsplit-stack` check before the prologue, as GCC writes it
    /// (`ix86_expand_split_stack_prologue`): `%rsp`, less the frame from
    /// [`SPLIT_STACK_AVAILABLE`] bytes on, against the thread's limit; if
    /// the segment is too small, `__morestack` gets the frame's size in
    /// `%r10` and the bytes of stack arguments to copy in `%r11`, allocates
    /// a segment, and calls the code after the `retq` that follows its call
    /// on it. When the function returns there, `__morestack` releases the
    /// segment and returns to that `retq`, which returns to the caller.
    /// The CFA stays `%rsp + 8` throughout, the CIE's rule: `__morestack`'s
    /// own call-frame information steps over the `retq` to the caller.
    ///
    /// The first bytes are `cmpq %fs:0x70, %rsp` or `leaq -N(%rsp), %r11`
    /// with a 32-bit displacement, the forms a linker (gold, LLD) rewrites
    /// to reserve more stack where the function calls code without split
    /// stacks, and `__morestack_non_split` recognizes a variadic function by
    /// the `leaq 24(%rbp), %r11` right after the `retq`, which finds the
    /// caller's stack arguments through `__morestack`'s frame: such a
    /// function keeps where its variable arguments start in `%r11`, for the
    /// prologue to store ([`FrameObject::IncomingBase`]). A nested
    /// function's static chain waits in `%rax`, which `__morestack` keeps.
    /// GNU extension: GCC manual, "Code Gen Options", `-fsplit-stack`;
    /// libgcc `config/i386/morestack.S`; LLVM
    /// `X86FrameLowering::adjustForSegmentedStacks`; LLD
    /// `X86_64::adjustPrologueForCrossSplitStack`.
    fn split_stack_check(
        &mut self,
        id: FuncId,
        frame: &Frame<'_>,
        split: SplitStack,
    ) -> fmt::Result {
        let bytes = frame.split_stack_bytes();
        let uid = id.index();
        if bytes < SPLIT_STACK_AVAILABLE {
            writeln!(self.out, "\tcmpq\t%fs:{STACK_LIMIT}, %rsp")?;
        } else {
            writeln!(self.out, "\tleaq\t-{bytes}(%rsp), %r11")?;
            writeln!(self.out, "\tcmpq\t%fs:{STACK_LIMIT}, %r11")?;
        }
        writeln!(self.out, "\tjae\t.LMS{uid}")?;
        if split.chain {
            writeln!(self.out, "\tmovq\t%r10, %rax")?;
        }
        writeln!(self.out, "\tmovl\t${bytes}, %r10d")?;
        writeln!(self.out, "\tmovl\t${}, %r11d", split.arguments)?;
        writeln!(self.out, "\tcallq\t__morestack\n\tretq")?;
        if split.chain {
            writeln!(self.out, "\tmovq\t%rax, %r10")?;
        }
        if split.variadic_base {
            writeln!(self.out, "\tleaq\t24(%rbp), %r11\n\tjmp\t.LMSB{uid}")?;
            writeln!(self.out, ".LMS{uid}:\n\tleaq\t8(%rsp), %r11\n.LMSB{uid}:")
        } else {
            writeln!(self.out, ".LMS{uid}:")
        }
    }

    /// A dynamic allocation under `-fsplit-stack`
    /// ([`Callee::SplitStackAllocate`]): the new `%rsp` against the limit at
    /// `%fs:0x70`, as the prologue's check compares it, and past it a block
    /// from libgcc's `__morestack_allocate_stack_space`, which is hidden in
    /// libgcc's archive, so the call binds locally.
    fn split_stack_allocate(&mut self, id: FuncId, frame: &Frame<'_>) -> fmt::Result {
        let (function, number) = (id.index(), self.split_uid);
        self.split_uid += 1;
        let (_, above) = frame.address(FrameObject::OutgoingEnd);
        writeln!(self.out, "\tmovq\t%rsp, %rax\n\tsubq\t%rdi, %rax")?;
        writeln!(
            self.out,
            "\tcmpq\t%fs:{STACK_LIMIT}, %rax\n\tjb\t.LMSA{function}_{number}"
        )?;
        writeln!(self.out, "\tmovq\t%rax, %rsp\n\tleaq\t{above}(%rsp), %rax")?;
        writeln!(
            self.out,
            "\tjmp\t.LMSD{function}_{number}\n.LMSA{function}_{number}:"
        )?;
        writeln!(
            self.out,
            "\tcallq\t__morestack_allocate_stack_space\n.LMSD{function}_{number}:"
        )
    }

    /// The notes that tell the linker this object's code checks the stack
    /// limit (`.note.GNU-split-stack`), and that some does not
    /// (`.note.GNU-no-split-stack`), so that it adjusts the check of a
    /// function that calls code without one, as LLVM writes them.
    fn split_stack_notes(&mut self) -> fmt::Result {
        let SplitNotes {
            checked, unchecked, ..
        } = self.split_stack;
        if checked {
            writeln!(self.out, "\t.section\t.note.GNU-split-stack,\"\",@progbits")?;
            if unchecked {
                writeln!(
                    self.out,
                    "\t.section\t.note.GNU-no-split-stack,\"\",@progbits"
                )?;
            }
        }
        Ok(())
    }

    fn prologue(&mut self, frame: &Frame<'_>, split: Option<SplitStack>) -> fmt::Result {
        let size = frame.allocation();
        let mut cfa = 8;
        for (index, &register) in frame.saved.iter().enumerate() {
            writeln!(self.out, "\tpushq\t%{}", register.name(Width::B64))?;
            cfa += 8;
            if self.elf {
                // Once `%rbp` links the frame, the CFA is 16 bytes above it.
                if !(frame.chain && index > 0) {
                    self.cfi(format_args!(".cfi_def_cfa_offset {cfa}"))?;
                }
                self.cfi(format_args!(
                    ".cfi_offset %{}, -{cfa}",
                    register.name(Width::B64)
                ))?;
            } else {
                self.seh(format_args!(".seh_pushreg %{}", register.name(Width::B64)))?;
            }
            if frame.chain && index == 0 {
                writeln!(self.out, "\tmovq\t%rsp, %rbp")?;
                self.cfi(format_args!(".cfi_def_cfa_register %rbp"))?;
            }
        }
        if size > 0 {
            if !self.elf && size >= 4096 {
                let probe = if self.target == Target::WindowsMsvc {
                    "__chkstk"
                } else {
                    "___chkstk_ms"
                };
                writeln!(self.out, "\tmovl\t${size}, %eax")?;
                writeln!(self.out, "\tcallq\t{probe}")?;
                writeln!(self.out, "\tsubq\t%rax, %rsp")?;
            } else {
                writeln!(self.out, "\tsubq\t${size}, %rsp")?;
            }
            if !self.elf {
                self.seh(format_args!(".seh_stackalloc {size}"))?;
            } else if !frame.chain {
                self.cfi(format_args!(".cfi_def_cfa_offset {}", frame.cfa_offset()))?;
            }
        }
        for &(register, offset) in &frame.saved_xmm {
            let name = register.name(Width::B64);
            writeln!(self.out, "\tmovaps\t%{name}, {offset}(%rsp)")?;
            if !self.elf {
                self.seh(format_args!(".seh_savexmm %{name}, {offset}"))?;
            }
        }
        if frame.rbp_based && !frame.chain {
            writeln!(self.out, "\tmovq\t%rsp, %rbp")?;
            if self.elf {
                self.cfi(format_args!(".cfi_def_cfa_register %rbp"))?;
            } else {
                self.seh(format_args!(".seh_setframe %rbp, 0"))?;
            }
        }
        if !self.elf {
            self.seh(format_args!(".seh_endprologue"))?;
        }
        // The check left where the stack arguments start in `%r11`, which
        // the guard's copy then takes.
        if split.is_some_and(|split| split.variadic_base) {
            let (base, offset) = frame.address(FrameObject::IncomingBase);
            writeln!(
                self.out,
                "\tmovq\t%r11, {offset}(%{})",
                base.name(Width::B64)
            )?;
        }
        self.store_guard(frame)?;
        // The outgoing arguments start at `%rsp`; an over-aligned copy
        // among them needs that address aligned as the copy is.
        if frame.realign > 16 {
            writeln!(self.out, "\tandq\t$-{}, %rsp", frame.realign)?;
        }
        Ok(())
    }

    /// A handler's entry, as `frame.rs` lays it out; `%rax` keeps the entry
    /// `%rsp`, which instruction selection takes the parameters from. LLVM's
    /// `x86_intrcc` clears the direction flag too, since nothing says what the
    /// interrupted code left in it.
    /// GNU extension: GCC manual, "x86 Function Attributes", `interrupt`.
    fn handler_prologue(&mut self, frame: &Frame<'_>) -> fmt::Result {
        writeln!(self.out, "\tcld")?;
        for &register in &frame.saved {
            writeln!(self.out, "\tpushq\t%{}", register.name(Width::B64))?;
        }
        let pushed = 8 * frame.saved.len();
        writeln!(self.out, "\tleaq\t{pushed}(%rsp), %rax")?;
        writeln!(self.out, "\tandq\t$-16, %rsp")?;
        writeln!(self.out, "\tsubq\t${}, %rsp", frame.size)?;
        writeln!(self.out, "\tmovq\t%rax, {}(%rsp)", frame.entry_rsp)?;
        for &(register, offset) in &frame.saved_xmm {
            writeln!(
                self.out,
                "\tmovaps\t%{}, {offset}(%rsp)",
                register.name(Width::B64)
            )?;
        }
        writeln!(self.out, "\tmovq\t%rsp, %rbp")?;
        if frame.realign > 16 {
            writeln!(self.out, "\tandq\t$-{}, %rsp", frame.realign)?;
        }
        Ok(())
    }

    /// A handler's return: the registers back, the error code popped, then
    /// `iretq`, or `uiret` where the processor has user interrupts, which
    /// the processor's frame tells where to resume.
    fn handler_epilogue(&mut self, frame: &Frame<'_>, error_code: bool) -> fmt::Result {
        for &(register, offset) in &frame.saved_xmm {
            writeln!(
                self.out,
                "\tmovaps\t{offset}(%rbp), %{}",
                register.name(Width::B64)
            )?;
        }
        writeln!(self.out, "\tmovq\t{}(%rbp), %rsp", frame.entry_rsp)?;
        writeln!(self.out, "\tleaq\t-{}(%rsp), %rsp", 8 * frame.saved.len())?;
        for &register in frame.saved.iter().rev() {
            writeln!(self.out, "\tpopq\t%{}", register.name(Width::B64))?;
        }
        if error_code {
            writeln!(self.out, "\tleaq\t8(%rsp), %rsp")?;
        }
        let name = if self.module.user_interrupts() {
            "uiret"
        } else {
            "iretq"
        };
        writeln!(self.out, "\t{name}")
    }

    /// The stack protector's prologue: the C library's canary, which glibc
    /// and musl keep at `%fs:40` in the thread's control block, copied to
    /// the guard slot through `%r11`, which no argument occupies.
    /// x86-64 psABI §3.2.3 (`%r11` is a temporary register); glibc
    /// `sysdeps/x86_64/nptl/tls.h` (`stack_guard` at offset 0x28).
    fn store_guard(&mut self, frame: &Frame<'_>) -> fmt::Result {
        let Some((base, offset)) = frame.guard() else {
            return Ok(());
        };
        let base = base.name(Width::B64);
        writeln!(self.out, "\tmovq\t%fs:40, %r11")?;
        writeln!(self.out, "\tmovq\t%r11, {offset}(%{base})")
    }

    /// The stack protector's check before a return or a sibling call's
    /// jump, while the frame is still in place: a guard that no longer
    /// equals the canary calls `__stack_chk_fail`, which does not return.
    /// It compares through `%r11`, which no value is returned in, or, where
    /// a sibling call passes something there, through `%r10` or `%rax`,
    /// whichever it leaves free (`isel/sibling.rs` makes sure one is).
    fn check_guard(&mut self, frame: &Frame<'_>, busy: PRegSet) -> fmt::Result {
        let Some((base, offset)) = frame.guard() else {
            return Ok(());
        };
        let scratch = [PReg::R11, PReg::R10, PReg::Rax]
            .into_iter()
            .find(|&register| !busy.contains(register))
            .expect("a sibling call leaves a guard register free")
            .name(Width::B64);
        let uid = self.guard_uid;
        self.guard_uid += 1;
        let base = base.name(Width::B64);
        writeln!(self.out, "\tmovq\t{offset}(%{base}), %{scratch}")?;
        writeln!(self.out, "\txorq\t%fs:40, %{scratch}")?;
        writeln!(self.out, "\tje\t.LSSP{uid}")?;
        writeln!(self.out, "\tcallq\t__stack_chk_fail@PLT")?;
        writeln!(self.out, ".LSSP{uid}:")
    }

    /// The epilogue of a `return`, or with `jump` of a sibling call, which
    /// leaves by a jump to its callee instead of `ret` once the frame is
    /// gone (`isel/sibling.rs`).
    fn epilogue(&mut self, frame: &Frame<'_>, jump: Option<(Callee, PRegSet)>) -> fmt::Result {
        self.check_guard(
            frame,
            jump.map_or(PRegSet::EMPTY, |(callee, uses)| match callee {
                | Callee::Reg(reg) => uses.with(reg.phys()),
                | _ => uses,
            }),
        )?;
        let size = frame.allocation();
        if self.elf {
            self.cfi(format_args!(".cfi_remember_state"))?;
        }
        let mut cfa = frame.cfa_offset();
        let (base, shift) = if frame.rbp_based {
            ("rbp", i64::from(frame.rbp_offset()))
        } else {
            ("rsp", 0)
        };
        for &(register, offset) in &frame.saved_xmm {
            writeln!(
                self.out,
                "\tmovaps\t{}(%{base}), %{}",
                i64::from(offset) - shift,
                register.name(Width::B64)
            )?;
        }
        if frame.chain {
            return self.linked_epilogue(frame, jump.map(|(callee, _)| callee));
        }
        if frame.rbp_based {
            writeln!(self.out, "\tleaq\t{size}(%rbp), %rsp")?;
            cfa -= size;
            if self.elf {
                self.cfi(format_args!(".cfi_def_cfa %rsp, {cfa}"))?;
            }
        } else if size > 0 {
            writeln!(self.out, "\taddq\t${size}, %rsp")?;
            cfa -= size;
            if self.elf {
                self.cfi(format_args!(".cfi_def_cfa_offset {cfa}"))?;
            }
        }
        for &register in frame.saved.iter().rev() {
            writeln!(self.out, "\tpopq\t%{}", register.name(Width::B64))?;
            cfa -= 8;
            if self.elf {
                self.cfi(format_args!(".cfi_def_cfa_offset {cfa}"))?;
            }
        }
        self.leave(jump.map(|(callee, _)| callee))?;
        if self.elf {
            self.cfi(format_args!(".cfi_restore_state"))?;
        }
        Ok(())
    }

    /// The last instruction of an epilogue: `ret`, or a sibling call's jump
    /// to `callee`, which takes the place of a `call` and spells its target
    /// as one would (through the PLT where the symbol may be preempted, the
    /// import stub on COFF). On Win64 an indirect jump is `rex64 jmpq`, the
    /// form the unwinder takes for an epilogue's end (Microsoft Learn, "x64
    /// prolog and epilog"), as LLVM's `TAILJMPr64_REX` is; a direct one is a
    /// `jmp` to a label, which it also accepts.
    fn leave(&mut self, jump: Option<Callee>) -> fmt::Result {
        let Some(callee) = jump else {
            return writeln!(self.out, "\tretq");
        };
        let rex = if self.elf { "" } else { "\trex64\n" };
        match callee {
            | Callee::Symbol(SymbolRef::Ir(symbol))
                if !self.elf
                    && (imported(self.module, symbol) || weak_declaration(self.module, symbol)) =>
                writeln!(
                    self.out,
                    "\trex64\n\tjmpq\t*{}(%rip)",
                    Stub::of(self.module, symbol)
                ),
            | Callee::Symbol(symbol) => {
                let name = symbol_name(self.module, symbol);
                let plt = self.elf && !binds_locally(self.module, symbol, self.pic);
                writeln!(self.out, "\tjmp\t{name}{}", if plt { "@PLT" } else { "" })
            },
            | Callee::Reg(target) => writeln!(
                self.out,
                "{rex}\tjmpq\t*%{}",
                target.phys().name(Width::B64)
            ),
            | Callee::TlsGetAddr { .. } | Callee::SplitStackAllocate =>
                unreachable!("no sibling call reaches a runtime sequence"),
        }
    }

    /// The rest of an epilogue whose `%rbp` links the frame: `%rsp` back to
    /// the pushes, from `%rbp` if `%rsp` moved, then the pops. The CFA stays
    /// 16 bytes above `%rbp` until its pop, as in GCC's and Clang's
    /// epilogues.
    fn linked_epilogue(&mut self, frame: &Frame<'_>, jump: Option<Callee>) -> fmt::Result {
        let others = 8 * (frame.saved.len() - 1);
        if frame.rbp_based {
            writeln!(self.out, "\tleaq\t-{others}(%rbp), %rsp")?;
        } else if frame.allocation() > 0 {
            writeln!(self.out, "\taddq\t${}, %rsp", frame.allocation())?;
        }
        for &register in frame.saved.iter().rev() {
            writeln!(self.out, "\tpopq\t%{}", register.name(Width::B64))?;
        }
        self.cfi(format_args!(".cfi_def_cfa %rsp, 8"))?;
        self.leave(jump)?;
        self.cfi(format_args!(".cfi_restore_state"))
    }

    /// One instruction; `next` is the block laid out after this one, which
    /// a branch reaches by falling through.
    fn instruction(
        &mut self,
        func: FuncId,
        inst: &MInst,
        frame: &Frame<'_>,
        next: Option<MBlock>,
    ) -> fmt::Result {
        let out = &mut *self.out;
        let at = |operand: Operand, width: Width| Op {
            operand,
            width,
            frame,
            module: self.module,
            func,
            elf: self.elf,
        };
        let reg = |reg: Reg, width: Width| RegName(reg.phys(), width);
        match *inst {
            | MInst::Mov { width, dst, src } => writeln!(
                out,
                "\tmov{}\t{}, {}",
                width.suffix(),
                at(src, width),
                reg(dst, width)
            ),
            | MInst::MovImm64 { dst, imm } =>
                writeln!(out, "\tmovabsq\t${imm}, {}", reg(dst, Width::B64)),
            | MInst::Store { width, dst, src } => writeln!(
                out,
                "\tmov{}\t{}, {}",
                width.suffix(),
                at(src, width),
                at(Operand::Mem(dst), width)
            ),
            | MInst::Lea { dst, addr } => writeln!(
                out,
                "\tleaq\t{}, {}",
                at(Operand::Mem(addr), Width::B64),
                reg(dst, Width::B64)
            ),
            | MInst::Extend {
                signed,
                from,
                to,
                dst,
                src,
            } => {
                let (mnemonic, dst_width) = match (signed, from, to) {
                    | (false, Width::B8, _) => ("movzbl", Width::B32),
                    | (false, Width::B16, _) => ("movzwl", Width::B32),
                    | (false, _, _) => ("movl", Width::B32),
                    | (true, Width::B8, Width::B64) => ("movsbq", Width::B64),
                    | (true, Width::B8, _) => ("movsbl", Width::B32),
                    | (true, Width::B16, Width::B64) => ("movswq", Width::B64),
                    | (true, Width::B16, _) => ("movswl", Width::B32),
                    | (true, _, _) => ("movslq", Width::B64),
                };
                writeln!(
                    out,
                    "\t{mnemonic}\t{}, {}",
                    at(src, from),
                    reg(dst, dst_width)
                )
            },
            | MInst::Alu {
                op,
                width,
                dst,
                src,
            } => writeln!(
                out,
                "\t{}{}\t{}, {}",
                op.name(),
                width.suffix(),
                at(src, width),
                reg(dst, width)
            ),
            | MInst::Imul3 {
                width,
                dst,
                src,
                imm,
            } => writeln!(
                out,
                "\timul{}\t${imm}, {}, {}",
                width.suffix(),
                reg(src, width),
                reg(dst, width)
            ),
            | MInst::Cmp { width, lhs, rhs } => writeln!(
                out,
                "\tcmp{}\t{}, {}",
                width.suffix(),
                at(rhs, width),
                reg(lhs, width)
            ),
            | MInst::Test { width, lhs, rhs } => writeln!(
                out,
                "\ttest{}\t{}, {}",
                width.suffix(),
                reg(rhs, width),
                reg(lhs, width)
            ),
            | MInst::Shift {
                op,
                width,
                dst,
                amount,
            } => match amount {
                | ShiftAmount::Imm(count) => writeln!(
                    out,
                    "\t{}{}\t${count}, {}",
                    op.name(),
                    width.suffix(),
                    reg(dst, width)
                ),
                | ShiftAmount::Cl => writeln!(
                    out,
                    "\t{}{}\t%cl, {}",
                    op.name(),
                    width.suffix(),
                    reg(dst, width)
                ),
            },
            | MInst::Unary { op, width, dst } => writeln!(
                out,
                "\t{}{}\t{}",
                op.name(),
                width.suffix(),
                reg(dst, width)
            ),
            | MInst::BitScan {
                reverse,
                width,
                dst,
                src,
            } => writeln!(
                out,
                "\t{}{}\t{}, {}",
                if reverse { "bsr" } else { "bsf" },
                width.suffix(),
                reg(src, width),
                reg(dst, width)
            ),
            | MInst::SignExtendAx { width } => writeln!(
                out,
                "\t{}",
                if width == Width::B64 { "cqto" } else { "cltd" }
            ),
            | MInst::Div {
                signed,
                width,
                divisor,
            } => writeln!(
                out,
                "\t{}{}\t{}",
                if signed { "idiv" } else { "div" },
                width.suffix(),
                reg(divisor, width)
            ),
            | MInst::MulWide { width, src } =>
                writeln!(out, "\tmul{}\t{}", width.suffix(), reg(src, width)),
            | MInst::Setcc { cond, dst } =>
                writeln!(out, "\tset{}\t{}", cond.name(), reg(dst, Width::B8)),
            | MInst::Cmov {
                cond,
                width,
                dst,
                src,
            } => writeln!(
                out,
                "\tcmov{}{}\t{}, {}",
                cond.name(),
                width.suffix(),
                reg(src, width),
                reg(dst, width)
            ),
            | MInst::Call { callee, .. } => match callee {
                | Callee::Symbol(SymbolRef::Ir(symbol))
                    if !self.elf
                        && (imported(self.module, symbol)
                            || weak_declaration(self.module, symbol)) =>
                    writeln!(out, "\tcallq\t*{}(%rip)", Stub::of(self.module, symbol)),
                | Callee::Symbol(symbol) => {
                    let name = symbol_name(self.module, symbol);
                    let plt = self.elf && !binds_locally(self.module, symbol, self.pic);
                    writeln!(out, "\tcallq\t{name}{}", if plt { "@PLT" } else { "" })
                },
                | Callee::Reg(target) => writeln!(out, "\tcallq\t*{}", reg(target, Width::B64)),
                // The prefixes pad the sequence to the 16 bytes the linker
                // rewrites for an executable's symbol (Drepper, "ELF Handling
                // For Thread-Local Storage", §4.1, x86-64), as Clang writes
                // them.
                | Callee::TlsGetAddr {
                    symbol,
                    model: DynamicTls::General,
                } => {
                    let name = symbol_name(self.module, symbol);
                    writeln!(out, "\tdata16\n\tleaq\t{name}@TLSGD(%rip), %rdi")?;
                    writeln!(
                        out,
                        "\tdata16\n\tdata16\n\trex64\n\tcallq\t__tls_get_addr@PLT"
                    )
                },
                | Callee::TlsGetAddr {
                    symbol,
                    model: DynamicTls::Local,
                } => writeln!(
                    out,
                    "\tleaq\t{}@TLSLD(%rip), %rdi\n\tcallq\t__tls_get_addr@PLT",
                    symbol_name(self.module, symbol)
                ),
                | Callee::SplitStackAllocate => self.split_stack_allocate(func, frame),
            },
            | MInst::XMov { width, dst, src } => match src {
                | Operand::Reg(src) =>
                    writeln!(out, "\tmovaps\t{}, {}", reg(src, width), reg(dst, width)),
                | src => writeln!(
                    out,
                    "\t{}\t{}, {}",
                    scalar("movs", width),
                    at(src, width),
                    reg(dst, width)
                ),
            },
            | MInst::Move128 {
                load,
                reg: xmm,
                mem,
            } =>
                if load {
                    writeln!(
                        out,
                        "\tmovups\t{}, {}",
                        at(Operand::Mem(mem), Width::B64),
                        reg(xmm, Width::B64)
                    )
                } else {
                    writeln!(
                        out,
                        "\tmovups\t{}, {}",
                        reg(xmm, Width::B64),
                        at(Operand::Mem(mem), Width::B64)
                    )
                },
            | MInst::Vector { .. }
            | MInst::VZero { .. }
            | MInst::StringCompare { .. }
            | MInst::Xgetbv
            | MInst::Fma { .. }
            | MInst::Rdtsc
            | MInst::Random { .. } => vector_instruction(out, *inst, None),
            | MInst::VectorMove { mem, .. } =>
                vector_instruction(out, *inst, Some(&at(Operand::Mem(mem), Width::B64))),
            | MInst::XStore { width, dst, src } => writeln!(
                out,
                "\t{}\t{}, {}",
                scalar("movs", width),
                reg(src, width),
                at(Operand::Mem(dst), width)
            ),
            | MInst::XZero { dst } => writeln!(
                out,
                "\txorps\t{}, {}",
                reg(dst, Width::B64),
                reg(dst, Width::B64)
            ),
            | MInst::XAlu {
                op,
                width,
                dst,
                src,
            } => writeln!(
                out,
                "\t{}\t{}, {}",
                op.name(width),
                at(src, width),
                reg(dst, width)
            ),
            | MInst::Ucomi {
                width,
                signaling,
                lhs,
                rhs,
            } => writeln!(
                out,
                "\t{}\t{}, {}",
                scalar(if signaling { "comis" } else { "ucomis" }, width),
                reg(rhs, width),
                reg(lhs, width)
            ),
            | MInst::IntToFloat {
                int,
                float,
                dst,
                src,
            } => writeln!(
                out,
                "\t{}{}\t{}, {}",
                scalar("cvtsi2s", float),
                int.suffix(),
                reg(src, int),
                reg(dst, float)
            ),
            | MInst::FloatToInt {
                float,
                int,
                truncate,
                dst,
                src,
            } => writeln!(
                out,
                "\t{}2si\t{}, {}",
                scalar(if truncate { "cvtts" } else { "cvts" }, float),
                reg(src, float),
                reg(dst, int)
            ),
            | MInst::FloatToFloat { from, dst, src } => writeln!(
                out,
                "\t{}\t{}, {}",
                if from == Width::B32 {
                    "cvtss2sd"
                } else {
                    "cvtsd2ss"
                },
                reg(src, from),
                reg(dst, from)
            ),
            | MInst::MovGx { width, dst, src } => writeln!(
                out,
                "\t{}\t{}, {}",
                if width == Width::B64 { "movq" } else { "movd" },
                reg(src, width),
                reg(dst, width)
            ),
            | MInst::ShiftDouble {
                left,
                dst,
                src,
                amount,
            } => {
                let mnemonic = if left { "shldq" } else { "shrdq" };
                match amount {
                    | ShiftAmount::Imm(count) => writeln!(
                        out,
                        "\t{mnemonic}\t${count}, {}, {}",
                        reg(src, Width::B64),
                        reg(dst, Width::B64)
                    ),
                    | ShiftAmount::Cl => writeln!(
                        out,
                        "\t{mnemonic}\t%cl, {}, {}",
                        reg(src, Width::B64),
                        reg(dst, Width::B64)
                    ),
                }
            },
            | MInst::RepMovsb => writeln!(out, "\trep movsb"),
            | MInst::RepStosb => writeln!(out, "\trep stosb"),
            | MInst::Mfence => writeln!(out, "\tmfence"),
            | MInst::Xchg {
                width,
                reg: src,
                mem,
            } => writeln!(
                out,
                "\txchg{}\t{}, {}",
                width.suffix(),
                reg(src, width),
                at(Operand::Mem(mem), width)
            ),
            | MInst::LockXadd {
                width,
                reg: src,
                mem,
            } => writeln!(
                out,
                "\tlock xadd{}\t{}, {}",
                width.suffix(),
                reg(src, width),
                at(Operand::Mem(mem), width)
            ),
            | MInst::LockAlu {
                op,
                width,
                mem,
                src,
            } => writeln!(
                out,
                "\tlock {}{}\t{}, {}",
                op.name(),
                width.suffix(),
                at(src, width),
                at(Operand::Mem(mem), width)
            ),
            | MInst::LockCmpxchg { width, mem, src } => writeln!(
                out,
                "\tlock cmpxchg{}\t{}, {}",
                width.suffix(),
                reg(src, width),
                at(Operand::Mem(mem), width)
            ),
            | MInst::Jmp { target } | MInst::Try { normal: target, .. } =>
                if Some(target) == next {
                    Ok(())
                } else {
                    writeln!(out, "\tjmp\t{}", Label(func, target))
                },
            | MInst::Jcc {
                cond,
                taken,
                not_taken,
            } =>
                if Some(not_taken) == next {
                    writeln!(out, "\tj{}\t{}", cond.name(), Label(func, taken))
                } else if Some(taken) == next {
                    writeln!(
                        out,
                        "\tj{}\t{}",
                        cond.negated().name(),
                        Label(func, not_taken)
                    )
                } else {
                    writeln!(out, "\tj{}\t{}", cond.name(), Label(func, taken))?;
                    writeln!(out, "\tjmp\t{}", Label(func, not_taken))
                },
            | MInst::JmpIndirect { target, .. } | MInst::JmpTable { target, .. } =>
                writeln!(out, "\tjmpq\t*{}", reg(target, Width::B64)),
            | MInst::ThreadPointer { dst } => {
                let pointer = if self.elf { "%fs:0" } else { "%gs:88" };
                writeln!(out, "\tmovq\t{pointer}, {}", reg(dst, Width::B64))
            },
            | MInst::TlsLea {
                dst,
                base,
                symbol,
                offset,
            } => {
                let offset = match offset {
                    | TlsOffset::Module => "DTPOFF",
                    | TlsOffset::Thread if self.elf => "TPOFF",
                    | TlsOffset::Thread => "SECREL32",
                };
                writeln!(
                    out,
                    "\tleaq\t{}@{offset}({}), {}",
                    symbol_name(self.module, symbol),
                    reg(base, Width::B64),
                    reg(dst, Width::B64)
                )
            },
            | MInst::X87Load { format, mem } => writeln!(
                out,
                "\t{}\t{}",
                format.load(),
                at(Operand::Mem(mem), Width::B64)
            ),
            | MInst::X87Store { format, mem } => writeln!(
                out,
                "\t{}\t{}",
                format.store(),
                at(Operand::Mem(mem), Width::B64)
            ),
            | MInst::X87Arith { op } => writeln!(out, "\t{}\t%st(1), %st", op.name()),
            | MInst::X87Pop => writeln!(out, "\tfstp\t%st(0)"),
            | MInst::X87Compare { signaling } => writeln!(
                out,
                "\t{}\t%st(1), %st",
                if signaling { "fcomip" } else { "fucomip" }
            ),
            | MInst::X87ControlWord { store, mem } | MInst::Mxcsr { store, mem } => {
                let (mnemonic, width) = control_register(inst, store);
                writeln!(out, "\t{mnemonic}\t{}", at(Operand::Mem(mem), width))
            },
            | MInst::Ret { .. } => match frame.entry {
                // Control running off a naked body has no epilogue to return
                // through, and GCC ends it the same way.
                | EntryConvention::Naked => writeln!(out, "\tud2"),
                | EntryConvention::Interrupt => {
                    let signature = self.module.function(func).signature;
                    let error_code = self.module.signature(signature).params.len() == 2;
                    self.handler_epilogue(frame, error_code)
                },
                | EntryConvention::C | EntryConvention::PreserveRegisters =>
                    self.epilogue(frame, None),
            },
            | MInst::TailCall { callee, uses } => self.epilogue(frame, Some((callee, uses))),
            | MInst::InlineAsm { .. } => unreachable!("inline assembly is written apart"),
            | MInst::Ud2 => writeln!(out, "\tud2"),
            | MInst::Int3 => writeln!(out, "\tint3"),
            // LLVM's `EH_SjLj_SetJmp` expansion, with the resume block in
            // line.
            | MInst::SjljSetjmp { .. } => {
                let uid = self.resume_uid;
                self.resume_uid += 1;
                writeln!(out, "\tleaq\t.LSJ{uid}(%rip), %rax")?;
                writeln!(out, "\tmovq\t%rax, 8(%rdi)")?;
                writeln!(out, "\txorl\t%eax, %eax")?;
                writeln!(out, "\tjmp\t.LSJE{uid}")?;
                writeln!(out, ".LSJ{uid}:")?;
                // `%rbp` holds the frame address, a fixed distance above
                // the address the frame's objects are relative to.
                // A linked `%rbp` is the frame address itself.
                if frame.rbp_based && !frame.chain {
                    let (base, offset) = frame.address(FrameObject::FrameAddress);
                    debug_assert_eq!(base, PReg::Rbp, "an rbp-based frame");
                    writeln!(out, "\tleaq\t{}(%rbp), %rbp", -offset)?;
                }
                writeln!(out, "\tmovl\t$1, %eax")?;
                writeln!(out, ".LSJE{uid}:")
            },
            // LLVM's `EH_SjLj_LongJmp` expansion.
            | MInst::SjljLongjmp => {
                writeln!(out, "\tmovq\t(%rdi), %rbp")?;
                writeln!(out, "\tmovq\t8(%rdi), %rax")?;
                writeln!(out, "\tmovq\t16(%rdi), %rsp")?;
                writeln!(out, "\tjmpq\t*%rax")
            },
        }
    }

    /// One relocation's bytes: a symbol's or label's address, or a
    /// difference of two labels.
    fn relocation(&mut self, relocation: &Relocation) -> fmt::Result {
        match relocation.target {
            | RelocationTarget::Symbol(symbol) => write!(
                self.out,
                "\t.quad\t{}",
                symbol_name(self.module, SymbolRef::Ir(symbol))
            )?,
            | RelocationTarget::Label { func, label } =>
                write!(self.out, "\t.quad\t{}", BlockLabel(func, label.as_u32()))?,
            | RelocationTarget::LabelDifference {
                func,
                label,
                base,
                width,
            } => {
                let directive = match width.bits() {
                    | 8 => "byte",
                    | 16 => "short",
                    | 32 => "long",
                    | _ => "quad",
                };
                write!(
                    self.out,
                    "\t.{directive}\t{}-{}",
                    BlockLabel(func, label.as_u32()),
                    BlockLabel(func, base.as_u32())
                )?;
            },
        }
        if relocation.addend != 0 {
            write!(self.out, "{:+}", relocation.addend)?;
        }
        writeln!(self.out)
    }

    /// Every defined global, in its section, and the file trailer.
    pub(crate) fn globals(
        &mut self,
        references: &super::support::GlobalReferences<'_>,
    ) -> fmt::Result {
        for (id, global) in self.module.globals() {
            if global.thread_local
                && global.attributes.section.is_some()
                && references.unused_internal_global(self.module, id)
            {
                continue;
            }
            let Some(init) = global.init else { continue };
            let name = Name(global.name);
            if global.linkage == Linkage::Common {
                self.common(name, global)?;
                continue;
            }
            let relocated =
                matches!(init, GlobalInit::Bytes { relocations, .. } if !relocations.is_empty());
            if global.linkage.comdat() {
                let zero = init == GlobalInit::Zero;
                let read_only = global.constant && !relocated;
                let (base, flags) = match (self.elf, global.thread_local) {
                    | (false, true) => (".tls$", "dw"),
                    | (true, true) if zero => (".tbss", "awT"),
                    | (true, true) => (".tdata", "awT"),
                    | (true, false) if global.constant && relocated => (".data.rel.ro", "aw"),
                    | (true, false) if read_only => (".rodata", "a"),
                    | (true, false) if zero => (".bss", "aw"),
                    | (true, false) => (".data", "aw"),
                    | (false, false) if global.constant => (".rdata", "dr"),
                    | (false, false) if zero => (".bss", "bw"),
                    | (false, false) => (".data", "dw"),
                };
                let flags = match (global.attributes.section, self.elf) {
                    | (Some(_), true) if read_only => "a",
                    | (Some(_), true) => "aw",
                    | (Some(_), false) if read_only => "dr",
                    | (Some(_), false) => "dw",
                    | (None, _) => flags,
                };
                // Only the zero-filled sections have no file contents; a
                // constant zero object lives in `.rodata`, which has them.
                let nobits = self.elf
                    && matches!(base, ".bss" | ".tbss")
                    && global.attributes.section.is_none();
                self.comdat_section(global.attributes.section, base, flags, nobits, name)?;
            } else if let Some(section) = global.attributes.section {
                let kind = elf_section_type(section);
                let flags = elf_section_flags(section, false, global.constant && !relocated);
                let section = Name(section);
                // A position-independent executable relocates addresses at
                // load time, so a relocated constant needs a writable section.
                match (self.elf, global.constant && !relocated) {
                    | (true, _) => writeln!(self.out, "\t.section\t{section},\"{flags}\",@{kind}")?,
                    | (false, true) => writeln!(self.out, "\t.section\t{section},\"dr\"")?,
                    | (false, false) => writeln!(self.out, "\t.section\t{section},\"dw\"")?,
                }
            }
            let section = match (global.constant, init) {
                | _ if global.attributes.section.is_some() || global.linkage.comdat() => "",
                | _ if global.thread_local && !self.elf => "\t.section\t.tls$,\"dw\"",
                | (_, GlobalInit::Zero) if global.thread_local =>
                    "\t.section\t.tbss,\"awT\",@nobits",
                | _ if global.thread_local => "\t.section\t.tdata,\"awT\",@progbits",
                // Addresses in a position-independent executable are
                // relocated at load time, which a read-only section forbids;
                // the loader write-protects `.data.rel.ro` after relocating.
                | (true, GlobalInit::Bytes { relocations, .. })
                    if self.elf && !relocations.is_empty() =>
                    "\t.section\t.data.rel.ro,\"aw\",@progbits",
                | (true, _) if self.elf => "\t.section\t.rodata",
                | (true, _) => "\t.section\t.rdata,\"dr\"",
                | (false, GlobalInit::Zero) => "\t.bss",
                | (false, GlobalInit::Bytes { .. }) => "\t.data",
            };
            if !section.is_empty() {
                writeln!(self.out, "{section}")?;
            }
            self.binding(name, global.linkage, global.attributes.visibility)?;
            writeln!(self.out, "\t.p2align\t{}", global.align.log2())?;
            if self.elf {
                writeln!(self.out, "\t.type\t{name},@object")?;
            }
            writeln!(self.out, "{name}:")?;
            let mut written = 0_u64;
            if let GlobalInit::Bytes { bytes, relocations } = init {
                let mut offset = 0_usize;
                let mut relocations = relocations.iter().peekable();
                while offset < bytes.len() {
                    if let Some(relocation) =
                        relocations.next_if(|relocation| relocation.offset == offset as u64)
                    {
                        self.relocation(relocation)?;
                        offset += usize::try_from(relocation.size(8)).map_err(|_| fmt::Error)?;
                        continue;
                    }
                    let end = relocations
                        .peek()
                        .map_or(bytes.len(), |relocation| {
                            usize::try_from(relocation.offset).unwrap_or(usize::MAX)
                        })
                        .min(bytes.len())
                        .min(offset + 16);
                    write!(self.out, "\t.byte\t")?;
                    for (index, byte) in bytes[offset..end].iter().enumerate() {
                        let separator = if index == 0 { "" } else { "," };
                        write!(self.out, "{separator}{byte}")?;
                    }
                    writeln!(self.out)?;
                    offset = end;
                }
                written = bytes.len() as u64;
            }
            if global.size > written {
                writeln!(self.out, "\t.zero\t{}", global.size - written)?;
            }
            if self.elf {
                writeln!(self.out, "\t.size\t{name}, {}", global.size)?;
            }
        }
        self.aliases()?;
        self.weak_declarations()?;
        self.init_functions()?;
        if !self.elf {
            self.exports()?;
        }
        if self.elf {
            self.personality_reference()?;
            self.split_stack_notes()?;
            // Trampolines run on the stack, which the module then needs
            // executable, as GCC marks it.
            let stack = if self.module.uses_trampolines() {
                "x"
            } else {
                ""
            };
            writeln!(
                self.out,
                "\t.section\t.note.GNU-stack,\"{stack}\",@progbits"
            )?;
        }
        Ok(())
    }

    /// Each alias as `name = target`, with its binding and, for a function,
    /// its symbol type. A GNU indirect function is written the same way,
    /// naming its resolver, with the type `@gnu_indirect_function`
    /// (`STT_GNU_IFUNC`), as GCC and Clang write it; only ELF targets have
    /// one ([`super::support::check_module`]).
    /// GNU extension: GCC manual, "Common Function Attributes", ifunc.
    fn aliases(&mut self) -> fmt::Result {
        let module = self.module;
        let functions = module.functions().filter_map(|(_, function)| {
            let target = function.attributes.alias.or(function.attributes.ifunc)?;
            Some((
                function.name,
                function.linkage,
                function.attributes,
                target,
                true,
            ))
        });
        let globals = module.globals().filter_map(|(_, global)| {
            let target = global.attributes.alias?;
            Some((
                global.name,
                global.linkage,
                global.attributes,
                target,
                false,
            ))
        });
        for (name, linkage, attributes, target, function) in functions.chain(globals) {
            let name = Name(name);
            if function && !self.elf {
                self.coff_function(name, linkage)?;
            }
            self.binding(name, linkage, attributes.visibility)?;
            if function && self.elf {
                let kind = if attributes.ifunc.is_some() {
                    "@gnu_indirect_function"
                } else {
                    "@function"
                };
                writeln!(self.out, "\t.type\t{name},{kind}")?;
            }
            writeln!(self.out, "{name} = {}", Name(module.symbol_name(target)))?;
        }
        Ok(())
    }

    /// `.weak` for each weak declaration, and on COFF the `.refptr` stub
    /// through which code reaches it or MinGW data the module does not
    /// define, as Clang writes them. A weak declaration's stub is written
    /// whether or not code uses it; other data gets one only where code
    /// uses it, since the stub refers to the data. A `dllimport`
    /// declaration's `__imp_` pointer comes from the import library instead.
    fn weak_declarations(&mut self) -> fmt::Result {
        let module = self.module;
        let functions = module.functions().map(|(id, _)| Symbol::Function(id));
        let globals = module.globals().map(|(id, _)| Symbol::Global(id));
        for symbol in functions.chain(globals) {
            let weak = weak_declaration(module, symbol);
            let auto_imported =
                !weak && self.stubs.contains(&symbol) && through_stub(module, self.target, symbol);
            if !weak && !auto_imported {
                continue;
            }
            let name = module.symbol_name(symbol);
            if weak {
                writeln!(self.out, "\t.weak\t{}", Name(name))?;
            }
            if !self.elf && !imported(module, symbol) {
                let stub = Stub::of(module, symbol);
                writeln!(self.out, "\t.section\t.rdata${stub},\"dr\",discard,{stub}")?;
                writeln!(self.out, "\t.p2align\t3\n\t.globl\t{stub}\n{stub}:")?;
                writeln!(self.out, "\t.quad\t{}", Name(name))?;
            }
        }
        Ok(())
    }

    /// The `/EXPORT` (MSVC) or `-export` (MinGW) linker directive of each
    /// `dllexport` definition in `.drectve`, marking data `DATA`, in
    /// LLVM's order: functions, globals, then aliases.
    /// MSVC extension: Microsoft Learn, "dllexport, dllimport" and
    /// "/EXPORT (Exports a Function)".
    fn exports(&mut self) -> fmt::Result {
        let module = self.module;
        let exported = || {
            let functions = module
                .functions()
                .map(|(_, function)| (function.name, function.attributes, false));
            let globals = module
                .globals()
                .map(|(_, global)| (global.name, global.attributes, true));
            functions
                .chain(globals)
                .filter(|&(_, attributes, _)| attributes.dll == DllStorage::Export)
        };
        let definitions = exported().filter(|&(_, attributes, _)| attributes.alias.is_none());
        let aliases = exported().filter_map(|(name, attributes, _)| {
            Some((
                name,
                attributes,
                matches!(attributes.alias?, Symbol::Global(_)),
            ))
        });
        let mut first = true;
        for (name, _, data) in definitions.chain(aliases) {
            if first {
                writeln!(self.out, "\t.section\t.drectve,\"yni\"")?;
                first = false;
            }
            let (option, data_flag) = if self.target == Target::WindowsMsvc {
                ("/EXPORT", ",DATA")
            } else {
                ("-export", ",data")
            };
            // LLVM quotes a name with characters other than letters,
            // digits, `_` and `@`.
            let quote = if name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'@')
            {
                ""
            } else {
                "\\\""
            };
            writeln!(
                self.out,
                "\t.ascii\t\" {option}:{quote}{name}{quote}{}\"",
                if data { data_flag } else { "" }
            )?;
        }
        Ok(())
    }

    /// The constructor and destructor arrays, in registration order within
    /// each priority's section, in the sections Clang uses.
    fn init_functions(&mut self) -> fmt::Result {
        for init in self.module.init_functions() {
            let constructor = init.kind == InitKind::Constructor;
            let priority = init.priority;
            let default = priority == DEFAULT_PRIORITY;
            match self.target {
                | Target::LinuxGnu
                | Target::LinuxMusl
                | Target::Wasm32Unknown
                | Target::Wasm32Wasi => {
                    let (section, kind) = if constructor {
                        (".init_array", "@init_array")
                    } else {
                        (".fini_array", "@fini_array")
                    };
                    write!(self.out, "\t.section\t{section}")?;
                    if !default {
                        write!(self.out, ".{priority}")?;
                    }
                    writeln!(self.out, ",\"aw\",{kind}")?;
                },
                | Target::WindowsGnu => {
                    let section = if constructor { ".ctors" } else { ".dtors" };
                    write!(self.out, "\t.section\t{section}")?;
                    if !default {
                        write!(self.out, ".{:05}", DEFAULT_PRIORITY - priority)?;
                    }
                    writeln!(self.out, ",\"dw\"")?;
                },
                | Target::WindowsMsvc => {
                    // Sections sort by name: `A` before the CRT's `L`
                    // entries, `C` and `T` around them, `U`/`X` last.
                    let kind = if constructor { 'C' } else { 'T' };
                    let (letter, suffix) = match priority {
                        | DEFAULT_PRIORITY => (if constructor { 'U' } else { 'X' }, false),
                        | ..200 => ('A', true),
                        | 200 => ('C', false),
                        | 201..400 => ('C', true),
                        | 400 => ('L', false),
                        | _ => ('T', true),
                    };
                    write!(self.out, "\t.section\t.CRT$X{kind}{letter}")?;
                    if suffix {
                        write!(self.out, "{priority:05}")?;
                    }
                    writeln!(self.out, ",\"dr\"")?;
                },
            }
            let name = Name(self.module.function(init.func).name);
            writeln!(self.out, "\t.p2align\t3\n\t.quad\t{name}")?;
        }
        Ok(())
    }
}

/// The priority of a constructor or destructor that names none.
const DEFAULT_PRIORITY: u16 = 65535;

/// The pointer-sized constant holding a COFF symbol's address that code
/// loads ([`through_stub`]): the import address table entry `__imp_name` of
/// a `dllimport` declaration, else the `.refptr` stub of a weak declaration
/// or MinGW auto-imported datum.
struct Stub<'a> {
    name:   &'a str,
    import: bool,
}

impl<'a> Stub<'a> {
    fn of(module: &Module<'a>, symbol: Symbol) -> Self {
        Self {
            name:   module.symbol_name(symbol),
            import: imported(module, symbol),
        }
    }
}

impl fmt::Display for Stub<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = if self.import { "__imp_" } else { ".refptr." };
        if Name(self.name).plain() {
            write!(f, "{prefix}{}", self.name)
        } else {
            write!(f, "\"{prefix}{}\"", self.name)
        }
    }
}

/// The directive that starts a loop header: the next 16-byte boundary,
/// padded with multi-byte `nop`s, as LLVM aligns loops on x86-64
/// (`X86TargetLowering` prefers 16-byte loop alignment and sets no limit on
/// the padding). A limit, as GCC's `.p2align 4,,10`, measured slower on
/// `benches/c`: a loop it leaves unaligned loses what alignment gained.
const LOOP_ALIGNMENT: &str = "\t.p2align\t4";

/// Which blocks of `func` are loop headers in its final layout: targets of
/// an edge from a later block or from themselves. Every loop the layout
/// keeps has one, entered from the block before it once per run of the loop
/// and from its back edge on every iteration, so its padding runs once per
/// run of the loop. Other blocks inside loops stay where they fall: LLVM
/// also aligns those its block frequencies call hot, but without them that
/// would align, for example, every case of an interpreter's dispatch, which
/// on `benches/c` cost as much as it saved. The entry block is aligned with
/// the function.
fn aligned_blocks<'a>(func: &MFunction<'_>, arena: &'a Bump) -> ArenaVec<'a, bool> {
    let blocks = func.blocks.len();
    let mut aligned = ArenaVec::with_capacity_in(blocks, arena);
    aligned.resize(blocks, false);
    for block in 0..blocks {
        for successor in func.successors(MBlock::new(block)) {
            if successor.index() <= block && successor.index() > 0 {
                aligned[successor.index()] = true;
            }
        }
    }
    aligned
}

/// Whether ELF code may reach `symbol` PC-relative ([`super::binds_locally`]);
/// the back end's runtime routines are another module's.
fn binds_locally(module: &Module<'_>, symbol: SymbolRef, pic: bool) -> bool {
    match symbol {
        | SymbolRef::Ir(symbol) => super::binds_locally(module, symbol, pic),
        | SymbolRef::Runtime(_) => false,
    }
}

/// The assembler spelling of a symbol.
fn symbol_name<'m>(module: &Module<'m>, symbol: SymbolRef) -> Name<'m> {
    match symbol {
        | SymbolRef::Ir(symbol) => Name(module.symbol_name(symbol)),
        | SymbolRef::Runtime(name) => Name(name),
    }
}

// LLVM's ELF lowering gives explicitly named array and BSS families their
// semantic types too, so section attributes agree with constructor emission.
fn elf_section_type(name: &str) -> &'static str {
    ElfSectionKind::named(name).asm_type()
}

// LLVM's named-section kind overrides the source entity kind for BSS/TLS;
// large data is an x86-64 flag, not a request to make `.lbss` NOBITS.
fn elf_section_flags(name: &str, function: bool, read_only: bool) -> &'static str {
    if ElfSectionKind::named(name).is_thread_local() {
        "awT"
    } else if elf_section_type(name) == "nobits" {
        "aw"
    } else if function {
        if elf_section_family(name, ".ltext") {
            "axl"
        } else {
            "ax"
        }
    } else if [".ldata", ".lbss", ".lrodata"]
        .iter()
        .any(|stem| elf_section_family(name, stem))
    {
        if read_only { "al" } else { "awl" }
    } else if read_only {
        "a"
    } else {
        "aw"
    }
}

/// LLVM MC's BSS diagnostic, shared by text and direct object emission.
#[derive(Debug, thiserror::Error)]
#[error("BSS section '{section}' cannot have {}", if *.fixups { "fixups" } else { "non-zero bytes" })]
pub(crate) struct SectionError<'m> {
    section: &'m str,
    fixups:  bool,
}

/// A symbol name, quoted unless it is a plain identifier.
#[derive(Clone, Copy)]
pub(super) struct Name<'a>(pub(super) &'a str);

impl Name<'_> {
    /// Whether the assembler takes the name unquoted.
    fn plain(&self) -> bool {
        self.0.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphabetic()
                || byte == b'_'
                || byte == b'.'
                || byte == b'$'
                || (index > 0 && byte.is_ascii_digit())
        })
    }
}

impl fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.plain() {
            f.write_str(self.0)
        } else {
            write!(f, "\"{}\"", self.0)
        }
    }
}

/// A scalar SSE mnemonic: `prefix` and `s` (single) or `d` (double).
const fn scalar(prefix: &str, width: Width) -> Scalar<'_> {
    Scalar(prefix, width)
}

/// A scalar SSE mnemonic.
struct Scalar<'a>(&'a str, Width);

impl fmt::Display for Scalar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.1 == Width::B64 { 'd' } else { 's' };
        write!(f, "{}{kind}", self.0)
    }
}

/// A function's read-only constant's label.
struct ConstantLabel(FuncId, usize);

impl fmt::Display for ConstantLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".LCPI{}_{}", self.0.index(), self.1)
    }
}

/// A jump table's label.
#[derive(Clone, Copy)]
struct JumpTableLabel(FuncId, u32);

impl fmt::Display for JumpTableLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".LJTI{}_{}", self.0.index(), self.1)
    }
}

/// A block's label.
struct Label(FuncId, MBlock);

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".LBB{}_{}", self.0.index(), self.1.index())
    }
}

/// An IR block label's symbol: the address `block_addr` takes.
struct BlockLabel(FuncId, u32);

impl fmt::Display for BlockLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".LBA{}_{}", self.0.index(), self.1)
    }
}

/// A register at a width.
struct RegName(PReg, Width);

/// Writes an inline assembly operand at `location` with `modifier`, which
/// selection checked [`AsmLocation::writes`].
fn write_asm_operand(
    out: &mut dyn Write,
    module: &Module<'_>,
    location: AsmLocation,
    modifier: Option<u8>,
) -> fmt::Result {
    match location {
        | AsmLocation::Reg(register, width) => match modifier {
            | Some(b'b') => write!(out, "{}", RegName(register, Width::B8)),
            | Some(b'w') => write!(out, "{}", RegName(register, Width::B16)),
            | Some(b'k') => write!(out, "{}", RegName(register, Width::B32)),
            | Some(b'q') => write!(out, "{}", RegName(register, Width::B64)),
            | Some(b'h') => write!(out, "%{}", ["ah", "ch", "dh", "bh"][register.index()]),
            // GCC's naked full register: 64 bits whatever the operand's width.
            | Some(b'V') => out.write_str(register.name(Width::B64)),
            | Some(b'z') => out.write_char(width.suffix()),
            | Some(b'a') => write!(out, "({})", RegName(register, Width::B64)),
            // An SSE register's `%ymm` and `%zmm` names.
            | Some(b't') => write!(out, "%ymm{}", register.index() - 16),
            | Some(b'g') => write!(out, "%zmm{}", register.index() - 16),
            | _ => write!(out, "{}", RegName(register, width)),
        },
        // A vector register by the name of its width, or the width the
        // modifier asks: `x` the `%xmm`, `t` the `%ymm`, `g` the `%zmm` one.
        | AsmLocation::Vector(register, bytes) => {
            let prefix = match modifier {
                | Some(b'x') => "xmm",
                | Some(b't') => "ymm",
                | Some(b'g') => "zmm",
                | _ if bytes == 64 => "zmm",
                | _ => "ymm",
            };
            // The general registers come first in `PReg`'s numbering.
            write!(out, "%{prefix}{}", register.index() - 16)
        },
        // The top of the x87 stack is `%st`, as GCC and Clang print it.
        | AsmLocation::X87(0) => out.write_str("%st"),
        | AsmLocation::X87(position) => write!(out, "%st({position})"),
        // The caller writes memory, which needs the frame.
        | AsmLocation::Mem(_) | AsmLocation::None => Ok(()),
        | AsmLocation::Imm(value) => match modifier {
            | None => write!(out, "${value}"),
            | Some(b'n') => write!(out, "{}", value.wrapping_neg()),
            | Some(_) => write!(out, "{value}"),
        },
        | AsmLocation::Symbol(symbol, disp) => {
            if modifier.is_none() {
                out.write_char('$')?;
            }
            write!(out, "{}", symbol_name(module, symbol))?;
            match disp {
                | 0 => Ok(()),
                | disp if disp > 0 => write!(out, "+{disp}"),
                | disp => write!(out, "{disp}"),
            }
        },
    }
}

impl fmt::Display for RegName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "%{}", self.0.name(self.1))
    }
}

/// A vector instruction of the x86 intrinsics, or one of their named
/// general-register instructions (`xgetbv`, `rdtsc`, `rdrand`, `rdseed`),
/// with the text of its memory operand when it has one.
fn vector_instruction(
    out: &mut dyn Write,
    inst: MInst,
    mem: Option<&dyn fmt::Display>,
) -> fmt::Result {
    let v = |form: VectorForm| if form.vex() { "v" } else { "" };
    match inst {
        | MInst::Vector {
            op,
            form,
            imm,
            dst,
            src,
        } => {
            write!(out, "\t{}{}\t", v(form), op.name())?;
            if op.has_immediate() {
                write!(out, "${imm}, ")?;
            }
            // `vcvtpd2dq` narrows four doubles in a YMM register to four
            // integers in an XMM one.
            let to = if op.narrows() && form == VectorForm::Vex256 {
                VectorForm::Vex128
            } else {
                form
            };
            // `vcvtph2ps` widens eight halves in an XMM register to eight
            // `float`s in a YMM one.
            let from = if op.widens() && form == VectorForm::Vex256 {
                VectorForm::Vex128
            } else {
                form
            };
            write!(out, "{}, {}", vector(src, from), vector(dst, to))?;
            if form.vex() && op.reads_destination() {
                write!(out, ", {}", vector(dst, to))?;
            }
            writeln!(out)
        },
        | MInst::VectorMove {
            form, load, reg, ..
        } => {
            let mem = mem.ok_or(fmt::Error)?;
            if load {
                writeln!(out, "\t{}movups\t{mem}, {}", v(form), vector(reg, form))
            } else {
                writeln!(out, "\t{}movups\t{}, {mem}", v(form), vector(reg, form))
            }
        },
        | MInst::VZero { all } =>
            writeln!(out, "\t{}", if all { "vzeroall" } else { "vzeroupper" }),
        | MInst::StringCompare {
            op,
            form,
            imm,
            lhs,
            rhs,
        } => writeln!(
            out,
            "\t{}{}\t${imm}, {}, {}",
            v(form),
            op.name(),
            vector(rhs, form),
            vector(lhs, form)
        ),
        | MInst::Xgetbv => writeln!(out, "\txgetbv"),
        | MInst::Fma { double, dst, a, b } => writeln!(
            out,
            "\tvfmadd213s{}\t{}, {}, {}",
            if double { 'd' } else { 's' },
            vector(b, VectorForm::Vex128),
            vector(a, VectorForm::Vex128),
            vector(dst, VectorForm::Vex128)
        ),
        | MInst::Rdtsc => writeln!(out, "\trdtsc"),
        | MInst::Random { seed, width, dst } => writeln!(
            out,
            "\t{}\t{}",
            if seed { "rdseed" } else { "rdrand" },
            RegName(dst.phys(), width)
        ),
        | _ => Err(fmt::Error),
    }
}

/// An SSE register's name as a vector of `form`'s width: `%xmm3` or `%ymm3`.
const fn vector(reg: Reg, form: VectorForm) -> VectorName {
    VectorName(reg, form)
}

struct VectorName(Reg, VectorForm);

impl fmt::Display for VectorName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let index = self.0.phys().index() - PReg::Xmm0.index();
        write!(f, "%{}{index}", self.1.register())
    }
}

/// An operand at a width, with what memory operands need to resolve.
struct Op<'f, 'm, 'ir> {
    operand: Operand,
    width:   Width,
    frame:   &'f Frame<'f>,
    module:  &'m Module<'ir>,
    func:    FuncId,
    elf:     bool,
}

impl fmt::Display for Op<'_, '_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.operand {
            | Operand::Reg(reg) => write!(f, "{}", RegName(reg.phys(), self.width)),
            | Operand::Imm(imm) => write!(f, "${imm}"),
            | Operand::Mem(Mem { base, index, disp }) => {
                let module = self.module;
                let index = fmt::from_fn(|f| match index {
                    | Some(index) => write!(
                        f,
                        ",{},{}",
                        RegName(index.reg.phys(), Width::B64),
                        index.scale
                    ),
                    | None => Ok(()),
                });
                match base {
                    | Base::Reg(reg) => {
                        if disp != 0 {
                            write!(f, "{disp}")?;
                        }
                        write!(f, "({}{index})", RegName(reg.phys(), Width::B64))
                    },
                    | Base::Frame(object) => {
                        let (base, offset) = self.frame.address(object);
                        let offset = offset + i64::from(disp);
                        write!(f, "{offset}({}{index})", RegName(base, Width::B64))
                    },
                    | Base::Constant(index) => {
                        write!(f, "{}", ConstantLabel(self.func, index as usize))?;
                        if disp != 0 {
                            write!(f, "{disp:+}")?;
                        }
                        write!(f, "(%rip)")
                    },
                    | Base::Symbol(symbol) => {
                        write!(f, "{}", symbol_name(module, symbol))?;
                        if disp != 0 {
                            write!(f, "{disp:+}")?;
                        }
                        write!(f, "(%rip)")
                    },
                    | Base::Got(symbol) if self.elf =>
                        write!(f, "{}@GOTPCREL(%rip)", symbol_name(module, symbol)),
                    | Base::Got(symbol) => {
                        let SymbolRef::Ir(symbol) = symbol else {
                            unreachable!("COFF reaches only IR symbols through a stub")
                        };
                        write!(f, "{}(%rip)", Stub::of(module, symbol))
                    },
                    | Base::GotTpoff(symbol) =>
                        write!(f, "{}@GOTTPOFF(%rip)", symbol_name(module, symbol)),
                    | Base::Label(label) => {
                        write!(f, "{}", BlockLabel(self.func, label))?;
                        if disp != 0 {
                            write!(f, "{disp:+}")?;
                        }
                        write!(f, "(%rip)")
                    },
                    | Base::JumpTable(table) => {
                        write!(f, "{}", JumpTableLabel(self.func, table))?;
                        if disp != 0 {
                            write!(f, "{disp:+}")?;
                        }
                        write!(f, "(%rip)")
                    },
                }
            },
        }
    }
}

/// The mnemonic and memory width of a store (`store`) or load of the x87
/// control word or MXCSR.
const fn control_register(inst: &MInst, store: bool) -> (&'static str, Width) {
    match (inst, store) {
        | (MInst::X87ControlWord { .. }, true) => ("fnstcw", Width::B16),
        | (MInst::X87ControlWord { .. }, false) => ("fldcw", Width::B16),
        | (_, true) => ("stmxcsr", Width::B32),
        | (_, false) => ("ldmxcsr", Width::B32),
    }
}
