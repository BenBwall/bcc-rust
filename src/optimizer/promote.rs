//! Stack-slot promotion (mem2reg): turns a stack slot that is only loaded and
//! stored as one scalar into SSA values carried by block parameters.
//!
//! A slot is *promotable* when every use of every `stack_addr` of it is the
//! address operand of a non-volatile `load` or `store`, all of one type whose
//! size is the slot's size. Anything else lets the address escape and keeps
//! the slot: passing it to a call or a branch, storing the address itself,
//! offsetting it with `ptr_add`, converting it with `ptrtoint`, or handing it
//! to `copy` or `fill`; so do a volatile access, two access types, and an
//! access narrower than the slot. A slot nothing loads or stores is
//! promotable too, and simply disappears.
//!
//! The pass uses the classic construction of Cytron et al. ("Efficiently
//! computing static single assignment form and the control dependence graph",
//! 1991), pruned by liveness, rather than Braun et al.'s on-the-fly one: the
//! draft already holds a whole CFG, so the dominator tree
//! ([`DominatorTree::from_cfg`]) and its frontiers ([`DominanceFrontiers`])
//! are cheap, and the construction needs neither recursion nor the use lists
//! that Braun's trivial-phi removal relies on. For each slot:
//!
//! 1. **Liveness.** A block is live-in if it loads the slot before storing it,
//!    or if a successor is live-in and the block does not store it; a backwards
//!    worklist over the reachable blocks finds them.
//! 2. **Placement.** The iterated dominance frontier of the blocks that store
//!    the slot, restricted to the live-in blocks, gets one new block parameter
//!    each (pruned SSA: no parameter is born dead).
//! 3. **Renaming.** With a block's dominators first, the value at a block's
//!    entry is its new parameter if it got one, else the value at its immediate
//!    dominator's exit, else (in the entry) none, because the slot is
//!    uninitialized there. A load is replaced by the current value, or where
//!    there is none by a `freeze` of `poison`, a store makes its operand
//!    current, and both are removed, along with the `stack_addr`s.
//! 4. **Edges.** Every edge into a block with a new parameter passes the value
//!    at its source's exit, or `poison` where there is none.
//!
//! A function has many slots, and most are used in a few blocks, so no step
//! looks at every block for a slot. Liveness is found only for a slot whose
//! stores have a frontier at all. Renaming visits the blocks that access the
//! slot, those with a new parameter and the sources of the edges into them,
//! in preorder of the dominator tree: a stack of the visited blocks that
//! dominate the current one has its nearest such dominator on top, whose exit
//! value is what the chain of immediate dominators in between would hand
//! down. The per-block buffers are cleared through lists of the blocks a
//! slot touched.
//!
//! The two uninitialized cases differ on purpose. A read on a path without a
//! store is a fixed if arbitrary value, so `x &= 0xff` leaves the upper bits
//! clear and a test of them decides nothing about the rest of the function, as
//! GCC and Clang read it (gcc.c-torture/execute/pr43629.c). An edge can stay
//! `poison`: a parameter it reaches holds the value the other edges pass, as
//! LLVM folds a `phi` with an `undef` operand, so `int x; if (c) x = f();`
//! costs no merge. Reading the local on the path that did not store it is what
//! C leaves undefined.
//!
//! For a counter kept in `slot0`,
//!
//! ```text
//! block0(v0: i32):                        block0(v0: i32):
//!     v1 = stack_addr slot0                   v1 = iconst.i32 0
//!     v2 = iconst.i32 0                       jump block1(v1)
//!     store.i32 v2, v1                    block1(v2: i32):
//!     jump block1                             v3 = icmp.i32 slt v2, v0
//! block1:                                     brif v3, block2, block3
//!     v3 = load.i32 v1                    block2:
//!     v4 = icmp.i32 slt v3, v0                v4 = iconst.i32 1
//!     brif v4, block2, block3                 v5 = iadd.i32 v2, v4
//! block2:                                     jump block1(v5)
//!     v5 = iconst.i32 1                   block3:
//!     v6 = iadd.i32 v3, v5                    return v2
//!     store.i32 v6, v1
//!     jump block1
//! block3:
//!     return v3
//! ```
//!
//! `block1` is in the frontier of `block2`, which stores, and loads the slot
//! first, so it gets the parameter `v2`.
//!
//! Blocks the entry cannot reach get no parameters; their loads read
//! `freeze poison` or the value stored before them in the block, which is
//! never observed. Each promoted slot is one rewrite for bisecting.
//!
//! C99: §6.2.4 paragraph 5, p. 32; PDF p. 44 (an automatic object's initial
//! value is indeterminate); C11: §6.3.2.1 paragraph 2, p. 54; PDF p. 72 makes
//! reading it undefined, which this refines; C99:
//! §6.7.3 paragraph 6, p. 109; PDF p. 121 (volatile accesses are kept as the
//! abstract machine performs them).

