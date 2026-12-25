//! The machine IR: x86-64 instructions over virtual and physical registers.
//!
//! Instruction selection produces an [`MFunction`] whose instructions name
//! [`VReg`]s, and physical registers only where the instruction set or the
//! calling convention fixes one (argument registers, `%rax`/`%rdx` around a
//! division, `%cl` for a shift count). Register allocation assigns each
//! virtual register a physical register or a spill slot and rewrites the
//! function in place. Memory operands name frame objects symbolically until
//! the frame is laid out.
//!
//! [`MInst::visit_registers`] is the allocator's only view of the
//! instruction set: it enumerates every register an instruction reads or
//! writes, including the implicit ones.
//!
//! Registers come in two classes: general-purpose registers for integers
//! and pointers, and SSE registers (`%xmm0`-`%xmm15`) for `f32` and `f64`.
//! The vector instructions of the x86 intrinsics hold their 16- and 32-byte
//! operands in precolored SSE registers only, loaded and stored around the
//! instruction, so no virtual register holds more than a scalar.
//! Each virtual register has one class, recorded in [`MFunction::classes`].
//! `i128`, `f80` and `f128` values live in pairs of general registers; the
//! x87 instructions that compute on `f80` read and write memory only.

use std::fmt;

use crate::{
    ir::{
        Entity,
        EntryConvention,
        Inst,
        Symbol,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// A function in machine IR: blocks in layout order, the number of virtual
/// registers, allocation hints, and the frame objects selection created.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact about the function that layout reads on its own."
)]
pub(crate) struct MFunction<'a> {
    pub(crate) blocks:           ArenaVec<'a, MBlockData<'a>>,
    /// One hint per virtual register: the register a copy connects it to.
    pub(crate) hints:            ArenaVec<'a, Option<Reg>>,
    /// The class of each virtual register.
    pub(crate) classes:          ArenaVec<'a, RegClass>,
    /// IR stack slots first, by their index, then back-end temporaries.
    pub(crate) slots:            ArenaVec<'a, FrameSlotData>,
    /// The IR stack slot whose offset each IR stack slot takes: itself, or
    /// one it shares with (`frame/sharing.rs`).
    /// Empty when none shares; back-end temporaries keep their own.
    pub(crate) slot_homes:       ArenaVec<'a, u32>,
    /// The function's read-only constants, 16 bytes each, addressed through
    /// [`Base::Constant`].
    pub(crate) constants:        ArenaVec<'a, u128>,
    /// Bytes of the outgoing argument area, including Win64's home area.
    pub(crate) outgoing:         u32,
    /// The largest [`FrameObject::Incoming`] offset the function names:
    /// where its last stack parameter, or its variadic arguments, start
    /// beyond Win64's home area.
    pub(crate) incoming:         u32,
    /// Whether the function calls anything, which fixes its stack alignment.
    pub(crate) calls:            bool,
    /// Whether `%rsp` moves after the prologue (`dyn_alloca`,
    /// `stack_restore`), so frame objects are addressed from `%rbp`.
    pub(crate) dynamic:          bool,
    /// The largest alignment of a `byval` copy the function passes; above
    /// 16 bytes the prologue realigns `%rsp` to it, with a frame pointer.
    pub(crate) outgoing_align:   u64,
    /// Whether the frame holds a System V register save area for
    /// `va_start`.
    pub(crate) register_save:    bool,
    /// The largest alignment an IR stack slot asks for; a slot aligned
    /// above 16 bytes rounds its address up from `%rsp` at run time.
    pub(crate) slot_align:       u64,
    /// How the machine enters and leaves the function.
    pub(crate) entry:            EntryConvention,
    /// Whether the code may use general registers alone
    /// (`-mgeneral-regs-only`), so nothing saves the others.
    pub(crate) general_regs:     bool,
    /// A callee-saved register the prologue pushes first, written or not:
    /// `%rbp` when the function takes its frame address, so the caller's
    /// `%rbp` is where a frame pointer would save it. On System V such a
    /// function also keeps a linked frame pointer ([`Self::keep_frame_ptr`]).
    pub(crate) first_push:       Option<PReg>,
    /// Whether `-fno-omit-frame-pointer`, or a System V function's taking
    /// its frame address, keeps a frame pointer in `%rbp` although the stack
    /// does not move.
    pub(crate) keep_frame_ptr:   bool,
    /// The targets of each [`MInst::JmpIndirect`], by its `dests` index.
    pub(crate) indirect:         ArenaVec<'a, ArenaVec<'a, MBlock>>,
    /// Each IR block label with the block its address names: the labeled
    /// block, or a landing block that assigns its parameters first.
    pub(crate) labels:           ArenaVec<'a, (u32, MBlock)>,
    /// The table of each [`MInst::JmpTable`], by its `table` index.
    pub(crate) tables:           ArenaVec<'a, JumpTable<'a>>,
    /// The IR symbols the function reaches through their GOT entry or
    /// `.refptr` stub, possibly repeated.
    pub(crate) indirect_symbols: ArenaVec<'a, Symbol>,
    /// Each [`MInst::InlineAsm`]'s template and operand locations, by its
    /// `index`.
    pub(crate) asm:              ArenaVec<'a, AsmMachine<'a>>,
    /// Whether each block keeps its [`MBlockData::sources`].
    pub(crate) tracks_sources:   bool,
    /// Whether the function keeps a stack protector's guard
    /// (`-fstack-protector` and its relatives,
    /// [`crate::ir::stack_protection`]): the prologue copies the C
    /// library's canary into a slot above every object of the frame, and
    /// each return compares it first.
    pub(crate) stack_protector:  bool,
    /// Where a guarded frame puts each IR stack slot, higher nearer the
    /// guard ([`crate::ir::SlotGuard::rank`]); empty without a guard.
    pub(crate) slot_ranks:       ArenaVec<'a, u8>,
    /// The general registers the module fixes, each a GNU global register
    /// variable: no value is allocated one, no operand of an `asm` is
    /// placed in one, and the prologue saves none, since the function's
    /// caller reads what the function leaves there.
    /// GNU extension: GCC manual, "Global Register Variables".
    pub(crate) fixed:            PRegSet,
    /// The general registers rewritten spill code loads spilled values
    /// into for the one instruction that uses them, and that no value is
    /// allocated: `%r11` and `%r10` ([`super::conv::SCRATCH`]), or two
    /// callee-saved registers in a function whose inline assembly fixes an
    /// operand in either (`isel/asm.rs`, `spill_scratch`).
    pub(crate) scratch:          [PReg; 2],
    /// How the prologue checks the stack limit under `-fsplit-stack`, or
    /// `None` for a function that does not (`crate::ir::split_stack`).
    pub(crate) split_stack:      Option<SplitStack>,
}

/// What a function's split-stack check needs beyond its frame's size:
/// how many bytes of stack arguments `__morestack` copies to a new
/// segment, and which registers the call must carry across.
/// GNU extension: GCC manual, "Code Gen Options", `-fsplit-stack`; libgcc
/// `config/i386/morestack.S`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SplitStack {
    /// The bytes of the incoming stack arguments, which `__morestack`
    /// copies to the new segment: every named one, and the area a sibling
    /// call writes its own into.
    pub(crate) arguments:     u32,
    /// The function receives a static chain in `%r10`, which `__morestack`
    /// takes the frame size in, so the check keeps it in `%rax`.
    pub(crate) chain:         bool,
    /// The function runs `va_start`: its variable stack arguments, which
    /// no one can count to copy, stay on the caller's segment, and the
    /// prologue keeps where they start ([`FrameObject::IncomingBase`]).
    pub(crate) variadic_base: bool,
}

impl<'a> MFunction<'a> {
    pub(crate) fn new_in(arena: &'a Bump) -> Self {
        Self {
            blocks:           ArenaVec::new_in(arena),
            hints:            ArenaVec::new_in(arena),
            classes:          ArenaVec::new_in(arena),
            slots:            ArenaVec::new_in(arena),
            slot_homes:       ArenaVec::new_in(arena),
            constants:        ArenaVec::new_in(arena),
            outgoing:         0,
            incoming:         0,
            calls:            false,
            dynamic:          false,
            outgoing_align:   16,
            register_save:    false,
            slot_align:       1,
            entry:            EntryConvention::C,
            general_regs:     false,
            first_push:       None,
            keep_frame_ptr:   false,
            indirect:         ArenaVec::new_in(arena),
            labels:           ArenaVec::new_in(arena),
            tables:           ArenaVec::new_in(arena),
            indirect_symbols: ArenaVec::new_in(arena),
            asm:              ArenaVec::new_in(arena),
            tracks_sources:   false,
            stack_protector:  false,
            slot_ranks:       ArenaVec::new_in(arena),
            fixed:            PRegSet::EMPTY,
            scratch:          super::conv::SCRATCH,
            split_stack:      None,
        }
    }

    /// Whether `%rbp` holds a frame pointer from the prologue to the
    /// epilogue, so no value may take it: the stack moves, or the options
    /// keep one.
    pub(crate) fn frame_pointer(&self) -> bool {
        self.dynamic || self.keep_frame_ptr
    }

