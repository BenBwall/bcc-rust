//! Where the instructions a rewrite adds go, decided as each is made and
//! carried out once for the whole pass.
//!
//! Inserting an instruction into a block's list moves every instruction
//! after it, so a pass that adds a few instructions per aggregate would pay
//! the length of the block for each. [`Placement`] instead records where each
//! new instruction belongs and [`Placement::apply`] rebuilds every block's
//! list in one walk. There are three places:
//!
//! - **before an instruction**: the loads and stores a `copy` or `fill` expands
//!   to, in the order they were made;
//! - **after an instruction**: the shadow store that follows a store to a
//!   retained slot;
//! - **the top of the entry block**: a field slot's `stack_addr`, and the
//!   constants of offsets and fills.
//!
//! The top of the entry block is laid out as inserting each instruction at
//! once would have: a `stack_addr` goes first, ahead of everything added
//! before it, and a constant goes behind the added constants the block
//! starts with ([`Draft::add_constant`]). The top is thus a sequence of
//! *events*, the latest first, each one `stack_addr` or one run of constants
//! in the order they were made. After `stack_addr a`, constants `1` and `2`,
//! `stack_addr b` and constant `3` the block starts
//!
//! ```text
//! v = iconst 3
//! v = stack_addr b
//! v = iconst 1
//! v = iconst 2
//! v = stack_addr a
//! ```
//!
//! Until the first `stack_addr`, a constant joins the constants the block
//! already started with.
//!
//! An added instruction takes the debug location of the instruction it is
//! placed before, as [`Draft::add_inst`] gives it.

