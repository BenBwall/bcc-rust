//! Frame layout: where the callee-saved registers, IR stack slots, spill
//! slots and outgoing arguments live, as offsets from `%rsp` after the
//! prologue (or from `%rbp`, which then holds that same address).
//!
//! ```text
//!  incoming stack arguments   CFA + home area (Win64: 32 bytes)
//!  Win64 home area            CFA .. CFA + 32
//!  return address             CFA - 8
//!  callee-saved pushes        8 bytes each (`%rbp` among them with a frame pointer;
//!                             first, at CFA - 16, with a System V frame pointer or
//!                             when the frame address is taken; on Win64 the frame
//!                             address is 0(%rsp) instead)
//!  stack protector's guard    8 bytes, under `-fstack-protector` and its
//!                             relatives ([`crate::ir::stack_protection`]);
//!                             below it the slots by rank: character
//!                             arrays, other arrays, other objects whose
//!                             address is taken, the rest
//!  stack slots                each at its alignment (at most 16); slots
//!                             never in use at once share one
//!                             (`sharing.rs`)
//!  register save area         System V variadic functions: 176 bytes
//!  incoming base              8 bytes, a variadic function's under
//!                             `-fsplit-stack`: where its stack arguments
//!                             start, maybe on the caller's segment
//!  Win64 SSE saves            16 bytes each for `%xmm6`-`%xmm15`
//!  spill slots                8 bytes each, shared by registers never
//!                             live at once (`regalloc/resolve.rs`)
//!  outgoing arguments         from 0(%rsp), after Win64's home area
//! ```
//!
//! A function whose `%rsp` moves at run time (`dyn_alloca`) keeps a frame
//! pointer, and so does a System V function that takes its frame address
//! and, under `-fno-omit-frame-pointer`, every function but a naked one.
//! On System V it links the frames as GCC's
//! does: `%rbp` is pushed first and set to `%rsp` right after that push, so
//! it points at the caller's `%rbp` with the return address above it, and
//! `__builtin_frame_address (1)` and its outer levels follow the chain (GCC
//! manual, "Return Address"). On Win64 `%rbp` is set to `%rsp` right after
//! the prologue's allocation, the frame its unwind information names. Where
//! `%rsp` moves, every fixed object keeps its offset from `%rbp`, while
//! outgoing arguments stay at the bottom of the current `%rsp`; otherwise
//! the frame is addressed from `%rsp`. When the function calls, has a
//! 16-byte-aligned object or allocates dynamically, the size subtracted
//! after the pushes makes `%rsp` a multiple of 16: at entry `%rsp + 8` is one
//! (psABI §3.2.2; Microsoft Learn, "x64 stack usage").
//!
//! A System V leaf function whose frame fits the 128-byte red zone below
//! `%rsp` keeps it there and never moves `%rsp` (psABI §3.2.2): the frame is
//! laid out as usual, but its objects sit `size` bytes lower relative to the
//! `%rsp` the function runs with, and the prologue and epilogue neither
//! subtract nor add. A function that calls, moves `%rsp`, reads or writes
//! `%rsp` itself, saves a register area for `va_start` or has a slot aligned
//! above 16 keeps the ordinary frame, as does every Win64 function.
//!
//! A handler ([`EntryConvention::Interrupt`]) saves every register it changes
//! and, if it calls, every register a call may change, except the SSE ones
//! under `-mgeneral-regs-only`. The processor may have entered it at any
//! alignment, and an error code makes that vary, so after the pushes it rounds
//! `%rsp` down to 16 bytes, keeps the entry `%rsp` in a slot of the frame for
//! the epilogue, and addresses its frame from `%rbp`:
//!
//! ```text
//!  processor's frame          rip, cs, rflags, rsp, ss from the entry `%rsp`,
//!                             above an error code in an exception handler
//!  pushes                     `%rbp` first, `%rax` always: it passes the
//!                             entry `%rsp` to the body
//!  padding                    what rounding `%rsp` down takes
//!  entry `%rsp`               the frame's top slot
//!  stack slots to outgoing    as above
//! ```
//!
//! Under `-fsplit-stack` the prologue first compares `%rsp`, less the whole
//! frame below the return address ([`Frame::split_stack_bytes`]), with the
//! thread's stack limit, and calls `__morestack` for a new segment if the
//! frame would not fit (`emit.rs`). A frame in the red zone counts its bytes
//! there too.
//!
//! It keeps no frame in the red zone: another handler may interrupt it on the
//! same stack. A function with [`EntryConvention::PreserveRegisters`] saves
//! the same registers, except those it returns its value in, in the ordinary
//! layout. A [`EntryConvention::Naked`] function saves nothing. It keeps what
//! its body needs below the entry `%rsp`, whose value a read of a register
//! variable in `%rsp` still gives ([`FrameObject::EntryStack`]); a body of
//! assembly alone needs nothing, so the function has no code but its own.

