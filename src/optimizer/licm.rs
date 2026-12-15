//! Loop-invariant code motion.
//!
//! The pass finds the natural loops ([`LoopForest`]) and visits them inner
//! loops first. In each loop it walks the blocks in reverse post-order and
//! moves an instruction to the loop's *preheader* when the instruction may
//! run speculatively and every operand is defined outside the loop. Moving
//! an instruction makes its result defined outside the loop, so a chain of
//! invariant instructions moves in one walk; moving an inner loop's
//! instructions into its preheader, which lies in the enclosing loop, lets
//! the enclosing loop's walk move them further out.
//!
//! A walk covers the blocks whose innermost loop is the one at hand and the
//! preheaders made for the loops directly inside it. The other blocks of an
//! inner loop were walked for that loop, and what stayed in them stays for
//! every loop around: an instruction stays because of what it is, or because
//! an operand is defined inside the inner loop, which the walk left there
//! before it reached the instruction. So the walks cost the function's size,
//! not its size for each loop a block is nested in. The blocks of an inner
//! loop that kept everything for want of a preheader are the exception, and
//! the next loop out walks them too.
//!
//! The preheader is a block outside the loop whose only successor is the
//! header and through which every entry into the loop passes. When the
//! header has a single predecessor outside the loop and that block ends in a
//! `jump`, it is the preheader. Otherwise the pass adds one: a block with a
//! parameter for each of the header's, which passes them on in a `jump` to
//! the header, and redirects every edge into the header from outside the
//! loop to it with the same arguments. Back edges still go to the header.
//! The preheader is made only when the first instruction moves. An edge of an
//! `indirect_br` cannot be redirected, since its target is an addressed
//! block, so a loop entered by one keeps its instructions, as LLVM does for a
//! loop without a preheader.
//!
//! ```text
//! block0(v0: i32, v1: i32):           block0(v0: i32, v1: i32):
//!     v2 = iconst.i32 0                   v2 = iconst.i32 0
//!     jump block1(v2)                     v4 = imul.i32 v0, v1
//! block1(v3: i32):                        jump block1(v2)
//!     v4 = imul.i32 v0, v1            block1(v3: i32):
//!     v5 = iadd.i32 v3, v4                v5 = iadd.i32 v3, v4
//!     v6 = icmp.i32 slt v5, v1            ...
//!     brif v6, block1(v5), block2
//! ```
//!
//! Why the move is sound: an operand defined outside the loop dominates its
//! use inside it, so it dominates the header and, since every path into the
//! header passes the preheader first, the preheader too. The moved
//! instruction then runs once per entry into the loop, also when the loop
//! body would not have run it. That is harmless for a pure instruction that
//! cannot trap: a violated `nsw`, `nuw`, `exact` or `inbounds` gives poison,
//! which is undefined behaviour only where it is used, and the uses stay
//! where they were. Division and remainder trap on a zero divisor and, when
//! signed, on the most negative dividend divided by -1, so they move only
//! when the divisor is a constant other than 0 and, for a signed division,
//! other than -1. Loads, stores, calls and the `va_*` operations never move,
//! and neither does `freeze` (see `gvn.rs`).
//!
//! C99: §5.1.2.3 paragraph 5, pp. 13-14; PDF pp. 25-26 (only observable
//! behaviour must be kept); §6.5.5 paragraph 5, p. 82; PDF p. 94 (division
//! by zero is undefined, so a division must not run where it did not).

use super::{
    draft::{
        Constant,
        Draft,
        Edge,
        Term,
    },
    gvn::is_pure,
    loops::{
        Loop,
        LoopForest,
    },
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
        Opcode,
    },
    util::bump::ArenaVec,
};

/// Hoists the loop invariants of one function. Returns whether it moved
/// anything.
pub(super) fn run(draft: &mut Draft<'_, '_>, report: &mut OptimizationReport) -> bool {
    let scratch = draft.scratch;
    let cfg = draft.control_flow_graph();
    let tree = DominatorTree::from_cfg(&cfg, scratch);
    let forest = LoopForest::compute(&cfg, &tree, scratch);
    if forest.is_empty() {
        return false;
    }
    let mut state = Hoisting::new(draft, &cfg, &tree, forest);
    for block in draft.alive_blocks() {
        let data = draft.block(block);
        for &param in &data.params {
            state.defined_in[param.index()] = Some(block);
        }
        for &inst in &data.insts {
            if let Some(result) = draft.inst_result(inst) {
                state.defined_in[result.index()] = Some(block);
            }
        }
    }
    let mut changed = false;
    for lp in state.forest.loops() {
        changed |= state.hoist(draft, lp, report);
        if report.limit_reached() {
            break;
        }
    }
    changed
}