    /// Whether the function uses an SSE register or a virtual register of
    /// that class, or the x87 stack.
    pub(crate) fn uses_floating_registers(&self) -> bool {
        self.classes.contains(&RegClass::Xmm)
            || self
                .blocks
                .iter()
                .flat_map(|block| &block.insts)
                .any(|inst| {
                    // A call names every register it may change.
                    if matches!(inst, MInst::Call { .. }) {
                        return false;
                    }
                    let mut inst = *inst;
                    let mut floating = false;
                    inst.visit_registers(|reg, _| {
                    floating |=
                        matches!(*reg, Reg::Phys(register) if register.class() == RegClass::Xmm);
                });
                    floating
                        || matches!(
                            inst,
                            MInst::X87Load { .. }
                                | MInst::X87Store { .. }
                                | MInst::X87Arith { .. }
                                | MInst::X87Pop
                                | MInst::X87Compare { .. }
                                | MInst::X87ControlWord { .. }
                                | MInst::Mxcsr { .. }
                        )
                })
    }

    /// The blocks the terminator of `block` may transfer control to.
    pub(crate) fn successors(&self, block: MBlock) -> impl Iterator<Item = MBlock> {
        let last = self.blocks[block.index()].insts.last();
        let indirect = match last {
            | Some(&MInst::JmpIndirect { dests, .. }) => &self.indirect[dests as usize][..],
            | Some(&MInst::JmpTable { table, .. }) => &self.tables[table as usize].targets[..],
            | _ => &[],
        };
        last.into_iter()
            .flat_map(MInst::successors)
            .chain(indirect.iter().copied())
    }

    /// A fresh general-purpose virtual register.
    pub(crate) fn vreg(&mut self) -> VReg {
        self.vreg_of(RegClass::Gpr)
    }

    /// A fresh virtual register of `class`.
    pub(crate) fn vreg_of(&mut self, class: RegClass) -> VReg {
        let vreg = VReg::new(self.hints.len());
        self.hints.push(None);
        self.classes.push(class);
        vreg
    }

    /// The class of a register operand.
    pub(crate) fn class(&self, reg: Reg) -> RegClass {
        match reg {
            | Reg::Phys(register) => register.class(),
            | Reg::Virt(vreg) => self.classes[vreg.index()],
        }
    }

    /// The index of a 16-byte read-only constant, added once.
    pub(crate) fn constant(&mut self, bits: u128) -> u32 {
        let index = match self.constants.iter().position(|&constant| constant == bits) {
            | Some(index) => index,
            | None => {
                self.constants.push(bits);
                self.constants.len() - 1
            },
        };
        u32::try_from(index).expect("constant indices fit u32")
    }

    pub(crate) fn vreg_count(&self) -> usize {
        self.hints.len()
    }

    /// A new, empty block at the end of the layout.
    pub(crate) fn block(&mut self, arena: &'a Bump) -> MBlock {
        let block = MBlock::new(self.blocks.len());
        self.blocks.push(MBlockData {
            insts:   ArenaVec::new_in(arena),
            sources: ArenaVec::new_in(arena),
        });
        block
    }

    /// Puts the blocks in `order` (old indices; blocks left out must be
    /// unreachable) and renumbers every reference to them.
    pub(crate) fn relayout(&mut self, order: &[usize], arena: &'a Bump) {
        let mut renumber = ArenaVec::with_capacity_in(self.blocks.len(), arena);
        renumber.resize(self.blocks.len(), None);
        for (new, &old) in order.iter().enumerate() {
            renumber[old] = Some(MBlock::new(new));
        }
        let map =
            |block: MBlock| renumber[block.index()].expect("a kept block names only kept blocks");
        let mut blocks = ArenaVec::with_capacity_in(order.len(), arena);
        for &old in order {
            let insts = std::mem::replace(&mut self.blocks[old].insts, ArenaVec::new_in(arena));
            let sources = std::mem::replace(&mut self.blocks[old].sources, ArenaVec::new_in(arena));
            blocks.push(MBlockData { insts, sources });
        }
        for data in &mut blocks {
            if let Some(last) = data.insts.last_mut() {
                match last {
                    | MInst::Jmp { target } => *target = map(*target),
                    | MInst::Try { normal, unwind } => {
                        *normal = map(*normal);
                        *unwind = map(*unwind);
                    },
                    | MInst::Jcc {
                        taken, not_taken, ..
                    } => {
                        *taken = map(*taken);
                        *not_taken = map(*not_taken);
                    },
                    | _ => {},
                }
            }
        }
        self.blocks = blocks;
        for targets in &mut self.indirect {
            for block in targets.iter_mut() {
                *block = map(*block);
            }
        }
        for (_, block) in &mut self.labels {
            *block = map(*block);
        }
        // A table whose jump was in a block left out is left empty: its
        // other blocks may be gone too, and nothing reads it.
        let mut used = ArenaVec::with_capacity_in(self.tables.len(), arena);
        used.resize(self.tables.len(), false);
        for data in &self.blocks {
            if let Some(&MInst::JmpTable { table, .. }) = data.insts.last() {
                used[table as usize] = true;
            }
        }
        for (table, used) in self.tables.iter_mut().zip(used) {
            if used {
                for block in &mut table.targets {
                    *block = map(*block);
                }
            } else {
                table.targets.clear();
                table.entries.clear();
            }
        }
    }

    /// Records that `vreg` would like the register `other` has.
    pub(crate) fn hint(&mut self, vreg: VReg, other: Reg) {
        let hint = &mut self.hints[vreg.index()];
        if hint.is_none() {
            *hint = Some(other);
        }
    }
}

/// The jump table of a dense `switch`: entry `i` leads where the scrutinee
/// minus the table's lowest case is `i`. The emitter writes each entry as
/// the 32-bit distance of its block from the table, which is what GCC and
/// LLVM write for position-independent code, so the table needs no
/// load-time relocation and lives in a read-only section.
pub(crate) struct JumpTable<'a> {
    /// The blocks the table leads to, each once when selection makes it.
    /// These are the successors of the block the jump ends, and unlike an
    /// [`MInst::JmpIndirect`]'s they may be replaced: an edge to one gets a
    /// block of its own by naming that block here.
    pub(crate) targets: ArenaVec<'a, MBlock>,
    /// Each entry's block, as an index into `targets`. Empty once the
    /// block that jumps through the table is dropped as unreachable
    /// ([`MFunction::relayout`]); the table is then not written.
    pub(crate) entries: ArenaVec<'a, u32>,
}

/// A block's instructions; the last is a terminator.
pub(crate) struct MBlockData<'a> {
    pub(crate) insts:   ArenaVec<'a, MInst>,
    /// Beside `insts`, one for one, when the function tracks them
    /// ([`MFunction::tracks_sources`]); otherwise empty. Nothing that decides
    /// what code to generate reads them.
    pub(crate) sources: ArenaVec<'a, InstSource>,
}

impl MBlockData<'_> {
    /// Keeps the instructions `keep` accepts, with their sources. `keep` sees
    /// each instruction's index before this call.
    pub(crate) fn retain_insts(&mut self, mut keep: impl FnMut(usize, &MInst) -> bool) {
        let tracked = !self.sources.is_empty();
        let mut kept = 0;
        for index in 0..self.insts.len() {
            if keep(index, &self.insts[index]) {
                self.insts[kept] = self.insts[index];
                if tracked {
                    self.sources[kept] = self.sources[index];
                }
                kept += 1;
            }
        }
        self.insts.truncate(kept);
        if tracked {
            self.sources.truncate(kept);
        }
    }
}

/// What a machine instruction was made for, for a reader of the listing such
/// as the explorer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InstSource {
    /// Nothing in the program asked for it: register allocation's moves
    /// between a value's locations, and a jump on an edge it split.
    Allocator,
    /// The function's entry: its prologue and its parameters' first copies.
    Entry,
    /// This IR instruction.
    Ir(Inst),
}

/// A frame object's size and alignment in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FrameSlotData {
    pub(crate) size:  u32,
    pub(crate) align: u32,
}

/// A virtual register: a dense index per function.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct VReg(u32);

/// A machine block: a dense index per function, in layout order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct MBlock(u32);

macro_rules! dense {
    ($($name:ident => $prefix:literal;)+) => {$(
        impl Entity for $name {
            fn new(index: usize) -> Self {
                Self(u32::try_from(index).expect(concat!("too many ", $prefix, " entities")))
            }

            fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "{}"), self.0)
            }
        }
    )+};
}

dense! {
    VReg => "%v";
    MBlock => "bb";
}

/// A register class.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RegClass {
    /// The sixteen general-purpose registers.
    Gpr,
    /// The sixteen SSE registers, holding `f32` and `f64` values.
    Xmm,
}

/// A physical register: the general-purpose registers by their hardware
/// encoding, then the SSE registers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum PReg {
    Rax,
    Rcx,
    Rdx,
    Rbx,
    Rsp,
    Rbp,
    Rsi,
    Rdi,
    R8,
    R9,
    R10,
    R11,
    R12,
    R13,
    R14,
    R15,
    Xmm0,
    Xmm1,
    Xmm2,
    Xmm3,
    Xmm4,
    Xmm5,
    Xmm6,
    Xmm7,
    Xmm8,
    Xmm9,
    Xmm10,
    Xmm11,
    Xmm12,
    Xmm13,
    Xmm14,
    Xmm15,
}