use super::{
    draft::{
        Constant,
        Draft,
        IncomingEdges,
    },
    frontiers::DominanceFrontiers,
    report::OptimizationReport,
};
use crate::{
    ir::{
        Block,
        ControlFlowGraph,
        DominatorTree,
        Entity,
        Inst,
        InstData,
        InstFlags,
        Opcode,
        StackSlot,
        Type,
        Value,
    },
    util::bump::ArenaVec,
};

/// Promotes every promotable stack slot of one function. Returns whether it
/// promoted any.
pub(super) fn run(draft: &mut Draft<'_, '_>, report: &mut OptimizationReport) -> bool {
    let slots = draft.stack_slot_count();
    if slots == 0 {
        return false;
    }
    let accesses = Accesses::collect(draft);
    if (0..slots).all(|index| accesses.promotable(draft, StackSlot::new(index)).is_none()) {
        return false;
    }
    let cfg = draft.control_flow_graph();
    let tree = DominatorTree::from_cfg(&cfg, draft.scratch);
    let frontiers = DominanceFrontiers::compute(&cfg, &tree, draft.scratch);
    let mut promoter = Promoter::new(draft, &cfg, &tree, &frontiers);
    let mut changed = false;
    for index in 0..slots {
        let slot = StackSlot::new(index);
        let Some(slot_use) = accesses.promotable(draft, slot) else {
            continue;
        };
        if !report.allow() {
            break;
        }
        promoter.promote(draft, accesses.of(slot), slot_use);
        draft.remove_stack_slot(slot);
        changed = true;
    }
    if changed {
        draft.sweep();
    }
    changed
}

/// How a slot's address is used, over the whole function.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlotUse {
    /// Nothing loads or stores it.
    Unused,
    /// Only non-volatile loads and stores of this type.
    Typed(Type),
    /// Something else uses the address, or the accesses disagree.
    Escaped,
}

/// What an instruction does with a slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Access {
    Load,
    Store,
    /// The `stack_addr` itself.
    Address,
}

/// Every slot's use and its accesses in layout and program order.
struct Accesses<'s> {
    uses:   ArenaVec<'s, SlotUse>,
    starts: ArenaVec<'s, u32>,
    rows:   ArenaVec<'s, (Block, Inst, Access)>,
}

