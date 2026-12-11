//! The rounds of steps 1 and 2 of [`super::resolve_function`]: answering the
//! queries, folding what uses an answer, and deciding the block parameters
//! that receive one constant, until nothing changes.
//!
//! Each round does what a walk of every reachable block in reverse
//! post-order would, followed by a look at every block's parameters, but
//! reads only what the round before changed. An instruction or a branch
//! folds only on the values it uses: whether one is an answer's (`decided`)
//! and what it is as a constant or a replacement. So [`Rounds`] keeps, for
//! each value, the places that use it ([`Use`]), and when an answer changes
//! a value it queues those places alone: an instruction or a branch for
//! this round's walk or the next, the block an edge argument goes to for
//! the parameters. A chain of `n` joins, each decided by the answer the
//! round before decided, took `n` walks of the whole function: 6.2 s for
//! 2,000 in an unoptimized build.
//!
//! The changes are the same as the whole walks made, in the same order:
//!
//! - The walk takes the queued places in the reverse post-order of the function
//!   as the rounds found it. What a place reads was defined in a block that
//!   dominates its own, or before it in its block, and a value an instruction
//!   folds to is an operand of it, so a place is taken after everything that
//!   can change what it reads, in that order as in the reverse post-order of
//!   any later round. An answer queues only places that come later, which this
//!   walk takes.
//! - The parameters are decided from what every candidate block receives before
//!   the first is decided, and in the order of the blocks, as one look at every
//!   block did. A candidate is a block that lost an edge or receives a value an
//!   answer changed this round; any other block receives what it did when it
//!   was last looked at. A candidate reads its own incoming edges, indexed by
//!   target when the rounds begin, not every edge of each predecessor: a
//!   `switch` that jumps to each of `n` joins decided one per round was read
//!   whole in each round, 2.5 s for 8,000 joins in an unoptimized build. An
//!   edge keeps its place among its branch's edges until the branch folds,
//!   which leaves the one edge of a jump.
//! - The blocks reachable after a round's branches folded are those with an
//!   edge from a reachable block that comes before them in the reverse
//!   post-order: in a function whose every retreating edge is a back edge, a
//!   block reached only by its back edges is reached by nothing. A function
//!   with an irreducible loop finds them again from the entry instead.
//!
//! GNU extension: GCC manual, "Other Built-in Functions Provided by GCC",
//! `__builtin_constant_p`.