mod sharing;

pub(crate) use sharing::share_stack_slots;

use super::{
    conv::{
        CallConv,
        ConvKind,
    },
    mir::{
        FrameObject,
        MFunction,
        MInst,
        PReg,
        PRegSet,
        Reg,
        RegClass,
    },
    regalloc::Allocation,
    support::Construct,
};
use crate::{
    ir::EntryConvention,
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The bytes of the System V register save area: six general registers and
/// eight 16-byte SSE registers (psABI §3.5.7, Figure 3.33).
pub(crate) const REGISTER_SAVE_BYTES: u32 = 6 * 8 + 8 * 16;

/// The largest frame offset an operand's signed 32-bit displacement holds.
const MAX_DISPLACEMENT: u64 = 0x7FFF_FFFF;

/// A laid-out frame.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Whether `%rbp` addresses the frame, links it, and whether it is in the red zone or \
              Win64's are separate facts of the layout, in any combination."
)]
pub(crate) struct Frame<'a> {
    /// The callee-saved general registers the prologue pushes, in push
    /// order.
    pub(crate) saved:     ArenaVec<'a, PReg>,
    /// The callee-saved SSE registers (Win64) and their offsets.
    pub(crate) saved_xmm: ArenaVec<'a, (PReg, u32)>,
    /// Bytes of the frame below the pushes: what the prologue subtracts from
    /// `%rsp`, unless the frame is in the red zone.
    pub(crate) size:      u32,
    /// Whether `%rbp` addresses the fixed frame.
    pub(crate) rbp_based: bool,
    /// Whether `%rbp` links the frames, as GCC's frame pointers do: the
    /// prologue pushes it first and sets it to the slot it was saved in,
    /// so each frame address holds the caller's, and the return address is
    /// the word above it.
    pub(crate) chain:     bool,
    /// The alignment the prologue rounds `%rsp` down to after setting
    /// `%rbp`, for an argument copy aligned above 16 bytes; 0 for none.
    pub(crate) realign:   u32,
    /// Whether the frame lies in the System V red zone, so the prologue
    /// leaves `%rsp` where the pushes put it.
    pub(crate) red_zone:  bool,
    /// How the machine enters and leaves the function.
    pub(crate) entry:     EntryConvention,
    /// A handler's slot for the entry `%rsp`.
    pub(crate) entry_rsp: u32,
    /// The stack protector's guard slot, above every stack slot.
    guard:                Option<u32>,
    slots:                ArenaVec<'a, u32>,
    spills:               u32,
    outgoing_end:         u32,
    register_save:        u32,
    /// The slot of [`FrameObject::IncomingBase`], if the function has one.
    incoming_base:        u32,
    incoming:             u32,
    home:                 u32,
    /// Whether the frame follows Win64, whose frame address is the
    /// establisher frame ([`FrameObject::FrameAddress`]).
    win64:                bool,
}