impl<'s> Accesses<'s> {
    /// Scans the live blocks, unreachable ones included.
    fn collect(draft: &Draft<'_, 's>) -> Self {
        let slots = draft.stack_slot_count();
        let mut uses = ArenaVec::with_capacity_in(slots, draft.scratch);
        uses.resize(slots, SlotUse::Unused);
        let mut addresses: ArenaVec<'s, Option<StackSlot>> =
            ArenaVec::with_capacity_in(draft.value_count(), draft.scratch);
        addresses.resize(draft.value_count(), None);
        let mut pairs: ArenaVec<'s, (StackSlot, Block, Inst, Access)> =
            ArenaVec::new_in(draft.scratch);
        // Every address first, since a use can come before its `stack_addr`
        // in layout order.
        for block in draft.alive_blocks() {
            for &inst in &draft.block(block).insts {
                if let Some(slot) = stack_addr(draft, inst) {
                    let result = draft.inst_result(inst).expect("`stack_addr` has a result");
                    addresses[result.index()] = Some(slot);
                }
            }
        }
        let slot_of = |value: Value| addresses[draft.resolve(value).index()];
        let escape = |uses: &mut ArenaVec<'s, SlotUse>, value: Value| {
            if let Some(slot) = slot_of(value) {
                uses[slot.index()] = SlotUse::Escaped;
            }
        };
        for block in draft.alive_blocks() {
            let data = draft.block(block);
            for &inst in &data.insts {
                if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
                    continue;
                }
                let (ty, flags, addr, access) = match *draft.inst(inst) {
                    | InstData::StackAddr { slot } => {
                        if !draft.is_stack_slot_removed(slot) {
                            pairs.push((slot, block, inst, Access::Address));
                        }
                        continue;
                    },
                    | InstData::Load {
                        ty, flags, addr, ..
                    } => (ty, flags, addr, Access::Load),
                    | InstData::Store {
                        ty,
                        flags,
                        args: [value, addr],
                        ..
                    } => {
                        escape(&mut uses, value);
                        (ty, flags, addr, Access::Store)
                    },
                    | _ => {
                        draft.for_each_operand(inst, |value| escape(&mut uses, value));
                        continue;
                    },
                };
                let Some(slot) = slot_of(addr) else {
                    continue;
                };
                let entry = &mut uses[slot.index()];
                *entry = match *entry {
                    | _ if flags.contains(InstFlags::VOLATILE) => SlotUse::Escaped,
                    | SlotUse::Unused => SlotUse::Typed(ty),
                    | SlotUse::Typed(seen) if seen == ty => SlotUse::Typed(ty),
                    | SlotUse::Typed(_) | SlotUse::Escaped => SlotUse::Escaped,
                };
                pairs.push((slot, block, inst, access));
            }
            data.term
                .for_each_control_operand(|value| escape(&mut uses, value));
            for edge in data.term.edges() {
                for &arg in &edge.args {
                    escape(&mut uses, arg);
                }
            }
        }
        // Group the accesses by slot, keeping their order within a slot.
        let mut starts = ArenaVec::with_capacity_in(slots + 1, draft.scratch);
        starts.resize(slots + 1, 0_u32);
        for &(slot, ..) in &pairs {
            starts[slot.index() + 1] += 1;
        }
        for index in 1..starts.len() {
            starts[index] += starts[index - 1];
        }
        let mut cursors = ArenaVec::with_capacity_in(slots, draft.scratch);
        cursors.extend_from_slice(&starts[..slots]);
        let mut rows = ArenaVec::with_capacity_in(pairs.len(), draft.scratch);
        rows.resize(pairs.len(), (Block::new(0), Inst::new(0), Access::Address));
        for &(slot, block, inst, access) in &pairs {
            let cursor = &mut cursors[slot.index()];
            rows[*cursor as usize] = (block, inst, access);
            *cursor += 1;
        }
        Self { uses, starts, rows }
    }

    /// How `slot` is used if it can be promoted: [`SlotUse::Unused`], or
    /// [`SlotUse::Typed`] with a type as wide as the slot. `None` if it stays
    /// in memory.
    fn promotable(&self, draft: &Draft<'_, '_>, slot: StackSlot) -> Option<SlotUse> {
        if draft.is_stack_slot_removed(slot) {
            return None;
        }
        match self.uses[slot.index()] {
            | SlotUse::Typed(ty) if ty.bytes() != draft.stack_slot(slot).size => None,
            | SlotUse::Escaped => None,
            | slot_use @ (SlotUse::Unused | SlotUse::Typed(_)) => Some(slot_use),
        }
    }

    /// The accesses of `slot`, grouped by block in layout order and in
    /// program order within a block.
    fn of(&self, slot: StackSlot) -> &[(Block, Inst, Access)] {
        let index = slot.index();
        &self.rows[self.starts[index] as usize..self.starts[index + 1] as usize]
    }
}

/// The slot a live `stack_addr` names, if `inst` is one.
fn stack_addr(draft: &Draft<'_, '_>, inst: Inst) -> Option<StackSlot> {
    if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
        return None;
    }
    match *draft.inst(inst) {
        | InstData::StackAddr { slot } if !draft.is_stack_slot_removed(slot) => Some(slot),
        | _ => None,
    }
}