use super::{
    Received,
    is_decided,
    uses_decided,
};
use crate::{
    ir::{
        Block,
        DominatorTree,
        Entity,
        Inst,
        InstData,
        Signature,
        Type,
        Value,
    },
    optimizer::{
        draft::{
            Constant,
            Draft,
            Term,
        },
        fold,
        report::OptimizationReport,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Runs the rounds until one neither folds nor decides anything. `decided`
/// marks the values the answers changed and `released` gathers what folded
/// instructions and branches used, as [`super::resolve_function`] reads
/// them.
pub(super) fn run<'s>(
    draft: &mut Draft<'_, 's>,
    signature: Signature<'_>,
    edges_before: &[u32],
    decided: &mut ArenaVec<'s, bool>,
    released: &mut ArenaVec<'s, Value>,
) {
    let mut rounds = Rounds::new(draft);
    loop {
        decided.resize(draft.value_count(), false);
        let changed = rounds.walk(draft, signature, decided, released);
        rounds.update_reachable(draft);
        if !rounds.decide_parameters(draft, edges_before, decided) && !changed {
            break;
        }
    }
    // Where `Draft::add_constant` would have put the parameters' constants,
    // before anything reads the entry block's list.
    draft.place_queued_constants();
}

/// A place that reads a value, and so may change when the value does.
#[derive(Clone, Copy)]
enum Use {
    /// An operand of an instruction that may fold.
    Inst(Inst),
    /// The condition of a block's `brif` or `switch`.
    Condition(Block),
    /// An argument of an edge into a block, for its parameters.
    Argument(Block),
}

/// A place in the walk: a block's number in the reverse post-order, and an
/// instruction's among those of the block that may fold, or [`NONE`] for
/// the block's branch.
type Key = (u32, u32);

/// The end of a list, and the branch's ordinal in a [`Key`].
const NONE: u32 = u32::MAX;

/// The state the rounds share.
struct Rounds<'s> {
    tree:        DominatorTree<'s>,
    /// The instructions that may fold, block by block in order:
    /// `insts[starts[b]..starts[b + 1]]` for block `b`.
    insts:       ArenaVec<'s, Inst>,
    starts:      ArenaVec<'s, u32>,
    /// Each such instruction's place in the walk ([`Self::key`]), by
    /// instruction.
    keys:        ArenaVec<'s, Option<Key>>,
    /// The uses of each value, as lists threaded through `uses`: a value's
    /// first and last entry, by value, and each entry's next.
    uses:        ArenaVec<'s, (Use, u32)>,
    first:       ArenaVec<'s, u32>,
    last:        ArenaVec<'s, u32>,
    /// The places queued for the walk, a binary min-heap of keys, with
    /// whether each instruction and each block's branch is in it.
    heap:        ArenaVec<'s, Key>,
    queued:      ArenaVec<'s, bool>,
    branching:   ArenaVec<'s, bool>,
    /// The blocks reachable, as of the end of the last round's walk.
    reachable:   ArenaVec<'s, bool>,
    /// How many edges reach each block from reachable blocks before it in
    /// the reverse post-order.
    forward:     ArenaVec<'s, u32>,
    /// Whether a retreating edge enters a block that does not dominate its
    /// source, so that [`Self::forward`] does not tell what is reachable.
    irreducible: bool,
    /// The edges this round's folded branches dropped, by source and target.
    dropped:     ArenaVec<'s, (Block, Block)>,
    /// The edges from the reachable blocks into each block, as each source
    /// and the edge's place among its branch's edges, by target in order:
    /// `incoming[into[b]..into[b + 1]]` for block `b`, those of one source
    /// together.
    incoming:    ArenaVec<'s, (Block, u32)>,
    into:        ArenaVec<'s, u32>,
    /// Whether a round folded each block's branch to a jump, whose one edge
    /// is no longer at the place [`Self::incoming`] gives.
    folded:      ArenaVec<'s, bool>,
    /// The blocks whose parameters the round looks at, and whether each
    /// block is one.
    candidates:  ArenaVec<'s, Block>,
    candidate:   ArenaVec<'s, bool>,
    /// What each parameter of a candidate receives, by value; and for each
    /// candidate the edges reaching it and whether one passes it a value an
    /// answer changed.
    received:    ArenaVec<'s, Received>,
    edges_now:   ArenaVec<'s, u32>,
    answered:    ArenaVec<'s, bool>,
}