impl PReg {
    /// Every register, general-purpose first.
    pub(crate) const ALL: [Self; Self::COUNT] = [
        Self::Rax,
        Self::Rcx,
        Self::Rdx,
        Self::Rbx,
        Self::Rsp,
        Self::Rbp,
        Self::Rsi,
        Self::Rdi,
        Self::R8,
        Self::R9,
        Self::R10,
        Self::R11,
        Self::R12,
        Self::R13,
        Self::R14,
        Self::R15,
        Self::Xmm0,
        Self::Xmm1,
        Self::Xmm2,
        Self::Xmm3,
        Self::Xmm4,
        Self::Xmm5,
        Self::Xmm6,
        Self::Xmm7,
        Self::Xmm8,
        Self::Xmm9,
        Self::Xmm10,
        Self::Xmm11,
        Self::Xmm12,
        Self::Xmm13,
        Self::Xmm14,
        Self::Xmm15,
    ];
    /// The number of physical registers.
    pub(crate) const COUNT: usize = 32;

    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    pub(crate) const fn class(self) -> RegClass {
        if (self as usize) < 16 {
            RegClass::Gpr
        } else {
            RegClass::Xmm
        }
    }

    /// The AT&T name of the register's low `width` bits, without `%`; an
    /// SSE register has one name.
    pub(crate) const fn name(self, width: Width) -> &'static str {
        const XMM: [&str; 16] = [
            "xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9",
            "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15",
        ];
        const NAMES: [[&str; 4]; 16] = [
            ["al", "ax", "eax", "rax"],
            ["cl", "cx", "ecx", "rcx"],
            ["dl", "dx", "edx", "rdx"],
            ["bl", "bx", "ebx", "rbx"],
            ["spl", "sp", "esp", "rsp"],
            ["bpl", "bp", "ebp", "rbp"],
            ["sil", "si", "esi", "rsi"],
            ["dil", "di", "edi", "rdi"],
            ["r8b", "r8w", "r8d", "r8"],
            ["r9b", "r9w", "r9d", "r9"],
            ["r10b", "r10w", "r10d", "r10"],
            ["r11b", "r11w", "r11d", "r11"],
            ["r12b", "r12w", "r12d", "r12"],
            ["r13b", "r13w", "r13d", "r13"],
            ["r14b", "r14w", "r14d", "r14"],
            ["r15b", "r15w", "r15d", "r15"],
        ];
        if (self as usize) >= 16 {
            return XMM[self as usize - 16];
        }
        NAMES[self as usize][width as usize]
    }
}

/// An inline assembly statement as the listing writes it: the template in
/// LLVM's syntax and where each of its operands is.
/// GNU extension: GCC manual, "Extended Asm".
pub(crate) struct AsmMachine<'a> {
    pub(crate) template: &'a str,
    pub(crate) operands: &'a [AsmLocation],
}

/// Where an inline assembly operand is while the statement runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AsmLocation {
    /// A register holding a value of `width`.
    Reg(PReg, Width),
    /// Memory: a frame object or a symbol addressed directly, or the
    /// address a physical register holds.
    Mem(Mem),
    Imm(i64),
    /// A symbol's address plus an offset.
    Symbol(SymbolRef, i64),
    /// The x87 stack register `%st(n)`.
    /// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
    X87(u8),
    /// A vector register holding 32 or 64 bytes: `%ymmN` or `%zmmN`.
    /// GNU extension: GCC manual, "Machine Constraints", x86 family.
    Vector(PReg, u8),
    /// A flag output, which the template cannot name.
    None,
}

impl AsmLocation {
    /// Whether the listing writes this operand with `modifier`: `b`, `h`
    /// (`%ah`-`%bh`), `w`, `k`, `q`, `V` (the 64-bit name without `%`), `z`
    /// (the size suffix), `a` (as an address) and `x` for registers; `a` and
    /// `H` (eight bytes on) and the ignored size letters for memory; `c`, `P`,
    /// `p`, `a` (without `$`) and `n` (negated) for immediates; `x`, `t` and
    /// `g` (the `%xmm`, `%ymm` and `%zmm` names) for vector registers.
    /// GNU extension: GCC manual, "x86 Operand Modifiers".
    pub(crate) fn writes(self, modifier: Option<u8>) -> bool {
        let Some(modifier) = modifier else {
            return self != Self::None;
        };
        match self {
            | Self::Reg(register, _) => match modifier {
                | b'b' | b'w' | b'k' | b'q' | b'V' | b'z' | b'a' =>
                    register.class() == RegClass::Gpr,
                | b'h' => register.index() < 4,
                | b'x' | b't' | b'g' => register.class() == RegClass::Xmm,
                | _ => false,
            },
            | Self::Mem(_) => matches!(modifier, b'a' | b'H' | b'b' | b'w' | b'k' | b'q'),
            | Self::Imm(_) => matches!(modifier, b'c' | b'P' | b'p' | b'a' | b'n'),
            | Self::Symbol(..) => matches!(modifier, b'c' | b'P' | b'p' | b'a'),
            // The register's `%xmm`, `%ymm` or `%zmm` name.
            | Self::Vector(..) => matches!(modifier, b'x' | b't' | b'g'),
            | Self::X87(_) | Self::None => false,
        }
    }
}

/// A set of physical registers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct PRegSet(u32);

impl PRegSet {
    pub(crate) const EMPTY: Self = Self(0);

    /// The set whose bit `n` is the register `PReg::ALL[n]`.
    pub(crate) const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub(crate) const fn of(registers: &[PReg]) -> Self {
        let mut bits = 0;
        let mut index = 0;
        while index < registers.len() {
            bits |= 1 << registers[index] as u32;
            index += 1;
        }
        Self(bits)
    }

    #[must_use]
    pub(crate) const fn with(self, register: PReg) -> Self {
        Self(self.0 | 1 << register as u32)
    }

    #[must_use]
    pub(crate) const fn without(self, register: PReg) -> Self {
        Self(self.0 & !(1 << register as u32))
    }

    #[must_use]
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn contains(self, register: PReg) -> bool {
        self.0 & (1 << register as u32) != 0
    }

    /// The registers in encoding order.
    pub(crate) fn iter(self) -> impl Iterator<Item = PReg> {
        PReg::ALL
            .into_iter()
            .filter(move |&register| self.contains(register))
    }
}

impl fmt::Debug for PRegSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// A register operand: physical (precolored) or virtual.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[expect(
    variant_size_differences,
    reason = "Both variants fit eight bytes; packing them into one word would obscure every match \
              on them."
)]
pub(crate) enum Reg {
    Phys(PReg),
    Virt(VReg),
}

impl Reg {
    /// The physical register; allocation has replaced every virtual one.
    pub(crate) fn phys(self) -> PReg {
        match self {
            | Self::Phys(register) => register,
            | Self::Virt(vreg) => unreachable!("{vreg:?} was not allocated"),
        }
    }
}

/// An operand width: the instruction suffix and the sub-register.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum Width {
    B8,
    B16,
    B32,
    B64,
}

impl Width {
    pub(crate) const fn suffix(self) -> char {
        match self {
            | Self::B8 => 'b',
            | Self::B16 => 'w',
            | Self::B32 => 'l',
            | Self::B64 => 'q',
        }
    }

    pub(crate) const fn bits(self) -> u32 {
        match self {
            | Self::B8 => 8,
            | Self::B16 => 16,
            | Self::B32 => 32,
            | Self::B64 => 64,
        }
    }
}

/// A memory operand, `disp(base)` or `disp(base, index, scale)`. Only a
/// register or frame base takes an index; RIP-relative operands cannot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Mem {
    pub(crate) base:  Base,
    pub(crate) index: Option<Index>,
    pub(crate) disp:  i32,
}

impl Mem {
    pub(crate) const fn new(base: Base, disp: i32) -> Self {
        Self {
            base,
            index: None,
            disp,
        }
    }

    /// The same operand `disp` bytes further on.
    #[must_use]
    pub(crate) const fn offset(self, disp: i32) -> Self {
        Self {
            disp: self.disp + disp,
            ..self
        }
    }
}

/// The scaled index register of a memory operand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Index {
    pub(crate) reg:   Reg,
    /// 1, 2, 4 or 8.
    pub(crate) scale: u8,
}

/// What a memory operand is relative to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Base {
    Reg(Reg),
    /// A frame object, resolved to an `%rsp` offset after frame layout.
    Frame(FrameObject),
    /// `sym+disp(%rip)`.
    Symbol(SymbolRef),
    /// `sym@GOTPCREL(%rip)`: the GOT entry holding the symbol's address
    /// (ELF only, for symbols the module does not define).
    Got(SymbolRef),
    /// An entry of [`MFunction::constants`], `.LCPI…(%rip)`.
    Constant(u32),
    /// The address of the function's IR block label with this index,
    /// `.LBA…(%rip)`. GNU extension: GCC "Labels as Values".
    Label(u32),
    /// An entry of [`MFunction::tables`], `.LJTI…(%rip)`.
    JumpTable(u32),
    /// `sym@GOTTPOFF(%rip)`: the GOT entry holding a thread-local symbol's
    /// offset from the thread pointer (ELF initial-exec model).
    GotTpoff(SymbolRef),
}