/// The analyses and per-block buffers that promoting one slot after another
/// shares; the buffers are cleared for each slot.
struct Promoter<'a, 's> {
    cfg:         &'a ControlFlowGraph<'s>,
    tree:        &'a DominatorTree<'s>,
    frontiers:   &'a DominanceFrontiers<'s>,
    /// Every edge into each block. Promotion adds arguments to edges and
    /// leaves their targets, so the edges stay as listed.
    incoming:    IncomingEdges<'s>,
    /// Each block's accesses of the slot, as a range of its rows.
    ranges:      ArenaVec<'s, (u32, u32)>,
    /// Whether the block stores the slot.
    stores:      ArenaVec<'s, bool>,
    live_in:     ArenaVec<'s, bool>,
    /// Whether the block is in the iterated dominance frontier of the stores.
    in_frontier: ArenaVec<'s, bool>,
    /// Whether the block was queued for the frontier walk.
    queued:      ArenaVec<'s, bool>,
    /// The new parameter of each block that got one.
    params:      ArenaVec<'s, Option<Value>>,
    /// The slot's value at the exit of each block renaming visited; `None`
    /// is `poison`.
    exits:       ArenaVec<'s, Option<Value>>,
    /// Whether renaming visits the block.
    visited:     ArenaVec<'s, bool>,
    worklist:    ArenaVec<'s, Block>,
    /// The blocks that access the slot, in layout order.
    accessing:   ArenaVec<'s, Block>,
    /// The blocks marked live-in by the walk.
    live:        ArenaVec<'s, Block>,
    /// The blocks queued for the frontier walk.
    frontier:    ArenaVec<'s, Block>,
    /// The blocks with a new parameter, in reverse post-order.
    joins:       ArenaVec<'s, Block>,
    /// The blocks renaming visits, then the stack of its walk.
    visits:      ArenaVec<'s, Block>,
    dominators:  ArenaVec<'s, Block>,
    /// The `poison` constant of each type, once added.
    poison:      [Option<Value>; Type::ALL.len()],
    /// The `freeze` of that constant, once added.
    frozen:      [Option<Value>; Type::ALL.len()],
}

impl<'a, 's> Promoter<'a, 's> {
    fn new(
        draft: &Draft<'_, 's>,
        cfg: &'a ControlFlowGraph<'s>,
        tree: &'a DominatorTree<'s>,
        frontiers: &'a DominanceFrontiers<'s>,
    ) -> Self {
        let blocks = draft.blocks.len();
        let flags = || {
            let mut flags = ArenaVec::with_capacity_in(blocks, draft.scratch);
            flags.resize(blocks, false);
            flags
        };
        let values = || {
            let mut values = ArenaVec::with_capacity_in(blocks, draft.scratch);
            values.resize(blocks, None);
            values
        };
        let list = || ArenaVec::new_in(draft.scratch);
        let mut ranges = ArenaVec::with_capacity_in(blocks, draft.scratch);
        ranges.resize(blocks, (0, 0));
        Self {
            cfg,
            tree,
            frontiers,
            incoming: draft.incoming_edges(),
            ranges,
            stores: flags(),
            live_in: flags(),
            in_frontier: flags(),
            queued: flags(),
            params: values(),
            exits: values(),
            visited: flags(),
            worklist: list(),
            accessing: list(),
            live: list(),
            frontier: list(),
            joins: list(),
            visits: list(),
            dominators: list(),
            poison: [None; Type::ALL.len()],
            frozen: [None; Type::ALL.len()],
        }
    }

    /// Replaces the slot whose accesses are `rows` by SSA values of its type,
    /// or only removes its `stack_addr`s if nothing loads or stores it.
    fn promote(
        &mut self,
        draft: &mut Draft<'_, 's>,
        rows: &[(Block, Inst, Access)],
        slot_use: SlotUse,
    ) {
        let SlotUse::Typed(ty) = slot_use else {
            for &(_, inst, _) in rows {
                draft.remove_inst(inst);
            }
            return;
        };
        self.reset();
        self.summarize(rows);
        self.place_params(draft, ty);
        self.rename_blocks(draft, rows, ty);
        self.pass_exits(draft, ty);
    }