impl<'a> Frame<'a> {
    /// Lays out the frame of an allocated and rewritten function, or
    /// refuses it when an offset would not fit an operand's signed 32-bit
    /// displacement. The support check bounds the IR stack slots and each
    /// call's stack arguments separately; together with the spill slots and
    /// the incoming arguments above the frame they can still exceed it.
    pub(crate) fn layout(
        func: &MFunction<'_>,
        allocation: &Allocation<'_>,
        conv: CallConv,
        arena: &'a Bump,
    ) -> Result<Self, Construct> {
        if func.entry == EntryConvention::Naked
            && (func.dynamic
                || func.register_save
                || func.slot_align > 16
                || func.first_push.is_some())
        {
            return Err(Construct::NakedFrame);
        }
        let mut written = written(func);
        let preserved = match func.entry {
            | EntryConvention::C => conv.callee_saved,
            | EntryConvention::Naked => PRegSet::EMPTY,
            | EntryConvention::Interrupt | EntryConvention::PreserveRegisters => {
                if func.calls {
                    written = written.union(conv.caller_saved);
                }
                preserved_registers(func)
            },
        };
        if func.entry == EntryConvention::Interrupt {
            written = written.with(PReg::Rax);
        }
        // A global register variable's register is the caller's to read
        // after the call: nothing saves or restores it.
        let preserved = func.fixed.iter().fold(preserved, PRegSet::without);
        let frame_pointer = func.frame_pointer();
        // A System V frame pointer links the frames: it addresses the slot
        // its push saved the caller's in. A handler's addresses its aligned
        // frame instead, and Win64's the frame its unwind information names.
        let chain = frame_pointer
            && conv.kind == ConvKind::SystemV
            && func.entry != EntryConvention::Interrupt;
        // Objects are addressed from `%rbp` when `%rsp` moves under them;
        // a Win64 frame pointer always addresses them, as its unwind
        // information says.
        let rbp_based = func.dynamic || (frame_pointer && !chain);
        let first_push = if chain {
            Some(PReg::Rbp)
        } else {
            func.first_push
        };
        let mut saved = ArenaVec::new_in(arena);
        let mut xmm = ArenaVec::new_in(arena);
        // The frame address is where a frame pointer saves the caller's
        // `%rbp`, so that register is pushed first.
        if let Some(register) = first_push {
            saved.push(register);
        }
        for register in PReg::ALL {
            let save = preserved.contains(register)
                && first_push != Some(register)
                && (written.contains(register) || (frame_pointer && register == PReg::Rbp));
            match (save, register.class()) {
                | (true, RegClass::Gpr) => saved.push(register),
                | (true, RegClass::Xmm) => xmm.push(register),
                | (false, _) => {},
            }
        }
        // A dynamic block is 16-byte aligned only if `%rsp` is. A guarded
        // function may call `__stack_chk_fail`.
        let mut aligned = func.calls
            || !xmm.is_empty()
            || func.register_save
            || func.dynamic
            || func.stack_protector;
        // Dynamic allocations start right above the outgoing arguments and
        // keep 16-byte alignment.
        // Offsets are summed in 64 bits and narrowed once they are known to
        // fit.
        let outgoing_end = u64::from(func.outgoing).next_multiple_of(16);
        let spills = outgoing_end;
        let mut end = spills + 8 * u64::from(allocation.spill_slots);
        let mut saved_xmm = ArenaVec::with_capacity_in(xmm.len(), arena);
        for register in xmm {
            end = end.next_multiple_of(16);
            saved_xmm.push((register, end));
            end += 16;
        }
        let mut register_save = 0;
        if func.register_save {
            end = end.next_multiple_of(16);
            register_save = end;
            end += u64::from(REGISTER_SAVE_BYTES);
        }
        let mut incoming_base = 0;
        if func.split_stack.is_some_and(|split| split.variadic_base) {
            end = end.next_multiple_of(8);
            incoming_base = end;
            end += 8;
        }
        let mut slots = ArenaVec::with_capacity_in(func.slots.len(), arena);
        slots.resize(func.slots.len(), 0);
        // A guarded frame places its slots by rank, lowest first, so the
        // arrays lie right below the guard and the scalars below them;
        // back-end temporaries rank lowest.
        let mut order = ArenaVec::with_capacity_in(func.slots.len(), arena);
        order.extend(0..func.slots.len());
        order.sort_by_key(|&index| func.slot_ranks.get(index).copied().unwrap_or(0));
        let top = order
            .iter()
            .rev()
            .copied()
            .find(|&index| home(func, index) == index);
        for index in order {
            if home(func, index) != index {
                continue;
            }
            let slot = func.slots[index];
            let align = slot.align.max(1);
            aligned |= align >= 16;
            end = end.next_multiple_of(u64::from(align));
            // The object nearest a guard ends where the guard begins, so a
            // write one past it reaches the guard rather than padding.
            if func.stack_protector && Some(index) == top {
                let flush = (end + u64::from(slot.size)).next_multiple_of(8) - u64::from(slot.size);
                if flush.is_multiple_of(u64::from(align)) {
                    end = flush;
                }
            }
            slots[index] = end;
            end += u64::from(slot.size);
        }
        for index in 0..slots.len() {
            slots[index] = slots[home(func, index)];
        }
        // The guard sits right below the pushes and above every object, so
        // a write running past the end of one reaches it before the saved
        // registers and the return address.
        let guard = func.stack_protector.then(|| {
            end = end.next_multiple_of(8);
            end += 8;
            end - 8
        });
        let pushes = 8 * u64::try_from(saved.len()).expect("at most 16 registers");
        let mut entry_rsp = 0;
        let mut size = end.next_multiple_of(8);
        if func.entry == EntryConvention::Interrupt {
            entry_rsp = size;
            size = (size + 8).next_multiple_of(16);
        } else if func.entry == EntryConvention::Naked {
            // A call sees the stack aligned as the function was entered.
            size = size.next_multiple_of(16);
        } else if aligned && !(8 + pushes + size).is_multiple_of(16) {
            size += 8;
        }
        let incoming = size + pushes + 8 + u64::from(conv.home_area);
        // The highest offset a frame operand names: the last incoming
        // stack argument, above every other object.
        let reach = incoming + u64::from(func.incoming);
        if reach > MAX_DISPLACEMENT {
            return Err(Construct::FrameSize(reach));
        }
        // A leaf frame in the red zone: no call can push into it, and no
        // instruction moves `%rsp` under it or takes `%rsp` as a value. A
        // function with a slot aligned above 16 keeps the ordinary frame, as
        // LLVM's do: they realign `%rsp` through a frame pointer.
        let red_zone = func.entry != EntryConvention::Naked
            && size > 0
            && size <= u64::from(conv.red_zone)
            && !func.calls
            && !rbp_based
            && !func.register_save
            && func.slot_align <= 16
            && saved_xmm.is_empty()
            && !func.stack_protector
            && leaf(func);
        let narrow = |offset: u64| u32::try_from(offset).expect("bounded by the reach");
        let mut saved_xmm_offsets = ArenaVec::with_capacity_in(saved_xmm.len(), arena);
        saved_xmm_offsets.extend(saved_xmm.into_iter().map(|(r, at)| (r, narrow(at))));
        let mut slot_offsets = ArenaVec::with_capacity_in(slots.len(), arena);
        slot_offsets.extend(slots.into_iter().map(narrow));
        let incoming = narrow(incoming);
        Ok(Self {
            saved,
            saved_xmm: saved_xmm_offsets,
            size: narrow(size),
            rbp_based,
            chain,
            realign: if func.outgoing_align > 16 {
                u32::try_from(func.outgoing_align).unwrap_or(4096)
            } else {
                0
            },
            red_zone,
            entry: func.entry,
            entry_rsp: narrow(entry_rsp),
            guard: guard.map(narrow),
            slots: slot_offsets,
            spills: narrow(spills),
            outgoing_end: narrow(outgoing_end),
            register_save: narrow(register_save),
            incoming_base: narrow(incoming_base),
            incoming,
            home: incoming - conv.home_area,
            win64: conv.kind == ConvKind::Win64,
        })
    }