/// A frame object, before frame layout gives it an offset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FrameObject {
    /// An entry of [`MFunction::slots`].
    Slot(u32),
    /// The incoming stack arguments, by byte offset from the first one.
    Incoming(u32),
    /// Where `%rsp` was when a naked function was entered.
    EntryStack,
    /// The outgoing argument area at the bottom of the frame.
    Outgoing(u32),
    /// A spill slot the allocator assigned.
    Spill(u32),
    /// Win64's home area the caller reserved above the return address, by
    /// byte offset: the slots of the four register arguments.
    Home(u32),
    /// The System V register save area of a variadic function, by byte
    /// offset: six general registers, then eight SSE registers of 16 bytes.
    RegisterSave(u32),
    /// Just above the outgoing argument area at the current `%rsp`: where a
    /// dynamic allocation starts.
    OutgoingEnd,
    /// The return address the call pushed, at the CFA minus 8.
    ReturnAddress,
    /// The slot that holds where the incoming stack arguments start, on
    /// the caller's stack segment, in a variadic function under
    /// `-fsplit-stack` ([`SplitStack::variadic_base`]).
    IncomingBase,
    /// The value of `__builtin_frame_address (0)`: where a frame pointer
    /// saves the caller's `%rbp`, the CFA minus 16, or on Win64 the
    /// establisher frame, `%rsp` after the prologue.
    FrameAddress,
}

/// A symbol an instruction refers to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SymbolRef {
    /// A function or global of the module.
    Ir(Symbol),
    /// A runtime function the back end calls on its own (`memcpy`,
    /// `__main`).
    Runtime(&'static str),
}

/// A source operand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Operand {
    Reg(Reg),
    /// A 32-bit immediate, sign-extended to 64-bit operations.
    Imm(i32),
    Mem(Mem),
}

/// A condition code, as `jcc`, `setcc` and `cmovcc` spell it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Cond {
    E,
    Ne,
    L,
    Le,
    G,
    Ge,
    B,
    Be,
    A,
    Ae,
    O,
    No,
    S,
    Ns,
    P,
    Np,
}

impl Cond {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::E => "e",
            | Self::Ne => "ne",
            | Self::L => "l",
            | Self::Le => "le",
            | Self::G => "g",
            | Self::Ge => "ge",
            | Self::B => "b",
            | Self::Be => "be",
            | Self::A => "a",
            | Self::Ae => "ae",
            | Self::O => "o",
            | Self::No => "no",
            | Self::S => "s",
            | Self::Ns => "ns",
            | Self::P => "p",
            | Self::Np => "np",
        }
    }

    /// The condition that holds exactly when this one does not.
    pub(crate) const fn negated(self) -> Self {
        match self {
            | Self::E => Self::Ne,
            | Self::Ne => Self::E,
            | Self::L => Self::Ge,
            | Self::Le => Self::G,
            | Self::G => Self::Le,
            | Self::Ge => Self::L,
            | Self::B => Self::Ae,
            | Self::Be => Self::A,
            | Self::A => Self::Be,
            | Self::Ae => Self::B,
            | Self::O => Self::No,
            | Self::No => Self::O,
            | Self::S => Self::Ns,
            | Self::Ns => Self::S,
            | Self::P => Self::Np,
            | Self::Np => Self::P,
        }
    }

    /// The condition that holds with the comparison's operands swapped.
    pub(crate) const fn swapped(self) -> Self {
        match self {
            | Self::L => Self::G,
            | Self::Le => Self::Ge,
            | Self::G => Self::L,
            | Self::Ge => Self::Le,
            | Self::B => Self::A,
            | Self::Be => Self::Ae,
            | Self::A => Self::B,
            | Self::Ae => Self::Be,
            | other => other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AluOp {
    Add,
    Sub,
    And,
    Or,
    Xor,
    /// Two-operand `imul` (16, 32 or 64 bits).
    Imul,
    /// Add with carry, right after an `Add` of the low halves.
    Adc,
    /// Subtract with borrow, right after a `Sub` of the low halves.
    Sbb,
}

impl AluOp {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Add => "add",
            | Self::Sub => "sub",
            | Self::And => "and",
            | Self::Or => "or",
            | Self::Xor => "xor",
            | Self::Imul => "imul",
            | Self::Adc => "adc",
            | Self::Sbb => "sbb",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ShiftOp {
    Shl,
    Shr,
    Sar,
    Rol,
}

impl ShiftOp {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Shl => "shl",
            | Self::Shr => "shr",
            | Self::Sar => "sar",
            | Self::Rol => "rol",
        }
    }
}

/// A scalar SSE operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum XOp {
    Add,
    Sub,
    Mul,
    Div,
    /// `xorps`, on the whole register.
    Xor,
}

impl XOp {
    /// The mnemonic for a single (`B32`) or double (`B64`) operand.
    pub(crate) const fn name(self, width: Width) -> &'static str {
        let double = matches!(width, Width::B64);
        match self {
            | Self::Add if double => "addsd",
            | Self::Add => "addss",
            | Self::Sub if double => "subsd",
            | Self::Sub => "subss",
            | Self::Mul if double => "mulsd",
            | Self::Mul => "mulss",
            | Self::Div if double => "divsd",
            | Self::Div => "divss",
            | Self::Xor => "xorps",
        }
    }
}

/// How a vector instruction is encoded: the SSE form on 16 bytes, the VEX
/// form on 16 or 32 bytes, or the EVEX form on 64. A function whose
/// features include AVX uses VEX for 16 bytes too, as GCC and Clang do
/// there; 32 bytes need it, and 64 bytes, in a ZMM register of a function
/// with AVX512F, need EVEX, which only moves use so far
/// (`docs/design/avx512.md`). VEX and EVEX zero the destination's bits
/// above the vector, SSE keeps them. Intel SDM Vol. 2A, §2.3, "Intel
/// Advanced Vector Extensions (Intel AVX)", and §2.7, "Intel AVX-512
/// Encoding".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum VectorForm {
    Sse,
    Vex128,
    Vex256,
    Evex512,
}

impl VectorForm {
    /// Whether the instruction takes the `v` of its VEX or EVEX name.
    pub(crate) const fn vex(self) -> bool {
        !matches!(self, Self::Sse)
    }

    /// The register name prefix of the vectors: `xmm`, `ymm` or `zmm`.
    pub(crate) const fn register(self) -> &'static str {
        match self {
            | Self::Evex512 => "zmm",
            | Self::Vex256 => "ymm",
            | Self::Sse | Self::Vex128 => "xmm",
        }
    }
}

/// A named vector operation of the x86 intrinsics (`isel/vector.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum VectorOp {
    AesEnc,
    AesEncLast,
    AesDec,
    AesDecLast,
    AesImc,
    AesKeygenAssist,
    Pclmulqdq,
    RoundPs,
    RoundPd,
    RoundSs,
    RoundSd,
    CvtPs2dq,
    CvttPs2dq,
    CvtPd2dq,
    CvttPd2dq,
    RcpPs,
    RsqrtPs,
    SqrtSs,
    SqrtSd,
    SqrtPs,
    SqrtPd,
    /// `vcvtps2ph`, VEX only: `float` lanes narrowed to half precision.
    CvtPs2Ph,
    /// `vcvtph2ps`, VEX only: half-precision lanes widened to `float`.
    CvtPh2Ps,
}

