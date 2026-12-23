//! Dead code elimination.
//!
//! The IR keeps no use lists, so the pass computes use counts as an analysis
//! ([`Draft::use_counts`]) and then works through two kinds of candidate with
//! an explicit worklist:
//!
//! - an instruction whose result has no uses and which has no side effect;
//! - a block parameter, other than the entry's, with no uses.
//!
//! Removing an instruction releases its operands, which may leave their
//! definitions unused; removing a parameter also removes the matching
//! argument from every edge into its block, which releases those arguments.
//! Each removal asks the report for permission first, and after a refusal
//! nothing more is removed, so every removal that did happen was valid on its
//! own.
//!
//! What has a side effect: stores, `copy`, `fill`, calls, volatile loads,
//! the `va_*` operations (`va_arg` advances the list) and `landing_pad`,
//! which every landing block starts with. A load that is not
//! volatile may be removed even though it could trap: a trapping load is
//! undefined behaviour, which the program may not rely on (C99 §6.5.3.2
//! paragraph 4, p. 79; PDF p. 91). Unused division is removable for the same
//! reason. Branch conditions and returned values are always used.
//!
//! A cycle of values that only feed each other through block parameters keeps
//! each use count positive, so the pass leaves it; that needs an aggressive
//! (mark and sweep) variant, which the prototype omits.
//!
//! C99: §5.1.2.3 paragraph 5, pp. 13-14; PDF pp. 25-26 (only volatile
//! accesses, file writes and interactive I/O are observable).

use super::{
    draft::{
        Draft,
        IncomingEdges,
    },
    report::OptimizationReport,
};
use crate::{
    ir::{
        Block,
        Entity,
        Inst,
        InstData,
        InstFlags,
        Opcode,
        Value,
        ValueDef,
    },
    util::bump::ArenaVec,
};

/// Removes dead instructions and parameters from one function. Returns
/// whether it removed anything.
pub(super) fn run(draft: &mut Draft<'_, '_>, report: &mut OptimizationReport) -> bool {
    let mut counts = draft.use_counts();
    let mut params = Params::of(draft);
    let mut worklist: ArenaVec<'_, Candidate> = ArenaVec::new_in(draft.scratch);
    for block in draft.alive_blocks() {
        for &inst in draft.block(block).insts.iter().rev() {
            worklist.push(Candidate::Inst(inst));
        }
        if block != Draft::entry() {
            for &param in draft.block(block).params.iter().rev() {
                worklist.push(Candidate::Param(param));
            }
        }
    }
    let mut changed = false;
    while let Some(candidate) = worklist.pop() {
        let released = match candidate {
            | Candidate::Inst(inst) => remove_inst(draft, &mut counts, inst, report),
            | Candidate::Param(param) => params.remove(draft, &mut counts, param, report),
        };
        let Some(released) = released else {
            if report.limit_reached() {
                break;
            }
            continue;
        };
        changed = true;
        for value in released {
            if counts[value.index()] != 0 {
                continue;
            }
            match draft.value_def(value) {
                | ValueDef::Result(def) => worklist.push(Candidate::Inst(def)),
                | ValueDef::Param(..) => worklist.push(Candidate::Param(value)),
            }
        }
    }
    if changed {
        params.sweep(draft);
        draft.sweep();
    }
    changed
}

#[derive(Clone, Copy, Debug)]
enum Candidate {
    Inst(Inst),
    /// A block parameter, named by its value.
    Param(Value),
}

/// Removes `inst` if it is dead. Returns the values it released, or `None`
/// if it stays.
fn remove_inst<'s>(
    draft: &mut Draft<'_, 's>,
    counts: &mut [u32],
    inst: Inst,
    report: &mut OptimizationReport,
) -> Option<ArenaVec<'s, Value>> {
    if draft.is_removed(inst) {
        return None;
    }
    let result = draft.inst_result(inst)?;
    // An unused floating operation still raises its exceptions where the
    // floating environment is observable.
    if counts[result.index()] != 0
        || has_side_effects(draft.inst(inst))
        || draft.keeps_floating_environment(draft.inst(inst))
        || !report.allow()
    {
        return None;
    }
    draft.remove_inst(inst);
    let mut released = ArenaVec::new_in(draft.scratch);
    draft.for_each_operand(inst, |value| {
        counts[value.index()] -= 1;
        released.push(value);
    });
    Some(released)
}