    /// The register and offset that address a frame object: `%rsp` after
    /// the prologue, or `%rbp` for the fixed frame of a function whose stack
    /// moves.
    pub(crate) fn address(&self, object: FrameObject) -> (PReg, i64) {
        let offset = match object {
            | FrameObject::Slot(slot) => self.slots[slot as usize],
            | FrameObject::Incoming(offset) => self.incoming + offset,
            | FrameObject::EntryStack => self.size,
            | FrameObject::Home(offset) => self.home + offset,
            | FrameObject::Outgoing(offset) => return (PReg::Rsp, i64::from(offset)),
            | FrameObject::OutgoingEnd => return (PReg::Rsp, i64::from(self.outgoing_end)),
            | FrameObject::Spill(slot) => self.spills + 8 * slot,
            | FrameObject::RegisterSave(offset) => self.register_save + offset,
            | FrameObject::IncomingBase => self.incoming_base,
            | FrameObject::ReturnAddress => self.home - 8,
            // On Win64 the frame address is the frame's establisher frame,
            // the address its unwind information names it by: `%rsp` after
            // the prologue, which `%rbp` then also holds (`.seh_setframe
            // %rbp, 0`). LLVM returns the same, and the C runtime's
            // `longjmp` unwinds to the frame `_setjmp` was given. Elsewhere
            // it is where a frame pointer saves the caller's `%rbp`, as in
            // GCC.
            | FrameObject::FrameAddress if self.win64 => 0,
            | FrameObject::FrameAddress => self.home - 16,
        };
        self.locate(offset)
    }

    /// The register and offset that address the stack protector's guard,
    /// if the function keeps one.
    pub(crate) fn guard(&self) -> Option<(PReg, i64)> {
        self.guard.map(|offset| self.locate(offset))
    }

    /// The register and offset of the fixed frame's `offset`, which counts
    /// from `%rsp` after the prologue.
    fn locate(&self, offset: u32) -> (PReg, i64) {
        if self.rbp_based {
            (PReg::Rbp, i64::from(offset) - i64::from(self.rbp_offset()))
        } else {
            (
                PReg::Rsp,
                i64::from(offset) - i64::from(self.allocated_below()),
            )
        }
    }

    /// The distance from `%rsp` after the prologue (before the red zone's
    /// adjustment) up to where `%rbp` points: the caller's saved `%rbp` in
    /// a linked frame, otherwise none, since `%rbp` copies `%rsp` there.
    pub(crate) fn rbp_offset(&self) -> u32 {
        if self.chain { self.home - 16 } else { 0 }
    }