impl VectorOp {
    /// The SSE mnemonic; the VEX one adds `v`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::AesEnc => "aesenc",
            | Self::AesEncLast => "aesenclast",
            | Self::AesDec => "aesdec",
            | Self::AesDecLast => "aesdeclast",
            | Self::AesImc => "aesimc",
            | Self::AesKeygenAssist => "aeskeygenassist",
            | Self::Pclmulqdq => "pclmulqdq",
            | Self::RoundPs => "roundps",
            | Self::RoundPd => "roundpd",
            | Self::RoundSs => "roundss",
            | Self::RoundSd => "roundsd",
            | Self::CvtPs2dq => "cvtps2dq",
            | Self::CvttPs2dq => "cvttps2dq",
            | Self::CvtPd2dq => "cvtpd2dq",
            | Self::CvttPd2dq => "cvttpd2dq",
            | Self::RcpPs => "rcpps",
            | Self::RsqrtPs => "rsqrtps",
            | Self::SqrtSs => "sqrtss",
            | Self::SqrtSd => "sqrtsd",
            | Self::SqrtPs => "sqrtps",
            | Self::SqrtPd => "sqrtpd",
            | Self::CvtPs2Ph => "cvtps2ph",
            | Self::CvtPh2Ps => "cvtph2ps",
        }
    }

    /// Whether the instruction has only a VEX form, which F16C's have.
    pub(crate) const fn vex_only(self) -> bool {
        matches!(self, Self::CvtPs2Ph | Self::CvtPh2Ps)
    }

    /// Whether a 32-byte result comes from a 16-byte source
    /// (`vcvtph2ps`).
    pub(crate) const fn widens(self) -> bool {
        matches!(self, Self::CvtPh2Ps)
    }

    /// Whether the instruction combines its destination with its source
    /// (`dst ← dst op src`), rather than computing from the source alone:
    /// the AES rounds, the carry-less product, and the scalar roundings,
    /// which keep the destination's other lanes.
    pub(crate) const fn reads_destination(self) -> bool {
        matches!(
            self,
            Self::AesEnc
                | Self::AesEncLast
                | Self::AesDec
                | Self::AesDecLast
                | Self::Pclmulqdq
                | Self::RoundSs
                | Self::RoundSd
        )
    }

    /// Whether the instruction takes an 8-bit immediate.
    pub(crate) const fn has_immediate(self) -> bool {
        matches!(
            self,
            Self::AesKeygenAssist
                | Self::Pclmulqdq
                | Self::RoundPs
                | Self::RoundPd
                | Self::RoundSs
                | Self::RoundSd
                | Self::CvtPs2Ph
        )
    }

    /// Whether a 32-byte source gives a 16-byte result (`vcvtpd2dq`,
    /// `vcvtps2ph`); the 16-byte form writes the low half and zeroes the
    /// rest.
    pub(crate) const fn narrows(self) -> bool {
        matches!(self, Self::CvtPd2dq | Self::CvttPd2dq | Self::CvtPs2Ph)
    }
}

/// An SSE4.2 string comparison (`pcmpestri` and its kin), comparing the
/// first operand's elements with the second's as the immediate asks. Intel
/// SDM Vol. 1, §12.10, "SSE4.2 String and Text Instructions".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StringOp {
    /// `pcmpistri`: implicit lengths (each string ends at its first zero
    /// element), the index in `%ecx`.
    ImplicitIndex,
    /// `pcmpistrm`: implicit lengths, the mask in `%xmm0`.
    ImplicitMask,
    /// `pcmpestri`: the lengths in `%eax` and `%edx`, the index in `%ecx`.
    ExplicitIndex,
    /// `pcmpestrm`: the lengths in `%eax` and `%edx`, the mask in `%xmm0`.
    ExplicitMask,
}

impl StringOp {
    /// The SSE mnemonic; the VEX one adds `v`.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::ImplicitIndex => "pcmpistri",
            | Self::ImplicitMask => "pcmpistrm",
            | Self::ExplicitIndex => "pcmpestri",
            | Self::ExplicitMask => "pcmpestrm",
        }
    }

    pub(crate) const fn explicit(self) -> bool {
        matches!(self, Self::ExplicitIndex | Self::ExplicitMask)
    }

    pub(crate) const fn mask(self) -> bool {
        matches!(self, Self::ImplicitMask | Self::ExplicitMask)
    }
}

/// The memory format of an x87 load or store.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum X87Format {
    F32,
    F64,
    /// The 80-bit extended format, ten bytes.
    F80,
    I16,
    I32,
    I64,
}

impl X87Format {
    /// The mnemonic that pushes a value of this format.
    pub(crate) const fn load(self) -> &'static str {
        match self {
            | Self::F32 => "flds",
            | Self::F64 => "fldl",
            | Self::F80 => "fldt",
            | Self::I16 => "filds",
            | Self::I32 => "fildl",
            | Self::I64 => "fildll",
        }
    }

    /// The mnemonic that stores `%st(0)` in this format and pops it.
    pub(crate) const fn store(self) -> &'static str {
        match self {
            | Self::F32 => "fstps",
            | Self::F64 => "fstpl",
            | Self::F80 => "fstpt",
            | Self::I16 => "fistps",
            | Self::I32 => "fistpl",
            | Self::I64 => "fistpll",
        }
    }
}

/// An x87 arithmetic operation, `%st(0) ← %st(0) op %st(1)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum X87Op {
    Add,
    Sub,
    Mul,
    Div,
}

impl X87Op {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Add => "fadd",
            | Self::Sub => "fsub",
            | Self::Mul => "fmul",
            | Self::Div => "fdiv",
        }
    }
}

/// A shift count: an immediate or `%cl`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ShiftAmount {
    Imm(u8),
    Cl,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum UnaryOp {
    Neg,
    Bswap,
}

impl UnaryOp {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Neg => "neg",
            | Self::Bswap => "bswap",
        }
    }
}

/// What a call calls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Callee {
    Symbol(SymbolRef),
    Reg(Reg),
    /// `__tls_get_addr`, its argument in `%rdi` computed in the same
    /// sequence: the address of the GOT entries that name a thread-local
    /// symbol's module and offset (`sym@TLSGD`) or its module alone
    /// (`sym@TLSLD`). The sequence's bytes are fixed, so that the linker can
    /// rewrite it for a symbol it finds in the executable (Drepper, "ELF
    /// Handling For Thread-Local Storage", §4.1 and §4.2, x86-64).
    TlsGetAddr {
        symbol: SymbolRef,
        model:  DynamicTls,
    },
    /// A dynamic allocation of `%rdi` bytes, a multiple of 16, in a
    /// function that checks the stack limit (`-fsplit-stack`): `%rsp` goes
    /// down by them where the stack segment has room above its limit, and
    /// otherwise libgcc's `__morestack_allocate_stack_space` gives a block
    /// that lives as long as the segment, as GCC's and LLVM's allocations
    /// do. The block's address comes back in `%rax`: just above the
    /// outgoing argument area, or the routine's.
    SplitStackAllocate,
}

/// The ELF TLS model of a [`Callee::TlsGetAddr`] call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DynamicTls {
    /// The call returns the symbol's address.
    General,
    /// The call returns the address of the module's TLS block, at which
    /// the symbol lies at a link-time offset (`sym@DTPOFF`).
    Local,
}

/// What a [`MInst::TlsLea`] offset is relative to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TlsOffset {
    /// The thread pointer on ELF (`sym@TPOFF`, local-exec), or the image's
    /// TLS block on Windows (`sym@SECREL32`).
    Thread,
    /// The module's TLS block of a local-dynamic access (`sym@DTPOFF`).
    Module,
}

/// How an instruction accesses a register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role {
    Use,
    Def,
    UseDef,
}

impl Role {
    pub(crate) const fn reads(self) -> bool {
        matches!(self, Self::Use | Self::UseDef)
    }

    pub(crate) const fn writes(self) -> bool {
        matches!(self, Self::Def | Self::UseDef)
    }
}