use crate::{
    ir::{
        Block,
        DebugLoc,
        Entity,
        Inst,
        InstData,
        Type,
        Value,
    },
    optimizer::draft::{
        Constant,
        Draft,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The places of the instructions one run of the pass adds.
pub(super) struct Placement<'s> {
    /// The instructions placed before others, group by group.
    placed:       ArenaVec<'s, Inst>,
    /// The group placed before each instruction the pass found, as a range of
    /// `placed`, by instruction index.
    before:       ArenaVec<'s, (u32, u32)>,
    /// The instruction placed after each, likewise.
    after:        ArenaVec<'s, Option<Inst>>,
    /// The events at the top of the entry block, the earliest first, with
    /// each run of constants in the order it was made.
    top:          ArenaVec<'s, Inst>,
    /// The runs of constants in `top`, as ranges of it.
    runs:         ArenaVec<'s, (u32, u32)>,
    /// Whether the latest event is a run of constants, which the next
    /// constant joins.
    run_open:     bool,
    /// How many added constants the entry block started with.
    leading:      usize,
    /// The constants that joined those, in the order they were made.
    joined:       ArenaVec<'s, Inst>,
    /// The debug location of the entry block's first instruction as it would
    /// stand now, which a `stack_addr` placed ahead of it takes.
    top_location: Option<DebugLoc>,
}

impl<'s> Placement<'s> {
    pub(super) fn new(draft: &Draft<'_, '_>, scratch: &'s Bump) -> Self {
        let insts = draft.inst_count();
        let mut before = ArenaVec::with_capacity_in(insts, scratch);
        before.resize(insts, (0, 0));
        let mut after = ArenaVec::with_capacity_in(insts, scratch);
        after.resize(insts, None);
        let entry = draft.block(Draft::entry());
        Self {
            placed: ArenaVec::new_in(scratch),
            before,
            after,
            top: ArenaVec::new_in(scratch),
            runs: ArenaVec::new_in(scratch),
            run_open: false,
            leading: draft.leading_constants(),
            joined: ArenaVec::new_in(scratch),
            top_location: entry
                .insts
                .first()
                .map_or(entry.term_location, |&first| draft.location(first)),
        }
    }

    /// Adds an instruction with a result at the top of the entry block.
    pub(super) fn front(&mut self, draft: &mut Draft<'_, '_>, data: InstData, ty: Type) -> Value {
        let (inst, result) = draft.new_unplaced_inst(data, Some(ty), self.top_location);
        self.top.push(inst);
        self.run_open = false;
        result.expect("the instruction was given a result type")
    }

    /// Adds a constant where [`Draft::add_constant`] would.
    pub(super) fn constant(&mut self, draft: &mut Draft<'_, '_>, constant: Constant) -> Value {
        let (inst, value) = draft.new_constant(constant);
        if self.top.is_empty() && self.leading > 0 {
            self.joined.push(inst);
            return value;
        }
        let at = u32::try_from(self.top.len()).expect("fewer than 2^32 instructions");
        if self.run_open {
            self.runs.last_mut().expect("a run is open").1 = at + 1;
        } else {
            // The constant is the block's first instruction now.
            self.runs.push((at, at + 1));
            self.run_open = true;
            self.top_location = draft.location(inst);
        }
        self.top.push(inst);
        value
    }

    /// Adds an instruction without a result after `anchor`, which has none
    /// after it yet.
    pub(super) fn after(&mut self, draft: &mut Draft<'_, '_>, anchor: Inst, data: InstData) {
        // Its location is that of the instruction after it, known when the
        // block is rebuilt.
        let (inst, _) = draft.new_unplaced_inst(data, None, None);
        debug_assert!(
            self.after[anchor.index()].is_none(),
            "one instruction goes after another"
        );
        self.after[anchor.index()] = Some(inst);
    }

    /// Starts a group of instructions to place before one instruction;
    /// returns what [`Placement::close_before`] takes.
    pub(super) fn open_before(&self) -> usize {
        self.placed.len()
    }

    /// Adds an instruction to the open group, which goes before `anchor`.
    pub(super) fn push_before(
        &mut self,
        draft: &mut Draft<'_, '_>,
        anchor: Inst,
        data: InstData,
        ty: Option<Type>,
    ) -> Option<Value> {
        let location = draft.location(anchor);
        let (inst, result) = draft.new_unplaced_inst(data, ty, location);
        self.placed.push(inst);
        result
    }

    /// Files the group opened at `start` before `anchor`.
    pub(super) fn close_before(&mut self, anchor: Inst, start: usize) {
        let range = |index: usize| u32::try_from(index).expect("fewer than 2^32 instructions");
        self.before[anchor.index()] = (range(start), range(self.placed.len()));
    }

    /// Puts every instruction added into its block.
    pub(super) fn apply(&self, draft: &mut Draft<'_, '_>) {
        let scratch = draft.scratch;
        for index in 0..draft.blocks.len() {
            let block = Block::new(index);
            if !draft.block(block).alive {
                continue;
            }
            let old = &draft.block(block).insts;
            let mut insts = ArenaVec::with_capacity_in(old.len(), scratch);
            let mut leading = old.len();
            if block == Draft::entry() {
                self.push_top(&mut insts);
                leading = self.leading;
            }
            let mut shadows = ArenaVec::new_in(scratch);
            for (position, &inst) in old.iter().enumerate() {
                if position == leading {
                    insts.extend_from_slice(&self.joined);
                }
                if let Some(&(start, end)) = self.before.get(inst.index()) {
                    insts.extend_from_slice(&self.placed[start as usize..end as usize]);
                }
                insts.push(inst);
                if let Some(shadow) = self.after.get(inst.index()).copied().flatten() {
                    insts.push(shadow);
                    shadows.push((shadow, old.get(position + 1).copied()));
                }
            }
            if leading == old.len() && block == Draft::entry() {
                insts.extend_from_slice(&self.joined);
            }
            let end = draft.block(block).term_location;
            for (shadow, next) in shadows {
                let location = next.map_or(end, |next| draft.location(next));
                draft.set_location(shadow, location);
            }
            draft.block_mut(block).insts = insts;
        }
    }

    /// Appends the top of the entry block: the events from the latest to the
    /// earliest.
    fn push_top(&self, insts: &mut ArenaVec<'_, Inst>) {
        let mut runs = self.runs.iter().rev().peekable();
        let mut end = self.top.len();
        while end > 0 {
            let start = match runs.peek() {
                | Some(&&(start, run_end)) if run_end as usize == end => {
                    _ = runs.next();
                    start as usize
                },
                | _ => end - 1,
            };
            insts.extend_from_slice(&self.top[start..end]);
            end = start;
        }
    }
}