/// What the pass knows while it moves instructions.
struct Hoisting<'a, 's> {
    /// The loops, with the preheaders added so far.
    forest:          LoopForest<'s>,
    /// The edges as the pass found them. A preheader takes over edges into
    /// its own header only, so the predecessors of a header whose loop is
    /// still to be walked are as listed.
    cfg:             &'a ControlFlowGraph<'s>,
    /// Where each block comes in the walk, by block index: the reachable
    /// blocks in reverse post-order, each added preheader just before its
    /// header, so a block's dominators come before it.
    places:          ArenaVec<'s, u64>,
    /// The blocks whose innermost loop is each loop, as rows of one array
    /// in reverse post-order, with each loop's first row.
    own:             ArenaVec<'s, Block>,
    own_starts:      ArenaVec<'s, u32>,
    /// The other blocks each loop's walk covers, by loop: the preheaders of
    /// the loops directly inside it, and the blocks of those that kept
    /// everything.
    inner:           ArenaVec<'s, ArenaVec<'s, Block>>,
    /// The blocks whose `indirect_br` lists each block, as rows of one
    /// array, with each block's first row. A source comes once for each
    /// time it lists the block.
    indirect:        ArenaVec<'s, Block>,
    indirect_starts: ArenaVec<'s, u32>,
    /// The block that defines each value now, by value index.
    defined_in:      ArenaVec<'s, Option<Block>>,
}

impl<'a, 's> Hoisting<'a, 's> {
    fn new(
        draft: &Draft<'_, 's>,
        cfg: &'a ControlFlowGraph<'s>,
        tree: &DominatorTree<'_>,
        forest: LoopForest<'s>,
    ) -> Self {
        let scratch = draft.scratch;
        let blocks = draft.blocks.len();
        let loops = forest.loops().count();
        let mut places = ArenaVec::with_capacity_in(blocks, scratch);
        places.resize(blocks, 0_u64);
        let mut own_starts = ArenaVec::with_capacity_in(loops + 1, scratch);
        own_starts.resize(loops + 1, 0_u32);
        for (number, &block) in tree.reverse_post_order().iter().enumerate() {
            places[block.index()] = 2 * number as u64 + 1;
            if let Some(lp) = forest.innermost(block) {
                own_starts[forest.position(lp) + 1] += 1;
            }
        }
        for index in 1..own_starts.len() {
            own_starts[index] += own_starts[index - 1];
        }
        let mut cursors = ArenaVec::with_capacity_in(loops, scratch);
        cursors.extend_from_slice(&own_starts[..loops]);
        let mut own = ArenaVec::with_capacity_in(own_starts[loops] as usize, scratch);
        own.resize(own_starts[loops] as usize, Draft::entry());
        for &block in tree.reverse_post_order() {
            if let Some(lp) = forest.innermost(block) {
                let cursor = &mut cursors[forest.position(lp)];
                own[*cursor as usize] = block;
                *cursor += 1;
            }
        }
        let mut inner = ArenaVec::with_capacity_in(loops, scratch);
        inner.resize_with(loops, || ArenaVec::new_in(scratch));
        let mut indirect_starts = ArenaVec::with_capacity_in(blocks + 1, scratch);
        indirect_starts.resize(blocks + 1, 0_u32);
        for block in draft.alive_blocks() {
            if let Term::IndirectBr { dests, .. } = &draft.block(block).term {
                for edge in dests {
                    indirect_starts[edge.target.index() + 1] += 1;
                }
            }
        }
        for index in 1..indirect_starts.len() {
            indirect_starts[index] += indirect_starts[index - 1];
        }
        let mut cursors = ArenaVec::with_capacity_in(blocks, scratch);
        cursors.extend_from_slice(&indirect_starts[..blocks]);
        let mut indirect = ArenaVec::with_capacity_in(indirect_starts[blocks] as usize, scratch);
        indirect.resize(indirect_starts[blocks] as usize, Draft::entry());
        for block in draft.alive_blocks() {
            if let Term::IndirectBr { dests, .. } = &draft.block(block).term {
                for edge in dests {
                    let cursor = &mut cursors[edge.target.index()];
                    indirect[*cursor as usize] = block;
                    *cursor += 1;
                }
            }
        }
        let mut defined_in = ArenaVec::new_in(scratch);
        defined_in.resize(draft.value_count(), None);
        Self {
            forest,
            cfg,
            places,
            own,
            own_starts,
            inner,
            indirect,
            indirect_starts,
            defined_in,
        }
    }