/// One machine instruction. The two-address forms (`Alu`, `XAlu`, `Shift`,
/// `Unary`, `Cmov`, `ShiftDouble`) read and write `dst`; the register
/// allocator relies on that, and `tests/operands.rs` checks every form's
/// operands and flags against x86.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MInst {
    /// `dst ← src`. A 64-bit move between registers is a copy, which the
    /// allocator deletes when both sides get the same register; a 32-bit
    /// one also clears the upper half, so it never is.
    Mov {
        width: Width,
        dst:   Reg,
        src:   Operand,
    },
    /// `movabsq $imm, dst`.
    MovImm64 {
        dst: Reg,
        imm: i64,
    },
    Store {
        width: Width,
        dst:   Mem,
        src:   Operand,
    },
    /// `leaq addr, dst`.
    Lea {
        dst:  Reg,
        addr: Mem,
    },
    /// `movzx`/`movsx`, or `movl` for a zero extension from 32 bits.
    Extend {
        signed: bool,
        from:   Width,
        to:     Width,
        dst:    Reg,
        src:    Operand,
    },
    Alu {
        op:    AluOp,
        width: Width,
        dst:   Reg,
        src:   Operand,
    },
    /// `imul $imm, src, dst`.
    Imul3 {
        width: Width,
        dst:   Reg,
        src:   Reg,
        imm:   i32,
    },
    /// Sets the flags from `lhs - rhs`.
    Cmp {
        width: Width,
        lhs:   Reg,
        rhs:   Operand,
    },
    /// Sets the flags from `lhs & rhs`.
    Test {
        width: Width,
        lhs:   Reg,
        rhs:   Reg,
    },
    Shift {
        op:     ShiftOp,
        width:  Width,
        dst:    Reg,
        amount: ShiftAmount,
    },
    Unary {
        op:    UnaryOp,
        width: Width,
        dst:   Reg,
    },
    /// `bsr` (reverse) or `bsf`; ZF is set when `src` is zero.
    BitScan {
        reverse: bool,
        width:   Width,
        dst:     Reg,
        src:     Reg,
    },
    /// `cltd`/`cqto`: `%rdx` takes the sign of `%rax`.
    SignExtendAx {
        width: Width,
    },
    /// `div`/`idiv`: `%rdx:%rax` divided by `divisor`.
    Div {
        signed:  bool,
        width:   Width,
        divisor: Reg,
    },
    /// `mul`: `%rdx:%rax ← %rax * src`, OF and CF set on a high half.
    MulWide {
        width: Width,
        src:   Reg,
    },
    /// `setcc` of the low byte of `dst`.
    Setcc {
        cond: Cond,
        dst:  Reg,
    },
    Cmov {
        cond:  Cond,
        width: Width,
        dst:   Reg,
        src:   Reg,
    },
    Call {
        callee:        Callee,
        /// The argument registers the call reads.
        uses:          PRegSet,
        /// The registers the callee may change.
        clobbers:      PRegSet,
        /// Whether the callee may return twice (`setjmp`): the allocator
        /// keeps every value live across the call where a second return
        /// finds it.
        returns_twice: bool,
        /// Whether the call may unwind into its block's landing pad: the
        /// block ends in [`MInst::Try`], whose `unwind` block the call-site
        /// table names for this call's return address.
        guarded:       bool,
    },
    Jmp {
        target: MBlock,
    },
    /// The end of a block whose guarded call ([`MInst::Call`] with
    /// `guarded`) returned: `jmp normal`. If the call unwinds instead, the
    /// personality routine enters `unwind`, the landing pad, with the
    /// callee-saved registers and `%rsp` as they were at the call, the
    /// exception object in `%rax` and the selector in `%rdx`, and every
    /// other register unknown (Itanium C++ ABI, "Exception Handling",
    /// §1.6.4, `_UA_CLEANUP_PHASE`; AMD64 psABI §3.7). Nothing between the
    /// call and this jump runs on that path.
    Try {
        normal: MBlock,
        unwind: MBlock,
    },
    Jcc {
        cond:      Cond,
        taken:     MBlock,
        not_taken: MBlock,
    },
    /// `jmpq *target`; the possible targets are [`MFunction::indirect`]
    /// entry `dests`.
    JmpIndirect {
        target: Reg,
        dests:  u32,
    },
    /// `jmpq *target`, where `target` is the address of one of the blocks
    /// of [`MFunction::tables`] entry `table`, read from that table.
    JmpTable {
        target: Reg,
        table:  u32,
    },
    /// `dst ←` the thread pointer: `%fs:0` on ELF, the TEB's
    /// `ThreadLocalStoragePointer` (`%gs:0x58`) on Windows.
    ThreadPointer {
        dst: Reg,
    },
    /// `leaq sym@TPOFF(base), dst` on ELF (local-exec),
    /// `leaq sym@DTPOFF(base), dst` (local-dynamic) or
    /// `leaq sym@SECREL32(base), dst` on Windows: a thread-local symbol's
    /// address from its thread's or module's block.
    TlsLea {
        dst:    Reg,
        base:   Reg,
        symbol: SymbolRef,
        offset: TlsOffset,
    },
    /// An SSE move: a register copy (`movaps`, deleted between equal
    /// registers when `width` is `B64`) or a load (`movss`/`movsd`).
    XMov {
        width: Width,
        dst:   Reg,
        src:   Operand,
    },
    /// `movups`: all 16 bytes of an SSE register loaded from or stored to
    /// memory: Win64 `__int128` results and System V `__float128` values in
    /// whole registers, and the System V register save area.
    Move128 {
        load: bool,
        reg:  Reg,
        mem:  Mem,
    },
    /// `movss`/`movsd` of an SSE register to memory.
    XStore {
        width: Width,
        dst:   Mem,
        src:   Reg,
    },
    /// `xorps dst, dst`: positive zero.
    XZero {
        dst: Reg,
    },
    /// A scalar SSE operation in two-address form.
    XAlu {
        op:    XOp,
        width: Width,
        dst:   Reg,
        src:   Operand,
    },
    /// `ucomiss`/`ucomisd`, or `comiss`/`comisd` if `signaling`: ZF, PF
    /// and CF from comparing `lhs` with `rhs`; an unordered pair sets all
    /// three. The signaling form also raises the invalid exception for a
    /// quiet NaN (Intel SDM Vol. 2, COMISD).
    Ucomi {
        width:     Width,
        signaling: bool,
        lhs:       Reg,
        rhs:       Reg,
    },
    /// `cvtsi2ss`/`cvtsi2sd` of a 32- or 64-bit signed integer.
    IntToFloat {
        int:   Width,
        float: Width,
        dst:   Reg,
        src:   Reg,
    },
    /// `cvttss2si`/`cvttsd2si`: truncation to a 32- or 64-bit integer; or,
    /// unless `truncate`, `cvtss2si`/`cvtsd2si`, which round in MXCSR's
    /// rounding mode (the x86 intrinsics).
    FloatToInt {
        float:    Width,
        int:      Width,
        truncate: bool,
        dst:      Reg,
        src:      Reg,
    },
    /// `cvtss2sd` (from `B32`) or `cvtsd2ss` (from `B64`).
    FloatToFloat {
        from: Width,
        dst:  Reg,
        src:  Reg,
    },
    /// `movd`/`movq` between a general and an SSE register.
    MovGx {
        width: Width,
        dst:   Reg,
        src:   Reg,
    },
    /// A named vector operation on whole SSE or AVX registers: `dst ← dst
    /// op src` when [`VectorOp::reads_destination`], else `dst ← op src`,
    /// with `imm` when [`VectorOp::has_immediate`].
    Vector {
        op:   VectorOp,
        form: VectorForm,
        imm:  u8,
        dst:  Reg,
        src:  Reg,
    },
    /// `movups`/`vmovups`: a whole vector register, 16, 32 or 64 bytes by
    /// `form`, loaded from or stored to memory at any alignment.
    VectorMove {
        form: VectorForm,
        load: bool,
        reg:  Reg,
        mem:  Mem,
    },
    /// `vzeroupper` (`all` false), which zeroes the YMM registers' upper
    /// halves, where no value lives, or `vzeroall`, which zeroes them whole.
    VZero {
        all: bool,
    },
    /// An SSE4.2 string comparison of `lhs` with `rhs`: reads `%eax` and
    /// `%edx` for the explicit lengths, writes the index to `%ecx` or the
    /// mask to `%xmm0`, and sets CF, ZF, SF and OF (clearing AF and PF).
    StringCompare {
        op:   StringOp,
        form: VectorForm,
        imm:  u8,
        lhs:  Reg,
        rhs:  Reg,
    },
    /// `xgetbv`: `%edx:%eax ←` the extended control register `%ecx`
    /// selects.
    Xgetbv,
    /// `rdtsc`: `%edx:%eax ←` the time-stamp counter.
    Rdtsc,
    /// `vfmadd213ss` (`vfmadd213sd` for `double`): `dst ← a * dst + b`,
    /// rounded once.
    Fma {
        double: bool,
        dst:    Reg,
        a:      Reg,
        b:      Reg,
    },
    /// `rdrand dst` (`rdseed` for `seed`): a random number of `width`,
    /// with CF set when it is valid and the other flags cleared.
    Random {
        seed:  bool,
        width: Width,
        dst:   Reg,
    },
    /// `shld`/`shrd` of 64-bit registers: `dst` shifted, filled from `src`.
    ShiftDouble {
        left:   bool,
        dst:    Reg,
        src:    Reg,
        amount: ShiftAmount,
    },
    /// `rep movsb`: copies `%rcx` bytes from `(%rsi)` to `(%rdi)`, forwards.
    RepMovsb,
    /// `rep stosb`: stores `%al` into `%rcx` bytes from `(%rdi)`.
    RepStosb,
    /// `mfence`: every load and store before it is globally visible before
    /// any after it (a sequentially consistent fence).
    Mfence,
    /// `xchg reg, mem`, locked without a prefix: `reg` and `mem` swap.
    Xchg {
        width: Width,
        reg:   Reg,
        mem:   Mem,
    },
    /// `lock xadd reg, mem`: `mem ← mem + reg` and `reg ←` the old `mem`.
    LockXadd {
        width: Width,
        reg:   Reg,
        mem:   Mem,
    },
    /// `lock op src, mem` of `add`, `sub`, `and`, `or` or `xor`, whose
    /// old value nothing reads; `src` is a register or an immediate.
    LockAlu {
        op:    AluOp,
        width: Width,
        mem:   Mem,
        src:   Operand,
    },
    /// `lock cmpxchg src, mem`: stores `src` if `mem` equals `%rax` (ZF
    /// set), or else loads `mem` into `%rax` (ZF clear).
    LockCmpxchg {
        width: Width,
        mem:   Mem,
        src:   Reg,
    },
    /// Pushes a value from memory onto the x87 stack (`fld`, `fild`).
    /// The x87 stack is not allocated: every sequence that pushes pops
    /// everything again before anything else runs, except the `%st(0)`
    /// result that a `Ret` returns.
    X87Load {
        format: X87Format,
        mem:    Mem,
    },
    /// Stores `%st(0)` to memory and pops it (`fstp`, `fistp`, which
    /// rounds by the control word's rounding mode).
    X87Store {
        format: X87Format,
        mem:    Mem,
    },
    /// `%st(0) ← %st(0) op %st(1)`.
    X87Arith {
        op: X87Op,
    },
    /// `fstp %st(0)`: pops the x87 stack.
    X87Pop,
    /// `fucomip %st(1), %st`, or `fcomip` if `signaling`: ZF, PF and CF
    /// from comparing `%st(0)` with `%st(1)`, as `ucomis*` sets them, then
    /// pops `%st(0)`. The signaling form also raises the invalid exception
    /// for a quiet NaN (Intel SDM Vol. 2, FCOMI).
    X87Compare {
        signaling: bool,
    },
    /// `fnstcw` (`store`) or `fldcw` of the x87 control word.
    X87ControlWord {
        store: bool,
        mem:   Mem,
    },
    /// `stmxcsr` (`store`) or `ldmxcsr` of SSE's control and status
    /// register (`set_rounding`).
    Mxcsr {
        store: bool,
        mem:   Mem,
    },
    /// Returns, after the epilogue; reads the result registers.
    Ret {
        uses: PRegSet,
    },
    /// A sibling call (`isel/sibling.rs`): the epilogue, then a jump to
    /// `callee`, which returns to this function's caller. It reads the
    /// argument registers and, for an indirect callee, the register the
    /// address is in, which survives the epilogue.
    TailCall {
        callee: Callee,
        uses:   PRegSet,
    },
    Ud2,
    /// A breakpoint trap (`__debugbreak`).
    Int3,
    /// GCC's `__builtin_setjmp` (`sjlj_setjmp`): stores the address of a
    /// resume label in word 1 of the buffer `%rdi` addresses and sets
    /// `%eax` to 0. `__builtin_longjmp` arrives at the label with `%rbp`
    /// and `%rsp` from words 0 and 2 and every other register changed; a
    /// function whose `%rbp` addresses its frame derives it from the frame
    /// address there, and `%eax` becomes 1. `clobbers` are all those
    /// registers, so nothing stays in a register across the instruction and
    /// the prologue saves every callee-saved register it changes, as LLVM's
    /// `EH_SjLj_SetJmp` does. GNU extension: GCC manual, "Nonlocal Gotos".
    SjljSetjmp {
        clobbers: PRegSet,
    },
    /// GCC's `__builtin_longjmp` (`sjlj_longjmp`): loads `%rbp`, the
    /// resume address and `%rsp` from words 0, 1 and 2 of the buffer `%rdi`
    /// addresses and jumps to the resume address, as LLVM's
    /// `EH_SjLj_LongJmp` does.
    SjljLongjmp,
    /// Inline assembly: [`MFunction::asm`] entry `index`, reading the
    /// registers `uses` and writing `defs`, its outputs and clobbers. Every
    /// register operand is physical, set and read by moves around it.
    InlineAsm {
        index: u32,
        uses:  PRegSet,
        defs:  PRegSet,
    },
}