impl<'s> Rounds<'s> {
    /// Lists the uses of every value in the reachable blocks and queues
    /// every place for the first walk.
    fn new(draft: &Draft<'_, 's>) -> Self {
        let scratch = draft.scratch;
        let blocks = draft.block_count();
        let graph = draft.control_flow_graph();
        let tree = DominatorTree::from_cfg(&graph, scratch);
        let mut rounds = Self {
            incoming: ArenaVec::new_in(scratch),
            into: filled(scratch, blocks + 1, 0),
            folded: filled(scratch, blocks, false),
            insts: ArenaVec::new_in(scratch),
            starts: filled(scratch, blocks + 1, 0),
            keys: filled(scratch, draft.inst_count(), None),
            uses: ArenaVec::new_in(scratch),
            first: filled(scratch, draft.value_count(), NONE),
            last: filled(scratch, draft.value_count(), NONE),
            heap: ArenaVec::new_in(scratch),
            queued: filled(scratch, draft.inst_count(), false),
            branching: filled(scratch, blocks, false),
            reachable: filled(scratch, blocks, false),
            forward: filled(scratch, blocks, 0),
            irreducible: false,
            dropped: ArenaVec::new_in(scratch),
            candidates: ArenaVec::new_in(scratch),
            candidate: filled(scratch, blocks, false),
            received: filled(scratch, draft.value_count(), Received::Nothing),
            edges_now: filled(scratch, blocks, 0),
            answered: filled(scratch, blocks, false),
            tree,
        };
        for index in 0..blocks {
            let block = Block::new(index);
            rounds.starts[index] = len_u32(rounds.insts.len());
            if !rounds.tree.is_reachable(block) {
                continue;
            }
            rounds.reachable[index] = true;
            for &inst in &draft.block(block).insts {
                if draft.inst_constant(inst).is_some() || draft.inst_result(inst).is_none() {
                    continue;
                }
                let ordinal = len_u32(rounds.insts.len()) - rounds.starts[index];
                rounds.keys[inst.index()] = Some(rounds.key(block, ordinal));
                rounds.insts.push(inst);
                draft.for_each_operand(inst, |value| rounds.add_use(value, Use::Inst(inst)));
            }
            let term = &draft.block(block).term;
            if let Term::Brif { cond: value, .. } | Term::Switch { value, .. } = *term {
                rounds.add_use(value, Use::Condition(block));
            }
            for edge in term.edges() {
                for &arg in &edge.args {
                    rounds.add_use(arg, Use::Argument(edge.target));
                }
                rounds.edge_counted(block, edge.target);
            }
        }
        rounds.starts[blocks] = len_u32(rounds.insts.len());
        rounds.index_incoming(draft);
        // The first walk reads every place.
        for index in 0..rounds.insts.len() {
            let inst = rounds.insts[index];
            rounds.queue_inst(inst);
        }
        for index in 0..blocks {
            if rounds.reachable[index] {
                rounds.queue_branch(Block::new(index));
            }
        }
        rounds
    }

    /// Fills [`Self::incoming`] with the edges out of the reachable blocks,
    /// by target, each target's in the order of their sources.
    fn index_incoming(&mut self, draft: &Draft<'_, 's>) {
        let blocks = draft.block_count();
        for index in (0..blocks).filter(|&index| self.reachable[index]) {
            for edge in draft.block(Block::new(index)).term.edges() {
                self.into[edge.target.index() + 1] += 1;
            }
        }
        for index in 0..blocks {
            self.into[index + 1] += self.into[index];
        }
        let mut next = filled(draft.scratch, blocks, 0);
        next.copy_from_slice(&self.into[..blocks]);
        self.incoming
            .resize(self.into[blocks] as usize, (Draft::entry(), 0));
        for index in (0..blocks).filter(|&index| self.reachable[index]) {
            let source = Block::new(index);
            for (ordinal, edge) in draft.block(source).term.edges().enumerate() {
                let slot = &mut next[edge.target.index()];
                self.incoming[*slot as usize] = (source, len_u32(ordinal));
                *slot += 1;
            }
        }
    }

    /// Counts the edge from reachable `source` to `target` in
    /// [`Self::forward`], or notes that it makes the loops irreducible.
    fn edge_counted(&mut self, source: Block, target: Block) {
        if self.place(source) < self.place(target) {
            self.forward[target.index()] += 1;
        } else if !self.tree.dominates(target, source) {
            self.irreducible = true;
        }
    }

    /// Answers and folds the queued places in order, and those their
    /// changes queue behind them. Returns whether anything changed.
    fn walk(
        &mut self,
        draft: &mut Draft<'_, 's>,
        signature: Signature<'_>,
        decided: &mut [bool],
        released: &mut ArenaVec<'s, Value>,
    ) -> bool {
        let mut changed = false;
        while let Some((place, ordinal)) = self.pop() {
            let block = self.tree.reverse_post_order()[place as usize];
            let inst = (ordinal != NONE)
                .then(|| self.insts[(self.starts[block.index()] + ordinal) as usize]);
            match inst {
                | Some(inst) => self.queued[inst.index()] = false,
                | None => self.branching[block.index()] = false,
            }
            // A block that this walk's branches cut off is still walked, as
            // it was reachable when the round began; one an earlier round
            // cut off is not.
            if !self.reachable[block.index()] {
                continue;
            }
            changed |= match inst {
                | Some(inst) => self.answer_inst(draft, inst, signature, decided, released),
                | None => self.answer_branch(draft, block, decided, released),
            };
        }
        changed
    }