/// The block parameters of a function while dead ones are found. A dead
/// parameter is only marked, and [`Params::sweep`] drops the marked ones of
/// each block together with their arguments: a join that loses most of its
/// parameters would otherwise shift the rest once for each.
struct Params<'s> {
    /// Each parameter's position in its block, by value index; `u32::MAX`
    /// for the values that are not parameters of a live block.
    positions: ArenaVec<'s, u32>,
    /// Whether the parameter was found dead, by value index.
    dead:      ArenaVec<'s, bool>,
    /// The blocks with a dead parameter, and whether each block is one.
    blocks:    ArenaVec<'s, Block>,
    listed:    ArenaVec<'s, bool>,
    /// This pass adds no edges, so the edges listed up front are still
    /// exactly the edges into each block.
    incoming:  IncomingEdges<'s>,
}

impl<'s> Params<'s> {
    fn of(draft: &Draft<'_, 's>) -> Self {
        let values = draft.value_count();
        let mut positions = ArenaVec::with_capacity_in(values, draft.scratch);
        positions.resize(values, u32::MAX);
        for block in draft.alive_blocks() {
            for (position, &param) in draft.block(block).params.iter().enumerate() {
                positions[param.index()] =
                    u32::try_from(position).expect("a block has fewer than 2^32 parameters");
            }
        }
        let mut dead = ArenaVec::with_capacity_in(values, draft.scratch);
        dead.resize(values, false);
        let mut listed = ArenaVec::with_capacity_in(draft.blocks.len(), draft.scratch);
        listed.resize(draft.blocks.len(), false);
        Self {
            positions,
            dead,
            blocks: ArenaVec::new_in(draft.scratch),
            listed,
            incoming: draft.incoming_edges(),
        }
    }

    /// Marks the block parameter `param` dead if it is unused. Returns the
    /// matching argument of every edge into its block, which it releases, or
    /// `None` if the parameter stays.
    fn remove(
        &mut self,
        draft: &Draft<'_, 's>,
        counts: &mut [u32],
        param: Value,
        report: &mut OptimizationReport,
    ) -> Option<ArenaVec<'s, Value>> {
        let ValueDef::Param(block, _) = draft.value_def(param) else {
            return None;
        };
        let position = self.positions[param.index()];
        if position == u32::MAX
            || self.dead[param.index()]
            || block == Draft::entry()
            || counts[param.index()] != 0
            || !report.allow()
        {
            return None;
        }
        if !self.listed[block.index()] {
            self.listed[block.index()] = true;
            self.blocks.push(block);
        }
        self.dead[param.index()] = true;
        let mut released = ArenaVec::new_in(draft.scratch);
        for &(source, edge) in self.incoming.of(block) {
            let edge = draft
                .block(source)
                .term
                .edge(edge as usize)
                .expect("the edge was listed from this terminator");
            let arg = draft.resolve(edge.args[position as usize]);
            counts[arg.index()] -= 1;
            released.push(arg);
        }
        Some(released)
    }

    /// Drops the parameters marked dead and their arguments.
    fn sweep(&self, draft: &mut Draft<'_, 's>) {
        let mut dead = ArenaVec::new_in(draft.scratch);
        for &block in &self.blocks {
            dead.clear();
            dead.extend(
                draft
                    .block(block)
                    .params
                    .iter()
                    .map(|&param| self.dead[param.index()]),
            );
            draft.remove_params(&self.incoming, block, &dead);
        }
    }
}

/// Whether removing the instruction would change what the program does besides
/// defining a value.
pub(super) fn has_side_effects(data: &InstData) -> bool {
    match *data {
        | InstData::Nullary {
            opcode:
                Opcode::StackSave
                | Opcode::DebugTrap
                | Opcode::ReadTimestamp
                | Opcode::GetRounding
                | Opcode::SaveRounding
                | Opcode::DenormalsAreZero,
            ..
        }
        | InstData::Atomic { .. }
        | InstData::LandingPad
        | InstData::VaArgAggregate { .. }
        | InstData::DynAlloca { .. }
        | InstData::Store { .. }
        | InstData::MemoryRange { .. }
        | InstData::Apply { .. }
        | InstData::Call { .. }
        | InstData::CallIndirect { .. }
        | InstData::InlineAsm { .. }
        | InstData::Intrinsic { .. }
        | InstData::Unary {
            opcode:
                Opcode::VaStart
                | Opcode::VaArg
                | Opcode::VaEnd
                | Opcode::StackRestore
                | Opcode::SetRounding
                | Opcode::RestoreRounding
                | Opcode::SjljSetjmp
                | Opcode::SjljLongjmp
                | Opcode::ApplyReturn
                | Opcode::Assume,
            ..
        }
        | InstData::Binary {
            opcode: Opcode::VaCopy,
            ..
        } => true,
        | InstData::Load { flags, .. } => flags.contains(InstFlags::VOLATILE),
        | _ => false,
    }
}