impl MInst {
    /// Calls `visit` with every register the instruction reads or writes,
    /// explicit and implicit. Registers in memory operands are reads.
    pub(crate) fn visit_registers(&mut self, mut visit: impl FnMut(&mut Reg, Role)) {
        let phys = |register: PReg, role: Role, visit: &mut dyn FnMut(&mut Reg, Role)| {
            let mut reg = Reg::Phys(register);
            visit(&mut reg, role);
        };
        match self {
            | Self::Mov { dst, src, .. }
            | Self::Extend { dst, src, .. }
            | Self::XMov { dst, src, .. } => {
                operand(src, &mut visit);
                visit(dst, Role::Def);
            },
            | Self::MovImm64 { dst, .. }
            | Self::Setcc { dst, .. }
            | Self::XZero { dst }
            | Self::ThreadPointer { dst }
            | Self::Random { dst, .. } => visit(dst, Role::Def),
            | Self::TlsLea { dst, base, .. } => {
                visit(base, Role::Use);
                visit(dst, Role::Def);
            },
            | Self::JmpIndirect { target, .. } | Self::JmpTable { target, .. } =>
                visit(target, Role::Use),
            | Self::XStore { dst, src, .. } => {
                memory(dst, &mut visit);
                visit(src, Role::Use);
            },
            | Self::Move128 { load, reg, mem } | Self::VectorMove { load, reg, mem, .. } => {
                memory(mem, &mut visit);
                visit(reg, if *load { Role::Def } else { Role::Use });
            },
            | Self::Vector { op, dst, src, .. } => {
                visit(src, Role::Use);
                visit(
                    dst,
                    if op.reads_destination() {
                        Role::UseDef
                    } else {
                        Role::Def
                    },
                );
            },
            | Self::VZero { all } =>
                if *all {
                    for register in PReg::ALL {
                        if register.class() == RegClass::Xmm {
                            phys(register, Role::Def, &mut visit);
                        }
                    }
                },
            | Self::StringCompare { op, lhs, rhs, .. } => {
                visit(lhs, Role::Use);
                visit(rhs, Role::Use);
                if op.explicit() {
                    phys(PReg::Rax, Role::Use, &mut visit);
                    phys(PReg::Rdx, Role::Use, &mut visit);
                }
                let result = if op.mask() { PReg::Xmm0 } else { PReg::Rcx };
                phys(result, Role::Def, &mut visit);
            },
            | Self::ShiftDouble {
                dst, src, amount, ..
            } => {
                if *amount == ShiftAmount::Cl {
                    phys(PReg::Rcx, Role::Use, &mut visit);
                }
                visit(src, Role::Use);
                visit(dst, Role::UseDef);
            },
            | Self::Store { dst, src, .. } => {
                memory(dst, &mut visit);
                operand(src, &mut visit);
            },
            | Self::Lea { dst, addr } => {
                memory(addr, &mut visit);
                visit(dst, Role::Def);
            },
            | Self::Alu { dst, src, .. } | Self::XAlu { dst, src, .. } => {
                operand(src, &mut visit);
                visit(dst, Role::UseDef);
            },
            | Self::Imul3 { dst, src, .. }
            | Self::BitScan { dst, src, .. }
            | Self::IntToFloat { dst, src, .. }
            | Self::FloatToInt { dst, src, .. }
            | Self::FloatToFloat { dst, src, .. }
            | Self::MovGx { dst, src, .. } => {
                visit(src, Role::Use);
                visit(dst, Role::Def);
            },
            | Self::Cmp { lhs, rhs, .. } => {
                visit(lhs, Role::Use);
                operand(rhs, &mut visit);
            },
            | Self::Test { lhs, rhs, .. } | Self::Ucomi { lhs, rhs, .. } => {
                visit(lhs, Role::Use);
                visit(rhs, Role::Use);
            },
            | Self::Shift { dst, amount, .. } => {
                if *amount == ShiftAmount::Cl {
                    phys(PReg::Rcx, Role::Use, &mut visit);
                }
                visit(dst, Role::UseDef);
            },
            | Self::Unary { dst, .. } => visit(dst, Role::UseDef),
            | Self::SignExtendAx { .. } => {
                phys(PReg::Rax, Role::Use, &mut visit);
                phys(PReg::Rdx, Role::Def, &mut visit);
            },
            | Self::Div { divisor, .. } => {
                visit(divisor, Role::Use);
                phys(PReg::Rax, Role::UseDef, &mut visit);
                phys(PReg::Rdx, Role::UseDef, &mut visit);
            },
            | Self::MulWide { src, .. } => {
                visit(src, Role::Use);
                phys(PReg::Rax, Role::UseDef, &mut visit);
                phys(PReg::Rdx, Role::Def, &mut visit);
            },
            | Self::Cmov { dst, src, .. } => {
                visit(src, Role::Use);
                visit(dst, Role::UseDef);
            },
            | Self::Call {
                callee,
                uses,
                clobbers,
                ..
            } => {
                if let Callee::Reg(reg) = callee {
                    visit(reg, Role::Use);
                }
                for register in uses.iter() {
                    phys(register, Role::Use, &mut visit);
                }
                // The TLS sequence sets the argument register itself.
                if matches!(callee, Callee::TlsGetAddr { .. }) && !clobbers.contains(PReg::Rdi) {
                    phys(PReg::Rdi, Role::Def, &mut visit);
                }
                for register in clobbers.iter() {
                    phys(register, Role::Def, &mut visit);
                }
            },
            | Self::RepMovsb => {
                phys(PReg::Rdi, Role::UseDef, &mut visit);
                phys(PReg::Rsi, Role::UseDef, &mut visit);
                phys(PReg::Rcx, Role::UseDef, &mut visit);
            },
            | Self::RepStosb => {
                phys(PReg::Rdi, Role::UseDef, &mut visit);
                phys(PReg::Rcx, Role::UseDef, &mut visit);
                phys(PReg::Rax, Role::Use, &mut visit);
            },
            | Self::Xchg { reg, mem, .. } | Self::LockXadd { reg, mem, .. } => {
                memory(mem, &mut visit);
                visit(reg, Role::UseDef);
            },
            | Self::LockAlu { mem, src, .. } => {
                memory(mem, &mut visit);
                operand(src, &mut visit);
            },
            | Self::LockCmpxchg { mem, src, .. } => {
                memory(mem, &mut visit);
                visit(src, Role::Use);
                phys(PReg::Rax, Role::UseDef, &mut visit);
            },
            | Self::X87Load { mem, .. }
            | Self::X87Store { mem, .. }
            | Self::X87ControlWord { mem, .. }
            | Self::Mxcsr { mem, .. } => memory(mem, &mut visit),
            | Self::Ret { uses } =>
                for register in uses.iter() {
                    phys(register, Role::Use, &mut visit);
                },
            | Self::TailCall { callee, uses } => {
                if let Callee::Reg(reg) = callee {
                    visit(reg, Role::Use);
                }
                for register in uses.iter() {
                    phys(register, Role::Use, &mut visit);
                }
            },
            | Self::InlineAsm { uses, defs, .. } => {
                for register in uses.iter() {
                    phys(register, Role::Use, &mut visit);
                }
                for register in defs.iter() {
                    phys(register, Role::Def, &mut visit);
                }
            },
            | Self::SjljSetjmp { clobbers } => {
                phys(PReg::Rdi, Role::Use, &mut visit);
                for register in clobbers.iter() {
                    phys(register, Role::Def, &mut visit);
                }
            },
            | Self::SjljLongjmp => phys(PReg::Rdi, Role::Use, &mut visit),
            | Self::Rdtsc => {
                phys(PReg::Rax, Role::Def, &mut visit);
                phys(PReg::Rdx, Role::Def, &mut visit);
            },
            | Self::Fma { dst, a, b, .. } => {
                visit(a, Role::Use);
                visit(b, Role::Use);
                visit(dst, Role::UseDef);
            },
            | Self::Xgetbv => {
                phys(PReg::Rcx, Role::Use, &mut visit);
                phys(PReg::Rax, Role::Def, &mut visit);
                phys(PReg::Rdx, Role::Def, &mut visit);
            },
            | Self::X87Arith { .. }
            | Self::X87Pop
            | Self::X87Compare { .. }
            | Self::Mfence
            | Self::Jmp { .. }
            | Self::Try { .. }
            | Self::Jcc { .. }
            | Self::Ud2
            | Self::Int3 => {},
        }
    }