    /// Clears what the last slot left in the per-block buffers.
    fn reset(&mut self) {
        for &block in &self.accessing {
            self.ranges[block.index()] = (0, 0);
            self.stores[block.index()] = false;
            self.live_in[block.index()] = false;
            self.exits[block.index()] = None;
        }
        for &block in &self.live {
            self.live_in[block.index()] = false;
        }
        for &block in &self.frontier {
            self.in_frontier[block.index()] = false;
            self.queued[block.index()] = false;
        }
        for &block in &self.joins {
            self.params[block.index()] = None;
        }
        for &block in &self.visits {
            self.visited[block.index()] = false;
            self.exits[block.index()] = None;
        }
        self.accessing.clear();
        self.live.clear();
        self.frontier.clear();
        self.joins.clear();
        self.visits.clear();
    }

    /// Records each block's range of rows, which stores the slot, and which
    /// loads it before storing it (those are live-in).
    fn summarize(&mut self, rows: &[(Block, Inst, Access)]) {
        for (index, &(block, _, access)) in rows.iter().enumerate() {
            let row = u32::try_from(index).expect("fewer than 2^32 accesses");
            let range = &mut self.ranges[block.index()];
            if range.0 == range.1 {
                *range = (row, row);
                self.accessing.push(block);
            }
            range.1 = row + 1;
            match access {
                | Access::Load if !self.stores[block.index()] => self.live_in[block.index()] = true,
                | Access::Store => self.stores[block.index()] = true,
                | Access::Load | Access::Address => {},
            }
        }
    }

    /// Step 1: spreads liveness backwards from the blocks that load first,
    /// stopping at blocks that store.
    fn find_live_in(&mut self) {
        self.worklist.clear();
        for &block in &self.accessing {
            if self.live_in[block.index()] && self.tree.is_reachable(block) {
                self.worklist.push(block);
            }
        }
        while let Some(block) = self.worklist.pop() {
            for &predecessor in self.cfg.predecessors(block) {
                let index = predecessor.index();
                if self.tree.is_reachable(predecessor)
                    && !self.live_in[index]
                    && !self.stores[index]
                {
                    self.live_in[index] = true;
                    self.live.push(predecessor);
                    self.worklist.push(predecessor);
                }
            }
        }
    }

    /// Step 2: adds a parameter to each live-in block of the iterated
    /// dominance frontier of the stores, in reverse post-order. Liveness
    /// (step 1) is found only if that frontier has a block.
    fn place_params(&mut self, draft: &mut Draft<'_, 's>, ty: Type) {
        self.worklist.clear();
        for &block in &self.accessing {
            if self.stores[block.index()] && self.tree.is_reachable(block) {
                self.queued[block.index()] = true;
                self.frontier.push(block);
                self.worklist.push(block);
            }
        }
        let mut any = false;
        while let Some(block) = self.worklist.pop() {
            for &member in self.frontiers.of(block) {
                let index = member.index();
                self.in_frontier[index] = true;
                any = true;
                if !self.queued[index] {
                    self.queued[index] = true;
                    self.frontier.push(member);
                    self.worklist.push(member);
                }
            }
        }
        if !any {
            return;
        }
        self.find_live_in();
        for &block in &self.frontier {
            if self.in_frontier[block.index()] && self.live_in[block.index()] {
                self.joins.push(block);
            }
        }
        let tree = self.tree;
        self.joins
            .sort_unstable_by_key(|&block| tree.reverse_post_order_number(block));
        for &block in &self.joins {
            self.params[block.index()] = Some(draft.add_block_param(block, ty));
        }
    }

