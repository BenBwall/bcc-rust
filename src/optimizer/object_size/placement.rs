//! Where the instructions run-time answers add go, decided as each is made
//! and carried out once per round of [`super::answer_queries`], as
//! `sroa`'s placement does: inserting each into its block's list at once
//! would move the rest of the list, and look the anchor up in it, every
//! time, which a function of thousands of dynamic queries in one block pays
//! for quadratically. Read [`Placement`], then [`Placement::apply`].
//!
//! An instruction goes **before** an anchor (a query's answer, before the
//! query) or **after** one (a shadow value, after the instruction that
//! defines its pointer; an instruction placed after an added one follows
//! it in turn). Constants are queued for the entry block
//! ([`Draft::queue_constant`]).

use crate::{
    ir::{
        Entity,
        Inst,
        InstData,
        Type,
        Value,
        ValueDef,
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

/// The places of the instructions one round adds, as (anchor, instruction)
/// pairs in the order they were made.
pub(super) struct Placement<'s> {
    before: ArenaVec<'s, (Inst, Inst)>,
    after:  ArenaVec<'s, (Inst, Inst)>,
}

impl<'s> Placement<'s> {
    pub(super) fn new(scratch: &'s Bump) -> Self {
        Self {
            before: ArenaVec::new_in(scratch),
            after:  ArenaVec::new_in(scratch),
        }
    }

    /// Makes `data`, of result type `ty`, to go right before `anchor`,
    /// after the instructions placed there before it.
    pub(super) fn before(
        &mut self,
        draft: &mut Draft<'_, '_>,
        anchor: Inst,
        data: InstData,
        ty: Option<Type>,
    ) -> Option<Value> {
        let location = draft.location(anchor);
        let (inst, value) = draft.new_unplaced_inst(data, ty, location);
        self.before.push((anchor, inst));
        value
    }

    /// Makes `data`, of result type `ty`, to go after `anchor`, after the
    /// instructions placed there before it.
    pub(super) fn after(
        &mut self,
        draft: &mut Draft<'_, '_>,
        anchor: Inst,
        data: InstData,
        ty: Option<Type>,
    ) -> Option<Value> {
        let location = draft.location(anchor);
        let (inst, value) = draft.new_unplaced_inst(data, ty, location);
        self.after.push((anchor, inst));
        value
    }

    /// The instruction that defines `value`, an anchor for [`Self::after`].
    pub(super) fn definition(draft: &Draft<'_, '_>, value: Value) -> Inst {
        match draft.value_def(draft.resolve(value)) {
            | ValueDef::Result(inst) => inst,
            | ValueDef::Param(..) => unreachable!("a placed instruction follows an instruction"),
        }
    }

    /// An `i64` constant, queued for the entry block.
    pub(super) fn constant(draft: &mut Draft<'_, '_>, bits: i128) -> Value {
        draft.queue_constant(Constant::Int(
            Type::I64,
            bits.cast_unsigned() & Type::I64.mask(),
        ))
    }

    /// Places the queued constants, then every instruction made, rebuilding
    /// each block's list in one walk.
    pub(super) fn apply(mut self, draft: &mut Draft<'_, '_>) {
        draft.place_queued_constants();
        if self.before.is_empty() && self.after.is_empty() {
            return;
        }
        // Stable sorts keep the order instructions were made in.
        self.before.sort_by_key(|&(anchor, _)| anchor.index());
        self.after.sort_by_key(|&(anchor, _)| anchor.index());
        let group = |list: &[(Inst, Inst)], anchor: Inst| {
            let start = list.partition_point(|&(other, _)| other.index() < anchor.index());
            let end = list.partition_point(|&(other, _)| other.index() <= anchor.index());
            start..end
        };
        let blocks: ArenaVec<'_, _> = {
            let mut blocks = ArenaVec::new_in(draft.scratch);
            blocks.extend(draft.alive_blocks());
            blocks
        };
        let mut pending = ArenaVec::new_in(draft.scratch);
        for block in blocks {
            let old = &draft.block(block).insts;
            let mut insts = ArenaVec::with_capacity_in(old.len(), draft.scratch);
            for &inst in old {
                for index in group(&self.before, inst) {
                    insts.push(self.before[index].1);
                }
                // The instruction, then what goes after it, and after that
                // in turn, depth first in the order they were made.
                pending.push(inst);
                while let Some(next) = pending.pop() {
                    insts.push(next);
                    for index in group(&self.after, next).rev() {
                        pending.push(self.after[index].1);
                    }
                }
            }
            draft.block_mut(block).insts = insts;
        }
    }
}