    /// The blocks a direct branch may transfer control to; an indirect
    /// jump's and a jump table's are in [`MFunction::successors`].
    pub(crate) fn successors(&self) -> impl Iterator<Item = MBlock> {
        let (first, second) = match *self {
            | Self::Jmp { target } => (Some(target), None),
            | Self::Try { normal, unwind } => (Some(normal), Some(unwind)),
            | Self::Jcc {
                taken, not_taken, ..
            } => (Some(taken), Some(not_taken)),
            | _ => (None, None),
        };
        first.into_iter().chain(second)
    }

    /// Whether removing the instruction changes nothing but the virtual
    /// register it defines: no memory access (a load may be volatile), no
    /// control transfer, no physical register written, and no flags a later
    /// instruction reads (the selector reads flags only right after `Cmp`,
    /// `Test`, `Alu`, `BitScan` and `MulWide`, none of which is pure).
    pub(crate) fn is_pure(&self) -> bool {
        match self {
            | Self::Mov { dst, src, .. }
            | Self::Extend { dst, src, .. }
            | Self::XMov { dst, src, .. } =>
                matches!(dst, Reg::Virt(_)) && !matches!(src, Operand::Mem(_)),
            | Self::MovImm64 { dst, .. }
            | Self::Lea { dst, .. }
            | Self::Imul3 { dst, .. }
            | Self::XZero { dst }
            | Self::IntToFloat { dst, .. }
            | Self::FloatToInt { dst, .. }
            | Self::FloatToFloat { dst, .. }
            | Self::MovGx { dst, .. } => matches!(dst, Reg::Virt(_)),
            | _ => false,
        }
    }

    /// The source operand the instruction may read from memory instead of
    /// a register: where a spilled value can be used in its slot without a
    /// reload. (`xorps` would need 16 aligned bytes.)
    pub(crate) const fn memory_source(&mut self) -> Option<&mut Operand> {
        match self {
            | Self::Mov { src, .. }
            | Self::Extend { src, .. }
            | Self::XMov { src, .. }
            | Self::Alu { src, .. }
            | Self::Cmp { rhs: src, .. } => Some(src),
            | Self::XAlu { op, src, .. } if !matches!(op, XOp::Xor) => Some(src),
            | _ => None,
        }
    }

    /// The instruction's memory operand, if it has one; no instruction has
    /// two.
    pub(crate) const fn memory_operand(&mut self) -> Option<&mut Mem> {
        match self {
            | Self::Mov {
                src: Operand::Mem(mem),
                ..
            }
            | Self::Extend {
                src: Operand::Mem(mem),
                ..
            }
            | Self::XMov {
                src: Operand::Mem(mem),
                ..
            }
            | Self::Alu {
                src: Operand::Mem(mem),
                ..
            }
            | Self::XAlu {
                src: Operand::Mem(mem),
                ..
            }
            | Self::Cmp {
                rhs: Operand::Mem(mem),
                ..
            }
            | Self::Store { dst: mem, .. }
            | Self::XStore { dst: mem, .. }
            | Self::Xchg { mem, .. }
            | Self::LockXadd { mem, .. }
            | Self::LockAlu { mem, .. }
            | Self::LockCmpxchg { mem, .. }
            | Self::Lea { addr: mem, .. }
            | Self::Move128 { mem, .. }
            | Self::VectorMove { mem, .. }
            | Self::X87Load { mem, .. }
            | Self::X87Store { mem, .. }
            | Self::X87ControlWord { mem, .. }
            | Self::Mxcsr { mem, .. } => Some(mem),
            | _ => None,
        }
    }

    /// The virtual register the memory source reads, when the instruction
    /// names it nowhere else.
    pub(crate) fn memory_source_vreg(&self) -> Option<VReg> {
        let mut inst = *self;
        let Some(&mut Operand::Reg(Reg::Virt(vreg))) = inst.memory_source() else {
            return None;
        };
        let mut count = 0;
        inst.visit_registers(|reg, _| count += usize::from(*reg == Reg::Virt(vreg)));
        (count == 1).then_some(vreg)
    }

    /// Whether removing the instruction changes nothing but the virtual
    /// register it defines and the flags: integer arithmetic on registers
    /// and immediates.
    pub(crate) fn is_pure_but_flags(&self) -> bool {
        match self {
            | Self::Alu { dst, src, .. } =>
                matches!(dst, Reg::Virt(_)) && !matches!(src, Operand::Mem(_)),
            | Self::Shift { dst, .. } | Self::Unary { dst, .. } | Self::BitScan { dst, .. } =>
                matches!(dst, Reg::Virt(_)),
            | _ => false,
        }
    }

    /// Whether the instruction reads the flags, and whether it certainly
    /// overwrites all of them. The CPU masks a shift count to five bits (six
    /// for a 64-bit operand, and always six for `shld`/`shrd` here) and a
    /// masked count of zero leaves every flag alone, so `shlq $64` or
    /// `shlb $32` overwrites nothing. A shift by `%cl` may likewise leave
    /// them alone, and a rotate writes only CF and OF. The selector already
    /// masks its counts, but this does not rely on it.
    pub(crate) const fn flags(&self) -> (bool, bool) {
        match self {
            | Self::Jcc { .. } | Self::Setcc { .. } | Self::Cmov { .. } => (true, false),
            | Self::Alu {
                op: AluOp::Adc | AluOp::Sbb,
                ..
            } => (true, true),
            | Self::Alu { .. }
            | Self::Imul3 { .. }
            | Self::Cmp { .. }
            | Self::Test { .. }
            | Self::Ucomi { .. }
            | Self::BitScan { .. }
            | Self::Div { .. }
            | Self::MulWide { .. }
            | Self::Call { .. }
            | Self::SjljSetjmp { .. }
            | Self::InlineAsm { .. }
            | Self::X87Compare { .. }
            | Self::StringCompare { .. }
            | Self::Random { .. }
            | Self::LockXadd { .. }
            | Self::LockAlu { .. }
            | Self::LockCmpxchg { .. }
            | Self::Unary {
                op: UnaryOp::Neg, ..
            } => (false, true),
            | Self::Shift {
                op: ShiftOp::Shl | ShiftOp::Shr | ShiftOp::Sar,
                width,
                amount: ShiftAmount::Imm(count),
                ..
            } if (*count & if matches!(width, Width::B64) { 63 } else { 31 }) != 0 => (false, true),
            | Self::ShiftDouble {
                amount: ShiftAmount::Imm(count),
                ..
            } if (*count & 63) != 0 => (false, true),
            | _ => (false, false),
        }
    }
}

/// Visits the registers of a source operand, which are all read.
fn operand(operand: &mut Operand, visit: &mut impl FnMut(&mut Reg, Role)) {
    match operand {
        | Operand::Reg(reg) => visit(reg, Role::Use),
        | Operand::Mem(mem) => memory(mem, visit),
        | Operand::Imm(_) => {},
    }
}

/// Visits the base and index registers of a memory operand.
fn memory(mem: &mut Mem, visit: &mut impl FnMut(&mut Reg, Role)) {
    if let Base::Reg(reg) = &mut mem.base {
        visit(reg, Role::Use);
    }
    if let Some(index) = &mut mem.index {
        visit(&mut index.reg, Role::Use);
    }
}