    /// The bytes of the frame below `%rsp` as the function runs: the frame's
    /// size in the red zone, otherwise none.
    fn allocated_below(&self) -> u32 {
        if self.red_zone { self.size } else { 0 }
    }

    /// The bytes the prologue subtracts from `%rsp` after the pushes, and
    /// the epilogue adds back.
    pub(crate) fn allocation(&self) -> u32 {
        self.size - self.allocated_below()
    }

    /// Whether the prologue writes any instruction: a handler's always does,
    /// and another function's when it saves a register, allocates the frame,
    /// sets the frame pointer or realigns `%rsp`.
    pub(crate) fn writes_prologue(&self) -> bool {
        self.entry == EntryConvention::Interrupt
            || !self.saved.is_empty()
            || !self.saved_xmm.is_empty()
            || self.allocation() > 0
            || self.rbp_based
            || self.realign > 16
    }

    /// The bytes the frame takes below the return address, which the
    /// `-fsplit-stack` check asks a stack segment to have above its limit:
    /// the pushes, the frame below them, in the red zone too, and what
    /// realigning `%rsp` for an over-aligned stack argument may take.
    pub(crate) fn split_stack_bytes(&self) -> u32 {
        let realign = if self.realign > 16 {
            self.realign - 8
        } else {
            0
        };
        8 * u32::try_from(self.saved.len()).expect("at most 16 registers") + self.size + realign
    }

    /// The distance from `%rsp` after the prologue to the canonical frame
    /// address (the caller's `%rsp` before the call).
    pub(crate) fn cfa_offset(&self) -> u32 {
        self.allocation() + 8 * u32::try_from(self.saved.len()).expect("at most 16 registers") + 8
    }

    /// Where IR stack slot `slot` is from the canonical frame address,
    /// which debug information places variables from. [`Self::address`]
    /// counts from `%rsp` after the prologue, or from `%rbp` in a frame
    /// whose stack moves, which a linked frame sets [`Self::rbp_offset`]
    /// above that.
    pub(crate) fn slot_from_cfa(&self, slot: u32) -> i64 {
        let (_, offset) = self.address(FrameObject::Slot(slot));
        let base = if self.rbp_based { self.rbp_offset() } else { 0 };
        offset + i64::from(base) - i64::from(self.cfa_offset())
    }
}

/// The slot whose offset slot `index` of `func` takes.
fn home(func: &MFunction<'_>, index: usize) -> usize {
    func.slot_homes
        .get(index)
        .map_or(index, |&home| home as usize)
}

/// The registers a handler or a function with `no_caller_saved_registers`
/// preserves: all but `%rsp`, the SSE ones where code uses none, and those a
/// return reads, which hold its value.
fn preserved_registers(func: &MFunction<'_>) -> PRegSet {
    let mut preserved = PRegSet::EMPTY;
    for register in PReg::ALL {
        if register != PReg::Rsp && !(func.general_regs && register.class() == RegClass::Xmm) {
            preserved = preserved.with(register);
        }
    }
    for block in &func.blocks {
        for inst in &block.insts {
            if let MInst::Ret { .. } = inst {
                let mut inst = *inst;
                inst.visit_registers(|reg, _| {
                    if let Reg::Phys(register) = *reg {
                        preserved = preserved.without(register);
                    }
                });
            }
        }
    }
    preserved
}

/// Whether `func` neither calls nor names `%rsp` in any instruction, so
/// nothing but its own frame accesses touch the stack below the pushes.
fn leaf(func: &MFunction<'_>) -> bool {
    func.blocks
        .iter()
        .flat_map(|block| &block.insts)
        .all(|inst| {
            if matches!(inst, MInst::Call { .. }) {
                return false;
            }
            let mut inst = *inst;
            let mut touches = false;
            inst.visit_registers(|reg, _| touches |= *reg == Reg::Phys(PReg::Rsp));
            !touches
        })
}

/// Every physical register an instruction other than a call writes, after
/// rewriting: allocated registers, fixed ones and spill scratch registers.
fn written(func: &MFunction<'_>) -> PRegSet {
    let mut written = PRegSet::EMPTY;
    for block in &func.blocks {
        for inst in &block.insts {
            if matches!(inst, MInst::Call { .. }) {
                continue;
            }
            let mut inst = *inst;
            inst.visit_registers(|reg, role| {
                if let Reg::Phys(register) = *reg
                    && role.writes()
                {
                    written = written.with(register);
                }
            });
        }
    }
    written
}