    /// Step 3: renames the accesses of every block that has any, and finds
    /// the exit value of each source of an edge into a block with a new
    /// parameter.
    fn rename_blocks(
        &mut self,
        draft: &mut Draft<'_, 's>,
        rows: &[(Block, Inst, Access)],
        ty: Type,
    ) {
        let tree = self.tree;
        let visit = |this: &mut Self, block: Block| {
            if tree.is_reachable(block) && !this.visited[block.index()] {
                this.visited[block.index()] = true;
                this.visits.push(block);
            }
        };
        for index in 0..self.accessing.len() {
            visit(self, self.accessing[index]);
        }
        for index in 0..self.joins.len() {
            let join = self.joins[index];
            visit(self, join);
            for &predecessor in self.cfg.predecessors(join) {
                visit(self, predecessor);
            }
        }
        self.visits
            .sort_unstable_by_key(|&block| tree.preorder_number(block));
        self.dominators.clear();
        for index in 0..self.visits.len() {
            let block = self.visits[index];
            while self
                .dominators
                .last()
                .is_some_and(|&above| !tree.dominates(above, block))
            {
                _ = self.dominators.pop();
            }
            let entry = match (self.params[block.index()], self.dominators.last()) {
                | (Some(param), _) => Some(param),
                | (None, Some(&above)) => self.exits[above.index()],
                | (None, None) => None,
            };
            self.exits[block.index()] = self.rename(draft, rows, block, entry, ty);
            self.dominators.push(block);
        }
        // A block the entry does not reach reads the uninitialized slot.
        for index in 0..self.accessing.len() {
            let block = self.accessing[index];
            if !tree.is_reachable(block) {
                self.exits[block.index()] = self.rename(draft, rows, block, None, ty);
            }
        }
    }

    /// Step 3 for one block: rewrites its accesses given the value at its
    /// entry, and returns the value at its exit.
    fn rename(
        &mut self,
        draft: &mut Draft<'_, 's>,
        rows: &[(Block, Inst, Access)],
        block: Block,
        entry: Option<Value>,
        ty: Type,
    ) -> Option<Value> {
        let (start, end) = self.ranges[block.index()];
        let mut current = entry;
        for &(_, inst, access) in &rows[start as usize..end as usize] {
            match access {
                | Access::Load => {
                    let value = current.unwrap_or_else(|| self.frozen_poison(draft, ty));
                    let result = draft.inst_result(inst).expect("a load has a result");
                    draft.replace(result, value);
                },
                | Access::Store => {
                    let InstData::Store {
                        args: [value, _], ..
                    } = *draft.inst(inst)
                    else {
                        unreachable!("the access was recorded as a store");
                    };
                    current = Some(draft.resolve(value));
                },
                | Access::Address => {},
            }
            draft.remove_inst(inst);
        }
        current
    }

    /// Step 4: appends its source's exit value to each edge into a block
    /// with a new parameter. The edges come from the index, not from a scan
    /// of each source's terminator: a `switch` with a case for each of many
    /// slots would be read whole for every one of them.
    fn pass_exits(&mut self, draft: &mut Draft<'_, 's>, ty: Type) {
        for index in 0..self.joins.len() {
            let join = self.joins[index];
            for row in 0..self.incoming.of(join).len() {
                let (block, edge) = self.incoming.of(join)[row];
                let value = self.materialize(draft, self.exits[block.index()], ty);
                let edge = draft
                    .block_mut(block)
                    .term
                    .edge_mut(edge as usize)
                    .expect("the edge was listed from this terminator");
                debug_assert_eq!(edge.target, join, "the edges are as they were listed");
                edge.args.push(value);
            }
        }
    }

    /// The value a load reads from the uninitialized slot: one `freeze` of
    /// `poison` of `ty` for the function, in its entry so that it dominates
    /// every read, as the constants are.
    fn frozen_poison(&mut self, draft: &mut Draft<'_, 's>, ty: Type) -> Value {
        if let Some(frozen) = self.frozen[ty as usize] {
            return frozen;
        }
        let arg = self.materialize(draft, None, ty);
        let entry = Block::new(0);
        let position = draft
            .block(entry)
            .insts
            .iter()
            .position(|&inst| draft.inst_result(inst) == Some(arg))
            .map_or(0, |position| position + 1);
        let data = InstData::Unary {
            opcode: Opcode::Freeze,
            ty,
            arg,
        };
        let frozen = draft
            .add_inst(entry, position, data, Some(ty))
            .expect("a freeze defines a value");
        self.frozen[ty as usize] = Some(frozen);
        frozen
    }

    /// `value`, or the `poison` of `ty` for `None`.
    fn materialize(&mut self, draft: &mut Draft<'_, 's>, value: Option<Value>, ty: Type) -> Value {
        value.unwrap_or_else(|| {
            *self.poison[ty as usize]
                .get_or_insert_with(|| draft.add_constant(Constant::Poison(ty)))
        })
    }
}
