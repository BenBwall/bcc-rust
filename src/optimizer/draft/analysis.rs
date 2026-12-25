//! Analyses over a draft, computed on demand. A pass may reuse CFG data
//! while live blocks and edge targets stay unchanged; graph edits invalidate
//! it.

use super::Draft;
use crate::{
    ir::{
        Block,
        ControlFlowGraph,
        Entity,
    },
    util::bump::ArenaVec,
};

/// How many blocks the whole-function analyses below have covered on this
/// thread: a deterministic measure of their work, which a test that bounds
/// a pass's cost reads where processor time would vary with the machine's
/// load. Each analysis counts every block of the draft once per call.
#[cfg(test)]
pub(in crate::optimizer) fn analyzed_blocks() -> u64 {
    ANALYZED_BLOCKS.with(std::cell::Cell::get)
}

#[cfg(test)]
thread_local! {
    static ANALYZED_BLOCKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl<'s> Draft<'_, 's> {
    /// Counts one whole-function analysis of a draft of `blocks` blocks
    /// (`analyzed_blocks`).
    fn note_analysis(blocks: usize) {
        #[cfg(test)]
        ANALYZED_BLOCKS.with(|analyzed| {
            analyzed.set(analyzed.get() + u64::try_from(blocks).unwrap_or(u64::MAX));
        });
        #[cfg(not(test))]
        let _ = blocks;
    }

    /// The blocks reachable from the entry, in reverse post-order, found by
    /// a depth-first search on an explicit stack. An entry `(block, true)`
    /// closes a block whose successors were pushed.
    pub(in crate::optimizer) fn reverse_post_order(&self) -> ArenaVec<'s, Block> {
        Self::note_analysis(self.blocks.len());
        let mut order = ArenaVec::new_in(self.scratch);
        let mut visited = ArenaVec::with_capacity_in(self.blocks.len(), self.scratch);
        visited.resize(self.blocks.len(), false);
        let mut stack = ArenaVec::new_in(self.scratch);
        stack.push((Self::entry(), false));
        while let Some((block, closing)) = stack.pop() {
            if closing {
                order.push(block);
                continue;
            }
            if visited[block.index()] {
                continue;
            }
            visited[block.index()] = true;
            stack.push((block, true));
            // The first successor must be visited first, so it goes on last.
            let first = stack.len();
            for edge in self.block(block).term.edges() {
                if !visited[edge.target.index()] {
                    stack.push((edge.target, false));
                }
            }
            stack[first..].reverse();
        }
        order.reverse();
        order
    }

    /// Whether each block can be reached from the entry.
    pub(in crate::optimizer) fn reachable(&self) -> ArenaVec<'s, bool> {
        let mut reachable = ArenaVec::with_capacity_in(self.blocks.len(), self.scratch);
        reachable.resize(self.blocks.len(), false);
        for block in self.reverse_post_order() {
            reachable[block.index()] = true;
        }
        reachable
    }

    /// How many edges lead to each block from the live blocks, reachable or
    /// not. A `switch` with two cases to one block counts two. A pass that
    /// removes a block whose count is one may rely on the edge it follows
    /// being the only one: a block nothing reaches still names its targets
    /// until `simplify-cfg` removes it, and lowering it needs them alive.
    pub(in crate::optimizer) fn incoming_edge_counts(&self) -> ArenaVec<'s, u32> {
        Self::note_analysis(self.blocks.len());
        let mut counts = ArenaVec::with_capacity_in(self.blocks.len(), self.scratch);
        counts.resize(self.blocks.len(), 0_u32);
        for block in self.alive_blocks() {
            for edge in self.block(block).term.edges() {
                counts[edge.target.index()] += 1;
            }
        }
        counts
    }

    /// The distinct live predecessors of every block, reachable or not, as
    /// rows of one array.
    pub(in crate::optimizer) fn predecessors(&self) -> Predecessors<'s> {
        Predecessors {
            cfg: self.control_flow_graph(),
        }
    }

    /// Every edge into every block from the live blocks, reachable or not,
    /// as rows of one array.
    pub(in crate::optimizer) fn incoming_edges(&self) -> IncomingEdges<'s> {
        Self::note_analysis(self.blocks.len());
        let blocks = self.blocks.len();
        let mut starts = ArenaVec::with_capacity_in(blocks + 1, self.scratch);
        starts.resize(blocks + 1, 0_u32);
        for block in self.alive_blocks() {
            for edge in self.block(block).term.edges() {
                starts[edge.target.index() + 1] += 1;
            }
        }
        for index in 1..starts.len() {
            starts[index] += starts[index - 1];
        }
        let mut cursors = ArenaVec::with_capacity_in(blocks, self.scratch);
        cursors.extend_from_slice(&starts[..blocks]);
        let mut rows = ArenaVec::with_capacity_in(starts[blocks] as usize, self.scratch);
        rows.resize(starts[blocks] as usize, (Self::entry(), 0_u32));
        for block in self.alive_blocks() {
            for (index, edge) in self.block(block).term.edges().enumerate() {
                let cursor = &mut cursors[edge.target.index()];
                rows[*cursor as usize] = (
                    block,
                    u32::try_from(index).expect("a terminator has fewer than 2^32 edges"),
                );
                *cursor += 1;
            }
        }
        IncomingEdges { starts, rows }
    }

    /// Drops the parameters of `block` that `dead` names by position, and
    /// the matching argument of every edge into it. Removing them one by one
    /// would cost the parameter count each time.
    pub(in crate::optimizer) fn remove_params(
        &mut self,
        incoming: &IncomingEdges<'_>,
        block: Block,
        dead: &[bool],
    ) {
        let mut position = 0;
        self.block_mut(block).params.retain(|_| {
            position += 1;
            !dead[position - 1]
        });
        for &(source, edge) in incoming.of(block) {
            let edge = self
                .block_mut(source)
                .term
                .edge_mut(edge as usize)
                .expect("the edge was listed from this terminator");
            debug_assert_eq!(edge.target, block, "the edges are as they were listed");
            let mut position = 0;
            edge.args.retain(|_| {
                position += 1;
                !dead[position - 1]
            });
        }
    }

    /// The edges between the live blocks, numbered as in the draft, for
    /// [`DominatorTree::from_cfg`](crate::ir::DominatorTree::from_cfg). A
    /// removed block has no edges.
    pub(in crate::optimizer) fn control_flow_graph(&self) -> ControlFlowGraph<'s> {
        Self::note_analysis(self.blocks.len());
        ControlFlowGraph::from_successors(self.blocks.len(), self.scratch, |block, add| {
            let data = self.block(block);
            if data.alive {
                data.term.edges().for_each(|edge| add(edge.target));
            }
        })
    }

    /// How many times each original value is used by the instructions and
    /// terminators of the live blocks, after replacement.
    pub(in crate::optimizer) fn use_counts(&self) -> ArenaVec<'s, u32> {
        Self::note_analysis(self.blocks.len());
        let mut counts = ArenaVec::with_capacity_in(self.value_count(), self.scratch);
        counts.resize(self.value_count(), 0_u32);
        for block in self.alive_blocks() {
            let data = self.block(block);
            for &inst in &data.insts {
                if !self.is_removed(inst) {
                    self.for_each_operand(inst, |value| counts[value.index()] += 1);
                }
            }
            data.term
                .for_each_control_operand(|value| counts[self.resolve(value).index()] += 1);
            for edge in data.term.edges() {
                for &arg in &edge.args {
                    counts[self.resolve(arg).index()] += 1;
                }
            }
        }
        counts
    }
}

/// The edges into every block of a draft.
#[derive(Debug)]
pub(in crate::optimizer) struct IncomingEdges<'s> {
    /// Each block's first row, and the row count last.
    starts: ArenaVec<'s, u32>,
    /// A source block and the position of the edge in its terminator's
    /// [`Term::edges`](super::Term::edges).
    rows:   ArenaVec<'s, (Block, u32)>,
}

impl IncomingEdges<'_> {
    /// The edges into `block`: by source in layout order, then in the order
    /// the source's terminator lists them. Valid while no terminator gains,
    /// loses or reorders edges.
    pub(in crate::optimizer) fn of(&self, block: Block) -> &[(Block, u32)] {
        let index = block.index();
        &self.rows[self.starts[index] as usize..self.starts[index + 1] as usize]
    }
}

/// The predecessors of every block of a draft.
#[derive(Debug)]
pub(in crate::optimizer) struct Predecessors<'s> {
    cfg: ControlFlowGraph<'s>,
}

impl Predecessors<'_> {
    /// The distinct live blocks with an edge to `block`.
    pub(in crate::optimizer) fn of(&self, block: Block) -> &[Block] {
        self.cfg.predecessors(block)
    }
}