    /// Answers `inst` if it is a query, or folds it if it uses a value an
    /// answer changed, and queues what uses its result.
    fn answer_inst(
        &mut self,
        draft: &mut Draft<'_, 's>,
        inst: Inst,
        signature: Signature<'_>,
        decided: &mut [bool],
        released: &mut ArenaVec<'s, Value>,
    ) -> bool {
        if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
            return false;
        }
        let Some(result) = draft.inst_result(inst) else {
            return false;
        };
        if decided[result.index()] {
            return false;
        }
        let mark = released.len();
        draft.for_each_operand(inst, |value| released.push(value));
        let folded = if let InstData::IsConstant { arg } = *draft.inst(inst) {
            let answer = fold::is_number(draft, arg);
            draft.set_constant(inst, Constant::Int(Type::I1, u128::from(answer)));
            true
        } else {
            uses_decided(draft, inst, decided) && fold::fold_one(draft, inst, signature)
        };
        if !folded {
            released.truncate(mark);
            return false;
        }
        decided[result.index()] = true;
        self.changed(draft, result);
        true
    }

    /// Folds the branch of `block` if its condition is a value an answer
    /// changed, and notes the edges it drops.
    fn answer_branch(
        &mut self,
        draft: &mut Draft<'_, 's>,
        block: Block,
        decided: &[bool],
        released: &mut ArenaVec<'s, Value>,
    ) -> bool {
        let condition = match draft.block(block).term {
            | Term::Brif { cond, .. } => cond,
            | Term::Switch { value, .. } => value,
            | _ => return false,
        };
        if !is_decided(decided, condition) {
            return false;
        }
        // The branch gives up its condition and the arguments of the edges
        // it drops.
        let mark = released.len();
        released.push(draft.resolve(condition));
        for edge in draft.block(block).term.edges() {
            released.extend(edge.args.iter().map(|&arg| draft.resolve(arg)));
        }
        let first = self.dropped.len();
        self.dropped.extend(
            draft
                .block(block)
                .term
                .edges()
                .map(|edge| (block, edge.target)),
        );
        if !fold::fold_terminator(draft, block, &mut OptimizationReport::new(None)) {
            released.truncate(mark);
            self.dropped.truncate(first);
            return false;
        }
        // The kept edge is one of those listed.
        let Term::Jump(kept) = &draft.block(block).term else {
            unreachable!("a folded branch jumps")
        };
        self.folded[block.index()] = true;
        let kept = self.dropped[first..]
            .iter()
            .position(|&(_, target)| target == kept.target)
            .expect("the kept edge was the branch's");
        _ = self.dropped.swap_remove(first + kept);
        true
    }

    /// Takes the edges this round's branches dropped out of the graph, and
    /// with them the blocks nothing reaches any more. Each block that lost
    /// an edge is a candidate.
    fn update_reachable(&mut self, draft: &Draft<'_, 's>) {
        if self.dropped.is_empty() {
            return;
        }
        let mut dropped = std::mem::replace(&mut self.dropped, ArenaVec::new_in(draft.scratch));
        if self.irreducible {
            let now = draft.reachable();
            for &(_, target) in &dropped {
                self.add_candidate(target);
            }
            for index in 0..now.len() {
                if self.reachable[index] && !now[index] {
                    self.reachable[index] = false;
                    for edge in draft.block(Block::new(index)).term.edges() {
                        self.add_candidate(edge.target);
                    }
                }
            }
        } else {
            let mut unreached = ArenaVec::new_in(draft.scratch);
            for &(source, target) in &dropped {
                self.drop_edge(source, target, &mut unreached);
            }
            while let Some(block) = unreached.pop() {
                self.reachable[block.index()] = false;
                for edge in draft.block(block).term.edges() {
                    self.drop_edge(block, edge.target, &mut unreached);
                }
            }
        }
        dropped.clear();
        self.dropped = dropped;
    }

    /// Takes the edge from `source`, reachable until now, to `target` out
    /// of [`Self::forward`], adding `target` to `unreached` when that was
    /// its last.
    fn drop_edge(&mut self, source: Block, target: Block, unreached: &mut ArenaVec<'s, Block>) {
        self.add_candidate(target);
        if self.place(source) < self.place(target) {
            let count = &mut self.forward[target.index()];
            *count -= 1;
            if *count == 0 && target != Draft::entry() {
                unreached.push(target);
            }
        }
    }

    /// Makes each parameter of a reachable candidate block that receives
    /// one constant on every edge from a reachable block that constant,
    /// where the answers removed an edge into the block (it has fewer than
    /// `edges_before`) or an edge passes it a value an answer changed. A
    /// parameter a loop passes back to itself receives nothing new on that
    /// edge. Returns whether it decided one.
    fn decide_parameters(
        &mut self,
        draft: &mut Draft<'_, 's>,
        edges_before: &[u32],
        decided: &mut ArenaVec<'s, bool>,
    ) -> bool {
        let mut candidates =
            std::mem::replace(&mut self.candidates, ArenaVec::new_in(draft.scratch));
        // Each edge into a reachable candidate from a reachable block, read
        // once: in place while its branch is whole, or as the jump's edge,
        // once for its source, after the branch folded.
        for &block in &candidates {
            if !self.reachable[block.index()] {
                continue;
            }
            let mut last_folded = None;
            let range = self.into[block.index()] as usize..self.into[block.index() + 1] as usize;
            for at in range {
                let (source, ordinal) = self.incoming[at];
                if !self.reachable[source.index()] {
                    continue;
                }
                let term = &draft.block(source).term;
                if !self.folded[source.index()] {
                    let edge = term
                        .edge(ordinal as usize)
                        .expect("an edge of a whole branch keeps its place");
                    self.receive(draft, block, &edge.args, decided);
                } else if last_folded != Some(source) {
                    last_folded = Some(source);
                    for edge in term.edges().filter(|edge| edge.target == block) {
                        self.receive(draft, block, &edge.args, decided);
                    }
                }
            }
        }
        candidates.sort_unstable_by_key(|block| block.index());
        let mut decisions = ArenaVec::new_in(draft.scratch);
        for &block in &candidates {
            let index = block.index();
            self.candidate[index] = false;
            let qualifies = self.reachable[index]
                && (self.answered[index] || self.edges_now[index] < edges_before[index]);
            self.answered[index] = false;
            self.edges_now[index] = 0;
            for &param in &draft.block(block).params {
                let received =
                    std::mem::replace(&mut self.received[param.index()], Received::Nothing);
                if let Received::One(constant) = received
                    && qualifies
                    && !is_decided(decided, param)
                {
                    decisions.push((param, constant));
                }
            }
        }
        candidates.clear();
        self.candidates = candidates;
        for &(param, constant) in &decisions {
            let value = draft.queue_constant(constant);
            draft.replace(param, value);
            // Both are decided: an edge out of the block passes the constant.
            decided.resize(draft.value_count(), false);
            decided[param.index()] = true;
            decided[value.index()] = true;
            self.changed(draft, param);
        }
        !decisions.is_empty()
    }

    /// Adds what the edge into `block` with `args` passes to what its
    /// parameters receive.
    fn receive(&mut self, draft: &Draft<'_, 's>, block: Block, args: &[Value], decided: &[bool]) {
        let index = block.index();
        self.edges_now[index] += 1;
        for (&param, &written) in draft.block(block).params.iter().zip(args) {
            let arg = draft.resolve(written);
            if arg == draft.resolve(param) {
                continue;
            }
            // The argument as written may be a folded instruction that
            // `fold` replaced by an operand, or a parameter decided in an
            // earlier round, which now resolves to its constant.
            self.answered[index] |= is_decided(decided, written) || is_decided(decided, arg);
            let slot = &mut self.received[param.index()];
            *slot = match (*slot, draft.constant(arg)) {
                | (Received::Nothing, Some(constant)) => Received::One(constant),
                | (Received::One(first), Some(constant)) if first == constant => *slot,
                | _ => Received::Varies,
            };
        }
    }

    /// Queues every place that reads `value`, which an answer just changed,
    /// and moves its uses to the value that replaced it, if one did.
    fn changed(&mut self, draft: &Draft<'_, 's>, value: Value) {
        let mut entry = self.first.get(value.index()).copied().unwrap_or(NONE);
        while entry != NONE {
            let (place, next) = self.uses[entry as usize];
            match place {
                | Use::Inst(inst) => self.queue_inst(inst),
                | Use::Condition(block) => self.queue_branch(block),
                | Use::Argument(block) => self.add_candidate(block),
            }
            entry = next;
        }
        let replacement = draft.resolve(value);
        if replacement == value || self.first[value.index()] == NONE {
            return;
        }
        let (first, last) = (self.first[value.index()], self.last[value.index()]);
        self.first[value.index()] = NONE;
        self.last[value.index()] = NONE;
        self.grow_lists(replacement);
        match self.last[replacement.index()] {
            | NONE => self.first[replacement.index()] = first,
            | tail => self.uses[tail as usize].1 = first,
        }
        self.last[replacement.index()] = last;
    }

    fn add_use(&mut self, value: Value, place: Use) {
        let entry = len_u32(self.uses.len());
        self.uses.push((place, NONE));
        self.grow_lists(value);
        match self.last[value.index()] {
            | NONE => self.first[value.index()] = entry,
            | tail => self.uses[tail as usize].1 = entry,
        }
        self.last[value.index()] = entry;
    }

    /// Makes room in the lists for `value`, which may be one the rounds
    /// added.
    fn grow_lists(&mut self, value: Value) {
        if value.index() >= self.first.len() {
            self.first.resize(value.index() + 1, NONE);
            self.last.resize(value.index() + 1, NONE);
        }
    }

    fn add_candidate(&mut self, block: Block) {
        if !self.candidate[block.index()] {
            self.candidate[block.index()] = true;
            self.candidates.push(block);
        }
    }

    fn queue_inst(&mut self, inst: Inst) {
        if let Some(Some(key)) = self.keys.get(inst.index()).copied()
            && !self.queued[inst.index()]
        {
            self.queued[inst.index()] = true;
            self.push(key);
        }
    }

    fn queue_branch(&mut self, block: Block) {
        if self.tree.is_reachable(block) && !self.branching[block.index()] {
            self.branching[block.index()] = true;
            self.push(self.key(block, NONE));
        }
    }

    /// The place in the walk of `block`'s instruction `ordinal`.
    fn key(&self, block: Block, ordinal: u32) -> Key {
        (self.place(block), ordinal)
    }

    /// The block's number in the reverse post-order the rounds began with.
    fn place(&self, block: Block) -> u32 {
        self.tree.reverse_post_order_number(block)
    }

    fn push(&mut self, key: Key) {
        self.heap.push(key);
        let mut child = self.heap.len() - 1;
        while child > 0 {
            let parent = (child - 1) / 2;
            if self.heap[parent] <= self.heap[child] {
                break;
            }
            self.heap.swap(parent, child);
            child = parent;
        }
    }

    fn pop(&mut self) -> Option<Key> {
        let top = *self.heap.first()?;
        let tail = self.heap.pop().expect("the heap has a top");
        if let Some(root) = self.heap.first_mut() {
            *root = tail;
            let mut parent = 0;
            loop {
                let mut least = parent;
                for child in [2 * parent + 1, 2 * parent + 2] {
                    if child < self.heap.len() && self.heap[child] < self.heap[least] {
                        least = child;
                    }
                }
                if least == parent {
                    break;
                }
                self.heap.swap(parent, least);
                parent = least;
            }
        }
        Some(top)
    }
}

/// `len` copies of `value`.
fn filled<T: Clone>(scratch: &Bump, len: usize, value: T) -> ArenaVec<'_, T> {
    let mut vec = ArenaVec::with_capacity_in(len, scratch);
    vec.resize(len, value);
    vec
}

fn len_u32(len: usize) -> u32 {
    u32::try_from(len).expect("a function has fewer than 2^32 instructions and uses")
}