    /// Moves the invariant instructions of `lp` to its preheader. Returns
    /// whether it moved any.
    fn hoist(
        &mut self,
        draft: &mut Draft<'_, 's>,
        lp: Loop,
        report: &mut OptimizationReport,
    ) -> bool {
        let scratch = draft.scratch;
        let position = self.forest.position(lp);
        let mut blocks = std::mem::replace(&mut self.inner[position], ArenaVec::new_in(scratch));
        blocks.extend_from_slice(
            &self.own[self.own_starts[position] as usize..self.own_starts[position + 1] as usize],
        );
        // A landing block is entered only by unwind edges, which cannot
        // go through a preheader.
        if !self.has_preheader_entries(lp) || draft.is_landing(self.forest.header(lp)) {
            // Everything stayed, so the loop around walks these blocks too.
            if let Some(parent) = self.forest.parent(lp) {
                self.inner[self.forest.position(parent)].extend_from_slice(&blocks);
            }
            return false;
        }
        blocks.sort_unstable_by_key(|&block| self.places[block.index()]);
        let mut preheader = None;
        for block in blocks {
            let insts =
                std::mem::replace(&mut draft.block_mut(block).insts, ArenaVec::new_in(scratch));
            let mut kept = ArenaVec::with_capacity_in(insts.len(), scratch);
            for &inst in &insts {
                if !self.is_invariant(draft, lp, inst) || !report.allow() {
                    kept.push(inst);
                    continue;
                }
                let target = match preheader {
                    | Some(target) => target,
                    | None => *preheader.insert(self.preheader(draft, lp)),
                };
                draft.block_mut(target).insts.push(inst);
                // It now runs where its line would not (`draft.rs`).
                draft.set_location(inst, None);
                if let Some(result) = draft.inst_result(inst) {
                    self.defined_in[result.index()] = Some(target);
                }
            }
            draft.block_mut(block).insts = kept;
        }
        preheader.is_some()
    }

    /// Whether `inst` may move out of `lp`: it is live, may run
    /// speculatively, and uses only values defined outside the loop.
    fn is_invariant(&self, draft: &Draft<'_, '_>, lp: Loop, inst: Inst) -> bool {
        if draft.is_removed(inst) || draft.inst_result(inst).is_none() {
            return false;
        }
        // A floating operation hoisted out of a loop that does not run
        // raises exceptions the program did not.
        if draft.inst_constant(inst).is_none()
            && (!is_speculatable(draft, draft.inst(inst))
                || draft.raises_where_moved(draft.inst(inst)))
        {
            return false;
        }
        let mut invariant = true;
        draft.for_each_operand(inst, |value| {
            invariant &=
                self.defined_in[value.index()].is_none_or(|block| !self.forest.contains(lp, block));
        });
        invariant
    }

    /// Whether every edge entering `lp` from outside can be redirected
    /// through a preheader: none comes from an `indirect_br`. The pass
    /// leaves every `indirect_br` as it found it, so the sources listed
    /// for the header at the start still are the ones.
    fn has_preheader_entries(&self, lp: Loop) -> bool {
        let header = self.forest.header(lp).index();
        let sources =
            self.indirect_starts[header] as usize..self.indirect_starts[header + 1] as usize;
        self.indirect[sources]
            .iter()
            .all(|&source| self.forest.contains(lp, source))
    }

    /// The preheader of `lp`: the existing one, or a new block that every
    /// entry edge is redirected through.
    fn preheader(&mut self, draft: &mut Draft<'_, 's>, lp: Loop) -> Block {
        let header = self.forest.header(lp);
        let mut entries = ArenaVec::new_in(draft.scratch);
        entries.extend(
            self.cfg
                .predecessors(header)
                .iter()
                .copied()
                .filter(|&block| !self.forest.contains(lp, block)),
        );
        if let [only] = entries[..]
            && matches!(draft.block(only).term, Term::Jump(_))
        {
            return only;
        }
        let preheader = draft.add_block();
        let mut args = ArenaVec::new_in(draft.scratch);
        for index in 0..draft.block(header).params.len() {
            let ty = draft.value_type(draft.block(header).params[index]);
            let param = draft.add_block_param(preheader, ty);
            args.push(param);
            self.defined_in.push(Some(preheader));
            debug_assert_eq!(
                self.defined_in.len(),
                draft.value_count(),
                "every value has a defining block"
            );
        }
        draft.block_mut(preheader).term = Term::Jump(Edge {
            target: header,
            args,
        });
        for entry in entries {
            for edge in draft.block_mut(entry).term.edges_mut() {
                if edge.target == header {
                    edge.target = preheader;
                }
            }
        }
        let parent = self.forest.parent(lp);
        self.forest.add_block(preheader, parent);
        debug_assert_eq!(
            self.places.len(),
            preheader.index(),
            "every block has a place"
        );
        self.places.push(self.places[header.index()] - 1);
        if let Some(parent) = parent {
            self.inner[self.forest.position(parent)].push(preheader);
        }
        preheader
    }
}

/// Whether an instruction may run where the program did not run it: it is
/// pure and cannot trap. A division needs a constant divisor that is not 0
/// and, if signed, not -1.
fn is_speculatable(draft: &Draft<'_, '_>, data: &InstData) -> bool {
    match *data {
        | InstData::Binary {
            opcode: opcode @ (Opcode::Sdiv | Opcode::Srem | Opcode::Udiv | Opcode::Urem),
            ty,
            args: [_, divisor],
            ..
        } => match draft.constant(divisor) {
            | Some(Constant::Int(_, bits)) =>
                bits != 0 && (matches!(opcode, Opcode::Udiv | Opcode::Urem) || bits != ty.mask()),
            | _ => false,
        },
        | _ => is_pure(data),
    }
}
